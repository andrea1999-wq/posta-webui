//! Pixel di tracciamento: immagini che servono solo a far sapere a chi ha spedito se, quando e quante volte un messaggio
//! viene aperto. Prima di scaricarle si riconoscono dall'indirizzo, per i servizi più usati, e dal fatto che non si vedono:
//! per misura, perché nascoste (loro o il blocco che le contiene, con lo stile scritto lì o nel foglio di stile) o fuori
//! dalla pagina. Quelle che non dicono nulla di sé si scoprono solo dopo, dalla misura vera: allora lo si dice.
//! Un'immagine visibile di un servizio sconosciuto può tracciare lo stesso: da fuori non si distingue da una foto.
use crate::cifra;
use html5ever::{Attribute, buffer_queue::BufferQueue, tendril::StrTendril, tokenizer::{states::RawKind, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer}};
use regex::Regex;
use std::{cell::RefCell, collections::{HashMap, HashSet}, sync::LazyLock};
use url::Url;

/// Dominio (vale anche per i suoi sottodomini; `nome.*` = con qualsiasi finale), pezzo dell'indirizzo che lo distingue da
/// un'immagine normale (vuoto = quel dominio fa solo questo), nome da mostrare.
const NOTI: &[(&str, &str, &str)] = &[
    ("awstrack.me", "", "Amazon"), ("amazon-adsystem.com", "", "Amazon"), ("amazon.*", "/gp/r.html", "Amazon"), ("amazon.*", "/gp/forum/email/tracking", "Amazon"),
    ("google-analytics.com", "", "Google"), ("analytics.google.com", "", "Google"), ("googletagmanager.com", "", "Google"), ("doubleclick.net", "", "Google"), ("googleadservices.com", "", "Google"),
    ("googlesyndication.com", "", "Google"), ("google.*", "/ads/", "Google"), ("google.*", "/pagead/", "Google"), ("google.com", "/appserve/mkt/img/", "Google"), ("notifications.google.com", "/g/img/", "Google"),
    ("notifications.googleapis.com", "/email/t/", "Google"),
    ("facebook.com", "/tr?", "Meta"), ("facebook.com", "/tr/", "Meta"), ("facebook.com", "/email_open_log_pic.php", "Meta"),
    ("linkedin.com", "/emimp/", "LinkedIn"), ("ads.linkedin.com", "", "LinkedIn"), ("twitter.com", "/scribe/ibis", "X"), ("analytics.twitter.com", "", "X"), ("ads-twitter.com", "", "X"),
    ("ebay.*", "/roveropen/", "eBay"), ("t.paypal.com", "", "PayPal"), ("bat.bing.com", "", "Microsoft"), ("clarity.ms", "", "Microsoft"),
    ("list-manage.com", "/track/open", "Mailchimp"), ("mandrillapp.com", "/track/open", "Mailchimp"), ("klaviyomail.com", "/o/", "Klaviyo"), ("sendgrid.net", "/wf/open", "SendGrid"), ("mjt.lu", "/oo/", "Mailjet"),
    ("track.hubspot.com", "", "HubSpot"), ("hubspotemail.net", "/e2t/to/", "HubSpot"), ("hubspotlinks.com", "", "HubSpot"), ("pstmrk.it", "/open", "Postmark"), ("mailgun.org", "/o/", "Mailgun"),
    ("exct.net", "/open.aspx", "Salesforce"), ("exacttarget.com", "/open.aspx", "Salesforce"), ("pardot.com", "/r/", "Salesforce"), ("customeriomail.com", "/e/o/", "Customer.io"), ("sendibt1.com", "", "Brevo"),
    ("sendibt2.com", "", "Brevo"), ("sendibt3.com", "", "Brevo"), ("sparkpostmail.com", "/q/", "SparkPost"), ("getresponse.com", "/open.html", "GetResponse"), ("mailtrack.io", "", "Mailtrack"),
    ("mailtrackpixel.com", "", "Mailtrack"), ("yesware.com", "/t/", "Yesware"), ("mailfoogae.appspot.com", "", "Streak"), ("r.superhuman.com", "", "Superhuman"), ("emltrk.com", "", "Litmus"),
    ("returnpath.net", "/pixel.gif", "Validity"), ("demdex.net", "", "Adobe"), ("omtrdc.net", "", "Adobe"), ("2o7.net", "", "Adobe"), ("scorecardresearch.com", "", "Comscore"), ("criteo.com", "", "Criteo"),
    ("tr.snapchat.com", "", "Snapchat"), ("ct.pinterest.com", "", "Pinterest"), ("analytics.tiktok.com", "", "TikTok"), ("pixel.wp.com", "", "WordPress"), ("stats.wp.com", "", "WordPress"), ("quantserve.com", "", "Quantcast"),
    ("mc.yandex.ru", "", "Yandex"), ("adnxs.com", "", "Microsoft"), ("hotjar.com", "", "Hotjar"),
];
/// Percorsi che i programmi per newsletter usano solo per contare le aperture, anche sul dominio di chi spedisce.
const PERCORSI: &[&str] = &["/wf/open?", "/track/open.php", "/e2t/to/", "/open.aspx?", "/trk/open", "/email/open.gif", "/email_open_log_pic.php"];

