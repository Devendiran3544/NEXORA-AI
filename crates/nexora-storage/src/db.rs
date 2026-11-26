use crate::crypto::StorageCrypto;
use crate::error::{StorageError, StorageResult};
use crate::migrations::MigrationManager;
use directories_next::ProjectDirs;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationSummary {
    pub conversation_id: String,
    pub title: String,
    pub provider_id: Option<String>,
    pub model_name: String,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: usize,
}

#[derive(Debug, Clone)]
pub struct NewMessage<'a> {
    pub message_id: &'a str,
    pub conversation_id: &'a str,
    pub sender_type: &'a str,
    pub plaintext_content: &'a str,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub latency_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssistantTask {
    pub task_id: String,
    pub title: String,
    pub notes: String,
    pub status: String,
    pub priority: String,
    pub due_at: Option<String>,
    pub source: String,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub memory_id: String,
    pub category: String,
    pub title: String,
    pub content: String,
    pub tags: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovedRoot {
    pub root_id: String,
    pub path: String,
    pub label: String,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssistantActionRecord {
    pub action_id: String,
    pub intent_kind: String,
    pub summary: String,
    pub status: String,
    pub detail_json: String,
    pub requires_confirmation: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageSearchHit {
    pub message_id: String,
    pub conversation_id: String,
    pub sender_type: String,
    pub snippet: String,
    pub created_at: String,
}

pub struct StorageEngine {
    conn: Mutex<Connection>,
    crypto: StorageCrypto,
    db_path: PathBuf,
}

impl StorageEngine {
    pub fn new(custom_path: Option<PathBuf>, master_key: &[u8; 32]) -> StorageResult<Self> {
        let db_path = match custom_path {
            Some(p) => p,
            None => {
                let base = if let Ok(dir) = std::env::var("NEXORA_DATA_DIR") {
                    PathBuf::from(dir)
                } else if let Some(dirs) = ProjectDirs::from("com", "nexora", "NEXORA AI") {
                    let p = dirs.data_dir().to_path_buf();
                    if fs::create_dir_all(&p).is_ok() {
                        p
                    } else {
                        PathBuf::from(".nexora/data")
                    }
                } else {
                    PathBuf::from(".nexora/data")
                };
                base.join("nexora_vault.db")
            }
        };

        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }

        info!("Opening NEXORA encrypted vault at {:?}", db_path);
        let mut conn = Connection::open(&db_path)?;
        MigrationManager::apply_migrations(&mut conn)?;

        let crypto = StorageCrypto::new(master_key);

        Ok(Self {
            conn: Mutex::new(conn),
            crypto,
            db_path,
        })
    }

    pub fn in_memory(master_key: &[u8; 32]) -> StorageResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        MigrationManager::apply_migrations(&mut conn)?;
        let crypto = StorageCrypto::new(master_key);

        Ok(Self {
            conn: Mutex::new(conn),
            crypto,
            db_path: PathBuf::from(":memory:"),
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    // --- Conversation & Message Operations ---

    pub fn create_conversation(
        &self,
        conversation_id: &str,
        title: &str,
        provider_id: Option<&str>,
        model_name: &str,
    ) -> StorageResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO conversations (conversation_id, title, provider_id, model_name)
            VALUES (?1, ?2, ?3, ?4)
            "#,
            params![conversation_id, title, provider_id, model_name],
        )?;
        Ok(())
    }

    pub fn insert_message(&self, msg: &NewMessage<'_>) -> StorageResult<()> {
        // Cryptographically secure 12-byte (96-bit) nonce generated from OS CSPRNG
        let nonce_bytes: [u8; 12] = {
            let mut b = [0u8; 12];
            let random_bytes = uuid::Uuid::new_v4();
            b.copy_from_slice(&random_bytes.as_bytes()[0..12]);
            b
        };

        let encrypted = self
            .crypto
            .encrypt(msg.plaintext_content.as_bytes(), &nonce_bytes)?;

        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO messages (
                message_id, conversation_id, sender_type, content_encrypted,
                nonce, tokens_in, tokens_out, latency_ms
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
            params![
                msg.message_id,
                msg.conversation_id,
                msg.sender_type,
                encrypted,
                nonce_bytes.to_vec(),
                msg.tokens_in,
                msg.tokens_out,
                msg.latency_ms
            ],
        )?;

        // Update conversation timestamp
        conn.execute(
            "UPDATE conversations SET updated_at = datetime('now', 'utc') WHERE conversation_id = ?1",
            params![msg.conversation_id],
        )?;

        Ok(())
    }

    pub fn read_messages(
        &self,
        conversation_id: &str,
    ) -> StorageResult<Vec<(String, String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT message_id, sender_type, content_encrypted, nonce
            FROM messages
            WHERE conversation_id = ?1
            ORDER BY created_at ASC
            "#,
        )?;

        let rows = stmt.query_map(params![conversation_id], |row| {
            let msg_id: String = row.get(0)?;
            let sender: String = row.get(1)?;
            let encrypted: Vec<u8> = row.get(2)?;
            let nonce_vec: Vec<u8> = row.get(3)?;
            Ok((msg_id, sender, encrypted, nonce_vec))
        })?;

        let mut decrypted_list = Vec::new();
        for r in rows {
            let (msg_id, sender, encrypted, nonce_vec) = r?;
            if nonce_vec.len() != 12 {
                return Err(StorageError::CryptoError(
                    "Invalid nonce length".to_string(),
                ));
            }
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&nonce_vec);
            let decrypted_bytes = self.crypto.decrypt(&encrypted, &nonce)?;
            let text = String::from_utf8(decrypted_bytes)
                .map_err(|e| StorageError::CryptoError(e.to_string()))?;
            decrypted_list.push((msg_id, sender, text));
        }

        Ok(decrypted_list)
    }

    pub fn list_conversations(&self) -> StorageResult<Vec<ConversationSummary>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT c.conversation_id, c.title, c.provider_id, c.model_name,
                   c.created_at, c.updated_at, COUNT(m.message_id) AS msg_count
            FROM conversations c
            LEFT JOIN messages m ON c.conversation_id = m.conversation_id
            WHERE c.is_archived = 0
            GROUP BY c.conversation_id
            ORDER BY c.updated_at DESC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(ConversationSummary {
                conversation_id: row.get(0)?,
                title: row.get(1)?,
                provider_id: row.get(2)?,
                model_name: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
                message_count: row.get(6)?,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    pub fn delete_conversation(&self, conversation_id: &str) -> StorageResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM conversations WHERE conversation_id = ?1",
            params![conversation_id],
        )?;
        Ok(())
    }

    pub fn rename_conversation(&self, conversation_id: &str, new_title: &str) -> StorageResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE conversations SET title = ?1, updated_at = datetime('now', 'utc') WHERE conversation_id = ?2",
            params![new_title, conversation_id],
        )?;
        Ok(())
    }

    pub fn read_messages_detailed(
        &self,
        conversation_id: &str,
    ) -> StorageResult<Vec<(String, String, String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT message_id, sender_type, content_encrypted, nonce, created_at
            FROM messages
            WHERE conversation_id = ?1
            ORDER BY created_at ASC
            "#,
        )?;

        let rows = stmt.query_map(params![conversation_id], |row| {
            let msg_id: String = row.get(0)?;
            let sender: String = row.get(1)?;
            let encrypted: Vec<u8> = row.get(2)?;
            let nonce_vec: Vec<u8> = row.get(3)?;
            let created_at: String = row.get(4)?;
            Ok((msg_id, sender, encrypted, nonce_vec, created_at))
        })?;

        let mut decrypted_list = Vec::new();
        for r in rows {
            let (msg_id, sender, encrypted, nonce_vec, created_at) = r?;
            if nonce_vec.len() != 12 {
                return Err(StorageError::CryptoError(
                    "Invalid nonce length".to_string(),
                ));
            }
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&nonce_vec);
            let decrypted_bytes = self.crypto.decrypt(&encrypted, &nonce)?;
            let text = String::from_utf8(decrypted_bytes)
                .map_err(|e| StorageError::CryptoError(e.to_string()))?;
            decrypted_list.push((msg_id, sender, text, created_at));
        }

        Ok(decrypted_list)
    }

    // --- Productivity: Tasks & Reminders ---

    pub fn create_task(
        &self,
        title: &str,
        notes: &str,
        priority: &str,
        due_at: Option<&str>,
        source: &str,
    ) -> StorageResult<AssistantTask> {
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err(StorageError::Validation(
                "Task title cannot be empty".to_string(),
            ));
        }
        let norm_priority = match priority.trim().to_ascii_lowercase().as_str() {
            "high" => "high",
            "low" => "low",
            _ => "normal",
        };
        let norm_source = match source.trim().to_ascii_lowercase().as_str() {
            "voice" | "chat" | "system" | "manual" => source.trim().to_ascii_lowercase(),
            _ => "manual".to_string(),
        };
        let task_id = format!("tsk-{}", uuid::Uuid::new_v4());
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO assistant_tasks (task_id, title, notes, status, priority, due_at, source)
            VALUES (?1, ?2, ?3, 'pending', ?4, ?5, ?6)
            "#,
            params![
                task_id,
                clean_title,
                notes.trim(),
                norm_priority,
                due_at,
                norm_source
            ],
        )?;
        let task = conn.query_row(
            r#"
            SELECT task_id, title, notes, status, priority, due_at, source, created_at, updated_at, completed_at
            FROM assistant_tasks WHERE task_id = ?1
            "#,
            params![task_id],
            |row| {
                Ok(AssistantTask {
                    task_id: row.get(0)?,
                    title: row.get(1)?,
                    notes: row.get(2)?,
                    status: row.get(3)?,
                    priority: row.get(4)?,
                    due_at: row.get(5)?,
                    source: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                    completed_at: row.get(9)?,
                })
            },
        )?;
        Ok(task)
    }

    pub fn list_tasks(&self, status_filter: Option<&str>) -> StorageResult<Vec<AssistantTask>> {
        let conn = self.conn.lock().unwrap();
        let sql = if status_filter.is_some() {
            r#"
            SELECT task_id, title, notes, status, priority, due_at, source, created_at, updated_at, completed_at
            FROM assistant_tasks
            WHERE status = ?1
            ORDER BY CASE priority WHEN 'high' THEN 0 WHEN 'normal' THEN 1 ELSE 2 END, created_at DESC
            "#
        } else {
            r#"
            SELECT task_id, title, notes, status, priority, due_at, source, created_at, updated_at, completed_at
            FROM assistant_tasks
            ORDER BY CASE status WHEN 'in_progress' THEN 0 WHEN 'pending' THEN 1 WHEN 'completed' THEN 2 ELSE 3 END,
                     CASE priority WHEN 'high' THEN 0 WHEN 'normal' THEN 1 ELSE 2 END,
                     created_at DESC
            "#
        };
        let mut stmt = conn.prepare(sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<AssistantTask> {
            Ok(AssistantTask {
                task_id: row.get(0)?,
                title: row.get(1)?,
                notes: row.get(2)?,
                status: row.get(3)?,
                priority: row.get(4)?,
                due_at: row.get(5)?,
                source: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
                completed_at: row.get(9)?,
            })
        };
        let rows = if let Some(sf) = status_filter {
            stmt.query_map(params![sf], map_row)?
        } else {
            stmt.query_map([], map_row)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_task_status(&self, task_id: &str, status: &str) -> StorageResult<AssistantTask> {
        let norm_status = match status.trim().to_ascii_lowercase().as_str() {
            "pending" | "in_progress" | "completed" | "cancelled" => {
                status.trim().to_ascii_lowercase()
            }
            other => {
                return Err(StorageError::Validation(format!(
                    "Invalid task status '{}'",
                    other
                )))
            }
        };
        let conn = self.conn.lock().unwrap();
        let affected = if norm_status == "completed" {
            conn.execute(
                r#"
                UPDATE assistant_tasks
                SET status = ?1, updated_at = datetime('now', 'utc'), completed_at = datetime('now', 'utc')
                WHERE task_id = ?2
                "#,
                params![norm_status, task_id],
            )?
        } else {
            conn.execute(
                r#"
                UPDATE assistant_tasks
                SET status = ?1, updated_at = datetime('now', 'utc'), completed_at = NULL
                WHERE task_id = ?2
                "#,
                params![norm_status, task_id],
            )?
        };
        if affected == 0 {
            return Err(StorageError::NotFound(format!(
                "Task '{}' not found",
                task_id
            )));
        }
        let updated = conn.query_row(
            r#"
            SELECT task_id, title, notes, status, priority, due_at, source, created_at, updated_at, completed_at
            FROM assistant_tasks WHERE task_id = ?1
            "#,
            params![task_id],
            |row| {
                Ok(AssistantTask {
                    task_id: row.get(0)?,
                    title: row.get(1)?,
                    notes: row.get(2)?,
                    status: row.get(3)?,
                    priority: row.get(4)?,
                    due_at: row.get(5)?,
                    source: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                    completed_at: row.get(9)?,
                })
            },
        )?;
        Ok(updated)
    }

    pub fn delete_task(&self, task_id: &str) -> StorageResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM assistant_tasks WHERE task_id = ?1",
            params![task_id],
        )?;
        Ok(())
    }

    // --- Encrypted Personal Memory ---

    pub fn upsert_memory(
        &self,
        category: &str,
        title: &str,
        plaintext_content: &str,
        tags: &str,
    ) -> StorageResult<MemoryEntry> {
        let clean_content = plaintext_content.trim();
        if clean_content.is_empty() {
            return Err(StorageError::Validation(
                "Memory content cannot be empty".to_string(),
            ));
        }
        let memory_id = format!("mem-{}", uuid::Uuid::new_v4());
        let nonce_bytes: [u8; 12] = {
            let mut b = [0u8; 12];
            b.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[0..12]);
            b
        };
        let encrypted = self
            .crypto
            .encrypt(clean_content.as_bytes(), &nonce_bytes)?;
        let cat = if category.trim().is_empty() {
            "note"
        } else {
            category.trim()
        };
        let ttl = if title.trim().is_empty() {
            clean_content.chars().take(60).collect::<String>()
        } else {
            title.trim().to_string()
        };

        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO memory_entries (memory_id, category, title, content_encrypted, nonce, tags)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![
                memory_id,
                cat,
                ttl,
                encrypted,
                nonce_bytes.to_vec(),
                tags.trim()
            ],
        )?;
        let (created_at, updated_at): (String, String) = conn.query_row(
            "SELECT created_at, updated_at FROM memory_entries WHERE memory_id = ?1",
            params![memory_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(MemoryEntry {
            memory_id,
            category: cat.to_string(),
            title: ttl,
            content: clean_content.to_string(),
            tags: tags.trim().to_string(),
            created_at,
            updated_at,
        })
    }

    pub fn list_memories(
        &self,
        query: Option<&str>,
        limit: usize,
    ) -> StorageResult<Vec<MemoryEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT memory_id, category, title, content_encrypted, nonce, tags, created_at, updated_at
            FROM memory_entries
            ORDER BY updated_at DESC
            LIMIT ?1
            "#,
        )?;
        let cap = limit.clamp(1, 200) as i64;
        let rows = stmt.query_map(params![cap], |row| {
            let memory_id: String = row.get(0)?;
            let category: String = row.get(1)?;
            let title: String = row.get(2)?;
            let encrypted: Vec<u8> = row.get(3)?;
            let nonce_vec: Vec<u8> = row.get(4)?;
            let tags: String = row.get(5)?;
            let created_at: String = row.get(6)?;
            let updated_at: String = row.get(7)?;
            Ok((
                memory_id, category, title, encrypted, nonce_vec, tags, created_at, updated_at,
            ))
        })?;

        let q_lower = query
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty());
        let mut results = Vec::new();
        for r in rows {
            let (memory_id, category, title, encrypted, nonce_vec, tags, created_at, updated_at) =
                r?;
            if nonce_vec.len() != 12 {
                continue;
            }
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&nonce_vec);
            if let Ok(plain) = self.crypto.decrypt(&encrypted, &nonce) {
                if let Ok(content) = String::from_utf8(plain) {
                    if let Some(ref q) = q_lower {
                        let hay =
                            format!("{} {} {} {}", title, category, tags, content).to_lowercase();
                        let matched = q.split_whitespace().all(|tok| hay.contains(tok));
                        if !matched {
                            continue;
                        }
                    }
                    results.push(MemoryEntry {
                        memory_id,
                        category,
                        title,
                        content,
                        tags,
                        created_at,
                        updated_at,
                    });
                }
            }
        }
        Ok(results)
    }

    pub fn delete_memory(&self, memory_id: &str) -> StorageResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM memory_entries WHERE memory_id = ?1",
            params![memory_id],
        )?;
        Ok(())
    }

    // --- User-Approved Local Folders ---

    pub fn add_approved_root(&self, path: &str, label: &str) -> StorageResult<ApprovedRoot> {
        let root_id = format!("rt-{}", uuid::Uuid::new_v4());
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO approved_roots (root_id, path, label)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(path) DO UPDATE SET label = excluded.label
            "#,
            params![root_id, path, label],
        )?;
        let out = conn.query_row(
            "SELECT root_id, path, label, added_at FROM approved_roots WHERE path = ?1",
            params![path],
            |row| {
                Ok(ApprovedRoot {
                    root_id: row.get(0)?,
                    path: row.get(1)?,
                    label: row.get(2)?,
                    added_at: row.get(3)?,
                })
            },
        )?;
        Ok(out)
    }

    pub fn list_approved_roots(&self) -> StorageResult<Vec<ApprovedRoot>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT root_id, path, label, added_at FROM approved_roots ORDER BY added_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ApprovedRoot {
                root_id: row.get(0)?,
                path: row.get(1)?,
                label: row.get(2)?,
                added_at: row.get(3)?,
            })
        })?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    pub fn remove_approved_root(&self, root_id: &str) -> StorageResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM approved_roots WHERE root_id = ?1",
            params![root_id],
        )?;
        Ok(())
    }

    // --- Assistant Action History & Decrypted Knowledge Search ---

    pub fn record_assistant_action(
        &self,
        intent_kind: &str,
        summary: &str,
        status: &str,
        detail_json: &str,
        requires_confirmation: bool,
    ) -> StorageResult<AssistantActionRecord> {
        let action_id = format!("act-{}", uuid::Uuid::new_v4());
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO assistant_actions (action_id, intent_kind, summary, status, detail_json, requires_confirmation)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![
                action_id,
                intent_kind,
                summary,
                status,
                detail_json,
                if requires_confirmation { 1 } else { 0 }
            ],
        )?;
        let rec = conn.query_row(
            r#"
            SELECT action_id, intent_kind, summary, status, detail_json, requires_confirmation, created_at
            FROM assistant_actions WHERE action_id = ?1
            "#,
            params![action_id],
            |row| {
                let req_conf: i64 = row.get(5)?;
                Ok(AssistantActionRecord {
                    action_id: row.get(0)?,
                    intent_kind: row.get(1)?,
                    summary: row.get(2)?,
                    status: row.get(3)?,
                    detail_json: row.get(4)?,
                    requires_confirmation: req_conf != 0,
                    created_at: row.get(6)?,
                })
            },
        )?;
        Ok(rec)
    }

    pub fn list_assistant_actions(
        &self,
        limit: usize,
    ) -> StorageResult<Vec<AssistantActionRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT action_id, intent_kind, summary, status, detail_json, requires_confirmation, created_at
            FROM assistant_actions
            ORDER BY created_at DESC
            LIMIT ?1
            "#,
        )?;
        let cap = limit.clamp(1, 100) as i64;
        let rows = stmt.query_map(params![cap], |row| {
            let req_conf: i64 = row.get(5)?;
            Ok(AssistantActionRecord {
                action_id: row.get(0)?,
                intent_kind: row.get(1)?,
                summary: row.get(2)?,
                status: row.get(3)?,
                detail_json: row.get(4)?,
                requires_confirmation: req_conf != 0,
                created_at: row.get(6)?,
            })
        })?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    pub fn search_messages(
        &self,
        query: &str,
        limit: usize,
    ) -> StorageResult<Vec<MessageSearchHit>> {
        let clean = query.trim().to_lowercase();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            r#"
            SELECT message_id, conversation_id, sender_type, content_encrypted, nonce, created_at
            FROM messages
            ORDER BY created_at DESC
            LIMIT 250
            "#,
        )?;
        let rows = stmt.query_map([], |row| {
            let message_id: String = row.get(0)?;
            let conversation_id: String = row.get(1)?;
            let sender_type: String = row.get(2)?;
            let encrypted: Vec<u8> = row.get(3)?;
            let nonce_vec: Vec<u8> = row.get(4)?;
            let created_at: String = row.get(5)?;
            Ok((
                message_id,
                conversation_id,
                sender_type,
                encrypted,
                nonce_vec,
                created_at,
            ))
        })?;

        let tokens: Vec<&str> = clean.split_whitespace().collect();
        let mut hits = Vec::new();
        for r in rows {
            let (message_id, conversation_id, sender_type, encrypted, nonce_vec, created_at) = r?;
            if nonce_vec.len() != 12 {
                continue;
            }
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&nonce_vec);
            if let Ok(plain) = self.crypto.decrypt(&encrypted, &nonce) {
                if let Ok(content) = String::from_utf8(plain) {
                    let lc = content.to_lowercase();
                    if tokens.iter().all(|tok| lc.contains(tok)) {
                        let snippet: String = content.chars().take(180).collect();
                        hits.push(MessageSearchHit {
                            message_id,
                            conversation_id,
                            sender_type,
                            snippet,
                            created_at,
                        });
                        if hits.len() >= limit.max(1) {
                            break;
                        }
                    }
                }
            }
        }
        Ok(hits)
    }
}
