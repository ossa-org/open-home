use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use open_home_documents::Documents;
use open_home_protocol::{Access, Failure, FailureCode, Level};
use serde::{Deserialize, Serialize};
use tokio::time::{Duration, Instant};

use crate::identity::Identity;
use crate::pairing::{self, bytes, key_of};
use crate::people::{Endings, name_of};
use crate::shelf::Shelf;
use crate::{Degrees, Outcome, People, Principal, Secrets, SignedIn, invalid, missing, now};

const TICKET: &str = "device ticket";
const HELLO: &str = "device hello";
const WINDOW_SECONDS: i64 = 5 * 60;
const TICKET_SECONDS: i64 = 5 * 60;
const HELLO_SECONDS: i64 = 60;
const TOKEN_SECONDS: i64 = 60 * 60;
const IDLE_SECONDS: i64 = 90 * 24 * 60 * 60;
const TICKETS: usize = 16;
const PER_PERSON: usize = 20;
const NAME_SEPARATOR: &str = " \u{b7} ";

/// A device that a person let in, with its own key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Device {
    id: String,
    person: String,
    name: String,
    key: String,
    level: Level,
    added: i64,
    used: i64,
}

/// What a person sees of one of their devices.
#[derive(Debug, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub level: Level,
    pub added: i64,
    pub used: i64,
}

impl From<&Device> for DeviceView {
    fn from(device: &Device) -> Self {
        Self {
            id: device.id.clone(),
            name: device.name.clone(),
            level: device.level,
            added: device.added,
            used: device.used,
        }
    }
}

/// Which login a request came with: the digest of the session of a browser or of the token of a
/// device. It is what a stream looks up again to learn whether it may go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seat {
    Person(String),
    Device(String),
}

/// A device that holds a token, with what it may do right now.
#[derive(Debug, Clone)]
pub struct Owned {
    pub id: String,
    pub name: String,
    pub person: String,
    pub level: Level,
    pub language: Option<String>,
    pub degrees: Option<Degrees>,
    pub principal: Principal,
    pub seat: Seat,
}

/// What a device learns when it is let in.
#[derive(Debug, Serialize)]
pub struct Admitted {
    pub token: String,
    pub seconds: i64,
    pub name: String,
    pub person: String,
    pub language: Option<String>,
    pub degrees: Option<Degrees>,
}

/// The first answer of the home to a device that wants to be paired.
#[derive(Debug, Serialize)]
pub struct Begun {
    pub home: String,
    pub certificates: String,
    pub nonce: String,
    pub ticket: String,
    pub signature: String,
}

/// The answer to a hello: who the home is, and a pass to sign in with.
#[derive(Debug, Serialize)]
pub struct Greeting {
    pub home: String,
    pub certificates: String,
    pub pass: String,
    pub signature: String,
}

/// What the second request of a device holds.
#[derive(Debug)]
pub struct Joining<'a> {
    pub ticket: &'a str,
    pub key: &'a str,
    pub nonce: &'a str,
    pub name: &'a str,
    pub signature: &'a str,
}

#[derive(Serialize, Deserialize)]
struct Ticket {
    commitment: String,
    nonce: String,
}

