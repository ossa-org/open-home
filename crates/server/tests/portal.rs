//! The whole portal over HTTP, with a plugin that is a real process.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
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
use open_home_plugin::protocol::{Act, Action, Failure, Kind, Level, Property, Thing};
use open_home_plugin::{App, BusDocuments, Home, Settings, view::Person};
use open_home_server::{Config, open, router};
use serde_json::{Value, json};
use sha1::Sha1;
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
            .property("on", Property::on_off().writable(), on);
        self.home.put(&lamp).await.expect("put");
    }
}

#[async_trait::async_trait]
impl App for Lamp {
    async fn act(&self, act: Act) -> Result<Value, Failure> {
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
