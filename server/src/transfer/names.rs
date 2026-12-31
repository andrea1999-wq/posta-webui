//! Folders and the files that stand for them, both ways.
use crate::{imap::ListedFolder, mailbox, types::FolderUse};

/// The parts of a folder's name; the special ones have the same name in every language.
pub(super) fn parts(l: &[ListedFolder], v: &ListedFolder) -> Vec<String> {
    if let Some(n) = mailbox::use_of(l, v).and_then(|u| {
        Some(match u {
            FolderUse::Inbox => "Inbox",
            FolderUse::Sent => "Sent",
            FolderUse::Drafts => "Drafts",
            FolderUse::Trash => "Trash",
            FolderUse::Archive => "Archive",
            FolderUse::Junk => "Junk",
            FolderUse::All => {
                if mailbox::folder_for(l, FolderUse::Archive).is_none() {
                    "Archive"
                } else {
                    "All Mail"
                }
            }
            FolderUse::Flagged | FolderUse::Snoozed => return None,
        })
    }) {
        return vec![n.into()];
    }
    if v.delim.is_empty() {
        vec![v.path.clone()]
    } else {
        v.path.split(v.delim.as_str()).filter(|x| !x.is_empty()).map(Into::into).collect()
    }
}
/// A name every system accepts.
pub(super) fn file_name(s: &str) -> String {
    let n: String =
        s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(100).collect();
    let n = n.trim().trim_end_matches('.').trim_start_matches('.');
    if n.is_empty() { "_".into() } else { n.into() }
}
/// The folder a file of the archive stands for: as Posta, Thunderbird, Apple Mail and Google Takeout name them.
pub(super) fn folder_of_file(name: &str) -> Vec<String> {
    let mut l: Vec<&str> = name.split(['/', '\\']).filter(|x| !x.is_empty() && *x != "." && *x != "..").collect();
    if l.first() == Some(&"Takeout") && l.len() > 2 {
        l.drain(..2);
    }
    if l.len() > 1 && l.last().is_some_and(|x| x.eq_ignore_ascii_case("mbox")) {
        l.pop();
    }
    if l.last().is_some_and(|x| x.to_lowercase().ends_with(".eml")) {
        l.pop();
    }
    l.iter()
        .map(|x| {
            let mut x = *x;
            for tail in [".mbox", ".mbx", ".sbd"] {
                if x.len() > tail.len()
                    && x.is_char_boundary(x.len() - tail.len())
                    && x[x.len() - tail.len()..].eq_ignore_ascii_case(tail)
                {
                    x = &x[..x.len() - tail.len()]
                }
            }
            if let Some((a, b)) = x.rsplit_once(".part")
                && !a.is_empty()
                && !b.is_empty()
                && b.bytes().all(|c| c.is_ascii_digit())
            {
                x = a
            }
            x.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string()
        })
        .filter(|x| !x.is_empty())
        .take(10)
        .collect()
}
/// The use a folder's name says, in the languages Posta knows.
pub(super) fn stated_use(n: &str) -> Option<FolderUse> {
    match n.to_lowercase().as_str() {
        "inbox" | "posta in arrivo" | "posteingang" => Some(FolderUse::Inbox),
        _ => mailbox::use_of_name(n),
    }
}

/// An existing folder: with that name, or with that use.
pub(super) fn find(items: &[ListedFolder], prefix: &str, parts: &[String]) -> Option<String> {
    if let [n] = parts
        && let Some(u) = stated_use(n)
    {
        if u == FolderUse::Inbox {
            return Some("INBOX".into());
        }
        if let Some(v) = mailbox::folder_for(items, u)
            .or_else(|| (u == FolderUse::Archive).then(|| mailbox::folder_for(items, FolderUse::All)).flatten())
        {
            return Some(v.path.clone());
        }
    }
    items
        .iter()
        .filter(|v| mailbox::can_open(v))
        .find(|v| {
            let n = parts
                .iter()
                .map(|x| if v.delim.is_empty() { x.clone() } else { x.replace(&v.delim, "_") })
                .collect::<Vec<_>>()
                .join(&v.delim);
            v.path == n || !prefix.is_empty() && v.path.strip_prefix(prefix) == Some(&n) || name_as_file(v, parts)
        })
        .map(|v| v.path.clone())
}
/// Names were adapted when exporting: the same folder must be found again.
pub(super) fn name_as_file(v: &ListedFolder, parts: &[String]) -> bool {
    !v.delim.is_empty()
        && v.path.split(v.delim.as_str()).filter(|x| !x.is_empty()).map(file_name).eq(parts.iter().cloned())
}
