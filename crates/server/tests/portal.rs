//! The whole portal over HTTP, with a plugin that is a real process.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, StatusCode, header};
use axum::routing::get;
use flate2::Compression;
use flate2::write::GzEncoder;
use hmac::{Hmac, KeyInit, Mac};
use http_body_util::BodyExt;
use open_home_app::{Place, Portal};
use open_home_plugin::documents::{Documents, Model};
use open_home_plugin::protocol::{
    Act, Action, ActionSpec, EventReport, Failure, Kind, Level, Property, Thing,
};
use open_home_plugin::{App, BusDocuments, Home, Settings, view::Person};
use open_home_server::{Config, open, router};
use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";

struct Lamp {
    home: Home,
    documents: Arc<BusDocuments>,
}

impl Lamp {
    async fn show(&self) {
        let on = self.documents.get("lamps", "on").await.expect("documents");
        let on = on.unwrap_or(json!(false));
        let lamp = Thing::new("lamp", "Lamp")
            .area("Kitchen")
            .is(Kind::LIGHT)
            .property("on", Property::on_off().writable(), on)
            .action("storm", ActionSpec::new("Storm"));
        self.home.put(&lamp).await.expect("put");
    }
}

#[async_trait::async_trait]
impl App for Lamp {
    async fn act(&self, act: Act) -> Result<Value, Failure> {
        if matches!(&act.action, Action::Call { action, .. } if action == "storm") {
            let home = self.home.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let _ = home.emit(&EventReport::new("lamp", "flash")).await;
                }
            });
        }
        if let Action::Write { property, value } = act.action {
            let kept = self.documents.put("lamps", "on", value.clone()).await;
            kept.map_err(Failure::failed)?;
            self.home.set("lamp", [(property, value)].into()).await?;
        }
        Ok(Value::Null)
    }

    async fn reload(&self) {
        self.show().await;
    }
}

/// Not a test of its own: the package in these tests runs this very file again, as a plugin.
#[tokio::test]
async fn a_language_follows_the_person() {
    let bench = bench().await;
    let who = json!({ "name": "Ala", "password": PASSWORD, "language": "pl" });
    let admin = bench.ask("", "POST", "/api/settle-in", who).await.cookie;
    let spoken = async || bench.get(&admin, "/api/state").await.json()["me"]["language"].clone();
    assert_eq!(spoken().await, "pl");
    let change = async |language: &str| {
        let new = json!({ "language": language });
        bench.ask(&admin, "PUT", "/api/language", new).await.status
    };
    assert_eq!(change("pt-BR").await, StatusCode::NO_CONTENT);
    assert_eq!(change("<b>").await, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(spoken().await, "pt-BR");
}

#[tokio::test]
async fn the_unit_of_temperature_follows_the_person() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let used = async || bench.get(&admin, "/api/state").await.json()["me"]["degrees"].clone();
    assert!(used().await.is_null());
    for (degrees, expected) in [
        ("fahrenheit", StatusCode::NO_CONTENT),
        ("kelvin", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let new = json!({ "degrees": degrees });
        let answer = bench.ask(&admin, "PUT", "/api/degrees", new).await;
        assert_eq!(answer.status, expected);
    }
    assert_eq!(used().await, "fahrenheit");
}

#[tokio::test]
async fn a_password_is_tried_only_after_a_puzzle() {
    let bench = bench().await;
    bench.admin().await;
    let who = json!({ "name": "Ala", "password": PASSWORD });
    let without = bench.ask("", "POST", "/api/session", who.clone()).await;
    assert_eq!(without.status, StatusCode::UNPROCESSABLE_ENTITY);
    let mut again = who.clone();
    again["puzzle"] = bench.solved().await;
    let first = bench.ask("", "POST", "/api/session", again.clone()).await;
    assert_eq!(first.status, StatusCode::NO_CONTENT);
    let second = bench.ask("", "POST", "/api/session", again).await;
    assert_eq!(second.status, StatusCode::FORBIDDEN);
    assert!(second.cookie.is_empty());
}

#[tokio::test]
async fn protection_is_changed_by_the_person_who_knows_the_password() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let ola = bench.person(&admin, "Ola", json!([])).await;
    let wrong = json!({ "password": "wrong" });
    let made_up = json!({ "pass": "00", "code": "123456" });
    let code = bench.ask("", "POST", "/api/session/code", made_up).await;
    assert_eq!(code.status, StatusCode::FORBIDDEN);
    for (method, path) in [
        ("POST", "/api/protection/codes"),
        ("DELETE", "/api/protection/codes"),
        ("POST", "/api/protection/recovery"),
        ("POST", "/api/protection/passkeys"),
        ("DELETE", "/api/protection/passkeys/any"),
    ] {
        let stranger = bench.ask("", method, path, wrong.clone()).await.status;
        assert_eq!(stranger, StatusCode::UNAUTHORIZED, "{method} {path}");
        let refused = bench.ask(&ola, method, path, wrong.clone()).await.status;
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY, "{method} {path}");
    }
    let me = bench.get(&ola, "/api/state").await.json()["me"].clone();
    assert_eq!(me["guarded"], false);
    let hide = |notice: &'static str| bench.ask(&ola, "DELETE", notice, Value::Null);
    let hidden = hide("/api/notices/protection").await.status;
    assert_eq!(hidden, StatusCode::NO_CONTENT);
    assert!(!hide("/api/notices/anything").await.status.is_success());
    let me = bench.get(&ola, "/api/state").await.json()["me"].clone();
    assert_eq!(me["hidden"], json!(["protection"]));
    let person = format!("/api/people/{}/protection", me["id"].as_str().expect("id"));
    let by_herself = bench.ask(&ola, "DELETE", &person, Value::Null).await;
    assert_eq!(by_herself.status, StatusCode::FORBIDDEN);
    let reset = bench.ask(&admin, "DELETE", &person, Value::Null).await;
    assert_eq!(reset.status, StatusCode::NO_CONTENT);
    assert_eq!(
        bench.get(&ola, "/api/protection").await.status,
        StatusCode::UNAUTHORIZED
    );
    let strange = bench.get("", "/api/state").await.json();
    assert_eq!(strange["version"], Value::Null);
}

#[tokio::test]
async fn only_an_administrator_changes_the_certificate() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let ola = bench.person(&admin, "Ola", json!([])).await;
    let own = json!({ "chain": "x", "key": "x" });
    for (method, body) in [
        ("GET", Value::Null),
        ("POST", Value::Null),
        ("PUT", own.clone()),
    ] {
        let refused = bench.ask(&ola, method, "/api/certificate", body).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method}");
    }
    let before = bench.get(&admin, "/api/certificate").await.json();
    assert_eq!(before["own"], false);
    assert_eq!(before["keys"], json!(["ML-DSA-65", "ECDSA P-256"]));
    let wrong = bench.ask(&admin, "PUT", "/api/certificate", own).await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    let mut news = bench.portal.certificates.follow();
    news.mark_unchanged();
    let renewed = bench.ask(&admin, "POST", "/api/certificate", Value::Null);
    assert_eq!(renewed.await.status, StatusCode::NO_CONTENT);
    assert!(news.has_changed().expect("open"));
}

