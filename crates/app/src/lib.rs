//! What the portal does, without a word about HTTP, processes or files. Those are behind ports.

mod attempts;
mod audit;
#[cfg(test)]
mod authenticator;
mod backups;
mod boards;
mod certificates;
mod codes;
#[cfg(test)]
mod device_tests;
mod devices;
mod guards;
mod hub;
mod identity;
mod installs;
mod meter;
mod pairing;
mod passes;
mod people;
mod plugins;
mod portal;
mod ports;
mod puzzle;
mod records;
mod secrets;
mod shelf;
mod strength;
mod supervisor;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod updates;

pub use altcha::{Challenge, Payload};
pub use audit::{Audit, AuditEntry};
pub use backups::BackupFile;
pub use boards::{Board, Boards, Widget};
pub use certificates::{CertificateView, Certificates};
pub use devices::{Admitted, Begun, DeviceView, Greeting, Joining, Owned, Seat};
pub use guards::{CodeSetup, PasskeyQuestion, PasskeyView, Protection};
pub use hub::{Hub, Principal, Shown, Signal, Span};
pub use meter::{Meter, PluginNumbers};
pub use people::{Entry, Key, NewPerson, People, SignedIn};
pub use plugins::{Choices, PluginView};
pub use portal::{AppLink, MODEL, Portal, PortalParts};
pub use ports::{
    BackupPlace, Catalog, Certificate, CertificateFacts, Certifier, DatabaseEngine, Launch, Offer,
    Packages, Places, Runner, Running, Stream, Unpacked,
};
pub use puzzle::Puzzles;
pub use records::{Degrees, Every, Look, Mode, Notice, Person, Place, PluginRecord, Role};
pub use secrets::Secrets;
pub use supervisor::{Health, LogEntry};
pub use webauthn_rs::prelude::{PublicKeyCredential, RegisterPublicKeyCredential};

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