fn ospita(host: &str, regola: &str) -> bool {
    match regola.strip_suffix(".*") {
        // "amazon.de", "www.amazon.co.uk", ma non "amazon.negozio.example.com".
        Some(n) => { let p: Vec<&str> = host.split('.').collect(); p.iter().rposition(|x| *x == n).is_some_and(|i| match &p[i + 1..] { [_] => true, [a, b] => a.len() <= 3 && b.len() == 2, _ => false }) }
        None => host == regola || host.strip_suffix(regola).is_some_and(|x| x.ends_with('.')),
    }
}
/// Chi c'è dietro un indirizzo che serve solo a tracciare.
pub fn noto(u: &Url) -> Option<String> {
    let host = u.host_str()?.trim_end_matches('.').to_lowercase();
    let via = format!("{}{}", u.path(), u.query().map(|q| format!("?{q}")).unwrap_or_default()).to_lowercase();
    if let Some(r) = NOTI.iter().find(|r| ospita(&host, r.0) && via.contains(r.1)) { return Some(r.2.into()) }
    PERCORSI.iter().any(|p| via.contains(p)).then(|| nome(u))
}
/// Per i servizi senza nome si mostra il server che avrebbe ricevuto la richiesta.
pub fn nome(u: &Url) -> String {
    NOTI.iter().find(|r| u.host_str().is_some_and(|h| ospita(&h.to_lowercase(), r.0))).map_or_else(|| u.host_str().unwrap_or("").trim_start_matches("www.").chars().take(80).collect(), |r| r.2.into())
}

/// Indirizzo di un'immagine come lo si confronta e lo si scarica.
pub fn intero(u: &str) -> String { let u = u.trim(); if u.starts_with("//") { format!("https:{u}") } else { u.to_string() } }

/// "1", "1px", " 0 ", "0em" -> numero di punti; percentuali e altre misure, se non sono zero, non dicono quanto è grande.
fn punti(v: &str) -> Option<f32> {
    let v = v.trim().to_lowercase();
    let v = v.trim_end_matches(';').trim_end_matches("!important").trim();
    let n = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(v.len());
    let x: f32 = v[..n].parse().ok()?;
    (x == 0. || matches!(v[n..].trim(), "" | "px" | "pt")).then_some(x)
}
type Regola = (String, String);
fn dichiarazioni(s: &str) -> impl Iterator<Item = Regola> + '_ { s.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())) }

