use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::uri::PathAndQuery;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, Version, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, middleware};
use hyper_util::rt::TokioIo;
use open_home_app::{Principal, Secrets, SignedIn};
use open_home_protocol::{Caller, Failure, FailureCode, PluginId};
use percent_encoding::percent_decode_str;
use tokio::net::UnixStream;

use crate::Server;
use crate::answer::{Answer, Problem};
use crate::guard::{Who, same_site};

const TICKET_LASTS: Duration = Duration::from_secs(12 * 60 * 60);
const TICKETS: usize = 10_000;
const SANDBOX: &str = "sandbox allow-scripts allow-forms allow-downloads allow-modals";
const DROPPED: [HeaderName; 9] = [
    header::COOKIE,
    header::AUTHORIZATION,
    header::CONNECTION,
    header::HOST,
    header::PROXY_AUTHORIZATION,
    header::TE,
    header::TRAILER,
    header::TRANSFER_ENCODING,
    header::UPGRADE,
];

struct Ticket {
    plugin: PluginId,
    session: String,
    since: Instant,
}

/// Addresses of plugin views. Each is good for one plugin, one session and half a day, and opens
/// nothing else, so the code of a plugin never holds anything that opens the portal.
#[derive(Default)]
pub struct Tickets(Mutex<HashMap<String, Ticket>>);

impl Tickets {
    fn give(&self, plugin: PluginId, who: &SignedIn) -> Result<String, Failure> {
        let token = Secrets::token()?;
        let mut tickets = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        tickets.retain(|_, ticket| ticket.since.elapsed() < TICKET_LASTS);
        if tickets.len() >= TICKETS {
            return Err(Failure::new(
                FailureCode::Unavailable,
                "too many open views",
            ));
        }
        tickets.insert(
            token.clone(),
            Ticket {
                plugin,
                session: who.session.clone(),
                since: Instant::now(),
            },
        );
        Ok(token)
    }

    fn session(&self, token: &str, plugin: &PluginId) -> Option<String> {
        let mut tickets = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let ticket = tickets.get_mut(token)?;
        if ticket.plugin != *plugin || ticket.since.elapsed() >= TICKET_LASTS {
            return None;
        }
        ticket.since = Instant::now();
        Some(ticket.session.clone())
    }
}

pub fn routes(server: Server) -> Router {
    Router::new()
        .route("/api/plugins/{plugin}/view", post(open))
        .route("/api/plugins/{plugin}/picture/{*path}", get(picture))
        .route_layer(middleware::from_fn(same_site))
        .route("/plugins/{plugin}/{ticket}/", any(root))
        .route("/plugins/{plugin}/{ticket}/{*path}", any(inside))
        .with_state(server)
}

async fn open(
    State(server): State<Server>,
    Who(who): Who,
    Path(plugin): Path<PluginId>,
) -> Answer<Json<serde_json::Value>> {
    caller(&server, &who.principal, &plugin)?;
    let ticket = server.tickets.give(plugin.clone(), &who)?;
    Ok(Json(
        serde_json::json!({ "address": format!("/plugins/{plugin}/{ticket}/") }),
    ))
}

/// What somebody may do in the view of a plugin, or `NotFound` when they may not open it.
pub(crate) fn caller(
    server: &Server,
    who: &Principal,
    plugin: &PluginId,
) -> Result<Caller, Failure> {
    server
        .portal
        .hub
        .caller(who, plugin)
        .ok_or_else(|| Failure::new(FailureCode::NotFound, "there is no such view"))
}

/// A picture for the home screen. Only pictures come through, so it cannot become a page.
async fn picture(
    State(server): State<Server>,
    Who(who): Who,
    Path((plugin, path)): Path<(PluginId, String)>,
) -> Answer<Response> {
    let caller = caller(&server, &who.principal, &plugin)?;
    let target = target(&path, None)?;
    let request = Request::builder()
        .method(Method::GET)
        .uri(target)
        .body(Body::empty())
        .map_err(Failure::failed)?;
    let mut answer = pass(&server, &plugin, &caller, request).await?;
    let is_picture = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"image/"));
    if !is_picture {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    answer.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok(answer)
}

async fn root(
    server: State<Server>,
    Path((plugin, ticket)): Path<(PluginId, String)>,
    request: Request,
) -> Response {
    show(server, plugin, &ticket, "", request).await
}

async fn inside(
    server: State<Server>,
    Path((plugin, ticket, _)): Path<(PluginId, String, String)>,
    request: Request,
) -> Response {
    let raw = request.uri().path().to_owned();
    let rest = raw.splitn(5, '/').nth(4).unwrap_or_default();
    show(server, plugin, &ticket, rest, request).await
}

