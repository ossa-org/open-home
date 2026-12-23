//! The portal over HTTP: sign-in, the API of the interface and the views of plugins.

mod answer;
mod api;
mod changes;
mod config;
mod devices;
mod door;
mod guard;
mod view;
mod words;

pub use config::{Config, secrets};
pub use door::Door;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::http::{HeaderValue, header};
use open_home_app::{Portal, PortalParts};
use open_home_infrastructure::{
    Folder, JsonCatalog, OwnCertifier, PostgresEngine, Processes, Releases, SqliteEngine,
};
use open_home_protocol::{Failure, FailureCode};
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::view::Tickets;
use crate::words::Words;

const CARE_EVERY: Duration = Duration::from_secs(60);
const DATABASE_TRIES: u32 = 30;
const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; \
    object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// What every handler can reach.
#[derive(Clone)]
pub(crate) struct Server {
    pub portal: Arc<Portal>,
    pub tickets: Arc<Tickets>,
    pub words: Arc<Words>,
    pub metrics_token: Option<Arc<str>>,
}

/// Puts the portal together and starts its plugins.
pub async fn open(config: &Config) -> Result<Arc<Portal>, String> {
    let portal = connect(config).await?;
    let keeper = portal.clone();
    tokio::spawn(async move {
        let mut due = tokio::time::interval(CARE_EVERY);
        loop {
            due.tick().await;
            keeper.tend().await;
            keeper.keep_safe().await;
            keeper.watch_updates().await;
            keeper.keep_certificate().await;
        }
    });
    Ok(portal)
}

/// Puts the portal together, with everything standing still.
pub async fn connect(config: &Config) -> Result<Arc<Portal>, String> {
    let secrets = secrets(&config.data)?;
    let packages = config.data.join("plugins");
    let files = config.data.join("files");
    let says = |failure: Failure| failure.message;
    let releases = Releases::new(packages.clone(), files.clone(), config.plain_sources);
    let releases = Arc::new(releases.map_err(says)?);
    let catalog = JsonCatalog::new(config.catalog.clone(), config.plain_sources);
    let catalog = Arc::new(catalog.map_err(says)?);
    let processes = Processes::new(packages, files, config.sockets.clone());
    let processes = Arc::new(processes.map_err(says)?);
    let mut tries = 0;
    let portal = loop {
        let opened = Portal::open(PortalParts {
            engines: vec![
                Arc::new(SqliteEngine::default()),
                Arc::new(PostgresEngine::default()),
            ],
            backup_places: vec![Arc::new(Folder)],
            packages: releases.clone(),
            catalog: catalog.clone(),
            runner: processes.clone(),
            certifier: Arc::new(OwnCertifier),
            secrets: secrets.clone(),
            database: config.database.clone(),
            backups: config.backups.clone(),
        });
        match opened.await {
            Ok(portal) => break Arc::new(portal),
            Err(failure) if failure.code == FailureCode::Invalid && tries < DATABASE_TRIES => {
                tries += 1;
                tracing::warn!(%failure, "the database does not answer yet");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(failure) => return Err(failure.message),
        }
    };
    Ok(portal)
}

/// Everything the portal answers.
pub fn router(portal: Arc<Portal>, config: &Config) -> Router {
    let server = Server {
        portal,
        tickets: Arc::default(),
        words: Arc::default(),
        metrics_token: config.metrics_token.as_deref().map(Into::into),
    };
    let set =
        |name, value| SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value));
    let index = ServeFile::new(config.web.join("index.html"));
    let interface = Router::new()
        .nest_service(
            "/assets",
            tower::ServiceBuilder::new()
                .layer(set(
                    header::CACHE_CONTROL,
                    "public, max-age=31536000, immutable",
                ))
                .service(ServeDir::new(config.web.join("assets"))),
        )
        .fallback_service(
            tower::ServiceBuilder::new()
                .layer(set(header::CACHE_CONTROL, "no-cache"))
                .service(ServeDir::new(&config.web).fallback(index)),
        )
        .layer(set(header::CONTENT_SECURITY_POLICY, POLICY));
    let quiet = DefaultPredicate::new().and(NotForContentType::const_new("text/event-stream"));
    Router::new()
        .merge(api::routes(server.clone()))
        .merge(view::routes(server))
        .merge(interface)
        .layer(CompressionLayer::new().compress_when(quiet))
        .layer(set(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(set(header::REFERRER_POLICY, "no-referrer"))
}
