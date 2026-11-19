use crate::error::{AiError, AiResult};
use crate::provider::ChatMessage;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Json,
}

pub struct TokenEstimator;

impl TokenEstimator {
    /// BPE-approximate token count (~4 characters per token for English & code, + 4 tokens formatting overhead)
    pub fn estimate_tokens(text: &str) -> usize {
        let char_count = text.chars().count();
        if char_count == 0 {
            0
        } else {
            (char_count / 4).max(1)
        }
    }

    /// Estimates token usage for a sequence of chat messages including role wrappers
    pub fn estimate_messages_tokens(messages: &[ChatMessage]) -> usize {
        let mut total = 0;
        for msg in messages {
            total += Self::estimate_tokens(&msg.content) + 4; // role + structure overhead
        }
        total
    }
}

pub struct ContextManager;

impl ContextManager {
    /// Prunes and manages context history so it fits strictly within max_allowed_tokens
    pub fn fit_context(
        messages: &[ChatMessage],
        max_context_tokens: usize,
        reserved_completion_tokens: usize,
    ) -> AiResult<Vec<ChatMessage>> {
        let budget = max_context_tokens.saturating_sub(reserved_completion_tokens);
        if budget < 16 {
            return Err(AiError::TokenBudgetExceeded {
                requested: reserved_completion_tokens,
                available: max_context_tokens,
            });
        }

        if messages.is_empty() {
            return Ok(Vec::new());
        }

        let system_messages: Vec<ChatMessage> = messages
            .iter()
            .filter(|m| m.role == "system")
            .cloned()
            .collect();

        let non_system_messages: Vec<ChatMessage> = messages
            .iter()
            .filter(|m| m.role != "system")
            .cloned()
            .collect();

        let system_tokens = TokenEstimator::estimate_messages_tokens(&system_messages);
        if system_tokens >= budget {
            return Err(AiError::TokenBudgetExceeded {
                requested: system_tokens,
                available: budget,
            });
        }

        let remaining_budget = budget - system_tokens;
        let mut selected_reversed = Vec::new();
        let mut accumulated_tokens = 0;

        // Traverse backwards from the most recent user/assistant turns
        for msg in non_system_messages.iter().rev() {
            let msg_tokens = TokenEstimator::estimate_tokens(&msg.content) + 4;
            if accumulated_tokens + msg_tokens > remaining_budget {
                break;
            }
            accumulated_tokens += msg_tokens;
            selected_reversed.push(msg.clone());
        }

        selected_reversed.reverse();

        let mut final_context = system_messages;
        final_context.extend(selected_reversed);

        Ok(final_context)
    }

    /// Exports conversation messages into Markdown or JSON format
    pub fn export_conversation(
        title: &str,
        messages: &[(String, String, String, String)], // (id, sender, content, timestamp)
        format: ExportFormat,
    ) -> String {
        match format {
            ExportFormat::Markdown => {
                let mut md = format!("# Conversation Export: {}\n\n", title);
                md.push_str(&format!(
                    "*Exported from NEXORA AI at {}*\n\n---\n\n",
                    chrono::Utc::now().to_rfc3339()
                ));

                for (_, sender, content, time) in messages {
                    let role_display = if sender == "user" {
                        "👤 **User**"
                    } else if sender == "assistant" {
                        "🤖 **NEXORA AI**"
                    } else {
                        "⚙️ **System**"
                    };
                    md.push_str(&format!(
                        "### {} ({})\n\n{}\n\n---\n\n",
                        role_display, time, content
                    ));
                }
                md
            }
            ExportFormat::Json => {
                let export_obj = serde_json::json!({
                    "title": title,
                    "exported_at": chrono::Utc::now().to_rfc3339(),
                    "messages": messages.iter().map(|(id, sender, content, time)| {
                        serde_json::json!({
                            "id": id,
                            "sender": sender,
                            "content": content,
                            "timestamp": time,
                        })
                    }).collect::<Vec<_>>(),
                });
                serde_json::to_string_pretty(&export_obj).unwrap_or_default()
            }
        }
    }
}
