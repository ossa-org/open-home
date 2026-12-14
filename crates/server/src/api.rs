use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router, middleware};
use open_home_app::{
    AppLink, AuditEntry, BackupFile, Board, Choices, LogEntry, NewPerson, Offer, Place, PluginView,
    Role, Shown, SignedIn, Span, Unpacked,
};
use open_home_protocol::{Access, Act, Failure, FailureCode, Manifest, PluginId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Server;
use crate::answer::{Answer, finish};
use crate::changes;
use crate::guard::{Admin, Who, cookie, same_site};

const PACKAGE_BYTES: usize = 200 * 1024 * 1024;
const AUDIT_SHOWN: usize = 200;

pub fn routes(server: Server) -> Router {
    Router::new()
        .route("/api/state", get(state))
        .route("/api/settle-in", post(settle_in))
        .route("/api/session", post(sign_in).delete(sign_out))
        .route("/api/password", put(change_password))
        .route("/api/apps", get(apps))
        .route("/api/things", get(things))
        .route("/api/changes", get(changes::follow))
        .route("/api/act", post(act))
        .route("/api/boards", get(boards))
        .route("/api/boards/{board}", put(arrange).delete(clear))
        .route("/api/catalog", get(catalog))
        .route("/api/packages", post(inspect))
        .route("/api/packages/file", post(inspect_file))
        .route("/api/plugins", get(plugins).post(install))
        .route(
            "/api/plugins/{plugin}",
            get(plugin).put(choose).delete(uninstall),
        )
        .route("/api/plugins/{plugin}/update", post(look_for_update))
        .route("/api/plugins/{plugin}/switch", put(switch))
        .route("/api/plugins/{plugin}/lines", get(lines))
        .route("/api/plugins/{plugin}/spans", get(spans))
        .route("/api/plugins/{plugin}/archive", get(archive).post(bring_in))
        .route("/api/plugins/{plugin}/backups", get(backups).post(backup))
        .route(
            "/api/plugins/{plugin}/backups/{name}",
            get(read_backup).post(restore),
        )
        .route("/api/people", get(people).post(add_person))
        .route("/api/people/{person}", delete(remove_person))
        .route("/api/people/{person}/role", put(change_role))
        .route("/api/people/{person}/password", put(set_password))
        .route("/api/roles", get(roles).post(add_role))
        .route("/api/roles/{role}", put(save_role).delete(remove_role))
        .route("/api/places", get(places))
        .route("/api/databases", post(add_database))
        .route("/api/databases/{place}", delete(remove_database))
        .route("/api/backup-places", post(add_backup_place))
        .route("/api/backup-places/{place}", delete(remove_backup_place))
        .route("/api/archive", get(export).post(import))
        .route("/api/audit", get(audit))
        .route("/api/{*rest}", get(nothing))
        .route_layer(middleware::from_fn(same_site))
        .route("/health", get(|| async { "ok" }))
        .route("/metrics", get(metrics))
        .layer(DefaultBodyLimit::max(PACKAGE_BYTES))
        .with_state(server)
}

type Reply<T> = Answer<Json<T>>;

const DONE: StatusCode = StatusCode::NO_CONTENT;

async fn nothing() -> StatusCode {
    StatusCode::NOT_FOUND
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateOfHome {
    settled: bool,
    version: &'static str,
    me: Option<Me>,
}

#[derive(Serialize)]
struct Me {
    id: String,
    name: String,
    admin: bool,
}

async fn state(State(server): State<Server>, who: Result<Who, StatusCode>) -> Json<StateOfHome> {
    Json(StateOfHome {
        settled: !server.portal.people.is_empty(),
        version: env!("CARGO_PKG_VERSION"),
        me: who.ok().map(|Who(who)| Me {
            admin: who.administers(),
            id: who.id,
            name: who.principal.name,
        }),
    })
}

#[derive(Deserialize)]
struct Credentials {
    name: String,
    password: String,
}

async fn settle_in(
    State(server): State<Server>,
    headers: HeaderMap,
    Json(new): Json<Credentials>,
) -> Answer<Response> {
    let token = server.portal.people.settle_in(&new.name, new.password);
    let token = token.await?;
    note(&server, &new.name, "settle in", "open-home", "done");
    Ok((DONE, cookie(&headers, Some(&token))).into_response())
}

async fn sign_in(
    State(server): State<Server>,
    headers: HeaderMap,
    Json(who): Json<Credentials>,
) -> Answer<Response> {
    let token = server.portal.people.sign_in(&who.name, who.password).await;
    let outcome = token.as_ref().map_or("refused", |_| "done");
    let name: String = who.name.chars().take(40).collect();
    note(&server, &name, "sign in", "open-home", outcome);
    Ok((DONE, cookie(&headers, Some(&token?))).into_response())
}

async fn sign_out(
    State(server): State<Server>,
    headers: HeaderMap,
    Who(who): Who,
) -> Answer<Response> {
    server.portal.people.sign_out(&who).await?;
    Ok((DONE, cookie(&headers, None)).into_response())
}

#[derive(Deserialize)]
struct PasswordChange {
    current: String,
    password: String,
}

async fn change_password(
    State(server): State<Server>,
    Who(who): Who,
    Json(change): Json<PasswordChange>,
) -> Answer<StatusCode> {
    let people = &server.portal.people;
    people.confirm(&who.id, change.current).await?;
    people
        .change_password(&who.id, change.password, Some(&who.session))
        .await?;
    note(
        &server,
        &who.principal.name,
        "change password",
        "open-home",
        "done",
    );
    Ok(DONE)
}

async fn apps(State(server): State<Server>, Who(who): Who) -> Json<Vec<AppLink>> {
    Json(server.portal.apps(&who))
}

async fn things(State(server): State<Server>, Who(who): Who) -> Json<Vec<Shown>> {
    Json(server.portal.hub.visible(&who.principal.access))
}

async fn act(State(server): State<Server>, Who(who): Who, Json(act): Json<Act>) -> Reply<Value> {
    let act = act.on_behalf(None, None);
    finish(async move { server.portal.hub.act(&who.principal, act).await })
        .await
        .map(Json)
}

async fn boards(State(server): State<Server>, Who(who): Who) -> Json<Vec<Board>> {
    Json(server.portal.boards.of(&who.id))
}

async fn arrange(
    State(server): State<Server>,
    Who(who): Who,
    Path(id): Path<String>,
    Json(board): Json<Board>,
) -> Answer<StatusCode> {
    let board = Board { id, ..board };
    server.portal.boards.put(&who.id, board).await?;
    Ok(DONE)
}

async fn clear(
    State(server): State<Server>,
    Who(who): Who,
    Path(id): Path<String>,
) -> Answer<StatusCode> {
    server.portal.boards.remove(&who.id, &id).await?;
    Ok(DONE)
}

/// Runs a change of an administrator to its end and puts it on record.
async fn change<T: Send + 'static>(
    server: &Server,
    who: &SignedIn,
    what: &str,
    on: &str,
    work: impl Future<Output = Result<T, Failure>> + Send + 'static,
) -> Answer<T> {
    let done = finish(work).await;
    let outcome = match &done {
        Ok(_) => "done",
        Err(problem) => problem.0.code.name(),
    };
    note(server, &who.principal.name, what, on, outcome);
    done
}

fn note(server: &Server, by: &str, what: &str, on: &str, outcome: &str) {
    server.portal.audit.note(by, what, on, outcome);
}

#[derive(Serialize)]
struct Found {
    ticket: String,
    manifest: Manifest,
    source: Option<String>,
    installed: Option<String>,
}

fn found(server: &Server, unpacked: Unpacked) -> Found {
    let installed = server.portal.plugin(&unpacked.manifest.id).ok();
    Found {
        ticket: unpacked.ticket,
        installed: installed.map(|view| view.record.manifest.version),
        manifest: unpacked.manifest,
        source: unpacked.source,
    }
}

#[derive(Deserialize)]
struct Source {
    source: String,
}

async fn catalog(State(server): State<Server>, _: Admin) -> Json<Vec<Offer>> {
    Json(server.portal.offers().await)
}

async fn inspect(State(server): State<Server>, _: Admin, Json(from): Json<Source>) -> Reply<Found> {
    let unpacked = server.portal.inspect(&from.source).await?;
    Ok(Json(found(&server, unpacked)))
}

async fn inspect_file(State(server): State<Server>, _: Admin, file: Bytes) -> Reply<Found> {
    let unpacked = server.portal.inspect_file(file.into()).await?;
    Ok(Json(found(&server, unpacked)))
}

async fn plugins(State(server): State<Server>, _: Admin) -> Json<Vec<PluginView>> {
    Json(server.portal.plugins())
}

#[derive(Deserialize)]
struct Install {
    ticket: String,
    #[serde(default)]
    choices: Choices,
}

async fn install(
    State(server): State<Server>,
    Admin(who): Admin,
    Json(new): Json<Install>,
) -> Reply<Value> {
    let portal = server.portal.clone();
    let on = portal.waiting(&new.ticket)?.to_string();
    let work = async move { portal.install(&new.ticket, new.choices).await };
    let id = change(&server, &who, "install", &on, work).await?;
    Ok(Json(json!({ "id": id })))
}

async fn plugin(
    State(server): State<Server>,
    _: Admin,
    Path(plugin): Path<PluginId>,
) -> Reply<PluginView> {
    Ok(Json(server.portal.plugin(&plugin)?))
}

async fn choose(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(plugin): Path<PluginId>,
    Json(choices): Json<Choices>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), plugin.to_string());
    let work = async move { portal.choose(&plugin, choices).await };
    change(&server, &who, "change storage", &on, work).await?;
    Ok(DONE)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Uninstall {
    #[serde(default)]
    without_backup: bool,
}

