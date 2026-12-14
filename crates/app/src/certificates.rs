use std::sync::Arc;

use open_home_documents::Documents;
use open_home_protocol::Failure;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, watch};

use crate::ports::{Certificate, CertificateFacts, Certifier};
use crate::shelf::Shelf;
use crate::{Outcome, Secrets, now};

const CURRENT: &str = "current";
const RENEW_BEFORE: i64 = 60 * 24 * 60 * 60;

/// The certificate in use. Its keys are sealed, and it is in no archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    own: bool,
    sealed: String,
    facts: Vec<CertificateFacts>,
}

/// What an administrator sees of the certificate.
#[derive(Debug, Serialize)]
pub struct CertificateView {
    pub own: bool,
    pub names: Vec<String>,
    pub keys: Vec<String>,
    pub until: i64,
}

/// The certificate of the portal. It makes one by itself and renews it, until an administrator
/// brings another.
pub struct Certificates {
    kept: Shelf<Kept>,
    secrets: Secrets,
    certifier: Arc<dyn Certifier>,
    turn: Mutex<()>,
    current: watch::Sender<Arc<Vec<Certificate>>>,
}

impl std::fmt::Debug for Certificates {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Certificates")
            .finish_non_exhaustive()
    }
}

impl Certificates {
    pub(crate) async fn open(
        documents: Arc<dyn Documents>,
        secrets: Secrets,
        certifier: Arc<dyn Certifier>,
    ) -> Outcome<Self> {
        let all = Self {
            kept: Shelf::open(documents, "certificates").await?,
            secrets,
            certifier,
            turn: Mutex::default(),
            current: watch::Sender::default(),
        };
        if let Some(kept) = all.kept.get(CURRENT) {
            match all.unsealed(&kept) {
                Ok(certificates) => all.show(certificates),
                Err(error) => tracing::warn!(%error, "the certificate cannot be read"),
            }
        }
        all.tend().await?;
        Ok(all)
    }

    /// The certificates to answer with, now and after each change.
    pub fn follow(&self) -> watch::Receiver<Arc<Vec<Certificate>>> {
        self.current.subscribe()
    }

    pub fn view(&self) -> Option<CertificateView> {
        let kept = self.kept.get(CURRENT)?;
        Some(CertificateView {
            own: kept.own,
            names: kept.facts.first()?.names.clone(),
            keys: kept.facts.iter().map(|facts| facts.key.clone()).collect(),
            until: kept.facts.iter().map(|facts| facts.until).min()?,
        })
    }

    /// Makes a new one, with new keys, in place of whatever is there.
    pub async fn renew(&self) -> Outcome<()> {
        let _turn = self.turn.lock().await;
        self.make().await
    }

    /// Takes the certificate of an administrator.
    pub async fn replace(&self, certificate: Certificate) -> Outcome<()> {
        let _turn = self.turn.lock().await;
        self.keep(vec![certificate], true).await
    }

    /// Renews the one the portal made when it ends soon. The one of an administrator stays.
    pub(crate) async fn tend(&self) -> Outcome<()> {
        let _turn = self.turn.lock().await;
        let is_fine = self
            .view()
            .is_some_and(|view| view.own || view.until > now() + RENEW_BEFORE);
        if is_fine && !self.current.borrow().is_empty() {
            return Ok(());
        }
        self.make().await
    }

    async fn make(&self) -> Outcome<()> {
        let certifier = self.certifier.clone();
        let made = tokio::task::spawn_blocking(move || certifier.make()).await;
        self.keep(made.map_err(Failure::failed)??, false).await
    }

    async fn keep(&self, certificates: Vec<Certificate>, own: bool) -> Outcome<()> {
        let facts = certificates.iter().map(|one| self.certifier.check(one));
        let text = serde_json::to_string(&certificates).map_err(Failure::failed)?;
        let kept = Kept {
            own,
            facts: facts.collect::<Outcome<_>>()?,
            sealed: self.secrets.seal(&text)?,
        };
        self.kept.put(CURRENT, kept).await?;
        self.show(certificates);
        Ok(())
    }

    fn unsealed(&self, kept: &Kept) -> Outcome<Vec<Certificate>> {
        let text = self.secrets.unseal(&kept.sealed)?;
        serde_json::from_str(&text).map_err(Failure::failed)
    }

    fn show(&self, certificates: Vec<Certificate>) {
        self.current.send_replace(Arc::new(certificates));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Printer, bench};

    #[tokio::test]
    async fn a_home_has_a_certificate_and_takes_another() {
        let bench = bench().await;
        let all = &bench.portal.certificates;
        let follow = all.follow();
        let first = follow.borrow().clone();
        assert_eq!(first.len(), 2);
        all.tend().await.expect("tend");
        assert_eq!(*follow.borrow(), first, "nothing is due");
        all.renew().await.expect("renew");
        assert_ne!(*follow.borrow(), first);
        let own = Printer::certificate("mine", 1);
        all.replace(own.clone()).await.expect("replace");
        all.tend().await.expect("tend");
        assert_eq!(**follow.borrow(), vec![own], "it is not ours to renew");
        assert!(all.view().expect("view").own);
        let over = Printer::certificate("over", -1);
        assert!(all.replace(over).await.is_err());
        assert_eq!(follow.borrow()[0].chain, "mine", "the one before stays");
        all.renew().await.expect("renew");
        assert!(!all.view().expect("view").own);
        let file = bench.portal.export().await.expect("export");
        assert!(!String::from_utf8_lossy(&file).contains("certificates"));
    }

    #[tokio::test]
    async fn a_certificate_is_renewed_before_it_ends() {
        let bench = bench().await;
        let all = &bench.portal.certificates;
        let soon = vec![Printer::certificate("soon", RENEW_BEFORE - 60)];
        all.keep(soon.clone(), false).await.expect("keep");
        all.tend().await.expect("tend");
        assert_ne!(**all.follow().borrow(), soon);
        let key = &all.kept.get(CURRENT).expect("kept").sealed;
        assert!(!key.contains("soon"));
    }
}