/// Dai fogli di stile, le regole semplici (`.a`, `img.a`, `#a`, `img`): bastano a scoprire un'immagine rimpicciolita da una classe.
#[derive(Default)]
struct Fogli { regole: HashMap<String, Vec<Regola>>, /** Ciò che vale solo a volte (tema scuro, telefono): può far ricomparire qualcosa. */ a_volte: String }
impl Fogli {
    fn leggi(fogli: &[&str]) -> Self {
        static SEMPLICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[a-zA-Z][a-zA-Z0-9]*)?(?:[.#][\w-]+)?$").unwrap());
        static COMMENTI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/|<!--|-->").unwrap());
        let mut f = Fogli::default();
        for s in fogli {
            let s = COMMENTI.replace_all(s, "");
            let mut s = &*s;
            while let Some(i) = s.find(['{', ';', '}']) {
                let testa = s[..i].trim();
                if s.as_bytes()[i] != b'{' { s = &s[i + 1..]; continue }
                let speciale = testa.starts_with('@');
                let (mut dentro, mut fine) = (0usize, s.len());
                for (j, c) in s.bytes().enumerate().skip(i) {
                    match c { b'{' => dentro += 1, b'}' => { dentro -= 1; if dentro == 0 || !speciale { fine = j; break } } _ => {} }
                }
                let corpo = &s[i + 1..fine];
                if speciale { f.a_volte.push_str(corpo); f.a_volte.push('\n') } else {
                    for x in testa.split(',').map(str::trim).filter(|x| !x.is_empty() && SEMPLICE.is_match(x)) {
                        // I nomi dei tag non distinguono le maiuscole, le classi sì.
                        let n = x.find(['.', '#']).unwrap_or(x.len());
                        let r = f.regole.entry(format!("{}{}", x[..n].to_lowercase(), &x[n..])).or_default();
                        if r.len() < 100 { r.extend(dichiarazioni(corpo)) }
                    }
                }
                s = s.get(fine + 1..).unwrap_or("");
            }
        }
        f
    }
}
/// Ciò che si sa di un elemento: attributi e stile, nell'ordine in cui contano.
struct Aspetto<'a> { attr: &'a [Attribute], stile: Vec<Regola>, /** Nascosto ora, ma una regola per il tema scuro o il telefono parla di lui. */ torna: bool }
impl<'a> Aspetto<'a> {
    fn di(tag: &str, attr: &'a [Attribute], f: &Fogli) -> Self {
        let leggi = |n: &str| attr.iter().find(|x| &*x.name.local == n).map_or("", |x| &*x.value);
        let nomi: Vec<String> = leggi("class").split_whitespace().take(30).map(|c| format!(".{c}")).chain(Some(leggi("id").trim()).filter(|i| !i.is_empty()).map(|i| format!("#{i}"))).collect();
        let mut stile: Vec<Regola> = vec![];
        if !f.regole.is_empty() {
            stile.extend(f.regole.get(tag).into_iter().flatten().cloned());
            for n in &nomi { for k in [n.clone(), format!("{tag}{n}")] { stile.extend(f.regole.get(&k).into_iter().flatten().cloned()) } }
        }
        static COMMENTI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
        stile.extend(dichiarazioni(&COMMENTI.replace_all(leggi("style"), "")));
        stile.sort_by_key(|r| r.1.to_lowercase().contains("!important"));
        Aspetto { attr, stile, torna: nomi.iter().any(|n| f.a_volte.contains(&n[1..])) }
    }
    fn attributo(&self, n: &str) -> Option<&str> { self.attr.iter().find(|x| &*x.name.local == n).map(|x| &*x.value) }
    // Vale l'ultima dichiarazione, come nel browser; `max-` conta solo se rimpicciolisce.
    fn regola(&self, n: &str) -> Option<&str> { self.stile.iter().rev().find(|d| d.0 == n).map(|d| &*d.1) }
    fn detto(&self, n: &str, v: &str) -> bool { self.regola(n).is_some_and(|x| x.to_lowercase().trim_end_matches("!important").split_whitespace().next() == Some(v)) }
    fn lato(&self, n: &str) -> Option<f32> {
        let base = self.regola(n).or_else(|| self.attributo(n)).and_then(punti);
        match (base, self.regola(&format!("max-{n}")).and_then(punti)) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) }
    }
    /// Nascosto con tutto ciò che contiene.
    fn nascosto(&self) -> bool {
        if self.torna { return false }
        let zero = |n: &str| self.regola(n).and_then(punti).is_some_and(|x| x <= 0.);
        let lontano = |n: &str| self.regola(n).and_then(punti).is_some_and(|x| x <= -500.);
        // Alto zero ma con un margine interno è il trucco per tenere le proporzioni: lì il contenuto si vede.
        let chiuso = self.detto("overflow", "hidden") && ["height", "max-height", "width", "max-width"].iter().any(|n| zero(n)) && !self.stile.iter().any(|d| d.0.starts_with("padding") && !d.1.split_whitespace().all(|x| punti(x) == Some(0.)));
        self.detto("display", "none") || self.detto("visibility", "hidden") || self.regola("opacity").and_then(punti).is_some_and(|o| o <= 0.01) || chiuso
            || (self.detto("position", "absolute") || self.detto("position", "fixed")) && (lontano("left") || lontano("top") || lontano("right")) || lontano("margin-left") || lontano("margin-top")
            || self.regola("transform").is_some_and(|t| { let t: String = t.to_lowercase().split_whitespace().collect(); t.contains("scale(0)") || t.contains("scale(0,0)") })
    }
    fn minuscola(&self) -> bool {
        match (self.lato("width"), self.lato("height")) { (Some(w), Some(h)) => w <= 0. || h <= 0. || w <= 2. && h <= 2., (Some(x), None) | (None, Some(x)) => x <= 1., _ => false }
    }
    /// Nessuno ha detto quanto è grande né che cos'è.
    fn muta(&self) -> bool {
        ["width", "height", "class", "id"].iter().all(|n| self.attributo(n).is_none_or(|v| v.trim().is_empty())) && self.stile.iter().all(|d| !d.0.contains("width") && !d.0.contains("height")) && self.attributo("alt").is_none_or(|a| a.trim().is_empty())
    }
    fn sfondi(&self) -> Vec<String> {
        static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*))"#).unwrap());
        let mut v: Vec<String> = self.stile.iter().flat_map(|d| URL.captures_iter(&d.1).filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3)).map(|x| intero(x.as_str()))).collect::<Vec<_>>()).collect();
        v.extend(self.attributo("background").map(intero));
        v
    }
}
/// L'indirizzo dice di contare le aperture. Vale solo per le immagini che non dicono altro di sé, e mai per le foto.
fn sembra(u: &str) -> bool {
    let Ok(u) = Url::parse(u) else { return false };
    const PAROLE: &[&str] = &["open", "opens", "opened", "track", "tracking", "tracker", "trk", "pixel", "beacon"];
    let via = u.path().to_lowercase();
    if [".jpg", ".jpeg", ".png", ".webp", ".avif"].iter().any(|e| via.ends_with(e)) { return false }
    via.split(|c: char| !c.is_ascii_alphanumeric()).chain(u.host_str().and_then(|h| h.split('.').next())).any(|p| PAROLE.contains(&p))
}

