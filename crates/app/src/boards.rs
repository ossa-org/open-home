use std::collections::BTreeSet;
use std::sync::Arc;

use open_home_documents::Documents;
use open_home_protocol::{ThingRef, WidgetSize};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::Mutex;

use crate::shelf::Shelf;
use crate::{Outcome, invalid};

pub(crate) const COLLECTION: &str = "boards";
const BOARDS: usize = 20;
const WIDGETS: usize = 100;
const NAME_CHARS: usize = 40;
const WORD_CHARS: usize = 64;
const CONFIG_BYTES: usize = 8 * 1024;

/// One widget on a dashboard. `kind` says how the interface draws it and `config` what a person
/// chose for it. The portal keeps both without reading them, because an action goes over the bus
/// and is checked there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub id: String,
    pub kind: String,
    pub size: WidgetSize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<ThingRef>,
    #[serde(default)]
    pub config: Map<String, Value>,
}

/// A dashboard with its widgets in their order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    pub widgets: Vec<Widget>,
}

impl Board {
    fn check(mut self) -> Outcome<Self> {
        let is_word = |word: &str| {
            (1..=WORD_CHARS).contains(&word.len())
                && word
                    .chars()
                    .all(|one| one.is_ascii_alphanumeric() || "-_.:/".contains(one))
        };
        self.name = self.name.trim().to_owned();
        if !is_word(&self.id) {
            return Err(invalid("this is not an id of a dashboard"));
        }
        if !(1..=NAME_CHARS).contains(&self.name.chars().count()) {
            return Err(invalid("a name can have 1 to 40 characters"));
        }
        if self.widgets.len() > WIDGETS {
            return Err(invalid("a dashboard can have up to 100 widgets"));
        }
        let mut ids = BTreeSet::new();
        for widget in &self.widgets {
            if !is_word(&widget.id) || !is_word(&widget.kind) || !ids.insert(&widget.id) {
                return Err(invalid("a widget takes an id of its own and a kind"));
            }
            let size = serde_json::to_vec(&widget.config).map_or(usize::MAX, |text| text.len());
            if size > CONFIG_BYTES {
                return Err(invalid("the settings of a widget are too long"));
            }
        }
        Ok(self)
    }
}

/// The dashboards of every person. Each has only their own.
pub struct Boards {
    kept: Shelf<Vec<Board>>,
    changing: Mutex<()>,
}

impl std::fmt::Debug for Boards {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Boards").finish_non_exhaustive()
    }
}

impl Boards {
    pub(crate) async fn open(documents: Arc<dyn Documents>) -> Outcome<Self> {
        Ok(Self {
            kept: Shelf::open(documents, COLLECTION).await?,
            changing: Mutex::default(),
        })
    }

    pub(crate) async fn reload(&self) -> Outcome<()> {
        self.kept.reload().await
    }

    pub fn of(&self, person: &str) -> Vec<Board> {
        self.kept
            .get(person)
            .map(|boards| boards.to_vec())
            .unwrap_or_default()
    }

    /// Puts a dashboard in the place of the one with its id, or after the others.
    pub async fn put(&self, person: &str, board: Board) -> Outcome<()> {
        let board = board.check()?;
        let _turn = self.changing.lock().await;
        let mut boards = self.of(person);
        match boards.iter().position(|known| known.id == board.id) {
            Some(at) => boards[at] = board,
            None if boards.len() >= BOARDS => {
                return Err(invalid("you can have up to 20 dashboards"));
            }
            None => boards.push(board),
        }
        self.kept.put(person, boards).await
    }

    pub async fn remove(&self, person: &str, id: &str) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        let mut boards = self.of(person);
        boards.retain(|board| board.id != id);
        self.kept.put(person, boards).await
    }

    pub(crate) async fn forget(&self, person: &str) -> Outcome<()> {
        let _turn = self.changing.lock().await;
        self.kept.remove(person).await
    }
}

#[cfg(test)]
mod tests {
    use open_home_documents::MemoryDocuments;
    use serde_json::json;

    use super::*;

    fn board(id: &str, widgets: usize) -> Board {
        let widget = |at: usize| Widget {
            id: format!("w{at}"),
            kind: "card".to_owned(),
            size: WidgetSize::Small,
            thing: None,
            config: Map::new(),
        };
        Board {
            id: id.to_owned(),
            name: format!(" {id} "),
            widgets: (0..widgets).map(widget).collect(),
        }
    }

    #[tokio::test]
    async fn a_dashboard_keeps_its_place_and_belongs_to_one_person() {
        let documents: Arc<dyn Documents> = Arc::new(MemoryDocuments::default());
        let boards = Boards::open(documents.clone()).await.expect("boards");
        for board in [board("home", 1), board("upstairs", 0), board("home", 2)] {
            boards.put("ala", board).await.expect("put");
        }
        let again = Boards::open(documents).await.expect("boards");
        let names: Vec<_> = again
            .of("ala")
            .into_iter()
            .map(|one| (one.name, one.widgets.len()))
            .collect();
        assert_eq!(names, [("home".to_owned(), 2), ("upstairs".to_owned(), 0)]);
        assert!(again.of("jan").is_empty());
        again.remove("ala", "home").await.expect("remove");
        assert_eq!(again.of("ala").len(), 1);
    }

    #[tokio::test]
    async fn a_dashboard_that_is_too_much_is_refused() {
        let boards = Boards::open(Arc::new(MemoryDocuments::default()));
        let boards = boards.await.expect("boards");
        let mut long = board("home", 1);
        long.widgets[0]
            .config
            .insert("title".to_owned(), json!("x".repeat(CONFIG_BYTES)));
        let mut twice = board("home", 2);
        twice.widgets[1].id = "w0".to_owned();
        let mut nameless = board("home", 0);
        nameless.name = "  ".to_owned();
        for wrong in [long, twice, nameless, board("", 0), board("home", 101)] {
            assert!(boards.put("ala", wrong).await.is_err());
        }
        for at in 0..BOARDS {
            let next = board(&format!("b{at}"), 0);
            boards.put("ala", next).await.expect("put");
        }
        assert!(boards.put("ala", board("more", 0)).await.is_err());
    }
}
