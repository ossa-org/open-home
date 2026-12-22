//! A whole portal in memory, with plugins that live in the same process.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use open_home_documents::{Change, Document, Documents, MemoryDocuments, Model};
use open_home_plugin::{App, Home};
use open_home_protocol::{
    Act, Action, ActionSpec, EventReport, Failure, Kind, Level, Manifest, PluginId, Property,
    Schema, Seen, Thing,
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

use crate::ports::{
    BackupPlace, Catalog, Certificate, CertificateFacts, Certifier, DatabaseEngine, Launch, Offer,
    Packages, Places, Runner, Running, Unpacked,
};
use crate::{Choices, Outcome, Place, Portal, PortalParts, Secrets, SignedIn, missing, stored};

/// Makes certificates that are a name and the moment they end.
#[derive(Debug, Default)]
pub struct Printer(std::sync::atomic::AtomicU32);

impl Printer {
    pub fn certificate(name: &str, seconds: i64) -> Certificate {
        Certificate {
            chain: name.to_owned(),
            key: (crate::now() + seconds).to_string(),
        }
    }
}

impl Certifier for Printer {
    fn make(&self) -> Outcome<Vec<Certificate>> {
        let number = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let year = 365 * 24 * 60 * 60;
        let names = ["best", "other"].map(|name| format!("{name} {number}"));
        Ok(names
            .iter()
            .map(|name| Self::certificate(name, year))
            .collect())
    }

    fn check(&self, certificate: &Certificate) -> Outcome<CertificateFacts> {
        let until = certificate.key.parse().map_err(Failure::failed)?;
        if until < crate::now() {
            return Err(crate::invalid("this certificate has ended"));
        }
        Ok(CertificateFacts {
            names: vec![certificate.chain.clone()],
            key: "test".to_owned(),
            until,
            leaf: crate::pairing::digest(&certificate.chain),
        })
    }
}

#[derive(Default)]
pub struct Memory(Mutex<HashMap<String, Arc<MemoryDocuments>>>);

#[async_trait]
impl Places for Memory {
    fn of(&self, owner: &str) -> Arc<dyn Documents> {
        let mut rooms = self.0.lock().expect("rooms");
        rooms.entry(owner.to_owned()).or_default().clone()
    }

    async fn replace(&self, owner: &str, documents: Vec<Document>) -> Outcome<()> {
        let fresh = MemoryDocuments::default();
        let changes = documents.into_iter().map(Change::Put).collect();
        fresh.apply(changes).await.map_err(stored)?;
        self.0
            .lock()
            .expect("rooms")
            .insert(owner.to_owned(), Arc::new(fresh));
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryEngine(Mutex<HashMap<String, Arc<Memory>>>);

impl MemoryEngine {
    pub fn at(&self, address: &str) -> Arc<Memory> {
        let mut all = self.0.lock().expect("databases");
        all.entry(address.to_owned()).or_default().clone()
    }
}

#[async_trait]
impl DatabaseEngine for MemoryEngine {
    fn kind(&self) -> &'static str {
        "memory"
    }

    async fn connect(&self, address: &str) -> Outcome<Arc<dyn Places>> {
        if address == "broken" {
            return Err(Failure::failed("nobody answers there"));
        }
        Ok(self.at(address))
    }
}

type Files = BTreeMap<(String, String), Vec<u8>>;

#[derive(Default)]
pub struct Drawer {
    files: Mutex<Files>,
    pub full: AtomicBool,
}

#[async_trait]
impl BackupPlace for Drawer {
    fn kind(&self) -> &'static str {
        "drawer"
    }

    async fn check(&self, _: &str) -> Outcome<()> {
        Ok(())
    }

    async fn write(&self, _: &str, owner: &str, name: &str, bytes: &[u8]) -> Outcome<()> {
        if self.full.load(Ordering::Relaxed) {
            return Err(Failure::failed("the drawer is full"));
        }
        let key = (owner.to_owned(), name.to_owned());
        self.files
            .lock()
            .expect("files")
            .insert(key, bytes.to_vec());
        Ok(())
    }

    async fn read(&self, _: &str, owner: &str, name: &str) -> Outcome<Vec<u8>> {
        let key = (owner.to_owned(), name.to_owned());
        let files = self.files.lock().expect("files");
        files.get(&key).cloned().ok_or_else(|| missing("no file"))
    }

    async fn list(&self, _: &str, owner: &str) -> Outcome<Vec<(String, u64)>> {
        let files = self.files.lock().expect("files");
        Ok(files
            .iter()
            .filter(|((of, _), _)| of == owner)
            .map(|((_, name), bytes)| (name.clone(), bytes.len() as u64))
            .collect())
    }

    async fn remove(&self, _: &str, owner: &str, name: &str) -> Outcome<()> {
        let key = (owner.to_owned(), name.to_owned());
        self.files.lock().expect("files").remove(&key);
        Ok(())
    }
}

#[derive(Default)]
pub struct Shop {
    pub offers: Mutex<Vec<Offer>>,
    pub installed: Mutex<HashMap<PluginId, Vec<Manifest>>>,
    pub latest: Mutex<Option<String>>,
}

pub fn manifest(id: &str, version: &str) -> Manifest {
    let uses = if id == "echo" {
        json!([{ "is": "light", "level": "control" }])
    } else {
        json!([])
    };
    let text = json!({
        "protocol": 1, "id": id, "name": id, "version": version, "run": id,
        "uses": uses, "metrics": ["switched"]
    });
    Manifest::parse(&text.to_string()).expect("manifest")
}

#[async_trait]
impl Packages for Shop {
    async fn fetch(&self, source: &str) -> Outcome<Unpacked> {
        let unpacked = self.unpacked(source)?;
        Ok(Unpacked {
            source: Some(source.to_owned()),
            ..unpacked
        })
    }

    async fn latest(&self, _: &str) -> Outcome<String> {
        let latest = self.latest.lock().expect("latest").clone();
        latest.ok_or_else(|| missing("no release"))
    }

    async fn unpack(&self, _: Vec<u8>) -> Outcome<Unpacked> {
        Err(missing("not in this test"))
    }

    async fn install(&self, ticket: &str, _: u32) -> Outcome<Manifest> {
        let manifest = self.unpacked(ticket)?.manifest;
        let mut installed = self.installed.lock().expect("installed");
        let versions = installed.entry(manifest.id.clone()).or_default();
        versions.push(manifest.clone());
        Ok(manifest)
    }

    async fn go_back(&self, plugin: &PluginId) -> Outcome<()> {
        let mut installed = self.installed.lock().expect("installed");
        let versions = installed.get_mut(plugin).expect("installed");
        if versions.len() > 1 {
            versions.pop();
        }
        Ok(())
    }

    async fn remove(&self, plugin: &PluginId) -> Outcome<()> {
        self.installed.lock().expect("installed").remove(plugin);
        Ok(())
    }

    fn unpacked(&self, ticket: &str) -> Outcome<Unpacked> {
        let (id, version) = ticket
            .split_once('@')
            .ok_or_else(|| missing("no package"))?;
        Ok(Unpacked {
            ticket: ticket.to_owned(),
            manifest: manifest(id, version),
            source: None,
        })
    }

    fn installed(&self, plugin: &PluginId) -> Option<Manifest> {
        let installed = self.installed.lock().expect("installed");
        installed.get(plugin)?.last().cloned()
    }
}

#[async_trait]
impl Catalog for Shop {
    async fn offers(&self) -> Vec<Offer> {
        self.offers.lock().expect("offers").clone()
    }
}

const MODEL: Model = Model {
    app: "lamps",
    version: "1",
    steps: &[],
};

/// A lamp plugin, or an echo that switches every light it sees, also the ones it just switched.
pub struct Lamps {
    home: Home,
    documents: Arc<open_home_plugin::BusDocuments>,
    echo: bool,
}

impl Lamps {
    async fn show(&self) {
        let on = self.documents.get("lamps", "on").await.expect("documents");
        let key = Property::new(Schema::text()).secret().writable();
        let lamp = Thing::new("lamp", "Lamp")
            .area("Kitchen")
            .is(Kind::LIGHT)
            .property(
                "on",
                Property::on_off().writable(),
                on.unwrap_or(json!(false)),
            )
            .property("key", key, "hunter2")
            .action("reset", ActionSpec::new("Reset").needs(Level::Manage));
        self.home.put(&lamp).await.expect("put");
    }
}

#[async_trait]
impl App for Lamps {
    async fn act(&self, act: Act) -> Result<Value, Failure> {
        if let Action::Write { property, value } = act.action {
            self.documents
                .put("lamps", "on", value.clone())
                .await
                .map_err(Failure::failed)?;
            self.home.set("lamp", [(property, value)].into()).await?;
            self.home.measure("switched", 1.0).await?;
            self.home
                .emit(&EventReport::new("lamp", "switched").because_of(act.trace))
                .await?;
        }
        Ok(Value::Null)
    }

    async fn seen(&self, seen: Seen) {
        if let (true, Seen::Event { plugin, report }) = (self.echo, seen) {
            let act = write(&plugin, true);
            let home = self.home.clone();
            tokio::spawn(async move { home.act(act, report.trace.as_ref()).await });
        }
    }

    async fn reload(&self) {
        self.show().await;
    }
}

pub fn write(plugin: &PluginId, on: bool) -> Act {
    Act::write("lamp", "on", on).at(plugin.clone())
}

/// Runs plugins as tasks. The version `bad` never starts.
#[derive(Default)]
pub struct Tasks {
    shop: Arc<Shop>,
    pub crash: Mutex<HashMap<PluginId, oneshot::Sender<String>>>,
    homes: Arc<Mutex<HashMap<PluginId, Home>>>,
}

#[async_trait]
impl Runner for Tasks {
    async fn run(&self, launch: &Launch) -> Outcome<Running> {
        let version = {
            let installed = self.shop.installed.lock().expect("installed");
            let versions = installed.get(&launch.plugin).and_then(|all| all.last());
            versions
                .ok_or_else(|| missing("not installed"))?
                .version
                .clone()
        };
        let (near, far) = tokio::io::duplex(64 * 1024);
        let (_lines, lines) = mpsc::channel(1);
        let (end, ended) = oneshot::channel();
        let (stop, stopped) = oneshot::channel::<()>();
        self.crash
            .lock()
            .expect("crash")
            .insert(launch.plugin.clone(), end);
        let plugin = launch.plugin.clone();
        let homes = self.homes.clone();
        tokio::spawn(async move {
            let home = Home::over(far, plugin.clone(), &version)
                .await
                .expect("hello");
            homes
                .lock()
                .expect("homes")
                .insert(plugin.clone(), home.clone());
            let model = Model {
                app: if plugin.as_str() == "echo" {
                    "echo"
                } else {
                    "lamps"
                },
                ..MODEL
            };
            let documents = home.documents(model).await.expect("documents");
            if version == "bad" {
                documents
                    .put("lamps", "on", json!("ruined"))
                    .await
                    .expect("put");
                return;
            }
            let echo = plugin.as_str() == "echo";
            let app = Arc::new(Lamps {
                home: home.clone(),
                documents,
                echo,
            });
            home.attach(app.clone());
            if echo {
                home.watch(Kind::LIGHT).await.expect("watch");
            } else {
                app.show().await;
            }
            let _ = stopped.await;
        });
        Ok(Running {
            process: 1,
            stream: Box::new(near),
            lines,
            ended,
            stop,
        })
    }

    fn view(&self, _: &PluginId) -> PathBuf {
        PathBuf::new()
    }

    fn usage(&self, _: u32) -> Option<(f64, u64)> {
        Some((0.5, 1024))
    }
}

pub const PASSWORD: &str = "correct horse battery";

pub struct Bench {
    pub portal: Portal,
    pub engine: Arc<MemoryEngine>,
    pub drawer: Arc<Drawer>,
    pub tasks: Arc<Tasks>,
    pub shop: Arc<Shop>,
}

pub async fn bench() -> Bench {
    let shop = Arc::new(Shop::default());
    let tasks = Arc::new(Tasks {
        shop: shop.clone(),
        ..Tasks::default()
    });
    put_together(Arc::default(), Arc::default(), shop, tasks).await
}

async fn put_together(
    engine: Arc<MemoryEngine>,
    drawer: Arc<Drawer>,
    shop: Arc<Shop>,
    tasks: Arc<Tasks>,
) -> Bench {
    let own = |kind: &str| Place {
        id: Place::OWN.to_owned(),
        name: "Open Home".to_owned(),
        kind: kind.to_owned(),
        address: "own".to_owned(),
    };
    let portal = Portal::open(PortalParts {
        engines: vec![engine.clone()],
        backup_places: vec![drawer.clone()],
        packages: shop.clone(),
        catalog: shop.clone(),
        runner: tasks.clone(),
        certifier: Arc::new(Printer::default()),
        secrets: Secrets::new(&[1; 32]),
        database: own("memory"),
        backups: own("drawer"),
    })
    .await
    .expect("portal");
    Bench {
        portal,
        engine,
        drawer,
        tasks,
        shop,
    }
}

impl Bench {
    /// What a running plugin holds in its hands, to do things with that its own code would not.
    pub fn home_of(&self, plugin: &PluginId) -> Home {
        self.tasks.homes.lock().expect("homes")[plugin].clone()
    }

    /// The same home after its container was started again.
    pub async fn restarted(self) -> Self {
        self.portal.rest().await;
        put_together(self.engine, self.drawer, self.shop, self.tasks).await
    }

    pub async fn admin(&self) -> SignedIn {
        let token = self
            .portal
            .people
            .settle_in("Ala", PASSWORD.to_owned(), None)
            .await;
        self.portal
            .people
            .recognize(&token.expect("token").session)
            .expect("session")
    }

    pub async fn install(&self, ticket: &str) -> PluginId {
        let id = self.portal.install(ticket, Choices::default()).await;
        id.expect("installed")
    }
}
