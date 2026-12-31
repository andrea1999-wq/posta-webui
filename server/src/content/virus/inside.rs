//! What is inside a file: the archives, the macros of Office, the scripts of a PDF. Runs in the separate process.
use super::*;

/// The files of a ZIP, up to `max` bytes in all: an archive of a few KB can open into gigabytes.
pub(super) fn unpack(b: &[u8], max: usize) -> Vec<(String, Vec<u8>)> {
    let two = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let four = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let (mut out, mut budget) = (vec![], max);
    let mut read = || -> Option<()> {
        let from = b.len().saturating_sub(66_000);
        let mut i = four(from + b[from..].windows(4).rposition(|w| w == b"PK\x05\x06")? + 16)?;
        while out.len() < 500 && budget > 0 && b.get(i..i + 4) == Some(&b"PK\x01\x02"[..]) {
            let (marks, mode, weigh, name, extra, note, target) =
                (two(i + 8)?, two(i + 10)?, four(i + 20)?, two(i + 28)?, two(i + 30)?, two(i + 32)?, four(i + 42)?);
            let n = String::from_utf8_lossy(b.get(i + 46..i + 46 + name)?).into_owned();
            i += 46 + name + extra + note;
            if marks & 1 != 0 || n.ends_with('/') {
                continue;
            }
            let (Some(x), Some(y)) = (two(target.saturating_add(26)), two(target.saturating_add(28))) else { continue };
            let start = target + 30 + x + y;
            let Some(c) = b.get(start..start.saturating_add(weigh).min(b.len())) else { continue };
            let mut d = vec![];
            // A broken file is read as far as it goes.
            let _ = match mode {
                0 => c.take(budget as u64).read_to_end(&mut d),
                8 => flate2::read::DeflateDecoder::new(c).take(budget as u64).read_to_end(&mut d),
                _ => continue,
            };
            budget -= d.len();
            out.push((n, d));
        }
        Some(())
    };
    let _ = read();
    out
}
/// Decompresses the code of a macro (MS-OVBA 2.4.1).
pub(super) fn unroll(b: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (vec![], 1);
    while let Some(t) = b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) {
        if t & 0x7000 != 0x3000 || out.len() > 2 << 20 {
            break;
        }
        let end = (i + 3 + (t & 0xfff) as usize).min(b.len());
        let start = out.len();
        i += 2;
        if t & 0x8000 == 0 {
            out.extend(&b[i.min(end)..end]);
            i = end;
            continue;
        }
        while i < end {
            let marks = b[i];
            i += 1;
            for k in 0..8 {
                if i >= end {
                    break;
                }
                if marks >> k & 1 == 0 {
                    out.push(b[i]);
                    i += 1;
                    continue;
                }
                let Some(x) = b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) else { return out };
                i += 2;
                let completed = out.len() - start;
                let bit = (4..12).find(|n| 1usize << n >= completed).unwrap_or(12);
                let (long, behind) = ((x & (0xffff >> bit)) as usize + 3, (x >> (16 - bit)) as usize + 1);
                if behind > completed {
                    return out;
                }
                for _ in 0..long {
                    out.push(out[out.len() - behind])
                }
            }
        }
    }
    out
}
/// The macros of an old Office document, or of the part of a new one that holds them.
pub(super) fn macros_in(b: &[u8]) -> String {
    let Ok(mut c) = cfb::CompoundFile::open(Cursor::new(b)) else { return String::new() };
    let ways: Vec<PathBuf> =
        c.walk().filter(|e| e.is_stream() && e.len() < 5 << 20).map(|e| e.path().to_path_buf()).take(500).collect();
    let mut out = String::new();
    for v in ways {
        let mut d = vec![];
        if c.open_stream(&v).is_err() || c.open_stream(&v).is_ok_and(|mut s| s.read_to_end(&mut d).is_err()) {
            continue;
        }
        // The code starts with "Attribute VB_": compressed it reads "\0Attribut\0e", after a byte and the header of the block.
        for p in
            d.windows(9).enumerate().filter(|x| x.1 == b"\0Attribut").map(|x| x.0).filter(|p| *p >= 3 && d[p - 3] == 1)
        {
            out.push_str(&String::from_utf8_lossy(&unroll(&d[p - 3..])))
        }
        if out.len() > 5 << 20 {
            break;
        }
    }
    out
}
pub(super) fn macro_note(t: &str) -> Option<What> {
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(auto_?(open|exec|close|new|exit)|document_?(open|close|new|beforeclose)|workbook_?(open|activate|close|beforeclose)|\w+_(painted|layout|mousemove|windowactivate))\b").unwrap()
    });
    static ACTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b(shell|shellexecute\w?|createobject|getobject|wscript|powershell|mshta|urldownloadtofile\w?|xmlhttp|winhttp\w*|adodb\.stream|callbyname|virtualalloc\w*|rtlmovememory|createthread|macscript)\b|cmd(\.exe)?\s*/c"#).unwrap()
    });
    // Every document with macros has the empty modules of its sheets: those do nothing.
    if !t.lines().any(|r| {
        let r = r.trim().to_lowercase();
        ["sub ", "function ", "private sub ", "public sub ", "private function ", "public function "]
            .iter()
            .any(|x| r.starts_with(x))
    }) {
        return None;
    }
    Some(if PART.is_match(t) && ACTS.is_match(t) { What::SelfStartingMacro } else { What::Macro })
}
/// Scripts that start by themselves, or that open programs. Part of a PDF is compressed: that is looked at too.
pub(super) fn pdf_note(b: &[u8]) -> Option<What> {
    static SCRIPT: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/(JavaScript|JS)\b").unwrap());
    static ALONE: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/(OpenAction|AA)\b").unwrap());
    static LAUNCHES: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/S\s*/Launch\b").unwrap());
    static STREAM: LazyLock<bytes::Regex> =
        LazyLock::new(|| bytes::Regex::new(r"(?-u)/ObjStm\b[^>]*>>\s*stream\r?\n").unwrap());
    let (mut everything, mut budget) = (vec![], 20u64 << 20);
    for x in STREAM.find_iter(b).take(2000) {
        let n = everything.len();
        let _ = flate2::read::ZlibDecoder::new(&b[x.end()..]).take(budget).read_to_end(&mut everything);
        budget = budget.saturating_sub((everything.len() - n) as u64);
        everything.push(b'\n');
    }
    let has = |r: &bytes::Regex| r.is_match(b) || r.is_match(&everything);
    if has(&LAUNCHES) {
        Some(What::PdfLaunches)
    } else if has(&SCRIPT) && has(&ALONE) {
        Some(What::SelfStartingPdf)
    } else {
        None
    }
}
