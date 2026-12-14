//! A phone or a key that only exists in a test. It answers like a browser with a real one.

use data_encoding::BASE64URL_NOPAD;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PERSON_IS_THERE: u8 = 0x01;
const PERSON_IS_CHECKED: u8 = 0x04;
const HOLDS_A_KEY: u8 = 0x40;

pub struct Authenticator {
    id: [u8; 16],
    key: SigningKey,
    owner: String,
    uses: u32,
    pub checks_the_person: bool,
}

fn text(bytes: &[u8]) -> String {
    BASE64URL_NOPAD.encode(bytes)
}

fn byte_string(bytes: &[u8]) -> Vec<u8> {
    let length = u8::try_from(bytes.len()).expect("short");
    [&[0x58, length], bytes].concat()
}

impl Authenticator {
    pub fn new(seed: u8) -> Self {
        Self {
            id: [seed; 16],
            key: SigningKey::from_slice(&[seed; 32]).expect("key"),
            owner: String::new(),
            uses: 0,
            checks_the_person: true,
        }
    }

    fn answer<T: DeserializeOwned>(&self, mut response: Value, said: &Value) -> T {
        response["clientDataJSON"] = json!(text(said.to_string().as_bytes()));
        let answer = json!({
            "id": text(&self.id), "rawId": text(&self.id), "type": "public-key", "response": response
        });
        serde_json::from_value(answer).expect("answer")
    }

    fn data(&mut self, host: &str, more: u8) -> Vec<u8> {
        self.uses += 1;
        let checked = if self.checks_the_person {
            PERSON_IS_CHECKED
        } else {
            0
        };
        let mut data = Sha256::digest(host).to_vec();
        data.push(PERSON_IS_THERE | checked | more);
        data.extend(self.uses.to_be_bytes());
        data
    }

    /// Makes a key for the portal that asks.
    pub fn register<T: DeserializeOwned>(&mut self, options: &Value, origin: &str) -> T {
        self.owner = options["user"]["id"].as_str().expect("owner").to_owned();
        let mut data = self.data(options["rp"]["id"].as_str().expect("host"), HOLDS_A_KEY);
        data.extend([0; 16]);
        data.extend([0, 16]);
        data.extend(self.id);
        let point = self.key.verifying_key().to_sec1_point(false);
        data.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21]);
        data.extend(byte_string(&point.as_bytes()[1..33]));
        data.push(0x22);
        data.extend(byte_string(&point.as_bytes()[33..65]));
        let object = [
            b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData".as_slice(),
            &byte_string(&data),
        ]
        .concat();
        let said = json!({
            "type": "webauthn.create", "challenge": options["challenge"], "origin": origin
        });
        self.answer(json!({ "attestationObject": text(&object) }), &said)
    }

    /// Signs the question of a portal at `host`, seen at `origin`.
    pub fn sign<T: DeserializeOwned>(&mut self, options: &Value, host: &str, origin: &str) -> T {
        let said = json!({
            "type": "webauthn.get", "challenge": options["challenge"], "origin": origin
        });
        let data = self.data(host, 0);
        let digest = Sha256::digest(said.to_string());
        let signature: Signature = self.key.sign(&[&data[..], &digest[..]].concat());
        let response = json!({
            "authenticatorData": text(&data),
            "signature": text(signature.to_der().as_bytes()),
            "userHandle": self.owner,
        });
        self.answer(response, &said)
    }
}
