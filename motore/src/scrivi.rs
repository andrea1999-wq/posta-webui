//! Composizione dei messaggi in partenza e spedizione SMTP.
use crate::{cifra, errore::{Errore, Esito}, rete, tipi::*};
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor, address::Envelope, transport::smtp::{authentication::{Credentials, Mechanism}, client::{Tls as LTls, TlsParameters}}};
use mail_builder::{MessageBuilder, headers::{address::Address, message_id::MessageId}, mime::MimePart};
use mail_parser::{MessageParser, DateTime};
use regex::Regex;
use std::{sync::LazyLock, time::Duration};

pub struct File { pub nome: String, pub tipo: String, pub dati: Vec<u8> }

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<[^<>\s@]+@[^<>\s@]+>$").unwrap());

pub fn indirizzo_valido(a: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^[^\s@<>()",;:]+@[^\s@<>()",;:]+\.[^\s@<>()",;:]+$"#).unwrap());
    R.is_match(a)
}
/// "Anna <a@x.it>, b@y.it" -> indirizzi. Un errore dice quale non va.
pub fn destinatari(campo: &str) -> Esito<Vec<Indirizzo>> {
    let piatto: String = campo.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut pezzi = vec![String::new()];
    let (mut q, mut angolo) = (false, false);
    for c in piatto.chars() {
        match c { '"' => q = !q, '<' if !q => angolo = true, '>' if !q => angolo = false, ',' | ';' if !q && !angolo => { pezzi.push(String::new()); continue } _ => {} }
        pezzi.last_mut().expect("mai vuoto").push(c);
    }
    let mut out = vec![];
    for p in pezzi.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let (nome, ind) = match (p.rfind('<'), p.ends_with('>')) {
            (Some(i), true) => (p[..i].trim().trim_matches('"').replace("\\\"", "\"").trim().to_string(), p[i + 1..p.len() - 1].trim()),
            _ => (String::new(), p),
        };
        if !indirizzo_valido(ind) { return Err(Errore::Dati(tr!("Indirizzo non valido: {0}", ind))) }
        out.push(Indirizzo { name: nome, address: ind.into() });
    }
    Ok(out)
}

pub struct Pronto { pub crudo: Vec<u8>, pub id: String }

