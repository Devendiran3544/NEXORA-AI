use crate::error::{StorageError, StorageResult};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};

pub struct StorageCrypto {
    cipher: Aes256Gcm,
}

impl StorageCrypto {
    pub fn new(key: &[u8; 32]) -> Self {
        let cipher = Aes256Gcm::new_from_slice(key)
            .expect("Valid 32-byte AES key");
        Self { cipher }
    }

    pub fn encrypt(&self, plaintext: &[u8], nonce_bytes: &[u8; 12]) -> StorageResult<Vec<u8>> {
        let nonce = Nonce::from_slice(nonce_bytes);
        self.cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| StorageError::CryptoError(format!("Encryption failed: {}", e)))
    }

    pub fn decrypt(&self, ciphertext: &[u8], nonce_bytes: &[u8; 12]) -> StorageResult<Vec<u8>> {
        let nonce = Nonce::from_slice(nonce_bytes);
        self.cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| StorageError::CryptoError(format!("Decryption failed: {}", e)))
    }
}
