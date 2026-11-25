//! HVSC song lengths: `DOCUMENTS/Songlengths.md5` (HVSC 68 and newer, MD5 of
//! the whole file, lengths with milliseconds) and the older
//! `Songlengths.txt` (the old MD5 method, whole seconds). Both look like
//!
//! ```text
//! [Database]
//! ; /MUSICIANS/H/Hubbard_Rob/Commando.sid
//! 1a2b...32 hex digits...=3:05 0:12.345 0:04(G)
//! ```
//!
//! The `;` comment before each entry is the HVSC path, so a tune inside the
//! library is found by path without hashing it; other files are found by
//! MD5 (new method first, then old).
use std::collections::HashMap;

#[derive(Default, Debug)]
pub struct Songlengths {
    /// Sorted by MD5 for binary search: (md5, first length, count).
    md5: Vec<([u8; 16], u32, u16)>,
    lengths: Vec<u32>,
    path: HashMap<String, (u32, u16)>,
}

/// "3:05", "0:12.345", "1:02.5", "0:04(G)" as milliseconds.
pub fn parse_length(s: &str) -> Option<u32> {
    let s = s.split('(').next()?.trim();
    let (m, rest) = s.split_once(':')?;
    let (sec, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let m: u32 = m.parse().ok()?;
    let sec: u32 = sec.parse().ok()?;
    if sec >= 60 || frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let ms: u32 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<3}").parse().ok()?
    };
    Some((m * 60 + sec) * 1000 + ms)
}

pub fn format_ms(ms: u32) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Songlengths {
    pub fn parse(text: &str) -> Songlengths {
        let mut out = Songlengths::default();
        let mut pending_path: Option<String> = None;
        for line in text.lines() {
            let line = line.trim();
            if let Some(c) = line.strip_prefix(';') {
                let c = c.trim();
                pending_path = c.starts_with('/').then(|| c.to_string());
                continue;
            }
            let Some((hash, rest)) = line.split_once('=') else {
                continue;
            };
            let Some(md5) = crate::sidfile::parse_hex16(hash) else {
                continue;
            };
            let start = out.lengths.len() as u32;
            for t in rest.split_whitespace() {
                out.lengths.push(parse_length(t).unwrap_or(0));
            }
            let count = (out.lengths.len() as u32 - start) as u16;
            out.md5.push((md5, start, count));
            if let Some(p) = pending_path.take() {
                out.path.insert(p, (start, count));
            }
        }
        out.md5.sort_by_key(|e| e.0);
        out
    }

    pub fn is_empty(&self) -> bool {
        self.md5.is_empty()
    }

    pub fn len(&self) -> usize {
        self.md5.len()
    }

    fn slice(&self, start: u32, count: u16) -> &[u32] {
        &self.lengths[start as usize..start as usize + count as usize]
    }

    /// Lengths in ms per subtune for an HVSC path such as `/DEMOS/A-F/X.sid`.
    pub fn by_path(&self, hvsc_path: &str) -> Option<&[u32]> {
        let (s, c) = *self.path.get(hvsc_path)?;
        Some(self.slice(s, c))
    }

    pub fn by_md5(&self, md5: &[u8; 16]) -> Option<&[u32]> {
        let i = self.md5.binary_search_by(|e| e.0.cmp(md5)).ok()?;
        let (_, s, c) = self.md5[i];
        Some(self.slice(s, c))
    }

    /// Look a file up: by path, then by the new and the old MD5.
    pub fn lookup(&self, hvsc_path: Option<&str>, file: &[u8]) -> Option<Vec<u32>> {
        if let Some(l) = hvsc_path.and_then(|p| self.by_path(p)) {
            return Some(l.to_vec());
        }
        if let Some(l) = self.by_md5(&crate::sidfile::md5_new(file)) {
            return Some(l.to_vec());
        }
        let old = crate::sidfile::md5_old(file).ok()?;
        self.by_md5(&old).map(<[u32]>::to_vec)
    }

    /// Forget the path table once the library index has taken its lengths.
    pub fn drop_paths(&mut self) {
        self.path = HashMap::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidfile::{hex, md5_new, md5_old, tests::tiny_psid};

    #[test]
    fn lengths_in_both_formats() {
        assert_eq!(parse_length("3:05"), Some(185_000));
        assert_eq!(parse_length("0:12.345"), Some(12_345));
        assert_eq!(parse_length("1:02.5"), Some(62_500));
        assert_eq!(parse_length("0:04(G)"), Some(4_000));
        assert_eq!(parse_length("10:00.000(M)"), Some(600_000));
        assert_eq!(parse_length("0:61"), None);
        assert_eq!(parse_length("abc"), None);
        assert_eq!(format_ms(185_999), "3:05");
    }

    #[test]
    fn finds_tunes_by_path_and_both_md5_methods() {
        let a = tiny_psid(2, 2, false, "A");
        let b = tiny_psid(2, 1, true, "B");
        let text = format!(
            "[Database]\n; /MUSICIANS/T/Test/A.sid\n{}=1:00 0:30.500\n\n; /GAMES/B.sid\n{}=2:00(G)\nbogus line\n",
            hex(&md5_new(&a)),
            hex(&md5_old(&b).unwrap()),
        );
        let db = Songlengths::parse(&text);
        assert_eq!(db.len(), 2);
        assert_eq!(
            db.by_path("/MUSICIANS/T/Test/A.sid"),
            Some(&[60_000, 30_500][..])
        );
        assert_eq!(db.by_path("/GAMES/B.sid"), Some(&[120_000][..]));
        assert_eq!(db.lookup(None, &a), Some(vec![60_000, 30_500]));
        // B is only known by its old fingerprint.
        assert_eq!(db.lookup(None, &b), Some(vec![120_000]));
        assert_eq!(db.lookup(Some("/nowhere.sid"), &b), Some(vec![120_000]));
        let unknown = tiny_psid(2, 1, false, "C");
        assert_eq!(db.lookup(None, &unknown), None);
    }
}
