use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use open_home_protocol::{Failure, FailureCode};
use tokio::time::Instant;

use crate::Outcome;

const FREE: u32 = 5;
const PAUSE: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(15 * 60);
const FORGET_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
const RECENT: Duration = Duration::from_secs(15 * 60);
const WATCHED: usize = 10_000;

#[derive(Debug)]
struct Tries {
    count: u32,
    last: Instant,
}

impl Tries {
    fn pause(&self) -> Duration {
        match self.count.checked_sub(FREE) {
            None => Duration::ZERO,
            Some(more) => (PAUSE * 2_u32.pow(more.min(10))).min(LONGEST),
        }
    }
}

/// Slows down guessing. A few tries are free, and then every wrong one doubles the pause.
#[derive(Debug, Default)]
pub(crate) struct Attempts(Mutex<HashMap<String, Tries>>);

impl Attempts {
    /// Counts a try before it is checked, so that many at the same time are no way around.
    pub fn begin(&self, what: &str) -> Outcome<()> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if all.len() >= WATCHED {
            all.retain(|_, tries| tries.last.elapsed() < tries.pause().max(RECENT));
        }
        let tries = all.entry(what.to_owned()).or_insert(Tries {
            count: 0,
            last: Instant::now(),
        });
        if tries.last.elapsed() > FORGET_AFTER {
            tries.count = 0;
        }
        if tries.last.elapsed() < tries.pause() {
            return Err(Failure::new(
                FailureCode::Unavailable,
                "too many attempts, try again later",
            ));
        }
        tries.count += 1;
        tries.last = Instant::now();
        Ok(())
    }

    /// It was right, so nothing is held against the next one.
    pub fn forgive(&self, what: &str) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(what);
    }

    /// How many wrong tries there were in the last minutes, from everybody.
    pub fn recent(&self) -> u32 {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.values()
            .filter(|tries| tries.last.elapsed() < RECENT)
            .map(|tries| tries.count)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_pause_doubles_up_to_a_quarter_of_an_hour() {
        let attempts = Attempts::default();
        for _ in 0..FREE {
            attempts.begin("ala").expect("free");
        }
        for pause in [30, 60, 120, 240, 480, 900, 900] {
            tokio::time::advance(Duration::from_secs(pause - 1)).await;
            assert!(attempts.begin("ala").is_err(), "{pause}");
            attempts.begin(&format!("ola{pause}")).expect("another");
            tokio::time::advance(Duration::from_secs(1)).await;
            attempts.begin("ala").expect("after the pause");
        }
        assert!(attempts.recent() > FREE);
        attempts.forgive("ala");
        attempts.begin("ala").expect("forgiven");
    }
}
