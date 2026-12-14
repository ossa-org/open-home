use std::sync::Arc;

use open_home_documents::{Change, Document, Documents};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

const COLLECTION: &str = "audit";
const KEPT: usize = 2000;
const TIDY_AFTER: usize = 200;
const QUEUE: usize = 1024;

/// One thing somebody did, or was not allowed to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub at: String,
    pub by: String,
    pub what: String,
    pub on: String,
    pub outcome: String,
}

/// Remembers who did what. Writing never holds up the one who acts.
#[derive(Clone)]
pub struct Audit {
    documents: Arc<dyn Documents>,
    queue: mpsc::Sender<AuditEntry>,
}

impl std::fmt::Debug for Audit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Audit").finish_non_exhaustive()
    }
}

impl Audit {
    pub(crate) fn start(documents: Arc<dyn Documents>) -> Self {
        let (queue, entries) = mpsc::channel(QUEUE);
        tokio::spawn(write(documents.clone(), entries));
        Self { documents, queue }
    }

    /// Notes that `by` did `what` on `on`. The words must hold no value and no password.
    pub fn note(&self, by: &str, what: &str, on: &str, outcome: &str) {
        let entry = AuditEntry {
            at: jiff::Timestamp::now().to_string(),
            by: by.to_owned(),
            what: what.to_owned(),
            on: on.to_owned(),
            outcome: outcome.to_owned(),
        };
        if self.queue.try_send(entry).is_err() {
            tracing::error!("an entry of the audit was lost");
        }
    }

    /// The newest entries first.
    pub async fn latest(&self, most: usize) -> crate::Outcome<Vec<AuditEntry>> {
        let all = self.documents.list(COLLECTION, "").await;
        Ok(all
            .map_err(crate::stored)?
            .into_iter()
            .rev()
            .take(most)
            .filter_map(|document| serde_json::from_value(document.value).ok())
            .collect())
    }
}

async fn write(documents: Arc<dyn Documents>, mut entries: mpsc::Receiver<AuditEntry>) {
    let mut batch = Vec::new();
    let mut written = TIDY_AFTER;
    let mut number = 0_u32;
    while entries.recv_many(&mut batch, 100).await > 0 {
        written += batch.len();
        let changes = batch.drain(..).filter_map(|entry| {
            number = number.wrapping_add(1);
            Some(Change::Put(Document {
                collection: COLLECTION.to_owned(),
                key: format!("{}-{number:010}", jiff::Timestamp::now().as_millisecond()),
                value: serde_json::to_value(entry).ok()?,
            }))
        });
        if let Err(error) = documents.apply(changes.collect()).await {
            tracing::error!(%error, "the audit was not written");
        }
        if written >= TIDY_AFTER {
            written = 0;
            tidy(documents.as_ref()).await;
        }
    }
}

async fn tidy(documents: &dyn Documents) {
    let Ok(all) = documents.list(COLLECTION, "").await else {
        return;
    };
    let old = all.len().saturating_sub(KEPT);
    let changes = all.into_iter().take(old).map(|document| Change::Delete {
        collection: document.collection,
        key: document.key,
    });
    let _ = documents.apply(changes.collect()).await;
}
