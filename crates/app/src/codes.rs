use data_encoding::{BASE32_NOPAD, Encoding, Specification};
use hmac::{Hmac, KeyInit, Mac};
use open_home_protocol::Failure;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sha1::Sha1;

use crate::{Outcome, Secrets};

const STEP_SECONDS: i64 = 30;
const DIGITS: usize = 6;
const SECRET_BYTES: usize = 20;
const RECOVERY_CODES: usize = 10;
const RECOVERY_BYTES: usize = 10;
const ISSUER: &str = "Open Home";

/// The secret that an authenticator app and the portal share.
pub(crate) fn new_secret() -> Outcome<String> {
    Secrets::random::<SECRET_BYTES>().map(|bytes| BASE32_NOPAD.encode(&bytes))
}

/// The address that an authenticator app reads from a QR code.
pub(crate) fn address_of(name: &str, secret: &str) -> String {
    let safe = |text| utf8_percent_encode(text, NON_ALPHANUMERIC).to_string();
    let (issuer, name) = (safe(ISSUER), safe(name));
    format!("otpauth://totp/{issuer}:{name}?secret={secret}&issuer={issuer}")
}

/// The moment a code belongs to, when it is right and newer than the last one that was used. The
/// clock of a phone may be one step off.
pub(crate) fn moment_of(secret: &str, code: &str, now: i64, last: i64) -> Option<i64> {
    let secret = BASE32_NOPAD.decode(secret.as_bytes()).ok()?;
    let code: String = code.split_whitespace().collect();
    if code.len() != DIGITS {
        return None;
    }
    let step = now / STEP_SECONDS;
    (step - 1..=step + 1)
        .filter(|step| *step > last)
        .find(|step| code_at(&secret, *step).is_some_and(|right| right == code))
}

/// The code of RFC 6238 for one step of time.
fn code_at(secret: &[u8], step: i64) -> Option<String> {
    let mac = Hmac::<Sha1>::new_from_slice(secret).ok()?;
    let mac = mac.chain_update(step.to_be_bytes()).finalize().into_bytes();
    let at = usize::from(mac.last()? & 0x0f);
    let part: [u8; 4] = mac.get(at..at + 4)?.try_into().ok()?;
    let number = (u32::from_be_bytes(part) & 0x7fff_ffff) % 10_u32.pow(DIGITS as u32);
    Some(format!("{number:0DIGITS$}"))
}

/// Codes to write down, without letters that look like a number.
fn letters() -> Outcome<Encoding> {
    let mut letters = Specification::new();
    letters.symbols.push_str("0123456789abcdefghjkmnpqrstvwxyz");
    letters.encoding().map_err(Failure::failed)
}

/// Codes for the day the phone is gone. Each is as hard to guess as a key.
pub(crate) fn recovery_codes() -> Outcome<Vec<String>> {
    let letters = letters()?;
    (0..RECOVERY_CODES)
        .map(|_| {
            let code = letters.encode(&Secrets::random::<RECOVERY_BYTES>()?);
            let parts: Vec<_> = (0..code.len())
                .step_by(4)
                .map(|at| &code[at..at + 4])
                .collect();
            Ok(parts.join("-"))
        })
        .collect()
}

/// What is kept of a recovery code, however somebody types it.
pub(crate) fn digest_of(code: &str) -> String {
    let plain: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| match letter.to_ascii_lowercase() {
            'o' => '0',
            'i' | 'l' => '1',
            letter => letter,
        })
        .collect();
    Secrets::digest(&plain)
}

/// The code that an app would show.
#[cfg(test)]
pub(crate) fn code_of(secret: &str, now: i64) -> String {
    let secret = BASE32_NOPAD.decode(secret.as_bytes()).expect("secret");
    code_at(&secret, now / STEP_SECONDS).expect("code")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn codes_are_the_ones_of_the_standard() {
        for (now, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_234_567_890, "005924"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(moment_of(SECRET, code, now, 0), Some(now / STEP_SECONDS));
        }
    }

    #[test]
    fn a_code_is_good_for_a_moment_and_once() {
        let (now, code) = (1_234_567_890, "005 924");
        let step = now / STEP_SECONDS;
        assert_eq!(moment_of(SECRET, code, now + 30, 0), Some(step));
        assert_eq!(moment_of(SECRET, code, now - 30, 0), Some(step));
        assert_eq!(moment_of(SECRET, code, now + 60, 0), None);
        assert_eq!(moment_of(SECRET, code, now, step), None, "used");
        for wrong in ["", "5924", "0059240", "abcdef"] {
            assert_eq!(moment_of(SECRET, wrong, now, 0), None);
        }
    }

    #[test]
    fn a_recovery_code_is_read_however_it_is_typed() {
        let codes = recovery_codes().expect("codes");
        assert_eq!(codes.len(), RECOVERY_CODES);
        assert_eq!(codes[0].len(), 19, "{}", codes[0]);
        let typed = codes[0].to_uppercase().replace('-', " ").replace('0', "O");
        assert_eq!(digest_of(&typed), digest_of(&codes[0]));
        assert_ne!(digest_of(&codes[0]), digest_of(&codes[1]));
    }

    #[test]
    fn an_app_gets_the_name_of_the_person() {
        assert_eq!(
            address_of("Ala & Ola", "ABC"),
            "otpauth://totp/Open%20Home:Ala%20%26%20Ola?secret=ABC&issuer=Open%20Home"
        );
    }
}
