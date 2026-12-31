//! Help while writing, and the summary of a long conversation, from the user's own assistant and only through `/mcp`: no model runs here and no key is needed. The page or an app
//! leaves a request; the assistant, which already has the user's permission to prepare drafts, reads it and hands back a text; whoever
//! writes looks at it and decides. Kept in memory only, and for a short time.
use super::*;
use std::{sync::Mutex, time::Instant};

const LASTS: Duration = Duration::from_secs(30 * 60);
const MAX_EACH: usize = 5;
pub const MAX_WRITTEN: usize = 40_000;
const MAX_WISH: usize = 1000;
/// Of a longer conversation, the latest messages.
const MAX_THREAD: usize = 25;
const SCOPE: &str = "mail:draft";

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    /** A reply from nothing, or from a few words. */
    Reply,
    /** The same thing, said better. */
    Improve,
    /** What a conversation says, in short. */
    Summary,
}
#[derive(Clone)]
pub struct Help {
    pub id: String,
    user: String,
    pub account: String,
    pub about: Option<Ref>,
    /** Of a summary: the messages, from the oldest. */
    pub thread: Vec<Ref>,
    pub task: Task,
    pub written: String,
    pub wish: String,
    since: Instant,
    state: &'static str,
    answer: String,
    by: String,
}
impl Help {
    /// The mailboxes whoever reads it must be able to see.
    pub fn boxes(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.account.as_str())
            .chain(self.about.iter().chain(&self.thread).map(|r| r.account_id.as_str()))
    }
}
#[derive(Default)]
pub struct Requests(Mutex<Vec<Help>>);
impl Requests {
    fn update<T>(&self, f: impl FnOnce(&mut Vec<Help>) -> T) -> T {
        let mut l = self.0.lock().unwrap_or_else(|e| e.into_inner());
        l.retain(|h| h.since.elapsed() < LASTS);
        f(&mut l)
    }
    fn add(&self, h: Help) {
        self.update(|l| {
            // The oldest makes room: nobody is waiting for it any more.
            while l.iter().filter(|x| x.user == h.user).count() >= MAX_EACH {
                let i = l.iter().position(|x| x.user == h.user).unwrap_or(0);
                l.remove(i);
            }
            l.push(h);
        });
    }
    fn get(&self, user: &str, id: &str) -> Option<Help> {
        self.update(|l| l.iter().find(|h| h.user == user && h.id == id).cloned())
    }
    fn forget(&self, user: &str, id: &str) {
        self.update(|l| l.retain(|h| h.user != user || h.id != id))
    }
    /// For an assistant: the one asked for, or the latest nobody has answered yet.
    pub fn pick_up(&self, user: &str, id: &str, sees: impl Fn(&Help) -> bool) -> Option<Help> {
        self.update(|l| {
            let h = l
                .iter_mut()
                .rev()
                .find(|h| h.user == user && if id.is_empty() { h.state != "done" } else { h.id == id })
                .filter(|h| sees(h))?;
            if h.state == "waiting" {
                h.state = "read"
            }
            Some(h.clone())
        })
    }
    pub fn answer(&self, user: &str, id: &str, by: &str, text: String, sees: impl Fn(&Help) -> bool) -> bool {
        self.update(|l| {
            let Some(h) = l.iter_mut().find(|h| h.user == user && h.id == id && sees(h)) else { return false };
            (h.state, h.answer, h.by) = ("done", text, by.into());
            true
        })
    }
}

