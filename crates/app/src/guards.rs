use open_home_protocol::{Failure, FailureCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::{Host, Position, Url};
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, WebauthnError,
};
use webauthn_rs::{Webauthn, WebauthnBuilder};

use crate::codes::{address_of, digest_of, moment_of, new_secret, recovery_codes};
use crate::people::name_of;
use crate::{Key, Outcome, People, Secrets, SignedIn, invalid, missing, now};

const ADD_CODES: &str = "add codes";
const ADD_PASSKEY: &str = "add passkey";
const USE_PASSKEY: &str = "use passkey";
const MINUTES: i64 = 60;
const PASSKEYS: usize = 20;

/// What protects a person besides the password. It stays in this home and is in no archive.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Guard {
    secret: Option<String>,
    last: i64,
    codes: Vec<String>,
    passkeys: Vec<KeptPasskey>,
}

#[derive(Clone, Serialize, Deserialize)]
struct KeptPasskey {
    id: String,
    name: String,
    host: String,
    added: i64,
    used: Option<i64>,
    key: Passkey,
}

impl Guard {
    pub fn asks_for_code(&self) -> bool {
        self.secret.is_some()
    }

    pub fn is_any(&self) -> bool {
        self.asks_for_code() || !self.passkeys.is_empty()
    }
}

/// What a person sees of their own protection.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Protection {
    pub asks_for_code: bool,
    pub codes_left: usize,
    pub passkeys: Vec<PasskeyView>,
    pub other_sessions: usize,
}

#[derive(Debug, Serialize)]
pub struct PasskeyView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub added: i64,
    pub used: Option<i64>,
}

/// What an authenticator app needs, with the pass for the next step.
#[derive(Debug, Serialize)]
pub struct CodeSetup {
    pub pass: String,
    pub secret: String,
    pub address: String,
}

/// A question for the browser, with the pass for the next step.
#[derive(Debug, Serialize)]
pub struct PasskeyQuestion {
    pub pass: String,
    pub options: Value,
}

#[derive(Serialize, Deserialize)]
struct Adding<T> {
    person: String,
    what: T,
}

#[derive(Serialize, Deserialize)]
struct Asked<T> {
    origin: Url,
    state: T,
}

impl People {
    pub fn protection(&self, who: &SignedIn) -> Protection {
        let guard = self.guard(&who.id);
        Protection {
            asks_for_code: guard.asks_for_code(),
            codes_left: guard.codes.len(),
            passkeys: guard
                .passkeys
                .iter()
                .map(|one| PasskeyView {
                    id: one.id.clone(),
                    name: one.name.clone(),
                    host: one.host.clone(),
                    added: one.added,
                    used: one.used,
                })
                .collect(),
            other_sessions: self.sessions_of(&who.id, Some(&who.session)).len(),
        }
    }

    /// Whether somebody has more than a password, which an administrator can take away.
    pub fn is_guarded(&self, person: &str) -> bool {
        self.guard(person).is_any()
    }

    pub(crate) fn guard(&self, person: &str) -> Guard {
        let kept = self.guards.get(person);
        kept.map(|guard| Guard::clone(&guard)).unwrap_or_default()
    }

    /// The first step to codes from an app. Nothing changes before a code was right.
    pub async fn begin_codes(&self, who: &SignedIn, password: String) -> Outcome<CodeSetup> {
        self.confirm(who, password).await?;
        let secret = new_secret()?;
        let body = Adding {
            person: who.id.clone(),
            what: secret.clone(),
        };
        Ok(CodeSetup {
            pass: self.passes.give(ADD_CODES, body, 15 * MINUTES)?,
            address: address_of(&who.principal.name, &secret),
            secret,
        })
    }

