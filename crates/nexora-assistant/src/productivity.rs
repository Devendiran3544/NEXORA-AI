use crate::error::{AssistantError, AssistantResult};
use nexora_ai::{AiOrchestrator, ChatMessage, CompletionRequest};
use nexora_core::HardwareWatchdog;
use nexora_security::InputValidator;
use nexora_storage::{ApprovedRoot, AssistantTask, MemoryEntry, MessageSearchHit, StorageEngine};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_WALK_ENTRIES: usize = 600;
const MAX_WALK_DEPTH: usize = 6;
const MAX_DOC_READ_BYTES: u64 = 512 * 1024;
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    ".nexora",
    "__pycache__",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchMatch {
    pub path: String,
    pub file_name: String,
    pub root_label: String,
    pub size_bytes: u64,
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeSearchResult {
    pub query: String,
    pub memories: Vec<MemoryEntry>,
    pub tasks: Vec<AssistantTask>,
    pub messages: Vec<MessageSearchHit>,
    pub files: Vec<FileSearchMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSummaryResult {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub line_count: usize,
    pub summary: String,
    pub preview: String,
    pub used_llm: bool,
}

/// Canonical boundary validation ensuring every local file/folder access stays strictly inside
/// user-approved directories without path traversal or symlink/junction escapes.
pub fn validate_path_in_approved_roots(
    raw_target: &str,
    roots: &[ApprovedRoot],
) -> AssistantResult<(PathBuf, ApprovedRoot)> {
    let trimmed = raw_target.trim().trim_matches('"');
    InputValidator::sanitize_path_traversal(trimmed)
        .map_err(|e| AssistantError::SecurityViolation(e.to_string()))?;

    if roots.is_empty() {
        return Err(AssistantError::SecurityViolation(
            "No approved local folders are registered yet. Add an approved folder in Productivity/Settings first.".to_string(),
        ));
    }

    let candidate_raw = PathBuf::from(trimmed);
    let mut resolved_pairs: Vec<(PathBuf, ApprovedRoot)> = Vec::new();

    for root in roots {
        if let Ok(canon_root) = fs::canonicalize(&root.path) {
            let candidate = if candidate_raw.is_absolute() {
                candidate_raw.clone()
            } else {
                canon_root.join(&candidate_raw)
            };
            if let Ok(canon_target) = fs::canonicalize(&candidate) {
                if canon_target.starts_with(&canon_root) {
                    resolved_pairs.push((canon_target, root.clone()));
                    break;
                }
            }
        }
    }

    if let Some(found) = resolved_pairs.into_iter().next() {
        return Ok(found);
    }

    // If user gave just a filename without full relative path, look it up within approved roots
    if !trimmed.contains('\\') && !trimmed.contains('/') && !trimmed.contains(':') {
        let lower_name = trimmed.to_ascii_lowercase();
        let matches = search_approved_files(&lower_name, roots, 1);
        if let Some(m) = matches.into_iter().next() {
            if let Some(matched_root) = roots.iter().find(|r| r.label == m.root_label).cloned() {
                if let (Ok(canon_t), Ok(canon_r)) = (
                    fs::canonicalize(&m.path),
                    fs::canonicalize(&matched_root.path),
                ) {
                    if canon_t.starts_with(&canon_r) {
                        return Ok((canon_t, matched_root));
                    }
                }
            }
        }
    }

    Err(AssistantError::SecurityViolation(format!(
        "Path '{}' is outside approved local directories or does not exist.",
        trimmed
    )))
}

fn is_supported_text_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some(
            "txt"
                | "md"
                | "markdown"
                | "json"
                | "csv"
                | "log"
                | "rs"
                | "ts"
                | "tsx"
                | "js"
                | "jsx"
                | "py"
                | "toml"
                | "yaml"
                | "yml"
                | "ini"
                | "cfg"
                | "html"
                | "css"
        )
    )
}

