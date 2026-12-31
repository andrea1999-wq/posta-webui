//! Ready-made replies: a name and a text to put in a message being written. Each user has their own; whoever manages the server can share
//! others. The fields are those of the signatures for everybody (office.rs), plus who the message goes to, its subject and the day.
use crate::{
    error::{AppError, Outcome},
    office, sanitize,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_REPLIES: usize = 200;
/// Pictures included.
pub const MAX_HTML: usize = 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReadyReply {
    pub id: String,
    pub name: String,
    pub html: String,
    /// Of a shared one: the addresses and `@domains` it's for. Empty: everybody on this server.
    pub senders: Vec<String>,
}
impl ReadyReply {
    /// It goes back into a page and into messages: the same filters as what is sent.
    pub async fn clean(mut self, id: String) -> Outcome<Self> {
        self.id = id;
        self.name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.name.is_empty() || self.name.chars().count() > 80 {
            return Err(AppError::Data(tr!("Il nome della risposta va da 1 a 80 caratteri")));
        }
        if self.html.len() > MAX_HTML {
            return Err(AppError::Data(tr!("La risposta pesa troppo: al massimo 1 MB. Usa foto più piccole.")));
        }
        let (html, text) = sanitize::outgoing_apart(&self.html).await?;
        if text.trim().is_empty() && !html.contains("<img") {
            return Err(AppError::Data(tr!("Scrivi il testo della risposta")));
        }
        office::known(&html, true)?;
        office::addresses(&mut self.senders)?;
        self.html = html;
        Ok(self)
    }
    pub fn is_for(&self, email: &str) -> bool {
        self.senders.is_empty() || office::listed(&email.to_lowercase(), &self.senders)
    }
}
/// The text for this message. `who`: the details of the writer; a detail of the message that isn't there yet becomes an ellipsis, not a hole.
pub fn text(html: &str, mut who: BTreeMap<String, String>, recipient: &str, subject: &str, today: &str) -> String {
    for (k, v) in [("recipient", recipient), ("subject", subject), ("today", today)] {
        who.insert(k.into(), if v.trim().is_empty() { "…".into() } else { v.trim().into() });
    }
    office::fill(html, &who)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn details_of_the_message() {
        let who: BTreeMap<String, String> = [("name".to_string(), "Anna".to_string())].into();
        assert_eq!(
            text(
                "<p>Ciao {{destinatario}},</p><p>su “{{subject}}”</p><p>{{nome}}<br>{{ruolo}}</p>",
                who,
                "Bruno <B>",
                " ",
                "31.12.2026"
            ),
            "<p>Ciao Bruno &lt;B&gt;,</p><p>su “…”</p><p>Anna<br></p>"
        );
        let shared = ReadyReply { senders: vec!["@example.com".into()], ..Default::default() };
        assert!(
            shared.is_for("Anna@Example.com")
                && !shared.is_for("anna@casa.example")
                && ReadyReply::default().is_for("x@y.example")
        );
    }
}
