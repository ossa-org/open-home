use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use open_home_app::{Place, Secrets};
use open_home_infrastructure::{FOLDER, POSTGRES, SQLITE};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

/// Where everything is, from the environment.
#[derive(Debug, Clone)]
pub struct Config {
    pub address: SocketAddr,
    pub data: PathBuf,
    pub web: PathBuf,
    pub sockets: PathBuf,
    pub database: Place,
    pub backups: Place,
    pub metrics_token: Option<String>,
    pub plain_sources: bool,
    pub catalog: Option<String>,
}

fn read(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Puts the password from a file into the address of a database. A file keeps it out of the
/// settings of the container.
fn with_password(address: String, file: Option<String>) -> Result<String, String> {
    let Some(file) = file else {
        return Ok(address);
    };
    let password = std::fs::read_to_string(&file).map_err(|error| format!("{file}: {error}"))?;
    let password = utf8_percent_encode(password.trim(), NON_ALPHANUMERIC).to_string();
    address
        .split_once('@')
        .map(|(user, rest)| format!("{user}:{password}@{rest}"))
        .ok_or_else(|| "OPEN_HOME_DATABASE looks like postgres://user@host/database".to_owned())
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::read(read)
    }

    fn read(read: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let data = std::path::absolute(read("OPEN_HOME_DATA").unwrap_or_else(|| "data".to_owned()))
            .map_err(|error| error.to_string())?;
        let place = |kind: &str, address: String| Place {
            id: Place::OWN.to_owned(),
            name: "Open Home".to_owned(),
            kind: kind.to_owned(),
            address,
        };
        let inside = |name: &str| data.join(name).to_string_lossy().into_owned();
        Ok(Self {
            address: read("OPEN_HOME_ADDRESS")
                .unwrap_or_else(|| "127.0.0.1:8443".to_owned())
                .parse()
                .map_err(|_| "OPEN_HOME_ADDRESS looks like 0.0.0.0:8443".to_owned())?,
            web: read("OPEN_HOME_WEB").map_or_else(|| "web/dist".into(), PathBuf::from),
            sockets: read("OPEN_HOME_SOCKETS").map_or_else(|| data.join("run"), PathBuf::from),
            database: match read("OPEN_HOME_DATABASE") {
                Some(address) => place(
                    POSTGRES,
                    with_password(address, read("OPEN_HOME_DATABASE_PASSWORD_FILE"))?,
                ),
                None => place(SQLITE, inside("open-home.sqlite3")),
            },
            backups: place(
                FOLDER,
                read("OPEN_HOME_BACKUPS").unwrap_or_else(|| inside("backups")),
            ),
            metrics_token: read("OPEN_HOME_METRICS_TOKEN"),
            plain_sources: read("OPEN_HOME_PLAIN_SOURCES").as_deref() == Some("yes"),
            catalog: read("OPEN_HOME_CATALOG"),
            data,
        })
    }
}

/// Reads the key that seals saved addresses, and makes one in a new home.
pub fn secrets(data: &Path) -> Result<Secrets, String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = data.join("secret.key");
    let explain = |error: std::io::Error| format!("{}: {error}", path.display());
    std::fs::create_dir_all(data).map_err(explain)?;
    if !path.exists() {
        let key = Secrets::random::<{ Secrets::KEY_BYTES }>().map_err(|error| error.message)?;
        let mut options = std::fs::OpenOptions::new();
        options
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut file| file.write_all(&key).and_then(|()| file.sync_all()))
            .map_err(explain)?;
    }
    let key = std::fs::read(&path).map_err(explain)?;
    let key = key
        .try_into()
        .map_err(|_| format!("{} is not a key", path.display()))?;
    Ok(Secrets::new(&key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(pairs: &[(&str, &str)]) -> Result<Config, String> {
        Config::read(|name| {
            let found = pairs.iter().find(|(known, _)| *known == name);
            found.map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn a_home_needs_no_settings() {
        let config = with(&[]).expect("config");
        assert!(config.address.ip().is_loopback());
        assert_eq!(config.database.kind, SQLITE);
        assert!(config.data.is_absolute());
        assert!(config.database.address.ends_with("data/open-home.sqlite3"));
        assert_eq!(config.backups.kind, FOLDER);
        assert_eq!(config.metrics_token, None);
        assert!(!config.plain_sources);
    }

    #[test]
    fn a_wrong_address_is_named() {
        let error = with(&[("OPEN_HOME_ADDRESS", "everywhere")]).expect_err("wrong");
        assert!(error.contains("OPEN_HOME_ADDRESS"));
    }

    #[test]
    fn the_password_of_a_database_comes_from_a_file() {
        let file = tempfile::NamedTempFile::new().expect("file");
        std::fs::write(file.path(), "p@ss/word\n").expect("password");
        let path = file.path().to_str().expect("path");
        let database = |address: &str, file: &str| {
            with(&[
                ("OPEN_HOME_DATABASE", address),
                ("OPEN_HOME_DATABASE_PASSWORD_FILE", file),
            ])
            .map(|config| config.database.address)
        };
        assert_eq!(
            database("postgres://home@db/home", path).as_deref(),
            Ok("postgres://home:p%40ss%2Fword@db/home")
        );
        assert!(database("postgres://db/home", path).is_err());
        let missing = database("postgres://home@db/home", "/nowhere/password");
        assert!(missing.expect_err("missing").contains("/nowhere/password"));
    }

    #[test]
    fn the_key_of_a_home_is_made_once_and_for_its_owner_alone() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().expect("directory");
        let data = directory.path().join("new");
        let key = data.join("secret.key");
        secrets(&data).expect("key");
        let first = std::fs::read(&key).expect("key");
        secrets(&data).expect("key");
        assert_eq!(std::fs::read(&key).expect("key"), first);
        let mode = std::fs::metadata(&key).expect("key").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::write(&key, "short").expect("write");
        assert!(secrets(&data).is_err());
    }
}
