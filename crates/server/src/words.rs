//! What the texts of plugins are called in a language, for clients that cannot read whole files.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use futures_util::future::join_all;
use open_home_app::{Health, Principal, Seat};
use open_home_protocol::{Failure, FailureCode, PluginId};
use serde::Deserialize;

use crate::Server;
use crate::answer::Answer;
use crate::guard::Anyone;
use crate::view::{caller, pass, target};

const PERSON_BODY_BYTES: usize = 64 * 1024;
const DEVICE_BODY_BYTES: usize = 4 * 1024;
const FILE_BYTES: usize = 1024 * 1024;
const PLUGIN_WAITS: Duration = Duration::from_secs(5);
const KEPT_BYTES: usize = 8 * 1024 * 1024;
const SILENCE_LASTS: Duration = Duration::from_secs(30);
const CELLS: usize = 1024;
const PER_PAIR_BYTES: usize = 100;

type Texts = Arc<HashMap<String, String>>;
type Key = (PluginId, String);

/// What one read of a file gave, and for which start of the plugin.
struct Found {
    run: u64,
    at: Instant,
    texts: Option<Texts>,
}

type Cell = Arc<tokio::sync::Mutex<Option<Found>>>;

#[derive(Default)]
struct Books {
    cells: HashMap<Key, Cell>,
    sizes: HashMap<Key, usize>,
}

/// The translations read from plugins, one file for each plugin and language. A file is read once
/// at a time, kept while the plugin runs on from the same start, and 8 MB at most are kept in all.
/// A read that failed is not tried again for 30 seconds.
#[derive(Default)]
pub struct Words(Mutex<Books>);

impl Words {
    fn cell(&self, key: &Key) -> Cell {
        let mut books = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if books.cells.len() >= CELLS && !books.cells.contains_key(key) {
            books.cells.retain(|_, cell| Arc::strong_count(cell) > 1);
            let Books { cells, sizes } = &mut *books;
            sizes.retain(|key, _| cells.contains_key(key));
        }
        books.cells.entry(key.clone()).or_default().clone()
    }

    /// Notes what a file takes. Others are let go until all fit. False when it fits alone never.
    fn weigh(&self, key: &Key, bytes: usize) -> bool {
        let mut books = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if bytes > KEPT_BYTES {
            return false;
        }
        books.sizes.insert(key.clone(), bytes);
        while books.sizes.values().sum::<usize>() > KEPT_BYTES {
            let Some(other) = books.sizes.keys().find(|other| *other != key).cloned() else {
                break;
            };
            books.sizes.remove(&other);
            books.cells.remove(&other);
        }
        true
    }

    #[cfg(test)]
    fn kept(&self) -> usize {
        let books = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        books.sizes.values().sum()
    }
}

/// The memory that a map of texts takes, about.
fn weight(texts: &HashMap<String, String>) -> usize {
    let all = texts
        .iter()
        .map(|(english, text)| english.len() + text.len());
    all.map(|bytes| bytes + PER_PAIR_BYTES).sum()
}

pub fn routes() -> Router<Server> {
    let most = DefaultBodyLimit::max(PERSON_BODY_BYTES);
    Router::new().route("/api/words", post(words).layer(most))
}

#[derive(Deserialize)]
struct Asked {
    language: String,
    words: BTreeMap<String, Vec<String>>,
}

/// A language as a plain tag: two or three small letters, and so nothing that steers a path.
fn plain(tag: &str) -> bool {
    (2..=3).contains(&tag.len()) && tag.bytes().all(|byte| byte.is_ascii_lowercase())
}

