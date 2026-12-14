use std::time::{Duration, Instant};

use async_trait::async_trait;
use open_home_app::{Catalog, Offer, Outcome};
use open_home_protocol::Failure;
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Mutex;

const ADDRESS: &str = "https://raw.githubusercontent.com/ossa-org/open-home/main/catalog.json";
const SHIPPED: &str = include_str!("../../../catalog.json");
const FRESH_FOR: Duration = Duration::from_secs(60 * 60);
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(5);
const MOST_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
struct List {
    plugins: Vec<Value>,
}

struct Known {
    offers: Vec<Offer>,
    until: Instant,
}

/// Reads the catalog from a JSON file on the web. Without a network it is the list that came
/// with this version, or the last one that was read.
#[allow(missing_debug_implementations)]
pub struct JsonCatalog {
    client: Client,
    address: String,
    known: Mutex<Known>,
}

impl JsonCatalog {
    /// Another `address` replaces the list of Open Home as a whole.
    pub fn new(address: Option<String>, plain: bool) -> Outcome<Self> {
        let client = Client::builder()
            .user_agent("open-home")
            .https_only(!plain)
            .timeout(PATIENCE)
            .build()
            .map_err(Failure::failed)?;
        let offers = match address {
            None => read(SHIPPED).unwrap_or_default(),
            Some(_) => Vec::new(),
        };
        Ok(Self {
            client,
            address: address.unwrap_or_else(|| ADDRESS.to_owned()),
            known: Mutex::new(Known {
                offers,
                until: Instant::now(),
            }),
        })
    }

    async fn get(&self) -> Option<Vec<Offer>> {
        let answer = self.client.get(&self.address).send().await.ok()?;
        let mut answer = answer.error_for_status().ok()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = answer.chunk().await.ok()? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MOST_BYTES {
                return None;
            }
        }
        read(std::str::from_utf8(&bytes).ok()?)
    }
}

#[async_trait]
impl Catalog for JsonCatalog {
    async fn offers(&self) -> Vec<Offer> {
        let mut known = self.known.lock().await;
        if known.until <= Instant::now() {
            let fresh = self.get().await;
            known.until = Instant::now();
            if let Some(offers) = fresh {
                known.offers = offers;
                known.until += FRESH_FOR;
            } else {
                tracing::warn!("the catalog cannot be read, so the last list stays");
                known.until += ASK_AGAIN_AFTER;
            }
        }
        known.offers.clone()
    }
}

/// An entry that this version does not understand is left out, and the others stay.
fn read(text: &str) -> Option<Vec<Offer>> {
    let list: List = serde_json::from_str(text).ok()?;
    let offers = list.plugins.into_iter();
    Some(
        offers
            .filter_map(|offer| serde_json::from_value(offer).ok())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::routing::get;

    use super::*;

    #[test]
    fn every_entry_of_the_shipped_list_can_be_read() {
        let list: List = serde_json::from_str(SHIPPED).expect("list");
        let offers = read(SHIPPED).expect("offers");
        assert_eq!(offers.len(), list.plugins.len());
        let mut sources: Vec<_> = offers.iter().map(|offer| &offer.source).collect();
        sources.sort();
        sources.dedup();
        assert_eq!(sources.len(), offers.len(), "a repository is listed once");
    }

    #[test]
    fn a_strange_entry_does_not_hide_the_others() {
        let text = r#"{ "plugins": [{ "id": "../x" }, { "id": "lamps", "name": "Lamps",
            "description": "", "source": "https://github.com/me/lamps", "later": 1 }] }"#;
        assert_eq!(read(text).expect("offers").len(), 1);
    }

    #[tokio::test]
    async fn without_a_network_the_shipped_list_stays() {
        let mut catalog = JsonCatalog::new(None, true).expect("catalog");
        catalog.address = "http://127.0.0.1:1/catalog.json".to_owned();
        assert_eq!(catalog.offers().await, read(SHIPPED).expect("offers"));
    }

    #[tokio::test]
    async fn another_address_replaces_the_list() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = format!(
            "http://{}/list.json",
            listener.local_addr().expect("address")
        );
        let router = Router::new().route("/list.json", get(async || r#"{ "plugins": [] }"#));
        tokio::spawn(async move { axum::serve(listener, router).await });
        let catalog = JsonCatalog::new(Some(address), true).expect("catalog");
        assert!(catalog.offers().await.is_empty());
    }
}
