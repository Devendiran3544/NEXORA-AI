use crate::error::StorageResult;
use rusqlite::Connection;
use tracing::info;

pub struct MigrationManager;

impl MigrationManager {
    const INITIAL_SCHEMA_VERSION: i64 = 1;
    const ASSISTANT_SCHEMA_VERSION: i64 = 2;

    pub fn apply_migrations(conn: &mut Connection) -> StorageResult<()> {
        // Enforce SQLite pragmas for high performance and durability on AMD 3300U
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;
            "#,
        )?;

        // Ensure migrations table exists
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                checksum TEXT NOT NULL
            );
            "#,
            [],
        )?;

        let current_version: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        if current_version < Self::INITIAL_SCHEMA_VERSION {
            info!("Applying Migration v1: Initial NEXORA AI Schema...");
            let tx = conn.transaction()?;

            tx.execute_batch(
                r#"
                -- App Configuration Table
                CREATE TABLE IF NOT EXISTS app_configuration (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL,
                    value_type TEXT NOT NULL CHECK (value_type IN ('string', 'integer', 'boolean', 'json')),
                    is_secret INTEGER NOT NULL DEFAULT 0,
                    nonce TEXT,
                    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
                );

                -- Module Registry Table
                CREATE TABLE IF NOT EXISTS module_registry (
                    module_id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    version TEXT NOT NULL,
                    status TEXT NOT NULL,
                    manifest_json TEXT NOT NULL,
                    installed_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
                );

                -- Permissions Matrix Table
                CREATE TABLE IF NOT EXISTS permissions_matrix (
                    permission_id TEXT PRIMARY KEY,
                    module_id TEXT NOT NULL,
                    capability TEXT NOT NULL,
                    granted_by TEXT NOT NULL,
                    granted_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    expires_at TEXT,
                    FOREIGN KEY (module_id) REFERENCES module_registry(module_id) ON DELETE CASCADE,
                    UNIQUE (module_id, capability)
                );

                -- AI Providers Table
                CREATE TABLE IF NOT EXISTS ai_providers (
                    provider_id TEXT PRIMARY KEY,
                    provider_type TEXT NOT NULL,
                    name TEXT NOT NULL,
                    endpoint_url TEXT,
                    is_enabled INTEGER NOT NULL DEFAULT 1,
                    priority INTEGER NOT NULL DEFAULT 100,
                    config_json TEXT NOT NULL DEFAULT '{}',
                    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
                );

                -- Seed default supported AI providers
                INSERT OR IGNORE INTO ai_providers (provider_id, provider_type, name, endpoint_url) VALUES
                ('local_sidecar', 'local', 'NEXORA Edge Engine', 'http://127.0.0.1:8080'),
                ('openai', 'cloud', 'OpenAI', 'https://api.openai.com/v1'),
                ('gemini', 'cloud', 'Google Gemini', 'https://generativelanguage.googleapis.com'),
                ('anthropic', 'cloud', 'Anthropic Claude', 'https://api.anthropic.com/v1');

                -- Conversations Table
                CREATE TABLE IF NOT EXISTS conversations (
                    conversation_id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    provider_id TEXT,
                    model_name TEXT NOT NULL,
                    is_archived INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    FOREIGN KEY (provider_id) REFERENCES ai_providers(provider_id) ON DELETE SET NULL
                );

                -- Messages Table (with authenticated encryption fields)
                CREATE TABLE IF NOT EXISTS messages (
                    message_id TEXT PRIMARY KEY,
                    conversation_id TEXT NOT NULL,
                    sender_type TEXT NOT NULL,
                    content_encrypted BLOB NOT NULL,
                    nonce BLOB NOT NULL,
                    tokens_in INTEGER NOT NULL DEFAULT 0,
                    tokens_out INTEGER NOT NULL DEFAULT 0,
                    latency_ms INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    FOREIGN KEY (conversation_id) REFERENCES conversations(conversation_id) ON DELETE CASCADE
                );

                -- Tamper-Evident Audit Log Table
                CREATE TABLE IF NOT EXISTS audit_log (
                    log_id INTEGER PRIMARY KEY AUTOINCREMENT,
                    timestamp TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    actor TEXT NOT NULL,
                    action TEXT NOT NULL,
                    resource TEXT NOT NULL,
                    outcome TEXT NOT NULL,
                    details_json TEXT NOT NULL DEFAULT '{}',
                    prev_hash TEXT NOT NULL,
                    current_hash TEXT NOT NULL
                );

                -- Telemetry Snapshots Table
                CREATE TABLE IF NOT EXISTS telemetry_snapshots (
                    snapshot_id INTEGER PRIMARY KEY AUTOINCREMENT,
                    timestamp TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    cpu_usage_pct REAL NOT NULL,
                    ram_used_mb INTEGER NOT NULL,
                    ram_free_mb INTEGER NOT NULL,
                    active_modules_count INTEGER NOT NULL
                );

                -- Indexes for fast query resolution
                CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id, created_at ASC);
                CREATE INDEX IF NOT EXISTS idx_conversations_updated ON conversations(updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_permissions_module ON permissions_matrix(module_id);
                CREATE INDEX IF NOT EXISTS idx_audit_log_timestamp ON audit_log(timestamp DESC);
                "#,
            )?;

            tx.execute(
                "INSERT INTO schema_migrations (version, name, checksum) VALUES (?1, ?2, ?3)",
                (
                    Self::INITIAL_SCHEMA_VERSION,
                    "initial_nexora_schema",
                    "c84a0d9b4f2e1a3b5c7d9e8f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b",
                ),
            )?;

            tx.commit()?;
            info!("Migration v1 applied successfully.");
        }

        if current_version < Self::ASSISTANT_SCHEMA_VERSION {
            info!("Applying Migration v2: Tasks, Encrypted Memory, Approved Roots & Action History...");
            let tx = conn.transaction()?;
            tx.execute_batch(
                r#"
                -- Assistant Tasks & Reminders Table
                CREATE TABLE IF NOT EXISTS assistant_tasks (
                    task_id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    notes TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'completed', 'cancelled')),
                    priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high')),
                    due_at TEXT,
                    source TEXT NOT NULL DEFAULT 'manual',
                    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    completed_at TEXT
                );

                -- Encrypted Personal Knowledge & Preference Memory Table
                CREATE TABLE IF NOT EXISTS memory_entries (
                    memory_id TEXT PRIMARY KEY,
                    category TEXT NOT NULL DEFAULT 'note',
                    title TEXT NOT NULL,
                    content_encrypted BLOB NOT NULL,
                    nonce BLOB NOT NULL,
                    tags TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
                );

                -- User-Approved Local Workspace Roots
                CREATE TABLE IF NOT EXISTS approved_roots (
                    root_id TEXT PRIMARY KEY,
                    path TEXT NOT NULL UNIQUE,
                    label TEXT NOT NULL,
                    added_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
                );

                -- Assistant Task & Windows Automation Action History
                CREATE TABLE IF NOT EXISTS assistant_actions (
                    action_id TEXT PRIMARY KEY,
                    intent_kind TEXT NOT NULL,
                    summary TEXT NOT NULL,
                    status TEXT NOT NULL,
                    detail_json TEXT NOT NULL DEFAULT '{}',
                    requires_confirmation INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
                );

                CREATE INDEX IF NOT EXISTS idx_tasks_status ON assistant_tasks(status, created_at DESC);
                CREATE INDEX IF NOT EXISTS idx_memory_updated ON memory_entries(updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_actions_created ON assistant_actions(created_at DESC);
                "#,
            )?;

            tx.execute(
                "INSERT INTO schema_migrations (version, name, checksum) VALUES (?1, ?2, ?3)",
                (
                    Self::ASSISTANT_SCHEMA_VERSION,
                    "assistant_tasks_memory_roots_actions",
                    "a19f03c4e2d8b7c6a5f4e3d2c1b0a9f8e7d6c5b4a3f2e1d0c9b8a7f6e5d4c3b2",
                ),
            )?;

            tx.commit()?;
            info!("Migration v2 applied successfully.");
        }

        Ok(())
    }
}
