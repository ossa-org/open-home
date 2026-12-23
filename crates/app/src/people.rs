use std::sync::Arc;
use std::time::Duration;

use open_home_documents::Documents;
use open_home_protocol::{Access, Failure, FailureCode, Level, Target};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, MutexGuard, watch};
use tokio::time::Instant;

use crate::attempts::Attempts;
use crate::devices::Devices;
use crate::guards::Guard;
use crate::passes::Passes;
use crate::puzzle::Puzzles;
use crate::shelf::Shelf;
use crate::strength::{is_weak, strong};
use crate::{
    Degrees, Look, Notice, Outcome, Person, Principal, Role, Secrets, invalid, missing, now,
};

const SESSION_SECONDS: i64 = 30 * 24 * 60 * 60;
const NAME_CHARS: usize = 40;
const LANGUAGE_CHARS: usize = 35;
const THEME_CHARS: usize = 40;
const DEVICE_SECONDS: i64 = 365 * 24 * 60 * 60;
const CODE_SECONDS: i64 = 5 * 60;
const ASK_CODE: &str = "ask code";
const OPEN_FOR: Duration = Duration::from_secs(60 * 60);
const RECOVERED_CHARS: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Session {
    person: String,
    until: i64,
    #[serde(default)]
    weak: bool,
}

/// What a browser keeps after signing in.
#[derive(Clone)]
pub struct Key {
    pub session: String,
    pub device: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Key").finish_non_exhaustive()
    }
}

/// Where a right password leads to: in, or to the question for a code.
#[derive(Debug)]
pub enum Entry {
    In(Key),
    Code(String),
}

#[derive(Serialize, Deserialize)]
struct Halfway {
    person: String,
    password: String,
    weak: bool,
}

/// Somebody who signed in, with what they may do right now.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub id: String,
    pub language: Option<String>,
    pub look: Option<Look>,
    pub degrees: Option<Degrees>,
    pub hidden: Vec<Notice>,
    pub weak: bool,
    pub guarded: bool,
    pub role: String,
    pub session: String,
    pub principal: Principal,
}

impl SignedIn {
    /// Only who manages everything may change the home itself.
    pub fn administers(&self) -> bool {
        administers(&self.principal.access)
    }
}

fn administers(access: &Access) -> bool {
    access
        .0
        .iter()
        .any(|grant| grant.target == Target::Everything && grant.level == Level::Manage)
}

/// What is needed to add a person.
#[derive(Clone, Deserialize)]
pub struct NewPerson {
    pub name: String,
    pub password: String,
    pub role: String,
}

impl std::fmt::Debug for NewPerson {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NewPerson")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Tells whoever follows something for a session or a device that one of them ended, so they look
/// again at once.
#[derive(Debug, Clone, Default)]
pub(crate) struct Endings(watch::Sender<()>);

impl Endings {
    pub fn tell(&self) {
        self.0.send_replace(());
    }
}

/// The people of the home, their roles and their sessions.
pub struct People {
    people: Shelf<Person>,
    roles: Shelf<Role>,
    sessions: Shelf<Session>,
    pub(crate) guards: Shelf<Guard>,
    pub(crate) changing: Mutex<()>,
    pub(crate) secrets: Secrets,
    pub(crate) passes: Passes,
    pub puzzles: Puzzles,
    pub(crate) attempts: Attempts,
    pub(crate) devices: Devices,
    endings: Endings,
    opened: Instant,
    nobody: String,
}

impl std::fmt::Debug for People {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("People").finish_non_exhaustive()
    }
}

impl People {
    pub(crate) async fn open(documents: Arc<dyn Documents>, secrets: Secrets) -> Outcome<Self> {
        let endings = Endings::default();
        let people = Self {
            people: Shelf::open(documents.clone(), "people").await?,
            roles: Shelf::open(documents.clone(), "roles").await?,
            sessions: Shelf::open(documents.clone(), "sessions").await?,
            guards: Shelf::open(documents.clone(), "guards").await?,
            devices: Devices::open(documents, &secrets, endings.clone()).await?,
            endings,
            changing: Mutex::default(),
            passes: Passes::new(secrets.clone()),
            secrets,
            puzzles: Puzzles::new()?,
            attempts: Attempts::default(),
            opened: Instant::now(),
            nobody: Secrets::hash(Secrets::token()?).await?,
        };
        if people.roles.all().is_empty() {
            for role in Role::first() {
                people.roles.put(&role.id.clone(), role).await?;
            }
        }
        for session in people.sessions.keys_where(|session| session.until < now()) {
            people.sessions.remove(&session).await?;
        }
        Ok(people)
    }

