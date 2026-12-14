use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

use open_home_documents::Documents;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;

use crate::{Outcome, invalid, stored};

/// One collection of the portal, kept in memory. Reading never waits for the database.
pub(crate) struct Shelf<T> {
    documents: Arc<dyn Documents>,
    collection: &'static str,
    kept: RwLock<BTreeMap<String, Arc<T>>>,
    writing: Mutex<()>,
}

impl<T: Serialize + DeserializeOwned> Shelf<T> {
    pub async fn open(documents: Arc<dyn Documents>, collection: &'static str) -> Outcome<Self> {
        let shelf = Self {
            documents,
            collection,
            kept: RwLock::default(),
            writing: Mutex::default(),
        };
        shelf.reload().await?;
        Ok(shelf)
    }

    pub async fn reload(&self) -> Outcome<()> {
        let _turn = self.writing.lock().await;
        let kept = self
            .documents
            .list(self.collection, "")
            .await
            .map_err(stored)?
            .into_iter()
            .map(|document| {
                serde_json::from_value(document.value)
                    .map(|value| (document.key, Arc::new(value)))
                    .map_err(|error| invalid(error.to_string()))
            })
            .collect::<Outcome<_>>()?;
        *self.kept.write().unwrap_or_else(PoisonError::into_inner) = kept;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<Arc<T>> {
        self.read(|kept| kept.get(key).cloned())
    }

    pub fn all(&self) -> Vec<Arc<T>> {
        self.read(|kept| kept.values().cloned().collect())
    }

    pub fn keys_where(&self, wanted: impl Fn(&T) -> bool) -> Vec<String> {
        self.read(|kept| {
            kept.iter()
                .filter(|(_, value)| wanted(value))
                .map(|(key, _)| key.clone())
                .collect()
        })
    }

    pub async fn put(&self, key: &str, value: T) -> Outcome<()> {
        let _turn = self.writing.lock().await;
        let written = serde_json::to_value(&value).map_err(|error| invalid(error.to_string()))?;
        let done = self.documents.put(self.collection, key, written).await;
        done.map_err(stored)?;
        self.change(|kept| {
            kept.insert(key.to_owned(), Arc::new(value));
        });
        Ok(())
    }

    pub async fn remove(&self, key: &str) -> Outcome<()> {
        let _turn = self.writing.lock().await;
        let done = self.documents.delete(self.collection, key).await;
        done.map_err(stored)?;
        self.change(|kept| {
            kept.remove(key);
        });
        Ok(())
    }

    fn read<R>(&self, look: impl FnOnce(&BTreeMap<String, Arc<T>>) -> R) -> R {
        look(&self.kept.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn change(&self, change: impl FnOnce(&mut BTreeMap<String, Arc<T>>)) {
        change(&mut self.kept.write().unwrap_or_else(PoisonError::into_inner));
    }
}