async fn uninstall(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(plugin): Path<PluginId>,
    Query(how): Query<Uninstall>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), plugin.to_string());
    let work = async move { portal.uninstall(&plugin, how.without_backup).await };
    change(&server, &who, "uninstall", &on, work).await?;
    Ok(DONE)
}

async fn look_for_update(
    State(server): State<Server>,
    _: Admin,
    Path(plugin): Path<PluginId>,
) -> Reply<Option<Found>> {
    let update = server.portal.look_for_update(&plugin).await?;
    Ok(Json(update.map(|unpacked| found(&server, unpacked))))
}

#[derive(Deserialize)]
struct Switch {
    enabled: bool,
}

async fn switch(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(plugin): Path<PluginId>,
    Json(to): Json<Switch>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), plugin.to_string());
    let what = if to.enabled {
        "switch on"
    } else {
        "switch off"
    };
    let work = async move { portal.switch(&plugin, to.enabled).await };
    change(&server, &who, what, &on, work).await?;
    Ok(DONE)
}

async fn lines(
    State(server): State<Server>,
    _: Admin,
    Path(plugin): Path<PluginId>,
) -> Json<Vec<LogEntry>> {
    Json(server.portal.lines(&plugin))
}

async fn spans(
    State(server): State<Server>,
    _: Admin,
    Path(plugin): Path<PluginId>,
) -> Json<Vec<Span>> {
    Json(server.portal.meter.spans(Some(&plugin)))
}

