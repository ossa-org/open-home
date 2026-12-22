use std::sync::Arc;

use open_home_documents::Documents;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde::{Deserialize, Serialize};

use crate::pairing::bytes;
use crate::secrets::hex;
use crate::shelf::Shelf;
use crate::{Outcome, Secrets};

const HOME: &str = "home";

#[derive(Serialize, Deserialize)]
struct Kept {
    sealed: String,
}

/// The key with which the home signs for devices. It is made at the first start and sealed with
/// the key of the home. It is no part of the certificate, so it stays when that changes, and it is
/// in no archive.
pub(crate) struct Identity {
    key: SigningKey,
    public: String,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Identity").finish_non_exhaustive()
    }
}

impl Identity {
    /// Reads the identity, or makes one. The flag says that one was kept and could not be read, so
    /// that every device that trusted it has to go.
    pub async fn open(documents: Arc<dyn Documents>, secrets: &Secrets) -> Outcome<(Self, bool)> {
        let shelf: Shelf<Kept> = Shelf::open(documents, "identity").await?;
        let kept = shelf.get(HOME);
        let read = kept.as_ref().and_then(|kept| {
            let text = secrets.unseal(&kept.sealed).ok()?;
            Self::from(&bytes::<32>(&text)?)
        });
        if let Some(identity) = read {
            return Ok((identity, false));
        }
        let lost = kept.is_some();
        if lost {
            tracing::warn!("the identity of the home cannot be read, a new one is made");
        }
        loop {
            let secret = Secrets::random::<32>()?;
            if let Some(made) = Self::from(&secret) {
                let sealed = secrets.seal(&hex(&secret))?;
                shelf.put(HOME, Kept { sealed }).await?;
                return Ok((made, lost));
            }
        }
    }

    fn from(secret: &[u8; 32]) -> Option<Self> {
        let key = SigningKey::from_slice(secret).ok()?;
        let public = hex(key.verifying_key().to_sec1_point(true).as_bytes());
        Some(Self { key, public })
    }

    /// The compressed point of the public key, as hex.
    pub fn public(&self) -> &str {
        &self.public
    }

    /// The signature of a text, 64 bytes as hex.
    pub fn sign(&self, message: &str) -> String {
        let signature: Signature = self.key.sign(message.as_bytes());
        hex(&signature.to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairing::{is_signed, key_of};
    use open_home_documents::MemoryDocuments;

    #[tokio::test]
    async fn the_home_keeps_its_identity_and_makes_a_new_one_when_it_cannot_read_it() {
        let documents: Arc<dyn Documents> = Arc::new(MemoryDocuments::default());
        let secrets = Secrets::new(&[1; 32]);
        let (first, lost) = Identity::open(documents.clone(), &secrets)
            .await
            .expect("open");
        assert!(!lost);
        let signature = first.sign("text");
        let key = key_of(first.public()).expect("public");
        assert!(is_signed(&key, "text", &signature));
        let stored = format!("{:?}", documents.list("identity", "").await.expect("list"));
        assert!(!stored.contains(&hex(&first.key.to_bytes())));
        let (again, lost) = Identity::open(documents.clone(), &secrets)
            .await
            .expect("open");
        assert_eq!((again.public(), lost), (first.public(), false));
        let (other, lost) = Identity::open(documents, &Secrets::new(&[2; 32]))
            .await
            .expect("open");
        assert!(lost);
        assert_ne!(other.public(), first.public());
    }
}
