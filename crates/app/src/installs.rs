use open_home_protocol::{Failure, FailureCode, PluginId};
use serde::{Deserialize, Serialize};

use crate::plugins::to_key;
use crate::portal::MODEL;
use crate::ports::{Offer, Unpacked};
use crate::{Choices, Health, Outcome, PluginRecord, Portal, invalid, now, stored};

use std::sync::atomic::Ordering;

const FIRST_USER: u32 = 20_000;
const SEEK_AGAIN_AFTER: i64 = 10 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Placing,
    Trying,
    Returning,
    Leaving,
}

/// A change of an installed plugin that has begun. It is written down before anything happens, and
/// every step can be done again, so a restart at any moment ends with one whole version in place.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Unfinished {
    ticket: String,
    pub next: PluginRecord,
    before: Option<PluginRecord>,
    step: Step,
}

impl Unfinished {
    /// Whether this is a plugin that was not there before.
    pub fn is_arrival(&self) -> bool {
        self.before.is_none() && self.step != Step::Leaving
    }
}

impl Portal {
    /// The plugins of the catalog.
    pub async fn offers(&self) -> Vec<Offer> {
        self.parts.catalog.offers().await
    }

    /// Gets a package and shows what is in it. Nothing is installed yet.
    pub async fn inspect(&self, source: &str) -> Outcome<Unpacked> {
        let found = self.fitting(self.parts.packages.fetch(source).await?)?;
        let offers = self.offers().await;
        let offer = offers
            .iter()
            .find(|offer| found.source.as_deref() == Some(&offer.source));
        match offer {
            Some(offer) if offer.id != found.manifest.id => Err(invalid(format!(
                "the catalog knows this repository as `{}`, and it holds `{}`",
                offer.id, found.manifest.id
            ))),
            _ => Ok(found),
        }
    }

    pub async fn inspect_file(&self, bytes: Vec<u8>) -> Outcome<Unpacked> {
        self.fitting(self.parts.packages.unpack(bytes).await?)
    }

    /// Refuses a package that this portal cannot run, or that takes the place of somebody else's.
    fn fitting(&self, found: Unpacked) -> Outcome<Unpacked> {
        let manifest = &found.manifest;
        if !manifest.runs_on(MODEL.version) {
            return Err(invalid(format!(
                "{} {} needs Open Home {}, and this is {}",
                manifest.name,
                manifest.version,
                manifest.open_home.as_deref().unwrap_or_default(),
                MODEL.version
            )));
        }
        let installed = self.plugins.get(&to_key(&manifest.id));
        let known = installed.as_ref().and_then(|record| record.source.as_ref());
        match (known, &found.source) {
            (Some(known), Some(source)) if known != source => Err(invalid(format!(
                "`{}` is installed from {known}. Remove it before you take it from elsewhere",
                manifest.id
            ))),
            _ => Ok(found),
        }
    }

    pub(crate) async fn newest(&self, record: &PluginRecord) -> Outcome<Unpacked> {
        let source = record
            .source
            .as_deref()
            .ok_or_else(|| invalid("this plugin came from a file. Choose a newer file"))?;
        let found = self.inspect(source).await?;
        if found.manifest.id == record.manifest.id {
            Ok(found)
        } else {
            Err(invalid(format!(
                "the repository now holds `{}`",
                found.manifest.id
            )))
        }
    }

    /// The plugin in a package that was inspected.
    pub fn waiting(&self, ticket: &str) -> Outcome<PluginId> {
        let unpacked = self.parts.packages.unpacked(ticket)?;
        Ok(unpacked.manifest.id)
    }

    /// Installs what was inspected, or replaces the version that is there. A version that does not
    /// run is taken away again.
    pub async fn install(&self, ticket: &str, choices: Choices) -> Outcome<PluginId> {
        let _turn = self.working.lock().await;
        let unpacked = self.fitting(self.parts.packages.unpacked(ticket)?)?;
        let id = unpacked.manifest.id.clone();
        if let Some(work) = self.unfinished.get(&to_key(&id)) {
            self.carry_on(Unfinished::clone(&work)).await?;
        }
        let work = match self.plugins.get(&to_key(&id)) {
            Some(record) => self.update_to(&record, unpacked).await?,
            None => self.arrival_of(unpacked, choices).await?,
        };
        self.begin(work).await?;
        Ok(id)
    }

    pub(crate) async fn arrival_of(
        &self,
        unpacked: Unpacked,
        choices: Choices,
    ) -> Outcome<Unfinished> {
        self.check(&choices).await?;
        let mut taken: Vec<_> = self.plugins.all().iter().map(|one| one.user).collect();
        taken.extend(self.unfinished.all().iter().map(|work| work.next.user));
        let user = (FIRST_USER..)
            .find(|user| !taken.contains(user))
            .ok_or_else(|| invalid("the limit of plugins is reached"))?;
        Ok(Unfinished {
            ticket: unpacked.ticket,
            next: PluginRecord {
                manifest: unpacked.manifest,
                source: unpacked.source,
                user,
                database: choices.database,
                backup_place: choices.backup_place,
                backup_every: choices.backup_every,
                backups_kept: choices.backups_kept,
                last_backup: None,
                enabled: true,
            },
            before: None,
            step: Step::Placing,
        })
    }

