use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde_json::json;

pub enum AppError {
    Unauthorized,
    Forbidden,
    NotFound(&'static str),
    BadRequest(String),
    Conflict(String),
    TooMany,
    Internal(String),
}
pub type R<T> = Result<T, AppError>;

pub fn bad<T>(m: &str) -> R<T> {
    Err(AppError::BadRequest(m.to_string()))
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Database(d) = &e {
            match d.code().as_deref() {
                Some("23P01") => return AppError::Conflict("That time slot is already booked".into()),
                Some("23505") => return AppError::Conflict("Already exists".into()),
                Some("23503") => return AppError::BadRequest("Referenced record not found".into()),
                Some("23514") => return AppError::BadRequest("Invalid value".into()),
                _ => {}
            }
        }
        if matches!(e, sqlx::Error::RowNotFound) {
            return AppError::NotFound("Not found");
        }
        tracing::error!("database error: {e}");
        AppError::Internal("Internal server error".into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (code, msg) = match self {
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "Authentication required".to_string()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "You do not have permission to do that".to_string()),
            AppError::NotFound(m) => (StatusCode::NOT_FOUND, m.to_string()),
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m),
            AppError::TooMany => (StatusCode::TOO_MANY_REQUESTS, "Too many requests, try again later".to_string()),
            AppError::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, m),
        };
        (code, Json(json!({ "error": msg }))).into_response()
    }
}
