use axum::extract::{FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::uri::Authority;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use open_home_app::{Key, Owned, Principal, Seat, SignedIn};

use crate::Server;

const SESSION: &str = "__Host-open-home";
const DEVICE: &str = "__Host-open-home-device";
const SESSION_SECONDS: u32 = 30 * 24 * 60 * 60;
const DEVICE_SECONDS: u32 = 365 * 24 * 60 * 60;

/// Somebody who is signed in.
pub struct Who(pub SignedIn);

/// A person with a browser, or a device with its token, and what they may do. A request with an
/// `Authorization` header is a device or nobody: it never falls back to a cookie.
pub struct Anyone(pub Principal, pub Seat);

/// A device with its token, and nobody else.
pub struct Held(pub Owned);

/// Somebody who manages everything.
pub struct Admin(pub SignedIn);

fn find<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

fn token(headers: &HeaderMap) -> Option<&str> {
    find(headers, SESSION)
}

/// What a device got when somebody signed in on it before.
pub fn device(headers: &HeaderMap) -> Option<&str> {
    find(headers, DEVICE)
}

/// The address of the page that asks, as its browser says it.
pub fn origin(headers: &HeaderMap) -> &str {
    let origin = headers.get(header::ORIGIN);
    origin
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

/// The cookies of somebody who comes in, or the one that ends a session when there is no key. A
/// browser keeps them for this host alone and sends them over HTTPS only.
pub fn cookies(key: Option<&Key>) -> HeaderMap {
    let cookie = |name: &str, value: &str, seconds: u32| {
        let text =
            format!("{name}={value}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={seconds}");
        let value = HeaderValue::from_str(&text).ok();
        value.map(|value| (header::SET_COOKIE, value))
    };
    let all = match key {
        Some(key) => [
            cookie(SESSION, &key.session, SESSION_SECONDS),
            cookie(DEVICE, &key.device, DEVICE_SECONDS),
        ],
        None => [cookie(SESSION, "", 0), None],
    };
    all.into_iter().flatten().collect()
}

impl FromRequestParts<Server> for Who {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, server: &Server) -> Result<Self, StatusCode> {
        token(&parts.headers)
            .and_then(|token| server.portal.people.recognize(token))
            .map(Self)
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

/// The token of a device, if the request brings an `Authorization` header: `Err` when it is not a
/// bearer token or when no device holds it.
fn held(parts: &Parts, server: &Server) -> Option<Result<Owned, StatusCode>> {
    let asked = parts.headers.get(header::AUTHORIZATION)?;
    let token = asked
        .to_str()
        .ok()
        .and_then(|text| text.strip_prefix("Bearer "));
    let owned = token.and_then(|token| server.portal.people.recognize_device(token));
    Some(owned.ok_or(StatusCode::UNAUTHORIZED))
}

impl FromRequestParts<Server> for Anyone {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, server: &Server) -> Result<Self, StatusCode> {
        if let Some(owned) = held(parts, server) {
            let owned = owned?;
            return Ok(Self(owned.principal, owned.seat));
        }
        let Who(who) = Who::from_request_parts(parts, server).await?;
        Ok(Self(who.principal, Seat::Person(who.session)))
    }
}

impl FromRequestParts<Server> for Held {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, server: &Server) -> Result<Self, StatusCode> {
        held(parts, server)
            .unwrap_or(Err(StatusCode::UNAUTHORIZED))
            .map(Self)
    }
}

impl FromRequestParts<Server> for Admin {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, server: &Server) -> Result<Self, StatusCode> {
        let Who(who) = Who::from_request_parts(parts, server).await?;
        if who.administers() {
            return Ok(Self(who));
        }
        let what = format!("{} {}", parts.method, parts.uri.path());
        server
            .portal
            .audit
            .note(&who.principal.name, &what, "open-home", "refused");
        Err(StatusCode::FORBIDDEN)
    }
}

/// Lets only pages of the portal itself change something. The frame of a plugin is another site.
/// HTTP/2 names the host in the address and not in a header.
pub async fn same_site(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let site = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok());
    let own_host = request.uri().authority().map(Authority::as_str);
    let own_host = own_host.or_else(|| text(header::HOST));
    let own = match (site, text(header::ORIGIN)) {
        (Some(site), _) => site == "same-origin" || site == "none",
        (None, Some(origin)) => origin
            .split_once("://")
            .is_some_and(|(_, host)| Some(host) == own_host),
        (None, None) => true,
    };
    if own || request.method() == Method::GET || request.method() == Method::HEAD {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::middleware::from_fn;
    use tower::ServiceExt;

    #[test]
    fn the_right_cookie_is_found_among_others() {
        let headers = |text: &'static str| {
            HeaderMap::from_iter([(header::COOKIE, HeaderValue::from_static(text))])
        };
        let found = headers("a=b; __Host-open-home=t; c=d");
        assert_eq!(token(&found), Some("t"));
        let planted = headers("open-home=t; x__Host-open-home=u; __Host-open-homes=v");
        assert_eq!(token(&planted), None);
    }

    #[tokio::test]
    async fn a_change_comes_from_the_same_host_over_both_versions_of_http() {
        let router = Router::new()
            .fallback(|| async {})
            .layer(from_fn(same_site));
        for (address, host, origin, status) in [
            ("https://nas/x", None, "https://nas", StatusCode::OK),
            ("https://nas/x", None, "https://evil", StatusCode::FORBIDDEN),
            ("/x", Some("nas"), "https://nas", StatusCode::OK),
            ("/x", Some("nas"), "https://evil", StatusCode::FORBIDDEN),
            ("/x", None, "https://nas", StatusCode::FORBIDDEN),
        ] {
            let mut request = Request::post(address).header(header::ORIGIN, origin);
            if let Some(host) = host {
                request = request.header(header::HOST, host);
            }
            let request = request.body(Body::empty()).expect("request");
            let answer = router.clone().oneshot(request).await.expect("answer");
            assert_eq!(answer.status(), status, "{address} {host:?} {origin}");
        }
    }

    #[test]
    fn a_cookie_stays_on_https() {
        let key = Key {
            session: "s".to_owned(),
            device: "d".to_owned(),
        };
        let all = cookies(Some(&key));
        let all: Vec<_> = all.get_all(header::SET_COOKIE).iter().collect();
        assert_eq!(all.len(), 2);
        for cookie in all {
            let cookie = cookie.to_str().expect("text");
            assert!(cookie.starts_with("__Host-open-home"), "{cookie}");
            assert!(cookie.contains("; HttpOnly; Secure; SameSite=Lax; Path=/;"));
        }
    }
}