fn file(name: &str, bytes: Vec<u8>) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
        (header::CACHE_CONTROL, "no-store".to_owned()),
    ];
    (headers, bytes).into_response()
}

async fn archive(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(plugin): Path<PluginId>,
) -> Answer<Response> {
    let bytes = server.portal.archive(&plugin).await?;
    note(
        &server,
        &who.principal.name,
        "export",
        plugin.as_str(),
        "done",
    );
    Ok(file(&format!("{plugin}.openhome"), bytes))
}

async fn bring_in(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(plugin): Path<PluginId>,
    bytes: Bytes,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), plugin.to_string());
    let work = async move { portal.bring_in(&plugin, &bytes).await };
    change(&server, &who, "import", &on, work).await?;
    Ok(DONE)
}

async fn backups(
    State(server): State<Server>,
    _: Admin,
    Path(plugin): Path<PluginId>,
) -> Reply<Vec<BackupFile>> {
    Ok(Json(server.portal.backups(&plugin).await?))
}

async fn backup(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(plugin): Path<PluginId>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), plugin.to_string());
    let work = async move { portal.backup(&plugin).await };
    change(&server, &who, "back up", &on, work).await?;
    Ok(DONE)
}

async fn read_backup(
    State(server): State<Server>,
    Admin(who): Admin,
    Path((plugin, name)): Path<(PluginId, String)>,
) -> Answer<Response> {
    let bytes = server.portal.read_backup(&plugin, &name).await?;
    note(
        &server,
        &who.principal.name,
        "download backup",
        plugin.as_str(),
        "done",
    );
    Ok(file(&format!("{plugin}-{name}"), bytes))
}