    /// A package from a file leaves the repository behind, so a release never replaces it.
    async fn update_to(&self, record: &PluginRecord, unpacked: Unpacked) -> Outcome<Unfinished> {
        self.save_backup(record).await?;
        let before = PluginRecord::clone(&*self.record(&record.manifest.id)?);
        Ok(Unfinished {
            ticket: unpacked.ticket,
            next: PluginRecord {
                manifest: unpacked.manifest,
                source: unpacked.source,
                enabled: true,
                ..before.clone()
            },
            before: Some(before),
            step: Step::Placing,
        })
    }

    /// Removes a plugin and its data. A last backup stays, unless that is what does not work.
    pub async fn uninstall(&self, id: &PluginId, without_backup: bool) -> Outcome<()> {
        let _turn = self.working.lock().await;
        let record = self.record(id)?;
        if !without_backup {
            self.save_backup(&record).await?;
        }
        self.begin(Unfinished {
            ticket: String::new(),
            next: PluginRecord::clone(&record),
            before: None,
            step: Step::Leaving,
        })
        .await
    }

    async fn begin(&self, work: Unfinished) -> Outcome<()> {
        self.note(&work).await?;
        self.carry_on(work).await
    }

    async fn note(&self, work: &Unfinished) -> Outcome<()> {
        let key = to_key(&work.next.manifest.id);
        self.unfinished.put(&key, work.clone()).await
    }

    /// Goes on from the step that was written down last.
    async fn carry_on(&self, mut work: Unfinished) -> Outcome<()> {
        let id = work.next.manifest.id.clone();
        if work.step == Step::Placing {
            if let Err(failure) = self.place(&work).await {
                self.unfinished.remove(&to_key(&id)).await?;
                if let Some(before) = work.before.filter(|before| before.enabled) {
                    self.launch(&before).await?;
                }
                return Err(failure);
            }
            work.step = Step::Trying;
            self.note(&work).await?;
        }
        let mut reason = None;
        if work.step == Step::Trying {
            self.launch(&work.next).await?;
            match self.supervisor.ready(&id).await {
                Ok(()) => {
                    self.save(work.next.clone()).await?;
                    return self.close(&work).await;
                }
                Err(failure) if self.resting.load(Ordering::Relaxed) => return Err(failure),
                Err(failure) => reason = Some(failure.message),
            }
            work.step = Step::Returning;
            self.note(&work).await?;
        }
        let Some(before) = &work.before else {
            self.leave(&work.next).await?;
            return match work.step {
                Step::Leaving => Ok(()),
                _ => Err(Failure::failed(format!(
                    "{} does not run here, so it was taken away again: {}",
                    work.next.manifest.name,
                    reason.unwrap_or_default()
                ))),
            };
        };
        self.supervisor.stop(&id).await;
        self.parts.packages.go_back(&id).await?;
        let database = self.database(&before.database).await?;
        let kept = database.of(&aside(&id)).all().await.map_err(stored)?;
        database.replace(id.as_str(), kept).await?;
        if before.enabled {
            self.launch(before).await?;
        }
        self.close(&work).await?;
        Err(Failure::failed(format!(
            "version {} did not start, so version {} is back: {}",
            work.next.manifest.version,
            before.manifest.version,
            reason.unwrap_or_default()
        )))
    }

    /// Puts the package in place, with a copy of the data as it was.
    async fn place(&self, work: &Unfinished) -> Outcome<()> {
        let manifest = &work.next.manifest;
        let packages = &self.parts.packages;
        if packages.unpacked(&work.ticket).is_err() {
            return match packages.installed(&manifest.id) {
                Some(installed) if installed == *manifest => Ok(()),
                _ => Err(Failure::new(
                    FailureCode::NotFound,
                    "choose the package again",
                )),
            };
        }
        self.supervisor.stop(&manifest.id).await;
        if let Some(before) = &work.before {
            let database = self.database(&before.database).await?;
            let documents = database.of(manifest.id.as_str()).all().await;
            database
                .replace(&aside(&manifest.id), documents.map_err(stored)?)
                .await?;
        }
        packages
            .install(&work.ticket, work.next.user)
            .await
            .map(drop)
    }

