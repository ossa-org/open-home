use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use open_home_app::{DatabaseEngine, Outcome, Places};
use open_home_documents::{Database, Document, Documents, DocumentsError};
use open_home_protocol::Failure;
use tokio::sync::Mutex;

use crate::bad;

pub const SQLITE: &str = "sqlite";
pub const POSTGRES: &str = "postgres";

struct Rooms(Database);

#[async_trait]
impl Places for Rooms {
    fn of(&self, owner: &str) -> Arc<dyn Documents> {
        Arc::new(self.0.of(owner))
    }

    async fn replace(&self, owner: &str, documents: Vec<Document>) -> Outcome<()> {
        let done = self.0.of(owner).replace(documents).await;
        done.map_err(Failure::failed)
    }
}

/// Connections that are open, by their address.
#[derive(Default)]
struct Open(Mutex<HashMap<String, Arc<Rooms>>>);

impl Open {
    async fn at(
        &self,
        address: &str,
        connect: impl Future<Output = Result<Database, DocumentsError>>,
    ) -> Outcome<Arc<dyn Places>> {
        let mut open = self.0.lock().await;
        if let Some(rooms) = open.get(address) {
            return Ok(rooms.clone());
        }
        let rooms = Arc::new(Rooms(
            connect.await.map_err(|error| bad(error.to_string()))?,
        ));
        open.insert(address.to_owned(), rooms.clone());
        Ok(rooms)
    }
}

/// Keeps documents in a file. The address is its path.
#[derive(Default)]
#[allow(missing_debug_implementations)]
pub struct SqliteEngine(Open);

#[async_trait]
impl DatabaseEngine for SqliteEngine {
    fn kind(&self) -> &'static str {
        SQLITE
    }

    async fn connect(&self, address: &str) -> Outcome<Arc<dyn Places>> {
        let path = Path::new(address);
        if !path.is_absolute() || address.ends_with('/') {
            return Err(bad("the address is the full path of a file"));
        }
        self.0.at(address, Database::file(path)).await
    }
}

/// Keeps documents in Postgres. The address is `postgres://user:password@host/database`.
#[derive(Default)]
#[allow(missing_debug_implementations)]
pub struct PostgresEngine(Open);

#[async_trait]
impl DatabaseEngine for PostgresEngine {
    fn kind(&self) -> &'static str {
        POSTGRES
    }

    async fn connect(&self, address: &str) -> Outcome<Arc<dyn Places>> {
        if !address.starts_with("postgres://") && !address.starts_with("postgresql://") {
            return Err(bad("the address starts with postgres://"));
        }
        self.0.at(address, Database::connect(address)).await
    }
}