/// Costruisce il messaggio una volta sola: gli stessi byte vanno al destinatario e in Inviati.
/// `html` e `testo` arrivano già puliti da `uscita_a_parte`. Il Bcc resta nella copia locale e viene tolto da `per_invio`.
pub fn componi(a: &Account, b: &Bozza, (mut html, testo): (String, String), file: &[File]) -> Esito<(Pronto, Vec<Indirizzo>)> {
    let (to, cc, bcc) = (destinatari(&b.to)?, destinatari(&b.cc)?, destinatari(&b.bcc)?);
    let lista = |l: &[Indirizzo]| Address::new_list(l.iter().map(|i| Address::new_address((!i.name.is_empty()).then(|| i.name.clone()), i.address.clone())).collect());

    // Le immagini incollate nel testo diventano allegati veri: molti programmi non mostrano i `data:`.
    static INCOLLATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"src="data:(image/[a-z0-9.+-]+);base64,([A-Za-z0-9+/=]+)""#).unwrap());
    let dominio = a.email.rsplit('@').next().filter(|d| !d.is_empty()).unwrap_or("localhost").to_string();
    let mut incollate = vec![];
    html = INCOLLATA.replace_all(&html, |c: &regex::Captures| {
        use base64::Engine;
        let Ok(d) = base64::engine::general_purpose::STANDARD.decode(&c[2]) else { return String::new() };
        let cid = format!("{}@{dominio}", cifra::b64u(&cifra::casuali::<12>()));
        let est = c[1].trim_start_matches("image/").to_string();
        incollate.push(MimePart::new(c[1].to_string(), d).inline().cid(cid.clone()).header("Content-Disposition", mail_builder::headers::content_type::ContentType::new("inline").attribute("filename", format!("immagine-{}.{est}", incollate.len() + 1))));
        format!("src=\"cid:{cid}\"")
    }).into_owned();

    let corpo_html = MimePart::new("text/html; charset=utf-8".to_string().split(';').next().unwrap_or("text/html").to_string(), html);
    let corpo_html = if incollate.is_empty() { corpo_html } else {
        let mut p = vec![corpo_html];
        p.extend(incollate);
        MimePart::new("multipart/related", p)
    };
    let mut corpo = MimePart::new("multipart/alternative", vec![MimePart::new("text/plain", testo), corpo_html]);
    if !file.is_empty() {
        let mut p = vec![corpo];
        p.extend(file.iter().map(|f| {
            let t = f.tipo.split(';').next().unwrap_or("").trim().to_lowercase();
            let ok = t.split_once('/').is_some_and(|(a, b)| [a, b].iter().all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&c)))) && !t.starts_with("multipart/") && !t.starts_with("message/");
            MimePart::new(if ok { t } else { "application/octet-stream".into() }, f.dati.clone()).attachment(f.nome.chars().map(|c| if c.is_control() { '_' } else { c }).collect::<String>())
        }));
        corpo = MimePart::new("multipart/mixed", p);
    }
    let id = format!("{}@{dominio}", cifra::nuovo_id());
    let nudo = |s: &str| s.trim_matches(['<', '>']).to_string();
    let risposta = b.in_reply_to.as_ref().filter(|r| ID.is_match(r)).map(|r| nudo(r));
    let mut rif: Vec<String> = b.references.iter().filter(|r| ID.is_match(r)).map(|r| nudo(r)).collect();
    if rif.len() > 30 { rif.drain(1..rif.len() - 29); }
    if let Some(r) = &risposta && !rif.contains(r) { rif.push(r.clone()) }

    let mut m = MessageBuilder::new().from(lista(&[Indirizzo { name: a.display_name.clone(), address: a.email.clone() }]).unwrap_unico()).message_id(id.clone())
        .subject(b.subject.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>()).date(adesso() / 1000);
    if !to.is_empty() { m = m.to(lista(&to)) }
    if !cc.is_empty() { m = m.cc(lista(&cc)) }
    if !bcc.is_empty() { m = m.bcc(lista(&bcc)) }
    if let Some(r) = risposta { m = m.in_reply_to(r) }
    if !rif.is_empty() { m = m.references(MessageId::from(rif)) }
    let crudo = m.body(corpo).write_to_vec().map_err(|e| Errore::Interno(e.to_string()))?;
    Ok((Pronto { crudo, id: format!("<{id}>") }, [to, cc, bcc].concat()))
}
trait Unico { fn unwrap_unico(self) -> Self; }
impl Unico for Address<'_> {
    fn unwrap_unico(self) -> Self { match self { Address::List(mut l) if l.len() == 1 => l.remove(0), a => a } }
}

/// Toglie il Bcc e aggiorna la data, lasciando intatto tutto il resto.
pub fn per_invio(crudo: &[u8], quando: i64) -> Vec<u8> {
    let fine = crudo.windows(4).position(|w| w == b"\r\n\r\n").map_or(crudo.len(), |p| p + 2);
    let (mut out, mut salta) = (Vec::with_capacity(crudo.len()), false);
    for r in crudo[..fine].split_inclusive(|c| *c == b'\n') {
        if !matches!(r.first(), Some(b' ' | b'\t')) {
            let n = r.split(|c| *c == b':').next().unwrap_or_default().to_ascii_lowercase();
            salta = n == b"bcc";
            if n == b"date" {
                salta = true;
                out.extend(format!("Date: {}\r\n", DateTime::from_timestamp(quando / 1000).to_rfc822()).as_bytes());
            }
        }
        if !salta { out.extend(r) }
    }
    out.extend(&crudo[fine..]);
    out
}
/// Tutti i destinatari di un messaggio composto da noi, Bcc compreso.
pub fn destinatari_di(crudo: &[u8]) -> Vec<String> {
    let Some(m) = MessageParser::default().parse_headers(crudo) else { return vec![] };
    let mut l: Vec<String> = [m.to(), m.cc(), m.bcc()].into_iter().flatten().flat_map(|l| l.mailboxes().filter_map(|m| m.address().map(String::from)).collect::<Vec<_>>()).collect();
    l.sort();
    l.dedup();
    l
}