#[derive(Debug, Clone)]
struct Held {
    device: String,
    until: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Waiting {
    key: String,
    name: String,
    code: String,
}

#[derive(Debug, Default)]
struct Opening {
    windows: HashMap<String, i64>,
    given: VecDeque<Instant>,
    waiting: Vec<Waiting>,
}

impl Opening {
    fn tidy(&mut self) {
        self.windows.retain(|_, until| *until > now());
        if self.windows.is_empty() {
            self.waiting.clear();
        }
    }
}

/// The devices of the home: who they belong to, and the tokens they hold. Tokens and the
/// openings of the window for adding are in memory only.
pub(crate) struct Devices {
    kept: Shelf<Device>,
    identity: Identity,
    tokens: Mutex<HashMap<String, Held>>,
    opening: Mutex<Opening>,
    endings: Endings,
}

impl std::fmt::Debug for Devices {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Devices").finish_non_exhaustive()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn not_paired() -> Failure {
    Failure::new(FailureCode::Refused, "not paired")
}

fn nobody_adds() -> Failure {
    Failure::new(FailureCode::Refused, "nobody is adding a device")
}

fn cannot_add() -> Failure {
    Failure::new(FailureCode::Refused, "this device cannot be added")
}

impl Devices {
    pub async fn open(
        documents: Arc<dyn Documents>,
        secrets: &Secrets,
        endings: Endings,
    ) -> Outcome<Self> {
        let (identity, lost) = Identity::open(documents.clone(), secrets).await?;
        let devices = Self {
            kept: Shelf::open(documents, "devices").await?,
            identity,
            tokens: Mutex::default(),
            opening: Mutex::default(),
            endings,
        };
        let idle = |device: &Device| lost || device.used + IDLE_SECONDS < now();
        for id in devices.kept.keys_where(idle) {
            devices.kept.remove(&id).await?;
        }
        Ok(devices)
    }

    fn by_key(&self, key: &str) -> Option<Arc<Device>> {
        self.kept.all().into_iter().find(|device| device.key == key)
    }

    fn of(&self, person: &str) -> Vec<Arc<Device>> {
        let mut all: Vec<_> = (self.kept.all().into_iter())
            .filter(|device| device.person == person)
            .collect();
        all.sort_by_key(|device| (device.added, device.id.clone()));
        all
    }

    async fn remove_where(&self, gone: impl Fn(&Device) -> bool) -> Outcome<()> {
        for id in self.kept.keys_where(gone) {
            self.kept.remove(&id).await?;
            locked(&self.tokens).retain(|_, held| held.device != id);
            self.endings.tell();
        }
        Ok(())
    }

    fn open_window(&self, person: &str) -> i64 {
        let mut opening = locked(&self.opening);
        opening.tidy();
        let until = now() + WINDOW_SECONDS;
        opening.windows.insert(person.to_owned(), until);
        until
    }

    fn close_window(&self, person: &str) {
        let mut opening = locked(&self.opening);
        opening.windows.remove(person);
        opening.tidy();
    }

    fn ticket(&self) -> Outcome<()> {
        let mut opening = locked(&self.opening);
        opening.tidy();
        if opening.windows.is_empty() {
            return Err(nobody_adds());
        }
        let since = Instant::now().checked_sub(Duration::from_secs(TICKET_SECONDS as u64));
        while opening
            .given
            .front()
            .is_some_and(|at| since.is_some_and(|since| *at <= since))
        {
            opening.given.pop_front();
        }
        if opening.given.len() >= TICKETS {
            return Err(Failure::new(
                FailureCode::Refused,
                "too many devices ask, try again later",
            ));
        }
        opening.given.push_back(Instant::now());
        Ok(())
    }

    fn is_adding(&self) -> bool {
        let mut opening = locked(&self.opening);
        opening.tidy();
        !opening.windows.is_empty()
    }

    fn wait(&self, waiting: Waiting) -> Outcome<()> {
        let mut opening = locked(&self.opening);
        opening.tidy();
        if opening.windows.is_empty() {
            return Err(nobody_adds());
        }
        let is_known = opening.waiting.iter().any(|one| one.key == waiting.key);
        if is_known || opening.waiting.len() >= TICKETS {
            return Err(cannot_add());
        }
        opening.waiting.push(waiting);
        Ok(())
    }

    fn is_open_for(&self, person: &str) -> Outcome<()> {
        let mut opening = locked(&self.opening);
        opening.tidy();
        if opening.windows.contains_key(person) {
            Ok(())
        } else {
            Err(nobody_adds())
        }
    }

    fn waiting_for(&self, person: &str, code: &str) -> Outcome<Waiting> {
        self.is_open_for(person)?;
        let opening = locked(&self.opening);
        let mut fits = opening.waiting.iter().filter(|one| one.code == code);
        match (fits.next(), fits.next()) {
            (Some(one), None) => Ok(one.clone()),
            _ => Err(Failure::new(FailureCode::Refused, "this code is not right")),
        }
    }

