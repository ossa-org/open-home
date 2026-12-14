use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use open_home_app::{BackupPlace, Outcome};
use open_home_protocol::{Failure, FailureCode};

use crate::{bad, private_folder};

pub const FOLDER: &str = "folder";

/// Keeps backups in a folder, such as a disk or a share that is mounted into the container.
#[derive(Debug, Clone, Copy, Default)]
pub struct Folder;

async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> Outcome<T> + Send + 'static,
) -> Outcome<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(Failure::failed)?
}

fn file(address: &str, owner: &str, name: &str) -> PathBuf {
    Path::new(address).join(owner).join(name)
}

/// Writes next to the file first, so that a full disk leaves no half of a backup.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let half = path.with_extension("part");
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true).truncate(true).mode(0o600);
    let written = options.open(&half).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let done = written.and_then(|()| std::fs::rename(&half, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&half);
    }
    done
}

#[async_trait]
impl BackupPlace for Folder {
    fn kind(&self) -> &'static str {
        FOLDER
    }

    async fn check(&self, address: &str) -> Outcome<()> {
        let path = PathBuf::from(address);
        if !path.is_absolute() {
            return Err(bad("the address is the full path of a folder"));
        }
        aside(move || {
            let probe = path.join(".open-home");
            std::fs::create_dir_all(&path)
                .and_then(|()| write(&probe, b""))
                .and_then(|()| std::fs::remove_file(&probe))
                .map_err(|error| bad(format!("this folder is not writable: {error}")))
        })
        .await
    }

    async fn write(&self, address: &str, owner: &str, name: &str, bytes: &[u8]) -> Outcome<()> {
        let path = file(address, owner, name);
        let bytes = bytes.to_vec();
        aside(move || {
            private_folder(path.parent().unwrap_or(&path))?;
            write(&path, &bytes).map_err(Failure::failed)
        })
        .await
    }

    async fn read(&self, address: &str, owner: &str, name: &str) -> Outcome<Vec<u8>> {
        let path = file(address, owner, name);
        aside(move || {
            std::fs::read(path)
                .map_err(|_| Failure::new(FailureCode::NotFound, "there is no such backup"))
        })
        .await
    }

    async fn list(&self, address: &str, owner: &str) -> Outcome<Vec<(String, u64)>> {
        let folder = Path::new(address).join(owner);
        aside(move || {
            let Ok(entries) = std::fs::read_dir(folder) else {
                return Ok(Vec::new());
            };
            let mut files: Vec<_> = entries
                .filter_map(|entry| {
                    let entry = entry.ok()?;
                    let name = entry.file_name().into_string().ok()?;
                    name.ends_with(open_home_documents::EXTENSION)
                        .then_some((name, entry.metadata().ok()?.len()))
                })
                .collect();
            files.sort();
            Ok(files)
        })
        .await
    }

    async fn remove(&self, address: &str, owner: &str, name: &str) -> Outcome<()> {
        let path = file(address, owner, name);
        aside(move || std::fs::remove_file(path).map_err(Failure::failed)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_backup_is_kept_private_and_comes_back() {
        let directory = tempfile::tempdir().expect("directory");
        let address = directory.path().to_string_lossy().into_owned();
        Folder.check(&address).await.expect("check");
        assert!(Folder.check("relative").await.is_err());
        let name = "b.openhome";
        Folder
            .write(&address, "lamps", name, b"data")
            .await
            .expect("write");
        Folder
            .write(&address, "lamps", "a.openhome", b"")
            .await
            .expect("write");
        std::fs::write(directory.path().join("lamps/notes.txt"), "mine").expect("other file");
        assert_eq!(
            Folder.list(&address, "lamps").await.expect("list"),
            [("a.openhome".to_owned(), 0), (name.to_owned(), 4)]
        );
        assert_eq!(
            Folder.read(&address, "lamps", name).await.expect("read"),
            b"data"
        );
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::metadata(directory.path().join("lamps").join(name)).expect("file");
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
        Folder
            .remove(&address, "lamps", name)
            .await
            .expect("remove");
        assert!(Folder.read(&address, "lamps", name).await.is_err());
    }
}