#[tokio::test]
async fn a_look_follows_the_person() {
    let bench = bench().await;
    let who = json!({ "name": "Ala", "password": PASSWORD });
    let admin = bench.ask("", "POST", "/api/settle-in", who).await.cookie;
    let worn = async || bench.get(&admin, "/api/state").await.json()["me"]["look"].clone();
    assert_eq!(worn().await, json!(null));
    let change = async |cookie: &str, theme: &str, mode: &str| {
        let look = json!({ "theme": theme, "mode": mode });
        bench.ask(cookie, "PUT", "/api/look", look).await.status
    };
    assert_eq!(
        change(&admin, "fjord", "dark").await,
        StatusCode::NO_CONTENT
    );
    for (theme, mode) in [("<b>", "dark"), ("", "dark"), ("fjord", "pink")] {
        let refused = change(&admin, theme, mode).await;
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert_eq!(change("", "moss", "dark").await, StatusCode::UNAUTHORIZED);
    assert_eq!(worn().await, json!({ "theme": "fjord", "mode": "dark" }));
}

#[tokio::test]
#[ignore = "it is the plugin of the other tests"]
async fn plugin() {
    let Ok(settings) = Settings::from_env() else {
        return;
    };
    let home = Home::connect(&settings, "1.0.0").await.expect("connect");
    let model = Model {
        app: "lamps",
        version: "1.0.0",
        steps: &[],
    };
    if settings.files.join("slow").exists() {
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let lamp = Arc::new(Lamp {
        documents: home.documents(model).await.expect("documents"),
        home: home.clone(),
    });
    lamp.show().await;
    let view = Router::new()
        .route(
            "/",
            get(|Person(who): Person| async move {
                format!("{} {}", who.person, who.may("lamp", Level::Control))
            }),
        )
        .route(
            "/sent",
            get(|request: Request<Body>| async move {
                let names: Vec<_> = request.headers().keys().map(ToString::to_string).collect();
                ([(header::SET_COOKIE, "open-home=stolen")], names.join(" "))
            }),
        )
        .route(
            "/languages/pl.json",
            get(|| async { r#"{"Lamp":"Lampa","Bulb":"Żarówka","Count":3}"# }),
        )
        .route(
            "/languages/it.json",
            get(|| async {
                static ASKED: AtomicU32 = AtomicU32::new(0);
                let count = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
                tokio::time::sleep(Duration::from_millis(500)).await;
                format!(r#"{{"Lamp":"{}-{count}"}}"#, std::process::id())
            }),
        )
        .route("/languages/de.json", get(|| async { "this is { not json" }))
        .route(
            "/languages/fr.json",
            get(|| async { format!(r#"{{"Lamp":"{}"}}"#, "a".repeat(1024 * 1024)) }),
        )
        .route(
            "/languages/es.json",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(60)).await;
                r#"{"Lamp":"Lámpara"}"#
            }),
        )
        .route(
            "/lamp.svg",
            get(|| async { ([(header::CONTENT_TYPE, "image/svg+xml")], "<svg/>") }),
        );
    home.serve(&settings, lamp, view).await.expect("serve");
}

fn package() -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let this = std::env::current_exe().expect("this program");
    let script = format!(
        "#!/bin/sh\nexec '{}' --exact plugin --ignored --nocapture\n",
        this.display()
    );
    let manifest = json!({
        "protocol": 1, "id": "lamps", "name": "Lamps", "version": "1.0.0", "run": "run", "view": true
    });
    for (name, body) in [("open-home.json", manifest.to_string()), ("run", script)] {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o755);
        builder
            .append_data(&mut header, name, body.as_bytes())
            .expect("append");
    }
    let gzip = builder.into_inner().expect("tar");
    gzip.finish().expect("gzip")
}

/// The code that an authenticator app shows now.
fn code_of(secret: &str) -> String {
    let secret = data_encoding::BASE32_NOPAD.decode(secret.as_bytes());
    let since = std::time::UNIX_EPOCH.elapsed().expect("time").as_secs();
    let mac = Hmac::<Sha1>::new_from_slice(&secret.expect("secret")).expect("key");
    let mac = mac.chain_update((since / 30).to_be_bytes()).finalize();
    let mac = mac.into_bytes();
    let at = usize::from(mac[19] & 0x0f);
    let part = u32::from_be_bytes(mac[at..at + 4].try_into().expect("part"));
    format!("{:06}", (part & 0x7fff_ffff) % 1_000_000)
}

struct Bench {
    router: Router,
    portal: Arc<Portal>,
    directory: tempfile::TempDir,
}

fn place(kind: &str, path: &Path) -> Place {
    Place {
        id: Place::OWN.to_owned(),
        name: "Open Home".to_owned(),
        kind: kind.to_owned(),
        address: path.to_string_lossy().into_owned(),
    }
}

async fn bench() -> Bench {
    let directory = tempfile::Builder::new()
        .prefix("oh")
        .tempdir_in("/tmp")
        .expect("directory");
    let data = directory.path().to_owned();
    std::fs::create_dir_all(data.join("web/assets")).expect("web");
    std::fs::write(data.join("web/index.html"), "<title>Open Home</title>").expect("index");
    let config = Config {
        address: SocketAddr::from(([127, 0, 0, 1], 0)),
        web: data.join("web"),
        sockets: data.join("s"),
        database: place("sqlite", &data.join("home.sqlite3")),
        backups: place("folder", &data.join("backups")),
        metrics_token: Some("let me see".to_owned()),
        plain_sources: false,
        catalog: Some("https://127.0.0.1:1/".to_owned()),
        data,
    };
    let portal = open(&config).await.expect("portal");
    Bench {
        router: router(portal.clone(), &config),
        portal,
        directory,
    }
}

#[derive(Debug)]
struct Got {
    status: StatusCode,
    cookie: String,
    policy: String,
    body: Vec<u8>,
}

impl Got {
    async fn from(response: Response<Body>) -> Self {
        let text = |name| {
            let value = response.headers().get(name);
            value.map_or_else(String::new, |value| {
                value.to_str().expect("text").to_owned()
            })
        };
        Self {
            status: response.status(),
            cookie: text(header::SET_COOKIE)
                .split(';')
                .next()
                .unwrap_or_default()
                .to_owned(),
            policy: text(header::CONTENT_SECURITY_POLICY),
            body: response
                .into_body()
                .collect()
                .await
                .expect("body")
                .to_bytes()
                .to_vec(),
        }
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("no json: {self:?}"))
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl Bench {
    async fn send(&self, request: Request<Body>) -> Got {
        Got::from(self.router.clone().oneshot(request).await.expect("answer")).await
    }

    async fn ask(&self, cookie: &str, method: &str, path: &str, body: Value) -> Got {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_string()));
        self.send(request.expect("request")).await
    }

    /// A request of a device, with its token and without a cookie.
    async fn device(&self, token: &str, method: &str, path: &str, body: Value) -> Got {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()));
        self.send(request.expect("request")).await
    }

    async fn get(&self, cookie: &str, path: &str) -> Got {
        self.ask(cookie, "GET", path, Value::Null).await
    }

    async fn upload(&self, cookie: &str, path: &str, bytes: Vec<u8>) -> Got {
        let request = Request::post(path)
            .header(header::COOKIE, cookie)
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(bytes));
        self.send(request.expect("request")).await
    }

    async fn admin(&self) -> String {
        let who = json!({ "name": "Ala", "password": PASSWORD });
        let got = self.ask("", "POST", "/api/settle-in", who).await;
        assert_eq!(got.status, StatusCode::NO_CONTENT, "{got:?}");
        got.cookie
    }

    /// Solves a puzzle first, as a browser does.
    async fn sign_in(&self, mut who: Value) -> Got {
        who["puzzle"] = self.solved().await;
        self.ask("", "POST", "/api/session", who).await
    }

    async fn solved(&self) -> Value {
        let challenge = self.get("", "/api/puzzle").await.json();
        let challenge: altcha::Challenge = serde_json::from_value(challenge).expect("puzzle");
        let options = altcha::SolveChallengeOptions::new(&challenge);
        let solution = altcha::solve_challenge(options).expect("solve");
        json!({ "challenge": challenge, "solution": solution.expect("solution") })
    }

    async fn person(&self, admin: &str, name: &str, grants: Value) -> String {
        let role = json!({ "name": name, "grants": grants });
        let role = self.ask(admin, "POST", "/api/roles", role).await.json();
        let who = json!({ "name": name, "password": PASSWORD, "role": role["id"] });
        let added = self.ask(admin, "POST", "/api/people", who.clone()).await;
        assert_eq!(added.status, StatusCode::NO_CONTENT, "{added:?}");
        self.sign_in(who).await.cookie
    }

    async fn install(&self, admin: &str) {
        let found = self.upload(admin, "/api/packages/file", package()).await;
        assert_eq!(found.status, StatusCode::OK, "{found:?}");
        let ticket = found.json()["ticket"].clone();
        let choice = json!({ "ticket": ticket });
        let done = self.ask(admin, "POST", "/api/plugins", choice).await;
        assert_eq!(done.status, StatusCode::OK, "{done:?}");
        let plugin = self.get(admin, "/api/plugins/lamps").await.json();
        let lines = self.get(admin, "/api/plugins/lamps/lines").await.text();
        assert_eq!(plugin["health"]["state"], "running", "{plugin} {lines}");
    }

    async fn switch(&self, cookie: &str, on: bool) -> StatusCode {
        let act = json!({
            "plugin": "lamps", "thing": "lamp", "do": { "write": { "property": "on", "value": on } }
        });
        self.ask(cookie, "POST", "/api/act", act).await.status
    }

    async fn is_on(&self, cookie: &str) -> Value {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let things = self.get(cookie, "/api/things").await.json();
        things[0]["thing"]["values"]["on"].clone()
    }
}