    fn added(&self, person: &str, key: &str) {
        let mut opening = locked(&self.opening);
        opening.waiting.retain(|one| one.key != key);
        opening.windows.remove(person);
        opening.tidy();
    }

    fn issue(&self, device: &str) -> Outcome<String> {
        let token = Secrets::token()?;
        let mut tokens = locked(&self.tokens);
        tokens.retain(|_, held| held.device != device && held.until > now());
        tokens.insert(
            Secrets::digest(&token),
            Held {
                device: device.to_owned(),
                until: now() + TOKEN_SECONDS,
            },
        );
        Ok(token)
    }

    fn held(&self, digest: &str) -> Option<Arc<Device>> {
        let held = locked(&self.tokens).get(digest).cloned()?;
        if held.until <= now() {
            return None;
        }
        self.kept.get(&held.device)
    }
}

/// What a device may do: what the role gives, and never more than the device was let in with.
fn lowered(access: &Access, level: Level) -> Access {
    let grants = access.0.iter().cloned().map(|mut grant| {
        grant.level = grant.level.min(level);
        grant
    });
    Access(grants.collect())
}

/// Whether a name has a character that only steers the text, such as the one that turns it
/// around, or one that shows nothing, such as a filler or a line separator.
fn has_format(name: &str) -> bool {
    name.chars().any(|letter| {
        matches!(letter,
            '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}'
            | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}' | '\u{e0020}'..='\u{e007f}' | '\u{2028}'..='\u{2029}'
            | '\u{115f}'..='\u{1160}' | '\u{3164}' | '\u{ffa0}')
    })
}

fn device_name(name: &str) -> Outcome<String> {
    let name = name_of(name)?;
    if has_format(&name) {
        return Err(invalid("a name can have 1 to 40 characters"));
    }
    Ok(name)
}

impl People {
    /// The devices of a person, the oldest first.
    pub fn devices_of(&self, person: &str) -> Vec<DeviceView> {
        let all = self.devices.of(person);
        all.iter()
            .map(|device| DeviceView::from(&**device))
            .collect()
    }

    /// Opens adding of a device for five minutes, until a device is added or somebody closes it.
    pub fn open_window(&self, who: &SignedIn) -> i64 {
        self.devices.open_window(&who.id)
    }

    pub fn close_window(&self, who: &SignedIn) {
        self.devices.close_window(&who.id);
    }

    /// The first request of a device: a commitment to its key and a nonce. The answer is signed by
    /// the home, and carries a ticket for the second request. At most 16 tickets are given in any
    /// five minutes, whatever the windows do.
    pub fn begin_pairing(&self, commitment: &str, certificates: &str) -> Outcome<Begun> {
        bytes::<32>(commitment).ok_or_else(|| invalid("this is not a commitment"))?;
        self.devices.ticket()?;
        let nonce = crate::secrets::hex(&Secrets::random::<32>()?);
        let body = Ticket {
            commitment: commitment.to_owned(),
            nonce: nonce.clone(),
        };
        let ticket = self.passes.give(TICKET, body, TICKET_SECONDS)?;
        let home = self.devices.identity.public().to_owned();
        let message = pairing::text(&[
            pairing::PAIR,
            commitment,
            &nonce,
            certificates,
            &pairing::digest(&ticket),
        ]);
        Ok(Begun {
            signature: self.devices.identity.sign(&message),
            certificates: certificates.to_owned(),
            home,
            nonce,
            ticket,
        })
    }

