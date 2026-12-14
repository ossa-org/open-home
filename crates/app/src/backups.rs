use std::time::Duration;

use open_home_documents::{Archive, EXTENSION};
use open_home_protocol::{PluginId, method};
use serde::Serialize;

use crate::{Outcome, PluginRecord, Portal, invalid, now, stored};

const IMPORT_PATIENCE: Duration = Duration::from_secs(120);
const RETRY_AFTER: i64 = 60 * 60;

/// A backup that can be restored or downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupFile {
    pub name: String,
    pub bytes: u64,
}

impl Portal {
    /// The data of a plugin as a file that its standalone app opens too. The plugin need not run.
    pub async fn archive(&self, id: &PluginId) -> Outcome<Vec<u8>> {
        let record = self.record(id)?;
        self.archive_of(&record).await
    }

    async fn archive_of(&self, record: &PluginRecord) -> Outcome<Vec<u8>> {
        let documents = self.documents_of(record).await?;
        let manifest = &record.manifest;
        Archive::make(documents.as_ref(), manifest.id.as_str(), &manifest.version)
            .await
            .and_then(|archive| archive.write())
            .map_err(stored)
    }

    /// Hands a file to the plugin, which brings it up to date and adds it to its data.
    pub async fn bring_in(&self, id: &PluginId, bytes: &[u8]) -> Outcome<()> {
        self.record(id)?;
        let archive = Archive::read(bytes).map_err(stored)?;
        let peer = self.hub.peer(id)?;
        peer.ask(method::ARCHIVE_IMPORT, &archive, IMPORT_PATIENCE)
            .await
    }

    /// The newest first.
    pub async fn backups(&self, id: &PluginId) -> Outcome<Vec<BackupFile>> {
        let record = self.record(id)?;
        let (place, address) = self.backup_place(&record.backup_place)?;
        let mut files = place.list(&address, id.as_str()).await?;
        files.reverse();
        Ok(files
            .into_iter()
            .map(|(name, bytes)| BackupFile { name, bytes })
            .collect())
    }

    pub async fn backup(&self, id: &PluginId) -> Outcome<()> {
        let _turn = self.working.lock().await;
        self.save_backup(&*self.record(id)?).await
    }

    pub async fn read_backup(&self, id: &PluginId, name: &str) -> Outcome<Vec<u8>> {
        let record = self.record(id)?;
        let (place, address) = self.backup_place(&record.backup_place)?;
        place.read(&address, id.as_str(), checked(name)?).await
    }

    pub async fn restore(&self, id: &PluginId, name: &str) -> Outcome<()> {
        let bytes = self.read_backup(id, name).await?;
        self.bring_in(id, &bytes).await
    }

    pub(crate) async fn save_backup(&self, record: &PluginRecord) -> Outcome<()> {
        let owner = record.manifest.id.as_str();
        let (place, address) = self.backup_place(&record.backup_place)?;
        let bytes = self.archive_of(record).await?;
        let time = jiff::Timestamp::now().strftime("%Y-%m-%dT%H-%M-%S-%3fZ");
        let name = format!("{time}.{EXTENSION}");
        place.write(&address, owner, &name, &bytes).await?;
        let files = place.list(&address, owner).await?;
        let extra = files.len().saturating_sub(record.backups_kept);
        for (name, _) in &files[..extra] {
            place.remove(&address, owner, name).await?;
        }
        self.save(PluginRecord {
            last_backup: Some(now()),
            ..record.clone()
        })
        .await
    }

    /// Makes the backups that are due. Call it every minute or so.
    pub async fn keep_safe(&self) {
        for record in self.plugins.all() {
            let id = &record.manifest.id;
            let due = record
                .backup_every
                .seconds()
                .is_some_and(|every| record.last_backup.is_none_or(|last| last + every <= now()));
            if !due {
                continue;
            }
            let mut failed = self.working.lock().await;
            if failed.get(id).is_some_and(|at| at + RETRY_AFTER > now()) {
                continue;
            }
            let Ok(record) = self.record(id) else {
                continue;
            };
            match self.save_backup(&record).await {
                Ok(()) => {
                    failed.remove(id);
                }
                Err(error) => {
                    tracing::error!(plugin = %id, %error, "a backup failed");
                    failed.insert(id.clone(), now());
                }
            }
        }
    }
}

fn checked(name: &str) -> Outcome<&str> {
    let plain = name.ends_with(EXTENSION)
        && name
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || one == '-' || one == '.')
        && !name.contains("..");
    if plain {
        Ok(name)
    } else {
        Err(invalid("there is no such backup"))
    }
}
