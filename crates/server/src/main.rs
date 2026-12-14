use open_home_server::{Config, open, router};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_env_filter(filter)
        .init();
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error, "Open Home could not start");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let config = Config::from_env()?;
    let portal = open(&config).await?;
    let listener = TcpListener::bind(config.address)
        .await
        .map_err(|error| format!("{}: {error}", config.address))?;
    tracing::info!(address = %config.address, "Open Home is ready");
    let mut end = signal(SignalKind::terminate()).map_err(|error| error.to_string())?;
    let served = axum::serve(listener, router(portal.clone(), &config));
    let outcome = tokio::select! {
        served = async { served.await } => served.map_err(|error| error.to_string()),
        _ = end.recv() => Ok(()),
        _ = tokio::signal::ctrl_c() => Ok(()),
    };
    portal.rest().await;
    outcome
}