#[derive(Default)]
pub struct Trovate { /** Immagini messe in modo che non si vedano. */ pub invisibili: HashSet<String>, /** Immagini di cui il messaggio non dice la misura: si guarda quella vera, una volta scaricate. */ pub mute: HashSet<String> }
#[derive(Default)]
struct Cerca { fogli: Fogli, trovate: RefCell<Trovate>, /** Elementi aperti, e quanti di loro sono nascosti. */ aperti: RefCell<(Vec<(String, bool)>, usize)> }
impl Cerca {
    fn chiudi(&self, nomi: &[&str], fino: &[&str]) {
        let mut a = self.aperti.borrow_mut();
        // Più in là di così un messaggio normale non arriva: si evita di ricominciare da capo a ogni tag.
        let Some(i) = a.0.iter().rev().take(500).position(|x| nomi.contains(&&*x.0) || fino.contains(&&*x.0)).map(|i| a.0.len() - 1 - i) else { return };
        if !nomi.contains(&&*a.0[i].0) { return }
        a.1 -= a.0[i..].iter().filter(|x| x.1).count();
        a.0.truncate(i);
    }
}
const SENZA_FINE: &[&str] = &["img", "image", "br", "hr", "meta", "link", "input", "col", "area", "base", "wbr", "embed", "source", "track", "param"];
impl TokenSink for Cerca {
    type Handle = ();
    fn process_token(&self, t: Token, _: u64) -> TokenSinkResult<()> {
        let Token::TagToken(Tag { kind, name, attrs, .. }) = t else { return TokenSinkResult::Continue };
        let name = &*name;
        if kind == TagKind::EndTag { self.chiudi(&[name], &[]); return TokenSinkResult::Continue }
        match name {
            // Ciò che sta qui dentro è testo, non immagini: letto come HTML potrebbe nascondere quello che segue.
            "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
            "style" | "xmp" | "iframe" | "noembed" | "noframes" => return TokenSinkResult::RawData(RawKind::Rawtext),
            "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
            // Questi si chiudono da soli quando ne comincia un altro.
            "p" | "div" | "table" | "ul" | "ol" | "h1" | "h2" | "h3" | "blockquote" => self.chiudi(&["p"], &["table", "td", "th", "div"]),
            "td" | "th" => self.chiudi(&["td", "th"], &["table"]),
            "tr" => self.chiudi(&["tr"], &["table"]),
            "tbody" | "tfoot" | "thead" => self.chiudi(&["tbody", "tfoot", "thead"], &["table"]),
            "li" => self.chiudi(&["li"], &["ul", "ol"]),
            _ => {}
        }
        let a = Aspetto::di(name, &attrs, &self.fogli);
        let nascosto = a.nascosto();
        let coperto = nascosto || self.aperti.borrow().1 > 0;
        let mut t = self.trovate.borrow_mut();
        // Il browser legge "image" come "img".
        if matches!(name, "img" | "image") {
            if let Some(u) = a.attributo("src").map(intero) {
                if coperto || a.minuscola() || a.muta() && sembra(&u) { t.invisibili.insert(u); } else if a.muta() { t.mute.insert(u); }
            }
        } else if coperto || a.lato("width").is_some_and(|w| w <= 2.) && a.lato("height").is_some_and(|h| h <= 2.) { t.invisibili.extend(a.sfondi()) }
        if !SENZA_FINE.contains(&name) { let mut p = self.aperti.borrow_mut(); p.0.push((name.into(), nascosto)); p.1 += usize::from(nascosto) }
        TokenSinkResult::Continue
    }
}
/// Guarda le immagini del messaggio senza scaricarle. `fogli`: il contenuto dei suoi `<style>`.
pub fn cerca(html: &str, fogli: &[&str]) -> Trovate {
    let t = Tokenizer::new(Cerca { fogli: Fogli::leggi(fogli), ..Default::default() }, Default::default());
    let q = BufferQueue::default();
    q.push_back(StrTendril::from_slice(html));
    // Alla fine di uno <script> il lettore si ferma e aspetta: si riprende finché c'è testo.
    while !q.is_empty() { let _ = t.feed(&q); }
    t.end();
    t.sink.trovate.take()
}
/// Un'immagine già scaricata (`data:`) che in realtà è un punto: GIF e PNG, i due formati con cui si fanno i pixel.
pub fn un_punto(dati: &str) -> bool {
    let Some((_, b)) = dati.split_once(";base64,") else { return false };
    let b = cifra::da_b64u(&b.get(..32).unwrap_or(b).trim_end_matches('=').replace('+', "-").replace('/', "_"));
    let (w, h) = match b.as_deref() {
        Some([b'G', b'I', b'F', b'8', _, _, a, b, c, d, ..]) => (u32::from(u16::from_le_bytes([*a, *b])), u32::from(u16::from_le_bytes([*c, *d]))),
        Some([0x89, b'P', b'N', b'G', _, _, _, _, _, _, _, _, _, _, _, _, a, b, c, d, e, f, g, h, ..]) => (u32::from_be_bytes([*a, *b, *c, *d]), u32::from_be_bytes([*e, *f, *g, *h])),
        _ => return false,
    };
    w <= 2 && h <= 2
}

