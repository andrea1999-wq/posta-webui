//! What is asked of the server: folders, messages, flags, waiting for news.
use super::*;

impl Imap {
    pub fn buona(&self) -> bool { !self.a_meta }

    pub async fn noop(&mut self) -> Esito<()> { self.comando(&[P::C("NOOP")]).await.map(drop) }
    pub async fn esci(mut self) { let _ = timeout(Duration::from_secs(3), self.comando(&[P::C("LOGOUT")])).await; }

    /// Opens a folder; if already open it only asks for news.
    pub async fn apri(&mut self, cartella: &str) -> Esito<Aperta> {
        if self.aperta.as_ref().is_some_and(|a| a.nome == cartella) {
            self.noop().await?;
            return Ok(self.aperta.clone().expect("appena controllata"));
        }
        self.riapri(cartella).await
    }
    pub async fn riapri(&mut self, cartella: &str) -> Esito<Aperta> {
        self.aperta = None;
        let (r, _) = self.comando(&[P::C("SELECT "), P::S(&a_utf7(cartella))]).await.map_err(|e| match e {
            Errore::Server(m) => Errore::Server(tr!("Impossibile aprire la cartella \"{0}\": {1}", cartella, m)),
            e => e,
        })?;
        let mut a = Aperta { nome: cartella.into(), validita: String::new(), esistono: 0, prossimo: 0 };
        for x in &r {
            if let [n, t, ..] = &x.valori[..] && t.e("EXISTS") { a.esistono = n.numero().unwrap_or(0) as u32 }
            if let Some(s) = &x.stato && let [k, v, ..] = &s.codice[..] {
                if k.e("UIDVALIDITY") { a.validita = v.testo().unwrap_or_default() }
                if k.e("UIDNEXT") { a.prossimo = v.numero().unwrap_or(0) as u32 }
            }
        }
        if a.validita.is_empty() { a.validita = "0".into() }
        self.aperta = Some(a.clone());
        Ok(a)
    }

