use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use open_home_protocol::PluginId;

use crate::plugins::to_key;
use crate::ports::Unpacked;
use crate::{Outcome, Portal, now};

const LOOK_EVERY: i64 = 24 * 60 * 60;
const RETRY_AFTER: i64 = 60 * 60;

#[derive(Debug, Default)]
struct Look {
    again_at: i64,
    latest: Option<String>,
}

/// The versions that repositories have now, as far as anybody looked.
#[derive(Debug, Default)]
pub(crate) struct Updates(Mutex<HashMap<PluginId, Look>>);

impl Updates {
    fn is_due(&self, id: &PluginId) -> bool {
        let looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        looks.get(id).is_none_or(|look| look.again_at <= now())
    }

    fn note(&self, id: &PluginId, found: Option<String>) {
        let mut looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let look = looks.entry(id.clone()).or_default();
        look.again_at = now() + LOOK_EVERY;
        look.latest = found;
    }

    fn missed(&self, id: &PluginId) {
        let mut looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        looks.entry(id.clone()).or_default().again_at = now() + RETRY_AFTER;
    }

    /// The version that can replace this one.
    pub fn newer_than(&self, id: &PluginId, version: &str) -> Option<String> {
        let looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let latest = looks.get(id)?.latest.as_deref()?;
        is_newer(latest, version).then(|| latest.to_owned())
    }

    pub fn forget(&self, id: &PluginId) {
        let mut looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        looks.remove(id);
    }
}

impl Portal {
    /// Asks once a day for the version of the latest release of every plugin. Nothing is
    /// downloaded and nothing is installed. Call it every minute or so.
    pub async fn watch_updates(&self) {
        for record in self.plugins.all() {
            let id = &record.manifest.id;
            let Some(source) = record.source.as_deref().filter(|_| self.updates.is_due(id)) else {
                continue;
            };
            match self.parts.packages.latest(source).await {
                Ok(latest) => self.updates.note(id, Some(latest)),
                Err(error) => {
                    tracing::warn!(plugin = %id, %error, "nobody knows whether there is an update");
                    self.updates.missed(id);
                }
            }
            if self.plugins.get(&to_key(id)).is_none() {
                self.updates.forget(id);
            }
        }
    }

    /// Gets the newer version of an installed plugin, when there is one.
    pub async fn look_for_update(&self, id: &PluginId) -> Outcome<Option<Unpacked>> {
        let record = self.record(id)?;
        let found = self.newest(&record).await?;
        let version = &found.manifest.version;
        self.updates.note(id, Some(version.clone()));
        Ok((*version != record.manifest.version).then_some(found))
    }
}

/// Compares versions such as `1.10.0` and `1.9.0-beta`. What is not a version is never newer.
fn is_newer(latest: &str, current: &str) -> bool {
    let read = |version: &str| {
        let version = version.split('+').next().unwrap_or_default();
        let (numbers, early) = version.split_once('-').unwrap_or((version, ""));
        let numbers: Option<Vec<u64>> = numbers.split('.').map(|part| part.parse().ok()).collect();
        numbers.map(|numbers| (numbers, early.is_empty()))
    };
    matches!((read(latest), read(current)), (Some(latest), Some(current)) if latest > current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::bench;
    use crate::{Choices, PluginView};

    #[test]
    fn versions_are_compared_by_their_numbers() {
        for (latest, current) in [("1.10.0", "1.9.9"), ("2", "1"), ("1.0.0", "1.0.0-beta")] {
            assert!(is_newer(latest, current), "{latest} {current}");
            assert!(!is_newer(current, latest), "{current} {latest}");
        }
        for same in ["1.0.0", "nightly"] {
            assert!(!is_newer(same, "1.0.0"), "{same}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_version_is_noticed_until_it_is_installed() {
        let bench = bench().await;
        let portal = &bench.portal;
        let found = portal.inspect("lamps@1").await.expect("found");
        let mut installed = portal.arrival_of(found, Choices::default()).await;
        let work = installed.as_mut().expect("arrival");
        work.next.source = Some("lamps@1".to_owned());
        portal.save(work.next.clone()).await.expect("save");
        let update = || {
            let all: Vec<PluginView> = portal.plugins();
            all[0].update.clone()
        };
        assert_eq!(update(), None);
        *bench.shop.latest.lock().expect("latest") = Some("2".to_owned());
        portal.watch_updates().await;
        assert_eq!(update().as_deref(), Some("2"));
        *bench.shop.latest.lock().expect("latest") = None;
        portal.watch_updates().await;
        assert_eq!(update().as_deref(), Some("2"), "once a day is enough");
        let id = PluginId::parse("lamps").expect("id");
        let mut record = (*portal.record(&id).expect("record")).clone();
        record.manifest = crate::testing::manifest("lamps", "2");
        portal.save(record).await.expect("save");
        assert_eq!(update(), None);
    }
}
