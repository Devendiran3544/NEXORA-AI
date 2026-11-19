use crate::error::{SecurityError, SecurityResult};

pub struct InputValidator;

impl InputValidator {
    pub const MAX_PROMPT_LENGTH: usize = 32_768;
    pub const MAX_ID_LENGTH: usize = 128;

    pub fn validate_identifier(id: &str) -> SecurityResult<()> {
        if id.is_empty() || id.len() > Self::MAX_ID_LENGTH {
            return Err(SecurityError::InputValidation(
                "Identifier must be between 1 and 128 characters".to_string(),
            ));
        }

        // Only alphanumeric, dot, underscore, dash
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
            return Err(SecurityError::InputValidation(
                "Identifier contains invalid characters (allowed: [a-zA-Z0-9._-])".to_string(),
            ));
        }

        Ok(())
    }

    pub fn validate_prompt(prompt: &str) -> SecurityResult<()> {
        if prompt.trim().is_empty() {
            return Err(SecurityError::InputValidation(
                "Prompt content cannot be empty".to_string(),
            ));
        }

        if prompt.len() > Self::MAX_PROMPT_LENGTH {
            return Err(SecurityError::InputValidation(format!(
                "Prompt exceeds maximum character limit of {}",
                Self::MAX_PROMPT_LENGTH
            )));
        }

        // Check for null bytes which could exploit C-FFI layers
        if prompt.contains('\0') {
            return Err(SecurityError::InputValidation(
                "Prompt contains forbidden null byte".to_string(),
            ));
        }

        Ok(())
    }

    pub fn sanitize_path_traversal(path: &str) -> SecurityResult<()> {
        if path.contains("..") || path.contains("./") || path.contains(".\\") {
            return Err(SecurityError::InputValidation(
                "Path traversal sequences ('..') are strictly prohibited".to_string(),
            ));
        }
        Ok(())
    }
}
