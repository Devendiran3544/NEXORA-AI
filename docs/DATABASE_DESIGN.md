# NEXORA AI — Database Architecture & Cryptographic Schema Design

**Document ID:** SPEC-DATA-003  
**Revision:** 1.0.0 (Foundation Phase)  
**Status:** APPROVED FOR IMPLEMENTATION  
**Engine:** SQLite 3.46+ (via `rusqlite` with WAL Mode & Authenticated AES-256 Envelope Encryption)  
**Storage Location:** `%APPDATA%\NEXORA AI\data\nexora_vault.db`  

---

## 1. Storage Architecture Overview

The NEXORA AI persistence layer is engineered for zero-maintenance local operation, deterministic ACID transactional guarantees, and strong cryptographic protection for sensitive artifacts (conversations, credentials, telemetry, and audit logs).

### 1.1 Concurrency & Performance Configuration
To maximize throughput on the target AMD Ryzen 3 3300U quad-core APU without lock contention:
- **Journal Mode:** `PRAGMA journal_mode = WAL;` (Write-Ahead Logging allows concurrent readers alongside a single active writer).
- **Synchronization Level:** `PRAGMA synchronous = NORMAL;` (Ensures durability across crashes while avoiding fsync thrashing on SSDs).
- **Cache Size:** `PRAGMA cache_size = -8000;` (Allocates exactly 8 MB of RAM for in-memory page cache).
- **Busy Timeout:** `PRAGMA busy_timeout = 5000;` (Waits up to 5000 ms before returning `SQLITE_BUSY`).
- **Foreign Key Enforcement:** `PRAGMA foreign_keys = ON;` (Strict referential integrity).

### 1.2 Cryptographic Defense-in-Depth (Envelope Encryption)
NEXORA AI implements an application-tier envelope encryption architecture:
1. **Master Key Derivation:** Master key is protected using Windows DPAPI (`CryptProtectData`) tied to the local user's Windows security descriptor.
2. **Field-Level Sensitive Encryption:** High-risk columns (`content_encrypted` in messages, `value` in secrets configuration) are encrypted with **AES-256-GCM** using unique 96-bit nonces before touching disk.
3. **Tamper-Evident Audit Chain:** Each row in `audit_log` stores `prev_hash` and `current_hash` using **SHA-256**, forming a local cryptographic blockchain to detect unauthorized tampering or row deletions.

---

## 2. Entity-Relationship Schema

```
+---------------------+           +------------------------+
|   conversations     | 1       N |        messages        |
|---------------------|-----------|------------------------|
| conversation_id PK  |           | message_id PK          |
| title               |           | conversation_id FK     |
| provider_id FK      |           | sender_type            |
| model_name          |           | content_encrypted      |
| created_at          |           | nonce                  |
| updated_at          |           | tokens_in / tokens_out |
+---------------------+           +------------------------+
           | 1
           |
           | N
+---------------------+           +------------------------+
|    ai_providers     |           |     module_registry    |
|---------------------|           |------------------------|
| provider_id PK      |           | module_id PK           |
| provider_type       |           | name                   |
| name                |           | version                |
| endpoint_url        |           | status                 |
| is_enabled          |           | manifest_json          |
+---------------------+           +------------------------+
                                               | 1
                                               |
                                               | N
                                  +------------------------+
                                  |   permissions_matrix   |
                                  |------------------------|
                                  | permission_id PK       |
                                  | module_id FK           |
                                  | capability             |
                                  | granted_by             |
                                  | granted_at             |
                                  +------------------------+
```

---

## 3. Detailed DDL Specifications

