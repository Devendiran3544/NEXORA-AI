use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AssistantIntent {
    SystemStatus,
    VolumeControl {
        operation: VolumeOperation,
    },
    LaunchApp {
        app_query: String,
    },
    OpenApprovedPath {
        target: String,
    },
    SearchFiles {
        query: String,
    },
    SummarizeFile {
        target: String,
    },
    CreateTask {
        title: String,
        priority: String,
    },
    ListTasks,
    CompleteTask {
        target: String,
    },
    RememberFact {
        category: String,
        content: String,
    },
    RecallMemory {
        query: String,
    },
    SearchKnowledge {
        query: String,
    },
    SafeSystemOp {
        operation: SafeSystemOperation,
    },
    ConfirmPending {
        approve: bool,
        action_id: Option<String>,
    },
    GeneralChat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum VolumeOperation {
    Get,
    Set { percent: u8 },
    Step { delta: i8 },
    Mute { muted: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeSystemOperation {
    LockWorkstation,
    OpenWindowsSettings,
    ShowActionHistory,
}

/// Deterministic zero-cost intent classifier routing unambiguous local productivity & Windows
/// commands while passing open-ended conversation cleanly to the AI router.
pub fn classify_intent(raw_input: &str) -> AssistantIntent {
    let trimmed = raw_input.trim();
    let lower = trimmed.to_ascii_lowercase();

    if trimmed.is_empty() {
        return AssistantIntent::GeneralChat;
    }

    // 1. Explicit confirmation responses for queued pending actions
    if matches!(
        lower.as_str(),
        "confirm" | "yes confirm" | "approve" | "yes proceed" | "confirm action"
    ) {
        return AssistantIntent::ConfirmPending {
            approve: true,
            action_id: None,
        };
    }
    if matches!(
        lower.as_str(),
        "cancel" | "cancel action" | "deny" | "reject action" | "abort action"
    ) {
        return AssistantIntent::ConfirmPending {
            approve: false,
            action_id: None,
        };
    }

    // 2. Slash-prefixed power commands
    if let Some(rest) = trimmed.strip_prefix('/') {
        let rest_lc = rest.trim().to_ascii_lowercase();
        if rest_lc == "status" || rest_lc == "health" || rest_lc == "sys" {
            return AssistantIntent::SystemStatus;
        }
        if rest_lc == "tasks" {
            return AssistantIntent::ListTasks;
        }
        if let Some(arg) = rest.trim().strip_prefix("task ") {
            return AssistantIntent::CreateTask {
                title: arg.trim().to_string(),
                priority: "normal".to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("done ") {
            return AssistantIntent::CompleteTask {
                target: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("remember ") {
            return AssistantIntent::RememberFact {
                category: "note".to_string(),
                content: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("recall ") {
            return AssistantIntent::RecallMemory {
                query: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("open ") {
            return AssistantIntent::OpenApprovedPath {
                target: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("launch ") {
            return AssistantIntent::LaunchApp {
                app_query: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("find ") {
            return AssistantIntent::SearchFiles {
                query: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("summarize ") {
            return AssistantIntent::SummarizeFile {
                target: arg.trim().to_string(),
            };
        }
        if let Some(arg) = rest.trim().strip_prefix("search ") {
            return AssistantIntent::SearchKnowledge {
                query: arg.trim().to_string(),
            };
        }
    }

    // 3. Windows volume control
    if lower == "mute" || lower == "mute volume" || lower == "mute audio" || lower == "mute sound" {
        return AssistantIntent::VolumeControl {
            operation: VolumeOperation::Mute { muted: true },
        };
    }
    if lower == "unmute"
        || lower == "unmute volume"
        || lower == "unmute audio"
        || lower == "unmute sound"
    {
        return AssistantIntent::VolumeControl {
            operation: VolumeOperation::Mute { muted: false },
        };
    }
    if lower.contains("volume up") || lower.contains("increase volume") || lower == "louder" {
        return AssistantIntent::VolumeControl {
            operation: VolumeOperation::Step { delta: 10 },
        };
    }
    if lower.contains("volume down") || lower.contains("decrease volume") || lower == "quieter" {
        return AssistantIntent::VolumeControl {
            operation: VolumeOperation::Step { delta: -10 },
        };
    }
    if lower.contains("what is the volume")
        || lower.contains("current volume")
        || lower == "volume"
        || lower == "check volume"
    {
        return AssistantIntent::VolumeControl {
            operation: VolumeOperation::Get,
        };
    }
    if lower.contains("set volume") || lower.contains("volume to ") {
        if let Some(pct) = extract_first_percentage(&lower) {
            return AssistantIntent::VolumeControl {
                operation: VolumeOperation::Set { percent: pct },
            };
        }
    }

    // 4. Safe Windows operations
    if lower.contains("lock screen")
        || lower.contains("lock the screen")
        || lower.contains("lock workstation")
        || lower.contains("lock my workstation")
        || lower.contains("lock computer")
        || lower.contains("lock my computer")
        || lower == "lock my pc"
        || lower == "lock pc"
    {
        return AssistantIntent::SafeSystemOp {
            operation: SafeSystemOperation::LockWorkstation,
        };
    }
    if lower == "open windows settings" || lower == "windows settings" {
        return AssistantIntent::SafeSystemOp {
            operation: SafeSystemOperation::OpenWindowsSettings,
        };
    }
    if lower == "show action history" || lower == "recent actions" || lower == "task history" {
        return AssistantIntent::SafeSystemOp {
            operation: SafeSystemOperation::ShowActionHistory,
        };
    }

    // 5. System & resource monitoring
    if lower == "system status"
        || lower == "system health"
        || lower == "resource usage"
        || lower.contains("how much ram")
        || lower.contains("how much memory")
        || lower.contains("cpu usage")
        || lower.contains("memory status")
        || lower.contains("check system resources")
    {
        return AssistantIntent::SystemStatus;
    }

    // 6. Tasks & reminders
    for prefix in [
        "add task ",
        "create task ",
        "create a task ",
        "new task ",
        "remind me to ",
        "add reminder ",
        "set reminder ",
    ] {
        if let Some(idx) = lower.find(prefix) {
            let title_part = trimmed[idx + prefix.len()..].trim();
            if !title_part.is_empty() {
                let priority = if lower.contains("high priority") || lower.contains("urgent") {
                    "high"
                } else if lower.contains("low priority") {
                    "low"
                } else {
                    "normal"
                };
                return AssistantIntent::CreateTask {
                    title: title_part
                        .replace("with high priority", "")
                        .replace("high priority", "")
                        .trim()
                        .to_string(),
                    priority: priority.to_string(),
                };
            }
        }
    }
    if lower == "list tasks"
        || lower == "show tasks"
        || lower == "show my tasks"
        || lower == "what are my tasks"
        || lower == "what are my pending tasks"
        || lower == "my reminders"
        || lower == "show reminders"
    {
        return AssistantIntent::ListTasks;
    }
    for prefix in [
        "complete task ",
        "finish task ",
        "mark task done ",
        "done task ",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let target = trimmed[trimmed.len() - rest.len()..].trim();
            if !target.is_empty() {
                return AssistantIntent::CompleteTask {
                    target: target.to_string(),
                };
            }
        }
    }

    // 7. Personal memory & local knowledge
    for prefix in ["remember that ", "remember ", "save note ", "note that "] {
        if lower.starts_with(prefix) {
            let content = trimmed[prefix.len()..].trim();
            if !content.is_empty() {
                let category = if lower.contains("prefer") || lower.contains("like") {
                    "preference"
                } else {
                    "note"
                };
                return AssistantIntent::RememberFact {
                    category: category.to_string(),
                    content: content.to_string(),
                };
            }
        }
    }
    for prefix in [
        "what do you remember about ",
        "recall ",
        "show memories about ",
        "what did i tell you about ",
    ] {
        if lower.starts_with(prefix) {
            let q = trimmed[prefix.len()..].trim().trim_end_matches('?');
            if !q.is_empty() {
                return AssistantIntent::RecallMemory {
                    query: q.to_string(),
                };
            }
        }
    }
    if lower == "show my memory" || lower == "list memories" || lower == "what do you remember" {
        return AssistantIntent::RecallMemory {
            query: String::new(),
        };
    }

    // 8. Local document & knowledge search / summarization
    for prefix in [
        "summarize file ",
        "summarize document ",
        "read file ",
        "summarize ",
    ] {
        if lower.starts_with(prefix) {
            let target = trimmed[prefix.len()..].trim();
            if target.contains('.') || prefix != "summarize " {
                return AssistantIntent::SummarizeFile {
                    target: target.to_string(),
                };
            }
        }
    }
    for prefix in [
        "search files for ",
        "find files matching ",
        "find file ",
        "search my files for ",
    ] {
        if lower.starts_with(prefix) {
            let q = trimmed[prefix.len()..].trim();
            if !q.is_empty() {
                return AssistantIntent::SearchFiles {
                    query: q.to_string(),
                };
            }
        }
    }
    for prefix in [
        "search knowledge for ",
        "search my knowledge for ",
        "search local knowledge for ",
        "search notes for ",
        "search my notes for ",
        "search history for ",
    ] {
        if lower.starts_with(prefix) {
            let q = trimmed[prefix.len()..].trim();
            if !q.is_empty() {
                return AssistantIntent::SearchKnowledge {
                    query: q.to_string(),
                };
            }
        }
    }

    // 9. App launcher & approved file/folder opener
    for prefix in ["launch ", "open app ", "start app "] {
        if lower.starts_with(prefix) {
            let app = trimmed[prefix.len()..].trim();
            if !app.is_empty() {
                return AssistantIntent::LaunchApp {
                    app_query: app.to_string(),
                };
            }
        }
    }
    if let Some(target) = lower
        .strip_prefix("open ")
        .map(|r| trimmed[trimmed.len() - r.len()..].trim())
    {
        if !target.is_empty() {
            if is_known_app_alias(target) {
                return AssistantIntent::LaunchApp {
                    app_query: target.to_string(),
                };
            }
            if target.contains('\\')
                || target.contains('/')
                || target.contains(':')
                || target.contains('.')
            {
                return AssistantIntent::OpenApprovedPath {
                    target: target.to_string(),
                };
            }
        }
    }

    AssistantIntent::GeneralChat
}

pub fn is_known_app_alias(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "notepad"
            | "calculator"
            | "calc"
            | "paint"
            | "mspaint"
            | "explorer"
            | "file explorer"
            | "task manager"
            | "taskmgr"
            | "settings"
            | "control panel"
            | "snipping tool"
            | "vscode"
            | "vs code"
            | "visual studio code"
            | "edge"
            | "microsoft edge"
            | "chrome"
            | "google chrome"
            | "firefox"
    )
}

fn extract_first_percentage(text: &str) -> Option<u8> {
    for tok in text.split(|c: char| !c.is_ascii_digit()) {
        if tok.is_empty() {
            continue;
        }
        if let Ok(val) = tok.parse::<u16>() {
            return Some(val.min(100) as u8);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_intent_classification_boundaries() {
        assert_eq!(
            classify_intent("what is the CPU usage"),
            AssistantIntent::SystemStatus
        );
        assert_eq!(
            classify_intent("set volume to 65%"),
            AssistantIntent::VolumeControl {
                operation: VolumeOperation::Set { percent: 65 }
            }
        );
        assert_eq!(
            classify_intent("open calculator"),
            AssistantIntent::LaunchApp {
                app_query: "calculator".to_string()
            }
        );
        assert_eq!(
            classify_intent(r"open E:\Docs\notes.md"),
            AssistantIntent::OpenApprovedPath {
                target: r"E:\Docs\notes.md".to_string()
            }
        );
        assert_eq!(
            classify_intent("remind me to backup SQLite vault"),
            AssistantIntent::CreateTask {
                title: "backup SQLite vault".to_string(),
                priority: "normal".to_string(),
            }
        );
        assert_eq!(
            classify_intent("Explain Rust ownership cleanly"),
            AssistantIntent::GeneralChat
        );
        assert_eq!(
            classify_intent("search my knowledge for ALPHA_9981"),
            AssistantIntent::SearchKnowledge {
                query: "ALPHA_9981".to_string()
            }
        );
        assert_eq!(
            classify_intent("lock my workstation"),
            AssistantIntent::SafeSystemOp {
                operation: SafeSystemOperation::LockWorkstation
            }
        );
        assert_eq!(
            classify_intent("cancel"),
            AssistantIntent::ConfirmPending {
                approve: false,
                action_id: None
            }
        );
    }
}