async fn restore(
    State(server): State<Server>,
    Admin(who): Admin,
    Path((plugin, name)): Path<(PluginId, String)>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), plugin.to_string());
    let work = async move { portal.restore(&plugin, &name).await };
    change(&server, &who, "restore", &on, work).await?;
    Ok(DONE)
}

#[derive(Serialize)]
struct PersonView {
    id: String,
    name: String,
    role: String,
}

async fn people(State(server): State<Server>, _: Admin) -> Json<Vec<PersonView>> {
    let mut people: Vec<_> = server
        .portal
        .people
        .all()
        .iter()
        .map(|person| PersonView {
            id: person.id.clone(),
            name: person.name.clone(),
            role: person.role.clone(),
        })
        .collect();
    people.sort_by_key(|person| person.name.to_lowercase());
    Json(people)
}

async fn add_person(
    State(server): State<Server>,
    Admin(who): Admin,
    Json(new): Json<NewPerson>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), new.name.clone());
    let work = async move { portal.people.add(new).await };
    change(&server, &who, "add person", &on, work).await?;
    Ok(DONE)
}

async fn remove_person(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(person): Path<String>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), person.clone());
    let work = async move { portal.remove_person(&person).await };
    change(&server, &who, "remove person", &on, work).await?;
    Ok(DONE)
}

#[derive(Deserialize)]
struct RoleChange {
    role: String,
}

async fn change_role(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(person): Path<String>,
    Json(to): Json<RoleChange>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), person.clone());
    let work = async move { portal.people.change_role(&person, &to.role).await };
    change(&server, &who, "change role", &on, work).await?;
    Ok(DONE)
}

#[derive(Deserialize)]
struct NewPassword {
    password: String,
}

async fn set_password(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(person): Path<String>,
    Json(new): Json<NewPassword>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), person.clone());
    let except = (who.id == person).then(|| who.session.clone());
    let work = async move {
        let people = &portal.people;
        people
            .change_password(&person, new.password, except.as_deref())
            .await
    };
    change(&server, &who, "set password", &on, work).await?;
    Ok(DONE)
}

async fn roles(State(server): State<Server>, _: Admin) -> Json<Vec<Role>> {
    let roles = server.portal.people.roles();
    let mut roles: Vec<_> = roles.iter().map(|role| Role::clone(role)).collect();
    roles.sort_by_key(|role| (role.id != Role::ADMINISTRATOR, role.name.to_lowercase()));
    Json(roles)
}

#[derive(Deserialize)]
struct RoleDraft {
    name: String,
    grants: Access,
}

async fn add_role(
    State(server): State<Server>,
    Admin(who): Admin,
    Json(draft): Json<RoleDraft>,
) -> Reply<Value> {
    let (portal, on) = (server.portal.clone(), draft.name.clone());
    let work = async move {
        portal
            .people
            .save_role(None, &draft.name, draft.grants)
            .await
    };
    let id = change(&server, &who, "add role", &on, work).await?;
    Ok(Json(json!({ "id": id })))
}

