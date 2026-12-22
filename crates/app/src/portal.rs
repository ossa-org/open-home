use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use open_home_documents::{Archive, Documents, Model};
use open_home_protocol::PluginId;
use tokio::sync::Mutex;

use crate::boards::{self, Boards};
use crate::certificates::Certificates;
use crate::installs::Unfinished;
use crate::people::name_of;
use crate::ports::{BackupPlace, Catalog, Certifier, DatabaseEngine, Packages, Places, Runner};
use crate::shelf::Shelf;
use crate::supervisor::Supervisor;
use crate::updates::Updates;
use crate::{
    Audit, Hub, Meter, Outcome, People, Place, PluginRecord, Secrets, SignedIn, invalid, missing,
    stored,
};

/// What the portal keeps about itself.
pub const MODEL: Model = Model {
    app: "open-home",
    version: env!("CARGO_PKG_VERSION"),
    steps: &[],
};

/// The room of the portal in its database. No plugin can have this name.
pub(crate) const OWNER: &str = "@portal";
const TRAVELS: [&str; 3] = ["people", "roles", boards::COLLECTION];

/// A plugin as somebody who uses it knows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AppLink {
    pub id: PluginId,
    pub name: String,
    pub view: bool,
}

/// The outside of the portal, as the server puts it together.
#[allow(missing_debug_implementations)]
pub struct PortalParts {
    pub engines: Vec<Arc<dyn DatabaseEngine>>,
    pub backup_places: Vec<Arc<dyn BackupPlace>>,
    pub packages: Arc<dyn Packages>,
    pub catalog: Arc<dyn Catalog>,
    pub runner: Arc<dyn Runner>,
    pub certifier: Arc<dyn Certifier>,
    pub secrets: Secrets,
    pub database: Place,
    pub backups: Place,
}

/// Everything the portal can do.
pub struct Portal {
    pub people: People,
    pub certificates: Certificates,
    pub hub: Arc<Hub>,
    pub meter: Arc<Meter>,
    pub audit: Audit,
    pub(crate) parts: PortalParts,
    pub(crate) documents: Arc<dyn Documents>,
    pub(crate) plugins: Shelf<PluginRecord>,
    pub(crate) databases: Shelf<Place>,
    pub(crate) backup_places: Shelf<Place>,
    pub(crate) supervisor: Supervisor,
    pub(crate) unfinished: Shelf<Unfinished>,
    pub(crate) working: Mutex<HashMap<PluginId, i64>>,
    pub(crate) sought: Mutex<HashMap<PluginId, i64>>,
    pub(crate) resting: AtomicBool,
    pub(crate) updates: Updates,
    pub boards: Boards,
}

impl std::fmt::Debug for Portal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Portal").finish_non_exhaustive()
    }
}

impl Portal {
    pub async fn open(parts: PortalParts) -> Outcome<Self> {
        let engine = engine(&parts.engines, &parts.database.kind)?;
        let own: Arc<dyn Places> = engine.connect(&parts.database.address).await?;
        let documents = own.of(OWNER);
        open_home_documents::open(documents.as_ref(), &MODEL)
            .await
            .map_err(stored)?;
        let meter = Arc::new(Meter::default());
        let audit = Audit::start(documents.clone());
        let hub = Arc::new(Hub::new(meter.clone(), audit.clone()));
        Ok(Self {
            people: People::open(documents.clone(), parts.secrets.clone()).await?,
            certificates: Certificates::open(
                documents.clone(),
                parts.secrets.clone(),
                parts.certifier.clone(),
            )
            .await?,
            supervisor: Supervisor::new(hub.clone(), meter.clone(), parts.runner.clone()),
            plugins: Shelf::open(documents.clone(), "plugins").await?,
            databases: Shelf::open(documents.clone(), "databases").await?,
            backup_places: Shelf::open(documents.clone(), "backup-places").await?,
            boards: Boards::open(documents.clone()).await?,
            unfinished: Shelf::open(documents.clone(), "unfinished").await?,
            working: Mutex::default(),
            sought: Mutex::default(),
            resting: AtomicBool::new(false),
            updates: Updates::default(),
            hub,
            meter,
            audit,
            documents,
            parts,
        })
    }

    /// The plugins that a person may open, by name.
    pub fn apps(&self, who: &SignedIn) -> Vec<AppLink> {
        let mut apps: Vec<_> = self
            .plugins
            .all()
            .iter()
            .filter(|record| record.enabled)
            .filter(|record| {
                let caller = self.hub.caller(&who.principal, &record.manifest.id);
                caller.is_some()
            })
            .map(|record| AppLink {
                id: record.manifest.id.clone(),
                name: record.manifest.name.clone(),
                view: record.manifest.view,
            })
            .collect();
        apps.sort_by_key(|app| app.name.to_lowercase());
        apps
    }

    /// Renews the certificate in time.
    pub async fn keep_certificate(&self) {
        if let Err(error) = self.certificates.tend().await {
            tracing::error!(%error, "the certificate could not be renewed");
        }
    }

    pub async fn remove_person(&self, id: &str) -> Outcome<()> {
        self.people.remove(id).await?;
        self.boards.forget(id).await
    }

