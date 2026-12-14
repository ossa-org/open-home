use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use open_home_app::{Launch, Outcome, Runner, Running};
use open_home_protocol::{Failure, PluginId, environment};
use rustix::process::{Pid, Signal, geteuid, kill_process_group};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use crate::{bad, hand_over, private_folder};

const CONNECT_PATIENCE: Duration = Duration::from_secs(20);
const END_PATIENCE: Duration = Duration::from_secs(5);
const LINES: usize = 256;
const LINE_BYTES: usize = 16 * 1024;
const PASSED_ON: [&str; 4] = ["PATH", "LANG", "TZ", "RUST_LOG"];
/// What keeps a process small, for the allocator of glibc and for Tokio. Other programs ignore it.
const THRIFTY: [(&str, &str); 3] = [
    ("MALLOC_ARENA_MAX", "2"),
    ("MALLOC_TRIM_THRESHOLD_", "131072"),
    ("TOKIO_WORKER_THREADS", "2"),
];

/// Runs every plugin as a process of its own, with its own user when the portal may choose one.
#[derive(Debug)]
pub struct Processes {
    packages: PathBuf,
    files: PathBuf,
    sockets: PathBuf,
    ticks: Mutex<HashMap<u32, (Instant, u64)>>,
}

impl Processes {
    pub fn new(packages: PathBuf, files: PathBuf, sockets: PathBuf) -> Outcome<Self> {
        std::fs::create_dir_all(&sockets).map_err(Failure::failed)?;
        Ok(Self {
            packages,
            files,
            sockets,
            ticks: Mutex::default(),
        })
    }

    fn command(&self, launch: &Launch, bus: &Path) -> Command {
        let package = self.packages.join(launch.plugin.as_str());
        let files = self.files.join(launch.plugin.as_str());
        let mut command = Command::new(package.join(&launch.program));
        command
            .current_dir(&package)
            .env_clear()
            .envs(
                PASSED_ON
                    .iter()
                    .filter_map(|name| Some((name, std::env::var_os(name)?))),
            )
            .envs(THRIFTY)
            .env("HOME", &files)
            .env(environment::PLUGIN, launch.plugin.as_str())
            .env(environment::BUS, bus)
            .env(environment::VIEW, self.view(&launch.plugin))
            .env(environment::FILES, &files)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true);
        if geteuid().is_root() {
            command.uid(launch.user).gid(launch.user);
        }
        command
    }
}

#[async_trait]
impl Runner for Processes {
    async fn run(&self, launch: &Launch) -> Outcome<Running> {
        let room = self.sockets.join(launch.plugin.as_str());
        private_folder(&room)?;
        let bus = room.join("bus");
        let _ = std::fs::remove_file(&bus);
        let listener = UnixListener::bind(&bus).map_err(Failure::failed)?;
        hand_over(&bus, launch.user)?;
        hand_over(&room, launch.user)?;

        let mut child = self
            .command(launch, &bus)
            .spawn()
            .map_err(|error| bad(format!("`{}` cannot be run: {error}", launch.program)))?;
        let process = child.id().ok_or_else(Failure::gone)?;
        let (sender, lines) = mpsc::channel(LINES);
        if let Some(output) = child.stdout.take() {
            tokio::spawn(pass_on(output, sender.clone()));
        }
        if let Some(errors) = child.stderr.take() {
            tokio::spawn(pass_on(errors, sender));
        }
        let connected = tokio::select! {
            connected = timeout(CONNECT_PATIENCE, accept(&listener, launch.user)) => connected
                .unwrap_or_else(|_| Err(Failure::failed("it did not connect in 20 seconds"))),
            ended = child.wait() => Err(Failure::failed(explain(ended))),
        };
        let stream = match connected {
            Ok(stream) => stream,
            Err(failure) => {
                let mut lines = lines;
                end(process, &mut child).await;
                let last = last_words(&mut lines).await;
                return Err(Failure::failed(format!("{failure}{last}")));
            }
        };
        let (stop, stopping) = oneshot::channel();
        let (over, ended) = oneshot::channel();
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.wait() => explain(status),
                _ = stopping => {
                    end(process, &mut child).await;
                    "it was stopped".to_owned()
                }
            };
            signal(process, Signal::KILL);
            let _ = over.send(status);
        });
        Ok(Running {
            process,
            stream: Box::new(stream),
            lines,
            ended,
            stop,
        })
    }

    fn view(&self, plugin: &PluginId) -> PathBuf {
        self.sockets.join(plugin.as_str()).join("view")
    }

    fn usage(&self, process: u32) -> Option<(f64, u64)> {
        let (ticks, memory) = read_usage(process)?;
        let mut kept = self.ticks.lock().unwrap_or_else(PoisonError::into_inner);
        let before = kept.insert(process, (Instant::now(), ticks));
        kept.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(600));
        let processor = before.map_or(0.0, |(at, before)| {
            let passed = at.elapsed().as_secs_f64();
            let per_second = rustix::param::clock_ticks_per_second() as f64;
            ticks.saturating_sub(before) as f64 / per_second / passed.max(0.001)
        });
        Some((processor, memory))
    }
}

