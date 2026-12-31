//! What every request goes through: address, body, query, all checked.
use super::*;

pub struct Ip(pub String);
impl FromRequestParts<App> for Ip {
    type Rejection = AppError;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Outcome<Self> {
        let real = p.extensions.get::<ConnectInfo<SocketAddr>>().map_or(String::new(), |c| c.0.ip().to_string());
        // Our proxy wrote the last address; anyone can make up the earlier ones.
        let from_proxy = || {
            p.headers
                .get_all("x-forwarded-for")
                .iter()
                .next_back()?
                .to_str()
                .ok()?
                .rsplit(',')
                .next()?
                .trim()
                .parse::<std::net::IpAddr>()
                .ok()
                .map(|i| i.to_string())
        };
        Ok(Ip(if a.c.cfg.proxy { from_proxy().unwrap_or(real) } else { real }))
    }
}
pub struct JsonBody<T>(pub T);
impl<T: DeserializeOwned> FromRequest<App> for JsonBody<T> {
    type Rejection = AppError;
    async fn from_request(r: Request, a: &App) -> Outcome<Self> {
        Json::<T>::from_request(r, a)
            .await
            .map(|j| JsonBody(j.0))
            .map_err(|e| AppError::Data(tr!("Richiesta non valida: {0}", e.body_text())))
    }
}
pub(super) struct QueryParams<T>(pub(super) T);
impl<T: DeserializeOwned> FromRequestParts<App> for QueryParams<T> {
    type Rejection = AppError;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Outcome<Self> {
        Query::<T>::from_request_parts(p, a)
            .await
            .map(|q| QueryParams(q.0))
            .map_err(|e| AppError::Data(tr!("Richiesta non valida: {0}", e.body_text())))
    }
}
pub fn valid_reference(r: &Ref) -> Outcome<()> {
    let ok = r.uid > 0
        && !r.folder.is_empty()
        && r.folder.len() <= 1000
        && !r.uid_validity.is_empty()
        && r.uid_validity.bytes().all(|c| c.is_ascii_digit());
    ok.then_some(()).ok_or_else(|| AppError::Data(tr!("Messaggio non valido")))
}
