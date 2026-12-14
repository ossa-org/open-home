use altcha::{
    Challenge, CreateChallengeOptions, Payload, VerifySolutionOptions, create_challenge,
    verify_solution,
};
use open_home_protocol::{Failure, FailureCode};
use tokio::sync::Semaphore;

use crate::passes::Once;
use crate::{Outcome, Secrets, now};

const ALGORITHM: &str = "ARGON2ID";
const MEMORY_KIB: u32 = 8 * 1024;
const LEAST_WORK: u32 = 48;
const HARDEST: u32 = 8;
const MISSES_A_STEP: u32 = 20;
const SECONDS: i64 = 10 * 60;
const AT_ONCE: usize = 4;

/// Puzzles of ALTCHA. A browser solves one before it may try a password, which a person does not
/// notice and a program that guesses pays for every time.
#[derive(Debug)]
pub struct Puzzles {
    signature: String,
    answers: String,
    used: Once,
    turns: Semaphore,
}

impl Puzzles {
    pub(crate) fn new() -> Outcome<Self> {
        Ok(Self {
            signature: Secrets::token()?,
            answers: Secrets::token()?,
            used: Once::default(),
            turns: Semaphore::new(AT_ONCE),
        })
    }

    /// Makes a puzzle. It gets harder with the number of wrong passwords lately.
    pub(crate) async fn make(&self, misses: u32) -> Outcome<Challenge> {
        let work = LEAST_WORK * (1 + misses / MISSES_A_STEP).min(HARDEST);
        let extra = u32::from_le_bytes(Secrets::random()?) % work;
        let options = CreateChallengeOptions {
            algorithm: ALGORITHM.to_owned(),
            cost: 1,
            memory_cost: Some(MEMORY_KIB),
            parallelism: Some(1),
            counter: Some(work + extra),
            expires_at: Some(now() + SECONDS),
            hmac_signature_secret: Some(self.signature.clone()),
            hmac_key_signature_secret: Some(self.answers.clone()),
            ..CreateChallengeOptions::default()
        };
        let _turn = self.turns.acquire().await.map_err(Failure::failed)?;
        let made = tokio::task::spawn_blocking(|| create_challenge(options)).await;
        made.map_err(Failure::failed)?.map_err(Failure::failed)
    }

    /// Takes the answer to a puzzle of this portal, once.
    pub fn check(&self, answer: &Payload) -> Outcome<()> {
        let Payload {
            challenge,
            solution,
        } = answer;
        let mut options = VerifySolutionOptions::new(challenge, solution, &self.signature);
        options.hmac_key_signature_secret = Some(self.answers.clone());
        let parameters = &challenge.parameters;
        let is_ours = parameters.key_signature.is_some();
        let is_right = is_ours && verify_solution(options).is_ok_and(|result| result.verified);
        let until = parameters.expires_at.unwrap_or_default();
        if is_right && self.used.take(&parameters.nonce, until) {
            Ok(())
        } else {
            Err(Failure::new(
                FailureCode::Refused,
                "this took too long, start again",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use altcha::{SolveChallengeOptions, solve_challenge};

    #[tokio::test]
    async fn a_puzzle_is_taken_once_and_only_when_it_is_solved() {
        let puzzles = Puzzles::new().expect("puzzles");
        let challenge = puzzles.make(0).await.expect("puzzle");
        let solution = solve_challenge(SolveChallengeOptions::new(&challenge));
        let solution = solution.expect("solve").expect("solution");
        assert!(solution.counter >= LEAST_WORK);
        let answer = Payload {
            challenge,
            solution,
        };
        let changed = |change: &dyn Fn(&mut Payload)| {
            let mut answer = answer.clone();
            change(&mut answer);
            puzzles.check(&answer)
        };
        assert!(changed(&|one| one.solution.derived_key = "00".repeat(32)).is_err());
        assert!(changed(&|one| one.challenge.parameters.expires_at = None).is_err());
        assert!(changed(&|one| one.challenge.parameters.key_signature = None).is_err());
        assert!(changed(&|one| one.challenge.signature = None).is_err());
        let elsewhere = Puzzles::new().expect("puzzles");
        assert!(elsewhere.check(&answer).is_err());
        puzzles.check(&answer).expect("right");
        assert!(puzzles.check(&answer).is_err(), "only once");
    }
}