    /// Switches codes on, signs out every other device, and returns the recovery codes. They are
    /// shown this one time.
    pub async fn add_codes(&self, who: &SignedIn, pass: &str, code: &str) -> Outcome<Vec<String>> {
        let pass = self.passes.read::<Adding<String>>(ADD_CODES, pass)?;
        let Adding { person, what } = &pass.body;
        let turn = self.changing.lock().await;
        let last = moment_of(what, code, now(), 0).filter(|_| *person == who.id);
        let last = last.ok_or_else(|| invalid("this code is not right"))?;
        self.passes.spend(&pass)?;
        let codes = recovery_codes()?;
        let guard = Guard {
            secret: Some(self.secrets.seal(what)?),
            last,
            codes: codes.iter().map(|code| digest_of(code)).collect(),
            ..self.guard(&who.id)
        };
        self.guards.put(&who.id, guard).await?;
        self.end_sessions(&who.id, Some(&who.session), &turn)
            .await?;
        Ok(codes)
    }

    pub async fn remove_codes(&self, who: &SignedIn, password: String) -> Outcome<()> {
        self.confirm(who, password).await?;
        let _turn = self.changing.lock().await;
        let guard = Guard {
            passkeys: self.guard(&who.id).passkeys,
            ..Guard::default()
        };
        self.guards.put(&who.id, guard).await
    }

    /// Makes new recovery codes. The ones from before stop working.
    pub async fn renew_codes(&self, who: &SignedIn, password: String) -> Outcome<Vec<String>> {
        self.confirm(who, password).await?;
        let _turn = self.changing.lock().await;
        let guard = self.guard(&who.id);
        if !guard.asks_for_code() {
            return Err(invalid("two-step sign-in is off"));
        }
        let codes = recovery_codes()?;
        let digests = codes.iter().map(|code| digest_of(code)).collect();
        let guard = Guard {
            codes: digests,
            ..guard
        };
        self.guards.put(&who.id, guard).await?;
        Ok(codes)
    }

    /// Takes a code from the app or a recovery code. Each of them works once.
    pub(crate) async fn take_code(&self, person: &str, code: &str) -> Outcome<bool> {
        let mut guard = self.guard(person);
        let Some(secret) = &guard.secret else {
            return Ok(false);
        };
        if let Some(moment) = moment_of(&self.secrets.unseal(secret)?, code, now(), guard.last) {
            guard.last = moment;
        } else {
            let digest = digest_of(code);
            let Some(at) = guard.codes.iter().position(|kept| *kept == digest) else {
                return Ok(false);
            };
            guard.codes.remove(at);
        }
        self.guards.put(person, guard).await?;
        Ok(true)
    }

    /// Takes away everything but the password, for somebody who lost their phone.
    pub async fn unguard(&self, person: &str) -> Outcome<()> {
        let turn = self.changing.lock().await;
        self.person(person)?;
        self.guards.remove(person).await?;
        self.end_sessions(person, None, &turn).await
    }

    pub async fn begin_passkey(
        &self,
        who: &SignedIn,
        password: String,
        origin: &str,
    ) -> Outcome<PasskeyQuestion> {
        self.confirm(who, password).await?;
        let (origin, webauthn) = party(origin)?;
        let passkeys = self.guard(&who.id).passkeys;
        if passkeys.len() >= PASSKEYS {
            return Err(invalid("remove a passkey first"));
        }
        let known = passkeys.iter().map(|one| one.key.cred_id().clone());
        let name = &who.principal.name;
        let (mut question, state) = webauthn
            .start_passkey_registration(handle(&who.id), name, name, Some(known.collect()))
            .map_err(refused)?;
        if let Some(wanted) = &mut question.public_key.authenticator_selection {
            wanted.require_resident_key = true;
            wanted.resident_key =
                serde_json::from_value("required".into()).map_err(Failure::failed)?;
        }
        let what = Asked { origin, state };
        let body = Adding {
            person: who.id.clone(),
            what,
        };
        Ok(PasskeyQuestion {
            pass: self.passes.give(ADD_PASSKEY, body, 5 * MINUTES)?,
            options: serde_json::to_value(&question.public_key).map_err(Failure::failed)?,
        })
    }

