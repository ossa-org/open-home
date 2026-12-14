//! The outside world of the portal: databases, processes, packages and folders.

mod catalog;
mod certifier;
mod databases;
mod folder;
mod packages;
mod processes;

pub use catalog::JsonCatalog;
pub use certifier::OwnCertifier;
pub use databases::{POSTGRES, PostgresEngine, SQLITE, SqliteEngine};
pub use folder::{FOLDER, Folder};
pub use packages::Releases;
pub use processes::Processes;

use std::path::Path;

use open_home_app::Outcome;
use open_home_protocol::{Failure, FailureCode};

fn bad(message: impl Into<String>) -> Failure {
    Failure::new(FailureCode::Invalid, message)
}

/// Makes a folder that nobody else can look into.
fn private_folder(path: &Path) -> Outcome<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path)
        .and_then(|()| std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)))
        .map_err(|error| Failure::failed(format!("{}: {error}", path.display())))
}

/// Gives a folder to the user of a plugin, when the portal may do that.
fn hand_over(path: &Path, user: u32) -> Outcome<()> {
    if rustix::process::geteuid().is_root() {
        std::os::unix::fs::chown(path, Some(user), Some(user)).map_err(Failure::failed)?;
    }
    Ok(())
}