/// Searches file names and text contents safely across user-approved folders within strict CPU/memory caps.
pub fn search_approved_files(
    query: &str,
    roots: &[ApprovedRoot],
    max_results: usize,
) -> Vec<FileSearchMatch> {
    let q_lower = query.trim().to_ascii_lowercase();
    if q_lower.is_empty() || roots.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = q_lower.split_whitespace().collect();
    let mut matches = Vec::new();
    let mut visited = 0usize;

    for root in roots {
        let Ok(canon_root) = fs::canonicalize(&root.path) else {
            continue;
        };
        let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
        queue.push_back((canon_root.clone(), 0));

        while let Some((dir, depth)) = queue.pop_front() {
            if visited >= MAX_WALK_ENTRIES || matches.len() >= max_results {
                break;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if visited >= MAX_WALK_ENTRIES || matches.len() >= max_results {
                    break;
                }
                visited += 1;
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.is_dir() {
                    if depth < MAX_WALK_DEPTH
                        && !SKIP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(&name))
                    {
                        queue.push_back((path, depth + 1));
                    }
                    continue;
                }

                let name_lc = name.to_ascii_lowercase();
                let name_hit = tokens.iter().all(|t| name_lc.contains(t));
                let mut snippet: Option<String> = None;
                let mut content_hit = false;

                if !name_hit
                    && is_supported_text_extension(&path)
                    && meta.len() <= MAX_DOC_READ_BYTES
                {
                    if let Ok(text) = fs::read_to_string(&path) {
                        let lc = text.to_ascii_lowercase();
                        if tokens.iter().all(|t| lc.contains(t)) {
                            content_hit = true;
                            snippet = text
                                .lines()
                                .find(|line| {
                                    let l = line.to_ascii_lowercase();
                                    tokens.iter().any(|t| l.contains(t))
                                })
                                .map(|l| l.trim().chars().take(160).collect());
                        }
                    }
                } else if name_hit
                    && is_supported_text_extension(&path)
                    && meta.len() <= MAX_DOC_READ_BYTES
                {
                    if let Ok(text) = fs::read_to_string(&path) {
                        snippet = Some(
                            text.lines()
                                .take(3)
                                .collect::<Vec<_>>()
                                .join(" ")
                                .chars()
                                .take(160)
                                .collect(),
                        );
                    }
                }

                if name_hit || content_hit {
                    matches.push(FileSearchMatch {
                        path: path.to_string_lossy().to_string(),
                        file_name: name,
                        root_label: root.label.clone(),
                        size_bytes: meta.len(),
                        snippet,
                    });
                }
            }
        }
    }

    matches
}

pub fn read_approved_document(
    raw_target: &str,
    roots: &[ApprovedRoot],
) -> AssistantResult<(PathBuf, String, u64)> {
    let (canon, _root) = validate_path_in_approved_roots(raw_target, roots)?;
    let meta = fs::metadata(&canon)
        .map_err(|e| AssistantError::NotFound(format!("Cannot inspect file: {}", e)))?;
    if !meta.is_file() {
        return Err(AssistantError::Validation(
            "Target path points to a directory rather than a readable text file.".to_string(),
        ));
    }
    if meta.len() > MAX_DOC_READ_BYTES {
        return Err(AssistantError::Validation(format!(
            "File size ({} KB) exceeds safe 512 KB document intelligence limit.",
            meta.len() / 1024
        )));
    }
    let raw = fs::read(&canon)
        .map_err(|e| AssistantError::NotFound(format!("Failed reading file: {}", e)))?;
    let content = String::from_utf8_lossy(&raw).into_owned();
    Ok((canon, content, meta.len()))
}

