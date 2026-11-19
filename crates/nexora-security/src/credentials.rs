use crate::error::{SecurityError, SecurityResult};
use zeroize::{Zeroize, Zeroizing};

pub struct CredentialVault;

impl CredentialVault {
    const TARGET_PREFIX: &'static str = "NEXORA_AI_";

    fn target_name(provider_id: &str) -> String {
        format!("{}{}", Self::TARGET_PREFIX, provider_id.to_uppercase())
    }

    #[cfg(target_os = "windows")]
    pub fn store_secret(provider_id: &str, secret: &str) -> SecurityResult<()> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Security::Credentials::{
            CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        };

        let target_wide: Vec<u16> = OsStr::new(&Self::target_name(provider_id))
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let secret_bytes = secret.as_bytes();

        let credential = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_wide.as_ptr() as *mut u16,
            Comment: std::ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: secret_bytes.len() as u32,
            CredentialBlob: secret_bytes.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: std::ptr::null_mut(),
        };

        let success = unsafe { CredWriteW(&credential, 0) };
        if success != 0 {
            Ok(())
        } else {
            Err(SecurityError::WinCredError(
                "CredWriteW failed to persist credential".to_string(),
            ))
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn store_secret(_provider_id: &str, _secret: &str) -> SecurityResult<()> {
        Ok(())
    }

    #[cfg(target_os = "windows")]
    pub fn read_secret(provider_id: &str) -> SecurityResult<Zeroizing<String>> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Security::Credentials::{
            CredFree, CredReadW, PCREDENTIALW, CRED_TYPE_GENERIC,
        };

        let target_wide: Vec<u16> = OsStr::new(&Self::target_name(provider_id))
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut p_cred: PCREDENTIALW = std::ptr::null_mut();

        let success = unsafe {
            CredReadW(
                target_wide.as_ptr(),
                CRED_TYPE_GENERIC,
                0,
                &mut p_cred,
            )
        };

        if success != 0 && !p_cred.is_null() {
            let cred = unsafe { &*p_cred };
            let blob_slice = unsafe {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            };

            let secret_str = match std::str::from_utf8(blob_slice) {
                Ok(s) => s.to_string(),
                Err(_) => {
                    unsafe { CredFree(p_cred as *mut _) };
                    return Err(SecurityError::CryptoError("Credential bytes not valid UTF-8".to_string()));
                }
            };

            unsafe { CredFree(p_cred as *mut _) };
            Ok(Zeroizing::new(secret_str))
        } else {
            Err(SecurityError::CredentialNotFound(format!(
                "No credentials stored for provider '{}'",
                provider_id
            )))
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn read_secret(provider_id: &str) -> SecurityResult<Zeroizing<String>> {
        Err(SecurityError::CredentialNotFound(format!(
            "No credentials stored for provider '{}'",
            provider_id
        )))
    }

    #[cfg(target_os = "windows")]
    pub fn delete_secret(provider_id: &str) -> SecurityResult<()> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};

        let target_wide: Vec<u16> = OsStr::new(&Self::target_name(provider_id))
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let success = unsafe { CredDeleteW(target_wide.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if success != 0 {
            Ok(())
        } else {
            Err(SecurityError::WinCredError(
                "CredDeleteW failed to delete credential".to_string(),
            ))
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn delete_secret(_provider_id: &str) -> SecurityResult<()> {
        Ok(())
    }
}