    pub(crate) async fn reload(&self) -> Outcome<()> {
        self.people.reload().await?;
        self.roles.reload().await
    }

    /// A new home has nobody in it, and whoever comes first takes it over.
    pub fn is_empty(&self) -> bool {
        self.people.all().is_empty()
    }

    pub async fn settle_in(
        &self,
        name: &str,
        password: String,
        language: Option<String>,
    ) -> Outcome<Key> {
        let _turn = self.changing.lock().await;
        if !self.is_empty() {
            return Err(Failure::new(
                FailureCode::Refused,
                "an administrator already exists",
            ));
        }
        if self.opened.elapsed() > OPEN_FOR {
            return Err(Failure::new(
                FailureCode::Refused,
                "restart Open Home to create the first account",
            ));
        }
        let person = self
            .keep(
                NewPerson {
                    name: name.to_owned(),
                    password,
                    role: Role::ADMINISTRATOR.to_owned(),
                },
                language,
            )
            .await?;
        self.enter(&person, false).await
    }

    /// Makes the puzzle that has to be solved before a password is tried.
    pub async fn puzzle(&self) -> Outcome<altcha::Challenge> {
        self.puzzles.make(self.attempts.recent()).await
    }

    /// Checks a name and a password. It answers the same, and as slowly, for a name that does not
    /// exist. A device that was let in before has tries of its own, so that strangers who guess
    /// cannot keep somebody out of their home.
    pub async fn sign_in(
        &self,
        name: &str,
        password: String,
        device: Option<&str>,
    ) -> Outcome<Entry> {
        let name: String = name.trim().chars().take(NAME_CHARS).collect();
        let person = self.named(&name);
        let known = person
            .as_ref()
            .and_then(|person| self.known_device(person, device?));
        let who = known.map_or_else(
            || format!("name {}", name.to_lowercase()),
            |device| format!("device {device}"),
        );
        self.attempts.begin(&who)?;
        let hash = person
            .as_ref()
            .map_or_else(|| self.nobody.clone(), |person| person.password.clone());
        let fits = Secrets::fits(password.clone(), hash).await?;
        let Some(person) = person.filter(|_| fits) else {
            return Err(Failure::new(FailureCode::Refused, "wrong name or password"));
        };
        self.attempts.forgive(&who);
        let weak = is_weak(&password, &person.name);
        let person = self.renew_hash(person, password).await?;
        if self.guard(&person.id).asks_for_code() {
            let body = Halfway {
                person: person.id.clone(),
                password: Secrets::digest(&person.password),
                weak,
            };
            return Ok(Entry::Code(self.passes.give(
                ASK_CODE,
                body,
                CODE_SECONDS,
            )?));
        }
        self.enter(&person.id, weak).await.map(Entry::In)
    }

    /// Whose second step a pass is for.
    pub fn halfway(&self, pass: &str) -> Option<String> {
        let pass = self.passes.read::<Halfway>(ASK_CODE, pass).ok()?;
        let person = self.person(&pass.body.person).ok()?;
        Some(person.name.clone())
    }

    /// The second step: a code from the app, or one of the recovery codes.
    pub async fn give_code(&self, pass: &str, code: &str) -> Outcome<Key> {
        let pass = self.passes.read::<Halfway>(ASK_CODE, pass)?;
        let Halfway {
            person,
            password,
            weak,
        } = &pass.body;
        let who = format!("code {person}");
        self.attempts.begin(&who)?;
        let _turn = self.changing.lock().await;
        if Secrets::digest(&self.person(person)?.password) != *password {
            return Err(Failure::new(FailureCode::Refused, "start again"));
        }
        if !self.take_code(person, code).await? {
            return Err(Failure::new(FailureCode::Refused, "this code is not right"));
        }
        self.passes.spend(&pass)?;
        self.attempts.forgive(&who);
        self.enter(person, *weak).await
    }

