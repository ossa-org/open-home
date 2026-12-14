use std::collections::HashMap;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use open_home_app::{Outcome, Packages, Secrets, Unpacked};
use open_home_protocol::{Failure, FailureCode, Manifest, PluginId};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{bad, hand_over, private_folder};

const GITHUB_API: &str = "api.github.com";
const MANIFEST: &str = "open-home.json";
const SUMS: &str = "SHA256SUMS";
const PACKED_BYTES: u64 = 200 * 1024 * 1024;
const UNPACKED_BYTES: u64 = 1024 * 1024 * 1024;
const TEXT_BYTES: u64 = 1024 * 1024;
const ENTRIES: usize = 20_000;
const CONNECT_PATIENCE: Duration = Duration::from_secs(15);
const WAITS_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const SLIP: &str = ".json";
const HEAD_BYTES: u64 = 20;
const READ_PATIENCE: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// The file of a release that is made for this system.
#[derive(Debug, PartialEq, Eq)]
struct Package {
    address: String,
    sum: String,
}

/// Gets packages from the releases of a repository on GitHub, Forgejo or Gitea.
#[derive(Debug)]
pub struct Releases {
    client: Client,
    plain: bool,
    packages: PathBuf,
    files: PathBuf,
    waiting: Mutex<HashMap<String, Unpacked>>,
}

impl Releases {
    /// Packages go to `packages` and the files of plugins to `files`. With `plain` a repository
    /// may also have an `http` address, for a server in the own network.
    pub fn new(packages: PathBuf, files: PathBuf, plain: bool) -> Outcome<Self> {
        let client = Client::builder()
            .user_agent("open-home")
            .https_only(!plain)
            .connect_timeout(CONNECT_PATIENCE)
            .read_timeout(READ_PATIENCE)
            .build()
            .map_err(Failure::failed)?;
        let releases = Self {
            client,
            plain,
            packages,
            files,
            waiting: Mutex::default(),
        };
        std::fs::create_dir_all(releases.aside()).map_err(Failure::failed)?;
        releases.pick_up().map_err(Failure::failed)?;
        std::fs::create_dir_all(&releases.files).map_err(Failure::failed)?;
        Ok(releases)
    }

    fn aside(&self) -> PathBuf {
        self.packages.join(".unpacked")
    }

    fn slip(&self, ticket: &str) -> PathBuf {
        self.aside().join(format!("{ticket}{SLIP}"))
    }