#[cfg(test)]
mod prove {
    use super::*;
    fn chi(u: &str) -> Option<String> { noto(&Url::parse(u).unwrap()) }
    #[test]
    fn servizi_noti() {
        for (u, n) in [("https://abc.r.eu-west-1.awstrack.me/I0/0102/x=1", "Amazon"), ("https://www.amazon.de/gp/r.html?C=1&T=O", "Amazon"), ("https://www.amazon.co.uk/gp/r.html?C=1", "Amazon"), ("https://www.google-analytics.com/collect?v=1", "Google"),
            ("https://notifications.google.com/g/img/AD-x.gif", "Google"), ("https://ad.doubleclick.net/ddm/x", "Google"), ("https://www.facebook.com/tr?id=1", "Meta"), ("https://x.us1.list-manage.com/track/open.php?u=1", "Mailchimp"),
            ("https://u1.ct.sendgrid.net/wf/open?upn=1", "SendGrid"), ("https://click.negozio.example/wf/open?upn=1", "click.negozio.example")] { assert_eq!(chi(u).as_deref(), Some(n), "{u}") }
        for u in ["https://m.media-amazon.com/images/I/x.jpg", "https://www.amazon.de/images/logo.png", "https://lh3.googleusercontent.com/a.png", "https://www.google.com/images/logo.png", "https://amazon.negozio.example.com/gp/r.html", "https://notdoubleclick.net/a.png",
            "https://scontent.facebook.com/foto.jpg", "https://img.example.com/open.gif"] { assert_eq!(chi(u), None, "{u}") }
    }
    #[test]
    fn immagini_invisibili() {
        let invisibili = |h: &str| cerca(h, &crate::pulizia::fogli(h)).invisibili;
        let si = |t: &str| invisibili(&format!("<style>@media (prefers-color-scheme:dark){{.scuro{{display:block!important}}}}</style><p>x</p><img src='https://a.example/p?a=1&amp;b=2' {t}>")).contains("https://a.example/p?a=1&b=2");
        for t in ["width=1 height=1", "width='1px' HEIGHT=1", "height=0 width=0", "width=1", "style='width:1px;height:1px'", "style='width:1px !important;height:1px!important'", "width=600 height=300 style='max-height:0'", "style='display:none'",
            "style='display: none !important;'", "style='visibility:hidden'", "style='opacity:0'", "width=600 height=0",
            "style='width:0em'", "style='width:/**/1px;height:1px'", "class=altro style='display:none'", "style='position:absolute;left:-9999px'", "style='transform: scale( 0 )'"] { assert!(si(t), "{t}") }
        for t in ["", "width=600", "width=600 height=1", "width=1 height=20", "width='100%'", "class=scuro style='display:none'", "style='opacity:.9'", "width=1 height=1 style='width:40px;height:40px'", "style='max-width:100%'"] { assert!(!si(t), "{t}") }
        assert!(invisibili("<IMG WIDTH=1 HEIGHT=1 SRC=//a.example/x>").contains("https://a.example/x"));
        // Uno script o un commento aperti a metà non devono nascondere il pixel che segue.
        for prima in ["<script>var a = \"<img src='\"</script>", "<style>a{content:'<img src=\"'}</style>", "<!-- <img src=' -->", "<script></script><script>x</script>", "<title><img src='</title>"] { assert_eq!(invisibili(&format!("{prima}<img src=https://a.example/x width=1 height=1>")).len(), 1, "{prima}") }

        let casi: &[(&str, bool)] = &[
            // Dentro un blocco nascosto, come il testo di anteprima.
            ("<div style='display:none;max-height:0;overflow:hidden'>anteprima <b>x</b><img src=U></div>", true), ("<div style='display:none'>x</div><img src=U>", false), ("<div style='display:none'><p>a<p>b</div><img src=U>", false),
            ("<div style='max-height:0;overflow:hidden'><table><tr><td><img src=U width=600></table></div>", true), ("<div style='height:0;overflow:hidden;padding-bottom:50%'><img src=U></div>", false),
            ("<p style='display:none'>a<p><img src=U>", false), ("<table><tr><td style='display:none'>a<td><img src=U></table>", false), ("<table><tr style='display:none'><td><table><tr><td>a</table><img src=U></table>", true),
            // Con una classe: per sempre, o solo finché non serve.
            ("<style>.px, .q { width: 1px; height:1px }</style><img class=px src=U>", true), ("<style>/* x */ IMG.px{display:none}</style><img class=px src=U>", true), ("<style>.px{width:1px;height:1px}</style><img class=altra src=U>", false),
            ("<style>.tel{display:none} @media (max-width:600px){ .tel{display:block!important} }</style><div class=tel><img src=U></div>", false), ("<style>@import 'x'; @media print{.a{color:red}} #px{opacity:0}</style><img id=px src=U>", true),
            // Come sfondo.
            ("<table><tr><td width=1 height=1 background=U></table>", true), ("<div style=\"width:1px;height:1px;background:url('U')\"></div>", true), ("<td height=1 background=U>", false), ("<div style='background:url(U)'>x</div>", false),
            ("<style>.b{width:1px;height:1px;background-image:url(U)}</style><div class=b></div>", true),
        ];
        for (h, atteso) in casi { let h = h.replace('U', "https://a.example/x"); assert_eq!(invisibili(&h).contains("https://a.example/x"), *atteso, "{h}") }
        // Senza misure decide l'indirizzo, ma una foto non si tocca mai.
        for (h, inv, muta) in [("<img src='https://a.example/email/open/9f3'>", 1, 0), ("<img alt='' src='https://pixel.a.example/9f3'>", 1, 0), ("<img src='https://a.example/track/foto.jpg'>", 0, 1), ("<img src='https://a.example/9f3'>", 0, 1), ("<img alt='Saldi' src='https://a.example/open/9'>", 0, 0), ("<img width=600 src='https://a.example/open/9'>", 0, 0)] {
            let t = cerca(h, &[]);
            assert_eq!((t.invisibili.len(), t.mute.len()), (inv, muta), "{h}");
        }
        // Un messaggio costruito per far perdere tempo non ci riesce.
        let ora = std::time::Instant::now();
        cerca(&"<div style='display:none'><p>".repeat(50_000), &[&".a{".repeat(100_000), &"@media{".repeat(50_000)]);
        assert!(ora.elapsed().as_secs() < 8, "{:?}", ora.elapsed());
    }
    #[test]
    fn misura_vera() {
        assert!(un_punto("data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7"));
        assert!(un_punto("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII="));
        assert!(!un_punto("data:image/gif;base64,R0lGODlhyAAyAIAAAAAAAP///w==") && !un_punto("data:image/jpeg;base64,/9j/4AAQ") && !un_punto("x"));
    }
}
