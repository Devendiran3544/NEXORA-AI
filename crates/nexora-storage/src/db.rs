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
}
