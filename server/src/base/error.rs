//! Errors shown to the user: each variant matches an HTTP code.
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug, Clone)]
pub enum AppError {
    /// 400: invalid request.
    Data(String),
    /// 404: doesn't exist, or belongs to another user.
    Missing(String),
    /// 409: the folder changed on the server (UIDVALIDITY).
    Expired,
    /// 502: problem with the mail server; the message can be shown as is.
    Server(String),
    /// 502, but temporary (network): can be retried later.
    Network(String),
    /// 504
    Time(String),
    /// Another explicit code.
    Code(u16, String),
    /// 500: the detail only goes to the log.
    Internal(String),
}
pub type Outcome<T> = Result<T, AppError>;

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Expired => f.write_str(&tr!("La cartella è cambiata sul server. Ricarica l'elenco.")),
            AppError::Data(m)
            | AppError::Missing(m)
            | AppError::Server(m)
            | AppError::Network(m)
            | AppError::Time(m)
            | AppError::Code(_, m)
            | AppError::Internal(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let code = match &self {
            AppError::Data(_) => 400,
            AppError::Missing(_) => 404,
            AppError::Expired => 409,
            AppError::Server(_) | AppError::Network(_) => 502,
            AppError::Time(_) => 504,
            AppError::Code(c, _) => *c,
            AppError::Internal(m) => {
                tracing::error!(error = %m, "richiesta fallita");
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": tr!("Errore interno")})))
                    .into_response();
            }
        };
        let mut body = json!({"error": self.to_string()});
        if matches!(self, AppError::Expired) {
            body["stale"] = true.into();
        }
        (StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), Json(body)).into_response()
    }
}
impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Internal(format!("database: {e}"))
    }
}
