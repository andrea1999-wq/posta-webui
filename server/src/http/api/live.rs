//! Live updates: the WebSocket of the pages and the alerts for the apps.
use super::*;

/// The browser always sends Origin: another site can't open this channel with the user's cookies.
pub(super) fn our_origin(a: &App, h: &HeaderMap) -> bool {
    let Some(o) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return false };
    o == a.c.cfg.base.origin().ascii_serialization()
        || a.c.cfg.development
            && url::Url::parse(o).is_ok_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1")))
}
pub(super) async fn ws(State(a): State<App>, Ip(ip): Ip, h: HeaderMap, upgrade: WebSocketUpgrade) -> Outcome<Response> {
    let who = if our_origin(&a, &h) { auth::from_cookie(&a, &h, &ip)? } else { None };
    Ok(upgrade.max_message_size(16 * 1024).on_upgrade(move |s| channel(a, s, who)))
}
pub(super) async fn channel(a: App, mut s: WebSocket, who: Option<(String, crate::db::User)>) {
    let close = || Message::Close(Some(CloseFrame { code: 4401, reason: "unauthorized".into() }));
    let Some((session, u)) = who else {
        let _ = s.send(close()).await;
        return;
    };
    let (n, mut receive) = a.c.connect(&u.id, &session);
    let mut heartbeat = tokio::time::interval(Duration::from_secs(30));
    let _ = s.send(Message::Text(json!({"type": "hello"}).to_string().into())).await;
    loop {
        let m = tokio::select! {
            x = receive.recv() => match x {
                Some(PushMessage::Event(v)) => Message::Text(v.to_string().into()),
                Some(PushMessage::Close) | None => {
                    let _ = s.send(close()).await;
                    break;
                }
            },
            _ = heartbeat.tick() => Message::Ping(Default::default()),
            x = s.recv() => match x {
                Some(Ok(Message::Text(t))) => {
                    if let Ok(v) = serde_json::from_str::<HashMap<String, Value>>(&t)
                        && v.get("type").is_some_and(|t| t == "presence")
                        && let Some(p) = v.get("active").and_then(Value::as_bool)
                    {
                        a.c.set_active(&u.id, n, p)
                    }
                    continue;
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => continue,
            },
        };
        if !matches!(tokio::time::timeout(Duration::from_secs(20), s.send(m)).await, Ok(Ok(()))) {
            break;
        }
    }
    a.c.page_closed(&u.id, n);
}

/// Open channel for the PC and Android apps, where browser notifications don't exist. It only goes through our
/// own server: no Google or Microsoft service knows that mail arrived.
pub(super) struct Connected {
    c: Arc<Hub>,
    user: String,
    n: u64,
}
impl Drop for Connected {
    fn drop(&mut self) {
        self.c.page_closed(&self.user, self.n)
    }
}
#[derive(Deserialize)]
pub(super) struct LiveQuery {
    #[serde(rename = "da")]
    from: Option<i64>,
    #[serde(rename = "battito")]
    heartbeat: Option<u64>,
    /** `1`: also the reminders of the appointments. */
    #[serde(rename = "appuntamenti")]
    appointments: Option<u8>,
}
pub(super) async fn notices(
    State(a): State<App>,
    me: Me,
    h: HeaderMap,
    QueryParams(d): QueryParams<LiveQuery>,
) -> Outcome<Response> {
    // Another site must not be able to open channels with the user's cookies.
    if h.get("x-posta").is_none_or(|v| v != "1") {
        return Err(AppError::Code(403, tr!("Richiesta rifiutata: manca l'intestazione di sicurezza")));
    }
    let (n, receive) = a.c.enter_device(&me.u.id, &me.session, d.from, d.appointments == Some(1))?;
    let here = Connected { c: a.c.clone(), user: me.u.id, n };
    let first = futures::stream::once(async {
        Ok::<_, std::convert::Infallible>(Event::default().event("pronto").data(right_now().to_string()))
    });
    let then = futures::stream::unfold((receive, here), |(mut receive, here)| async move {
        // Session closed: the channel ends and on the next attempt the app gets a 401.
        match receive.recv().await {
            Some(PushMessage::Event(v)) => {
                Some((Ok(Event::default().event("avviso").data(v.to_string())), (receive, here)))
            }
            _ => None,
        }
    });
    Ok(Sse::new(futures::StreamExt::chain(first, then))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(d.heartbeat.unwrap_or(55).clamp(55, 300))))
        .into_response())
}
