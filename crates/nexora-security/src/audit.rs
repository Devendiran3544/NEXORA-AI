use crate::error::{SecurityError, SecurityResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry {
    pub log_id: u64,
    pub timestamp_utc: String,
    pub actor: String,
    pub action: String,
    pub resource: String,
    pub outcome: String, // "SUCCESS", "DENIED", "FAILURE"
    pub details_json: String,
    pub prev_hash: String,
    pub current_hash: String,
}

pub struct AuditLogger {
    last_hash: RwLock<String>,
    sequence_id: RwLock<u64>,
}

impl AuditLogger {
    pub const GENESIS_HASH: &'static str = "0000000000000000000000000000000000000000000000000000000000000000";

    pub fn new() -> Self {
        Self {
            last_hash: RwLock::new(Self::GENESIS_HASH.to_string()),
            sequence_id: RwLock::new(0),
        }
    }

    pub fn with_state(last_hash: String, sequence_id: u64) -> Self {
        Self {
            last_hash: RwLock::new(last_hash),
            sequence_id: RwLock::new(sequence_id),
        }
    }

    pub fn compute_hash(
        prev_hash: &str,
        timestamp: &str,
        actor: &str,
        action: &str,
        resource: &str,
        outcome: &str,
        details: &str,
    ) -> String {
        let mut hasher = Sha256::new();
        hasher.update(prev_hash.as_bytes());
        hasher.update(timestamp.as_bytes());
        hasher.update(actor.as_bytes());
        hasher.update(action.as_bytes());
        hasher.update(resource.as_bytes());
        hasher.update(outcome.as_bytes());
        hasher.update(details.as_bytes());
        hex::encode(hasher.finalize())
    }

    pub fn record(
        &self,
        actor: &str,
        action: &str,
        resource: &str,
        outcome: &str,
        details: &str,
    ) -> SecurityResult<AuditEntry> {
        let mut hash_guard = self.last_hash.write().map_err(|_| {
            SecurityError::CryptoError("Audit hash lock poisoned".to_string())
        })?;
        let mut seq_guard = self.sequence_id.write().map_err(|_| {
            SecurityError::CryptoError("Audit seq lock poisoned".to_string())
        })?;

        *seq_guard += 1;
        let log_id = *seq_guard;
        let timestamp_utc = chrono::Utc::now().to_rfc3339();
        let prev_hash = hash_guard.clone();

        let current_hash = Self::compute_hash(
            &prev_hash,
            &timestamp_utc,
            actor,
            action,
            resource,
            outcome,
            details,
        );

        *hash_guard = current_hash.clone();

        Ok(AuditEntry {
            log_id,
            timestamp_utc,
            actor: actor.to_string(),
            action: action.to_string(),
            resource: resource.to_string(),
            outcome: outcome.to_string(),
            details_json: details.to_string(),
            prev_hash,
            current_hash,
        })
    }

    pub fn verify_chain(entries: &[AuditEntry]) -> SecurityResult<bool> {
        let mut expected_prev = Self::GENESIS_HASH.to_string();

        for entry in entries {
            if entry.prev_hash != expected_prev {
                return Err(SecurityError::AuditTampering(format!(
                    "Hash mismatch at log_id {}: expected prev {}, found {}",
                    entry.log_id, expected_prev, entry.prev_hash
                )));
            }

            let computed = Self::compute_hash(
                &entry.prev_hash,
                &entry.timestamp_utc,
                &entry.actor,
                &entry.action,
                &entry.resource,
                &entry.outcome,
                &entry.details_json,
            );

            if computed != entry.current_hash {
                return Err(SecurityError::AuditTampering(format!(
                    "Tampered row at log_id {}: computed {}, recorded {}",
                    entry.log_id, computed, entry.current_hash
                )));
            }

            expected_prev = entry.current_hash.clone();
        }

        Ok(true)
    }
}

// Minimal hex encoding helper to avoid extra dependency
mod hex {
    pub fn encode<T: AsRef<[u8]>>(data: T) -> String {
        data.as_ref()
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect()
    }
}
