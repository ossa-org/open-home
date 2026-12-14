use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use open_home_protocol::{Failure, FailureCode};
use serde_json::json;

/// A failure as an answer, with a code for programs and words for people.
pub struct Problem(pub Failure);

pub type Answer<T> = Result<T, Problem>;

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        Self(failure)
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let Failure { code, message } = self.0;
        let status = match code {
            FailureCode::Unknown | FailureCode::NotFound => StatusCode::NOT_FOUND,
            FailureCode::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
            FailureCode::Refused => StatusCode::FORBIDDEN,
            FailureCode::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            FailureCode::TimedOut => StatusCode::GATEWAY_TIMEOUT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = json!({ "code": code.name(), "message": message });
        (status, Json(body)).into_response()
    }
}

/// Runs something to its end, also when the one who asked has left.
pub async fn finish<T: Send + 'static>(
    work: impl Future<Output = Result<T, Failure>> + Send + 'static,
) -> Answer<T> {
    let done = tokio::spawn(work).await.map_err(Failure::failed)?;
    Ok(done?)
}
