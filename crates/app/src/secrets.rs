use std::fmt::Write;

use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::Aead;
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use hmac::{Hmac, KeyInit as _, Mac};
use open_home_protocol::Failure;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::{Outcome, invalid};

const NONCE_BYTES: usize = 12;
const HASH_KIB: u32 = 64 * 1024;
const HASH_PASSES: u32 = 3;
const HASH_LANES: u32 = 1;
const HASHES_AT_ONCE: usize = 2;

/// Each hash takes a lot of memory on purpose, so only a few are made at a time.
static HASHING: Semaphore = Semaphore::const_new(HASHES_AT_ONCE);

/// Hashes passwords, makes tokens and seals addresses with the key of this home.
#[derive(Clone)]
pub struct Secrets {
    cipher: ChaCha20Poly1305,
    stamps: Hmac<Sha256>,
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
            stamps: stamps_of(key),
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
        Self::slowly(move || {
            hasher()?
                .hash_password(password.as_bytes())
                .map(|hash| hash.to_string())
                .map_err(Failure::failed)
        })
        .await
    }

    pub(crate) async fn fits(password: String, hash: String) -> Outcome<bool> {
        Self::slowly(move || {
            let hash = PasswordHash::new(&hash).map_err(Failure::failed)?;
            Ok(hasher()?
                .verify_password(password.as_bytes(), &hash)
                .is_ok())
        })
        .await
    }

    async fn slowly<T: Send + 'static>(
        work: impl FnOnce() -> Outcome<T> + Send + 'static,
    ) -> Outcome<T> {
        let _turn = HASHING.acquire().await.map_err(Failure::failed)?;
        let done = tokio::task::spawn_blocking(work).await;
        done.map_err(Failure::failed)?
    }

    /// Whether a hash was made when less work was asked for.
    pub(crate) fn is_dated(hash: &str) -> bool {
        let cost = format!("m={HASH_KIB},t={HASH_PASSES},p={HASH_LANES}");
        !hash.split('$').any(|part| part == cost)
    }

    /// A stamp that only this home can put on a text.
    pub(crate) fn stamp(&self, text: &str) -> String {
        hex(&self
            .stamps
            .clone()
            .chain_update(text)
            .finalize()
            .into_bytes())
    }

    pub(crate) fn is_stamped(&self, text: &str, stamp: &str) -> bool {
        unhex(stamp).is_some_and(|stamp| {
            let made = self.stamps.clone().chain_update(text);
            made.verify_slice(&stamp).is_ok()
        })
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

fn hasher() -> Outcome<Argon2<'static>> {
    let cost = Params::new(HASH_KIB, HASH_PASSES, HASH_LANES, None).map_err(Failure::failed)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, cost))
}

/// Stamps have a key of their own, made from the key of the home.
fn stamps_of(key: &[u8; Secrets::KEY_BYTES]) -> Hmac<Sha256> {
    let whole = keyed(key).chain_update("stamps").finalize();
    keyed(&whole.into_bytes().into())
}

fn keyed(key: &[u8; Secrets::KEY_BYTES]) -> Hmac<Sha256> {
    let mut block = [0; 64];
    block[..key.len()].copy_from_slice(key);
    Hmac::new(&block.into())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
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

    #[tokio::test]
    async fn a_hash_from_before_is_made_again() {
        let dated = Argon2::default().hash_password(b"old").expect("hash");
        let dated = dated.to_string();
        assert!(Secrets::is_dated(&dated));
        assert!(Secrets::fits("old".to_owned(), dated).await.expect("fits"));
        let hash = Secrets::hash("old".to_owned()).await.expect("hash");
        assert!(!Secrets::is_dated(&hash), "{hash}");
    }

    #[test]
    fn a_stamp_belongs_to_one_text_and_one_home() {
        let secrets = Secrets::new(&[7; 32]);
        let stamp = secrets.stamp("ala");
        assert!(secrets.is_stamped("ala", &stamp));
        assert!(!secrets.is_stamped("ola", &stamp));
        assert!(!secrets.is_stamped("ala", ""));
        assert!(!Secrets::new(&[8; 32]).is_stamped("ala", &stamp));
    }
}
