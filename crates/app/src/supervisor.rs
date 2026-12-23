use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use open_home_documents::Documents;
use open_home_protocol::{Failure, FailureCode, LogLine, Manifest, Peer, PluginId, method};
use serde::Serialize;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};

use crate::ports::{Launch, Runner, Running};
use crate::{Hub, Meter, Outcome};

const LINES: usize = 1000;
const LINE_CHARS: usize = 2000;
const START_PATIENCE: Duration = Duration::from_secs(30);
const STOP_PATIENCE: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(15);
const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// How a plugin is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "reason", rename_all = "lowercase")]
pub enum Health {
    Starting,
    Running,
    Degraded(String),
    Failing(String),
    Stopped,
}

/// One line a plugin wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogEntry {
    pub at: String,
    #[serde(flatten)]
    pub line: LogLine,
}

type Log = Arc<Mutex<VecDeque<LogEntry>>>;

static RUNS: AtomicU64 = AtomicU64::new(1);

struct Slot {
    run: u64,
    health: watch::Receiver<Health>,
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// Keeps plugins running: starts them, watches them and starts them again.
pub(crate) struct Supervisor {
    hub: Arc<Hub>,
    meter: Arc<Meter>,
    runner: Arc<dyn Runner>,
    slots: Mutex<HashMap<PluginId, Slot>>,
    logs: Mutex<HashMap<PluginId, Log>>,
}

impl Supervisor {
    pub fn new(hub: Arc<Hub>, meter: Arc<Meter>, runner: Arc<dyn Runner>) -> Self {
        Self {
            hub,
            meter,
            runner,
            slots: Mutex::default(),
            logs: Mutex::default(),
        }
    }

    pub async fn start(&self, manifest: &Manifest, user: u32, documents: Arc<dyn Documents>) {
        self.stop(&manifest.id).await;
        let (health, seen) = watch::channel(Health::Starting);
        let (stop, stopped) = watch::channel(false);
        let keeper = Keeper {
            hub: self.hub.clone(),
            meter: self.meter.clone(),
            runner: self.runner.clone(),
            manifest: manifest.clone(),
            launch: Launch {
                plugin: manifest.id.clone(),
                program: manifest.run.clone(),
                user,
            },
            documents,
            log: self.log(&manifest.id),
            health,
            stopped,
        };
        let slot = Slot {
            run: RUNS.fetch_add(1, Ordering::Relaxed),
            health: seen,
            stop,
            task: tokio::spawn(keeper.keep()),
        };
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(manifest.id.clone(), slot);
    }

    /// Asks a plugin to end and returns once it has.
    pub async fn stop(&self, plugin: &PluginId) {
        let slot = self
            .slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(plugin);
        if let Some(slot) = slot {
            let _ = slot.stop.send(true);
            let _ = slot.task.await;
        }
    }

    pub async fn stop_all(&self) {
        let slots: Vec<_> = self
            .slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .map(|(_, slot)| slot)
            .collect();
        for slot in &slots {
            let _ = slot.stop.send(true);
        }
        for slot in slots {
            let _ = slot.task.await;
        }
    }

    pub fn health(&self, plugin: &PluginId) -> Health {
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(plugin)
            .map_or(Health::Stopped, |slot| slot.health.borrow().clone())
    }

    /// Which start of the plugin this is: it changes with every install, update, rollback and
    /// switch, and is none while the plugin is stopped or removed.
    pub fn run(&self, plugin: &PluginId) -> Option<u64> {
        let slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        slots.get(plugin).map(|slot| slot.run)
    }

    /// Waits until the plugin runs, or says why it does not.
    pub async fn ready(&self, plugin: &PluginId) -> Outcome<()> {
        let health = self
            .slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(plugin)
            .map(|slot| slot.health.clone());
        let Some(mut health) = health else {
            return Err(Failure::gone());
        };
        let settled = health.wait_for(|health| !matches!(health, Health::Starting));
        match settled.await.as_deref() {
            Ok(Health::Failing(reason) | Health::Degraded(reason)) => Err(Failure::failed(reason)),
            Ok(Health::Running) => Ok(()),
            _ => Err(Failure::gone()),
        }
    }

