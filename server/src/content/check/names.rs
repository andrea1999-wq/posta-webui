//! Domains that pass themselves off as others.

/// The part you buy: "a.b.example.co.uk" → "example.co.uk". An approximation is enough.
pub(crate) fn registrable_domain(d: &str) -> &str {
    let l: Vec<&str> = d.split('.').collect();
    let k = if l.len() > 2
        && l[l.len() - 1].len() == 2
        && ["co", "com", "org", "net", "gov", "gob", "edu", "ac", "or", "ne"].contains(&l[l.len() - 2])
    {
        3
    } else {
        2
    };
    if l.len() <= k {
        return d;
    }
    &d[l[..l.len() - k].iter().map(|x| x.len() + 1).sum::<usize>()..]
}
pub(super) fn label(d: &str) -> &str {
    registrable_domain(d).split('.').next().unwrap_or("")
}
pub(super) fn readable(d: &str) -> String {
    idna::domain_to_unicode(d).0
}
/// Greek or Cyrillic letters that look Latin.
pub(super) fn imitation(d: &str) -> bool {
    d.contains("xn--")
        && readable(d).split('.').any(|l| {
            l.chars().any(|c| matches!(c, '\u{370}'..='\u{52f}' | '\u{250}'..='\u{2af}' | '\u{1d00}'..='\u{1dbf}'))
        })
}
/// The names most imitated in fraud: (how it reads, word in the domain, real domains).
pub(super) const BRANDS: &[(&str, &str, &[&str])] = &[
    ("PayPal", "paypal", &["paypal", "paypal-communication", "paypalobjects"]),
    ("Amazon", "amazon", &["amazon", "amazonses", "amazonaws", "media-amazon", "amazonbusiness", "amazonpay"]),
    (
        "Microsoft",
        "microsoft",
        &[
            "microsoft",
            "microsoftonline",
            "microsoftemail",
            "outlook",
            "office",
            "live",
            "office365",
            "onmicrosoft",
            "sharepoint",
            "azure",
        ],
    ),
    (
        "Google",
        "google",
        &["google", "googlemail", "googleapis", "googleusercontent", "youtube", "goo", "withgoogle", "googlegroups"],
    ),
    ("Apple", "apple", &["apple", "icloud", "me"]),
    ("Netflix", "netflix", &["netflix"]),
    ("Facebook", "facebook", &["facebook", "facebookmail", "meta", "fb"]),
    ("Instagram", "instagram", &["instagram", "facebookmail", "meta"]),
    ("WhatsApp", "whatsapp", &["whatsapp", "meta"]),
    ("Poste Italiane", "posteitaliane", &["poste", "posteitaliane", "postepay"]),
    ("PostePay", "postepay", &["poste", "posteitaliane", "postepay"]),
    ("Intesa Sanpaolo", "intesasanpaolo", &["intesasanpaolo"]),
    ("UniCredit", "unicredit", &["unicredit", "unicreditgroup"]),
    ("Agenzia delle Entrate", "agenziaentrate", &["agenziaentrate", "gov"]),
    ("Commerzbank", "commerzbank", &["commerzbank"]),
    ("Deutsche Bank", "deutschebank", &["deutsche-bank", "deutschebank", "db"]),
    ("Booking.com", "booking", &["booking"]),
    ("eBay", "ebay", &["ebay", "ebay-kleinanzeigen"]),
    ("INPS", "inps", &["inps"]),
    ("PagoPA", "pagopa", &["pagopa"]),
    ("Nexi", "nexi", &["nexi", "nexigroup", "nexipayments"]),
    ("Aruba", "aruba", &["aruba", "arubapec"]),
    ("Fineco", "fineco", &["fineco", "finecobank"]),
    ("Banco BPM", "bancobpm", &["bancobpm"]),
    ("BPER", "bper", &["bper", "bperbanca"]),
    ("BNL", "bnl", &["bnl", "bnpparibas"]),
    ("Mediolanum", "mediolanum", &["mediolanum", "bancamediolanum"]),
    ("Revolut", "revolut", &["revolut"]),
    ("N26", "n26", &["n26"]),
    ("Satispay", "satispay", &["satispay"]),
    ("DHL", "dhl", &["dhl", "dhl-news", "dhlparcel", "dhlecommerce"]),
    ("FedEx", "fedex", &["fedex"]),
    ("Telepass", "telepass", &["telepass"]),
    ("Enel", "enel", &["enel", "enelenergia", "enelx"]),
    ("LinkedIn", "linkedin", &["linkedin"]),
    ("Spotify", "spotify", &["spotify"]),
    ("DocuSign", "docusign", &["docusign"]),
    ("Coinbase", "coinbase", &["coinbase"]),
    ("Binance", "binance", &["binance"]),
];
/// Also common words, or places.
pub(super) const COMMON: &[&str] = &["booking", "apple", "aruba"];
/// One letter wrong, missing or swapped with the next: "microsfot". Only for long names, short ones look like too many words.
pub(super) fn one_typo_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if b.len() < 8 || a.len() + 1 < b.len() || a.len() > b.len() + 1 || a == b {
        return false;
    }
    let i = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[i..], &b[i..]);
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => x == &y[1..],
        std::cmp::Ordering::Greater => &x[1..] == y,
        std::cmp::Ordering::Equal => {
            x[1..] == y[1..] || x.len() > 1 && x[0] == y[1] && x[1] == y[0] && x[2..] == y[2..]
        }
    }
}
/// "paypal" counts as PayPal only with a suffix brands use: anyone can buy "paypal.support".
pub(super) fn is_real(d: &str, real_domains: &[&str]) -> bool {
    let end = d.rsplit('.').next().unwrap_or("");
    let serious = ["com", "net", "org", "gov", "dev", "jobs", "news"].contains(&end)
        || end.len() == 2 && !["tk", "ml", "ga", "cf", "gq", "cc", "ws", "pw", "su", "to"].contains(&end);
    serious && real_domains.contains(&label(d))
}
/// A domain dressed up as another, explained.
pub(super) fn disguised(d: &str) -> Option<String> {
    let (e, who, r) = (label(d), registrable_domain(d), readable(d));
    if imitation(d) {
        return Some(tr!("{0} usa lettere di un altro alfabeto che sembrano uguali alle nostre", r));
    }
    for (name, word, real_domains) in BRANDS {
        if is_real(d, real_domains) {
            continue;
        }
        let similar: String = e
            .replace("rn", "m")
            .replace("vv", "w")
            .chars()
            .filter(|c| *c != '-')
            .map(|c| match c {
                '0' => 'o',
                '1' => 'l',
                '3' => 'e',
                '5' => 's',
                c => c,
            })
            .collect();
        // "apple" and "booking" with other suffixes really exist; the other names don't.
        if e == *word && COMMON.contains(word) {
            continue;
        }
        if similar == *word || one_typo_apart(&similar, word) {
            return Some(tr!("{0} imita il nome di {1}", r, name));
        }
        let below = &d[..d.len() - who.len()];
        if ["com", "it", "de"]
            .iter()
            .any(|t| below.starts_with(&format!("{word}.{t}.")) || below.contains(&format!(".{word}.{t}.")))
        {
            return Some(tr!("{0} finge di essere {1}, ma appartiene a {2}", r, name, who));
        }
        // "booking" and "apple" are also common words.
        if !COMMON.contains(word) && e.split('-').any(|p| p == *word) {
            return Some(tr!("{0} contiene il nome di {1}, ma non è un suo indirizzo", r, name));
        }
    }
    None
}
/// The known name someone uses without writing from its domain.
pub(super) fn pretends_to_be(name: &str, d: &str) -> Option<&'static str> {
    BRANDS.iter().find(|(x, _, real_domains)| !is_real(d, real_domains) && whole_word(name, x)).map(|x| x.0)
}
pub(super) const FREE: &[&str] = &[
    "gmail",
    "googlemail",
    "outlook",
    "hotmail",
    "live",
    "yahoo",
    "gmx",
    "web",
    "libero",
    "virgilio",
    "aol",
    "proton",
    "protonmail",
    "mail",
    "tutanota",
    "yandex",
];
pub(super) fn whole_word(text: &str, word: &str) -> bool {
    let (t, p) = (text.to_lowercase(), word.to_lowercase());
    t.match_indices(&p).any(|(i, _)| {
        !t[..i].chars().next_back().is_some_and(char::is_alphanumeric)
            && !t[i + p.len()..].chars().next().is_some_and(char::is_alphanumeric)
    })
}
