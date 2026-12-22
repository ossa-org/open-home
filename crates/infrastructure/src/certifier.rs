use open_home_app::{Certificate, CertificateFacts, Certifier, Outcome};
use open_home_protocol::Failure;
use rcgen::{
    CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair, KeyUsagePurpose,
    PKCS_ECDSA_P256_SHA256, PKCS_ML_DSA_65, SignatureAlgorithm,
};
use rustls::SignatureScheme;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use x509_parser::extensions::GeneralName;
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::bad;

const DAYS: i64 = 365;
const DAY_SECONDS: i64 = 24 * 60 * 60;
const NAMES: [&str; 2] = ["open-home", "localhost"];

/// Names of the keys that a certificate can have, as people know them.
const KEYS: [(SignatureScheme, &str); 8] = [
    (SignatureScheme::ML_DSA_87, "ML-DSA-87"),
    (SignatureScheme::ML_DSA_65, "ML-DSA-65"),
    (SignatureScheme::ML_DSA_44, "ML-DSA-44"),
    (SignatureScheme::ED25519, "Ed25519"),
    (SignatureScheme::ECDSA_NISTP256_SHA256, "ECDSA P-256"),
    (SignatureScheme::ECDSA_NISTP384_SHA384, "ECDSA P-384"),
    (SignatureScheme::ECDSA_NISTP521_SHA512, "ECDSA P-521"),
    (SignatureScheme::RSA_PSS_SHA256, "RSA"),
];

/// Makes certificates that vouch for themselves: one with ML-DSA, which a quantum computer cannot
/// forge, and one with ECDSA for who does not know that yet.
#[derive(Debug, Clone, Copy)]
pub struct OwnCertifier;

impl Certifier for OwnCertifier {
    fn make(&self) -> Outcome<Vec<Certificate>> {
        [&PKCS_ML_DSA_65, &PKCS_ECDSA_P256_SHA256]
            .into_iter()
            .map(made)
            .collect()
    }

    fn check(&self, certificate: &Certificate) -> Outcome<CertificateFacts> {
        let broken = || bad("this is not a certificate");
        let chain = CertificateDer::pem_slice_iter(certificate.chain.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| broken())?;
        let first = chain.first().ok_or_else(broken)?.clone();
        let key = PrivateKeyDer::from_pem_slice(certificate.key.as_bytes())
            .map_err(|_| bad("this is not a key without a password"))?;
        let key = default_provider()
            .key_provider
            .load_private_key(key)
            .map_err(|_| bad("this kind of key is not supported"))?;
        let name = KEYS
            .iter()
            .find(|(scheme, _)| key.choose_scheme(&[*scheme]).is_some())
            .map(|(_, name)| (*name).to_owned())
            .ok_or_else(|| bad("this kind of key is not supported"))?;
        CertifiedKey::new(chain, key)
            .keys_match()
            .map_err(|_| bad("the key belongs to another certificate"))?;
        let (_, read) = X509Certificate::from_der(&first).map_err(|_| broken())?;
        if !read.validity().is_valid() {
            return Err(bad("this certificate is not valid now"));
        }
        Ok(CertificateFacts {
            names: names_of(&read),
            key: name,
            until: read.validity().not_after.timestamp(),
            leaf: Sha256::digest(&first)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        })
    }
}

fn names_of(certificate: &X509Certificate<'_>) -> Vec<String> {
    let names = certificate.subject_alternative_name().ok().flatten();
    let names = names.map(|names| names.value.general_names.as_slice());
    let names = names.unwrap_or_default().iter();
    names
        .filter_map(|name| match name {
            GeneralName::DNSName(name) => Some((*name).to_owned()),
            _ => None,
        })
        .collect()
}

fn made(algorithm: &'static SignatureAlgorithm) -> Outcome<Certificate> {
    let key = KeyPair::generate_for(algorithm).map_err(Failure::failed)?;
    let mut wanted = CertificateParams::new(NAMES.map(str::to_owned)).map_err(Failure::failed)?;
    let name = &mut wanted.distinguished_name;
    name.push(DnType::CommonName, "Open Home");
    wanted.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    wanted.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    wanted.not_before = day(-1);
    wanted.not_after = day(DAYS);
    let made = wanted.self_signed(&key).map_err(Failure::failed)?;
    Ok(Certificate {
        chain: made.pem(),
        key: key.serialize_pem(),
    })
}

fn day(ahead: i64) -> OffsetDateTime {
    let seconds = jiff::Timestamp::now().as_second() + ahead * DAY_SECONDS;
    OffsetDateTime::UNIX_EPOCH + Duration::seconds(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_certificate_is_safe_from_a_quantum_computer() {
        let made = OwnCertifier.make().expect("made");
        let facts = made
            .iter()
            .map(|one| OwnCertifier.check(one).expect("fine"));
        let facts: Vec<_> = facts.collect();
        assert_eq!(facts[0].key, "ML-DSA-65");
        assert_eq!(facts[1].key, "ECDSA P-256");
        assert_eq!(facts[0].names, NAMES);
        assert!(facts.iter().all(|facts| facts.leaf.len() == 64));
        assert_ne!(facts[0].leaf, facts[1].leaf);
        let days = (facts[0].until - jiff::Timestamp::now().as_second()) / DAY_SECONDS;
        assert!((DAYS - 1..=DAYS).contains(&days), "{days}");
    }

    #[test]
    fn a_certificate_needs_its_own_key() {
        let made = OwnCertifier.make().expect("made");
        let refused = |chain: &str, key: &str| {
            let certificate = Certificate {
                chain: chain.to_owned(),
                key: key.to_owned(),
            };
            OwnCertifier
                .check(&certificate)
                .expect_err("refused")
                .message
        };
        let (one, other) = (&made[0], &made[1]);
        assert!(refused(&one.chain, &other.key).contains("another certificate"));
        assert!(refused(&one.key, &one.key).contains("not a certificate"));
        assert!(refused(&one.chain, &one.chain).contains("not a key"));
        assert!(refused("", "").contains("not a certificate"));
    }
}
