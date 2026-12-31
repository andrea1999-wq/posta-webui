//! Signatures with a name: which one goes under a message, and their plain text for the apps that only know that.
use crate::{
    error::{AppError, Outcome},
    sanitize,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Pictures included.
pub const MAX_HTML: usize = 3 * 1024 * 1024;
pub const MAX_SIGNATURES: usize = 60;
const MAX_NAME: usize = 60;
const MAX_DESIGN: usize = 300 * 1024;
/// What the apps accept as a plain text signature.
const MAX_TEXT: usize = 5000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Signature {
    pub id: String,
    pub name: String,
    pub html: String,
    /// The same without formatting.
    pub text: String,
    /// The only mailbox it is for. `None`: all of them.
    pub account_id: Option<String>,
    /// Not a signature: something to start new ones from.
    pub template: bool,
    /// What it was made with (details, colours, social links), to change it later. Only the page reads it.
    pub design: Value,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    name: String,
    html: String,
    account_id: Option<String>,
    #[serde(default)]
    template: bool,
    #[serde(default)]
    design: Value,
}
impl From<Signature> for Written {
    fn from(s: Signature) -> Self {
        Written { name: s.name, html: s.html, account_id: s.account_id, template: s.template, design: s.design }
    }
}
impl Written {
    pub fn account(&self) -> Option<&str> {
        self.account_id.as_deref()
    }
    /// It goes back into a page and into messages: it passes through the same filters as what is sent.
    pub async fn clean(self, id: String) -> Outcome<Signature> {
        let name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(AppError::Data(tr!("Il nome della firma va da 1 a 60 caratteri")));
        }
        if self.html.len() > MAX_HTML {
            return Err(AppError::Data(tr!("La firma pesa troppo: al massimo 3 MB. Usa foto più piccole.")));
        }
        if self.design.to_string().len() > MAX_DESIGN {
            return Err(AppError::Data(tr!("Le icone caricate pesano troppo: usane di più piccole.")));
        }
        let (html, text) = sanitize::outgoing_apart(&self.html).await?;
        Ok(Signature {
            id,
            name,
            html,
            text: text.trim().to_string(),
            account_id: self.account_id,
            template: self.template,
            design: self.design,
        })
    }
}
/// From when a signature was only text.
pub fn from_text(id: String, name: String, text: &str, account_id: Option<String>) -> Signature {
    Signature {
        id,
        name,
        html: format!("<div>{}</div>", sanitize::escape_text(text.trim()).replace('\n', "<br>")),
        text: text.trim().into(),
        account_id,
        ..Default::default()
    }
}

/// The ids of a mailbox's signatures: empty for none, `None` to do as for all the mailboxes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub fresh: Option<String>,
    /** Replies and forwards. */
    pub reply: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignatureUse {
    /// "-- " above the signature.
    pub line: bool,
    /// How wide the pictures of a signature are kept, in pixels; 0: as they are.
    pub photo: u32,
    /// By mailbox; the empty key is for all of them.
    pub boxes: HashMap<String, Choice>,
}
impl Default for SignatureUse {
    fn default() -> Self {
        SignatureUse { line: true, photo: 800, boxes: HashMap::new() }
    }
}
impl SignatureUse {
    pub fn valid(&self) -> bool {
        let short = |x: &Option<String>| x.as_ref().is_none_or(|x| x.len() <= 64);
        (self.photo == 0 || (100..=4000).contains(&self.photo))
            && self.boxes.len() <= 200
            && self.boxes.iter().all(|(k, c)| k.len() <= 64 && short(&c.fresh) && short(&c.reply))
    }
    /// The signature of new messages. One since deleted, or moved to another mailbox, counts as not chosen.
    pub fn for_new_message<'a>(&self, all: &'a [Signature], account: &str) -> Option<&'a Signature> {
        for id in [account, ""].iter().filter_map(|k| self.boxes.get(*k)?.fresh.as_deref()) {
            if id.is_empty() {
                return None;
            }
            if let Some(s) =
                all.iter().find(|s| s.id == id && !s.template && s.account_id.as_deref().is_none_or(|a| a == account))
            {
                return Some(s);
            }
        }
        None
    }
    /// For the apps: the text for all the mailboxes, and that of those with a different one.
    pub fn texts(&self, all: &[Signature], accounts: &[String]) -> (String, HashMap<String, String>) {
        let text = |k: &str| {
            self.for_new_message(all, k)
                .map_or(String::new(), |s| s.text[..s.text.floor_char_boundary(MAX_TEXT)].to_string())
        };
        let common = text("");
        let own = accounts.iter().map(|k| (k.clone(), text(k))).filter(|(_, t)| *t != common).collect();
        (common, own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn choice(fresh: &str) -> Choice {
        Choice { fresh: Some(fresh.into()), reply: None }
    }
    #[test]
    fn which_signature_and_its_text() {
        let all = [
            from_text("a".into(), "Tutte".into(), "Anna <3\nTorino", None),
            from_text("b".into(), "Lavoro".into(), "Ufficio", Some("work".into())),
            Signature { id: "t".into(), template: true, text: "Modello".into(), ..Default::default() },
        ];
        assert_eq!(all[0].html, "<div>Anna &lt;3<br>Torino</div>");
        let mut u = SignatureUse {
            boxes: [
                ("".into(), choice("a")),
                ("work".into(), choice("b")),
                ("quiet".into(), choice("")),
                ("lost".into(), choice("gone")),
                ("other".into(), choice("b")),
                ("odd".into(), choice("t")),
            ]
            .into(),
            ..Default::default()
        };
        let name = |u: &SignatureUse, k: &str| u.for_new_message(&all, k).map(|s| s.id.clone());
        assert_eq!(
            [
                name(&u, "work"),
                name(&u, "quiet"),
                name(&u, "lost"),
                name(&u, "other"),
                name(&u, "odd"),
                name(&u, "new")
            ],
            [Some("b".into()), None, Some("a".into()), Some("a".into()), Some("a".into()), Some("a".into())]
        );
        let (common, own) = u.texts(&all, &["work".into(), "quiet".into(), "new".into()]);
        assert_eq!(
            (common.as_str(), own),
            ("Anna <3\nTorino", [("work".to_string(), "Ufficio".to_string()), ("quiet".into(), String::new())].into())
        );
        assert!(u.valid());
        u.photo = 20;
        assert!(!u.valid());
    }
}
