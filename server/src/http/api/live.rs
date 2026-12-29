//! Live updates: the WebSocket of the pages and the alerts for the apps.
use super::*;

/// The browser always sends Origin: another site can't open this channel with the user's cookies.
pub(super) fn origine_nostra(a: &App, h: &HeaderMap) -> bool {
    let Some(o) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return false };
    o == a.c.cfg.base.origin().ascii_serialization() || a.c.cfg.sviluppo && url::Url::parse(o).is_ok_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1")))
}
pub(super) async fn ws(State(a): State<App>, Ip(ip): Ip, h: HeaderMap, su: WebSocketUpgrade) -> Esito<Response> {
    let chi = if origine_nostra(&a, &h) { auth::da_cookie(&a, &h, &ip)? } else { None };
    Ok(su.max_message_size(16 * 1024).on_upgrade(move |s| canale(a, s, chi)))
}
pub(super) async fn canale(a: App, mut s: WebSocket, chi: Option<(String, crate::db::Utente)>) {
    let chiudi = || Message::Close(Some(CloseFrame { code: 4401, reason: "unauthorized".into() }));
    let Some((sessione, u)) = chi else { let _ = s.send(chiudi()).await; return };
    let (n, mut ricevi) = a.c.entra(&u.id, &sessione);
    let mut battito = tokio::time::interval(Duration::from_secs(30));
    let _ = s.send(Message::Text(json!({"type": "hello"}).to_string().into())).await;
    loop {
        let m = tokio::select! {
            x = ricevi.recv() => match x { Some(Spinta::Evento(v)) => Message::Text(v.to_string().into()), Some(Spinta::Chiudi) | None => { let _ = s.send(chiudi()).await; break } },
            _ = battito.tick() => Message::Ping(Default::default()),
            x = s.recv() => match x {
                Some(Ok(Message::Text(t))) => { if let Ok(v) = serde_json::from_str::<HashMap<String, Value>>(&t) && v.get("type").is_some_and(|t| t == "presence") && let Some(p) = v.get("active").and_then(Value::as_bool) { a.c.presenza(&u.id, n, p) } continue }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => continue,
            },
        };
        if !matches!(tokio::time::timeout(Duration::from_secs(20), s.send(m)).await, Ok(Ok(()))) { break }
    }
    a.c.esce(&u.id, n);
}

/// Open channel for the PC and Android apps, where browser notifications don't exist. It only goes through our
/// own server: no Google or Microsoft service knows that mail arrived.
pub(super) struct Collegata { c: Arc<Centro>, utente: String, n: u64 }
impl Drop for Collegata { fn drop(&mut self) { self.c.esce(&self.utente, self.n) } }
#[derive(Deserialize)]
pub(super) struct DaDove { da: Option<i64>, battito: Option<u64>, /** `1`: also the reminders of the appointments. */ appuntamenti: Option<u8> }
pub(super) async fn avvisi(State(a): State<App>, io: Io, h: HeaderMap, Domanda(d): Domanda<DaDove>) -> Esito<Response> {
    // Another site must not be able to open channels with the user's cookies.
    if h.get("x-posta").is_none_or(|v| v != "1") { return Err(Errore::Codice(403, tr!("Richiesta rifiutata: manca l'intestazione di sicurezza"))) }
    let (n, ricevi) = a.c.entra_dispositivo(&io.u.id, &io.sessione, d.da, d.appuntamenti == Some(1))?;
    let qui = Collegata { c: a.c.clone(), utente: io.u.id, n };
    let primo = futures::stream::once(async { Ok::<_, std::convert::Infallible>(Event::default().event("pronto").data(adesso().to_string())) });
    let poi = futures::stream::unfold((ricevi, qui), |(mut ricevi, qui)| async move {
        // Session closed: the channel ends and on the next attempt the app gets a 401.
        match ricevi.recv().await { Some(Spinta::Evento(v)) => Some((Ok(Event::default().event("avviso").data(v.to_string())), (ricevi, qui))), _ => None }
    });
    Ok(Sse::new(futures::StreamExt::chain(primo, poi)).keep_alive(KeepAlive::new().interval(Duration::from_secs(d.battito.unwrap_or(55).clamp(55, 300)))).into_response())
}