#[tokio::test]
async fn a_new_home_is_settled_once_and_closed_to_strangers() {
    let bench = bench().await;
    let state = bench.get("", "/api/state").await.json();
    assert_eq!(
        (&state["settled"], &state["me"]),
        (&json!(false), &Value::Null)
    );
    let admin = bench.admin().await;
    let again = json!({ "name": "Eve", "password": PASSWORD });
    let again = bench.ask("", "POST", "/api/settle-in", again).await;
    assert_eq!(again.status, StatusCode::FORBIDDEN);
    assert_eq!(
        bench.get(&admin, "/api/state").await.json()["me"]["admin"],
        true
    );
    for path in [
        "/api/things",
        "/api/changes",
        "/api/plugins",
        "/api/people",
        "/api/audit",
        "/api/archive",
    ] {
        let status = bench.get("open-home=guess", path).await.status;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let page = bench.get("", "/people/anything").await;
    assert!(page.text().contains("Open Home") && page.policy.contains("default-src 'self'"));
    assert_eq!(bench.get("", "/health").await.text(), "ok");
    let out = bench
        .ask(&admin, "DELETE", "/api/session", Value::Null)
        .await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    let status = bench.get(&admin, "/api/things").await.status;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn only_the_portal_itself_may_change_something() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let cases = [
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
        ("origin", "null"),
        ("origin", "https://evil.example"),
    ];
    for (name, value) in cases {
        let request = Request::put("/api/boards/home")
            .header(header::COOKIE, &admin)
            .header(header::HOST, "home.local")
            .header(header::CONTENT_TYPE, "application/json")
            .header(name, value)
            .body(Body::from("[]"));
        let status = bench.send(request.expect("request")).await.status;
        assert_eq!(status, StatusCode::FORBIDDEN, "{name}: {value}");
    }
}

#[tokio::test]
async fn a_plugin_is_installed_used_backed_up_and_removed() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    assert_eq!(bench.is_on(&admin).await, json!(false));
    assert_eq!(bench.switch(&admin, true).await, StatusCode::OK);
    assert_eq!(bench.is_on(&admin).await, json!(true));

    let archive = bench.get(&admin, "/api/plugins/lamps/archive").await.body;
    let saved = bench.ask(&admin, "POST", "/api/plugins/lamps/backups", Value::Null);
    assert_eq!(saved.await.status, StatusCode::NO_CONTENT);
    bench.switch(&admin, false).await;
    let brought = bench.upload(&admin, "/api/plugins/lamps/archive", archive);
    assert_eq!(brought.await.status, StatusCode::NO_CONTENT);
    assert_eq!(bench.is_on(&admin).await, json!(true));
    bench.switch(&admin, false).await;
    let backups = bench.get(&admin, "/api/plugins/lamps/backups").await.json();
    let name = backups[0]["name"].as_str().expect("backup").to_owned();
    let path = format!("/api/plugins/lamps/backups/{name}");
    let restored = bench.ask(&admin, "POST", &path, Value::Null).await;
    assert_eq!(restored.status, StatusCode::NO_CONTENT, "{restored:?}");
    assert_eq!(bench.is_on(&admin).await, json!(true));

    let other = bench.directory.path().join("other.sqlite3");
    let database = json!({ "name": "Other", "kind": "sqlite", "address": other });
    let database = bench.ask(&admin, "POST", "/api/databases", database).await;
    let choices = json!({
        "database": database.json()["id"], "backupPlace": "open-home", "backupEvery": "week",
        "backupsKept": 3
    });
    let moved = bench
        .ask(&admin, "PUT", "/api/plugins/lamps", choices)
        .await;
    assert_eq!(moved.status, StatusCode::NO_CONTENT, "{moved:?}");
    let mut tries = 0;
    while bench.switch(&admin, true).await != StatusCode::OK && tries < 100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        tries += 1;
    }
    assert_eq!(bench.is_on(&admin).await, json!(true));

    let gone = bench.ask(&admin, "DELETE", "/api/plugins/lamps", Value::Null);
    assert_eq!(gone.await.status, StatusCode::NO_CONTENT);
    assert_eq!(bench.get(&admin, "/api/things").await.json(), json!([]));
    assert!(!bench.directory.path().join("plugins/lamps").exists());
    tokio::time::sleep(Duration::from_millis(100)).await;
    let audit = bench.get(&admin, "/api/audit").await.text();
    assert!(audit.contains("\"uninstall\""), "{audit}");
}

#[tokio::test]
async fn a_role_decides_what_a_person_sees_and_does() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let guest = json!([{ "on": "area", "area": "Kitchen", "level": "view" }]);
    let guest = bench.person(&admin, "Guest", guest).await;
    let nobody = bench.person(&admin, "Nobody", json!([])).await;

    assert_eq!(bench.is_on(&guest).await, json!(false));
    let apps = json!([{ "id": "lamps", "name": "Lamps", "view": true }]);
    assert_eq!(bench.get(&guest, "/api/apps").await.json(), apps);
    assert_eq!(bench.get(&nobody, "/api/apps").await.json(), json!([]));
    assert_eq!(bench.switch(&guest, true).await, StatusCode::FORBIDDEN);
    assert_eq!(bench.get(&nobody, "/api/things").await.json(), json!([]));
    assert_eq!(bench.switch(&nobody, true).await, StatusCode::NOT_FOUND);
    for path in ["/api/plugins", "/api/people", "/api/places", "/api/audit"] {
        assert_eq!(bench.get(&guest, path).await.status, StatusCode::FORBIDDEN);
    }
    let view = "/api/plugins/lamps/view";
    let refused = bench.ask(&nobody, "POST", view, Value::Null).await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
    let opened = bench.ask(&guest, "POST", view, Value::Null).await.json();
    let address = opened["address"].as_str().expect("address").to_owned();
    assert_eq!(bench.get("", &address).await.text(), "Guest false");
}

#[tokio::test]
async fn a_view_never_gets_hold_of_the_portal() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let opened = bench.ask(&admin, "POST", "/api/plugins/lamps/view", Value::Null);
    let opened = opened.await.json();
    let address = opened["address"].as_str().expect("address").to_owned();
    let sent = Request::get(format!("{address}sent"))
        .header(header::COOKIE, &admin)
        .header(header::AUTHORIZATION, "Bearer t")
        .header(
            "x-open-home-caller",
            "{\"person\":\"root\",\"all\":\"manage\"}",
        )
        .body(Body::empty());
    let sent = bench.send(sent.expect("request")).await;
    assert_eq!(sent.text(), "host x-open-home-caller");
    assert_eq!(sent.cookie, "");
    assert!(sent.policy.starts_with("sandbox ") && !sent.policy.contains("same-origin"));

    let picture = bench
        .get(&admin, "/api/plugins/lamps/picture/lamp.svg")
        .await;
    assert_eq!(picture.text(), "<svg/>");
    assert!(picture.policy.starts_with("sandbox "));
    let page = bench.get(&admin, "/api/plugins/lamps/picture/sent").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);

    let wrong = bench.get(&admin, "/plugins/lamps/guess/").await.status;
    assert_eq!(wrong, StatusCode::UNAUTHORIZED);
    bench
        .ask(&admin, "DELETE", "/api/session", Value::Null)
        .await;
    let after = bench.get("", &address).await.status;
    assert_eq!(
        after,
        StatusCode::UNAUTHORIZED,
        "a view ends with its session"
    );
}

#[tokio::test]
async fn a_page_hears_of_a_change_and_numbers_need_the_token() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let request = Request::get("/api/changes")
        .header(header::COOKIE, &admin)
        .body(Body::empty())
        .expect("request");
    let response = bench.router.clone().oneshot(request).await.expect("stream");
    let mut body = response.into_body();
    let mut next = async || {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await;
        let frame = frame.expect("in time").expect("frame").expect("data");
        String::from_utf8(frame.into_data().expect("data").to_vec()).expect("text")
    };
    assert!(next().await.starts_with("event: things\n"));
    bench.switch(&admin, true).await;
    let told = next().await;
    assert!(
        told.starts_with("event: thing\n") && told.contains("\"on\":true"),
        "{told}"
    );

    assert_eq!(
        bench.get(&admin, "/metrics").await.status,
        StatusCode::UNAUTHORIZED
    );
    let request = Request::get("/metrics")
        .header(header::AUTHORIZATION, "Bearer let me see")
        .body(Body::empty());
    let text = bench.send(request.expect("request")).await.text();
    assert!(
        text.contains("open_home_act_seconds_count{plugin=\"lamps\"} 1"),
        "{text}"
    );
    bench.portal.rest().await;
}