async fn show(
    State(server): State<Server>,
    plugin: PluginId,
    ticket: &str,
    rest: &str,
    mut request: Request,
) -> Response {
    if request.method() == Method::OPTIONS {
        return open_to_the_frame(StatusCode::NO_CONTENT.into_response());
    }
    let who = server
        .tickets
        .session(ticket, &plugin)
        .and_then(|session| server.portal.people.by_session(&session));
    let Some(who) = who else {
        return open_to_the_frame(StatusCode::UNAUTHORIZED.into_response());
    };
    let outcome = async {
        let caller = caller(&server, &who.principal, &plugin)?;
        *request.uri_mut() = target(rest, request.uri().query())?;
        pass(&server, &plugin, &caller, request).await
    };
    let answer = outcome.await;
    open_to_the_frame(answer.unwrap_or_else(|failure| Problem(failure).into_response()))
}

/// The path inside the view, when it stays there.
pub(crate) fn target(path: &str, query: Option<&str>) -> Result<Uri, Failure> {
    let wrong = || Failure::new(FailureCode::NotFound, "there is no such page");
    let plain = percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| wrong())?;
    if plain.split(['/', '\\']).any(|part| part == "..") {
        return Err(wrong());
    }
    let query = query.map(|query| format!("?{query}")).unwrap_or_default();
    PathAndQuery::try_from(format!("/{}{query}", path.trim_start_matches('/')))
        .map(Uri::from)
        .map_err(|_| wrong())
}

/// Passes a request to a plugin with the name and the rights of the person, and without anything
/// that opens the portal.
pub(crate) async fn pass(
    server: &Server,
    plugin: &PluginId,
    caller: &Caller,
    mut request: Request,
) -> Result<Response, Failure> {
    let away = |_| Failure::new(FailureCode::Unavailable, "the plugin does not answer");
    *request.version_mut() = Version::HTTP_11;
    let headers = request.headers_mut();
    for name in DROPPED {
        headers.remove(name);
    }
    headers.remove(Caller::HEADER);
    headers.insert(header::HOST, HeaderValue::from_static("plugin"));
    let known = serde_json::to_vec(caller).map_err(Failure::failed)?;
    let known = HeaderValue::from_bytes(&known).map_err(Failure::failed)?;
    headers.insert(Caller::HEADER, known);

    let stream = UnixStream::connect(server.portal.view(plugin)).await;
    let io = TokioIo::new(stream.map_err(away)?);
    let (mut sender, connection) = hyper::client::conn::http1::handshake(io)
        .await
        .map_err(|_| Failure::new(FailureCode::Unavailable, "the plugin does not answer"))?;
    tokio::spawn(connection);
    let answer = sender
        .send_request(request)
        .await
        .map_err(|_| Failure::new(FailureCode::Unavailable, "the plugin does not answer"))?;
    let mut answer = answer.map(Body::new);
    strip(answer.headers_mut());
    Ok(answer)
}

fn strip(headers: &mut HeaderMap) {
    for name in [
        header::SET_COOKIE,
        header::CONNECTION,
        header::TRANSFER_ENCODING,
        header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
        HeaderName::from_static("service-worker-allowed"),
    ] {
        headers.remove(name);
    }
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(SANDBOX),
    );
}

/// The frame of a plugin has no origin of its own, so its pages load only with these headers. The
/// address is what keeps others out.
fn open_to_the_frame(mut answer: Response) -> Response {
    let headers = answer.headers_mut();
    for (name, value) in [
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        (header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type"),
        (
            header::ACCESS_CONTROL_ALLOW_METHODS,
            "GET, POST, PUT, PATCH, DELETE",
        ),
        (header::ACCESS_CONTROL_MAX_AGE, "600"),
        (header::CONTENT_SECURITY_POLICY, SANDBOX),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_in_the_view() {
        for wrong in [
            "../x",
            "a/%2e%2e/x",
            "a/%2E./x",
            "..%5cx",
            "%2e%2e%2fx",
            "%ff",
        ] {
            assert!(target(wrong, None).is_err(), "{wrong}");
        }
        assert_eq!(
            target("a%20b/c.js", Some("v=1")).expect("target"),
            "/a%20b/c.js?v=1"
        );
        assert_eq!(target("//evil/x", None).expect("target"), "/evil/x");
        assert_eq!(target("", None).expect("target"), "/");
    }
}
