use open_home_protocol::{Access, Grant, Level, Manifest, Target};
use serde::{Deserialize, Serialize};

/// Somebody who can sign in.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub name: String,
    pub password: String,
    pub role: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub look: Option<Look>,
    #[serde(default)]
    pub degrees: Option<Degrees>,
    #[serde(default)]
    pub hidden: Vec<Notice>,
}

impl std::fmt::Debug for Person {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Person")
            .field("id", &self.id)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Something about the safety of the home that a person was told, and does not want to hear again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Notice {
    Password,
    Protection,
}

/// The colours a person chose. Which themes there are is up to the interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub theme: String,
    pub mode: Mode,
}

/// Whether the screen is light or dark, or does what the device does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    System,
    Light,
    Dark,
}

/// What a person reads temperatures in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Degrees {
    Celsius,
    Fahrenheit,
}

/// A name for what several people may do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub grants: Access,
}

impl Role {
    pub const ADMINISTRATOR: &str = "administrator";

    /// The roles of a new home.
    pub(crate) fn first() -> [Self; 2] {
        [
            Self {
                id: Self::ADMINISTRATOR.to_owned(),
                name: "Administrator".to_owned(),
                grants: Access::everything(),
            },
            Self {
                id: "family".to_owned(),
                name: "Family".to_owned(),
                grants: Access(vec![Grant {
                    target: Target::Everything,
                    level: Level::Control,
                }]),
            },
        ]
    }
}

/// Where something is kept. The address is sealed on disk, as it can hold a password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub address: String,
}

impl Place {
    /// The one that is always there.
    pub const OWN: &str = "open-home";
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Never,
    #[default]
    Day,
    Week,
}

impl Every {
    pub(crate) fn seconds(self) -> Option<i64> {
        match self {
            Self::Never => None,
            Self::Day => Some(24 * 60 * 60),
            Self::Week => Some(7 * 24 * 60 * 60),
        }
    }
}

/// An installed plugin and what was chosen for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRecord {
    pub manifest: Manifest,
    pub source: Option<String>,
    pub user: u32,
    pub database: String,
    pub backup_place: String,
    pub backup_every: Every,
    pub backups_kept: usize,
    pub last_backup: Option<i64>,
    pub enabled: bool,
}
