//! What the pages and the apps ask: lists by category, and changes to them.
use super::*;

pub(super) fn cursor_of(l: &Link) -> String {
    format!("{}:{}:{}", l.arrival, l.place, l.uid)
}
pub(super) fn read_cursor(c: &str) -> Option<links::Marker> {
    let mut p = c.split(':');
    let o = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    p.next().is_none().then_some(o)
}
pub(super) fn clean_name(n: &str) -> Outcome<String> {
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if (1..=40).contains(&n.chars().count()) {
        Ok(n)
    } else {
        Err(AppError::Data(tr!("Scrivi un nome, al massimo di 40 lettere")))
    }
}
pub(super) fn clean_rules(l: Vec<Rule>) -> Outcome<Vec<Rule>> {
    if l.len() > 20 {
        return Err(AppError::Data(tr!("Richiesta non valida")));
    }
    l.into_iter()
        .map(|r| r.clean().ok_or_else(|| AppError::Data(tr!("Scrivi da 1 a 10 parole o frasi, di almeno 2 lettere"))))
        .collect()
}

impl Mail {
    pub async fn topics_of(&self, u: &str) -> Outcome<Value> {
        self.topics.with(&self.db, u, |s| {
            let topics = s
                .choices
                .topics
                .iter()
                .map(|t| {
                    let (total, fresh) =
                        if s.choices.on { self.db.count_links(number(self.db.keys(), u, &t.id))? } else { (0, 0) };
                    Ok(json!({
                        "id": t.id,
                        "name": if t.name.is_empty() { name_of(&t.id).unwrap_or_default() } else { t.name.clone() },
                        "builtin": name_of(&t.id).is_some(),
                        "hidden": t.hidden,
                        "rules": t.rules,
                        "total": total,
                        "unread": fresh,
                    }))
                })
                .collect::<Outcome<Vec<Value>>>()?;
            let removed = DEFAULTS.iter().filter(|x| !s.ce(x.id)).count();
            Ok(json!({
                "on": s.choices.on,
                "available": true,
                "topics": topics,
                "suggestions": if s.choices.on { s.suggestions() } else { vec![] },
                "removed": removed,
                "preparing": s.choices.on && !s.learned.full,
            }))
        })
    }
    /// The number of a category, if it's there and they are on.
    pub(super) fn number_of(&self, u: &str, which: &str) -> Outcome<Option<i64>> {
        self.topics.with(&self.db, u, |s| Ok((s.choices.on && s.ce(which)).then(|| number(self.db.keys(), u, which))))
    }
    /// The messages of a category, from all mailboxes, newest first: which ones is known here, the rows come from the mail servers.
    pub async fn of_topic(
        &self,
        u: &str,
        which: &str,
        cursor: Option<&str>,
        limit: usize,
        unread_count: bool,
        text: &str,
        only: Option<&HashSet<String>>,
    ) -> Outcome<Value> {
        let mut after = match cursor {
            None => None,
            Some(c) => Some(read_cursor(c).ok_or_else(|| AppError::Data(tr!("Richiesta non valida")))?),
        };
        let (mut m, mut errors, mut others) = (vec![], vec![], None);
        let Some(n) = self.number_of(u, which)? else {
            return Ok(json!({"messages": [], "related": [], "cursor": null, "errors": [], "reset": false}));
        };
        // Searching, the mail servers say which messages match, folder by folder.
        let found = if text.trim().is_empty() {
            None
        } else {
            let (t, e) = self
                .search_in_places(
                    u,
                    self.db
                        .links_of_topic(n)?
                        .into_iter()
                        .filter(|x| only.is_none_or(|s| s.contains(&x.mailbox)))
                        .collect(),
                    text,
                    unread_count,
                )
                .await;
            errors = e;
            Some(t)
        };
        // Deleted elsewhere, the messages of a whole page may be gone: then the next one is read.
        for _ in 0..5 {
            let mut l: Vec<Link> = vec![];
            while l.len() <= limit {
                let how_many = if found.is_some() || only.is_some() { 1000 } else { limit + 1 };
                let p = self.db.links_page(n, after, how_many, unread_count)?;
                let latest = p.len() < how_many;
                after = p.last().map(|x| (x.arrival, x.place, x.uid)).or(after);
                l.extend(p.into_iter().filter(|x| {
                    only.is_none_or(|s| s.contains(&x.mailbox))
                        && found.as_ref().is_none_or(|t| t.get(&x.place).is_some_and(|t| t.contains(&x.uid)))
                }));
                if latest || found.is_none() && only.is_none() {
                    break;
                }
            }
            others = l.get(limit).and_then(|_| l.get(limit - 1)).map(cursor_of);
            l.truncate(limit);
            after = others.as_deref().and_then(read_cursor);
            let (rows, e) = self.rows_of_links(u, l).await;
            m = rows;
            for e in e {
                if !errors.contains(&e) {
                    errors.push(e)
                }
            }
            if !m.is_empty() || others.is_none() || !errors.is_empty() {
                break;
            }
        }
        self.apply_user_choices(u, &mut m)?;
        Ok(json!({"messages": m, "related": [], "cursor": others, "errors": errors, "reset": false}))
    }
    /// The unread messages of a category, the newest first.
    pub fn unread_of(&self, u: &str, which: &str) -> Outcome<Vec<Ref>> {
        let Some(n) = self.number_of(u, which)? else { return Ok(vec![]) };
        Ok(self
            .db
            .links_page(n, None, 1000, true)?
            .into_iter()
            .map(|x| Ref { account_id: x.mailbox, folder: x.folder, uid: x.uid, uid_validity: x.validity })
            .collect())
    }
    /// Changes the user's choices. What follows from them is seen at once for the latest messages; the others wait for a quiet moment.
    pub async fn change_topics(&self, u: &str, f: impl FnOnce(&mut Choices) -> Outcome<()>) -> Outcome<Value> {
        let mark_to_review = self.topics.with(&self.db, u, |s| {
            let mut wanted = s.choices.clone();
            f(&mut wanted)?;
            self.db.set_topics(u, &wanted)?;
            let before = std::mem::replace(&mut s.choices, wanted);
            s.told = Status::told(&s.choices);
            let look_at = |s: &Choices| {
                s.topics
                    .iter()
                    .filter(|t| t.look_at())
                    .map(|t| Topic { hidden: false, ..t.clone() })
                    .collect::<Vec<_>>()
            };
            let mut mark_to_review = look_at(&before) != look_at(&s.choices);
            for t in before.topics.iter().filter(|t| !s.choices.topics.iter().any(|x| x.id == t.id)) {
                let built_in = name_of(&t.id).is_some();
                // What a built-in one took by its own clues stays its own, in case it comes back.
                self.db.unlink_topic(
                    u,
                    number(self.db.keys(), u, &t.id),
                    if built_in { links::NAME } else { links::NOTHING },
                )?;
                if !built_in {
                    s.learned.model.forget(&t.id);
                    s.changed = true
                }
                mark_to_review = true;
            }
            if mark_to_review {
                self.db.mark_to_review(u, links::NOTHING, links::RULE)?
            }
            Ok(mark_to_review)
        })?;
        if mark_to_review {
            let rows = self.known_rows(&self.db.to_review(u, AT_ONCE)?);
            self.topics.arrived(&self.db, u, &rows)?;
        }
        self.topics_of(u).await
    }
    pub async fn new_topic(&self, u: &str, name: String, rules: Vec<Rule>) -> Outcome<Value> {
        self.change_topics(u, |s| {
            if s.topics.len() >= MAXIMUM {
                return Err(AppError::Data(tr!("Al massimo 40 categorie")));
            }
            s.topics.push(Topic {
                id: crate::crypto::new_id(),
                name: clean_name(&name)?,
                rules: clean_rules(rules)?,
                hidden: false,
            });
            Ok(())
        })
        .await
    }
    pub async fn changed_topic(&self, u: &str, id: &str, name: String, rules: Vec<Rule>) -> Outcome<Value> {
        self.change_topics(u, |s| {
            let t = s
                .topics
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or_else(|| AppError::Data(tr!("Questa categoria non c'è più")))?;
            let name = clean_name(&name)?;
            // Unchanged, a built-in one keeps following the language.
            t.name = if name_of(id).is_some_and(|n| n == name) { String::new() } else { name };
            t.rules = clean_rules(rules)?;
            Ok(())
        })
        .await
    }
    /// In the menu or not: the mail goes on being sorted there.
    pub async fn topic_in_menu(&self, u: &str, id: &str, yes: bool) -> Outcome<Value> {
        self.change_topics(u, |s| {
            s.topics
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or_else(|| AppError::Data(tr!("Questa categoria non c'è più")))?
                .hidden = !yes;
            Ok(())
        })
        .await
    }
    pub async fn remove_topic(&self, u: &str, id: &str) -> Outcome<Value> {
        self.change_topics(u, |s| {
            s.topics.retain(|t| t.id != id);
            s.said.retain(|x| x.1 != id);
            Ok(())
        })
        .await
    }
    /// From another server. Those of the file come first, as they were there; the user's own ones that aren't in it stay, and so do the built-in ones they had changed.
    pub async fn take_topics(&self, u: &str, on: bool, l: Vec<Topic>) -> Outcome<usize> {
        let mut n = 0;
        self.change_topics(u, |s| {
            let mut mine = std::mem::take(&mut s.topics);
            for t in l {
                let builtin = name_of(&t.id).is_some();
                let Ok(name) = (if builtin && t.name.is_empty() { Ok(String::new()) } else { clean_name(&t.name) })
                else {
                    continue;
                };
                let Ok(rules) = clean_rules(t.rules) else { continue };
                if s.topics.len() >= MAXIMUM
                    || s.topics.iter().any(|x| if builtin { x.id == t.id } else { x.name == name })
                {
                    continue;
                }
                let id = match mine.iter().position(|x| if builtin { x.id == t.id } else { x.name == name }) {
                    Some(i) => mine.remove(i).id,
                    None if builtin => t.id,
                    None => crate::crypto::new_id(),
                };
                s.topics.push(Topic { id, name, rules, hidden: t.hidden });
                n += 1;
            }
            mine.retain(|t| name_of(&t.id).is_none() || !t.name.is_empty() || !t.rules.is_empty() || t.hidden);
            s.topics.extend(mine);
            s.topics.truncate(MAXIMUM);
            s.on = on;
            Ok(())
        })
        .await?;
        Ok(n)
    }
    pub async fn enabled_topics(&self, u: &str, yes: bool) -> Outcome<Value> {
        self.change_topics(u, |s| {
            s.on = yes;
            Ok(())
        })
        .await
    }
    pub async fn default_topics(&self, u: &str) -> Outcome<Value> {
        self.change_topics(u, |s| {
            s.put_back();
            Ok(())
        })
        .await
    }
    /// The user says where a message goes; `sender`: from now on everything from that address.
    pub async fn told_topic(&self, u: &str, l: &[Ref], which: Option<String>, sender: bool) -> Outcome<Value> {
        let mut by_place: HashMap<Folder, Vec<u32>> = HashMap::new();
        for r in l.iter().take(200) {
            self.db.must_own(u, &r.account_id)?;
            by_place.entry((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone())).or_default().push(r.uid);
        }
        let mut rows = vec![];
        for ((c, f, v), uids) in by_place {
            rows.extend(self.summaries(u, &Ref { account_id: c, folder: f, uid: 0, uid_validity: v }, &uids).await?)
        }
        if rows.is_empty() {
            return Err(AppError::Missing(tr!("Il messaggio non c'è più")));
        }
        let which = which.unwrap_or_default();
        self.topics.with(&self.db, u, |s| {
            if !which.is_empty() && !s.ce(&which) {
                return Err(AppError::Data(tr!("Questa categoria non c'è più")));
            }
            let k = self.db.keys();
            let items: Vec<Entry> = rows.iter().map(|r| s.item(&self.db, u, r)).collect();
            // What they had taught was wrong.
            for v in &items {
                s.learn(v, -1.0)
            }
            let mut updated = s.choices.clone();
            for r in &rows {
                updated.says(hex(&spam::message_fingerprint(k, u, r)), &which);
                if sender && let Some(m) = spam::sender(k, u, r) {
                    updated.says(hex(&m), &which)
                }
            }
            self.db.set_topics(u, &updated)?;
            (s.told, s.choices) = (Status::told(&updated), updated);
            for v in &items {
                s.learn(v, 1.0);
                if sender && v.sender != 0 {
                    self.db.links_of_sender(u, v.sender as i64, number(k, u, &which))?;
                }
            }
            for ((c, f, val), rows) in by_folder(rows.iter()) {
                let Some(n) = self.db.place(&c, &f, &val)? else { continue };
                let fresh: Vec<New> = rows
                    .iter()
                    .map(|r| {
                        let v = s.item(&self.db, u, r);
                        let (t, how) = s.choose(&v);
                        New {
                            uid: r.uid,
                            arrival: r.arrival,
                            seen: r.seen,
                            topic: number(k, u, t),
                            sender: v.sender as i64,
                            how,
                        }
                    })
                    .collect();
                self.db.put_links(n, &fresh)?;
            }
            Ok(())
        })?;
        self.topics_of(u).await
    }
}
