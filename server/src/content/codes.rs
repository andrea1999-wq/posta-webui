//! One-time codes (OTP) in a message: found so they can be copied with one tap, from the message and from its notification.
use regex::Regex;
use std::sync::LazyLock;

/// The code is written near the start: past this the rest of the message isn't looked at.
const MAX_TESTO: usize = 8000;
/// How far from the word "code", in bytes, the code itself can be: after it, or before ("123456 is your code").
const DOPO: usize = 160;
const PRIMA: usize = 60;
/// How far around the word "code" the message must talk about signing in: a long advert always mentions "access" or "security" somewhere.
const INTORNO: usize = 120;

/// What the message must talk about, or a number next to the word "code" is something else.
static CONTESTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)verif|\botp\b|\b2fa\b|one[- ]time|passcode|monouso|temporane|einmal|authenticat|autentic|authentifi|bestätig|anmeld|log[- ]?in|sign[- ]?(in|up)|accedere|accesso|access code|sicurezza|security|sicherheit|confirm|conferma|registra(ti|rti|zione)\b|two-(factor|step)|due (fattori|passaggi)").unwrap());
/// Any advert says them in its subject ("your security", "confirm"): they count only next to the code.
static DEBOLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(sicurezza|security|sicherheit|confirm|conferma|temporane)$").unwrap());
static PAROLA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[\p{L}-]*(codice|code|kode|\botp|\bpin)\b(\s+(?:di\s+)?[\p{L}]+)?").unwrap());
/// Codes that are not for signing in.
static ALTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)barcode|postcode|postleit|qr-?code|gutschein|rabatt|aktions|kunden|firmen|(codice|code|kode)\s+(sconto|promo\w*|swift|bic|abi|cab|lei|univoco|destinatario|societario|identificativo|fiscale|postale|ordine|cliente|articolo|prodotto|prenotazione|tributo|iban|fi|coupon|of|(di )?(tracciamento|spedizione|prenotazione))\b").unwrap());
static PRIMA_ALTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(promo\w*|discount|coupon|voucher|zip|postal|qr|bar|source|order|tracking|booking|referral|gift|country|area|product|error|status|dress|customer|client|company|registration|registry|reg\.?)[\s-]+$").unwrap());
static CANDIDATO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d(?:[ \x{a0}]\d){5}|\d{3}[ \x{a0}-]\d{3}|G-\d{6}|\d{4,8}|[A-Z0-9]{3,4}-[A-Z0-9]{3,4}|[A-Z0-9]{5,8}").unwrap());

/// A password for one time only, with capitals and small letters: accepted only right after its colon.
static PASSWORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:(?:password|parola chiave)\s+(?:monouso|temporanea|provvisoria)|(?:one[- ]time|single[- ]use|temporary)\s+password|(?:einmal|temporäres\s+)-?(?:passwort|kennwort))[^\n:]{0,20}:\s*([a-z0-9]{6,16})(?:\s|\.?$)").unwrap());

/// A lone number or acronym: not part of an address, a price, a date or a longer number.
fn isolato(t: &str, da: usize, a: usize) -> bool {
    let prima = t[..da].chars().next_back();
    if prima.is_some_and(|c| c.is_alphanumeric() || ".,/-+#€$£@_=&%".contains(c)) { return false }
    let mut dopo = t[a..].chars();
    match dopo.next() {
        None => true,
        Some(c) if c.is_alphanumeric() || "/_=@%€$£-".contains(c) => false,
        Some('.' | ',' | ':') => !dopo.next().is_some_and(char::is_alphanumeric),
        Some(' ' | '\u{a0}') => { let r = dopo.as_str(); !r.starts_with(['€', '$', '£', '%']) && !r.get(..3).is_some_and(|x| x.eq_ignore_ascii_case("eur") || x.eq_ignore_ascii_case("usd")) }
        Some(_) => true,
    }
}
fn valido(c: &str) -> bool {
    let cifre = c.chars().filter(char::is_ascii_digit).count();
    let lettere = c.chars().filter(char::is_ascii_alphabetic).count();
    // Four digits that look like a year almost always are one.
    let anno = c.len() == 4 && (c.starts_with("19") || c.starts_with("20"));
    // Letters alone only as two groups of four, the way devices write them ("WDJB-MJHT").
    cifre >= 4 && lettere == 0 && !anno || lettere > 0 && (cifre > 0 || c.len() == 9 && c.as_bytes()[4] == b'-')
}