    async fn close(&self, work: &Unfinished) -> Outcome<()> {
        let id = &work.next.manifest.id;
        self.unfinished.remove(&to_key(id)).await?;
        if work.before.is_some() {
            let database = self.database(&work.next.database).await?;
            if let Err(error) = database.replace(&aside(id), Vec::new()).await {
                tracing::warn!(plugin = %id, %error, "a copy of the data was not removed");
            }
        }
        Ok(())
    }

    async fn leave(&self, record: &PluginRecord) -> Outcome<()> {
        let id = &record.manifest.id;
        self.supervisor.stop(id).await;
        let database = self.database(&record.database).await?;
        database.replace(id.as_str(), Vec::new()).await?;
        self.parts.packages.remove(id).await?;
        self.plugins.remove(&to_key(id)).await?;
        self.hub.forget(id);
        self.supervisor.forget(id);
        self.meter.forget(id);
        self.updates.forget(id);
        self.unfinished.remove(&to_key(id)).await
    }

    /// Brings every plugin to where it should be: starts what is switched on, ends what a restart
    /// cut off, and gets a package again that is gone. Call it at the start and every minute or so.
    pub async fn tend(&self) {
        let _turn = self.working.lock().await;
        if self.resting.load(Ordering::Relaxed) {
            return;
        }
        for record in self.plugins.all() {
            let id = &record.manifest.id;
            let is_idle = self.supervisor.health(id) == Health::Stopped;
            let is_settled = self.unfinished.get(&to_key(id)).is_none();
            if record.enabled
                && is_settled
                && is_idle
                && let Err(error) = self.launch(&record).await
            {
                tracing::error!(plugin = %id, %error, "a plugin was not started");
            }
        }
        for work in self.unfinished.all() {
            let id = &work.next.manifest.id;
            tracing::info!(plugin = %id, "going on with what a restart cut off");
            if let Err(error) = self.carry_on(Unfinished::clone(&work)).await {
                tracing::error!(plugin = %id, %error, "a change of a plugin did not work");
            }
        }
        for record in self.plugins.all() {
            let is_gone = self.parts.packages.installed(&record.manifest.id).is_none();
            if record.enabled
                && is_gone
                && let Err(error) = self.get_again(&record).await
            {
                tracing::error!(plugin = %record.manifest.id, %error, "its package is gone");
            }
        }
    }

    async fn get_again(&self, record: &PluginRecord) -> Outcome<()> {
        let id = &record.manifest.id;
        let mut sought = self.sought.lock().await;
        if record.source.is_none()
            || sought
                .get(id)
                .is_some_and(|at| at + SEEK_AGAIN_AFTER > now())
        {
            return Ok(());
        }
        sought.insert(id.clone(), now());
        let found = self.newest(record).await?;
        let next = PluginRecord {
            manifest: found.manifest,
            ..record.clone()
        };
        let packages = &self.parts.packages;
        packages.install(&found.ticket, record.user).await?;
        self.save(next.clone()).await?;
        self.launch(&next).await
    }
}

