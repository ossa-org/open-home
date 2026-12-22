use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use open_home_documents::{Document, Documents};
use open_home_protocol::{Manifest, PluginId};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::Outcome;

/// A kind of database that can hold the documents of plugins.
#[async_trait]
pub trait DatabaseEngine: Send + Sync {
    /// The name a person chooses it by, such as `postgres`.
    fn kind(&self) -> &'static str;
    /// Connects, and says why it does not work. The same address gives the same connection.
    async fn connect(&self, address: &str) -> Outcome<Arc<dyn Places>>;
}

/// The room every plugin has in one database.
#[async_trait]
pub trait Places: Send + Sync {
    fn of(&self, owner: &str) -> Arc<dyn Documents>;
    /// Makes these the only documents of the owner, or changes nothing.
    async fn replace(&self, owner: &str, documents: Vec<Document>) -> Outcome<()>;
}

/// A kind of place where backups are kept.
#[async_trait]
pub trait BackupPlace: Send + Sync {
    fn kind(&self) -> &'static str;
    async fn check(&self, address: &str) -> Outcome<()>;
    async fn write(&self, address: &str, owner: &str, name: &str, bytes: &[u8]) -> Outcome<()>;
    async fn read(&self, address: &str, owner: &str, name: &str) -> Outcome<Vec<u8>>;
    /// The names and sizes, in the order of the names.
    async fn list(&self, address: &str, owner: &str) -> Outcome<Vec<(String, u64)>>;
    async fn remove(&self, address: &str, owner: &str, name: &str) -> Outcome<()>;
}

/// A package that was checked and unpacked, and is not installed yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unpacked {
    pub ticket: String,
    pub manifest: Manifest,
    pub source: Option<String>,
}

/// Gets packages and keeps the installed ones.
#[async_trait]
pub trait Packages: Send + Sync {
    /// Gets the latest release of a repository for this system.
    async fn fetch(&self, source: &str) -> Outcome<Unpacked>;
    /// The version of the latest release. Nothing is downloaded.
    async fn latest(&self, source: &str) -> Outcome<String>;
    async fn unpack(&self, bytes: Vec<u8>) -> Outcome<Unpacked>;
    /// Puts an unpacked package in place. The one that was there can come back with `go_back`.
    async fn install(&self, ticket: &str, user: u32) -> Outcome<Manifest>;
    /// Brings the version before back. Doing it twice is the same as once.
    async fn go_back(&self, plugin: &PluginId) -> Outcome<()>;
    async fn remove(&self, plugin: &PluginId) -> Outcome<()>;
    /// What waits behind a ticket. It is still there after a restart.
    fn unpacked(&self, ticket: &str) -> Outcome<Unpacked>;
    /// The package that is in place, if it is whole and made for this system.
    fn installed(&self, plugin: &PluginId) -> Option<Manifest>;
}

/// A plugin that can be found without knowing its address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub id: PluginId,
    pub name: String,
    pub description: String,
    pub source: String,
}

/// A list of plugins.
#[async_trait]
pub trait Catalog: Send + Sync {
    async fn offers(&self) -> Vec<Offer>;
}

/// What it takes to start a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub plugin: PluginId,
    pub program: String,
    pub user: u32,
}

/// Anything the bus can run over.
pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

/// Starts plugins.
#[async_trait]
pub trait Runner: Send + Sync {
    /// Starts a process and returns it once it has connected to the bus.
    async fn run(&self, launch: &Launch) -> Outcome<Running>;
    /// The socket where a plugin shows its view.
    fn view(&self, plugin: &PluginId) -> PathBuf;
    /// The share of one processor and the bytes of memory a process uses.
    fn usage(&self, process: u32) -> Option<(f64, u64)>;
}

/// A process that runs. Dropping `stop` asks it to end, and kills it when it does not.
#[allow(missing_debug_implementations)]
pub struct Running {
    pub process: u32,
    pub stream: Box<dyn Stream>,
    pub lines: mpsc::Receiver<String>,
    pub ended: tokio::sync::oneshot::Receiver<String>,
    pub stop: tokio::sync::oneshot::Sender<()>,
}

/// A certificate with the ones that vouch for it, and its key, both as PEM.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Certificate {
    pub chain: String,
    pub key: String,
}

impl std::fmt::Debug for Certificate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Certificate")
            .finish_non_exhaustive()
    }
}

/// What a certificate says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificateFacts {
    pub names: Vec<String>,
    pub key: String,
    pub until: i64,
    /// The SHA-256 of the DER of the first certificate of the chain, as hex. Empty in a document
    /// from before it was kept.
    #[serde(default)]
    pub leaf: String,
}

/// Makes certificates and looks into those of others.
pub trait Certifier: Send + Sync {
    /// The best one first, and then one for who does not understand it.
    fn make(&self) -> Outcome<Vec<Certificate>>;
    /// Refuses one that could not be used now.
    fn check(&self, certificate: &Certificate) -> Outcome<CertificateFacts>;
}
