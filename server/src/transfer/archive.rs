//! The uploaded file: a ZIP, also with a password, an MBOX or a single message.
use super::{
    Job,
    mbox::{Queue, content},
    names::folder_of_file,
};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

pub(super) enum Lock {
    Open,
    Closed,
    Wrong,
}
/// Whether this password opens the ZIP. Broken files count as open: reading them says what's wrong.
pub(super) fn check_lock(f: &Path, key: Option<&str>) -> Lock {
    let Some(mut z) = File::open(f).ok().and_then(|f| ::zip::ZipArchive::new(BufReader::new(f)).ok()) else {
        return Lock::Open;
    };
    let Some(i) = (0..z.len()).find(|&i| z.by_index_raw(i).is_ok_and(|x| x.encrypted() && !x.is_dir())) else {
        return Lock::Open;
    };
    let Some(p) = key else { return Lock::Closed };
    match z.by_index_decrypt(i, p.as_bytes()) {
        Err(::zip::result::ZipError::InvalidPassword) => Lock::Wrong,
        _ => Lock::Open,
    }
}
pub(super) fn read_file(f: &Path, name: &str, key: Option<&str>, l: &Job, tx: &Queue) -> Result<(), String> {
    let broken = |e: std::io::Error| {
        tracing::info!(error = %e, "file da importare");
        tr!("Il file è rovinato")
    };
    let mut start = [0; 5];
    let n = File::open(f).and_then(|mut x| x.read(&mut start)).map_err(broken)?;
    if !start.starts_with(b"PK\x03\x04") {
        if start.starts_with(b"\x1f\x8b") {
            return Err(tr!("I file .gz e .tgz non si possono importare: estraili prima, o scegli il formato ZIP."));
        }
        let r = BufReader::with_capacity(256 * 1024, Count { r: File::open(f).map_err(broken)?, forward: &l.point });
        let eml = name.to_lowercase().ends_with(".eml") || !start[..n].starts_with(b"From ");
        return content(r, if eml { vec![] } else { folder_of_file(name) }, eml, l, tx).map_err(broken);
    }
    let mut z = ::zip::ZipArchive::new(BufReader::new(File::open(f).map_err(broken)?))
        .map_err(|_| tr!("Il file è rovinato"))?;
    // Progress follows the space of each file inside.
    l.total.store((0..z.len()).filter_map(|i| z.by_index_raw(i).ok().map(|x| x.size())).sum::<u64>().max(1), Relaxed);
    for i in 0..z.len() {
        if l.enough.load(Relaxed) {
            return Ok(());
        }
        // The password was already checked (see `check_lock`): if it no longer fits, the file is broken.
        let closed = z.by_index_raw(i).is_ok_and(|x| x.encrypted());
        let x = match if closed { z.by_index_decrypt(i, key.unwrap_or_default().as_bytes()) } else { z.by_index(i) } {
            Ok(x) => x,
            Err(::zip::result::ZipError::UnsupportedArchive(_)) => {
                return Err(tr!("Questo ZIP è compresso in un modo che non conosco."));
            }
            Err(_) => return Err(tr!("Il file è rovinato")),
        };
        let Ok(n) = x.name().map(|n| n.to_string()) else { continue };
        if x.is_dir() || n.starts_with("__MACOSX/") || n.rsplit('/').next().is_some_and(|n| n.starts_with('.')) {
            continue;
        }
        let mut r = BufReader::with_capacity(256 * 1024, Count { r: x, forward: &l.point });
        let head = r.fill_buf().map_err(broken)?;
        let mbox = head.starts_with(b"From ");
        let lower_case = n.to_lowercase();
        // An empty MBOX still says the folder exists: it isn't worth creating.
        if !mbox && !lower_case.ends_with(".eml") {
            continue;
        }
        content(r, folder_of_file(&n), !mbox, l, tx).map_err(broken)?;
    }
    Ok(())
}
pub(super) struct Count<'a, R> {
    r: R,
    forward: &'a AtomicU64,
}
impl<R: Read> Read for Count<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(b)?;
        self.forward.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}