/// Che cosa fare quando non si sa se un messaggio è partito. `copia`: la copia in Inviati la salva Posta, e solo dopo la
/// conferma, quindi lì il messaggio non si troverebbe comunque.
pub fn incerto(copia: bool) -> String {
    if copia { tr!("Potrebbe essere partito lo stesso, e in Inviati non lo vedresti: chiedi al destinatario prima di rispedirlo.") }
    else { tr!("Potrebbe essere partito lo stesso: guarda in Inviati prima di rispedirlo.") }
}
fn di_smtp(e: lettre::transport::smtp::Error, host: &str, copia: bool) -> Errore {
    let testo = { let mut s = e.to_string(); let mut c = std::error::Error::source(&e); while let Some(x) = c { s = format!("{s}: {x}"); c = x.source(); } s };
    if let Some(c) = e.status() {
        let c = c.to_string();
        if testo.contains("5.7.139") || testo.contains("SmtpClientAuthentication") { return Errore::Server(tr!("L'amministratore ha spento l'invio dai programmi di posta per questa casella: in Exchange va acceso \"Authenticated SMTP\"")) }
        if ["530", "534", "535", "538"].contains(&c.as_str()) { return Errore::Server(tr!("SMTP {0}: accesso rifiutato, controlla nome utente e password", host)) }
        let m = format!("SMTP {host}: {testo}");
        return if e.is_transient() { Errore::Rete(m) } else { Errore::Server(m) };
    }
    if e.is_tls() || testo.contains("certificate") { return Errore::Server(tr!("SMTP {0}: connessione cifrata non riuscita: {1}", host, testo)) }
    if e.is_client() { return Errore::Server(format!("SMTP {host}: {testo}")) }
    if testo.starts_with("Connection error") { return Errore::Rete(tr!("SMTP {0}: impossibile collegarsi ({1})", host, testo)) }
    // Il collegamento è caduto a metà: il messaggio potrebbe essere partito, quindi non si ritenta da soli.
    Errore::Server(tr!("SMTP {0}: il server non ha confermato l'invio ({1}). {2}", host, testo, incerto(copia)))
}
/// Come `di_smtp`, per una casella: se si entra dal sito di Google o Microsoft la password non c'entra.
fn rifiutato(e: lettre::transport::smtp::Error, s: &Server, copia: bool) -> Errore {
    crate::oauth::scorda(s);
    let no = e.status().is_some_and(|c| ["530", "534", "535", "538"].contains(&c.to_string().as_str()));
    match (di_smtp(e, &s.host, copia), &s.oauth) {
        (Errore::Server(m), Some(c)) if no && !m.contains("Authenticated SMTP") => Errore::Server(tr!("SMTP {0}: {1} ha rifiutato l'accesso, ricollega la casella con \"Continua con {1}\"", s.host, c.chi.nome())),
        (e, _) => e,
    }
}
async fn trasporto(s: &Server, interni: bool) -> Esito<AsyncSmtpTransport<Tokio1Executor>> {
    let s = &crate::oauth::pronto(s).await?;
    // Ci si collega proprio all'indirizzo controllato; il nome serve per verificare il certificato.
    let ind = rete::risolvi(&s.host, s.port, interni).await.map_err(|e| match e { Errore::Rete(m) => Errore::Rete(format!("SMTP {}: {m}", s.host)), Errore::Server(m) => Errore::Server(format!("SMTP {}: {m}", s.host)), e => e })?;
    let ip = ind.iter().find(|a| a.is_ipv4()).or(ind.first()).expect("almeno uno").ip().to_string();
    let par = || TlsParameters::new(s.host.clone()).map_err(|e| di_smtp(e, &s.host, false));
    let mut b = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(ip).port(s.port).timeout(Some(Duration::from_secs(60)))
        .hello_name(lettre::transport::smtp::extension::ClientId::Domain("localhost".into()))
        .tls(match s.tls { Tls::Tls => LTls::Wrapper(par()?), Tls::Starttls => LTls::Required(par()?), Tls::None => LTls::None });
    if !s.user.is_empty() { b = b.credentials(Credentials::new(s.user.clone(), s.password.clone())) }
    if s.oauth.is_some() { b = b.authentication(vec![Mechanism::Xoauth2]) }
    Ok(b.build())
}
pub async fn prova_smtp(s: &Server, interni: bool) -> Esito<()> {
    let ok = trasporto(s, interni).await?.test_connection().await.map_err(|e| rifiutato(e, s, false))?;
    ok.then_some(()).ok_or_else(|| Errore::Rete(tr!("SMTP {0}: il server non risponde", s.host)))
}
/// Errore::Rete = si può riprovare: il messaggio non è stato accettato.
pub async fn spedisci(a: &Account, crudo: &[u8], quando: i64, interni: bool) -> Esito<Vec<u8>> {
    let ind = |s: &str| s.parse::<lettre::Address>().map_err(|_| Errore::Dati(tr!("Indirizzo non valido: {0}", s)));
    let dest = destinatari_di(crudo).iter().map(|d| ind(d)).collect::<Esito<Vec<_>>>()?;
    let busta = Envelope::new(Some(ind(&a.email)?), dest).map_err(|_| Errore::Dati(tr!("Aggiungi almeno un destinatario")))?;
    let via = per_invio(crudo, quando);
    trasporto(&a.smtp, interni).await?.send_raw(&busta, &via).await.map_err(|e| rifiutato(e, &a.smtp, a.append_sent))?;
    Ok(via)
}

