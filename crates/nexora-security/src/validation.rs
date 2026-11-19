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

        // Disallow executable binary / script extensions
        let lower = id.to_ascii_lowercase();
        if lower.ends_with(".exe")
            || lower.ends_with(".bat")
            || lower.ends_with(".cmd")
            || lower.ends_with(".com")
            || lower.ends_with(".ps1")
            || lower.ends_with(".vbs")
            || lower.ends_with(".msi")
            || lower.ends_with(".dll")
        {
            return Err(SecurityError::InputValidation(
                "Identifier cannot end with executable extension".to_string(),
            ));
        }

        // Only alphanumeric, dot, underscore, dash
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
        {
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
        if path.is_empty() {
            return Err(SecurityError::InputValidation(
                "Path cannot be empty".to_string(),
            ));
        }

        // Null byte check
        if path.contains('\0') {
            return Err(SecurityError::InputValidation(
                "Path contains forbidden null byte".to_string(),
            ));
        }

        // Directory traversal check
        if path.contains("..") || path.contains("./") || path.contains(".\\") {
            return Err(SecurityError::InputValidation(
                "Path traversal sequences ('..') are strictly prohibited".to_string(),
            ));
        }

        // URL encoded traversal checks (%2e, %2f, %5c)
        let lower = path.to_lowercase();
        if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
            return Err(SecurityError::InputValidation(
                "URL encoded path traversal sequences are strictly prohibited".to_string(),
            ));
        }

        // Prohibit remote SMB / UNC network paths (e.g. \\attacker\share or //attacker/share)
        if path.starts_with(r"\\") || path.starts_with("//") {
            return Err(SecurityError::InputValidation(
                "Remote UNC and network share paths are strictly prohibited".to_string(),
            ));
        }

        // Prohibit Windows DOS reserved device names
        let dos_devices = [
            "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
            "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
        ];
        let segments: Vec<&str> = path.split(&['/', '\\'][..]).collect();
        for seg in segments {
            let seg_stem = seg.split('.').next().unwrap_or("").to_lowercase();
            if dos_devices.contains(&seg_stem.as_str()) {
                return Err(SecurityError::InputValidation(format!(
                    "Path component '{}' references a forbidden Windows DOS device",
                    seg
                )));
            }
        }

        Ok(())
    }
}