    pub fn lines(&self, plugin: &PluginId) -> Vec<LogEntry> {
        self.log(plugin)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    pub fn forget(&self, plugin: &PluginId) {
        self.logs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(plugin);
    }

    fn log(&self, plugin: &PluginId) -> Log {
        self.logs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(plugin.clone())
            .or_default()
            .clone()
    }
}

struct Keeper {
    hub: Arc<Hub>,
    meter: Arc<Meter>,
    runner: Arc<dyn Runner>,
    manifest: Manifest,
    launch: Launch,
    documents: Arc<dyn Documents>,
    log: Log,
    health: watch::Sender<Health>,
    stopped: watch::Receiver<bool>,
}

impl Keeper {
    async fn keep(mut self) {
        let mut pause = FIRST_PAUSE;
        loop {
            let began = Instant::now();
            let mut stopped = self.stopped.clone();
            let started = tokio::select! {
                started = self.runner.run(&self.launch) => started,
                () = told(&mut stopped) => break,
            };
            let reason = match started {
                Ok(running) => match self.live(running).await {
                    Some(reason) => reason,
                    None => break,
                },
                Err(failure) => failure.message,
            };
            tracing::warn!(plugin = %self.manifest.id, reason, "a plugin ended");
            note(&self.log, "error", reason.clone());
            self.health.send_replace(Health::Failing(reason));
            if began.elapsed() > LONGEST_PAUSE {
                pause = FIRST_PAUSE;
            }
            tokio::select! {
                () = sleep(pause) => {}
                () = told(&mut self.stopped) => break,
            }
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
        self.health.send_replace(Health::Stopped);
    }

    /// Stays with one process until it ends. Returns why, or nothing when it was told to stop.
    async fn live(&self, running: Running) -> Option<String> {
        let Running {
            process,
            stream,
            lines,
            mut ended,
            stop,
        } = running;
        let plugin = &self.manifest.id;
        self.meter.count(plugin, |numbers| numbers.starts += 1);
        tokio::spawn(write_down(self.log.clone(), lines));
        let peer = self
            .hub
            .attach(&self.manifest, self.documents.clone(), stream);
        let mut stopped = self.stopped.clone();
        let reason = tokio::select! {
            reason = &mut ended => {
                self.hub.detach(plugin);
                return Some(reason.unwrap_or_else(|_| "the plugin ended".to_owned()));
            }
            reason = self.watch(&peer, process) => Some(reason),
            () = told(&mut stopped) => {
                let _ = peer.ask::<()>(method::STOP, &(), STOP_PATIENCE).await;
                None
            }
        };
        self.hub.detach(plugin);
        drop(stop);
        let _ = timeout(STOP_PATIENCE, ended).await;
        reason
    }

    /// Asks the plugin now and then whether it is well. Returns when it never became so.
    async fn watch(&self, peer: &Peer, process: u32) -> String {
        let ready = async {
            while let Err(failure) = peer.ask::<()>(method::PING, &(), CHECK_EVERY).await {
                if failure.code == FailureCode::Unavailable {
                    sleep(Duration::from_millis(50)).await;
                }
            }
        };
        if timeout(START_PATIENCE, ready).await.is_err() {
            return "the plugin did not become ready in 30 seconds".to_owned();
        }
        self.health.send_replace(Health::Running);
        let mut checks = interval(CHECK_EVERY);
        checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            checks.tick().await;
            if let Some((processor, memory)) = self.runner.usage(process) {
                self.meter.count(&self.manifest.id, |numbers| {
                    numbers.processor = processor;
                    numbers.memory = memory;
                });
            }
            let health = match peer.ask::<()>(method::PING, &(), CHECK_EVERY).await {
                Ok(()) => Health::Running,
                Err(failure) => Health::Degraded(failure.message),
            };
            self.health.send_if_modified(|current| {
                let changed = *current != health;
                *current = health;
                changed
            });
        }
    }
}

/// Returns once the plugin was told to stop.
async fn told(stopped: &mut watch::Receiver<bool>) {
    let _ = stopped.wait_for(|stop| *stop).await;
}

async fn write_down(log: Log, mut lines: mpsc::Receiver<String>) {
    while let Some(text) = lines.recv().await {
        match serde_json::from_str::<LogLine>(&text) {
            Ok(line) => keep(&log, line),
            Err(_) => note(&log, "info", text),
        }
    }
}

fn note(log: &Log, level: &str, text: String) {
    keep(
        log,
        LogLine {
            level: level.to_owned(),
            text,
            trace: None,
        },
    );
}

fn keep(log: &Log, mut line: LogLine) {
    if line.text.len() > LINE_CHARS {
        line.text = line.text.chars().take(LINE_CHARS).collect();
    }
    let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
    if log.len() == LINES {
        log.pop_front();
    }
    log.push_back(LogEntry {
        at: jiff::Timestamp::now().to_string(),
        line,
    });
}