#[cfg(test)]
mod prove {
    use super::*;
    fn casella() -> Account {
        let s = Server { host: "x".into(), port: 1, tls: Tls::None, user: String::new(), password: String::new(), oauth: None };
        Account { id: "1".into(), name: "A".into(), display_name: "Anna Bì".into(), email: "anna@x.it".into(), color: String::new(), imap: s.clone(), smtp: s, append_sent: true, oauth: None }
    }
    fn bozza() -> Bozza {
        Bozza { account_id: "1".into(), to: "Bruno \"B\" <b@y.it>, c@z.it".into(), cc: String::new(), bcc: "nascosto@w.it".into(), subject: "Città\r\nBcc: x@y.it".into(), html: "<p>Ciao</p><img src=\"data:image/png;base64,AAAA\">".into(),
            in_reply_to: Some("<1@x>".into()), references: vec!["<0@x>".into(), "rotto".into()], forward_from: None, replace_draft: None, answering: None, send_at: None, undo_seconds: 0, autosave: None, track: false, track_notice: false }
    }
    #[test]
    fn composizione() {
        let (p, d) = componi(&casella(), &bozza(), { let h = crate::pulizia::pulisci_in_uscita(&bozza().html); let t = crate::pulizia::testo_da_html(&h); (h, t) }, &[File { nome: "è.txt".into(), tipo: "text/plain".into(), dati: b"dati".to_vec() }]).unwrap();
        assert_eq!(d.len(), 3);
        let l = crate::messaggio::leggi(&p.crudo);
        assert_eq!(l.oggetto.split_whitespace().collect::<Vec<_>>().join(" "), "Città Bcc: x@y.it");
        assert_eq!((l.da[0].name.as_str(), l.a.len(), l.bcc.len(), l.filo.references.len()), ("Anna Bì", 2, 1, 2));
        assert_eq!(l.filo.message_id.as_ref(), Some(&p.id));
        assert!(l.html.as_ref().unwrap().contains("cid:") && l.testo.as_ref().unwrap().contains("Ciao"));
        assert_eq!(l.allegati.len(), 2);
        assert!(l.allegati.iter().any(|a| a.nome.as_deref() == Some("è.txt") && a.dati == b"dati"), "{:?}", l.allegati.iter().map(|a| &a.nome).collect::<Vec<_>>());
        assert_eq!(destinatari_di(&p.crudo), ["b@y.it", "c@z.it", "nascosto@w.it"]);
        let v = per_invio(&p.crudo, 1767268800000);
        let t = String::from_utf8_lossy(&v);
        assert!(!t.contains("nascosto@w.it") && t.contains("1 Jan 2026 12:00:00") && t.matches("\nDate:").count() <= 1, "{}", &t[..600]);
        assert_eq!(crate::messaggio::leggi(&v).allegati.len(), 2);
    }
    #[test]
    fn indirizzi_scritti() {
        assert_eq!(destinatari("\"Rossi, Mario\" <m@x.it>; a@b.it,").unwrap(), [Indirizzo { name: "Rossi, Mario".into(), address: "m@x.it".into() }, Indirizzo { name: String::new(), address: "a@b.it".into() }]);
        for s in ["non un indirizzo", "a@b", "a@b.it\r\nBcc: c@d.it", "<>"] { assert!(destinatari(s).is_err(), "{s}") }
        assert!(destinatari("  ").unwrap().is_empty());
    }
}