    /// Finds the packages that were waiting before a restart. Old ones and broken ones go away.
    fn pick_up(&self) -> std::io::Result<()> {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in std::fs::read_dir(self.aside())? {
            let path = entry?.path();
            let name = path.file_name().and_then(|name| name.to_str());
            let ticket = name.unwrap_or_default().trim_end_matches(SLIP).to_owned();
            if waiting.contains_key(&ticket) {
                continue;
            }
            let folder = self.aside().join(&ticket);
            match (read_slip(&self.slip(&ticket)), whole(&folder)) {
                (Some(source), Ok(manifest)) => {
                    let unpacked = Unpacked {
                        ticket: ticket.clone(),
                        manifest,
                        source,
                    };
                    waiting.insert(ticket, unpacked);
                }
                _ => {
                    let _ = std::fs::remove_dir_all(&folder);
                    let _ = std::fs::remove_file(self.slip(&ticket));
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        Ok(())
    }

    fn place(&self, plugin: &PluginId) -> PathBuf {
        self.packages.join(plugin.as_str())
    }

    fn previous(&self, plugin: &PluginId) -> PathBuf {
        self.packages.join(format!(".previous-{plugin}"))
    }

    fn is_github(&self, source: &str) -> Outcome<bool> {
        let api = api_address(source, self.plain)?;
        Ok(api.host_str() == Some(GITHUB_API))
    }

    async fn release(&self, source: &str) -> Outcome<Release> {
        let address = api_address(source, self.plain)?;
        let answer = self.client.get(address).send().await.map_err(unreachable)?;
        match answer.status() {
            StatusCode::NOT_FOUND => return Err(no_release()),
            StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
                return Err(Failure::new(
                    FailureCode::Unavailable,
                    "too many questions to this server, try again in an hour",
                ));
            }
            _ => {}
        }
        let text = self.take(answer, TEXT_BYTES).await?;
        serde_json::from_slice(&text).map_err(|_| bad("the server did not return a release"))
    }

    /// Finds the package through the pages of GitHub, which unlike its API can be asked without a
    /// limit. Gives nothing when the release has no list of checksums.
    async fn on_page(&self, repository: &str) -> Outcome<Option<Package>> {
        let files = format!("{repository}/releases/latest/download");
        let sums = self.client.get(format!("{files}/{SUMS}"));
        let sums = sums.send().await.map_err(unreachable)?;
        if sums.status() == StatusCode::NOT_FOUND {
            return self.tag_on_page(repository).await.map(|_| None);
        }
        let sums = self.take(sums, TEXT_BYTES).await?;
        let sums = String::from_utf8_lossy(&sums);
        let ending = ending();
        let (name, sum) = entries(&sums)
            .find(|(name, _)| name.ends_with(&ending))
            .ok_or_else(|| no_package(&ending))?;
        Ok(Some(Package {
            address: format!("{files}/{name}"),
            sum: sum.to_owned(),
        }))
    }

    /// The tag of the latest release, which is where its page leads to.
    async fn tag_on_page(&self, repository: &str) -> Outcome<String> {
        let page = self.client.get(format!("{repository}/releases/latest"));
        let page = page.send().await.map_err(unreachable)?;
        if page.status() == StatusCode::NOT_FOUND {
            return Err(no_release());
        }
        let page = page.error_for_status().map_err(unreachable)?;
        let tag = page.url().path().split_once("/releases/tag/");
        tag.map(|(_, tag)| tag.to_owned()).ok_or_else(no_release)
    }

    async fn in_api(&self, source: &str) -> Outcome<Package> {
        let release = self.release(source).await?;
        let ending = ending();
        let package = release
            .assets
            .iter()
            .find(|asset| asset.name.ends_with(&ending))
            .ok_or_else(|| no_package(&ending))?;
        let sum = match &package.digest {
            Some(digest) => digest.strip_prefix("sha256:").map(str::to_owned),
            None => match release.assets.iter().find(|asset| asset.name == SUMS) {
                Some(sums) => {
                    let sums = self.download(&sums.browser_download_url, TEXT_BYTES);
                    let sums = sums.await?;
                    let sums = String::from_utf8_lossy(&sums);
                    entries(&sums)
                        .find(|(name, _)| *name == package.name)
                        .map(|(_, sum)| sum.to_owned())
                }
                None => None,
            },
        };
        Ok(Package {
            address: package.browser_download_url.clone(),
            sum: sum.ok_or_else(|| bad("the release has no checksum for its package"))?,
        })
    }

    async fn download(&self, address: &str, most: u64) -> Outcome<Vec<u8>> {
        let request = self.client.get(address);
        let answer = request.send().await.map_err(unreachable)?;
        self.take(answer, most).await
    }

    async fn take(&self, answer: reqwest::Response, most: u64) -> Outcome<Vec<u8>> {
        let answer = answer.error_for_status().map_err(unreachable)?;
        let mut bytes = Vec::new();
        let mut stream = answer.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(unreachable)?;
            if bytes.len() as u64 + chunk.len() as u64 > most {
                return Err(bad("the package is too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    async fn open(&self, bytes: Vec<u8>, source: Option<String>) -> Outcome<Unpacked> {
        let ticket = Secrets::token()?;
        let folder = self.aside().join(&ticket);
        let into = folder.clone();
        let opened = tokio::task::spawn_blocking(move || unpack(&bytes, &into))
            .await
            .map_err(Failure::failed)?;
        let manifest = opened.inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&folder);
        })?;
        let slip = serde_json::to_vec(&source).map_err(Failure::failed)?;
        std::fs::write(self.slip(&ticket), slip).map_err(Failure::failed)?;
        let unpacked = Unpacked {
            ticket: ticket.clone(),
            manifest,
            source,
        };
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(ticket, unpacked.clone());
        Ok(unpacked)
    }
}

#[async_trait]
impl Packages for Releases {
    async fn fetch(&self, source: &str) -> Outcome<Unpacked> {
        let source = repository(source);
        let on_page = if self.is_github(source)? {
            self.on_page(source).await?
        } else {
            None
        };
        let package = match on_page {
            Some(package) => package,
            None => self.in_api(source).await?,
        };
        let bytes = self.download(&package.address, PACKED_BYTES).await?;
        if !hex(&Sha256::digest(&bytes)).eq_ignore_ascii_case(&package.sum) {
            return Err(bad("the package does not match its checksum"));
        }
        self.open(bytes, Some(source.to_owned())).await
    }

    async fn latest(&self, source: &str) -> Outcome<String> {
        let source = repository(source);
        let tag = if self.is_github(source)? {
            self.tag_on_page(source).await?
        } else {
            self.release(source).await?.tag_name
        };
        Ok(tag.trim_start_matches('v').to_owned())
    }

    async fn unpack(&self, bytes: Vec<u8>) -> Outcome<Unpacked> {
        self.open(bytes, None).await
    }

    async fn install(&self, ticket: &str, user: u32) -> Outcome<Manifest> {
        let unpacked = self.unpacked(ticket)?;
        let id = &unpacked.manifest.id;
        let (place, previous) = (self.place(id), self.previous(id));
        let files = self.files.join(id.as_str());
        private_folder(&files)?;
        hand_over(&files, user)?;
        if place.exists() {
            let _ = std::fs::remove_dir_all(&previous);
            std::fs::rename(&place, &previous).map_err(Failure::failed)?;
        }
        if let Err(error) = std::fs::rename(self.aside().join(ticket), &place) {
            let _ = std::fs::rename(&previous, &place);
            return Err(Failure::failed(error));
        }
        let _ = std::fs::remove_file(self.slip(ticket));
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(ticket);
        Ok(unpacked.manifest)
    }

    async fn go_back(&self, plugin: &PluginId) -> Outcome<()> {
        let (place, previous) = (self.place(plugin), self.previous(plugin));
        if !previous.exists() && place.exists() {
            return Ok(());
        }
        if !previous.exists() {
            return Err(Failure::failed("the previous version is gone"));
        }
        let _ = std::fs::remove_dir_all(&place);
        std::fs::rename(previous, place).map_err(Failure::failed)
    }

    async fn remove(&self, plugin: &PluginId) -> Outcome<()> {
        for folder in [
            self.place(plugin),
            self.previous(plugin),
            self.files.join(plugin.as_str()),
        ] {
            if folder.exists() {
                std::fs::remove_dir_all(folder).map_err(Failure::failed)?;
            }
        }
        Ok(())
    }

    fn unpacked(&self, ticket: &str) -> Outcome<Unpacked> {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(ticket)
            .cloned()
            .ok_or_else(|| Failure::new(FailureCode::NotFound, "choose the package again"))
    }

    fn installed(&self, plugin: &PluginId) -> Option<Manifest> {
        whole(&self.place(plugin)).ok()
    }
}

/// The name of this system in the name of a package.
fn system() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The address of a repository without what people copy along with it.
fn repository(source: &str) -> &str {
    let source = source.trim().trim_end_matches('/');
    source.trim_end_matches(".git")
}

/// How the name of a package for this system ends.
fn ending() -> String {
    format!("open-home-{}.tar.gz", system())
}

fn no_release() -> Failure {
    bad("this repository does not exist or has no release yet")
}

fn no_package(ending: &str) -> Failure {
    bad(format!(
        "the latest release has no package for this system, {ending}"
    ))
}

fn unreachable(error: reqwest::Error) -> Failure {
    Failure::new(
        FailureCode::Unavailable,
        format!("the repository cannot be reached: {}", error.without_url()),
    )
}

fn api_address(source: &str, plain: bool) -> Outcome<Url> {
    let wrong = || bad("use an address like https://github.com/ossa-org/open-robot");
    let url = Url::parse(source).map_err(|_| wrong())?;
    let parts: Vec<_> = url.path_segments().into_iter().flatten().collect();
    let [owner, name] = parts[..] else {
        return Err(wrong());
    };
    let fits = |part: &str| {
        !part.is_empty()
            && part != ".."
            && part
                .chars()
                .all(|one| one.is_ascii_alphanumeric() || "-_.".contains(one))
    };
    let scheme = url.scheme() == "https" || (plain && url.scheme() == "http");
    if !scheme || !fits(owner) || !fits(name) || !url.username().is_empty() {
        return Err(wrong());
    }
    let mut api = url.clone();
    if url.host_str() == Some("github.com") {
        api.set_host(Some(GITHUB_API)).map_err(|_| wrong())?;
        api.set_path(&format!("/repos/{owner}/{name}/releases/latest"));
    } else {
        api.set_path(&format!("/api/v1/repos/{owner}/{name}/releases/latest"));
    }
    api.set_query(None);
    api.set_fragment(None);
    Ok(api)
}

/// The names and the checksums in a list made by `sha256sum`.
fn entries(sums: &str) -> impl Iterator<Item = (&str, &str)> {
    sums.lines().filter_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        Some((name.trim().trim_start_matches('*'), sum))
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Unpacks plain files and folders only, and nothing outside of the folder.
fn unpack(bytes: &[u8], into: &Path) -> Outcome<Manifest> {
    let broken = |_| bad("this file is not a plugin");
    std::fs::create_dir_all(into).map_err(Failure::failed)?;
    let reader = GzDecoder::new(bytes).take(UNPACKED_BYTES);
    let mut archive = tar::Archive::new(reader);
    for (count, entry) in archive.entries().map_err(broken)?.enumerate() {
        let mut entry = entry.map_err(broken)?;
        let path = entry.path().map_err(broken)?.into_owned();
        let inside = path
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        let kind = entry.header().entry_type();
        if count >= ENTRIES || !inside || !(kind.is_file() || kind.is_dir()) {
            return Err(bad(
                "the package holds something that does not belong there",
            ));
        }
        let target = into.join(&path);
        if kind.is_dir() {
            std::fs::create_dir_all(&target).map_err(Failure::failed)?;
            continue;
        }
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(Failure::failed)?;
        }
        let mut file = std::fs::File::create(&target).map_err(Failure::failed)?;
        std::io::copy(&mut entry, &mut file).map_err(broken)?;
        let runs = entry.header().mode().is_ok_and(|mode| mode & 0o100 != 0);
        let mode = if runs { 0o755 } else { 0o644 };
        file.set_permissions(std::fs::Permissions::from_mode(mode))
            .map_err(Failure::failed)?;
    }
    whole(into)
}

/// Reads the manifest of an unpacked package and checks that its program fits this system.
fn whole(folder: &Path) -> Outcome<Manifest> {
    let text = std::fs::read_to_string(folder.join(MANIFEST))
        .map_err(|_| bad(format!("the package has no {MANIFEST}")))?;
    let manifest = Manifest::parse(&text).map_err(|error| bad(error.to_string()))?;
    let mut head = Vec::new();
    std::fs::File::open(folder.join(&manifest.run))
        .and_then(|program| program.take(HEAD_BYTES).read_to_end(&mut head))
        .map_err(|_| bad(format!("the package has no `{}`", manifest.run)))?;
    if fits(&head, std::env::consts::ARCH) {
        Ok(manifest)
    } else {
        Err(bad(format!(
            "the program in this package is not made for {}",
            system()
        )))
    }
}

/// The number of a processor in the head of an ELF file. All of these have the low byte first.
fn machine(processor: &str) -> Option<u8> {
    match processor {
        "x86_64" => Some(0x3e),
        "aarch64" => Some(0xb7),
        "arm" => Some(0x28),
        "riscv64" => Some(0xf3),
        _ => None,
    }
}

/// Whether a program with this beginning can run here: a script, or a program for this processor.
fn fits(head: &[u8], processor: &str) -> bool {
    let Some(machine) = machine(processor) else {
        return !head.is_empty();
    };
    match head {
        [b'#', b'!', ..] => true,
        [0x7f, b'E', b'L', b'F', ..] => {
            cfg!(target_os = "linux") && head.get(18..20) == Some(&[machine, 0])
        }
        _ => !cfg!(target_os = "linux") && !head.is_empty(),
    }
}

/// The address that a waiting package came from, when the slip is there and not too old.
fn read_slip(path: &Path) -> Option<Option<String>> {
    let age = std::fs::metadata(path).ok()?.modified().ok()?.elapsed();
    if age.is_ok_and(|age| age > WAITS_FOR) {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::Router;
    use axum::routing::get;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use serde_json::json;

    use super::*;

    fn package(version: &str, extra: &[(&str, tar::EntryType)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        let manifest = json!({
            "protocol": 1, "id": "lamps", "name": "Lamps", "version": version, "run": "bin/lamps"
        })
        .to_string();
        let mut add = |name: &str, kind: tar::EntryType, mode: u32, body: &[u8]| {
            let mut header = tar::Header::new_gnu();
            header.as_gnu_mut().expect("gnu").name[..name.len()].copy_from_slice(name.as_bytes());
            header.set_entry_type(kind);
            header.set_size(body.len() as u64);
            header.set_mode(mode);
            header.set_cksum();
            builder.append(&header, body).expect("append");
        };
        add(
            MANIFEST,
            tar::EntryType::Regular,
            0o600,
            manifest.as_bytes(),
        );
        add("bin/lamps", tar::EntryType::Regular, 0o4777, b"#!/bin/sh\n");
        for (name, kind) in extra {
            add(name, *kind, 0o644, b"");
        }
        builder.into_inner().expect("tar").finish().expect("gzip")
    }

    fn releases(directory: &Path) -> Releases {
        Releases::new(directory.join("plugins"), directory.join("files"), true).expect("releases")
    }

    #[tokio::test]
    async fn a_package_is_installed_replaced_and_brought_back() {
        let directory = tempfile::tempdir().expect("directory");
        let releases = releases(directory.path());
        let version = || {
            let text =
                std::fs::read_to_string(directory.path().join("plugins/lamps/open-home.json"));
            Manifest::parse(&text.expect("installed"))
                .expect("manifest")
                .version
        };
        for number in ["1", "2"] {
            let unpacked = releases.unpack(package(number, &[])).await.expect("unpack");
            releases
                .install(&unpacked.ticket, 0)
                .await
                .expect("install");
            assert!(
                releases.unpacked(&unpacked.ticket).is_err(),
                "a ticket is used once"
            );
            assert_eq!(version(), number);
        }
        let program = std::fs::metadata(directory.path().join("plugins/lamps/bin/lamps"));
        assert_eq!(
            program.expect("program").permissions().mode() & 0o7777,
            0o755
        );
        let id = PluginId::parse("lamps").expect("id");
        releases.go_back(&id).await.expect("back");
        assert_eq!(version(), "1");
        releases.remove(&id).await.expect("remove");
        assert!(!directory.path().join("plugins/lamps").exists());
    }

    #[tokio::test]
    async fn a_waiting_package_is_still_there_after_a_restart() {
        let directory = tempfile::tempdir().expect("directory");
        let before = releases(directory.path());
        let kept = before.unpack(package("1", &[])).await.expect("unpack");
        let cut_off = directory.path().join("plugins/.unpacked/half");
        std::fs::create_dir_all(&cut_off).expect("folder");

        let after = releases(directory.path());
        assert_eq!(after.unpacked(&kept.ticket), Ok(kept.clone()));
        assert!(!cut_off.exists(), "a half unpacked one goes away");
        after.install(&kept.ticket, 0).await.expect("install");
        assert_eq!(after.installed(&kept.manifest.id), Some(kept.manifest));
        assert!(releases(directory.path()).unpacked(&kept.ticket).is_err());
    }

    #[tokio::test]
    async fn an_install_cut_off_in_the_middle_loses_no_version() {
        let directory = tempfile::tempdir().expect("directory");
        let releases = releases(directory.path());
        let first = releases.unpack(package("1", &[])).await.expect("unpack");
        releases.install(&first.ticket, 0).await.expect("install");
        let second = releases.unpack(package("2", &[])).await.expect("unpack");
        let plugins = directory.path().join("plugins");
        std::fs::rename(plugins.join("lamps"), plugins.join(".previous-lamps")).expect("cut off");
        releases.install(&second.ticket, 0).await.expect("again");
        let id = &first.manifest.id;
        releases.go_back(id).await.expect("back");
        releases.go_back(id).await.expect("the same once more");
        assert_eq!(releases.installed(id), Some(first.manifest));
    }

    #[test]
    fn a_program_has_to_be_made_for_this_processor() {
        let elf = |machine: u8| {
            let mut head = b"\x7fELF".to_vec();
            head.resize(18, 0);
            head.extend([machine, 0]);
            head
        };
        let all = [
            ("x86_64", 0x3e),
            ("aarch64", 0xb7),
            ("arm", 0x28),
            ("riscv64", 0xf3),
        ];
        for (processor, own) in all {
            assert!(fits(b"#!/bin/sh\n", processor));
            assert!(!fits(b"", processor));
            for (_, machine) in all {
                let expected = cfg!(target_os = "linux") && machine == own;
                assert_eq!(fits(&elf(machine), processor), expected, "{processor}");
            }
        }
    }

    #[tokio::test]
    async fn a_package_cannot_reach_out_of_its_folder() {
        let directory = tempfile::tempdir().expect("directory");
        let releases = releases(directory.path());
        for (name, kind) in [
            ("../escaped", tar::EntryType::Regular),
            ("/tmp/open-home-escaped", tar::EntryType::Regular),
            ("link", tar::EntryType::Symlink),
            ("link", tar::EntryType::Link),
            ("device", tar::EntryType::Char),
        ] {
            let refused = releases.unpack(package("1", &[(name, kind)])).await;
            assert!(refused.is_err(), "{name} {kind:?}");
        }
        assert!(releases.unpack(b"not a package".to_vec()).await.is_err());
        let left = std::fs::read_dir(directory.path().join("plugins/.unpacked"));
        assert_eq!(left.expect("folder").count(), 0, "nothing stays behind");
    }

    async fn serve(sum: Option<String>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let home = format!("http://{}", listener.local_addr().expect("address"));
        let name = format!("lamps-open-home-{}.tar.gz", system());
        let asset =
            |name: &str| json!({ "name": name, "browser_download_url": format!("{home}/{name}") });
        let mut assets = vec![asset(&name)];
        if sum.is_some() {
            assets.push(asset(SUMS));
        }
        let release = Arc::new(json!({ "tag_name": "v1.2.0", "assets": assets }));
        let sums = format!(
            "{}  other\n{} *{name}\n",
            "0".repeat(64),
            sum.unwrap_or_default()
        );
        let router = Router::new()
            .route(
                "/api/v1/repos/me/lamps/releases/latest",
                get(move || async move { axum::Json(Arc::unwrap_or_clone(release)) }),
            )
            .route(&format!("/{name}"), get(async || package("1", &[])))
            .route(&format!("/{SUMS}"), get(move || async move { sums }));
        tokio::spawn(async move { axum::serve(listener, router).await });
        format!("{home}/me/lamps.git")
    }

    #[tokio::test]
    async fn a_release_is_taken_only_with_the_right_checksum() {
        let directory = tempfile::tempdir().expect("directory");
        let releases = releases(directory.path());
        let right = hex(&Sha256::digest(package("1", &[])));
        let source = serve(Some(right)).await;
        let unpacked = releases.fetch(&source).await.expect("fetch");
        assert_eq!(unpacked.source.as_deref(), source.strip_suffix(".git"));
        assert_eq!(releases.latest(&source).await.expect("latest"), "1.2.0");
        for sum in [Some("0".repeat(64)), None] {
            let refused = releases
                .fetch(&serve(sum).await)
                .await
                .expect_err("refused");
            assert!(refused.message.contains("checksum"), "{refused}");
        }
    }

    #[tokio::test]
    async fn a_release_is_found_without_the_api() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
        let listener = listener.expect("bind");
        let home = format!("http://{}", listener.local_addr().expect("address"));
        let name = format!("lamps-{}", ending());
        let sums = format!("1  lamps.dmg\n2 *{name}\n");
        let to_tag = async || axum::response::Redirect::to("/me/bare/releases/tag/v1");
        let to_list = async || axum::response::Redirect::to("/me/empty/releases");
        let router = Router::new()
            .route(
                &format!("/me/lamps/releases/latest/download/{SUMS}"),
                get(move || async move { sums }),
            )
            .route(
                &format!("/me/other/releases/latest/download/{SUMS}"),
                get(async || "1  other.dmg\n"),
            )
            .route("/me/bare/releases/latest", get(to_tag))
            .route("/me/bare/releases/tag/v1", get(async || "a release"))
            .route("/me/empty/releases/latest", get(to_list))
            .route("/me/empty/releases", get(async || "nothing yet"));
        tokio::spawn(async move { axum::serve(listener, router).await });
        let directory = tempfile::tempdir().expect("directory");
        let releases = releases(directory.path());
        let find =
            async |repository: &str| releases.on_page(&format!("{home}/me/{repository}")).await;
        let expected = Package {
            address: format!("{home}/me/lamps/releases/latest/download/{name}"),
            sum: "2".to_owned(),
        };
        assert_eq!(find("lamps").await.expect("found"), Some(expected));
        assert_eq!(find("bare").await.expect("no list"), None);
        let tag = releases.tag_on_page(&format!("{home}/me/bare")).await;
        assert_eq!(tag.expect("tag"), "v1");
        for (repository, reason) in [
            ("other", "no package for this system"),
            ("empty", "no release yet"),
            ("gone", "no release yet"),
        ] {
            let refused = find(repository).await.expect_err(repository);
            assert!(refused.message.contains(reason), "{refused}");
        }
    }

    #[test]
    fn the_address_of_a_repository_leads_to_its_releases() {
        let api = |source| api_address(source, false).map(String::from);
        assert_eq!(
            api("https://github.com/ossa-org/open-robot").expect("address"),
            "https://api.github.com/repos/ossa-org/open-robot/releases/latest"
        );
        assert_eq!(
            api("https://codeberg.org/me/lamps").expect("address"),
            "https://codeberg.org/api/v1/repos/me/lamps/releases/latest"
        );
        for wrong in [
            "open-robot",
            "http://github.com/ossa-org/open-robot",
            "https://github.com/ossa-org",
            "https://github.com/a/b/c",
            "file:///etc/passwd",
            "https://me:secret@github.com/a/b",
        ] {
            assert!(api(wrong).is_err(), "{wrong}");
        }
    }
}
