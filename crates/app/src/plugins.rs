use std::sync::Arc;
use std::sync::atomic::Ordering;

use open_home_documents::Documents;
use open_home_protocol::{Failure, PluginId};
use serde::{Deserialize, Serialize};

use crate::{
    Every, Health, LogEntry, Outcome, Place, PluginNumbers, PluginRecord, Portal, invalid, missing,
    stored,
};

const BACKUPS_KEPT: std::ops::RangeInclusive<usize> = 1..=365;

/// What an administrator chooses for a plugin.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choices {
    pub database: String,
    pub backup_place: String,
    pub backup_every: Every,
    pub backups_kept: usize,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            database: Place::OWN.to_owned(),
            backup_place: Place::OWN.to_owned(),
            backup_every: Every::default(),
            backups_kept: 14,
        }
    }
}

/// An installed plugin with how it is doing.
#[derive(Debug, Clone, Serialize)]
pub struct PluginView {
    #[serde(flatten)]
    pub record: PluginRecord,
    pub update: Option<String>,
    pub health: Health,
    pub numbers: PluginNumbers,
}

impl Portal {
    /// Stops every plugin, so that they let go of their devices.
    pub async fn rest(&self) {
        self.resting.store(true, Ordering::Relaxed);
        self.supervisor.stop_all().await;
    }

    pub fn plugins(&self) -> Vec<PluginView> {
        let arriving = self.unfinished.all();
        let arriving = arriving.iter().filter(|work| work.is_arrival());
        let mut all: Vec<_> = arriving.map(|work| self.describe(&work.next)).collect();
        all.extend(self.plugins.all().iter().map(|one| self.describe(one)));
        all.sort_by(|one, other| one.record.manifest.id.cmp(&other.record.manifest.id));
        all
    }

    /// An installed plugin, or one that is on its way.
    pub fn plugin(&self, id: &PluginId) -> Outcome<PluginView> {
        match self.unfinished.get(&to_key(id)) {
            Some(work) if work.is_arrival() => Ok(self.describe(&work.next)),
            _ => self.record(id).map(|record| self.describe(&record)),
        }
    }

    /// The start of a plugin that is running now, which changes whenever its package or its switch
    /// does. Nothing for a plugin that is off or gone.
    pub fn run_of(&self, id: &PluginId) -> Option<u64> {
        self.supervisor.run(id)
    }

    pub fn lines(&self, id: &PluginId) -> Vec<LogEntry> {
        self.supervisor.lines(id)
    }

    /// Changes what was chosen. Another database takes the data along.
    pub async fn choose(&self, id: &PluginId, choices: Choices) -> Outcome<()> {
        let _turn = self.working.lock().await;
        let record = self.record(id)?;
        self.check(&choices).await?;
        let next = PluginRecord {
            database: choices.database,
            backup_place: choices.backup_place,
            backup_every: choices.backup_every,
            backups_kept: choices.backups_kept,
            ..PluginRecord::clone(&record)
        };
        if next.database == record.database {
            return self.save(next).await;
        }
        self.supervisor.stop(id).await;
        let moved = self.carry(&record, &next).await;
        self.launch(if moved.is_ok() { &next } else { &record })
            .await?;
        moved
    }

    async fn carry(&self, from: &PluginRecord, to: &PluginRecord) -> Outcome<()> {
        let owner = from.manifest.id.as_str();
        let old = self.database(&from.database).await?;
        let new = self.database(&to.database).await?;
        let documents = old.of(owner).all().await.map_err(stored)?;
        new.replace(owner, documents.clone()).await?;
        if new.of(owner).all().await.map_err(stored)? != documents {
            return Err(Failure::failed("the copy differs, so nothing was moved"));
        }
        self.save(to.clone()).await?;
        if let Err(error) = old.replace(owner, Vec::new()).await {
            tracing::warn!(plugin = owner, %error, "the old copy was not removed");
        }
        Ok(())
    }

    pub async fn switch(&self, id: &PluginId, enabled: bool) -> Outcome<()> {
        let _turn = self.working.lock().await;
        let record = PluginRecord {
            enabled,
            ..PluginRecord::clone(&*self.record(id)?)
        };
        self.save(record.clone()).await?;
        if enabled {
            self.launch(&record).await?;
            return self.supervisor.ready(id).await;
        }
        self.supervisor.stop(id).await;
        Ok(())
    }

    pub(crate) async fn check(&self, choices: &Choices) -> Outcome<()> {
        self.database(&choices.database).await?;
        let (place, address) = self.backup_place(&choices.backup_place)?;
        place.check(&address).await?;
        if BACKUPS_KEPT.contains(&choices.backups_kept) {
            Ok(())
        } else {
            Err(invalid("1 to 365 backups can be kept"))
        }
    }

    pub(crate) async fn launch(&self, record: &PluginRecord) -> Outcome<()> {
        let documents = self.documents_of(record).await?;
        self.supervisor
            .start(&record.manifest, record.user, documents)
            .await;
        Ok(())
    }

    fn describe(&self, record: &PluginRecord) -> PluginView {
        let id = &record.manifest.id;
        PluginView {
            record: record.clone(),
            update: record
                .source
                .as_ref()
                .and_then(|_| self.updates.newer_than(id, &record.manifest.version)),
            health: self.supervisor.health(id),
            numbers: self.meter.numbers(id),
        }
    }

    pub(crate) async fn documents_of(&self, record: &PluginRecord) -> Outcome<Arc<dyn Documents>> {
        let database = self.database(&record.database).await?;
        Ok(database.of(record.manifest.id.as_str()))
    }

    pub(crate) fn record(&self, id: &PluginId) -> Outcome<Arc<PluginRecord>> {
        self.plugins
            .get(&to_key(id))
            .ok_or_else(|| missing(format!("`{id}` is not installed")))
    }

    pub(crate) async fn save(&self, record: PluginRecord) -> Outcome<()> {
        self.plugins.put(&to_key(&record.manifest.id), record).await
    }
}

pub(crate) fn to_key(id: &PluginId) -> String {
    id.to_string()
}