/// The room for the data of a plugin while a new version of it is tried.
fn aside(id: &PluginId) -> String {
    format!("@before-{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Bench, bench, manifest};
    use serde_json::json;

    /// A home that went down while the change of `lamps` stood at this step.
    async fn cut_off(bench: Bench, version: &str, step: Step, placed: bool) -> Bench {
        let portal = &bench.portal;
        let next = manifest("lamps", version);
        let before = portal.plugins.get("lamps").map(|one| (*one).clone());
        let unpacked = Unpacked {
            ticket: format!("lamps@{version}"),
            manifest: next.clone(),
            source: None,
        };
        let work = match &before {
            Some(record) => portal.update_to(record, unpacked).await,
            None => portal.arrival_of(unpacked, Choices::default()).await,
        };
        let work = Unfinished {
            step,
            ..work.expect("work")
        };
        if placed {
            portal.place(&work).await.expect("place");
        }
        portal.note(&work).await.expect("note");
        bench.restarted().await
    }

    fn version(bench: &Bench) -> Option<String> {
        let shown = bench.portal.plugins();
        assert!(shown.len() <= 1);
        shown
            .first()
            .map(|view| view.record.manifest.version.clone())
    }

    async fn is_settled(bench: &Bench, wanted: Option<&str>) {
        bench.portal.tend().await;
        assert!(bench.portal.unfinished.all().is_empty());
        assert_eq!(version(bench).as_deref(), wanted);
        if wanted.is_some() {
            let id = PluginId::parse("lamps").expect("id");
            bench.portal.supervisor.ready(&id).await.expect("running");
            let installed = bench.shop.installed.lock().expect("installed");
            let there = installed[&id].last().map(|one| one.version.clone());
            assert_eq!(there.as_deref(), wanted, "the record names what is there");
        }
        let rooms = bench.engine.at("own");
        use crate::ports::Places;
        let left = rooms.of("@before-lamps").all().await.expect("documents");
        assert!(left.is_empty(), "no copy stays behind");
    }

    #[tokio::test(start_paused = true)]
    async fn an_install_goes_on_after_a_restart() {
        for (step, placed) in [
            (Step::Placing, false),
            (Step::Placing, true),
            (Step::Trying, true),
        ] {
            let bench = cut_off(bench().await, "1", step, placed).await;
            assert_eq!(version(&bench).as_deref(), Some("1"), "it is seen at once");
            is_settled(&bench, Some("1")).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_update_goes_on_after_a_restart() {
        for (step, placed) in [(Step::Placing, false), (Step::Trying, true)] {
            let old = bench().await;
            old.install("lamps@1").await;
            let bench = cut_off(old, "2", step, placed).await;
            is_settled(&bench, Some("2")).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_bad_update_is_undone_even_when_a_restart_comes_between() {
        for step in [Step::Trying, Step::Returning] {
            let old = bench().await;
            let id = old.install("lamps@1").await;
            use crate::ports::Places;
            let own = old.engine.at("own").of(id.as_str());
            own.put("lamps", "on", json!(true)).await.expect("put");
            let bench = cut_off(old, "bad", step, true).await;
            is_settled(&bench, Some("1")).await;
            let own = bench.engine.at("own").of(id.as_str());
            assert_eq!(own.get("lamps", "on").await, Ok(Some(json!(true))));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_package_from_a_file_keeps_what_was_chosen_and_stored() {
        use crate::ports::Places;
        let bench = bench().await;
        let id = bench.install("lamps@1").await;
        let mut record = PluginRecord::clone(&bench.portal.record(&id).expect("record"));
        record.source = Some("https://one".to_owned());
        record.backups_kept = 3;
        bench.portal.save(record).await.expect("save");
        let own = bench.engine.at("own").of(id.as_str());
        own.put("lamps", "on", json!(true)).await.expect("put");

        for version in ["2", "2", "1"] {
            bench.install(&format!("lamps@{version}")).await;
            let record = bench.portal.record(&id).expect("record");
            assert_eq!(record.manifest.version, version);
            assert_eq!((record.source.as_deref(), record.backups_kept), (None, 3));
            assert_eq!(own.get("lamps", "on").await, Ok(Some(json!(true))));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_removal_goes_on_after_a_restart() {
        let old = bench().await;
        let id = old.install("lamps@1").await;
        let work = Unfinished {
            ticket: String::new(),
            next: PluginRecord::clone(&old.portal.record(&id).expect("record")),
            before: None,
            step: Step::Leaving,
        };
        old.portal.note(&work).await.expect("note");
        is_settled(&old.restarted().await, None).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_plugin_that_does_not_run_is_not_left_behind() {
        let bench = bench().await;
        let failed = bench.portal.install("lamps@bad", Choices::default()).await;
        let message = failed.expect_err("refused").message;
        assert!(message.contains("taken away again"), "{message}");
        is_settled(&bench, None).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_package_that_is_gone_is_fetched_again() {
        let bench = bench().await;
        let found = bench.portal.inspect("lamps@1").await.expect("found");
        let id = bench.install(&found.ticket).await;
        let mut record = PluginRecord::clone(&bench.portal.record(&id).expect("record"));
        record.source = Some("lamps@1".to_owned());
        bench.portal.save(record).await.expect("save");
        bench.shop.installed.lock().expect("installed").clear();
        is_settled(&bench.restarted().await, Some("1")).await;
    }

    #[tokio::test]
    async fn only_what_fits_is_offered_for_install() {
        let bench = bench().await;
        let portal = &bench.portal;
        let unpacked = |change: fn(&mut Unpacked)| {
            let mut unpacked = Unpacked {
                ticket: "lamps@1".to_owned(),
                manifest: manifest("lamps", "1"),
                source: Some("https://one".to_owned()),
            };
            change(&mut unpacked);
            portal.fitting(unpacked)
        };
        assert!(unpacked(|_| {}).is_ok());
        let newer = unpacked(|one| one.manifest.open_home = Some("99.0.0".to_owned()));
        assert!(newer.expect_err("refused").message.contains("99.0.0"));

        let id = bench.install("lamps@1").await;
        let mut record = PluginRecord::clone(&portal.record(&id).expect("record"));
        record.source = Some("https://other".to_owned());
        portal.save(record).await.expect("save");
        let taken = unpacked(|_| {}).expect_err("refused").message;
        assert!(taken.contains("https://other"), "{taken}");

        let offer = Offer {
            id: PluginId::parse("robots").expect("id"),
            name: "Robots".to_owned(),
            description: String::new(),
            source: "echo@1".to_owned(),
        };
        bench.shop.offers.lock().expect("offers").push(offer);
        let other = portal.inspect("echo@1").await.expect_err("refused");
        assert!(other.message.contains("`robots`"), "{other}");
    }
}
