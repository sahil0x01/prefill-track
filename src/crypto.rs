use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use sha2::{Digest, Sha256};

use crate::config::random_bytes;

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("journal encryption failed")]
    Encrypt,
    #[error("journal decryption failed")]
    Decrypt,
    #[error("stored journal text is not valid UTF-8")]
    Utf8,
    #[error("stored journal nonce is invalid")]
    Nonce,
}

pub fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

pub fn hash_bytes(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn encrypt_journal(
    key: &[u8; 32],
    plaintext: &str,
) -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce_bytes = random_bytes::<12>();
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|_| CryptoError::Encrypt)?;
    Ok((nonce_bytes.to_vec(), ciphertext))
}

pub fn decrypt_journal(
    key: &[u8; 32],
    nonce: &[u8],
    ciphertext: &[u8],
) -> Result<String, CryptoError> {
    if nonce.len() != 12 {
        return Err(CryptoError::Nonce);
    }
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let plaintext = cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| CryptoError::Decrypt)?;
    String::from_utf8(plaintext).map_err(|_| CryptoError::Utf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_roundtrip_uses_a_fresh_nonce() {
        let key = [7u8; 32];
        let (nonce_a, cipher_a) = encrypt_journal(&key, "a private thought").unwrap();
        let (nonce_b, cipher_b) = encrypt_journal(&key, "a private thought").unwrap();
        assert_ne!(nonce_a, nonce_b);
        assert_ne!(cipher_a, cipher_b);
        assert_eq!(
            decrypt_journal(&key, &nonce_a, &cipher_a).unwrap(),
            "a private thought"
        );
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let key = [3u8; 32];
        let (nonce, mut cipher) = encrypt_journal(&key, "secret").unwrap();
        cipher[0] ^= 0xff;
        assert!(decrypt_journal(&key, &nonce, &cipher).is_err());
    }

    #[test]
    fn token_hash_is_stable() {
        assert_eq!(token_hash("abc"), token_hash("abc"));
        assert_ne!(token_hash("abc"), token_hash("abd"));
    }
}
