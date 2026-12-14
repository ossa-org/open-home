use std::io::Write;

use open_home_server::{Config, Door, connect, open, router};
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

/// A home asks little at a time, so two threads are as fast as one for every core and hold less memory.
#[tokio::main(worker_threads = 2)]
async fn main() -> std::process::ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_env_filter(filter)
        .init();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let done = match words[..] {
        [] => run().await,
        ["recover", name] => recover(name).await,
        _ => Err("the only command is `recover <name>`".to_owned()),
    };
    match done {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error, "Open Home could not start");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Gives somebody a new password and takes away the rest of their protection. Only who can run a
/// program on this machine can ask for it.
async fn recover(name: &str) -> Result<(), String> {
    let portal = connect(&Config::from_env()?).await?;
    let password = portal.people.recover(name).await;
    let password = password.map_err(|failure| failure.message)?;
    writeln!(std::io::stdout(), "{password}").map_err(|error| error.to_string())
}

async fn run() -> Result<(), String> {
    let config = Config::from_env()?;
    let portal = open(&config).await?;
    let door = Door::open(config.address, &portal.certificates).await?;
    tracing::info!(address = %config.address, "Open Home is ready");
    let mut end = signal(SignalKind::terminate()).map_err(|error| error.to_string())?;
    let served = door.serve(router(portal.clone(), &config));
    let outcome = tokio::select! {
        served = served => served.map_err(|error| error.to_string()),
        _ = end.recv() => Ok(()),
        _ = tokio::signal::ctrl_c() => Ok(()),
    };
    portal.rest().await;
    outcome
}
