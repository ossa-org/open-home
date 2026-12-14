use zxcvbn::zxcvbn;

use crate::{Outcome, invalid};

const CHARS: std::ops::RangeInclusive<usize> = 10..=200;
const LOOKED_AT: usize = 100;
const ENOUGH: u8 = 3;

/// Whether a password would be guessed soon by somebody who knows common ones and the name.
pub(crate) fn is_weak(password: &str, name: &str) -> bool {
    let start: String = password.chars().take(LOOKED_AT).collect();
    let score = zxcvbn(&start, &[name, "open home", "openhome"]).score();
    !CHARS.contains(&password.chars().count()) || u8::from(score) < ENOUGH
}

/// Refuses a new password that is too short or too easy.
pub(crate) fn strong(password: &str, name: &str) -> Outcome<()> {
    if !CHARS.contains(&password.chars().count()) {
        return Err(invalid("a password needs 10 to 200 characters"));
    }
    if is_weak(password, name) {
        return Err(invalid("this password is easy to guess"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_has_to_be_hard_to_guess() {
        for weak in [
            "short",
            "password123",
            "qwertyuiop",
            "aaaaaaaaaaaa",
            "Alexandra1",
        ] {
            assert!(strong(weak, "Alexandra").is_err(), "{weak}");
        }
        for fine in [
            "correct horse battery",
            "kT9#vLq2xWz!",
            "zielona sowa pije kawe",
        ] {
            strong(fine, "Alexandra").expect(fine);
        }
        assert!(strong(&"x7".repeat(101), "Ala").is_err());
    }
}