    pub async fn add_passkey(
        &self,
        who: &SignedIn,
        pass: &str,
        name: &str,
        answer: &RegisterPublicKeyCredential,
    ) -> Outcome<()> {
        type Question = Adding<Asked<PasskeyRegistration>>;
        let pass = self.passes.read::<Question>(ADD_PASSKEY, pass)?;
        let Adding { person, what } = &pass.body;
        let name = name_of(name)?;
        let (origin, webauthn) = party(what.origin.as_str())?;
        let key = webauthn
            .finish_passkey_registration(answer, &what.state)
            .map_err(refused)?;
        let _turn = self.changing.lock().await;
        let is_taken = self.owner_of(key.cred_id()).is_some();
        if *person != who.id || is_taken {
            return Err(invalid("this passkey cannot be added"));
        }
        self.passes.spend(&pass)?;
        let mut guard = self.guard(&who.id);
        guard.passkeys.push(KeptPasskey {
            id: Secrets::id()?,
            name,
            host: host_of(&origin),
            added: now(),
            used: None,
            key,
        });
        self.guards.put(&who.id, guard).await
    }

    pub async fn remove_passkey(&self, who: &SignedIn, password: String, id: &str) -> Outcome<()> {
        self.confirm(who, password).await?;
        let _turn = self.changing.lock().await;
        let mut guard = self.guard(&who.id);
        let before = guard.passkeys.len();
        guard.passkeys.retain(|one| one.id != id);
        if guard.passkeys.len() == before {
            return Err(missing("there is no such passkey"));
        }
        self.guards.put(&who.id, guard).await
    }

    /// Whether anybody has a passkey for this address.
    pub fn knows_passkeys(&self, origin: &str) -> bool {
        let Ok((origin, _)) = party(origin) else {
            return false;
        };
        let host = host_of(&origin);
        let all = self.guards.all();
        all.iter()
            .any(|guard| guard.passkeys.iter().any(|one| one.host == host))
    }

    pub fn ask_for_passkey(&self, origin: &str) -> Outcome<PasskeyQuestion> {
        let (origin, webauthn) = party(origin)?;
        let (question, state) = webauthn
            .start_discoverable_authentication()
            .map_err(refused)?;
        let body = Asked { origin, state };
        Ok(PasskeyQuestion {
            pass: self.passes.give(USE_PASSKEY, body, 5 * MINUTES)?,
            options: serde_json::to_value(&question.public_key).map_err(Failure::failed)?,
        })
    }

    /// Signs in with a passkey. The device has checked the person, so nothing else is asked.
    pub async fn sign_in_with_passkey(
        &self,
        pass: &str,
        answer: &PublicKeyCredential,
    ) -> Outcome<Key> {
        type Question = Asked<DiscoverableAuthentication>;
        let unknown = || Failure::new(FailureCode::Refused, "nobody here has this passkey");
        let pass = self.passes.read::<Question>(USE_PASSKEY, pass)?;
        let (origin, webauthn) = party(pass.body.origin.as_str())?;
        let (owner, id) = webauthn
            .identify_discoverable_authentication(answer)
            .map_err(|_| unknown())?;
        let _turn = self.changing.lock().await;
        let person = self.owner_of(id).ok_or_else(unknown)?;
        let mut guard = self.guard(&person);
        let host = host_of(&origin);
        let kept = guard
            .passkeys
            .iter_mut()
            .find(|one| one.key.cred_id().as_slice() == id && one.host == host)
            .filter(|_| handle(&person) == owner)
            .ok_or_else(unknown)?;
        let state = pass.body.state.clone();
        let result = webauthn
            .finish_discoverable_authentication_v2(answer, state, &kept.key)
            .map_err(|_| unknown())?;
        if !result.user_verified() {
            return Err(unknown());
        }
        self.passes.spend(&pass)?;
        kept.key.update_credential(&result);
        kept.used = Some(now());
        self.guards.put(&person, guard).await?;
        self.enter(&person, false).await
    }

    fn owner_of(&self, credential: &[u8]) -> Option<String> {
        let has = |guard: &Guard| {
            let mut all = guard.passkeys.iter();
            all.any(|one| one.key.cred_id().as_slice() == credential)
        };
        self.guards.keys_where(has).into_iter().next()
    }
}

/// The name of a person for an authenticator. It says nothing about who that is.
fn handle(person: &str) -> Uuid {
    let digest: [u8; 32] = Sha256::digest(person).into();
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest[..16]);
    Uuid::from_bytes(bytes)
}

