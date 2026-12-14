use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use open_home_documents::Documents;
use open_home_protocol::{
    Access, Act, Action, Caller, DocumentQuery, DocumentsPage, EventReport, Failure, FailureCode,
    Handler, Hello, Kind, Level, Manifest, MetricReport, PROTOCOL, Peer, PluginId, Request, Seen,
    Thing, ThingRef, Trace, Update, ValuesReport, Watch, Welcome, method,
};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use crate::ports::Stream;
use crate::{Audit, Meter, Outcome, Secrets, stored};

const SIGNALS: usize = 4096;
const THINGS: usize = 2000;
const PATIENCE: Duration = Duration::from_secs(60);

/// Somebody who asks: a person or a plugin. The same rule decides for both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub name: String,
    pub access: Access,
}

/// A thing with the level the one who looks has on it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    pub plugin: PluginId,
    pub level: Level,
    pub thing: Arc<Thing>,
}

/// Something changed. It names the thing only, so a slow reader always gets the newest state.
#[derive(Debug, Clone)]
pub enum Signal {
    Changed(ThingRef),
    Event(PluginId, Arc<EventReport>),
}

/// One thing that was done, for finding out later what led to what.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub trace: String,
    pub hop: u8,
    pub at: String,
    pub by: String,
    pub plugin: PluginId,
    pub thing: String,
    pub what: String,
    pub millis: f64,
    pub outcome: &'static str,
}

#[derive(Default)]
struct Desk {
    peer: Option<Peer>,
    things: BTreeMap<String, Arc<Thing>>,
}

/// The bus. Every message between a person, a thing and a plugin passes here, and here only is
/// decided who may do what.
pub struct Hub {
    desks: RwLock<HashMap<PluginId, Desk>>,
    signals: broadcast::Sender<Signal>,
    meter: Arc<Meter>,
    audit: Audit,
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Hub").finish_non_exhaustive()
    }
}

