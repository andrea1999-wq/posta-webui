use super::*;
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
fn cid() -> HashMap<String, Allegata> { [("logo@example.com".into(), Allegata::Dati(PIXEL.into())), ("dopo@x".into(), Allegata::Parte("2.1".into()))].into() }
fn giro(html: &str, remote: bool, dati: Option<&str>) -> Pulito {
    let p = pulisci(html, Fonti { cid: cid(), ..Default::default() }.into());
    if !remote { return p }
    let m = p.remote.iter().map(|u| (u.clone(), dati.map(String::from))).collect();
    pulisci(html, Fonti { remote: true, scaricate: m, cid: cid(), ..Default::default() }.into())
}
fn innocuo(nome: &str, p: &Pulito) {
    let tutto = format!("{}\n{}", p.html, p.css).replace("&quot;", "\"").replace("&#39;", "'");
    for r in [r"(?i)<script", r"(?i)<[^>]*\son[a-z]+\s*=", r"(?i)javascript:", r"(?i)vbscript:", r"(?i)expression\s*\(", r"(?i)<(iframe|frame|frameset|object|embed|applet|form|input|button|select|textarea|meta|link|base|svg|math|video|audio|isindex)\b",
        r"(?i)@import", r"(?i)-moz-binding|behavior\s*:", r"(?i)</style", r#"(?i)\b(src|background)\s*=\s*["']?(https?:|/)"#, r#"(?i)url\(\s*["']?(https?:|/|h)"#] {
        assert!(!Regex::new(r).unwrap().is_match(&tutto), "{nome}: {r}\n{tutto}");
    }
    for h in Regex::new(r#"(?i)href\s*=\s*["']?((https?:)?//[^"'\s>]+)"#).unwrap().captures_iter(&tutto) { assert!(h[1].contains("//ok.example.com"), "{nome}: {}", &h[1]) }
}
#[test]
fn messaggi_ostili() {
    let d = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hostile");
    let mut n = 0;
    for f in std::fs::read_dir(d).unwrap() {
        let f = f.unwrap().path();
        let h = std::fs::read_to_string(&f).unwrap();
        for r in [false, true] { innocuo(&f.display().to_string(), &giro(&h, r, Some(PIXEL))) }
        n += 1;
    }
    assert!(n >= 8);
    let leggi = |n: &str| std::fs::read_to_string(format!("{d}/{n}")).unwrap();
    let s = giro(&leggi("script-tags.html"), false, None);
    assert!(s.html.contains("<p>Hello</p>") && !s.html.contains("document.cookie"), "{}", s.html);
    let l = giro(&leggi("javascript-urls.html"), false, None).html;
    assert!(l.contains("https://ok.example.com/page") && l.contains("noopener noreferrer nofollow") && l.contains("_blank") && l.contains("mailto:user@example.com") && !l.contains("/relative/path") && !l.contains("data:text"), "{l}");
    let r = giro(&leggi("remote-pixels.html"), false, None);
    assert!(r.bloccate + r.pixel >= 5 && r.pixel >= 2 && !r.html.contains("tracker.example.com") && r.html.contains(PIXEL) && !r.html.contains("srcset"), "{} {}", r.bloccate, r.html);
    let a = giro(&leggi("remote-pixels.html"), true, Some(PIXEL));
    assert!(!a.remote.iter().any(|u| u.contains(":8443")), "le porte non comuni non si scaricano mai");
    assert_eq!(giro("<img src='https://img.example.com:8443/a.png' width=600>", true, Some(PIXEL)).bloccate, 1);
    let c = giro(&leggi("css-expressions.html"), false, None);
    assert!(c.css.contains("color: red") && !c.css.contains("blue") && c.html.contains("color: green"), "{}\n{}", c.css, c.html);
    let v = giro(&leggi("svg-payloads.html"), false, None);
    assert!(v.html.contains("<p>after</p>") && !v.html.contains("alert") && !v.html.to_lowercase().contains("svg"), "{}", v.html);
    assert!(!giro(&leggi("forms.html"), false, None).html.contains("textarea content"));
    assert!(!giro(&leggi("meta-refresh.html"), false, None).html.contains("Title text"));
}
/// The fence applies to the thread requesting it: the test runs in a separate thread.
#[test]
fn nel_recinto_si_pulisce_e_basta() {
    std::thread::spawn(|| {
        let segreto = std::env::temp_dir().join(format!("posta-recinto-{}", crypto::nuovo_id()));
        std::fs::write(&segreto, "x").unwrap();
        let ascolta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dove = ascolta.local_addr().unwrap();
        recinto(&[]).unwrap();
        let vietato = |e: std::io::Error| assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
        vietato(std::fs::read(&segreto).unwrap_err());
        vietato(std::fs::write(&segreto, "y").unwrap_err());
        vietato(std::fs::remove_file(&segreto).unwrap_err());
        vietato(std::net::TcpStream::connect(dove).unwrap_err());
        vietato(std::process::Command::new("/bin/true").spawn().unwrap_err());
        vietato(std::fs::read("/proc/self/environ").unwrap_err());
        let grande = "<table><tr><td style='color:red'>x</td></tr></table>".repeat(20_000);
        assert!(giro(&grande, false, None).html.contains("color") && pulisci_in_uscita("<p>a</p>").contains("a") && testo_da_html("<p>a</p>").contains('a'));
    }).join().unwrap();
}
#[test]
fn sfondo_del_corpo() {
    for (h, vuole) in [
        (r##"<html><head><title>x</title></head><body bgcolor="#0a1b2c" text="white" class="k"><p style="color:#fff">Ciao</p></body></html>"##, "background-color: #0a1b2c; color: white"),
        (r#"<BODY style="margin:0;background-color:#000000"><p>Ciao</p></BODY>"#, "margin: 0; background-color: #000000"),
        (r#"<body bgcolor=navy style='background: red'>Ciao</body>"#, "background-color: navy; background: red"),
    ] {
        let o = giro(h, false, None).html;
        assert!(o.starts_with("<div") && o.contains(vuole) && o.contains("Ciao") && !o.contains("body"), "{o}");
    }
    let o = giro(r#"<body onload="x()" style="background:url(https://t.example.com/a)" bgcolor="red;position:fixed"><script>1</script>Ciao"#, false, None).html;
    assert!(!o.contains("onload") && !o.contains("script") && !o.contains("example.com") && !o.contains("position"), "{o}");
}
#[test]
fn immagini() {
    for cattivo in ["https://img.example.com/a.png", "/api/x", "data:image/svg+xml;base64,PHN2Zz4=", "data:text/html;base64,PGI+", "javascript:alert(1)"] {
        let o = giro(r#"<img src="https://img.example.com/a.png" alt="A" width="40">"#, true, Some(cattivo));
        assert!(!o.html.contains("src=") && o.html.contains("alt=\"A\"") && o.bloccate == 1, "{}", o.html);
    }
    let o = giro(r#"<img src="cid:dopo@x"><p>testo src="parte-2"</p><img data-posta-part="9" alt="z">"#, false, None);
    assert!(o.html.contains(r#"<img data-posta-part="2.1""#) && !o.html.contains("part=\"9\"") && o.cid.contains("dopo@x"), "{}", o.html);
    let sfondo = r#"<style>.h{background-image:url(https://img.example.com/h.png);color:red}</style><div style="background: url('https://img.example.com/b.png') no-repeat; padding: 4px">x</div>"#;
    let si = giro(sfondo, true, Some(PIXEL));
    assert!(si.css.contains(PIXEL) && si.html.contains(PIXEL) && si.bloccate == 0);
    let no = giro(sfondo, true, None);
    assert!(no.css.contains("color: red") && no.html.contains("padding: 4px") && no.bloccate == 2 && !no.html.contains("url("));
}
#[test]
fn pixel_di_tracciamento() {
    let h = r#"<img src="https://img.example.com/foto.png" width="600"><img src="https://x.awstrack.me/I0/1"><img src="https://negozio.example.com/a?u=7" width="1" height="1"><div style="background:url(https://www.google-analytics.com/collect?a)">x</div>"#;
    for immagini in [false, true] {
        let p = giro(h, immagini, Some(PIXEL));
        assert_eq!((p.pixel, p.traccia.join(","), p.remote.len(), p.bloccate), (3, "Amazon,Google,negozio.example.com".into(), 1, usize::from(!immagini)), "{}", p.html);
        assert_eq!(p.html.matches(PIXEL).count(), usize::from(immagini));
    }
    let p = pulisci(h, Fonti { lascia_pixel: true, ..Default::default() }.into());
    assert_eq!((p.pixel, p.remote.len(), p.bloccate), (3, 4, 4));
    // Inside a block that is thrown away whole: never downloaded, but said.
    for (prima, dopo) in [("<object data=\"\">", "</object>"), ("<noscript>", "</noscript>"), ("<button>", "</button>")] {
        let p = giro(&format!(r#"<p>x</p>{prima}<img src="https://click.negozio.example.com/o/9" width="1" height="1">{dopo}"#), true, Some(PIXEL));
        assert_eq!((p.pixel, p.traccia.join(","), p.remote.len(), p.bloccate), (1, "click.negozio.example.com".into(), 0, 0), "{prima} {}", p.html);
    }
    let nostro = pulisci(r#"<object><img src="https://posta.example.com/i/a.gif" width="1" height="1"></object>"#, Fonti { nostre: "https://posta.example.com/i/".into(), ..Default::default() }.into());
    assert_eq!(nostro.pixel, 0);
    // What can't be recognised before is recognised after, and we say so.
    let muto = r#"<img src="https://negozio.example.com/9f3"><img src="https://negozio.example.com/logo.png" alt="Logo">"#;
    assert_eq!(giro(muto, false, None).passati.len(), 0);
    let dopo = giro(muto, true, Some(PIXEL));
    assert_eq!((dopo.pixel, dopo.passati.join(",")), (0, "negozio.example.com".into()));
    let nostro = pulisci(r#"<img src="https://posta.example.com/i/a.gif" width="1" height="1">"#, Fonti { nostre: "https://posta.example.com/i/".into(), ..Default::default() }.into());
    assert_eq!((nostro.pixel, nostro.bloccate), (0, 0));
    let esca = pulisci(&crate::openings::immagine("https://posta.example.com/i/", "a"), Fonti { nostre: "https://posta.example.com/i/".into(), ..Default::default() }.into());
    assert!(!esca.html.contains("/i/"), "{}", esca.html);
}
#[test]
fn attributi_a_migliaia() {
    let tanti = |sep: &str| (0..100_000).map(|i| format!("a{i}{sep}")).collect::<String>();
    for sep in [" ", "=1 ", "/", "=\"à > b\"", " = 'x' ", "\n"] {
        let h = format!("<b>à</b><p title=\"è\" {}>dopo</p {}><i>fine</i>", tanti(sep), tanti(sep));
        let c = pochi_attributi(&h);
        assert!(c.len() < 40_000 && c.starts_with("<b>à</b><p title=\"è\" a0") && c.contains(">dopo</p ") && c.ends_with("><i>fine</i>"), "{sep:?} {}", c.len());
    }
    // Never closed: the tag is cut, not the server's time.
    assert!(pochi_attributi(&format!("<p {}", tanti(" "))).len() < 10_000);
    // Ordinary messages pass untouched, also with many words in the text and in the values.
    let parole = "una parola = ' \" / ".repeat(3000);
    for h in [format!("<p class=x title='{}'>a < b</p>", "parola ".repeat(3000)), format!("<p>{parole}</p>"), "<br/><td a=1 b = \"2\"c='3'>".repeat(2000), String::new()] {
        assert!(matches!(pochi_attributi(&h), Cow::Borrowed(x) if x == h));
    }
    let p = pulisci(&format!("<p style=\"color:red\" {}>ciao</p>", tanti("=1 ")), Default::default());
    assert!(p.html.contains("color") && p.html.contains("ciao"), "{}", p.html);
}
#[test]
fn semplici_ed_elaborati() {
    assert!(!giro("<div>Ciao,<br><b>domani</b></div><blockquote>q</blockquote>", false, None).elaborato);
    assert!(giro(r##"<style>.a{color:red}.b{color:blue}.c{padding:0}.d{margin:0}.e{font-size:12px}</style><table width="600" bgcolor="#f0f0f0"><tr><td style="background-color:#fff">x</td></tr></table>"##, false, None).elaborato);
}
#[test]
fn in_uscita() {
    let o = pulisci_in_uscita(r#"<p onclick=x style="color:red;background:url(http://x)">Ciao <a href="javascript:x">a</a><a href="https://ok">b</a></p><img src="/api/attachment"><img src="data:image/png;base64,AAAA"><script>1</script>"#);
    assert!(o.contains(r#"<p style="color:red">"#) || o.contains(r#"<p style="color: red">"#), "{o}");
    assert!(!o.contains("javascript") && !o.contains("/api/") && !o.contains("script") && o.contains("https://ok") && o.contains("data:image/png;base64,AAAA"), "{o}");
    assert!(testo_da_html("<p>Here is the <b>report</b>.</p>").contains("Here is the"));
}
#[test]
fn in_uscita_resta_cio_che_fa_la_barra() {
    for (h, resta) in [
        (r#"<font style="font-size: 23px;">a</font>"#, &["font-size: 23px"][..]),
        (r#"<span style="font-family: &quot;Trebuchet MS&quot;, Helvetica, sans-serif; color: rgb(211, 47, 47); background-color: rgb(255, 241, 118);">a</span>"#, &["Trebuchet MS", "color: rgb(211, 47, 47)", "background-color: rgb(255, 241, 118)"]),
        (r#"<div style="text-align: justify;">a</div><h1>b</h1><h2>c</h2><hr><blockquote style="margin: 0 0 0 40px; border: none; padding: 0px;">d</blockquote>"#, &["text-align: justify", "<h1>b</h1>", "<h2>c</h2>", "<hr>", "margin: 0 0 0 40px", "border: none"]),
        (r#"<table style="border-collapse:collapse;width:100%"><tbody><tr><td style="border:1px solid #adb5bd;padding:6px 9px;min-width:40px;vertical-align:top">a</td></tr></tbody></table>"#, &["<table", "border-collapse: collapse", "width: 100%", "<td", "border: 1px solid #adb5bd", "padding: 6px 9px"]),
        (r#"<img src="data:image/png;base64,AAAA" alt="" width="250" style="max-width: 100%; height: auto; width: 250px;">"#, &["width=\"250\"", "max-width: 100%", "height: auto", "width: 250px"]),
        (r#"<img src="data:image/png;base64,AAAA" align="left" style="float: left; margin: 4px 14px 8px 0px;">"#, &["align=\"left\"", "float: left", "margin: 4px 14px 8px 0px"]),
        (r#"<div class="posta-firma">Anna<div class="posta-social"><a href="https://wa.me/39"><img src="data:image/png;base64,AAAA" width="24"></a></div></div>"#, &["class=\"posta-firma\"", "class=\"posta-social\"", "https://wa.me/39"]),
    ] {
        let o = pulisci_in_uscita(h);
        for r in resta { assert!(o.contains(r), "{r} manca in {o}"); }
    }
    assert!(!pulisci_in_uscita(r#"<p class="altro posta-firma">a</p>"#).contains("class"));
}
#[test]
fn solo_le_lunghissime_si_spezzano() {
    let u = format!("https://example.com/{}", "a1".repeat(40));
    let o = giro(&format!("<table><tr><td title=\"a > b {u}\">Commissioni di elaborazione <a href=\"{u}\">{u}</a></td><td>-€1.23</td></tr></table><p>uno&nbsp;due&nbsp;tre&nbsp;quattro&nbsp;cinque&nbsp;sei</p>"), false, None).html;
    assert_eq!(o.matches("overflow-wrap:anywhere").count(), 1, "{o}");
    assert!(o.contains(&format!("<span style=\"overflow-wrap:anywhere\">{u}</span></a>")) && o.contains(&format!("href=\"{u}\"")) && o.contains("Commissioni di elaborazione <a"), "{o}");
}
