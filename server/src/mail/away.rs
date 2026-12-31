//! The automatic answer while someone is away: when it holds, and which messages get one. Written with RFC 3834 in mind: never to lists,
//! programs or another automatic answer, and once to each person. The sending is in alerts/hub/away.rs.
use crate::{
    compose,
    error::{AppError, Outcome},
    message as msg, office,
    types::{Category, MailAddress},
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_OFFICE_AWAY: usize = 500;
/// So that no other program answers it.
pub const MARKS: &str = "Auto-Submitted: auto-replied\r\nX-Auto-Response-Suppress: All\r\n";
/// What is read of each new message: enough to tell whether a person wrote it, to me.
pub const HEAD: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM TO CC SUBJECT MESSAGE-ID REFERENCES REPLY-TO RETURN-PATH LIST-ID LIST-UNSUBSCRIBE LIST-POST PRECEDENCE AUTO-SUBMITTED X-AUTO-RESPONSE-SUPPRESS X-SPAM-FLAG X-LOOP FEEDBACK-ID AUTHENTICATION-RESULTS)]";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Away {
    pub on: bool,
    /// First and last day, `2026-12-31`, where the user is.
    pub from: Option<String>,
    pub until: Option<String>,
    /// Empty: made from the subject of what it answers.
    pub subject: String,
    /// Plain text.
    pub text: String,
    /// The mailboxes it's for. Empty: all of the user's.
    pub accounts: Vec<String>,
}
/// Set by whoever manages the server, for an address: it holds as long as its owner has none of their own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficeAway {
    pub email: String,
    pub away: Away,
}

impl Away {
    pub fn check(&mut self) -> Outcome<()> {
        self.subject = self.subject.split_whitespace().collect::<Vec<_>>().join(" ");
        self.text = self.text.replace("\r\n", "\n").trim().into();
        if self.subject.chars().count() > 200 || self.text.chars().count() > 5000 {
            return Err(AppError::Data(tr!("Il testo è troppo lungo")));
        }
        if self.on && self.text.is_empty() {
            return Err(AppError::Data(tr!("Scrivi il testo della risposta automatica")));
        }
        if self.accounts.len() > 100 || self.accounts.iter().any(|a| a.len() > 64) {
            return Err(AppError::Data(tr!("Richiesta non valida")));
        }
        office::days(&mut self.from, &mut self.until)
    }
    pub fn covers(&self, day: &str) -> bool {
        self.on
            && !self.text.is_empty()
            && self.from.as_deref().is_none_or(|d| d <= day)
            && self.until.as_deref().is_none_or(|d| day <= d)
    }
    /// The same for as long as it's the same absence: correcting the text doesn't answer everybody again.
    pub fn key(&self, whose: &str) -> String {
        format!("{whose} {} {}", self.from.as_deref().unwrap_or("-"), self.until.as_deref().unwrap_or("-"))
    }
}

/// A message that gets an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct AnswerableMail {
    pub to: MailAddress,
    pub id: Option<String>,
    pub references: Vec<String>,
    pub subject: String,
}
/// `mine`: my addresses, lowercase. In doubt nobody gets an answer: one too few harms nobody.
pub fn asks(head: &[u8], mine: &HashSet<String>) -> Option<AnswerableMail> {
    let m = msg::read(head);
    if m.category != Category::Person {
        return None;
    }
    for l in String::from_utf8_lossy(head).to_lowercase().lines() {
        let Some((k, v)) = l.split_once(':') else { continue };
        if [
            "list-id",
            "list-unsubscribe",
            "list-post",
            "precedence",
            "x-auto-response-suppress",
            "x-loop",
            "feedback-id",
        ]
        .contains(&k)
            || (k == "auto-submitted" && v.trim() != "no")
            || (k == "x-spam-flag" && v.trim() == "yes")
            || (k == "return-path" && v.trim() == "<>")
        {
            return None;
        }
    }
    if msg::sender_domain(&m).is_some_and(|d| msg::dmarc_failed(&m, &d)) {
        return None;
    }
    // Not to me by name: a hidden copy, or an address that forwards here.
    if !m.a.iter().chain(&m.cc).any(|a| mine.contains(&a.address.to_lowercase())) {
        return None;
    }
    let to = m.reply_to.first().or(m.from.first())?.clone();
    if !compose::valid_address(&to.address)
        || mine.contains(&to.address.to_lowercase())
        || m.from.iter().any(|a| mine.contains(&a.address.to_lowercase()))
    {
        return None;
    }
    Some(AnswerableMail { to, id: m.thread.message_id, references: m.thread.references, subject: m.subject })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whom_it_answers() {
        let mine: HashSet<String> = ["anna@example.com".to_string()].into();
        let good = "From: Bruno <bruno@altro.example>\r\nTo: Anna <Anna@example.com>\r\nSubject: Domani\r\nMessage-ID: <1@altro.example>\r\n";
        let q = asks(format!("{good}\r\n").as_bytes(), &mine).unwrap();
        assert_eq!(
            (q.to.address.as_str(), q.id.as_deref(), q.subject.as_str()),
            ("bruno@altro.example", Some("<1@altro.example>"), "Domani")
        );
        assert_eq!(
            asks(format!("{good}Reply-To: ufficio@altro.example\r\nAuto-Submitted: no\r\n\r\n").as_bytes(), &mine)
                .unwrap()
                .to
                .address,
            "ufficio@altro.example"
        );
        for x in [
            "List-Id: <a.example>",
            "Auto-Submitted: auto-replied",
            "Precedence: bulk",
            "Return-Path: <>",
            "X-Auto-Response-Suppress: All",
            "X-Spam-Flag: YES",
            "List-Unsubscribe: <https://a.example>",
            "Reply-To: anna@example.com",
        ] {
            assert_eq!(asks(format!("{x}\r\n{good}\r\n").as_bytes(), &mine), None, "{x}")
        }
        for (a, b) in [
            ("bruno@", "no-reply@"),
            ("bruno@altro.example", "anna@example.com"),
            ("Anna@example.com", "tutti@example.com"),
        ] {
            assert_eq!(asks(format!("{}\r\n", good.replace(a, b)).as_bytes(), &mine), None, "{b}")
        }
    }
    #[test]
    fn when_it_holds() {
        let mut a = Away {
            on: true,
            from: Some("2026-12-24".into()),
            until: Some("2027-01-06".into()),
            text: " Sono via \r\n".into(),
            ..Default::default()
        };
        a.check().unwrap();
        assert_eq!(
            (
                a.text.as_str(),
                a.covers("2026-12-23"),
                a.covers("2026-12-24"),
                a.covers("2027-01-06"),
                a.covers("2027-01-07")
            ),
            ("Sono via", false, true, true, false)
        );
        let same = Away { text: "Sono ancora via".into(), ..a.clone() };
        assert_eq!(a.key("own"), same.key("own"));
        assert_ne!(a.key("own"), Away { until: None, ..a.clone() }.key("own"));
        assert!(Away { on: true, ..Default::default() }.check().is_err() && Away::default().check().is_ok());
        assert!(
            Away { from: Some("2027-01-02".into()), until: Some("2027-01-01".into()), ..Default::default() }
                .check()
                .is_err()
        );
    }
}
