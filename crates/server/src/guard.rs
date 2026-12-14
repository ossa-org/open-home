use axum::extract::{FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use open_home_app::SignedIn;

use crate::Server;

const COOKIE: &str = "open-home";
const COOKIE_SECONDS: i64 = 30 * 24 * 60 * 60;

/// Somebody who is signed in.
pub struct Who(pub SignedIn);

/// Somebody who manages everything.
pub struct Admin(pub SignedIn);

fn token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

/// The cookie for a new session, or the one that ends it when there is no token.
pub fn cookie(headers: &HeaderMap, token: Option<&str>) -> HeaderMap {
    let seconds = if token.is_some() { COOKIE_SECONDS } else { 0 };
    let safe = headers
        .get("x-forwarded-proto")
        .is_some_and(|proto| proto == "https");
    let secure = if safe { "; Secure" } else { "" };
    let text = format!(
        "{COOKIE}={}; HttpOnly; SameSite=Lax; Path=/; Max-Age={seconds}{secure}",
        token.unwrap_or_default()
    );
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(&text) {
        headers.insert(header::SET_COOKIE, value);
    }
    headers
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
pub async fn same_site(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let site = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok());
    let own = match (site, text(header::ORIGIN)) {
        (Some(site), _) => site == "same-origin" || site == "none",
        (None, Some(origin)) => origin
            .split_once("://")
            .is_some_and(|(_, host)| Some(host) == text(header::HOST)),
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

    #[test]
    fn the_right_cookie_is_found_among_others() {
        let headers = |value: &'static str| {
            HeaderMap::from_iter([(header::COOKIE, HeaderValue::from_static(value))])
        };
        assert_eq!(token(&headers("a=1; open-home=t; b=2")), Some("t"));
        assert_eq!(token(&headers("xopen-home=t; open-homes=u")), None);
    }
}