/// "Registration number" is in every company's legal notes: a code next to it is the company's.
static NUMERO_REGISTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(numero|n[.°]|nr\.?) (di )?registrazione").unwrap());
/// The nearest place, going back, where the text can be cut.
fn confine(t: &str, i: usize) -> usize { (0..=i.min(t.len())).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0) }

pub fn trova(oggetto: &str, testo: &str) -> Option<String> {
    let t: String = format!("{oggetto}\n{}", testo.chars().take(MAX_TESTO).collect::<String>());
    if !CONTESTO.is_match(&t) { return None }
    let candidati: Vec<(usize, usize)> = CANDIDATO.find_iter(&t).filter(|m| valido(m.as_str()) && isolato(&t, m.start(), m.end())).map(|m| (m.start(), m.end())).collect();
    let password = || PASSWORD.captures(&t).map(|c| c[1].to_string()).filter(|c| valido(c));
    if candidati.is_empty() { return password() }
    let nel_soggetto = CONTESTO.find_iter(oggetto).any(|m| !DEBOLE.is_match(m.as_str()));
    let mut migliore: Option<(usize, usize, usize)> = None;
    for p in PAROLA.captures_iter(&t) {
        let (tutto, nome) = (p.get(0)?, p.get(1)?);
        if ALTRO.is_match(tutto.as_str()) || PRIMA_ALTRO.is_match(&t[..tutto.start()]) { continue }
        let intorno = &t[confine(&t, tutto.start().saturating_sub(INTORNO))..confine(&t, tutto.end() + INTORNO)];
        if !nel_soggetto && (NUMERO_REGISTRO.is_match(intorno) || !CONTESTO.is_match(intorno)) { continue }
        for &(da, a) in &candidati {
            // Before the word it weighs more: usually it's the one after.
            let lontano = if da >= nome.end() { da - nome.end() } else if a <= nome.start() && nome.start() - a <= PRIMA { nome.start() - a + 20 } else { continue };
            if lontano <= DOPO && migliore.is_none_or(|m| lontano < m.0) { migliore = Some((lontano, da, a)) }
        }
    }
    let Some((_, da, a)) = migliore else { return password() };
    let c: String = t[da..a].chars().filter(|c| !c.is_whitespace()).collect();
    // "G-123456" and "123-456" are typed as digits only.
    let nudo = c.strip_prefix("G-").unwrap_or(&c);
    Some(if nudo.chars().all(|c| c.is_ascii_digit() || c == '-') { nudo.replace('-', "") } else { nudo.into() })
}