    /// The socket of the view of a plugin.
    pub fn view(&self, plugin: &PluginId) -> PathBuf {
        self.parts.runner.view(plugin)
    }

    /// People, roles and dashboards in one file.
    pub async fn export(&self) -> Outcome<Vec<u8>> {
        let mut archive = Archive::make(self.documents.as_ref(), MODEL.app, MODEL.version)
            .await
            .map_err(stored)?;
        archive
            .documents
            .retain(|document| TRAVELS.contains(&document.collection.as_str()));
        archive.write().map_err(stored)
    }

    pub async fn import(&self, bytes: &[u8]) -> Outcome<()> {
        let mut archive = Archive::read(bytes).map_err(stored)?;
        archive
            .documents
            .retain(|document| TRAVELS.contains(&document.collection.as_str()));
        self.people.forget_devices().await?;
        let done = archive.import(self.documents.as_ref(), &MODEL).await;
        done.map_err(stored)?;
        self.people.reload().await?;
        self.people.forget_devices().await?;
        self.boards.reload().await
    }

    /// The databases to choose from, the own one first. Addresses stay sealed.
    pub fn databases(&self) -> Vec<Place> {
        listed(&self.parts.database, &self.databases)
    }

    pub fn backup_places(&self) -> Vec<Place> {
        listed(&self.parts.backups, &self.backup_places)
    }

    pub fn kinds_of_databases(&self) -> Vec<&'static str> {
        self.parts.engines.iter().map(|one| one.kind()).collect()
    }

    pub fn kinds_of_backup_places(&self) -> Vec<&'static str> {
        self.parts
            .backup_places
            .iter()
            .map(|one| one.kind())
            .collect()
    }

    /// Adds a database after a try to connect to it.
    pub async fn add_database(&self, name: &str, kind: &str, address: &str) -> Outcome<String> {
        let name = name_of(name)?;
        engine(&self.parts.engines, kind)?.connect(address).await?;
        self.add_place(&self.databases, name, kind, address).await
    }

    pub async fn add_backup_place(&self, name: &str, kind: &str, address: &str) -> Outcome<String> {
        let name = name_of(name)?;
        self.keeper(kind)?.check(address).await?;
        self.add_place(&self.backup_places, name, kind, address)
            .await
    }

    pub async fn remove_database(&self, id: &str) -> Outcome<()> {
        let _turn = self.working.lock().await;
        if self
            .plugins
            .all()
            .iter()
            .any(|plugin| plugin.database == id)
        {
            return Err(invalid("a plugin still uses this database"));
        }
        self.databases.remove(id).await
    }

    pub async fn remove_backup_place(&self, id: &str) -> Outcome<()> {
        let _turn = self.working.lock().await;
        if self
            .plugins
            .all()
            .iter()
            .any(|plugin| plugin.backup_place == id)
        {
            return Err(invalid("a plugin still uses this location"));
        }
        self.backup_places.remove(id).await
    }

    async fn add_place(
        &self,
        shelf: &Shelf<Place>,
        name: String,
        kind: &str,
        address: &str,
    ) -> Outcome<String> {
        let id = Secrets::id()?;
        let place = Place {
            id: id.clone(),
            name,
            kind: kind.to_owned(),
            address: self.parts.secrets.seal(address)?,
        };
        shelf.put(&id, place).await?;
        Ok(id)
    }

    pub(crate) async fn database(&self, id: &str) -> Outcome<Arc<dyn Places>> {
        let place = self.opened(&self.parts.database, &self.databases, id)?;
        engine(&self.parts.engines, &place.kind)?
            .connect(&place.address)
            .await
    }

    pub(crate) fn backup_place(&self, id: &str) -> Outcome<(Arc<dyn BackupPlace>, String)> {
        let place = self.opened(&self.parts.backups, &self.backup_places, id)?;
        Ok((self.keeper(&place.kind)?, place.address))
    }

    fn opened(&self, own: &Place, shelf: &Shelf<Place>, id: &str) -> Outcome<Place> {
        if id == own.id {
            return Ok(own.clone());
        }
        let place = shelf
            .get(id)
            .ok_or_else(|| missing("there is no such place"))?;
        Ok(Place {
            address: self.parts.secrets.unseal(&place.address)?,
            ..Place::clone(&place)
        })
    }

    fn keeper(&self, kind: &str) -> Outcome<Arc<dyn BackupPlace>> {
        let found = self
            .parts
            .backup_places
            .iter()
            .find(|one| one.kind() == kind);
        found
            .cloned()
            .ok_or_else(|| invalid(format!("backups cannot be kept in `{kind}`")))
    }
}

fn listed(own: &Place, shelf: &Shelf<Place>) -> Vec<Place> {
    std::iter::once(own.clone())
        .chain(shelf.all().iter().map(|place| Place::clone(place)))
        .map(|place| Place {
            address: String::new(),
            ..place
        })
        .collect()
}

fn engine(engines: &[Arc<dyn DatabaseEngine>], kind: &str) -> Outcome<Arc<dyn DatabaseEngine>> {
    engines
        .iter()
        .find(|engine| engine.kind() == kind)
        .cloned()
        .ok_or_else(|| invalid(format!("there is no database of the kind `{kind}`")))
}