    /// The second request: the key, its nonce and its name, signed by the device. It waits in
    /// memory for the person to type the code.
    pub fn join_pairing(&self, joining: &Joining<'_>) -> Outcome<()> {
        let invalid_field = |what: &str| invalid(format!("this is not {what}"));
        let key = key_of(joining.key).ok_or_else(|| invalid_field("a key"))?;
        bytes::<32>(joining.nonce).ok_or_else(|| invalid_field("a nonce"))?;
        bytes::<64>(joining.signature).ok_or_else(|| invalid_field("a signature"))?;
        let name = device_name(joining.name)?;
        if !self.devices.is_adding() {
            return Err(nobody_adds());
        }
        let pass = self.passes.read::<Ticket>(TICKET, joining.ticket)?;
        self.passes.spend(&pass)?;
        let home = self.devices.identity.public();
        let committed = pairing::commitment(joining.key, joining.nonce) == pass.body.commitment;
        let message = pairing::text(&[
            pairing::JOIN,
            home,
            &pairing::digest(joining.ticket),
            &pairing::digest(joining.name),
        ]);
        if !committed || !pairing::is_signed(&key, &message, joining.signature) {
            return Err(cannot_add());
        }
        if self.devices.by_key(joining.key).is_some() {
            return Err(cannot_add());
        }
        let code = pairing::code(joining.key, home, joining.nonce, &pass.body.nonce);
        self.devices.wait(Waiting {
            key: joining.key.to_owned(),
            name,
            code,
        })
    }

    /// The person types the code that the device shows, with their password, and chooses what the
    /// device may do.
    pub async fn add_device(
        &self,
        who: &SignedIn,
        code: &str,
        level: Level,
        password: String,
    ) -> Outcome<DeviceView> {
        if level == Level::Manage {
            return Err(invalid("a device can only view or control"));
        }
        self.devices.is_open_for(&who.id)?;
        self.confirm(who, password).await?;
        let tries = format!("pairing {}", who.id);
        self.attempts.begin(&tries)?;
        let waiting = self.devices.waiting_for(&who.id, &pairing::typed(code))?;
        self.attempts.forgive(&tries);
        let _turn = self.changing.lock().await;
        self.person(&who.id)?;
        if self.devices.by_key(&waiting.key).is_some() {
            return Err(cannot_add());
        }
        if self.devices.of(&who.id).len() >= PER_PERSON {
            return Err(invalid("a person can have 20 devices"));
        }
        let device = Device {
            id: Secrets::id()?,
            person: who.id.clone(),
            name: waiting.name,
            key: waiting.key,
            level,
            added: now(),
            used: now(),
        };
        self.devices.kept.put(&device.id, device.clone()).await?;
        self.devices.added(&who.id, &device.key);
        Ok(DeviceView::from(&device))
    }