    pub async fn elenco(&mut self) -> Esito<Vec<VoceLista>> {
        let stato_insieme = self.sa("LIST-STATUS");
        let (r, _) = if stato_insieme {
            self.comando(&[P::C(if self.sa("SPECIAL-USE") { "LIST \"\" \"*\" RETURN (SPECIAL-USE STATUS (MESSAGES UNSEEN))" } else { "LIST \"\" \"*\" RETURN (STATUS (MESSAGES UNSEEN))" })]).await?
        } else {
            self.comando(&[P::C("LIST \"\" \"*\"")]).await?
        };
        let mut voci: Vec<VoceLista> = r.iter().filter_map(|x| match &x.valori[..] {
            [t, attr, delim, nome, ..] if t.e("LIST") => Some(VoceLista {
                path: { let p = da_utf7(nome.byte().unwrap_or(b"NIL")); if p.eq_ignore_ascii_case("INBOX") { "INBOX".into() } else { p } },
                delim: delim.testo().unwrap_or_default(),
                attr: attr.lista()?.iter().filter_map(V::testo).map(|s| s.to_lowercase()).collect(),
                non_letti: None, totale: None,
            }),
            _ => None,
        }).collect();
        voci.dedup_by(|a, b| a.path == b.path);
        let mut stati = r;
        if !stato_insieme {
            let scelte: Vec<String> = voci.iter().filter(|v| !v.attr.contains("\\noselect") && !v.attr.contains("\\nonexistent")).take(200).map(|v| v.path.clone()).collect();
            for p in scelte {
                match self.comando(&[P::C("STATUS "), P::S(&a_utf7(&p)), P::C(" (MESSAGES UNSEEN)")]).await {
                    Ok((r, _)) => stati.extend(r),
                    Err(Errore::Server(_)) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        for x in &stati {
            if let [t, nome, l, ..] = &x.valori[..] && t.e("STATUS") {
                let p = da_utf7(nome.byte().unwrap_or_default());
                if let (Some(v), Some(l)) = (voci.iter_mut().find(|v| v.path == p || p.eq_ignore_ascii_case("INBOX") && v.path == "INBOX"), l.lista()) {
                    for c in l.chunks_exact(2) {
                        if c[0].e("MESSAGES") { v.totale = c[1].numero().map(|n| n as u32) }
                        if c[0].e("UNSEEN") { v.non_letti = c[1].numero().map(|n| n as u32) }
                    }
                }
            }
        }
        Ok(voci)
    }
    /// Prefix of personal folders (some servers want everything under "INBOX.").
    pub(super) async fn prefisso(&mut self) -> String {
        if !self.sa("NAMESPACE") { return String::new() }
        let Ok((r, _)) = self.comando(&[P::C("NAMESPACE")]).await else { return String::new() };
        r.iter().find(|x| x.valori.first().is_some_and(|v| v.e("NAMESPACE")))
            .and_then(|x| x.valori.get(1)?.lista()?.first()?.lista()?.first()?.byte().map(da_utf7)).unwrap_or_default()
    }
    pub async fn crea(&mut self, nome: &str) -> Esito<String> {
        let path = format!("{}{nome}", self.prefisso().await);
        self.comando(&[P::C("CREATE "), P::S(&a_utf7(&path))]).await?;
        let _ = self.comando(&[P::C("SUBSCRIBE "), P::S(&a_utf7(&path))]).await;
        Ok(path)
    }

    /// UID of the newest message in the open folder, 0 if it's empty. By number and not with `*`: Outlook refuses `FETCH *`.
    pub async fn ultimo_uid(&mut self) -> Esito<u32> {
        let n = self.aperta.as_ref().map_or(0, |a| a.esistono);
        if n == 0 { return Ok(0) }
        Ok(self.prendi(&n.to_string(), "UID", false).await?.iter().map(|m| m.uid).max().unwrap_or(0))
    }
    /// `per_uid` chooses whether `quali` are UIDs or sequence numbers.
    pub async fn prendi(&mut self, quali: &str, cosa: &str, per_uid: bool) -> Esito<Vec<Preso>> {
        let (r, _) = self.comando(&[P::C(if per_uid { "UID FETCH " } else { "FETCH " }), P::C(quali), P::C(" ("), P::C(cosa), P::C(")")]).await?;
        Ok(r.into_iter().filter_map(|x| {
            let mut v = x.valori.into_iter();
            let (_n, t, l) = (v.next()?, v.next()?, v.next()?);
            if !t.e("FETCH") { return None }
            let V::Lista(l) = l else { return None };
            let mut p = Preso::default();
            let mut l = l.into_iter();
            while let (Some(k), Some(v)) = (l.next(), l.next()) {
                let k = k.testo()?.to_uppercase();
                match k.as_str() {
                    "UID" => p.uid = v.numero()? as u32,
                    "FLAGS" => p.flag = v.lista()?.iter().filter_map(V::testo).map(|s| s.to_lowercase()).collect(),
                    "X-GM-THRID" => p.gm_filo = v.numero().unwrap_or(0),
                    "RFC822.SIZE" => p.misura = v.numero().unwrap_or(0),
                    "INTERNALDATE" => p.arrivo = v.testo().and_then(|s| data_interna(&s)),
                    "BODYSTRUCTURE" => p.struttura = Some(v),
                    _ if k.starts_with("BODY[") => if let V::Testo(b) | V::Atomo(b) = v { p.sezioni.push(b) },
                    _ => {}
                }
            }
            (p.uid > 0).then_some(p)
        }).collect())
    }
    pub async fn cerca(&mut self, criteri: &[P<'_>], per_uid: bool) -> Esito<Vec<u32>> {
        let utf8 = criteri.iter().any(|p| matches!(p, P::S(s) if !s.is_ascii()));
        let mut c = vec![P::C(if per_uid { "UID SEARCH " } else { "SEARCH " })];
        if utf8 { c.push(P::C("CHARSET UTF-8 ")) }
        c.extend(criteri.iter().map(|p| match p { P::C(s) => P::C(s), P::S(s) => P::S(s), P::B(b) => P::B(b) }));
        let (r, _) = self.comando(&c).await?;
        Ok(r.iter().filter(|x| x.valori.first().is_some_and(|v| v.e("SEARCH"))).flat_map(|x| x.valori[1..].iter().filter_map(V::numero)).map(|n| n as u32).collect())
    }
    pub async fn segna(&mut self, uids: &[u32], aggiungi: bool, flag: &str) -> Esito<()> {
        self.comando(&[P::C("UID STORE "), P::C(&compatta(uids)), P::C(if aggiungi { " +FLAGS.SILENT (" } else { " -FLAGS.SILENT (" }), P::C(flag), P::C(")")]).await.map(drop)
    }
    /// Really deletes these messages, and only these.
    pub async fn elimina(&mut self, uids: &[u32]) -> Esito<()> {
        self.segna(uids, true, "\\Deleted").await?;
        if self.sa("UIDPLUS") {
            return self.comando(&[P::C("UID EXPUNGE "), P::C(&compatta(uids))]).await.map(drop);
        }
        // A plain EXPUNGE would also remove what another program only marked: protect it.
        let altri: Vec<u32> = self.cerca(&[P::C("DELETED")], true).await?.into_iter().filter(|u| !uids.contains(u)).collect();
        if !altri.is_empty() { self.segna(&altri, false, "\\Deleted").await? }
        let r = self.comando(&[P::C("EXPUNGE")]).await.map(drop);
        if !altri.is_empty() { self.segna(&altri, true, "\\Deleted").await? }
        r
    }
    /// Moves and, if the server tells, returns UIDVALIDITY and the new UIDs in the destination.
    pub async fn sposta(&mut self, uids: &[u32], dove: &str) -> Esito<Option<(String, Vec<u32>)>> {
        let (q, d) = (compatta(uids), a_utf7(dove));
        let muove = self.sa("MOVE");
        let (r, s) = self.comando(&[P::C(if muove { "UID MOVE " } else { "UID COPY " }), P::C(&q), P::C(" "), P::S(&d)]).await?;
        let nuovi = r.iter().filter_map(|x| x.stato.as_ref()).chain([&s]).find_map(|s| match &s.codice[..] {
            [k, v, _, n, ..] if k.e("COPYUID") => Some((v.testo()?, insieme(&n.testo()?, 100_000))),
            _ => None,
        });
        if !muove { self.elimina(uids).await? }
        Ok(nuovi.filter(|n| !n.1.is_empty()))
    }
    pub async fn aggiungi(&mut self, cartella: &str, flag: &str, quando: Option<i64>, crudo: &[u8]) -> Esito<Option<(String, u32)>> {
        let data = quando.map(|t| format!("\"{}\" ", scrivi_data(t))).unwrap_or_default();
        let (_, s) = self.comando(&[P::C("APPEND "), P::S(&a_utf7(cartella)), P::C(&format!(" ({flag}) {data}")), P::B(crudo)]).await?;
        Ok(match &s.codice[..] {
            [k, v, u, ..] if k.e("APPENDUID") => v.testo().zip(u.numero().map(|n| n as u32)),
            _ => None,
        })
    }
    /// Waits for news in the open folder. True if something other than new arrivals changed (read, removed).
    pub async fn attendi(&mut self, massimo: Duration) -> Esito<Option<Novita>> {
        if !self.sa("IDLE") {
            tokio::time::sleep(massimo.min(Duration::from_secs(30))).await;
            let prima = self.aperta.as_ref().map(|a| a.esistono);
            self.noop().await?;
            let dopo = self.aperta.as_ref().map(|a| a.esistono);
            return Ok((prima != dopo).then_some(Novita { arrivi: dopo > prima, cambi: dopo < prima }));
        }
        self.a_meta = true;
        let tag = self.etichetta();
        self.scrivi(format!("{tag} IDLE\r\n").as_bytes()).await?;
        let mut n = Novita::default();
        let nota = |n: &mut Novita, r: &Risposta| if let [_, t, ..] = &r.valori[..] {
            n.arrivi |= t.e("EXISTS");
            n.cambi |= t.e("EXPUNGE") || t.e("FETCH") || t.e("VANISHED");
        };
        loop {
            let (e, r) = self.leggi(ATTESA).await?;
            if e == b"+" { break }
            if e == tag.as_bytes() { return Err(Errore::Rete(tr!("IDLE rifiutato"))) }
            nota(&mut n, &r);
        }
        let scade = tokio::time::Instant::now() + massimo;
        while !n.arrivi && !n.cambi {
            // Waits for something to arrive without consuming it, so the wait can be interrupted.
            match tokio::time::timeout_at(scade, self.io.fill_buf()).await {
                Err(_) => break,
                Ok(b) => if b.map_err(di_rete)?.is_empty() { return Err(Errore::Rete(tr!("collegamento chiuso"))) },
            }
            let (_, r) = self.leggi(ATTESA).await?;
            if r.stato.as_ref().is_some_and(|s| s.tipo == "BYE") { return Err(Errore::Rete(tr!("collegamento chiuso"))) }
            nota(&mut n, &r);
        }
        self.scrivi(b"DONE\r\n").await?;
        for r in self.fino_a(&tag, vec![]).await?.0 { nota(&mut n, &r) }
        self.a_meta = false;
        Ok((n.arrivi || n.cambi).then_some(n))
    }
}
