//! Errors shown to the user: each variant matches an HTTP code.
use axum::{Json, http::StatusCode, response::{IntoResponse, Response}};
use serde_json::json;

#[derive(Debug, Clone)]
pub enum Errore {
    /// 400: invalid request.
    Dati(String),
    /// 404: doesn't exist, or belongs to another user.
    Assente(String),
    /// 409: the folder changed on the server (UIDVALIDITY).
    Scaduto,
    /// 502: problem with the mail server; the message can be shown as is.
    Server(String),
    /// 502, but temporary (network): can be retried later.
    Rete(String),
    /// 504
    Tempo(String),
    /// Another explicit code.
    Codice(u16, String),
    /// 500: the detail only goes to the log.
    Interno(String),
}
pub type Esito<T> = Result<T, Errore>;

impl std::fmt::Display for Errore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Errore::Scaduto => f.write_str(&tr!("La cartella è cambiata sul server. Ricarica l'elenco.")),
            Errore::Dati(m) | Errore::Assente(m) | Errore::Server(m) | Errore::Rete(m) | Errore::Tempo(m) | Errore::Codice(_, m) | Errore::Interno(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Errore {}

impl IntoResponse for Errore {
    fn into_response(self) -> Response {
        let codice = match &self {
            Errore::Dati(_) => 400,
            Errore::Assente(_) => 404,
            Errore::Scaduto => 409,
            Errore::Server(_) | Errore::Rete(_) => 502,
            Errore::Tempo(_) => 504,
            Errore::Codice(c, _) => *c,
            Errore::Interno(m) => {
                tracing::error!(errore = %m, "richiesta fallita");
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": tr!("Errore interno")}))).into_response();
            }
        };
        let mut corpo = json!({"error": self.to_string()});
        if matches!(self, Errore::Scaduto) {
            corpo["stale"] = true.into();
        }
        (StatusCode::from_u16(codice).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), Json(corpo)).into_response()
    }
}
impl From<rusqlite::Error> for Errore {
    fn from(e: rusqlite::Error) -> Self {
        Errore::Interno(format!("database: {e}"))
    }
}
