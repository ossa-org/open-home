use std::collections::HashMap;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use open_home_documents::Documents;
use open_home_protocol::{Access, Failure, FailureCode, Level, Target};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::shelf::Shelf;
use crate::{Outcome, Person, Principal, Role, Secrets, invalid, missing, now};

const SESSION_SECONDS: i64 = 30 * 24 * 60 * 60;
const NAME_CHARS: usize = 40;
const PASSWORD_CHARS: std::ops::RangeInclusive<usize> = 8..=200;
const TRIES: u32 = 5;
const PAUSE: Duration = Duration::from_secs(30);
const NAMES_WATCHED: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Session {
    person: String,
    until: i64,
}

/// Somebody who signed in, with what they may do right now.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub id: String,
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
#[derive(Debug, Clone, Deserialize)]
pub struct NewPerson {
    pub name: String,
    pub password: String,
    pub role: String,
}

/// The people of the home, their roles and their sessions.
pub struct People {
    people: Shelf<Person>,
    roles: Shelf<Role>,
    sessions: Shelf<Session>,
    changing: Mutex<()>,
    misses: std::sync::Mutex<HashMap<String, (u32, Instant)>>,
    nobody: String,
}

impl std::fmt::Debug for People {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("People").finish_non_exhaustive()
    }
}

impl People {
    pub(crate) async fn open(documents: Arc<dyn Documents>) -> Outcome<Self> {
        let people = Self {
            people: Shelf::open(documents.clone(), "people").await?,
            roles: Shelf::open(documents.clone(), "roles").await?,
            sessions: Shelf::open(documents, "sessions").await?,
            changing: Mutex::default(),
            misses: std::sync::Mutex::default(),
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

    pub async fn settle_in(&self, name: &str, password: String) -> Outcome<String> {
        let _turn = self.changing.lock().await;
        if !self.is_empty() {
            return Err(Failure::new(
                FailureCode::Refused,
                "an administrator already exists",
            ));
        }
        let person = self
            .keep(NewPerson {
                name: name.to_owned(),
                password,
                role: Role::ADMINISTRATOR.to_owned(),
            })
            .await?;
        self.begin(&person).await
    }

    /// Returns a token for a name and a password. It answers the same, and as slowly, for a name
    /// that does not exist.
    pub async fn sign_in(&self, name: &str, password: String) -> Outcome<String> {
        let name = name.trim();
        self.may_try(name)?;
        let person = self.named(name);
        let hash = person
            .as_ref()
            .map_or_else(|| self.nobody.clone(), |person| person.password.clone());
        let fits = Secrets::fits(password, hash).await?;
        let Some(person) = person.filter(|_| fits) else {
            self.missed(name);
            return Err(Failure::new(FailureCode::Refused, "wrong name or password"));
        };
        self.misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&name.to_lowercase());
        self.begin(&person.id).await
    }

    pub async fn sign_out(&self, who: &SignedIn) -> Outcome<()> {
        self.sessions.remove(&who.session).await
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
        let access = self
            .roles
            .get(&person.role)
            .map(|role| role.grants.clone())
            .unwrap_or_default();
        Some(SignedIn {
            id: person.id.clone(),
            role: person.role.clone(),
            session: session.to_owned(),
            principal: Principal {
                name: person.name.clone(),
                access,
            },
        })
    }

    pub fn all(&self) -> Vec<Arc<Person>> {
        self.people.all()
    }

    pub async fn add(&self, new: NewPerson) -> Outcome<String> {
        let _turn = self.changing.lock().await;
        self.keep(new).await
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

    /// Sets a new password and signs the person out everywhere but in `except`.
    pub async fn change_password(
        &self,
        id: &str,
        password: String,
        except: Option<&str>,
    ) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        let person = self.person(id)?;
        let person = Person {
            password: hashed(password).await?,
            ..Person::clone(&person)
        };
        self.people.put(id, person).await?;
        self.end_sessions(id, except).await
    }

    /// Whether this is the password of the person, for a change they make themselves.
    pub async fn confirm(&self, id: &str, password: String) -> Outcome<()> {
        let person = self.person(id)?;
        self.may_try(&person.name)?;
        if Secrets::fits(password, person.password.clone()).await? {
            return Ok(());
        }
        self.missed(&person.name);
        Err(invalid("wrong current password"))
    }

    pub async fn remove(&self, id: &str) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        if self.person(id)?.role == Role::ADMINISTRATOR {
            self.keep_an_administrator(id)?;
        }
        self.end_sessions(id, None).await?;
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

    async fn keep(&self, new: NewPerson) -> Outcome<String> {
        let name = name_of(&new.name)?;
        if self.named(&name).is_some() {
            return Err(invalid("this name is already taken"));
        }
        self.role(&new.role)?;
        let person = Person {
            id: Secrets::id()?,
            name,
            password: hashed(new.password).await?,
            role: new.role,
        };
        let id = person.id.clone();
        self.people.put(&id, person).await?;
        Ok(id)
    }

    async fn begin(&self, person: &str) -> Outcome<String> {
        let token = Secrets::token()?;
        let session = Session {
            person: person.to_owned(),
            until: now() + SESSION_SECONDS,
        };
        self.sessions.put(&Secrets::digest(&token), session).await?;
        Ok(token)
    }

    async fn end_sessions(&self, person: &str, except: Option<&str>) -> Outcome<()> {
        for session in self.sessions.keys_where(|session| session.person == person) {
            if Some(session.as_str()) != except {
                self.sessions.remove(&session).await?;
            }
        }
        Ok(())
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

    fn person(&self, id: &str) -> Outcome<Arc<Person>> {
        self.people
            .get(id)
            .ok_or_else(|| missing("there is no such person"))
    }

    fn role(&self, id: &str) -> Outcome<Arc<Role>> {
        self.roles
            .get(id)
            .ok_or_else(|| missing("there is no such role"))
    }

    fn may_try(&self, name: &str) -> Outcome<()> {
        let misses = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        match misses.get(&name.to_lowercase()) {
            Some((count, last)) if *count >= TRIES && last.elapsed() < PAUSE => Err(Failure::new(
                FailureCode::Unavailable,
                "too many attempts, try again in 30 seconds",
            )),
            _ => Ok(()),
        }
    }

    fn missed(&self, name: &str) {
        let mut misses = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        if misses.len() >= NAMES_WATCHED {
            misses.retain(|_, (_, last)| last.elapsed() < PAUSE);
        }
        let miss = misses
            .entry(
                name.chars()
                    .take(NAME_CHARS)
                    .collect::<String>()
                    .to_lowercase(),
            )
            .or_insert((0, Instant::now()));
        *miss = (miss.0 + 1, Instant::now());
    }
}

pub(crate) fn name_of(name: &str) -> Outcome<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_CHARS || name.contains(char::is_control) {
        return Err(invalid("a name can have 1 to 40 characters"));
    }
    Ok(name.to_owned())
}

async fn hashed(password: String) -> Outcome<String> {
    if !PASSWORD_CHARS.contains(&password.chars().count()) {
        return Err(invalid("a password needs 8 to 200 characters"));
    }
    Secrets::hash(password).await
}