async fn words(State(server): State<Server>, Anyone(who, seat): Anyone, body: Bytes) -> Response {
    if matches!(seat, Seat::Device(_)) && body.len() > DEVICE_BODY_BYTES {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    match translate(&server, &who, &body).await {
        Ok(found) => Json(found).into_response(),
        Err(problem) => problem.into_response(),
    }
}

async fn translate(
    server: &Server,
    who: &Principal,
    body: &[u8],
) -> Answer<BTreeMap<String, BTreeMap<String, String>>> {
    let asked: Asked = serde_json::from_slice(body)
        .map_err(|_| Failure::new(FailureCode::Invalid, "this is not a request for words"))?;
    if !plain(&asked.language) {
        return Err(Failure::new(FailureCode::Invalid, "this is not a language").into());
    }
    let mut found = BTreeMap::new();
    if asked.language == "en" {
        return Ok(found);
    }
    let language = asked.language.as_str();
    let reads = asked.words.iter().filter_map(|(name, texts)| {
        let plugin = PluginId::parse(name).ok()?;
        let caller = caller(server, who, &plugin).ok()?;
        Some(async move {
            let known = read(server, &plugin, &caller, language).await;
            let known = known.unwrap_or_default();
            let said: BTreeMap<_, _> = texts
                .iter()
                .filter_map(|text| Some((text.clone(), known.get(text)?.clone())))
                .collect();
            (name.clone(), said)
        })
    });
    for (name, said) in join_all(reads).await {
        if !said.is_empty() {
            found.insert(name, said);
        }
    }
    Ok(found)
}

/// The translations of a plugin, from memory or from its view. A plugin that is off or gone, that
/// does not answer in time or whose file is not what it should be has none.
async fn read(
    server: &Server,
    plugin: &PluginId,
    caller: &open_home_protocol::Caller,
    language: &str,
) -> Option<Texts> {
    let deadline = tokio::time::Instant::now() + PLUGIN_WAITS;
    ask_for(server, plugin, caller, language, deadline).await
}

/// Waits for the turn of a file and reads it, both before the same deadline.
async fn ask_for(
    server: &Server,
    plugin: &PluginId,
    caller: &open_home_protocol::Caller,
    language: &str,
    deadline: tokio::time::Instant,
) -> Option<Texts> {
    server.portal.run_of(plugin)?;
    let key = (plugin.clone(), language.to_owned());
    let cell = server.words.cell(&key);
    let mut found = tokio::time::timeout_at(deadline, cell.lock()).await.ok()?;
    let run = server.portal.run_of(plugin)?;
    if let Some(known) = found.as_ref().filter(|known| known.run == run) {
        let fresh = known.texts.is_some() || known.at.elapsed() < SILENCE_LASTS;
        if fresh {
            return known.texts.clone();
        }
    }
    let read = tokio::time::timeout_at(deadline, file(server, plugin, caller, language));
    let texts = read.await.ok().flatten().map(Arc::new);
    let bytes = texts.as_ref().map_or(0, |texts| weight(texts));
    let texts = texts.filter(|_| server.words.weigh(&key, bytes));
    let health = server.portal.plugin(plugin).map(|view| view.health);
    if texts.is_some() || health.is_ok_and(|health| is_up(&health)) {
        *found = Some(Found {
            run,
            at: Instant::now(),
            texts: texts.clone(),
        });
    }
    texts
}

/// A plugin that is up, also when it is unwell, can be believed when it does not answer. One that
/// is not up yet or any more may answer in a moment, so its silence is not kept.
fn is_up(health: &Health) -> bool {
    matches!(health, Health::Running | Health::Degraded(_))
}

async fn file(
    server: &Server,
    plugin: &PluginId,
    caller: &open_home_protocol::Caller,
    language: &str,
) -> Option<HashMap<String, String>> {
    let uri = target(&format!("languages/{language}.json"), None).ok()?;
    let request = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .body(Body::empty())
        .ok()?;
    let answer = pass(server, plugin, caller, request).await.ok()?;
    if !answer.status().is_success() {
        return None;
    }
    let bytes = to_bytes(answer.into_body(), FILE_BYTES).await.ok()?;
    let all: HashMap<String, serde_json::Value> = serde_json::from_slice(&bytes).ok()?;
    Some(
        all.into_iter()
            .filter_map(|(english, text)| Some((english, text.as_str()?.to_owned())))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_the_words_in_memory_take_8_megabytes_at_most() {
        let words = Words::default();
        let plugin = |name: &str| PluginId::parse(name).expect("id");
        let keys: Vec<Key> = (0..5)
            .map(|at| (plugin(&format!("p{at}")), "pl".to_owned()))
            .collect();
        for key in &keys {
            words.cell(key);
            assert!(words.weigh(key, 3 * 1024 * 1024));
            assert!(words.kept() <= KEPT_BYTES);
        }
        assert_eq!(words.kept(), 2 * 3 * 1024 * 1024);
        assert!(
            !words.weigh(&keys[0], KEPT_BYTES + 1),
            "one alone is too much"
        );
        let texts = HashMap::from([("ab".to_owned(), "cd".to_owned())]);
        assert_eq!(weight(&texts), 4 + PER_PAIR_BYTES);
    }

    #[test]
    fn silence_is_kept_only_of_a_plugin_that_is_up() {
        let said = |text: &str| text.to_owned();
        assert!(is_up(&Health::Running));
        assert!(is_up(&Health::Degraded(said("no answer"))));
        assert!(!is_up(&Health::Starting));
        assert!(!is_up(&Health::Failing(said("ended"))));
        assert!(!is_up(&Health::Stopped));
    }

    #[test]
    fn only_a_plain_tag_is_a_language() {
        for right in ["pl", "de", "fil"] {
            assert!(plain(right), "{right}");
        }
        for wrong in [
            "", "p", "pl-PL", "PL", "../x", "a/b", "..", "pl\n", "abcd", "ł",
        ] {
            assert!(!plain(wrong), "{wrong}");
        }
    }
}
