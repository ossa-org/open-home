use std::fmt::Write;

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use open_home_protocol::Failure;
use sha2::{Digest, Sha256};

use crate::{Outcome, invalid};

const NONCE_BYTES: usize = 12;

/// Hashes passwords, makes tokens and seals addresses with the key of this home.
#[derive(Clone)]
pub struct Secrets {
    cipher: ChaCha20Poly1305,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Secrets").finish_non_exhaustive()
    }
}

impl Secrets {
    pub const KEY_BYTES: usize = 32;

    pub fn new(key: &[u8; Self::KEY_BYTES]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new(&Key::from(*key)),
        }
    }

    pub fn random<const N: usize>() -> Outcome<[u8; N]> {
        let mut bytes = [0; N];
        getrandom::fill(&mut bytes).map_err(Failure::failed)?;
        Ok(bytes)
    }

    /// Something nobody can guess.
    pub fn token() -> Outcome<String> {
        Self::random::<32>().map(|bytes| hex(&bytes))
    }

    /// A short name that is not taken.
    pub fn id() -> Outcome<String> {
        Self::random::<8>().map(|bytes| hex(&bytes))
    }

    /// What is kept instead of a token.
    pub fn digest(token: &str) -> String {
        hex(&Sha256::digest(token.as_bytes()))
    }

    pub(crate) async fn hash(password: String) -> Outcome<String> {
        tokio::task::spawn_blocking(move || {
            Argon2::default()
                .hash_password(password.as_bytes())
                .map(|hash| hash.to_string())
                .map_err(Failure::failed)
        })
        .await
        .map_err(Failure::failed)?
    }

    pub(crate) async fn fits(password: String, hash: String) -> Outcome<bool> {
        tokio::task::spawn_blocking(move || {
            let hash = PasswordHash::new(&hash).map_err(Failure::failed)?;
            Ok(Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok())
        })
        .await
        .map_err(Failure::failed)?
    }

    pub(crate) fn seal(&self, text: &str) -> Outcome<String> {
        let nonce = Self::random::<NONCE_BYTES>()?;
        let sealed = self
            .cipher
            .encrypt(&Nonce::from(nonce), text.as_bytes())
            .map_err(Failure::failed)?;
        Ok(hex(&[nonce.as_slice(), &sealed].concat()))
    }

    pub(crate) fn unseal(&self, text: &str) -> Outcome<String> {
        let broken = || invalid("a saved address cannot be read with the key of this home");
        let bytes = unhex(text).ok_or_else(broken)?;
        let (nonce, sealed) = bytes
            .split_first_chunk::<NONCE_BYTES>()
            .ok_or_else(broken)?;
        let text = self
            .cipher
            .decrypt(&Nonce::from(*nonce), sealed)
            .map_err(|_| broken())?;
        String::from_utf8(text).map_err(|_| broken())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_address_opens_with_its_key_only() {
        let secrets = Secrets::new(&[7; 32]);
        let sealed = secrets.seal("postgres://u:secret@db/x").expect("seal");
        assert!(!sealed.contains("secret"));
        assert_eq!(
            secrets.unseal(&sealed).expect("open"),
            "postgres://u:secret@db/x"
        );
        assert!(Secrets::new(&[8; 32]).unseal(&sealed).is_err());
        assert!(secrets.unseal("zz").is_err());
    }

    #[tokio::test]
    async fn a_password_is_kept_as_a_hash() {
        let hash = Secrets::hash("correct horse".to_owned())
            .await
            .expect("hash");
        assert!(!hash.contains("horse"));
        assert!(
            Secrets::fits("correct horse".to_owned(), hash.clone())
                .await
                .expect("check")
        );
        assert!(
            !Secrets::fits("wrong".to_owned(), hash)
                .await
                .expect("check")
        );
    }
}