    /// Hashes a password again when the hash is from a time when less work was asked for.
    async fn renew_hash(&self, person: Arc<Person>, password: String) -> Outcome<Arc<Person>> {
        if !Secrets::is_dated(&person.password) {
            return Ok(person);
        }
        let hash = Secrets::hash(password).await?;
        let _turn = self.changing.lock().await;
        let now = self.person(&person.id)?;
        if now.password == person.password {
            let next = Person {
                password: hash,
                ..Person::clone(&now)
            };
            self.people.put(&person.id, next).await?;
        }
        self.person(&person.id)
    }

    pub async fn sign_out(&self, who: &SignedIn) -> Outcome<()> {
        self.sessions.remove(&who.session).await?;
        self.endings.tell();
        Ok(())
    }

    /// Follows the ends of sessions and devices. What ended before the first look counts as news,
    /// so nothing is missed between signing in and following.
    pub fn follow_endings(&self) -> watch::Receiver<()> {
        let mut endings = self.endings.0.subscribe();
        endings.mark_changed();
        endings
    }

    pub fn recognize(&self, token: &str) -> Option<SignedIn> {
        let session = Secrets::digest(token);
        self.by_session(&session)
    }

    /// Finds a person by the digest of their token, for as long as the session lasts.
    pub fn by_session(&self, session: &str) -> Option<SignedIn> {
        let kept = self
            .sessions
            .get(session)
            .filter(|kept| kept.until > now())?;
        let person = self.people.get(&kept.person)?;
        let access = self.grants_of(&person.role);
        Some(SignedIn {
            id: person.id.clone(),
            language: person.language.clone(),
            look: person.look.clone(),
            degrees: person.degrees,
            hidden: person.hidden.clone(),
            weak: kept.weak,
            guarded: self.guard(&person.id).asks_for_code(),
            role: person.role.clone(),
            session: session.to_owned(),
            principal: Principal {
                name: person.name.clone(),
                access,
            },
        })
    }

    pub(crate) fn grants_of(&self, role: &str) -> Access {
        let found = self.roles.get(role);
        found.map(|role| role.grants.clone()).unwrap_or_default()
    }

    pub fn all(&self) -> Vec<Arc<Person>> {
        self.people.all()
    }

    pub async fn add(&self, new: NewPerson) -> Outcome<String> {
        let _turn = self.changing.lock().await;
        self.keep(new, None).await
    }