```sql
-- 1. Schema Versioning & Migrations
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    checksum TEXT NOT NULL
);

-- 2. Secure Application Configuration
CREATE TABLE IF NOT EXISTS app_configuration (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    value_type TEXT NOT NULL CHECK (value_type IN ('string', 'integer', 'boolean', 'json')),
    is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
    nonce TEXT,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
);

-- 3. AI Module Registry
CREATE TABLE IF NOT EXISTS module_registry (
    module_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('registered', 'active', 'disabled', 'quarantined', 'failed')),
    manifest_json TEXT NOT NULL,
    installed_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
);

-- 4. Module Permissions Matrix
CREATE TABLE IF NOT EXISTS permissions_matrix (
    permission_id TEXT PRIMARY KEY,
    module_id TEXT NOT NULL,
    capability TEXT NOT NULL,
    granted_by TEXT NOT NULL CHECK (granted_by IN ('user', 'system_default')),
    granted_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    expires_at TEXT,
    FOREIGN KEY (module_id) REFERENCES module_registry(module_id) ON DELETE CASCADE,
    UNIQUE (module_id, capability)
);

-- 5. AI Provider Configuration
CREATE TABLE IF NOT EXISTS ai_providers (
    provider_id TEXT PRIMARY KEY,
    provider_type TEXT NOT NULL CHECK (provider_type IN ('local_sidecar', 'openai', 'anthropic', 'gemini', 'custom_rest')),
    name TEXT NOT NULL,
    endpoint_url TEXT,
    is_enabled INTEGER NOT NULL DEFAULT 1 CHECK (is_enabled IN (0, 1)),
    priority INTEGER NOT NULL DEFAULT 100,
    config_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc'))
);

-- 6. User Conversations
CREATE TABLE IF NOT EXISTS conversations (
    conversation_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    provider_id TEXT,
    model_name TEXT NOT NULL,
    is_archived INTEGER NOT NULL DEFAULT 0 CHECK (is_archived IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    FOREIGN KEY (provider_id) REFERENCES ai_providers(provider_id) ON DELETE SET NULL
);

-- 7. Secure Conversation Messages (Payloads Encrypted)
CREATE TABLE IF NOT EXISTS messages (
    message_id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    sender_type TEXT NOT NULL CHECK (sender_type IN ('user', 'assistant', 'system')),
    content_encrypted BLOB NOT NULL,
    nonce BLOB NOT NULL,
    tokens_in INTEGER NOT NULL DEFAULT 0,
    tokens_out INTEGER NOT NULL DEFAULT 0,
    latency_ms INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    FOREIGN KEY (conversation_id) REFERENCES conversations(conversation_id) ON DELETE CASCADE
);

-- 8. Tamper-Evident Security Audit Log
CREATE TABLE IF NOT EXISTS audit_log (
    log_id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    resource TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('SUCCESS', 'DENIED', 'FAILURE')),
    details_json TEXT NOT NULL DEFAULT '{}',
    prev_hash TEXT NOT NULL,
    current_hash TEXT NOT NULL
);

-- 9. System Telemetry & Resource Logs
CREATE TABLE IF NOT EXISTS telemetry_snapshots (
    snapshot_id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL DEFAULT (datetime('now', 'utc')),
    cpu_usage_pct REAL NOT NULL,
    ram_used_mb INTEGER NOT NULL,
    ram_free_mb INTEGER NOT NULL,
    active_modules_count INTEGER NOT NULL
);
```

---

## 4. Indexing & Optimization Strategy

```sql
CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id, created_at ASC);
CREATE INDEX IF NOT EXISTS idx_conversations_updated ON conversations(updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_permissions_module ON permissions_matrix(module_id);
CREATE INDEX IF NOT EXISTS idx_audit_log_timestamp ON audit_log(timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_audit_hash_chain ON audit_log(current_hash);
CREATE INDEX IF NOT EXISTS idx_telemetry_timestamp ON telemetry_snapshots(timestamp DESC);
```

---

## 5. Migration & Backup Policy

- **Deterministic Upgrades:** Schema migrations are strictly forward-only and executed within an immediate SQLite transaction (`BEGIN IMMEDIATE`).
- **Checksum Verification:** Every migration file has an SHA-256 hash verified against `schema_migrations.checksum` to prevent unauthorized out-of-band schema tampering.
- **Atomic Online Backups:** The database utilizes SQLite's online backup API (`sqlite3_backup_init`) to generate automated encrypted backups into `%APPDATA%\NEXORA AI\backups\` prior to applying any schema alteration.
