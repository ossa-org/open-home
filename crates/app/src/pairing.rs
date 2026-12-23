//! The texts, hashes and signatures of the protocol in `docs/devices.md`. Everything here is a
//! pure function of its arguments, so a client in any language can reproduce it.

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::secrets::{hex, unhex};

pub(crate) const COMMIT: &str = "open-home commit 1";
pub(crate) const PAIR: &str = "open-home pair 1";
pub(crate) const JOIN: &str = "open-home join 1";
pub(crate) const CODE: &str = "open-home code 1";
pub(crate) const HELLO: &str = "open-home hello 1";
pub(crate) const SESSION: &str = "open-home session 1";

const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The parts of a text that is hashed or signed: ASCII lines, none at the end.
pub(crate) fn text(parts: &[&str]) -> String {
    parts.join("\n")
}

/// The SHA-256 of a text, as lower-case hex.
pub(crate) fn digest(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// What a device promises before it sees the nonce of the home.
pub(crate) fn commitment(key: &str, nonce: &str) -> String {
    digest(&text(&[COMMIT, key, nonce]))
}

/// The six symbols that the device shows and the person types: the first 30 bits of a hash that
/// covers both keys and both nonces.
pub(crate) fn code(key: &str, home: &str, device_nonce: &str, home_nonce: &str) -> String {
    let hash = Sha256::digest(text(&[CODE, key, home, device_nonce, home_nonce]).as_bytes());
    let bits = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) >> 2;
    (0..6)
        .rev()
        .map(|at| char::from(SYMBOLS[((bits >> (5 * at)) & 31) as usize]))
        .collect()
}

/// What a person typed, in the shape that `code` makes: case, spaces and dashes do not matter, O
/// is 0, and I and L are 1.
pub(crate) fn typed(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_whitespace() && *letter != '-')
        .map(|letter| match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

/// Bytes from exactly `2 * N` lower-case hex digits.
pub(crate) fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    let is_hex = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !is_hex || text.len() != 2 * N {
        return None;
    }
    unhex(text)?.try_into().ok()
}

/// A compressed point of the curve, as hex, that really is one.
pub(crate) fn key_of(text: &str) -> Option<VerifyingKey> {
    let point = bytes::<33>(text).filter(|point| matches!(point[0], 2 | 3))?;
    VerifyingKey::from_sec1_bytes(&point).ok()
}

/// Whether `signature` is the signature of `key` over `message`.
pub(crate) fn is_signed(key: &VerifyingKey, message: &str, signature: &str) -> bool {
    let Some(signature) = bytes::<64>(signature) else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(&signature) else {
        return false;
    };
    key.verify(message.as_bytes(), &signature).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;

    const DEVICE: [u8; 32] = [0x11; 32];
    const HOME: [u8; 32] = [0x22; 32];
    const NONCE_DEVICE: [u8; 32] = [0x33; 32];
    const NONCE_HOME: [u8; 32] = [0x44; 32];
    const NONCE_HELLO: [u8; 32] = [0x55; 32];
    const TICKET: &str = "7469636b6574";
    const PASS: &str = "70617373";
    const NAME: &str = "Pocket";
    const CERTIFICATES: &str = "aa11,bb22";

    fn public(secret: &[u8; 32]) -> String {
        let key = SigningKey::from_slice(secret).expect("key");
        hex(key.verifying_key().to_sec1_point(true).as_bytes())
    }

    fn signed(secret: &[u8; 32], message: &str) -> String {
        let key = SigningKey::from_slice(secret).expect("key");
        let signature: Signature = key.sign(message.as_bytes());
        hex(&signature.to_bytes())
    }

    #[test]
    fn the_vectors_of_the_protocol_document_come_out() {
        let (device, home) = (public(&DEVICE), public(&HOME));
        let (nonce_device, nonce_home) = (hex(&NONCE_DEVICE), hex(&NONCE_HOME));
        let commit = commitment(&device, &nonce_device);
        let ticket = digest(TICKET);
        let pair = text(&[PAIR, &commit, &nonce_home, CERTIFICATES, &ticket]);
        let join = text(&[JOIN, &home, &ticket, &digest(NAME)]);
        let hello = text(&[HELLO, &hex(&NONCE_HELLO), CERTIFICATES, &digest(PASS)]);
        let session = text(&[SESSION, &home, &digest(PASS)]);
        let got = [
            ("device key", device.clone()),
            ("home key", home.clone()),
            ("commitment", commit),
            ("code", code(&device, &home, &nonce_device, &nonce_home)),
            ("ticket digest", ticket),
            ("name digest", digest(NAME)),
            ("pair signature", signed(&HOME, &pair)),
            ("join signature", signed(&DEVICE, &join)),
            ("hello signature", signed(&HOME, &hello)),
            ("session signature", signed(&DEVICE, &session)),
        ];
        let got: String = got.iter().map(|(n, v)| format!("{n}: {v}\n")).collect();
        let document = include_str!("../../../docs/devices.md");
        assert!(document.contains(&got), "{got}");
    }

    #[test]
    fn a_typed_code_is_forgiving_and_a_hex_text_is_not() {
        assert_eq!(typed(" 7k4-m2p "), "7K4M2P");
        assert_eq!(typed("oIl0"), "0110");
        assert_eq!(bytes::<2>("00ff"), Some([0, 255]));
        assert_eq!(bytes::<2>("00FF"), None);
        assert_eq!(bytes::<2>("00f"), None);
        assert_eq!(bytes::<2>("00ffff"), None);
        assert_eq!(bytes::<1>("+1"), None);
        assert!(key_of(&public(&DEVICE)).is_some());
        assert!(key_of(&"05".repeat(33)).is_none());
        let compact = format!("05{}", &public(&DEVICE)[2..]);
        assert!(key_of(&compact).is_none(), "only compressed points");
        assert!(key_of("").is_none());
        let key = key_of(&public(&DEVICE)).expect("key");
        let signature = signed(&DEVICE, "a");
        assert!(is_signed(&key, "a", &signature));
        assert!(!is_signed(&key, "b", &signature));
        assert!(!is_signed(&key, "a", &"00".repeat(64)));
        assert!(!is_signed(&key, "a", "00"));
        let mut symbols: Vec<_> = (0..64)
            .map(|at| code("k", "h", &format!("{at:064}"), "n"))
            .collect();
        assert!(symbols.iter().all(|code| code.len() == 6));
        symbols.sort();
        symbols.dedup();
        assert!(symbols.len() > 60);
    }
}
