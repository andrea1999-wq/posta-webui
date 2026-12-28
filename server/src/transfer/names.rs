//! Folders and the files that stand for them, both ways.
use crate::{imap::VoceLista, mailbox, types::Uso};

/// The parts of a folder's name; the special ones have the same name in every language.
pub(super) fn parti(l: &[VoceLista], v: &VoceLista) -> Vec<String> {
    if let Some(n) = mailbox::uso_di(l, v).and_then(|u| Some(match u {
        Uso::Inbox => "Inbox", Uso::Sent => "Sent", Uso::Drafts => "Drafts", Uso::Trash => "Trash", Uso::Archive => "Archive", Uso::Junk => "Junk",
        Uso::All => if mailbox::cartella_per(l, Uso::Archive).is_none() { "Archive" } else { "All Mail" },
        Uso::Flagged | Uso::Snoozed => return None,
    })) { return vec![n.into()] }
    if v.delim.is_empty() { vec![v.path.clone()] } else { v.path.split(v.delim.as_str()).filter(|x| !x.is_empty()).map(Into::into).collect() }
}
/// A name every system accepts.
pub(super) fn nome_file(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(100).collect();
    let n = n.trim().trim_end_matches('.').trim_start_matches('.');
    if n.is_empty() { "_".into() } else { n.into() }
}
/// The folder a file of the archive stands for: as Posta, Thunderbird, Apple Mail and Google Takeout name them.
pub(super) fn cartella_del_file(nome: &str) -> Vec<String> {
    let mut l: Vec<&str> = nome.split(['/', '\\']).filter(|x| !x.is_empty() && *x != "." && *x != "..").collect();
    if l.first() == Some(&"Takeout") && l.len() > 2 { l.drain(..2); }
    if l.len() > 1 && l.last().is_some_and(|x| x.eq_ignore_ascii_case("mbox")) { l.pop(); }
    if l.last().is_some_and(|x| x.to_lowercase().ends_with(".eml")) { l.pop(); }
    l.iter().map(|x| {
        let mut x = *x;
        for coda in [".mbox", ".mbx", ".sbd"] { if x.len() > coda.len() && x.is_char_boundary(x.len() - coda.len()) && x[x.len() - coda.len()..].eq_ignore_ascii_case(coda) { x = &x[..x.len() - coda.len()] } }
        if let Some((a, b)) = x.rsplit_once(".part") && !a.is_empty() && !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()) { x = a }
        x.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string()
    }).filter(|x| !x.is_empty()).take(10).collect()
}
/// The use a folder's name says, in the languages Posta knows.
pub(super) fn uso_detto(n: &str) -> Option<Uso> {
    match n.to_lowercase().as_str() { "inbox" | "posta in arrivo" | "posteingang" => Some(Uso::Inbox), _ => mailbox::uso_del_nome(n) }
}

/// An existing folder: with that name, or with that use.
pub(super) fn trova(voci: &[VoceLista], prefisso: &str, parti: &[String]) -> Option<String> {
    if let [n] = parti && let Some(u) = uso_detto(n) {
        if u == Uso::Inbox { return Some("INBOX".into()) }
        if let Some(v) = mailbox::cartella_per(voci, u).or_else(|| (u == Uso::Archive).then(|| mailbox::cartella_per(voci, Uso::All)).flatten()) { return Some(v.path.clone()) }
    }
    voci.iter().filter(|v| mailbox::apribile(v)).find(|v| {
        let n = parti.iter().map(|x| if v.delim.is_empty() { x.clone() } else { x.replace(&v.delim, "_") }).collect::<Vec<_>>().join(&v.delim);
        v.path == n || !prefisso.is_empty() && v.path.strip_prefix(prefisso) == Some(&n) || nome_come_file(v, parti)
    }).map(|v| v.path.clone())
}
/// Names were adapted when exporting: the same folder must be found again.
pub(super) fn nome_come_file(v: &VoceLista, parti: &[String]) -> bool {
    !v.delim.is_empty() && v.path.split(v.delim.as_str()).filter(|x| !x.is_empty()).map(nome_file).eq(parti.iter().cloned())
}