/// The host with its port, because another port can be somebody else's program.
fn host_of(origin: &Url) -> String {
    origin[Position::BeforeHost..Position::AfterPort].to_owned()
}

/// The portal as a browser sees it at this address. Passkeys belong to a name, not to a number.
fn party(origin: &str) -> Outcome<(Url, Webauthn)> {
    let elsewhere = || invalid("passkeys need HTTPS and an address with a name");
    let origin = Url::parse(origin).map_err(|_| elsewhere())?;
    let Some(Host::Domain(host)) = origin.host() else {
        return Err(elsewhere());
    };
    if origin.scheme() != "https" && host != "localhost" {
        return Err(elsewhere());
    }
    let webauthn = WebauthnBuilder::new(host, &origin)
        .and_then(|builder| builder.rp_name("Open Home").build())
        .map_err(|_| elsewhere())?;
    Ok((origin, webauthn))
}

fn refused(error: WebauthnError) -> Failure {
    tracing::warn!(%error, "a passkey was refused");
    invalid("this passkey cannot be added")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authenticator::Authenticator;
    use crate::testing::{PASSWORD, bench};

    #[test]
    fn a_passkey_needs_a_name_and_a_safe_connection() {
        for fine in [
            "https://home.example",
            "https://home.example:8443",
            "http://localhost:8080",
        ] {
            party(fine).expect(fine);
        }
        for wrong in [
            "http://home.example",
            "https://192.168.1.2",
            "https://[::1]",
            "null",
            "",
        ] {
            assert!(party(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_passkey_belongs_to_a_host_and_a_port() {
        let host = |origin| host_of(&party(origin).expect(origin).0);
        assert_eq!(host("https://home.example:443"), "home.example");
        assert_eq!(host("https://home.example:8443"), "home.example:8443");
    }

    #[tokio::test]
    async fn a_question_for_a_passkey_wants_a_person_and_a_device_that_checks_them() {
        let bench = bench().await;
        let admin = bench.admin().await;
        let people = &bench.portal.people;
        let origin = "https://home.example";
        assert!(!people.knows_passkeys(origin));
        let wrong = people.begin_passkey(&admin, "wrong".to_owned(), origin);
        assert!(wrong.await.is_err());
        let question = people.begin_passkey(&admin, PASSWORD.to_owned(), origin);
        let options = question.await.expect("question").options;
        let wanted = &options["authenticatorSelection"];
        assert_eq!(wanted["residentKey"], "required", "{options}");
        assert_eq!(wanted["userVerification"], "required");
        assert_eq!(options["rp"]["id"], "home.example");
        let asked = people.ask_for_passkey(origin).expect("question");
        assert_eq!(asked.options["userVerification"], "required");
        assert!(!asked.pass.contains("home.example"));
    }

    const HOME: &str = "https://home.example";

    async fn add(
        people: &People,
        who: &SignedIn,
        phone: &mut Authenticator,
        name: &str,
    ) -> Outcome<()> {
        let question = people.begin_passkey(who, PASSWORD.to_owned(), HOME).await?;
        let answer = phone.register(&question.options, HOME);
        people.add_passkey(who, &question.pass, name, &answer).await
    }

    fn enter(
        phone: &mut Authenticator,
        question: &PasskeyQuestion,
        origin: &str,
    ) -> PublicKeyCredential {
        phone.sign(&question.options, "home.example", origin)
    }

    #[tokio::test]
    async fn a_passkey_lets_its_person_in_and_each_question_works_once() {
        let bench = bench().await;
        let admin = bench.admin().await;
        let people = &bench.portal.people;
        let mut phone = Authenticator::new(7);
        add(people, &admin, &mut phone, "Phone").await.expect("add");
        assert!(people.knows_passkeys(HOME));
        assert!(!people.knows_passkeys("https://home.example:8443"));
        assert!(people.is_guarded(&admin.id));

        let question = people.ask_for_passkey(HOME).expect("question");
        let answer = enter(&mut phone, &question, HOME);
        let key = people.sign_in_with_passkey(&question.pass, &answer).await;
        let who = people.recognize(&key.expect("in").session).expect("who");
        assert_eq!(who.id, admin.id);
        let again = people.sign_in_with_passkey(&question.pass, &answer).await;
        assert!(again.is_err(), "the same answer again");
        assert!(people.protection(&who).passkeys[0].used.is_some());
    }

    #[tokio::test]
    async fn a_passkey_is_refused_unless_everything_about_it_is_right() {
        let bench = bench().await;
        let admin = bench.admin().await;
        let people = &bench.portal.people;
        let mut phone = Authenticator::new(7);
        add(people, &admin, &mut phone, "Phone").await.expect("add");
        let ask = || people.ask_for_passkey(HOME).expect("question");

        let question = ask();
        let elsewhere = enter(&mut phone, &question, "https://evil.example");
        let refused = people.sign_in_with_passkey(&question.pass, &elsewhere);
        assert!(refused.await.is_err(), "signed for another page");

        let question = ask();
        let other = enter(&mut phone, &ask(), HOME);
        let refused = people.sign_in_with_passkey(&question.pass, &other);
        assert!(refused.await.is_err(), "an answer to another question");

        let question = ask();
        let mut stranger = Authenticator::new(8);
        let unknown = enter(&mut stranger, &question, HOME);
        let refused = people.sign_in_with_passkey(&question.pass, &unknown);
        assert!(refused.await.is_err(), "a key nobody has");

        let question = ask();
        phone.checks_the_person = false;
        let unchecked = enter(&mut phone, &question, HOME);
        let refused = people.sign_in_with_passkey(&question.pass, &unchecked);
        assert!(refused.await.is_err(), "nobody checked who holds it");

        let there = "https://home.example:8443";
        let question = people.ask_for_passkey(there).expect("question");
        phone.checks_the_person = true;
        let other_port = enter(&mut phone, &question, there);
        let refused = people.sign_in_with_passkey(&question.pass, &other_port);
        assert!(refused.await.is_err(), "another program on this host");
    }

    #[tokio::test]
    async fn a_passkey_is_added_once_by_the_one_who_asked_and_can_go() {
        let bench = bench().await;
        let admin = bench.admin().await;
        let people = &bench.portal.people;
        let mut phone = Authenticator::new(7);
        add(people, &admin, &mut phone, "Phone").await.expect("add");
        assert!(add(people, &admin, &mut phone, "Again").await.is_err());

        let question = people.begin_passkey(&admin, PASSWORD.to_owned(), HOME);
        let question = question.await.expect("question");
        let answer = Authenticator::new(9).register(&question.options, HOME);
        let somebody = SignedIn {
            id: "somebody".to_owned(),
            ..people.by_session(&admin.session).expect("who")
        };
        let stolen = people.add_passkey(&somebody, &question.pass, "Mine", &answer);
        assert!(stolen.await.is_err(), "the question of another person");
        let nameless = people.add_passkey(&admin, &question.pass, " ", &answer);
        assert!(nameless.await.is_err());

        let id = people.protection(&admin).passkeys[0].id.clone();
        let wrong = people.remove_passkey(&admin, "wrong".to_owned(), &id);
        assert!(wrong.await.is_err());
        let missing = people.remove_passkey(&admin, PASSWORD.to_owned(), "other");
        assert!(missing.await.is_err());
        let gone = people.remove_passkey(&admin, PASSWORD.to_owned(), &id);
        gone.await.expect("remove");
        assert!(!people.knows_passkeys(HOME));
    }

    #[tokio::test]
    async fn nobody_collects_passkeys_without_end() {
        let bench = bench().await;
        let admin = bench.admin().await;
        let people = &bench.portal.people;
        for seed in 1..=20 {
            let mut phone = Authenticator::new(seed);
            add(people, &admin, &mut phone, "Phone").await.expect("add");
        }
        let one_more = add(people, &admin, &mut Authenticator::new(21), "Phone").await;
        assert!(one_more.is_err());
        people.unguard(&admin.id).await.expect("unguard");
        assert!(!people.is_guarded(&admin.id));
    }
}
