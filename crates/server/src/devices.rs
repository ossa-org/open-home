//! The routes of devices: people add and remove them, and devices pair and sign in with a key.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use open_home_app::{Admitted, Begun, Degrees, DeviceView, Greeting, Joining};
use open_home_protocol::Level;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Server;
use crate::answer::Answer;
use crate::guard::{Held, Who};

const DEVICE_BODY_BYTES: usize = 4 * 1024;
const DONE: StatusCode = StatusCode::NO_CONTENT;

type Reply<T> = Answer<Json<T>>;

pub fn routes() -> Router<Server> {
    let small = DefaultBodyLimit::max(DEVICE_BODY_BYTES);
    Router::new()
        .route("/api/devices", get(list).post(add))
        .route("/api/devices/window", post(open).delete(close))
        .route("/api/devices/{device}", delete(remove))
        .route("/api/device", get(itself).delete(leave).layer(small))
        .route("/api/device/pair", post(begin).put(join).layer(small))
        .route("/api/device/hello", post(hello).layer(small))
        .route("/api/device/session", post(admit).layer(small))
}

fn note(server: &Server, by: &str, what: &str, on: &str, outcome: &str) {
    server.portal.audit.note(by, what, on, outcome);
}

fn level_name(level: Level) -> String {
    match serde_json::to_value(level) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

async fn list(State(server): State<Server>, Who(who): Who) -> Json<Vec<DeviceView>> {
    Json(server.portal.people.devices_of(&who.id))
}

async fn open(State(server): State<Server>, Who(who): Who) -> Json<Value> {
    Json(json!({ "until": server.portal.people.open_window(&who) }))
}

async fn close(State(server): State<Server>, Who(who): Who) -> StatusCode {
    server.portal.people.close_window(&who);
    DONE
}

#[derive(Deserialize)]
struct Typed {
    code: String,
    level: Level,
    password: String,
}

async fn add(
    State(server): State<Server>,
    Who(who): Who,
    Json(typed): Json<Typed>,
) -> Reply<DeviceView> {
    let people = &server.portal.people;
    let added = people
        .add_device(&who, &typed.code, typed.level, typed.password)
        .await;
    let (on, outcome) = match &added {
        Ok(device) => (
            format!("{} ({})", device.name, level_name(device.level)),
            "done",
        ),
        Err(failure) => ("open-home".to_owned(), failure.code.name()),
    };
    note(&server, &who.principal.name, "add device", &on, outcome);
    Ok(Json(added?))
}

async fn remove(
    State(server): State<Server>,
    Who(who): Who,
    Path(device): Path<String>,
) -> Answer<StatusCode> {
    server.portal.people.remove_device(&who, &device).await?;
    note(
        &server,
        &who.principal.name,
        "remove device",
        "open-home",
        "done",
    );
    Ok(DONE)
}

#[derive(Serialize)]
struct Itself {
    id: String,
    name: String,
    person: String,
    level: Level,
    language: Option<String>,
    degrees: Option<Degrees>,
}

async fn itself(Held(owned): Held) -> Json<Itself> {
    Json(Itself {
        id: owned.id,
        name: owned.name,
        person: owned.person,
        level: owned.level,
        language: owned.language,
        degrees: owned.degrees,
    })
}

async fn leave(State(server): State<Server>, Held(owned): Held) -> Answer<StatusCode> {
    server.portal.people.leave(&owned).await?;
    note(
        &server,
        &owned.principal.name,
        "remove device",
        "open-home",
        "done",
    );
    Ok(DONE)
}

#[derive(Deserialize)]
struct Commitment {
    commitment: String,
}

async fn begin(State(server): State<Server>, Json(body): Json<Commitment>) -> Reply<Begun> {
    let certificates = server.portal.certificates.leaves();
    let begun = server
        .portal
        .people
        .begin_pairing(&body.commitment, &certificates);
    Ok(Json(begun?))
}

#[derive(Deserialize)]
struct Join {
    ticket: String,
    key: String,
    nonce: String,
    name: String,
    signature: String,
}

async fn join(State(server): State<Server>, Json(body): Json<Join>) -> Answer<StatusCode> {
    let joining = Joining {
        ticket: &body.ticket,
        key: &body.key,
        nonce: &body.nonce,
        name: &body.name,
        signature: &body.signature,
    };
    server.portal.people.join_pairing(&joining)?;
    Ok(DONE)
}

#[derive(Deserialize)]
struct Nonce {
    nonce: String,
}

async fn hello(State(server): State<Server>, Json(body): Json<Nonce>) -> Reply<Greeting> {
    let certificates = server.portal.certificates.leaves();
    Ok(Json(
        server.portal.people.greet(&body.nonce, &certificates)?,
    ))
}

#[derive(Deserialize)]
struct Signed {
    key: String,
    pass: String,
    signature: String,
}

async fn admit(State(server): State<Server>, Json(body): Json<Signed>) -> Reply<Admitted> {
    let people = &server.portal.people;
    Ok(Json(
        people.admit(&body.key, &body.pass, &body.signature).await?,
    ))
}