#[tokio::test]
async fn a_dashboard_is_kept_for_the_one_who_made_it() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let widget =
        json!({ "id": "a", "kind": "button", "size": "mini", "config": { "title": "Off" } });
    let board = json!({ "id": "other", "name": "Upstairs", "widgets": [widget] });
    let put = bench
        .ask(&admin, "PUT", "/api/boards/upstairs", board)
        .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT);
    let kept = bench.get(&admin, "/api/boards").await.json();
    assert_eq!(kept[0]["id"], "upstairs");
    assert_eq!(kept[0]["widgets"][0]["config"]["title"], "Off");
    let status = bench.get("", "/api/boards").await.status;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_second_step_is_turned_on_asked_for_and_turned_off() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let sure = json!({ "password": PASSWORD });
    let setup = bench
        .ask(&admin, "POST", "/api/protection/codes", sure.clone())
        .await;
    let setup = setup.json();
    let secret = setup["secret"].as_str().expect("secret");
    let wrong = json!({ "pass": setup["pass"], "code": "000" });
    let refused = bench.ask(&admin, "PUT", "/api/protection/codes", wrong);
    assert_eq!(refused.await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let right = json!({ "pass": setup["pass"], "code": code_of(secret) });
    let codes = bench
        .ask(&admin, "PUT", "/api/protection/codes", right)
        .await;
    assert_eq!(codes.status, StatusCode::OK, "{codes:?}");
    let renewed = bench
        .ask(&admin, "POST", "/api/protection/recovery", sure.clone())
        .await
        .json();
    let recovery = renewed[0].clone();

    let who = json!({ "name": "Ala", "password": PASSWORD });
    let halfway = bench.sign_in(who).await;
    assert_eq!((halfway.status, &*halfway.cookie), (StatusCode::OK, ""));
    let pass = halfway.json()["pass"].clone();
    let give = async |code: &Value| {
        let given = json!({ "pass": pass, "code": code });
        bench.ask("", "POST", "/api/session/code", given).await
    };
    let old = give(&codes.json()[0]).await;
    assert_eq!(old.status, StatusCode::FORBIDDEN, "codes from before");
    let entered = give(&recovery).await;
    assert_eq!(entered.status, StatusCode::NO_CONTENT);
    let protection = bench.get(&entered.cookie, "/api/protection").await.json();
    assert_eq!(protection["asksForCode"], true);
    assert_eq!(protection["codesLeft"], 9);
    assert_eq!(protection["otherSessions"], 1);

    let others = "/api/session/others";
    let out = bench.ask(&entered.cookie, "DELETE", others, Value::Null);
    assert_eq!(out.await.status, StatusCode::NO_CONTENT);
    let status = bench.get(&admin, "/api/things").await.status;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let off = bench.ask(&entered.cookie, "DELETE", "/api/protection/codes", sure);
    assert_eq!(off.await.status, StatusCode::NO_CONTENT);
    let protection = bench.get(&entered.cookie, "/api/protection").await.json();
    assert_eq!(protection["asksForCode"], false);
}

