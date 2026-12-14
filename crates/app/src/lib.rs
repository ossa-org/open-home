//! What the portal does, without a word about HTTP, processes or files. Those are behind ports.

mod audit;
mod backups;
mod boards;
mod hub;
mod installs;
mod meter;
mod people;
mod plugins;
mod portal;
mod ports;
mod records;
mod secrets;
mod shelf;
mod supervisor;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;

pub use audit::{Audit, AuditEntry};
pub use backups::BackupFile;
pub use boards::{Board, Boards, Widget};
pub use hub::{Hub, Principal, Shown, Signal, Span};
pub use meter::{Meter, PluginNumbers};
pub use people::{NewPerson, People, SignedIn};
pub use plugins::{Choices, PluginView};
pub use portal::{AppLink, MODEL, Portal, PortalParts};
pub use ports::{
    BackupPlace, Catalog, DatabaseEngine, Launch, Offer, Packages, Places, Runner, Running, Stream,
    Unpacked,
};
pub use records::{Every, Person, Place, PluginRecord, Role};
pub use secrets::Secrets;
pub use supervisor::{Health, LogEntry};

use open_home_documents::DocumentsError;
use open_home_protocol::{Failure, FailureCode};

/// What a use case of the portal comes to.
pub type Outcome<T> = Result<T, Failure>;

pub(crate) fn stored(error: DocumentsError) -> Failure {
    match error {
        DocumentsError::Database(_) => Failure::failed(error),
        _ => invalid(error.to_string()),
    }
}

pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::new(FailureCode::Invalid, message)
}

pub(crate) fn missing(message: impl Into<String>) -> Failure {
    Failure::new(FailureCode::NotFound, message)
}

pub(crate) fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}