async fn save_role(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(role): Path<String>,
    Json(draft): Json<RoleDraft>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), draft.name.clone());
    let work = async move {
        let people = &portal.people;
        people
            .save_role(Some(&role), &draft.name, draft.grants)
            .await
    };
    change(&server, &who, "change role", &on, work).await?;
    Ok(DONE)
}

async fn remove_role(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(role): Path<String>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), role.clone());
    let work = async move { portal.people.remove_role(&role).await };
    change(&server, &who, "remove role", &on, work).await?;
    Ok(DONE)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlacesView {
    databases: Vec<Place>,
    backup_places: Vec<Place>,
    kinds_of_databases: Vec<&'static str>,
    kinds_of_backup_places: Vec<&'static str>,
}

async fn places(State(server): State<Server>, _: Admin) -> Json<PlacesView> {
    let portal = &server.portal;
    Json(PlacesView {
        databases: portal.databases(),
        backup_places: portal.backup_places(),
        kinds_of_databases: portal.kinds_of_databases(),
        kinds_of_backup_places: portal.kinds_of_backup_places(),
    })
}

#[derive(Deserialize)]
struct PlaceDraft {
    name: String,
    kind: String,
    address: String,
}

async fn add_database(
    State(server): State<Server>,
    Admin(who): Admin,
    Json(new): Json<PlaceDraft>,
) -> Reply<Value> {
    let (portal, on) = (server.portal.clone(), new.name.clone());
    let work = async move {
        portal
            .add_database(&new.name, &new.kind, &new.address)
            .await
    };
    let id = change(&server, &who, "add database", &on, work).await?;
    Ok(Json(json!({ "id": id })))
}

async fn remove_database(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(place): Path<String>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), place.clone());
    let work = async move { portal.remove_database(&place).await };
    change(&server, &who, "remove database", &on, work).await?;
    Ok(DONE)
}

async fn add_backup_place(
    State(server): State<Server>,
    Admin(who): Admin,
    Json(new): Json<PlaceDraft>,
) -> Reply<Value> {
    let (portal, on) = (server.portal.clone(), new.name.clone());
    let work = async move {
        portal
            .add_backup_place(&new.name, &new.kind, &new.address)
            .await
    };
    let id = change(&server, &who, "add backup place", &on, work).await?;
    Ok(Json(json!({ "id": id })))
}

async fn remove_backup_place(
    State(server): State<Server>,
    Admin(who): Admin,
    Path(place): Path<String>,
) -> Answer<StatusCode> {
    let (portal, on) = (server.portal.clone(), place.clone());
    let work = async move { portal.remove_backup_place(&place).await };
    change(&server, &who, "remove backup place", &on, work).await?;
    Ok(DONE)
}

async fn export(State(server): State<Server>, Admin(who): Admin) -> Answer<Response> {
    let bytes = server.portal.export().await?;
    note(&server, &who.principal.name, "export", "open-home", "done");
    Ok(file("open-home.openhome", bytes))
}

async fn import(
    State(server): State<Server>,
    Admin(who): Admin,
    bytes: Bytes,
) -> Answer<StatusCode> {
    let portal = server.portal.clone();
    let work = async move { portal.import(&bytes).await };
    change(&server, &who, "import", "open-home", work).await?;
    Ok(DONE)
}

async fn audit(State(server): State<Server>, _: Admin) -> Reply<Vec<AuditEntry>> {
    Ok(Json(server.portal.audit.latest(AUDIT_SHOWN).await?))
}

/// Numbers for Prometheus, with the token from the environment. Without one there is no page.
async fn metrics(State(server): State<Server>, headers: HeaderMap) -> Answer<Response> {
    let hidden = || Failure::new(FailureCode::NotFound, "metrics are switched off");
    let token = server.metrics_token.as_deref().ok_or_else(hidden)?;
    let sent = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    let digest = open_home_app::Secrets::digest;
    if sent.map(digest) != Some(digest(token)) {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    let kind = [(header::CONTENT_TYPE, "text/plain; version=0.0.4")];
    Ok((kind, server.portal.meter.prometheus()).into_response())
}