#[tokio::test]
async fn a_passkey_is_asked_for_only_at_a_safe_address() {
    let bench = bench().await;
    bench.admin().await;
    for (origin, host, status) in [
        ("https://home.example", "home.example", StatusCode::OK),
        (
            "https://192.168.1.2",
            "192.168.1.2",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let request = Request::post("/api/session/passkey")
            .header(header::ORIGIN, origin)
            .header(header::HOST, host)
            .body(Body::empty());
        let asked = bench.send(request.expect("request")).await;
        assert_eq!(asked.status, status, "{origin}");
    }
}

#[tokio::test]
async fn people_and_roles_are_kept_by_an_administrator() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let ola = bench.person(&admin, "Ola", json!([])).await;
    let people = bench.get(&admin, "/api/people").await.json();
    let names: Vec<_> = people.as_array().expect("people").iter().collect();
    assert_eq!(
        (&names[0]["name"], &names[1]["name"]),
        (&json!("Ala"), &json!("Ola"))
    );
    let path = format!("/api/people/{}", names[1]["id"].as_str().expect("id"));
    let roles = bench.get(&admin, "/api/roles").await.json();
    assert_eq!(roles[0]["id"], "administrator");
    let role = names[1]["role"].as_str().expect("role").to_owned();
    let role_path = format!("/api/roles/{role}");
    let put = async |path: &str, body: Value| bench.ask(&admin, "PUT", path, body).await.status;
    let remove = async |path: &str| bench.ask(&admin, "DELETE", path, Value::Null).await.status;

    let renamed =
        json!({ "name": "Guests", "grants": [{ "on": "area", "area": "Hall", "level": "view" }] });
    assert_eq!(put(&role_path, renamed).await, StatusCode::NO_CONTENT);
    let everything =
        json!({ "name": "Guests", "grants": [{ "on": "everything", "level": "manage" }] });
    assert!(put(&role_path, everything).await.is_client_error());
    assert_eq!(
        remove(&role_path).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "in use"
    );

    let up = json!({ "role": "administrator" });
    assert_eq!(
        put(&format!("{path}/role"), up).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(bench.get(&ola, "/api/people").await.status, StatusCode::OK);
    assert_eq!(remove(&role_path).await, StatusCode::NO_CONTENT);

    let new = json!({ "password": "another long horse" });
    assert_eq!(
        put(&format!("{path}/password"), new).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        bench.get(&ola, "/api/things").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(remove(&path).await, StatusCode::NO_CONTENT);
    assert_eq!(remove(&path).await, StatusCode::NOT_FOUND);

    let change = json!({ "current": PASSWORD, "password": "a brand new horse" });
    assert_eq!(
        put("/api/password", change.clone()).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        put("/api/password", change).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let audit = bench.get(&admin, "/api/audit").await.text();
    for what in [
        "change role",
        "remove role",
        "set password",
        "remove person",
        "change password",
    ] {
        assert!(audit.contains(what), "{what}: {audit}");
    }
    assert!(!audit.contains("horse"), "a password is in the record");
}

#[tokio::test]
async fn places_are_tried_before_they_are_kept_and_the_home_travels() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let ask =
        async |method: &str, path: &str, body: Value| bench.ask(&admin, method, path, body).await;
    let place = |kind: &str, name: &str| {
        let address = bench.directory.path().join(name);
        json!({ "name": "Other", "kind": kind, "address": address })
    };
    for (path, kind, name, shelf) in [
        ("/api/databases", "sqlite", "other.sqlite3", "databases"),
        ("/api/backup-places", "folder", "other", "backupPlaces"),
    ] {
        let wrong = ask("POST", path, place("carrier pigeon", name)).await;
        assert!(wrong.status.is_client_error(), "{wrong:?}");
        let added = ask("POST", path, place(kind, name)).await;
        assert_eq!(added.status, StatusCode::OK, "{added:?}");
        let places = bench.get(&admin, "/api/places").await;
        let text = places.text();
        let all = &places.json()[shelf];
        assert_eq!(all.as_array().map(Vec::len), Some(2), "{text}");
        let id = added.json()["id"].as_str().expect("id").to_owned();
        let gone = ask("DELETE", &format!("{path}/{id}"), Value::Null).await;
        assert_eq!(gone.status, StatusCode::NO_CONTENT);
    }

    bench.person(&admin, "Ola", json!([])).await;
    let archive = bench.get(&admin, "/api/archive").await.body;
    let people = bench.get(&admin, "/api/people").await.json();
    let ola = people[1]["id"].as_str().expect("id");
    ask("DELETE", &format!("/api/people/{ola}"), Value::Null).await;
    let garbage = bench
        .upload(&admin, "/api/archive", b"garbage".to_vec())
        .await;
    assert!(!garbage.status.is_success());
    let brought = bench.upload(&admin, "/api/archive", archive).await;
    assert_eq!(brought.status, StatusCode::NO_CONTENT);
    assert_eq!(bench.get(&admin, "/api/people").await.json(), people);
}

#[tokio::test]
async fn a_plugin_is_switched_off_and_looked_into() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    bench.switch(&admin, true).await;
    let spans = bench.get(&admin, "/api/plugins/lamps/spans").await.json();
    assert!(!spans.as_array().expect("spans").is_empty());
    bench
        .ask(&admin, "POST", "/api/plugins/lamps/backups", Value::Null)
        .await;
    let backups = bench.get(&admin, "/api/plugins/lamps/backups").await.json();
    let name = backups[0]["name"].as_str().expect("name");
    let path = format!("/api/plugins/lamps/backups/{name}");
    let kept = bench.get(&admin, &path).await;
    assert_eq!(kept.status, StatusCode::OK);
    assert!(!kept.body.is_empty());

    let switch = async |enabled: bool| {
        let to = json!({ "enabled": enabled });
        let path = "/api/plugins/lamps/switch";
        bench.ask(&admin, "PUT", path, to).await.status
    };
    assert_eq!(switch(false).await, StatusCode::NO_CONTENT);
    assert!(!bench.switch(&admin, true).await.is_success());
    assert_eq!(switch(true).await, StatusCode::NO_CONTENT);

    let update = bench.ask(&admin, "POST", "/api/plugins/lamps/update", Value::Null);
    let update = update.await;
    assert!(!update.status.is_server_error(), "{update:?}");
    let catalog = bench.get(&admin, "/api/catalog").await;
    assert_eq!(catalog.json(), json!([]), "nobody answers there");
    let source = json!({ "source": "http://127.0.0.1:1/" });
    let refused = bench.ask(&admin, "POST", "/api/packages", source).await;
    assert!(!refused.status.is_success());
    let missing = bench.get(&admin, "/api/plugins/other").await.status;
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(
        bench.get(&admin, "/api/nothing").await.status,
        StatusCode::NOT_FOUND
    );

    let boards =
        async |method: &str, body: Value| bench.ask(&admin, method, "/api/boards/home", body).await;
    let board = json!({ "id": "home", "name": "Home", "widgets": [] });
    assert_eq!(boards("PUT", board).await.status, StatusCode::NO_CONTENT);
    assert_eq!(
        boards("DELETE", Value::Null).await.status,
        StatusCode::NO_CONTENT
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn digest(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

fn lines(parts: &[&str]) -> String {
    parts.join("\n")
}

/// A device with a key of its own. It writes the protocol of `docs/devices.md` by itself.
struct Pocket {
    key: SigningKey,
    nonce: String,
}

impl Pocket {
    fn new(seed: u8) -> Self {
        Self {
            key: SigningKey::from_slice(&[seed; 32]).expect("key"),
            nonce: hex(&[seed.wrapping_add(100); 32]),
        }
    }

    fn public(&self) -> String {
        hex(self.key.verifying_key().to_sec1_point(true).as_bytes())
    }

    fn sign(&self, message: &str) -> String {
        let signature: Signature = self.key.sign(message.as_bytes());
        hex(&signature.to_bytes())
    }

    async fn begin(&self, bench: &Bench) -> Got {
        let commitment = digest(&lines(&["open-home commit 1", &self.public(), &self.nonce]));
        let body = json!({ "commitment": commitment });
        bench.ask("", "POST", "/api/device/pair", body).await
    }

    async fn join(&self, bench: &Bench, begun: &Value, name: &str) -> Got {
        let ticket = begun["ticket"].as_str().expect("ticket");
        let message = lines(&[
            "open-home join 1",
            begun["home"].as_str().expect("home"),
            &digest(ticket),
            &digest(name),
        ]);
        let body = json!({
            "ticket": ticket, "key": self.public(), "nonce": self.nonce,
            "name": name, "signature": self.sign(&message)
        });
        bench.ask("", "PUT", "/api/device/pair", body).await
    }

    fn code(&self, begun: &Value) -> String {
        let home = begun["home"].as_str().expect("home");
        let nonce = begun["nonce"].as_str().expect("nonce");
        let hash = Sha256::digest(
            lines(&["open-home code 1", &self.public(), home, &self.nonce, nonce]).as_bytes(),
        );
        let bits = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) >> 2;
        let symbols = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        (0..6)
            .rev()
            .map(|at| char::from(symbols[((bits >> (5 * at)) & 31) as usize]))
            .collect()
    }

    /// The two requests of a device, with the window of the person open.
    async fn ask_to_join(&self, bench: &Bench, name: &str) -> (Value, String) {
        let begun = self.begin(bench).await;
        assert_eq!(begun.status, StatusCode::OK, "{begun:?}");
        let begun = begun.json();
        let joined = self.join(bench, &begun, name).await;
        assert_eq!(joined.status, StatusCode::NO_CONTENT, "{joined:?}");
        let code = self.code(&begun);
        (begun, code)
    }

    async fn pair(&self, bench: &Bench, cookie: &str, level: &str) -> Value {
        let window = bench.ask(cookie, "POST", "/api/devices/window", Value::Null);
        assert_eq!(window.await.status, StatusCode::OK);
        let (_, code) = self.ask_to_join(bench, "Pocket").await;
        let typed = json!({ "code": code, "level": level, "password": PASSWORD });
        let added = bench.ask(cookie, "POST", "/api/devices", typed).await;
        assert_eq!(added.status, StatusCode::OK, "{added:?}");
        added.json()
    }

    async fn hello(&self, bench: &Bench) -> Value {
        let body = json!({ "nonce": hex(&[7; 32]) });
        let hello = bench.ask("", "POST", "/api/device/hello", body).await;
        assert_eq!(hello.status, StatusCode::OK, "{hello:?}");
        hello.json()
    }

    async fn session(&self, bench: &Bench, hello: &Value) -> Got {
        let home = hello["home"].as_str().expect("home");
        let pass = hello["pass"].as_str().expect("pass");
        let message = lines(&["open-home session 1", home, &digest(pass)]);
        let body = json!({ "key": self.public(), "pass": pass, "signature": self.sign(&message) });
        bench.ask("", "POST", "/api/device/session", body).await
    }

    async fn token(&self, bench: &Bench) -> String {
        let hello = self.hello(bench).await;
        let session = self.session(bench, &hello).await;
        assert_eq!(session.status, StatusCode::OK, "{session:?}");
        session.json()["token"].as_str().expect("token").to_owned()
    }
}

fn is_signed(key: &str, message: &str, signature: &str) -> bool {
    let key = (0..key.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&key[at..at + 2], 16).expect("hex"))
        .collect::<Vec<_>>();
    let signature = (0..signature.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&signature[at..at + 2], 16).expect("hex"))
        .collect::<Vec<_>>();
    let key = VerifyingKey::from_sec1_bytes(&key).expect("key");
    let signature = Signature::from_slice(&signature).expect("signature");
    key.verify(message.as_bytes(), &signature).is_ok()
}

fn said(got: &Got) -> String {
    got.json()["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn a_device_pairs_by_a_code_and_plays_the_whole_way() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let pocket = Pocket::new(1);

    let closed = pocket.begin(&bench).await;
    assert_eq!(closed.status, StatusCode::FORBIDDEN);
    assert_eq!(said(&closed), "nobody is adding a device");
    let window = bench
        .ask(&admin, "POST", "/api/devices/window", Value::Null)
        .await;
    assert_eq!(window.status, StatusCode::OK);
    assert!(window.json()["until"].as_i64().expect("until") > 0);

    let begun = pocket.begin(&bench).await.json();
    let leaves = begun["certificates"].as_str().expect("certificates");
    assert!(leaves.split(',').count() == 2 && leaves.split(',').all(|one| one.len() == 64));
    let commitment = digest(&lines(&[
        "open-home commit 1",
        &pocket.public(),
        &pocket.nonce,
    ]));
    let message = lines(&[
        "open-home pair 1",
        &commitment,
        begun["nonce"].as_str().expect("nonce"),
        leaves,
        &digest(begun["ticket"].as_str().expect("ticket")),
    ]);
    let home = begun["home"].as_str().expect("home");
    assert!(is_signed(
        home,
        &message,
        begun["signature"].as_str().expect("signature")
    ));
    let joined = pocket.join(&bench, &begun, "Pocket").await;
    assert_eq!(joined.status, StatusCode::NO_CONTENT, "{joined:?}");
    assert_eq!(bench.get(&admin, "/api/devices").await.json(), json!([]));

    let typed = json!({ "code": pocket.code(&begun), "level": "control", "password": PASSWORD });
    let added = bench.ask(&admin, "POST", "/api/devices", typed).await;
    assert_eq!(added.status, StatusCode::OK, "{added:?}");
    let added = added.json();
    assert_eq!(
        (&added["name"], &added["level"]),
        (&json!("Pocket"), &json!("control"))
    );
    let listed = bench.get(&admin, "/api/devices").await.json();
    assert_eq!(listed[0]["id"], added["id"]);
    assert!(!listed.to_string().contains(&pocket.public()));
    assert_eq!(
        pocket.begin(&bench).await.status,
        StatusCode::FORBIDDEN,
        "the window closed"
    );

    let hello = pocket.hello(&bench).await;
    let message = lines(&[
        "open-home hello 1",
        &hex(&[7; 32]),
        hello["certificates"].as_str().expect("certificates"),
        &digest(hello["pass"].as_str().expect("pass")),
    ]);
    assert!(is_signed(
        home,
        &message,
        hello["signature"].as_str().expect("signature")
    ));
    let session = pocket.session(&bench, &hello).await;
    assert_eq!(session.status, StatusCode::OK, "{session:?}");
    let session = session.json();
    assert_eq!(
        (&session["seconds"], &session["name"], &session["person"]),
        (&json!(3600), &json!("Pocket"), &json!("Ala"))
    );
    let token = session["token"].as_str().expect("token").to_owned();

    let me = bench
        .device(&token, "GET", "/api/device", Value::Null)
        .await
        .json();
    assert_eq!(
        (&me["name"], &me["person"], &me["level"]),
        (&json!("Pocket"), &json!("Ala"), &json!("control"))
    );
    let things = bench
        .device(&token, "GET", "/api/things", Value::Null)
        .await;
    assert_eq!(things.json()[0]["thing"]["id"], "lamp");
    assert_eq!(things.json()[0]["level"], "control");
    let act = json!({
        "plugin": "lamps", "thing": "lamp", "do": { "write": { "property": "on", "value": true } }
    });
    let acted = bench.device(&token, "POST", "/api/act", act).await;
    assert_eq!(acted.status, StatusCode::OK, "{acted:?}");
    assert_eq!(bench.is_on(&admin).await, json!(true));

    let request = Request::get("/api/changes")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .expect("request");
    let response = bench.router.clone().oneshot(request).await.expect("stream");
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let mut next = async || {
        let frame = tokio::time::timeout(Duration::from_secs(60), body.frame()).await;
        frame.expect("in time").map(|frame| frame.expect("frame"))
    };
    let first = next().await.expect("first").into_data().expect("data");
    assert!(String::from_utf8_lossy(&first).starts_with("event: things\n"));

    tokio::time::sleep(Duration::from_millis(100)).await;
    let audit = bench.get(&admin, "/api/audit").await.text();
    assert!(audit.contains("Ala \u{b7} Pocket"), "{audit}");
    assert!(audit.contains("\"add device\""), "{audit}");
    assert!(audit.contains("Pocket (control)"), "{audit}");
    let secrets = [
        pocket.public(),
        token.clone(),
        pocket.code(&begun),
        hello["pass"].to_string(),
    ];
    for secret in secrets {
        let secret = secret.trim_matches('"');
        assert!(!audit.contains(secret), "{secret} is in the audit");
    }
    let ticket = begun["ticket"].as_str().expect("ticket");
    assert!(!audit.contains(ticket) && !audit.contains(&pocket.nonce));

    let id = added["id"].as_str().expect("id");
    let removed = bench
        .ask(&admin, "DELETE", &format!("/api/devices/{id}"), Value::Null)
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let after = bench
        .device(&token, "GET", "/api/things", Value::Null)
        .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
    tokio::time::pause();
    loop {
        let more = next().await;
        if more.is_none() {
            break;
        }
    }
    let again = pocket.hello(&bench).await;
    let refused = pocket.session(&bench, &again).await;
    assert_eq!(
        (refused.status, said(&refused)),
        (StatusCode::FORBIDDEN, "not paired".to_owned())
    );
    bench.portal.rest().await;
}

#[tokio::test]
async fn the_stream_of_a_removed_device_ends_though_a_plugin_sends_events_all_the_time() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let pocket = Pocket::new(1);
    let added = pocket.pair(&bench, &admin, "control").await;
    let token = pocket.token(&bench).await;
    let request = Request::get("/api/changes")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .expect("request");
    let response = bench.router.clone().oneshot(request).await.expect("stream");
    let mut body = response.into_body();
    let first = body.frame().await.expect("first").expect("frame");
    assert!(first.into_data().is_ok());

    let storm = json!({ "plugin": "lamps", "thing": "lamp", "do": { "call": { "action": "storm", "input": null } } });
    let started = bench.ask(&admin, "POST", "/api/act", storm).await;
    assert_eq!(started.status, StatusCode::OK, "{started:?}");
    let id = added["id"].as_str().expect("id");
    let removed = bench
        .ask(&admin, "DELETE", &format!("/api/devices/{id}"), Value::Null)
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let ended = tokio::time::timeout(Duration::from_secs(40), async {
        while body.frame().await.is_some() {}
    });
    assert!(ended.await.is_ok(), "the stream is still open");
    bench.portal.rest().await;
}

#[tokio::test]
async fn a_stream_ends_at_once_when_its_device_or_its_session_is_removed() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let pocket = Pocket::new(1);
    let added = pocket.pair(&bench, &admin, "control").await;
    let token = format!("Bearer {}", pocket.token(&bench).await);
    let open = async |name: header::HeaderName, value: &str| {
        let request = Request::get("/api/changes").header(name, value);
        let request = request.body(Body::empty()).expect("request");
        let response = bench.router.clone().oneshot(request).await.expect("stream");
        let mut body = response.into_body();
        body.frame().await.expect("first").expect("frame");
        body
    };
    let ends = async |mut body: Body| {
        let ended = async { while body.frame().await.is_some() {} };
        tokio::time::timeout(Duration::from_secs(3), ended)
            .await
            .is_ok()
    };
    let device = open(header::AUTHORIZATION, &token).await;
    let mut page = open(header::COOKIE, &admin).await;
    let id = added["id"].as_str().expect("id");
    let removed = bench
        .ask(&admin, "DELETE", &format!("/api/devices/{id}"), Value::Null)
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert!(ends(device).await, "the stream of the device is still open");
    let more = tokio::time::timeout(Duration::from_millis(300), page.frame()).await;
    assert!(more.is_err(), "the page of the person goes on");
    let left = bench
        .ask(&admin, "DELETE", "/api/session", Value::Null)
        .await;
    assert!(left.status.is_success(), "{left:?}");
    assert!(ends(page).await, "the stream of the page is still open");
    bench.portal.rest().await;
}