pub(super) fn routes() -> Router<App> {
    Router::new().route("/api/writing-help", post(ask)).route("/api/writing-help/{id}", get(look).delete(cancel))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asked {
    account_id: String,
    task: Task,
    #[serde(default)]
    written: String,
    #[serde(default)]
    wish: String,
    #[serde(default)]
    about: Option<Ref>,
    #[serde(default)]
    thread: Vec<Ref>,
}
async fn ask(State(a): State<App>, me: Me, JsonBody(mut q): JsonBody<Asked>) -> ApiResult {
    let u = &me.u.id;
    if q.written.chars().count() > MAX_WRITTEN || q.wish.chars().count() > MAX_WISH {
        return Err(AppError::Data(tr!("Il testo è troppo lungo")));
    }
    if q.task == Task::Improve && q.written.trim().is_empty() {
        return Err(AppError::Data(tr!("Scrivi prima qualcosa da migliorare")));
    }
    a.c.db.must_own(u, &q.account_id)?;
    if q.task != Task::Summary {
        q.thread.clear()
    } else if q.thread.is_empty() {
        return Err(AppError::Data(tr!("Messaggio non valido")));
    }
    q.thread.drain(..q.thread.len().saturating_sub(MAX_THREAD));
    for r in q.about.iter().chain(&q.thread) {
        valid_reference(r)?;
        a.c.db.must_own(u, &r.account_id)?
    }
    if q.task == Task::Reply && q.about.is_none() && q.wish.trim().is_empty() && q.written.trim().is_empty() {
        return Err(AppError::Data(tr!("Scrivi in due parole che cosa vuoi dire")));
    }
    let h = Help {
        id: crypto::new_id(),
        user: u.clone(),
        account: q.account_id,
        about: q.about,
        thread: q.thread,
        task: q.task,
        written: q.written,
        wish: q.wish.trim().into(),
        since: Instant::now(),
        state: "waiting",
        answer: String::new(),
        by: String::new(),
    };
    // Only the mailboxes its permissions reach: nobody else could read the request.
    let boxes: Vec<&str> = h.boxes().collect();
    let able = a.c.db.tokens(u)?.into_iter().any(|t| {
        t["scopes"].as_array().is_some_and(|s| s.iter().any(|s| s == SCOPE))
            && t["expiresAt"].as_str().and_then(from_iso).is_none_or(|x| x > right_now())
            && t["accounts"].as_array().is_none_or(|l| boxes.iter().all(|b| l.iter().any(|x| x == b)))
    });
    if !able {
        return Err(AppError::Code(
            409,
            tr!(
                "Serve un assistente collegato, che possa preparare bozze per questa casella: si aggiunge in Impostazioni, Assistenti."
            ),
        ));
    }
    let id = h.id.clone();
    let prompt = tr!(
        "Usa il connettore Posta: leggi la richiesta {0} con get_writing_request e consegna il testo con answer_writing_request. Non spedire niente.",
        id
    );
    let url = url::Url::parse_with_params("https://claude.ai/new", [("q", prompt.as_str())])
        .map_err(|e| AppError::Internal(e.to_string()))?;
    a.helps.add(h);
    Ok(Json(json!({"id": id, "prompt": prompt, "url": url.as_str()})))
}
/// `waiting`: nobody has read it; `read`: the assistant is at it; `done`: with the text.
async fn look(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let h = a
        .helps
        .get(&me.u.id, &id)
        .ok_or_else(|| AppError::Missing(tr!("Questa richiesta è scaduta: chiedi di nuovo")))?;
    Ok(Json(json!({"id": h.id, "state": h.state, "text": h.answer, "by": h.by})))
}
async fn cancel(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    a.helps.forget(&me.u.id, &id);
    Ok(Json(json!({"ok": true})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn help(user: &str, id: &str) -> Help {
        Help {
            id: id.into(),
            user: user.into(),
            account: "c".into(),
            about: None,
            thread: vec![],
            task: Task::Reply,
            written: String::new(),
            wish: String::new(),
            since: Instant::now(),
            state: "waiting",
            answer: String::new(),
            by: String::new(),
        }
    }
    #[test]
    fn each_sees_only_their_own() {
        let r = Requests::default();
        for i in 0..7 {
            r.add(help("anna", &i.to_string()))
        }
        r.add(help("bruno", "b"));
        assert!(r.get("anna", "0").is_none() && r.get("anna", "6").is_some() && r.get("anna", "b").is_none());
        assert!(r.pick_up("anna", "b", |_| true).is_none() && r.pick_up("bruno", "", |h| h.account != "c").is_none());
        assert_eq!(r.pick_up("anna", "", |_| true).unwrap().id, "6");
        assert_eq!(r.get("anna", "6").unwrap().state, "read");
        assert!(
            !r.answer("bruno", "6", "Claude", "x".into(), |_| true)
                && r.answer("anna", "6", "Claude", "Ciao".into(), |_| true)
        );
        assert_eq!(
            (r.get("anna", "6").unwrap().answer.as_str(), r.pick_up("anna", "", |_| true).unwrap().id.as_str()),
            ("Ciao", "5")
        );
        r.forget("anna", "6");
        assert!(r.get("anna", "6").is_none());
    }
}