/// Takes the connection of the plugin and of nobody else.
async fn accept(listener: &UnixListener, user: u32) -> Outcome<UnixStream> {
    loop {
        let (stream, _) = listener.accept().await.map_err(Failure::failed)?;
        let expected = if geteuid().is_root() {
            user
        } else {
            geteuid().as_raw()
        };
        if stream.peer_cred().is_ok_and(|peer| peer.uid() == expected) {
            return Ok(stream);
        }
        tracing::warn!("somebody else knocked at the socket of a plugin");
    }
}

fn explain(status: std::io::Result<std::process::ExitStatus>) -> String {
    status.map_or_else(
        |error| error.to_string(),
        |status| format!("it ended with {status}"),
    )
}

/// Asks the whole group of processes to end, and ends it when that takes too long.
async fn end(process: u32, child: &mut Child) {
    signal(process, Signal::TERM);
    if timeout(END_PATIENCE, child.wait()).await.is_err() {
        signal(process, Signal::KILL);
        let _ = child.wait().await;
    }
}

fn signal(process: u32, signal: Signal) {
    if let Some(group) = i32::try_from(process).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(group, signal);
    }
}

async fn last_words(lines: &mut mpsc::Receiver<String>) -> String {
    let mut last = None;
    while let Ok(Some(line)) = timeout(Duration::from_millis(200), lines.recv()).await {
        last = Some(line);
    }
    last.map_or_else(String::new, |line| format!(". Its last words: {line}"))
}

/// Passes on each line, and cuts the ones that never end.
async fn pass_on(output: impl AsyncRead + Unpin, lines: mpsc::Sender<String>) {
    let mut reader = BufReader::new(output);
    let mut line = Vec::new();
    loop {
        let Ok(chunk) = reader.fill_buf().await else {
            return;
        };
        if chunk.is_empty() {
            return;
        }
        let end = chunk.iter().position(|byte| *byte == b'\n');
        let taken = end.map_or(chunk.len(), |at| at + 1);
        let room = LINE_BYTES.saturating_sub(line.len());
        line.extend_from_slice(&chunk[..end.unwrap_or(taken).min(room)]);
        reader.consume(taken);
        if end.is_some() {
            if !line.is_empty() {
                let text = String::from_utf8_lossy(&line).into_owned();
                if lines.send(text).await.is_err() {
                    return;
                }
            }
            line.clear();
        }
    }
}

/// The ticks of processor time and the bytes of memory, where the system tells them.
fn read_usage(process: u32) -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    let fields: Vec<_> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let number = |at: usize| fields.get(at)?.parse::<u64>().ok();
    let memory = number(21)? * rustix::param::page_size() as u64;
    Some((number(11)? + number(12)?, memory))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    async fn run(script: &str) -> Outcome<(Processes, Running, tempfile::TempDir)> {
        let directory = tempfile::tempdir().expect("directory");
        let package = directory.path().join("plugins/lamps");
        std::fs::create_dir_all(&package).expect("package");
        std::fs::create_dir_all(directory.path().join("files/lamps")).expect("files");
        let program = package.join("run");
        std::fs::write(&program, format!("#!/usr/bin/env python3\n{script}")).expect("write");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
        let at = |name: &str| directory.path().join(name);
        let processes = Processes::new(at("plugins"), at("files"), at("s")).expect("processes");
        let launch = Launch {
            plugin: PluginId::parse("lamps").expect("id"),
            program: "run".to_owned(),
            user: geteuid().as_raw(),
        };
        let running = processes.run(&launch).await?;
        Ok((processes, running, directory))
    }

    const CONNECT: &str = "import os, socket, sys, time
bus = socket.socket(socket.AF_UNIX)
bus.connect(os.environ['OPEN_HOME_BUS'])
";

    #[tokio::test]
    async fn a_plugin_gets_its_own_settings_and_nothing_of_the_portal() {
        let script = format!(
            "{CONNECT}print(sorted(k for k in os.environ if 'CARGO' in k), flush=True)\ntime.sleep(60)"
        );
        let (_, mut running, _directory) = run(&script).await.expect("run");
        assert_eq!(running.lines.recv().await.as_deref(), Some("[]"));
        drop(running.stop);
        assert_eq!(running.ended.await.as_deref(), Ok("it was stopped"));
    }

    #[tokio::test]
    async fn a_plugin_is_told_to_stay_small() {
        let script = format!(
            "{CONNECT}print(os.environ['MALLOC_ARENA_MAX'], os.environ['TOKIO_WORKER_THREADS'], flush=True)\ntime.sleep(60)"
        );
        let (_, mut running, _directory) = run(&script).await.expect("run");
        assert_eq!(running.lines.recv().await.as_deref(), Some("2 2"));
    }

    #[tokio::test]
    async fn a_plugin_that_does_not_start_leaves_its_last_words() {
        let outcome =
            run("import sys\nprint('no radio found', file=sys.stderr)\nsys.exit(3)").await;
        let message = outcome.err().expect("failed").message;
        assert!(message.contains("exit status: 3"), "{message}");
        assert!(message.contains("no radio found"), "{message}");
    }

    #[tokio::test]
    async fn the_end_of_a_plugin_is_noticed() {
        let (_, running, _directory) = run(&format!("{CONNECT}sys.exit(1)")).await.expect("run");
        assert_eq!(
            running.ended.await.as_deref(),
            Ok("it ended with exit status: 1")
        );
    }
}