#[tokio::test]
async fn pairing_is_refused_for_everything_that_does_not_fit() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let (pocket, other) = (Pocket::new(1), Pocket::new(2));
    let window = || bench.ask(&admin, "POST", "/api/devices/window", Value::Null);
    let typed = |code: &str, level: &str, password: &str| {
        let body = json!({ "code": code, "level": level, "password": password });
        bench.ask(&admin, "POST", "/api/devices", body)
    };
    assert_eq!(
        typed("ABCDEF", "view", PASSWORD).await.status,
        StatusCode::FORBIDDEN
    );
    let no_session = bench
        .ask("", "POST", "/api/devices/window", Value::Null)
        .await;
    assert_eq!(no_session.status, StatusCode::UNAUTHORIZED);
    window().await;

    let begun = pocket.begin(&bench).await.json();
    let joined = pocket.join(&bench, &begun, "Pocket").await;
    assert_eq!(joined.status, StatusCode::NO_CONTENT);
    let again = pocket.join(&bench, &begun, "Pocket").await;
    assert_eq!(
        (again.status, said(&again)),
        (
            StatusCode::FORBIDDEN,
            "this took too long, start again".to_owned()
        )
    );
    let code = pocket.code(&begun);
    assert_eq!(
        typed(&code, "manage", PASSWORD).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        typed(&code, "root", PASSWORD).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let wrong = typed(&code, "view", "wrong password").await;
    assert_eq!(
        (wrong.status, said(&wrong)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "wrong current password".to_owned()
        )
    );
    let miss = if code.starts_with('0') { "1" } else { "0" };
    let miss = typed(&format!("{miss}{}", &code[1..]), "view", PASSWORD).await;
    assert_eq!(
        (miss.status, said(&miss)),
        (StatusCode::FORBIDDEN, "this code is not right".to_owned())
    );

    let begun = other.begin(&bench).await.json();
    let name = other.join(&bench, &begun, "Pocket\u{202e}").await;
    assert_eq!(name.status, StatusCode::UNPROCESSABLE_ENTITY);
    let stolen = pocket.join(&bench, &begun, "Pocket").await;
    assert_eq!(
        stolen.status,
        StatusCode::FORBIDDEN,
        "a ticket is for the key that committed"
    );
    let wrong = bench
        .ask(
            "",
            "PUT",
            "/api/device/pair",
            json!({
                "ticket": begun["ticket"], "key": other.public(), "nonce": other.nonce,
                "name": "Other", "signature": other.sign("not the text")
            }),
        )
        .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN, "a wrong signature");
    let fresh = bench
        .ask(
            "",
            "PUT",
            "/api/device/pair",
            json!({
                "ticket": "00", "key": other.public(), "nonce": other.nonce,
                "name": "Other", "signature": "00".repeat(64)
            }),
        )
        .await;
    assert_eq!(
        fresh.status,
        StatusCode::FORBIDDEN,
        "a ticket that is not one"
    );
    let bad = bench
        .ask(
            "",
            "POST",
            "/api/device/pair",
            json!({ "commitment": "zz" }),
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad = bench
        .ask("", "POST", "/api/device/pair", json!({ "nothing": 1 }))
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, code) = other.ask_to_join(&bench, "Other").await;
    let added = typed(&code, "view", PASSWORD).await;
    assert_eq!(added.status, StatusCode::OK, "{added:?}");
    window().await;
    let begun = other.begin(&bench).await.json();
    let known = other.join(&bench, &begun, "Other").await;
    assert_eq!(known.status, StatusCode::FORBIDDEN, "a key that is known");

    let stranger = Pocket::new(3);
    let hello = stranger.hello(&bench).await;
    let unknown = stranger.session(&bench, &hello).await;
    assert_eq!(
        (unknown.status, said(&unknown)),
        (StatusCode::FORBIDDEN, "not paired".to_owned())
    );
    let hello = other.hello(&bench).await;
    let first = other.session(&bench, &hello).await;
    assert_eq!(first.status, StatusCode::OK);
    let twice = other.session(&bench, &hello).await;
    assert_eq!(
        (twice.status, said(&twice)),
        (
            StatusCode::FORBIDDEN,
            "this took too long, start again".to_owned()
        )
    );
    let nonce = bench
        .ask("", "POST", "/api/device/hello", json!({ "nonce": "00" }))
        .await;
    assert_eq!(nonce.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn at_most_sixteen_tickets_are_given_in_five_minutes_whatever_the_window_does() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let pocket = Pocket::new(1);
    let window =
        |method: &'static str| bench.ask(&admin, method, "/api/devices/window", Value::Null);
    window("POST").await;
    for _ in 0..16 {
        assert_eq!(pocket.begin(&bench).await.status, StatusCode::OK);
    }
    let again = "too many devices ask, try again later".to_owned();
    let last = pocket.begin(&bench).await;
    assert_eq!(
        (last.status, said(&last)),
        (StatusCode::FORBIDDEN, again.clone())
    );
    window("DELETE").await;
    assert_eq!(pocket.begin(&bench).await.status, StatusCode::FORBIDDEN);
    window("POST").await;
    let reopened = pocket.begin(&bench).await;
    assert_eq!(
        (reopened.status, said(&reopened)),
        (StatusCode::FORBIDDEN, again),
        "closing and opening is no new start"
    );
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(301)).await;
    assert_eq!(pocket.begin(&bench).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_device_gets_in_only_where_devices_may_and_only_with_its_own_header() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let pocket = Pocket::new(1);
    pocket.pair(&bench, &admin, "control").await;
    let token = pocket.token(&bench).await;

    let all = [
        ("GET", "/api/state"),
        ("GET", "/api/protection"),
        ("POST", "/api/protection/codes"),
        ("PUT", "/api/password"),
        ("DELETE", "/api/session"),
        ("DELETE", "/api/session/others"),
        ("PUT", "/api/language"),
        ("GET", "/api/apps"),
        ("GET", "/api/boards"),
        ("PUT", "/api/boards/home"),
        ("GET", "/api/devices"),
        ("POST", "/api/devices/window"),
        ("POST", "/api/devices"),
        ("DELETE", "/api/devices/window"),
        ("DELETE", "/api/devices/any"),
        ("GET", "/api/catalog"),
        ("GET", "/api/plugins"),
        ("GET", "/api/people"),
        ("POST", "/api/people"),
        ("GET", "/api/roles"),
        ("GET", "/api/places"),
        ("GET", "/api/certificate"),
        ("POST", "/api/certificate"),
        ("GET", "/api/archive"),
        ("POST", "/api/archive"),
        ("GET", "/api/audit"),
    ];
    for (method, path) in all {
        let got = bench.device(&token, method, path, json!({})).await;
        let is_state = path == "/api/state";
        let expected = if is_state {
            StatusCode::OK
        } else {
            StatusCode::UNAUTHORIZED
        };
        assert_eq!(got.status, expected, "{method} {path}");
    }
    let words = json!({ "language": "pl", "words": {} });
    let words = bench.device(&token, "POST", "/api/words", words).await;
    assert_eq!(words.status, StatusCode::OK, "words are the one more route");
    let state = bench
        .device(&token, "GET", "/api/state", Value::Null)
        .await
        .json();
    assert_eq!(state["me"], Value::Null);

    let beside = |auth: &'static str| {
        let request = Request::get("/api/things")
            .header(header::COOKIE, &admin)
            .header(header::AUTHORIZATION, auth)
            .body(Body::empty());
        bench.send(request.expect("request"))
    };
    assert_eq!(
        beside("Bearer nonsense").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        beside("Basic QWxhOnNlY3JldA==").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        beside("bearer lower").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        bench.get(&admin, "/api/things").await.status,
        StatusCode::OK
    );
    for path in ["/api/device", "/api/devices/x"] {
        let by_cookie = bench.get(&admin, path).await.status;
        assert_ne!(by_cookie, StatusCode::OK, "a person is no device at {path}");
    }
    assert_eq!(
        bench.get(&admin, "/api/device").await.status,
        StatusCode::UNAUTHORIZED
    );
    let leave = bench
        .device(&token, "DELETE", "/api/device", Value::Null)
        .await;
    assert_eq!(leave.status, StatusCode::NO_CONTENT);
    let gone = bench
        .device(&token, "GET", "/api/device", Value::Null)
        .await;
    assert_eq!(gone.status, StatusCode::UNAUTHORIZED);
    assert_eq!(bench.get(&admin, "/api/devices").await.json(), json!([]));
}