pub async fn summarize_approved_document(
    raw_target: &str,
    roots: &[ApprovedRoot],
    orchestrator: &AiOrchestrator,
    offline_only_mode: bool,
) -> AssistantResult<DocumentSummaryResult> {
    let (canon, content, size_bytes) = read_approved_document(raw_target, roots)?;
    let file_name = canon
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "document".to_string());
    let line_count = content.lines().count();
    let preview: String = content.chars().take(600).collect();

    let excerpt: String = content.chars().take(2400).collect();
    let (ram_free_mb, cpu_pct) = match HardwareWatchdog::snapshot(2, true) {
        Ok(h) => (h.memory.free_mb as usize, h.cpu.usage_pct),
        Err(_) => (3500, 15.0),
    };

    let req = CompletionRequest {
        model: "default".to_string(),
        messages: vec![
            ChatMessage {
                role: "system".to_string(),
                content: "Summarize the local file accurately and concisely in 3-4 short bullets."
                    .to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: format!(
                    "File `{}` ({} lines):\n\n{}",
                    file_name, line_count, excerpt
                ),
            },
        ],
        temperature: Some(0.3),
        max_tokens: Some(256),
        stream: false,
    };

    match orchestrator
        .execute_routed_completion(req, offline_only_mode, true, ram_free_mb, cpu_pct)
        .await
    {
        Ok((resp, _)) if !resp.content.trim().is_empty() => Ok(DocumentSummaryResult {
            path: canon.to_string_lossy().to_string(),
            file_name,
            size_bytes,
            line_count,
            summary: resp.content,
            preview,
            used_llm: true,
        }),
        _ => {
            // Structured local fallback when sidecar LLM is unloaded or cloud unavailable
            let bullets: Vec<String> = content
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(5)
                .map(|l| format!("- {}", l.chars().take(120).collect::<String>()))
                .collect();
            let fallback_summary = if bullets.is_empty() {
                format!("File `{}` is empty ({} bytes).", file_name, size_bytes)
            } else {
                format!(
                    "Local extract of `{}` ({} lines, {} bytes):\n{}",
                    file_name,
                    line_count,
                    size_bytes,
                    bullets.join("\n")
                )
            };
            Ok(DocumentSummaryResult {
                path: canon.to_string_lossy().to_string(),
                file_name,
                size_bytes,
                line_count,
                summary: fallback_summary,
                preview,
                used_llm: false,
            })
        }
    }
}

pub fn search_local_knowledge(storage: &StorageEngine, query: &str) -> KnowledgeSearchResult {
    let q_lc = query.trim().to_ascii_lowercase();
    let memories = storage.list_memories(Some(query), 12).unwrap_or_default();
    let tasks: Vec<AssistantTask> = storage
        .list_tasks(None)
        .unwrap_or_default()
        .into_iter()
        .filter(|t| {
            q_lc.is_empty()
                || t.title.to_ascii_lowercase().contains(&q_lc)
                || t.notes.to_ascii_lowercase().contains(&q_lc)
        })
        .take(10)
        .collect();
    let messages = storage.search_messages(query, 8).unwrap_or_default();
    let roots = storage.list_approved_roots().unwrap_or_default();
    let files = search_approved_files(query, &roots, 10);

    KnowledgeSearchResult {
        query: query.to_string(),
        memories,
        tasks,
        messages,
        files,
    }
}

/// Builds concise, privacy-preserving local context for AI prompts from tasks, encrypted memory, and approved roots.
pub fn build_assistant_context_block(storage: &StorageEngine, user_prompt: &str) -> String {
    let tasks = storage.list_tasks(Some("pending")).unwrap_or_default();
    let memories = storage
        .list_memories(Some(user_prompt), 4)
        .ok()
        .filter(|m| !m.is_empty())
        .or_else(|| storage.list_memories(None, 3).ok())
        .unwrap_or_default();
    let roots = storage.list_approved_roots().unwrap_or_default();

    let mut sections = vec![
        "You are NEXORA AI, an offline-first Windows 11 desktop assistant running on Ryzen 3 3300U. Keep responses accurate, concise, and helpful.".to_string(),
    ];

    if !tasks.is_empty() {
        let top_tasks: Vec<String> = tasks
            .iter()
            .take(4)
            .map(|t| format!("[{}] {}", t.priority, t.title))
            .collect();
        sections.push(format!(
            "Active pending tasks ({}): {}",
            tasks.len(),
            top_tasks.join("; ")
        ));
    }

    if !memories.is_empty() {
        let mem_lines: Vec<String> = memories
            .iter()
            .take(3)
            .map(|m| {
                format!(
                    "- ({}) {}",
                    m.category,
                    m.content.chars().take(120).collect::<String>()
                )
            })
            .collect();
        sections.push(format!("Remembered local notes:\n{}", mem_lines.join("\n")));
    }

    if !roots.is_empty() {
        let root_labels: Vec<String> = roots.iter().take(4).map(|r| r.label.clone()).collect();
        sections.push(format!(
            "Approved local folders: {}",
            root_labels.join(", ")
        ));
    }

    sections.join("\n")
}