    /// Takes a device of this person away, with its token.
    pub async fn remove_device(&self, who: &SignedIn, id: &str) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        if !self
            .devices
            .of(&who.id)
            .iter()
            .any(|device| device.id == id)
        {
            return Err(missing("there is no such device"));
        }
        self.devices.remove_where(|device| device.id == id).await
    }

    /// A device leaves by itself.
    pub async fn leave(&self, device: &Owned) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        self.devices.remove_where(|one| one.id == device.id).await
    }

    /// Removes the devices of everybody, as an import of an archive does.
    pub(crate) async fn forget_devices(&self) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        self.devices.remove_where(|_| true).await
    }

    /// Removes the devices of a person. The proof is that the lock of changes is held, so that no
    /// token is made while the devices go.
    pub(crate) async fn end_devices(
        &self,
        person: &str,
        _turn: &tokio::sync::MutexGuard<'_, ()>,
    ) -> Outcome<()> {
        self.devices
            .remove_where(|device| device.person == person)
            .await
    }

    /// Anyone may ask who the home is. The pass is good once, for a minute, to sign in with.
    pub fn greet(&self, nonce: &str, certificates: &str) -> Outcome<Greeting> {
        bytes::<32>(nonce).ok_or_else(|| invalid("this is not a nonce"))?;
        let pass = self.passes.give(HELLO, (), HELLO_SECONDS)?;
        let message =
            pairing::text(&[pairing::HELLO, nonce, certificates, &pairing::digest(&pass)]);
        Ok(Greeting {
            home: self.devices.identity.public().to_owned(),
            certificates: certificates.to_owned(),
            signature: self.devices.identity.sign(&message),
            pass,
        })
    }

    /// Gives a token to a device that signs the pass of a hello with its key.
    pub async fn admit(&self, key: &str, pass: &str, signature: &str) -> Outcome<Admitted> {
        let verifying = key_of(key).ok_or_else(|| invalid("this is not a key"))?;
        bytes::<64>(signature).ok_or_else(|| invalid("this is not a signature"))?;
        self.devices.by_key(key).ok_or_else(not_paired)?;
        let read = self.passes.read::<()>(HELLO, pass)?;
        let home = self.devices.identity.public();
        let message = pairing::text(&[pairing::SESSION, home, &pairing::digest(pass)]);
        if !pairing::is_signed(&verifying, &message, signature) {
            return Err(not_paired());
        }
        let _turn = self.changing.lock().await;
        let device = self.devices.by_key(key).ok_or_else(not_paired)?;
        let person = self.person(&device.person).map_err(|_| not_paired())?;
        if device.used + IDLE_SECONDS < now() {
            self.devices.remove_where(|one| one.id == device.id).await?;
            return Err(not_paired());
        }
        self.passes.spend(&read)?;
        let token = self.devices.issue(&device.id)?;
        let used = Device {
            used: now().max(device.used),
            ..Device::clone(&device)
        };
        self.devices.kept.put(&device.id, used).await?;
        Ok(Admitted {
            token,
            seconds: TOKEN_SECONDS,
            name: device.name.clone(),
            person: person.name.clone(),
            language: person.language.clone(),
            degrees: person.degrees,
        })
    }

    /// The device that holds this token, with what it may do now. Role, person and device are read
    /// again each time.
    pub fn recognize_device(&self, token: &str) -> Option<Owned> {
        self.device_by_digest(&Secrets::digest(token))
    }

    fn device_by_digest(&self, digest: &str) -> Option<Owned> {
        let device = self.devices.held(digest)?;
        let person = self.person(&device.person).ok()?;
        let access = self.grants_of(&person.role);
        Some(Owned {
            id: device.id.clone(),
            name: device.name.clone(),
            person: person.name.clone(),
            level: device.level,
            language: person.language.clone(),
            degrees: person.degrees,
            principal: Principal {
                name: format!("{}{NAME_SEPARATOR}{}", person.name, device.name),
                access: lowered(&access, device.level),
            },
            seat: Seat::Device(digest.to_owned()),
        })
    }

    /// What the login behind a seat may do now, or nothing when it ended.
    pub fn look_again(&self, seat: &Seat) -> Option<Principal> {
        match seat {
            Seat::Person(session) => self.by_session(session).map(|who| who.principal),
            Seat::Device(digest) => self.device_by_digest(digest).map(|owned| owned.principal),
        }
    }
}

#[cfg(test)]
impl Devices {
    pub fn home(&self) -> String {
        self.identity.public().to_owned()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.all().is_empty()
    }

    pub fn expire_windows(&self) {
        let mut opening = locked(&self.opening);
        opening
            .windows
            .values_mut()
            .for_each(|until| *until = now() - 1);
    }

    pub fn expire_tokens(&self) {
        let mut tokens = locked(&self.tokens);
        tokens.values_mut().for_each(|held| held.until = now() - 1);
    }

    pub fn wait_with_code(&self, key: &str, code: &str) -> Outcome<()> {
        let name = "Twin".to_owned();
        self.wait(Waiting {
            key: key.to_owned(),
            name,
            code: code.to_owned(),
        })
    }

    pub async fn put_for_test(&self, person: &str, id: &str, key: &str) {
        let device = Device {
            id: id.to_owned(),
            person: person.to_owned(),
            name: id.to_owned(),
            key: key.to_owned(),
            level: Level::View,
            added: now(),
            used: now(),
        };
        self.kept.put(id, device).await.expect("put");
    }

    pub async fn use_at(&self, used: i64) {
        for device in self.kept.all() {
            let device = Device {
                used,
                ..Device::clone(&device)
            };
            self.kept
                .put(&device.id.clone(), device)
                .await
                .expect("put");
        }
    }
}