    pub async fn change_role(&self, id: &str, role: &str) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        let person = self.person(id)?;
        self.role(role)?;
        if person.role == Role::ADMINISTRATOR && role != Role::ADMINISTRATOR {
            self.keep_an_administrator(id)?;
        }
        let person = Person {
            role: role.to_owned(),
            ..Person::clone(&person)
        };
        self.people.put(id, person).await
    }

    /// Keeps the language the person reads, so it is the same on every device.
    pub async fn change_language(&self, id: &str, language: String) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        let person = Person {
            language: Some(language_of(language)?),
            ..Person::clone(&*self.person(id)?)
        };
        self.people.put(id, person).await
    }

    /// Keeps what the person reads temperatures in.
    pub async fn change_degrees(&self, id: &str, degrees: Degrees) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        let person = Person {
            degrees: Some(degrees),
            ..Person::clone(&*self.person(id)?)
        };
        self.people.put(id, person).await
    }

    /// Keeps the colours the person likes, so they are the same on every device.
    pub async fn change_look(&self, id: &str, look: Look) -> Outcome<()> {
        let is_name = (1..=THEME_CHARS).contains(&look.theme.len())
            && look
                .theme
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
        if !is_name {
            return Err(invalid("this is not a theme"));
        }
        let _turn = self.changing.lock().await;
        let person = Person {
            look: Some(look),
            ..Person::clone(&*self.person(id)?)
        };
        self.people.put(id, person).await
    }

    /// Stops telling the person something.
    pub async fn hide(&self, id: &str, notice: Notice) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        let mut person = Person::clone(&*self.person(id)?);
        if !person.hidden.contains(&notice) {
            person.hidden.push(notice);
        }
        self.people.put(id, person).await
    }

    /// Sets a new password and signs the person out everywhere but in `except`.
    pub async fn change_password(
        &self,
        id: &str,
        password: String,
        except: Option<&str>,
    ) -> Outcome<()> {
        strong(&password, &self.person(id)?.name)?;
        let password = Secrets::hash(password).await?;
        let turn = self.changing.lock().await;
        let person = Person {
            password,
            ..Person::clone(&*self.person(id)?)
        };
        self.people.put(id, person).await?;
        self.end_sessions(id, except, &turn).await?;
        if let Some((session, kept)) = except.and_then(|id| Some((id, self.sessions.get(id)?))) {
            let kept = Session {
                weak: false,
                ..Session::clone(&kept)
            };
            self.sessions.put(session, kept).await?;
        }
        Ok(())
    }

    /// Whether this is the password of the person, before they change how they are protected.
    pub async fn confirm(&self, who: &SignedIn, password: String) -> Outcome<()> {
        let person = self.person(&who.id)?;
        let tries = format!("session {}", who.session);
        self.attempts.begin(&tries)?;
        if !Secrets::fits(password, person.password.clone()).await? {
            return Err(invalid("wrong current password"));
        }
        self.attempts.forgive(&tries);
        Ok(())
    }

    /// Signs the person out on every device but this one.
    pub async fn sign_out_others(&self, who: &SignedIn) -> Outcome<()> {
        let turn = self.changing.lock().await;
        self.end_sessions(&who.id, Some(&who.session), &turn).await
    }

    /// Lets somebody in who lost everything: a new password, and nothing else to show. It is for
    /// who can run a command on the machine of the home.
    pub async fn recover(&self, name: &str) -> Outcome<String> {
        let person = self.named(name.trim());
        let id = person
            .ok_or_else(|| missing("there is no such person"))?
            .id
            .clone();
        let mut password = Secrets::token()?;
        password.truncate(RECOVERED_CHARS);
        self.change_password(&id, password.clone(), None).await?;
        self.unguard(&id).await?;
        Ok(password)
    }

    pub async fn remove(&self, id: &str) -> Outcome<()> {
        let turn = self.changing.lock().await;
        if self.person(id)?.role == Role::ADMINISTRATOR {
            self.keep_an_administrator(id)?;
        }
        self.end_sessions(id, None, &turn).await?;
        self.guards.remove(id).await?;
        self.people.remove(id).await
    }

    pub fn roles(&self) -> Vec<Arc<Role>> {
        self.roles.all()
    }

    pub async fn save_role(&self, id: Option<&str>, name: &str, grants: Access) -> Outcome<String> {
        let _turn = self.changing.lock().await;
        if id == Some(Role::ADMINISTRATOR) {
            return Err(invalid("the administrator can always do everything"));
        }
        let id = match id {
            Some(id) => self.role(id)?.id.clone(),
            None => Secrets::id()?,
        };
        let name = name_of(name)?;
        if administers(&grants) {
            return Err(invalid("only the administrator manages everything"));
        }
        let role = Role {
            id: id.clone(),
            name,
            grants,
        };
        self.roles.put(&id, role).await?;
        Ok(id)
    }

    pub async fn remove_role(&self, id: &str) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        if id == Role::ADMINISTRATOR {
            return Err(invalid("there has to be an administrator"));
        }
        if self.people.all().iter().any(|person| person.role == id) {
            return Err(invalid("this role is still in use"));
        }
        self.roles.remove(id).await
    }

    async fn keep(&self, new: NewPerson, language: Option<String>) -> Outcome<String> {
        let name = name_of(&new.name)?;
        if self.named(&name).is_some() {
            return Err(invalid("this name is already taken"));
        }
        self.role(&new.role)?;
        strong(&new.password, &name)?;
        let language = language.map(language_of).transpose()?;
        let person = Person {
            id: Secrets::id()?,
            name,
            password: Secrets::hash(new.password).await?,
            role: new.role,
            language,
            look: None,
            degrees: None,
            hidden: Vec::new(),
        };
        let id = person.id.clone();
        self.people.put(&id, person).await?;
        Ok(id)
    }

    /// Opens a session, and makes the device one that is known.
    pub(crate) async fn enter(&self, person: &str, weak: bool) -> Outcome<Key> {
        let token = Secrets::token()?;
        let session = Session {
            person: person.to_owned(),
            until: now() + SESSION_SECONDS,
            weak,
        };
        self.sessions.put(&Secrets::digest(&token), session).await?;
        let device = format!("{}.{}", Secrets::id()?, now() + DEVICE_SECONDS);
        let stamp = self.device_stamp(&*self.person(person)?, &device);
        Ok(Key {
            session: token,
            device: format!("{device}.{stamp}"),
        })
    }

    /// The stamp changes with the password, so a new one makes every device a stranger again.
    fn device_stamp(&self, person: &Person, device: &str) -> String {
        self.secrets.stamp(&device_text(person, device))
    }

    /// The name of a device that this person signed in on before.
    fn known_device<'a>(&self, person: &Person, token: &'a str) -> Option<&'a str> {
        let (device, stamp) = token.rsplit_once('.')?;
        let (id, until) = device.split_once('.')?;
        let is_known = until.parse::<i64>().ok()? > now()
            && self.secrets.is_stamped(&device_text(person, device), stamp);
        is_known.then_some(id)
    }

    pub(crate) fn sessions_of(&self, person: &str, except: Option<&str>) -> Vec<String> {
        let mut all = self
            .sessions
            .keys_where(|session| session.person == person && session.until > now());
        all.retain(|session| Some(session.as_str()) != except);
        all
    }

    /// Signs a person out everywhere but in `except`, and removes all their devices. The proof is
    /// that the lock of changes is held.
    pub(crate) async fn end_sessions(
        &self,
        person: &str,
        except: Option<&str>,
        turn: &MutexGuard<'_, ()>,
    ) -> Outcome<()> {
        for session in self.sessions_of(person, except) {
            self.sessions.remove(&session).await?;
            self.endings.tell();
        }
        self.end_devices(person, turn).await
    }

    #[cfg(test)]
    pub(crate) async fn replace(&self, person: Person) {
        let id = person.id.clone();
        self.people.put(&id, person).await.expect("person");
    }

    fn keep_an_administrator(&self, leaving: &str) -> Outcome<()> {
        let another = self
            .people
            .all()
            .iter()
            .any(|person| person.id != leaving && person.role == Role::ADMINISTRATOR);
        if another {
            Ok(())
        } else {
            Err(invalid("there has to be an administrator"))
        }
    }

    fn named(&self, name: &str) -> Option<Arc<Person>> {
        let name = name.to_lowercase();
        self.people
            .all()
            .into_iter()
            .find(|person| person.name.to_lowercase() == name)
    }

    pub(crate) fn person(&self, id: &str) -> Outcome<Arc<Person>> {
        self.people
            .get(id)
            .ok_or_else(|| missing("there is no such person"))
    }

    fn role(&self, id: &str) -> Outcome<Arc<Role>> {
        self.roles
            .get(id)
            .ok_or_else(|| missing("there is no such role"))
    }
}

fn device_text(person: &Person, device: &str) -> String {
    format!("device {} {} {device}", person.id, person.password)
}

pub(crate) fn name_of(name: &str) -> Outcome<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_CHARS || name.contains(char::is_control) {
        return Err(invalid("a name can have 1 to 40 characters"));
    }
    Ok(name.to_owned())
}

/// A language tag such as `pl` or `pt-BR`. Which ones have words is up to the interface.
fn language_of(tag: String) -> Outcome<String> {
    let is_tag = (2..=LANGUAGE_CHARS).contains(&tag.len())
        && tag.split('-').all(|part| {
            !part.is_empty() && part.chars().all(|letter| letter.is_ascii_alphanumeric())
        });
    if is_tag {
        Ok(tag)
    } else {
        Err(invalid("this is not a language"))
    }
}