impl Hub {
    pub(crate) fn new(meter: Arc<Meter>, audit: Audit) -> Self {
        Self {
            desks: RwLock::default(),
            signals: broadcast::channel(SIGNALS).0,
            meter,
            audit,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Signal> {
        self.signals.subscribe()
    }

    /// Everything the one who asks may see.
    pub fn visible(&self, access: &Access) -> Vec<Shown> {
        let desks = self.desks.read().unwrap_or_else(PoisonError::into_inner);
        let mut shown: Vec<_> = desks
            .iter()
            .flat_map(|(plugin, desk)| desk.things.values().map(move |thing| (plugin, thing)))
            .filter_map(|(plugin, thing)| show(access, plugin, thing))
            .collect();
        shown.sort_by(|left, right| {
            (&left.plugin, &left.thing.title, &left.thing.id).cmp(&(
                &right.plugin,
                &right.thing.title,
                &right.thing.id,
            ))
        });
        shown
    }

    /// One thing, or nothing when it is not there or not for these eyes.
    pub fn look(&self, access: &Access, at: &ThingRef) -> Option<Shown> {
        let desks = self.desks.read().unwrap_or_else(PoisonError::into_inner);
        let thing = desks.get(&at.plugin)?.things.get(&at.thing)?;
        show(access, &at.plugin, thing)
    }

    /// What somebody may do in the view of a plugin. Nothing when they may not open it.
    pub fn caller(&self, principal: &Principal, plugin: &PluginId) -> Option<Caller> {
        let all = principal.access.on_plugin(plugin);
        let desks = self.desks.read().unwrap_or_else(PoisonError::into_inner);
        let things: BTreeMap<_, _> = desks
            .get(plugin)
            .into_iter()
            .flat_map(|desk| &desk.things)
            .filter_map(|(id, thing)| {
                let level = principal.access.on_thing(plugin, thing)?;
                Some((id.clone(), level))
            })
            .collect();
        (all.is_some() || !things.is_empty()).then(|| Caller {
            person: principal.name.clone(),
            all,
            things,
        })
    }

    /// Writes a property or calls an action, after every check there is.
    pub async fn act(&self, principal: &Principal, act: Act) -> Outcome<Value> {
        let plugin = act
            .plugin
            .clone()
            .ok_or_else(|| Failure::new(FailureCode::Invalid, "the plugin is not named"))?;
        let trace = match &act.trace {
            Some(cause) => cause.clone(),
            None => Trace {
                id: Secrets::id()?,
                hop: 0,
            },
        };
        let at = ThingRef::new(plugin, act.thing.clone());
        let what = act.action.name().to_owned();
        let began = Instant::now();
        let outcome = self.pass(principal, &at, act, &trace).await;
        let took = began.elapsed();
        let failure = outcome.as_ref().err().map(|failure| failure.code);
        let result = failure.map_or("done", FailureCode::name);
        self.audit
            .note(&principal.name, &what, &at.to_string(), result);
        let span = Span {
            trace: trace.id,
            hop: trace.hop,
            at: jiff::Timestamp::now().to_string(),
            by: principal.name.clone(),
            plugin: at.plugin,
            thing: at.thing,
            what,
            millis: took.as_secs_f64() * 1000.0,
            outcome: result,
        };
        self.meter.acted(span, took, failure);
        outcome
    }

    async fn pass(
        &self,
        principal: &Principal,
        at: &ThingRef,
        act: Act,
        trace: &Trace,
    ) -> Outcome<Value> {
        let unknown = || Failure::new(FailureCode::NotFound, format!("there is no thing `{at}`"));
        let shown = self.look(&principal.access, at).ok_or_else(unknown)?;
        check(&shown, &act.action)?;
        let peer = self.peer(&at.plugin)?;
        let next = trace.next().ok_or_else(|| {
            Failure::new(
                FailureCode::Refused,
                "this was caused by itself, over and over, and was stopped",
            )
        })?;
        let mut act = act.on_behalf(Some(principal.name.clone()), Some(next));
        act.plugin = None;
        peer.ask(method::ACT, &act, PATIENCE).await
    }

    /// The connection to a plugin that runs.
    pub(crate) fn peer(&self, plugin: &PluginId) -> Outcome<Peer> {
        self.desks
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(plugin)
            .and_then(|desk| desk.peer.clone())
            .ok_or_else(|| Failure::new(FailureCode::Unavailable, "the plugin is not running"))
    }

    /// Takes a plugin onto the bus.
    pub(crate) fn attach(
        self: &Arc<Self>,
        manifest: &Manifest,
        documents: Arc<dyn Documents>,
        stream: Box<dyn Stream>,
    ) -> Peer {
        let peer = Peer::start_with(stream, |peer| {
            Arc::new(Guest {
                hub: self.clone(),
                manifest: manifest.clone(),
                principal: Principal {
                    name: manifest.id.to_string(),
                    access: manifest.access(),
                },
                documents,
                watched: Arc::default(),
                following: OnceLock::new(),
                peer: peer.clone(),
            })
        });
        self.change(|desks| {
            desks.insert(
                manifest.id.clone(),
                Desk {
                    peer: Some(peer.clone()),
                    things: BTreeMap::new(),
                },
            );
        });
        peer
    }

    /// Leaves the things of a plugin in sight, but out of reach.
    pub(crate) fn detach(&self, plugin: &PluginId) {
        let mut changed = Vec::new();
        self.change(|desks| {
            let Some(desk) = desks.get_mut(plugin) else {
                return;
            };
            desk.peer = None;
            for (id, thing) in &mut desk.things {
                Arc::make_mut(thing).available = false;
                changed.push(id.clone());
            }
        });
        self.signal(plugin, changed);
    }

    /// Takes a plugin and its things off the bus.
    pub(crate) fn forget(&self, plugin: &PluginId) {
        let mut gone = Vec::new();
        self.change(|desks| {
            if let Some(desk) = desks.remove(plugin) {
                gone = desk.things.into_keys().collect();
            }
        });
        self.signal(plugin, gone);
    }

    fn change(&self, change: impl FnOnce(&mut HashMap<PluginId, Desk>)) {
        change(&mut self.desks.write().unwrap_or_else(PoisonError::into_inner));
    }

    fn signal(&self, plugin: &PluginId, things: impl IntoIterator<Item = String>) {
        for thing in things {
            let _ = self
                .signals
                .send(Signal::Changed(ThingRef::new(plugin.clone(), thing)));
        }
    }

    fn put(&self, plugin: &PluginId, thing: Thing) -> Outcome<()> {
        let bad = |message: String| Failure::new(FailureCode::Invalid, message);
        thing.check().map_err(|error| bad(error.to_string()))?;
        let id = thing.id.clone();
        let mut outcome = Ok(());
        self.change(|desks| {
            let Some(desk) = desks.get_mut(plugin) else {
                return;
            };
            if desk.things.len() >= THINGS && !desk.things.contains_key(&id) {
                outcome = Err(bad(format!("a plugin can have up to {THINGS} things")));
                return;
            }
            desk.things.insert(id.clone(), Arc::new(thing));
        });
        outcome?;
        self.signal(plugin, [id]);
        Ok(())
    }

    fn set(&self, plugin: &PluginId, report: ValuesReport) -> Outcome<()> {
        let mut outcome = Err(Failure::new(
            FailureCode::NotFound,
            format!("there is no thing `{}`", report.thing),
        ));
        let mut changed = false;
        self.change(|desks| {
            let thing = desks
                .get_mut(plugin)
                .and_then(|desk| desk.things.get_mut(&report.thing));
            let Some(thing) = thing else {
                return;
            };
            outcome = Ok(());
            if let Some(name) = report
                .values
                .keys()
                .find(|name| !thing.properties.contains_key(*name))
            {
                outcome = Err(Failure::new(
                    FailureCode::Invalid,
                    format!("`{}` has no property `{name}`", report.thing),
                ));
                return;
            }
            changed = report
                .values
                .iter()
                .any(|(name, value)| thing.values.get(name) != Some(value));
            if changed {
                Arc::make_mut(thing).values.extend(report.values);
            }
        });
        outcome?;
        if changed {
            self.signal(plugin, [report.thing]);
        }
        Ok(())
    }
}

/// Copies a thing for somebody. Values that are secret stay behind.
fn show(access: &Access, plugin: &PluginId, thing: &Arc<Thing>) -> Option<Shown> {
    let level = access.on_thing(plugin, thing)?;
    let mut thing = thing.clone();
    if thing.properties.values().any(|property| property.secret) {
        let open = Arc::make_mut(&mut thing);
        let properties = &open.properties;
        open.values
            .retain(|name, _| properties.get(name).is_some_and(|one| !one.secret));
    }
    Some(Shown {
        plugin: plugin.clone(),
        level,
        thing,
    })
}

fn check(shown: &Shown, action: &Action) -> Outcome<()> {
    let fail = |code, message: &str| Err(Failure::new(code, message));
    let thing = &shown.thing;
    let (needed, schema, value) = match action {
        Action::Write { property, value } => match thing.properties.get(property) {
            Some(known) if known.writable => {
                (known.level_to_write(), Some(&known.schema), Some(value))
            }
            Some(_) => return fail(FailureCode::Invalid, "this property is for reading only"),
            None => return fail(FailureCode::NotFound, "there is no such property"),
        },
        Action::Call { action, input } => match thing.actions.get(action) {
            Some(known) if !known.ready => {
                return fail(FailureCode::Unavailable, "this cannot be done right now");
            }
            Some(known) => (known.level_to_call(), known.input.as_ref(), Some(input)),
            None => return fail(FailureCode::NotFound, "there is no such action"),
        },
        _ => return fail(FailureCode::Invalid, "this portal cannot do that"),
    };
    if shown.level < needed {
        return fail(FailureCode::Refused, "you are not allowed to do this");
    }
    if !thing.available {
        return fail(FailureCode::Unavailable, "this thing cannot be reached");
    }
    match (schema, value) {
        (Some(schema), Some(value)) => schema
            .check(value)
            .map_err(|error| Failure::new(FailureCode::Invalid, error.to_string())),
        _ => Ok(()),
    }
}

type Watched = Arc<Mutex<BTreeSet<Kind>>>;

/// The portal's end of the connection to one plugin.
struct Guest {
    hub: Arc<Hub>,
    manifest: Manifest,
    principal: Principal,
    documents: Arc<dyn Documents>,
    watched: Watched,
    following: OnceLock<()>,
    peer: Peer,
}

impl Guest {
    fn hello(&self, hello: &Hello) -> Outcome<Welcome> {
        if hello.plugin != self.manifest.id || hello.protocol != PROTOCOL {
            return Err(Failure::new(
                FailureCode::Refused,
                format!(
                    "this is the place of `{}` with protocol {PROTOCOL}",
                    self.manifest.id
                ),
            ));
        }
        Ok(Welcome {
            protocol: PROTOCOL,
            home: env!("CARGO_PKG_VERSION").to_owned(),
        })
    }

    async fn watch(&self, watch: Watch) -> Outcome<()> {
        if !self.manifest.uses.iter().any(|wish| wish.is == watch.is) {
            return Err(Failure::new(
                FailureCode::Refused,
                format!(
                    "the manifest does not ask for things that are `{}`",
                    watch.is
                ),
            ));
        }
        self.watched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(watch.is.clone());
        if self.following.set(()).is_ok() {
            tokio::spawn(follow(
                self.hub.clone(),
                self.principal.access.clone(),
                self.manifest.id.clone(),
                self.watched.clone(),
                self.peer.clone(),
                self.hub.subscribe(),
            ));
        }
        for shown in self.hub.visible(&self.principal.access) {
            if shown.thing.is.contains(&watch.is) && shown.plugin != self.manifest.id {
                tell(&self.peer, seen(shown)).await;
            }
        }
        Ok(())
    }

    async fn read(&self, request: &Request) -> Outcome<Value> {
        match request.method.as_str() {
            method::HELLO => json(&self.hello(&request.read()?)?),
            method::WATCH => self.watch(request.read()?).await.map(|()| Value::Null),
            method::ACT => {
                let mut act: Act = request.read()?;
                act.by = None;
                self.hub.act(&self.principal, act).await
            }
            method::DOCUMENTS_GET => {
                let query: DocumentQuery = request.read()?;
                let found = self.documents.get(&query.collection, &query.key).await;
                json(
                    &found
                        .map_err(stored)?
                        .map(|value| open_home_documents::Document {
                            collection: query.collection,
                            key: query.key,
                            value,
                        }),
                )
            }
            method::DOCUMENTS_LIST => {
                let documents = match request.read()? {
                    Some(DocumentQuery { collection, key }) => {
                        self.documents.list(&collection, &key).await
                    }
                    None => self.documents.all().await,
                }
                .map_err(stored)?;
                json(&DocumentsPage { documents })
            }
            method::DOCUMENTS_APPLY => {
                let update: Update = request.read()?;
                let done = self.documents.apply(update.changes).await;
                done.map(|()| Value::Null).map_err(stored)
            }
            _ => Err(request.unknown()),
        }
    }

    fn hear(&self, request: &Request) -> Outcome<()> {
        let plugin = &self.manifest.id;
        let meter = &self.hub.meter;
        match request.method.as_str() {
            method::THINGS_PUT => {
                meter.count(plugin, |numbers| numbers.changes += 1);
                self.hub.put(plugin, request.read()?)
            }
            method::THINGS_REMOVE => {
                let id: String = request.read()?;
                self.hub.change(|desks| {
                    if let Some(desk) = desks.get_mut(plugin) {
                        desk.things.remove(&id);
                    }
                });
                self.hub.signal(plugin, [id]);
                Ok(())
            }
            method::PROPERTIES_SET => {
                meter.count(plugin, |numbers| numbers.changes += 1);
                self.hub.set(plugin, request.read()?)
            }
            method::EVENT_EMIT => {
                let report: EventReport = request.read()?;
                meter.count(plugin, |numbers| numbers.events += 1);
                let _ = self
                    .hub
                    .signals
                    .send(Signal::Event(plugin.clone(), Arc::new(report)));
                Ok(())
            }
            method::METRIC => {
                let report: MetricReport = request.read()?;
                if !self.manifest.metrics.contains(&report.name) {
                    return Err(Failure::new(
                        FailureCode::Invalid,
                        "a metric has to be named in the manifest",
                    ));
                }
                meter.count(plugin, |numbers| {
                    numbers.own.insert(report.name, report.value);
                });
                Ok(())
            }
            _ => Err(request.unknown()),
        }
    }
}

fn json(value: &impl Serialize) -> Outcome<Value> {
    serde_json::to_value(value).map_err(Failure::failed)
}

#[async_trait]
impl Handler for Guest {
    async fn ask(&self, request: Request) -> Outcome<Value> {
        self.hub
            .meter
            .count(&self.manifest.id, |numbers| numbers.requests += 1);
        self.read(&request).await
    }

    async fn tell(&self, request: Request) {
        if let Err(error) = self.hear(&request) {
            tracing::warn!(plugin = %self.manifest.id, message = request.method, %error, "a plugin sent something that cannot be used");
        }
    }
}

fn seen(shown: Shown) -> Seen {
    Seen::Thing {
        plugin: shown.plugin,
        thing: Box::new(Arc::unwrap_or_clone(shown.thing)),
    }
}

async fn tell(peer: &Peer, seen: Seen) {
    let _ = peer.tell(method::SEEN, &seen).await;
}

/// Tells a plugin what happens to the things of others that it watches.
async fn follow(
    hub: Arc<Hub>,
    access: Access,
    own: PluginId,
    watched: Watched,
    peer: Peer,
    mut signals: broadcast::Receiver<Signal>,
) {
    let wanted = |thing: &Thing| {
        let watched = watched.lock().unwrap_or_else(PoisonError::into_inner);
        thing.is.iter().any(|is| watched.contains(is))
    };
    let mut known: BTreeSet<_> = hub
        .visible(&access)
        .into_iter()
        .filter(|shown| shown.plugin != own)
        .map(|shown| ThingRef::new(shown.plugin, shown.thing.id.clone()))
        .collect();
    loop {
        let signal = tokio::select! {
            signal = signals.recv() => signal,
            () = peer.closed() => return,
        };
        match signal {
            Ok(Signal::Changed(at)) if at.plugin != own => {
                match hub.look(&access, &at).filter(|shown| wanted(&shown.thing)) {
                    Some(shown) => {
                        known.insert(at);
                        tell(&peer, seen(shown)).await;
                    }
                    None if known.remove(&at) => tell(&peer, Seen::Gone { thing: at }).await,
                    None => {}
                }
            }
            Ok(Signal::Event(plugin, report)) if plugin != own => {
                let at = ThingRef::new(plugin.clone(), report.thing.clone());
                if hub
                    .look(&access, &at)
                    .is_some_and(|shown| wanted(&shown.thing))
                {
                    let report = Arc::unwrap_or_clone(report);
                    tell(&peer, Seen::Event { plugin, report }).await;
                }
            }
            Ok(_) => {}
            Err(RecvError::Lagged(events)) => {
                tell(&peer, Seen::Missed { events }).await;
                for shown in hub.visible(&access) {
                    if shown.plugin != own && wanted(&shown.thing) {
                        tell(&peer, seen(shown)).await;
                    }
                }
            }
            Err(RecvError::Closed) => return,
        }
    }
}
