//! Pixel di tracciamento: immagini che servono solo a far sapere a chi ha spedito se, quando e quante volte un messaggio
//! viene aperto. Si riconoscono in due modi: dall'indirizzo, per i servizi più usati, e dal fatto che non si vedono.
//! Un'immagine visibile di un servizio sconosciuto può tracciare lo stesso: da fuori non si distingue da una foto.
use html5ever::{Attribute, buffer_queue::BufferQueue, tendril::StrTendril, tokenizer::{states::RawKind, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer}};
use std::{cell::RefCell, collections::HashSet};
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

/// "1", "1px", " 0 " -> numero di punti; percentuali e altre misure non dicono quanto è grande.
fn punti(v: &str) -> Option<f32> {
    let v = v.trim().to_lowercase();
    let v = v.trim_end_matches("!important").trim();
    v.strip_suffix("px").or_else(|| v.strip_suffix("pt")).unwrap_or(v).trim().parse().ok()
}
fn non_si_vede(a: &[Attribute]) -> bool {
    let leggi = |n: &str| a.iter().find(|x| &*x.name.local == n).map(|x| &*x.value);
    let stile: Vec<(String, &str)> = leggi("style").unwrap_or("").split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v)).collect();
    // Vale l'ultima dichiarazione, come nel browser; `max-` conta solo se rimpicciolisce.
    let regola = |n: &str| stile.iter().rev().find(|d| d.0 == n).map(|d| d.1);
    let lato = |n: &str| { let base = regola(n).or_else(|| leggi(n)).and_then(punti); let max = regola(&format!("max-{n}")).and_then(punti); match (base, max) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) } };
    let detto = |n: &str, v: &str| regola(n).is_some_and(|x| x.to_lowercase().trim_end_matches("!important").trim() == v || x.to_lowercase().split_whitespace().next() == Some(v));
    let misura = match (lato("width"), lato("height")) { (Some(w), Some(h)) => w <= 0. || h <= 0. || w <= 2. && h <= 2., (Some(x), None) | (None, Some(x)) => x <= 1., _ => false };
    // Con una classe può essere il logo per il tema scuro, nascosto finché non serve.
    let spenta = detto("display", "none") && leggi("class").is_none() && leggi("id").is_none();
    misura || spenta || detto("visibility", "hidden") || regola("opacity").and_then(punti).is_some_and(|o| o <= 0.01)
}

#[derive(Default)]
struct Cerca(RefCell<HashSet<String>>);
impl TokenSink for Cerca {
    type Handle = ();
    fn process_token(&self, t: Token, _: u64) -> TokenSinkResult<()> {
        let Token::TagToken(Tag { kind: TagKind::StartTag, name, attrs, .. }) = t else { return TokenSinkResult::Continue };
        match &*name {
            // Ciò che sta qui dentro è testo, non immagini: letto come HTML potrebbe nascondere quello che segue.
            "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
            "style" | "xmp" | "iframe" | "noembed" | "noframes" => return TokenSinkResult::RawData(RawKind::Rawtext),
            "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
            // Il browser legge "image" come "img".
            "img" | "image" if non_si_vede(&attrs) => if let Some(s) = attrs.iter().find(|a| &*a.name.local == "src") { self.0.borrow_mut().insert(intero(&s.value)); },
            _ => {}
        }
        TokenSinkResult::Continue
    }
}
/// Indirizzi delle immagini messe in modo che non si vedano.
pub fn invisibili(html: &str) -> HashSet<String> {
    let t = Tokenizer::new(Cerca::default(), Default::default());
    let q = BufferQueue::default();
    q.push_back(StrTendril::from_slice(html));
    // Alla fine di uno <script> il lettore si ferma e aspetta: si riprende finché c'è testo.
    while !q.is_empty() { let _ = t.feed(&q); }
    t.end();
    t.sink.0.take()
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
        let si = |t: &str| invisibili(&format!("<p>x</p><img src='https://a.example/p?a=1&amp;b=2' {t}>")).contains("https://a.example/p?a=1&b=2");
        for t in ["width=1 height=1", "width='1px' HEIGHT=1", "height=0 width=0", "width=1", "style='width:1px;height:1px'", "style='width:1px !important;height:1px!important'", "width=600 height=300 style='max-height:0'", "style='display:none'",
            "style='display: none !important;'", "style='visibility:hidden'", "style='opacity:0'", "width=600 height=0"] { assert!(si(t), "{t}") }
        for t in ["", "width=600", "width=600 height=1", "width=1 height=20", "width='100%'", "class=scuro style='display:none'", "style='opacity:.9'", "width=1 height=1 style='width:40px;height:40px'", "style='max-width:100%'"] { assert!(!si(t), "{t}") }
        assert!(invisibili("<IMG WIDTH=1 HEIGHT=1 SRC=//a.example/x>").contains("https://a.example/x"));
        // Uno script o un commento aperti a metà non devono nascondere il pixel che segue.
        for prima in ["<script>var a = \"<img src='\"</script>", "<style>a{content:'<img src=\"'}</style>", "<!-- <img src=' -->", "<script></script><script>x</script>", "<title><img src='</title>"] { assert_eq!(invisibili(&format!("{prima}<img src=https://a.example/x width=1 height=1>")).len(), 1, "{prima}") }
    }
}