#[tokio::test]
async fn bodies_of_devices_have_four_kilobytes_at_most() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench
        .ask(&admin, "POST", "/api/devices/window", Value::Null)
        .await;
    let long = "a".repeat(4 * 1024);
    for (method, path) in [
        ("POST", "/api/device/pair"),
        ("PUT", "/api/device/pair"),
        ("POST", "/api/device/hello"),
        ("POST", "/api/device/session"),
    ] {
        let body = json!({ "commitment": long, "nonce": long, "key": long, "pass": long });
        let got = bench.ask("", method, path, body).await;
        assert_eq!(got.status, StatusCode::PAYLOAD_TOO_LARGE, "{method} {path}");
    }
    let small = bench
        .ask(
            "",
            "POST",
            "/api/device/pair",
            json!({ "commitment": "00" }),
        )
        .await;
    assert_eq!(small.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_new_password_and_the_role_of_a_person_reach_their_devices_at_once() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let everything = json!([{ "on": "everything", "level": "control" }]);
    let ola = bench.person(&admin, "Ola", everything).await;
    let pocket = Pocket::new(1);
    pocket.pair(&bench, &ola, "control").await;
    let token = pocket.token(&bench).await;
    let act = json!({
        "plugin": "lamps", "thing": "lamp", "do": { "write": { "property": "on", "value": true } }
    });
    let acted = bench.device(&token, "POST", "/api/act", act.clone()).await;
    assert_eq!(acted.status, StatusCode::OK, "{acted:?}");

    let people = bench.get(&admin, "/api/people").await.json();
    let ola_id = people
        .as_array()
        .expect("people")
        .iter()
        .find(|one| one["name"] == "Ola");
    let role = ola_id.expect("Ola")["role"]
        .as_str()
        .expect("role")
        .to_owned();
    let view = json!({ "name": "Ola", "grants": [{ "on": "everything", "level": "view" }] });
    let changed = bench
        .ask(&admin, "PUT", &format!("/api/roles/{role}"), view)
        .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT, "{changed:?}");
    let refused = bench.device(&token, "POST", "/api/act", act).await;
    assert_eq!(
        refused.status,
        StatusCode::FORBIDDEN,
        "the role caps the device at once"
    );
    let things = bench
        .device(&token, "GET", "/api/things", Value::Null)
        .await;
    assert_eq!(things.json()[0]["level"], "view");

    let change = json!({ "current": PASSWORD, "password": "another horse staple" });
    let done = bench.ask(&ola, "PUT", "/api/password", change).await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{done:?}");
    let after = bench
        .device(&token, "GET", "/api/things", Value::Null)
        .await;
    assert_eq!(
        after.status,
        StatusCode::UNAUTHORIZED,
        "a new password removes the devices"
    );
    bench.portal.rest().await;
}