#[cfg(test)]
mod prove {
    use super::trova;
    use crate::message::codice;
    #[test]
    fn codici_veri() {
        for (o, t, c) in [
            ("Il tuo codice di verifica", "Ciao,\n\nil codice è 482913.\nScade fra 10 minuti.", "482913"),
            ("Your verification code", "Enter this code to sign in:\n\n 048 291 \n\nIt expires in 2026.", "048291"),
            ("551204 is your login code", "Don't share it.", "551204"),
            ("Google verification", "Your code is G-771203", "771203"),
            ("Slack confirmation code: ABC-1D3", "", "ABC-1D3"),
            ("Dein Bestätigungscode", "Bestätigungscode: 7731", "7731"),
            ("Accesso", "Codice OTP 1 2 3 4 5 6 valido 5 minuti", "123456"),
            ("Steam", "Codice di accesso al tuo account\nK7PX2", "K7PX2"),
            ("Conferma", "Ordine 99887766 del 12/03/2026. Il codice di sicurezza da inserire è 640218", "640218"),
        ] { assert_eq!(trova(o, t).as_deref(), Some(c), "{o}") }
    }
    #[test]
    fn numeri_che_non_sono_codici() {
        for (o, t) in [
            ("Conferma ordine 12345678", "Totale 1250,00 €, spedito a 20121 Milano"),
            ("Sconti", "Usa il codice sconto SAVE20 dopo l'accesso"),
            ("Sale", "Sign in and use promo code SPRING24"),
            ("Riunione", "Il codice del progetto è 482913"),
            ("Verifica", "Apri https://example.com/v?code=482913 per confermare"),
            ("Accesso", "Nuovo accesso il 24/12/2026. Il codice fiscale resta 123456"),
            ("Il tuo conto ti aspetta", concat!("Più sicurezza e accesso da ogni luogo.\n", "Passa al conto italiano. Scopri tutti i vantaggi, senza costi di apertura e con assistenza a ogni ora del giorno. Leggi i termini completi sul sito.\n", "Banca registrata in Lituania con codice 70700.")),
            ("Il tuo conto ti aspetta", "Più sicurezza. Banca Esempio, sede legale in Via Prova 1, numero di registrazione 304580000, codice FI 70700. È autorizzata dalla banca centrale."),
            ("Il tuo conto ti aspetta", "Più sicurezza. Banca Esempio, numero di registrazione 304580000, codice 70700."),
            ("Il tuo conto", "Accesso facile. Il codice ABI 70700 della banca."),
            ("Security update 2026", "The source code was released in 2026."),
        ] { assert_eq!(trova(o, t), None, "{o}") }
    }
    fn t(oggetto: &str, testo: &str) -> Option<String> { codice(oggetto, Some(testo), None) }
    #[test]
    fn codici_trovati() {
        for (o, x, atteso) in [
            ("[GitHub] Please verify your device", "Hey anna!\n\nA sign in attempt requires further verification.\n\nDevice: Firefox on Linux\nVerification code: 048213\n\nIf you did not attempt to sign in", "048213"),
            ("[GitHub] Your authentication code", "Here is your GitHub authentication code:\n\n482913\n\nThis code is valid for 15 minutes and can only be used once.", "482913"),
            ("Codice di verifica", "Il tuo codice di verifica è 7391. Scade tra 10 minuti.", "7391"),
            ("Accesso", "123 456 è il tuo codice di accesso.\nNon condividerlo.", "123456"),
            ("Your code", "G-583920 is your Google verification code.", "583920"),
            ("Dein Bestätigungscode", "Dein Bestätigungscode lautet:\n\n915 204\n", "915204"),
            ("Slack confirmation code: KPR-7WX", "Enter the code below to sign in\n\nKPR-7WX\n", "KPR-7WX"),
            ("Accesso a Steam", "Ecco il codice Steam Guard per accedere all'account:\n\n5GK2N\n", "5GK2N"),
            ("Password temporanea", "La tua password monouso è: aB3dE9xK", "aB3dE9xK"),
            ("Device login", "Enter this one-time code: WDJB-MJHT", "WDJB-MJHT"),
            ("Il tuo OTP", "OTP: 2026", ""),
        ] { assert_eq!(t(o, x).unwrap_or_default(), atteso, "{o}") }
        assert_eq!(codice("Accedi", None, Some("<table><tr><td>Il tuo codice di sicurezza</td></tr><tr><td><b>66</b><b>1207</b></td></tr></table>")).as_deref(), Some("661207"));
    }
    #[test]
    fn nessun_codice() {
        for (o, x) in [
            ("Fattura 12345", "Buongiorno, in allegato la fattura 20261 di 1200,50 €. Codice cliente 448291."),
            ("Offerta", "Usa il codice sconto ESTATE20 per confermare l'ordine 5551234."),
            ("Conferma ordine", "Il tuo ordine 99887766 è confermato. Codice di tracciamento 1Z999AA1."),
            ("Password cambiata", "La password del tuo account è stata cambiata il 12/10/2026 alle 10:45. Accedi per controllare."),
            // The number of the company in the footer of an advert about safety.
            ("So sorgt der Dienst für deine Sicherheit", "Vergiss nicht, zu bestätigen, dass die Person im Bild dieselbe ist.\n\nBeispiel OÜ\nMusterstr. 1, 12345 Musterstadt\nReg. Code 12345678\n© 2026 Beispiel OÜ"),
            ("Accedi di nuovo", "Esempio OÜ\nReg. code: 12345678\nCompany code 12345679\nKundencode 4482913"),
            ("La tua sicurezza", "Conferma i tuoi dati quando vuoi.\n\nNel negozio di via Roma, reparto giochi al secondo piano, chiedi del nuovo armadietto: per aprirlo usa il codice 448291."),
            ("Riunione", "Ci vediamo alle 15:30, stanza 1204. Conferma per favore."),
            ("New sign-in", "We noticed a new login. Review: https://example.com/code/123456 or write to 123456@example.com. Your password was not changed in 2026."),
            ("Security", "Zwei-Faktor ist aktiv. Telefon 0800 123456, Code of Conduct 2024."),
        ] { assert_eq!(t(o, x), None, "{o}") }
    }
    #[test]
    fn mai_lento_ne_fermo() {
        for x in ["codice ".repeat(200_000), "è1234 verify code €".repeat(50_000), "<".repeat(3_000_000), "code\u{a0}é".repeat(9_000)] {
            let da = std::time::Instant::now();
            t("verifica", &x);
            codice("verifica", None, Some(&x));
            assert!(da.elapsed().as_secs() < 5);
        }
    }
}
