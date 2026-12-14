use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use open_home_protocol::{Failure, FailureCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Outcome, Secrets, now};

/// What somebody carries from one step to the next.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Pass<T> {
    id: String,
    purpose: String,
    until: i64,
    pub body: T,
}

/// Remembers what may be used once, for as long as it would be accepted.
#[derive(Debug, Default)]
pub(crate) struct Once(Mutex<HashMap<String, i64>>);

impl Once {
    /// Whether this is the first time.
    pub fn take(&self, id: &str, until: i64) -> bool {
        let mut used = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        used.retain(|_, until| *until >= now());
        used.insert(id.to_owned(), until).is_none()
    }

    fn has(&self, id: &str) -> bool {
        let used = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        used.contains_key(id)
    }
}

/// Passes for the steps of signing in. They are sealed and kept by who asks, so nobody can fill
/// the memory of the portal with steps that are never finished.
#[derive(Debug)]
pub(crate) struct Passes {
    secrets: Secrets,
    used: Once,
}

impl Passes {
    pub fn new(secrets: Secrets) -> Self {
        Self {
            secrets,
            used: Once::default(),
        }
    }

    pub fn give<T: Serialize>(&self, purpose: &str, body: T, seconds: i64) -> Outcome<String> {
        let pass = Pass {
            id: Secrets::id()?,
            purpose: purpose.to_owned(),
            until: now() + seconds,
            body,
        };
        let text = serde_json::to_string(&pass).map_err(Failure::failed)?;
        self.secrets.seal(&text)
    }

    /// Reads a pass that was given for this purpose, and is neither old nor used.
    pub fn read<T: DeserializeOwned>(&self, purpose: &str, pass: &str) -> Outcome<Pass<T>> {
        let text = self.secrets.unseal(pass).map_err(|_| over())?;
        let pass: Pass<T> = serde_json::from_str(&text).map_err(|_| over())?;
        if pass.purpose != purpose || pass.until < now() || self.used.has(&pass.id) {
            return Err(over());
        }
        Ok(pass)
    }

    /// Uses a pass up. Of two at the same time only one goes through.
    pub fn spend<T>(&self, pass: &Pass<T>) -> Outcome<()> {
        if self.used.take(&pass.id, pass.until) {
            Ok(())
        } else {
            Err(over())
        }
    }
}

fn over() -> Failure {
    Failure::new(FailureCode::Refused, "this took too long, start again")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_is_good_once_for_one_purpose_and_for_a_while() {
        let passes = Passes::new(Secrets::new(&[1; 32]));
        let pass = passes.give("code", "ala", 60).expect("pass");
        assert!(!pass.contains("ala"));
        assert!(passes.read::<String>("passkey", &pass).is_err());
        let read = passes.read::<String>("code", &pass).expect("read");
        assert_eq!(read.body, "ala");
        passes.spend(&read).expect("spend");
        assert!(passes.spend(&read).is_err());
        assert!(passes.read::<String>("code", &pass).is_err());
        let old = passes.give("code", "ala", -1).expect("pass");
        assert!(passes.read::<String>("code", &old).is_err());
        let elsewhere = Passes::new(Secrets::new(&[2; 32]));
        let pass = passes.give("code", "ala", 60).expect("pass");
        assert!(elsewhere.read::<String>("code", &pass).is_err());
    }
}