#[tokio::test]
async fn a_person_or_a_device_asks_for_the_few_words_it_needs() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let nobody = bench.person(&admin, "Nobody", json!([])).await;
    let ask = async |cookie: &str, body: Value| bench.ask(cookie, "POST", "/api/words", body).await;

    let asked = json!({ "language": "pl", "words": { "lamps": ["Lamp", "Unknown", "Count"] } });
    let said = ask(&admin, asked.clone()).await;
    assert_eq!(said.status, StatusCode::OK, "{said:?}");
    assert_eq!(said.json(), json!({ "lamps": { "Lamp": "Lampa" } }));
    assert_eq!(
        ask(&admin, asked.clone()).await.json(),
        said.json(),
        "again"
    );

    let nothing = json!({ "language": "pl", "words": { "lamps": ["Unknown"], "other": ["Lamp"] } });
    assert_eq!(ask(&admin, nothing).await.json(), json!({}));
    let english = json!({ "language": "en", "words": { "lamps": ["Lamp"] } });
    assert_eq!(ask(&admin, english).await.json(), json!({}));
    assert_eq!(
        ask(&nobody, asked.clone()).await.json(),
        json!({}),
        "out of reach"
    );
    assert_eq!(
        ask("", asked.clone()).await.status,
        StatusCode::UNAUTHORIZED
    );

    for language in ["de", "fr", "sv"] {
        let body = json!({ "language": language, "words": { "lamps": ["Lamp"] } });
        assert_eq!(ask(&admin, body).await.json(), json!({}), "{language}");
    }
    for language in [
        "../sent",
        "..",
        "pl/../de",
        "PL",
        "pl-PL",
        "",
        "pl.json?x",
        "%2e%2e",
    ] {
        let body = json!({ "language": language, "words": { "lamps": ["Lamp"] } });
        let got = ask(&admin, body).await;
        assert_eq!(got.status, StatusCode::UNPROCESSABLE_ENTITY, "{language}");
    }
    let wrong = ask(&admin, json!({ "language": "pl" })).await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    let named = json!({ "language": "pl", "words": { "../lamps": ["Lamp"], "Lamps": ["Lamp"] } });
    assert_eq!(ask(&admin, named).await.json(), json!({}));

    let pocket = Pocket::new(1);
    pocket.pair(&bench, &admin, "view").await;
    let token = pocket.token(&bench).await;
    let by_device = bench.device(&token, "POST", "/api/words", asked).await;
    assert_eq!(by_device.json(), json!({ "lamps": { "Lamp": "Lampa" } }));
    let long = json!({ "language": "pl", "words": { "lamps": ["a".repeat(4 * 1024)] } });
    let too_long = bench
        .device(&token, "POST", "/api/words", long.clone())
        .await;
    assert_eq!(too_long.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        ask(&admin, long).await.status,
        StatusCode::OK,
        "a person has more"
    );
    let huge = json!({ "language": "pl", "words": { "lamps": ["a".repeat(64 * 1024)] } });
    assert_eq!(
        ask(&admin, huge).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[tokio::test]
async fn a_plugin_that_is_off_or_silent_has_no_words() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let ask = async |language: &str| {
        let body = json!({ "language": language, "words": { "lamps": ["Lamp"] } });
        bench.ask(&admin, "POST", "/api/words", body).await
    };
    let before = std::time::Instant::now();
    assert_eq!(ask("es").await.json(), json!({}));
    assert!(before.elapsed() >= Duration::from_secs(5), "it waited");
    assert!(before.elapsed() < Duration::from_secs(15), "and no longer");

    let before = std::time::Instant::now();
    assert_eq!(ask("es").await.json(), json!({}));
    assert!(
        before.elapsed() < Duration::from_secs(2),
        "silence is not asked again at once"
    );

    let said = ask("pl").await.json();
    assert_eq!(said, json!({ "lamps": { "Lamp": "Lampa" } }));
    let switch = async |enabled: bool| {
        let to = json!({ "enabled": enabled });
        let switched = bench.ask(&admin, "PUT", "/api/plugins/lamps/switch", to);
        assert_eq!(switched.await.status, StatusCode::NO_CONTENT);
    };
    switch(false).await;
    assert_eq!(ask("fr").await.json(), json!({}));
    assert_eq!(ask("pl").await.json(), json!({}), "not from memory either");
    switch(true).await;
    assert_eq!(ask("pl").await.json(), said);
}

#[tokio::test]
async fn words_are_read_once_and_do_not_outlive_the_start_of_their_plugin() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let ask = async |language: &str| {
        let body = json!({ "language": language, "words": { "lamps": ["Lamp"] } });
        let got = bench.ask(&admin, "POST", "/api/words", body).await;
        got.json()["lamps"]["Lamp"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    let (one, two) = tokio::join!(ask("it"), ask("it"));
    assert!(one.ends_with("-1"), "{one}");
    assert_eq!(one, two, "one read for both");
    assert_eq!(ask("it").await, one, "and kept");

    let switch = async |enabled: bool| {
        let to = json!({ "enabled": enabled });
        bench
            .ask(&admin, "PUT", "/api/plugins/lamps/switch", to)
            .await
    };
    switch(false).await;
    switch(true).await;
    let again = ask("it").await;
    assert!(again.ends_with("-1") && again != one, "{one} {again}");

    let gone = bench.ask(&admin, "DELETE", "/api/plugins/lamps", Value::Null);
    assert_eq!(gone.await.status, StatusCode::NO_CONTENT);
    assert_eq!(ask("it").await, "");
    bench.install(&admin).await;
    let installed = ask("it").await;
    assert!(
        installed.ends_with("-1") && installed != again,
        "{again} {installed}"
    );
}

#[tokio::test]
async fn words_are_asked_for_from_this_site_only() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let body = json!({ "language": "pl", "words": { "lamps": ["Lamp"] } });
    for (site, status) in [
        ("cross-site", StatusCode::FORBIDDEN),
        ("same-origin", StatusCode::OK),
    ] {
        let request = Request::post("/api/words")
            .header(header::COOKIE, &admin)
            .header("sec-fetch-site", site)
            .body(Body::from(body.to_string()));
        let got = bench.send(request.expect("request")).await;
        assert_eq!(got.status, status, "{site}");
    }
}

#[tokio::test]
async fn nobody_waits_longer_than_five_seconds_for_words_because_of_others() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let ask = async |language: &str| {
        let body = json!({ "language": language, "words": { "lamps": ["Lamp"] } });
        bench.ask(&admin, "POST", "/api/words", body).await.json()
    };
    let leaves = tokio::time::timeout(Duration::from_secs(4), ask("es"));
    let waits = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let sent = std::time::Instant::now();
        let said = ask("es").await;
        (said, sent.elapsed())
    };
    let (left, (said, took)) = tokio::join!(leaves, waits);
    assert!(left.is_err(), "the first one went away");
    assert_eq!(said, json!({}));
    assert!(took < Duration::from_millis(5500), "{took:?}");
}

#[tokio::test]
async fn words_are_asked_again_while_a_plugin_starts() {
    let bench = bench().await;
    let admin = bench.admin().await;
    bench.install(&admin).await;
    let ask = async |language: &str| {
        let body = json!({ "language": language, "words": { "lamps": ["Lamp"] } });
        bench.ask(&admin, "POST", "/api/words", body).await.json()
    };
    let switch = async |enabled: bool| {
        let to = json!({ "enabled": enabled });
        bench
            .ask(&admin, "PUT", "/api/plugins/lamps/switch", to)
            .await
    };
    switch(false).await;
    std::fs::write(bench.directory.path().join("files/lamps/slow"), "").expect("marker");
    let starting = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        ask("pl").await
    };
    let (switched, early) = tokio::join!(switch(true), starting);
    assert_eq!(switched.status, StatusCode::NO_CONTENT);
    assert_eq!(early, json!({}), "it was not up yet");
    let said = json!({ "lamps": { "Lamp": "Lampa" } });
    assert_eq!(ask("pl").await, said, "and that was not kept");
}
