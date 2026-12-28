//! The uploaded file: a ZIP, also with a password, an MBOX or a single message.
use super::{Lavoro, mbox::{Coda, contenuto}, names::cartella_del_file};
use std::{fs::File, io::{BufRead, BufReader, Read}, path::Path, sync::atomic::{AtomicU64, Ordering::Relaxed}};

pub(super) enum Serratura { Aperta, Chiusa, Errata }
/// Whether this password opens the ZIP. Broken files count as open: reading them says what's wrong.
pub(super) fn serratura(f: &Path, chiave: Option<&str>) -> Serratura {
    let Some(mut z) = File::open(f).ok().and_then(|f| ::zip::ZipArchive::new(BufReader::new(f)).ok()) else { return Serratura::Aperta };
    let Some(i) = (0..z.len()).find(|&i| z.by_index_raw(i).is_ok_and(|x| x.encrypted() && !x.is_dir())) else { return Serratura::Aperta };
    let Some(p) = chiave else { return Serratura::Chiusa };
    match z.by_index_decrypt(i, p.as_bytes()) { Err(::zip::result::ZipError::InvalidPassword) => Serratura::Errata, _ => Serratura::Aperta }
}
pub(super) fn leggi_file(f: &Path, nome: &str, chiave: Option<&str>, l: &Lavoro, tx: &Coda) -> Result<(), String> {
    let guasto = |e: std::io::Error| { tracing::info!(errore = %e, "file da importare"); tr!("Il file è rovinato") };
    let mut inizio = [0; 5];
    let n = File::open(f).and_then(|mut x| x.read(&mut inizio)).map_err(guasto)?;
    if !inizio.starts_with(b"PK\x03\x04") {
        if inizio.starts_with(b"\x1f\x8b") { return Err(tr!("I file .gz e .tgz non si possono importare: estraili prima, o scegli il formato ZIP.")) }
        let r = BufReader::with_capacity(256 * 1024, Conta { r: File::open(f).map_err(guasto)?, avanti: &l.punto });
        let eml = nome.to_lowercase().ends_with(".eml") || !inizio[..n].starts_with(b"From ");
        return contenuto(r, if eml { vec![] } else { cartella_del_file(nome) }, eml, l, tx).map_err(guasto);
    }
    let mut z = ::zip::ZipArchive::new(BufReader::new(File::open(f).map_err(guasto)?)).map_err(|_| tr!("Il file è rovinato"))?;
    // Progress follows the space of each file inside.
    l.totale.store((0..z.len()).filter_map(|i| z.by_index_raw(i).ok().map(|x| x.size())).sum::<u64>().max(1), Relaxed);
    for i in 0..z.len() {
        if l.basta.load(Relaxed) { return Ok(()) }
        // The password was already checked (see `serratura`): if it no longer fits, the file is broken.
        let chiuso = z.by_index_raw(i).is_ok_and(|x| x.encrypted());
        let x = match if chiuso { z.by_index_decrypt(i, chiave.unwrap_or_default().as_bytes()) } else { z.by_index(i) } { Ok(x) => x, Err(::zip::result::ZipError::UnsupportedArchive(_)) => return Err(tr!("Questo ZIP è compresso in un modo che non conosco.")), Err(_) => return Err(tr!("Il file è rovinato")) };
        let Ok(n) = x.name().map(|n| n.to_string()) else { continue };
        if x.is_dir() || n.starts_with("__MACOSX/") || n.rsplit('/').next().is_some_and(|n| n.starts_with('.')) { continue }
        let mut r = BufReader::with_capacity(256 * 1024, Conta { r: x, avanti: &l.punto });
        let testa = r.fill_buf().map_err(guasto)?;
        let mbox = testa.starts_with(b"From ");
        let minuscolo = n.to_lowercase();
        // An empty MBOX still says the folder exists: it isn't worth creating.
        if !mbox && !minuscolo.ends_with(".eml") { continue }
        contenuto(r, cartella_del_file(&n), !mbox, l, tx).map_err(guasto)?;
    }
    Ok(())
}
pub(super) struct Conta<'a, R> { r: R, avanti: &'a AtomicU64 }
impl<R: Read> Read for Conta<'_, R> { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { let n = self.r.read(b)?; self.avanti.fetch_add(n as u64, Relaxed); Ok(n) } }
