//! HVSC's SID Tune Information List, `DOCUMENTS/STIL.txt`.
//!
//! An entry is an HVSC path on its own line, then fields until a blank line:
//!
//! ```text
//! /MUSICIANS/H/Hubbard_Rob/Commando.sid
//! COMMENT: Written in one night.
//!          A continuation line is indented.
//! (#2)
//!   TITLE: Theme (from the arcade game)
//!  ARTIST: Someone Else
//! ```
//!
//! `(#n)` starts the fields of subtune n. A path ending in `/` is a folder
//! comment. Lines starting with `#` are comments. Only the byte range of each
//! entry is kept in memory; an entry is parsed when a tune is shown.
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Fields that apply to the whole file.
    pub global: Vec<Field>,
    /// Fields per subtune (1-based), in file order.
    pub subtunes: Vec<(u16, Vec<Field>)>,
}

impl Entry {
    pub fn for_subtune(&self, n: u16) -> Option<&[Field]> {
        self.subtunes
            .iter()
            .find(|(s, _)| *s == n)
            .map(|(_, f)| f.as_slice())
    }
    pub fn is_empty(&self) -> bool {
        self.global.is_empty() && self.subtunes.is_empty()
    }
}

enum Source {
    File(PathBuf),
    Text(String),
}

pub struct Stil {
    source: Source,
    map: HashMap<String, (u32, u32)>,
}

fn index(text: &[u8]) -> HashMap<String, (u32, u32)> {
    let mut map = HashMap::new();
    let mut current: Option<(String, usize)> = None;
    let mut pos = 0usize;
    for raw in text.split_inclusive(|&b| b == b'\n') {
        let line = String::from_utf8_lossy(raw);
        let line = line.trim_end();
        if line.starts_with('/') {
            if let Some((p, s)) = current.take() {
                map.insert(p, (s as u32, (pos - s) as u32));
            }
            current = Some((line.to_string(), pos + raw.len()));
        } else if line.is_empty() {
            if let Some((p, s)) = current.take() {
                map.insert(p, (s as u32, (pos - s) as u32));
            }
        }
        pos += raw.len();
    }
    if let Some((p, s)) = current {
        map.insert(p, (s as u32, (pos - s) as u32));
    }
    map
}

/// Parse the lines after an entry's path.
pub fn parse_entry(block: &str) -> Entry {
    let mut e = Entry::default();
    let mut sub: Option<u16> = None;
    for line in block.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let t = line.trim();
        if let Some(n) = t.strip_prefix("(#").and_then(|r| r.strip_suffix(')')) {
            if let Ok(n) = n.trim().parse::<u16>() {
                sub = Some(n);
                e.subtunes.push((n, Vec::new()));
            }
            continue;
        }
        let fields = match sub {
            Some(_) => &mut e.subtunes.last_mut().unwrap().1,
            None => &mut e.global,
        };
        let key_like = t
            .split_once(':')
            .filter(|(k, _)| !k.is_empty() && k.bytes().all(|b| b.is_ascii_uppercase()))
            .filter(|_| line.len() - line.trim_start().len() < 9);
        if let Some((k, v)) = key_like {
            fields.push(Field {
                key: k.to_string(),
                value: v.trim().to_string(),
            });
        } else if let Some(last) = fields.last_mut() {
            if !last.value.is_empty() {
                last.value.push(' ');
            }
            last.value.push_str(t);
        }
    }
    e
}

impl Stil {
    pub fn from_text(text: String) -> Stil {
        let map = index(text.as_bytes());
        Stil {
            source: Source::Text(text),
            map,
        }
    }

    /// Index STIL.txt; the text itself stays on disk.
    pub fn open(path: PathBuf) -> std::io::Result<Stil> {
        let bytes = std::fs::read(&path)?;
        let map = index(&bytes);
        Ok(Stil {
            source: Source::File(path),
            map,
        })
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    fn block(&self, key: &str) -> Option<String> {
        let (start, len) = *self.map.get(key)?;
        match &self.source {
            Source::Text(t) => t
                .get(start as usize..(start + len) as usize)
                .map(str::to_string),
            Source::File(p) => {
                let mut f = std::fs::File::open(p).ok()?;
                f.seek(SeekFrom::Start(start as u64)).ok()?;
                let mut buf = vec![0u8; len as usize];
                f.read_exact(&mut buf).ok()?;
                Some(String::from_utf8_lossy(&buf).into_owned())
            }
        }
    }

    /// The entry of a tune (`/GAMES/A-F/X.sid`).
    pub fn entry(&self, hvsc_path: &str) -> Option<Entry> {
        self.block(hvsc_path)
            .map(|b| parse_entry(&b))
            .filter(|e| !e.is_empty())
    }

    /// The comment on the tune's folder, if any.
    pub fn folder(&self, hvsc_path: &str) -> Option<Entry> {
        let dir = &hvsc_path[..hvsc_path.rfind('/')? + 1];
        self.block(dir)
            .map(|b| parse_entry(&b))
            .filter(|e| !e.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "\
### Test_Musician ##########################################
/MUSICIANS/T/Test/
COMMENT: A folder of test tunes.

/MUSICIANS/T/Test/Tiny.sid
COMMENT: A tiny tune written by hand
         in 6502 machine code.
(#2)
  TITLE: Cover Song (from Original Game)
 ARTIST: Original Composer
COMMENT: The second subtune.
(#3)
   NAME: Jingle

/MUSICIANS/T/Test/Other.sid
  TITLE: Other: A Subtitle
";

    #[test]
    fn entries_fields_and_subtunes() {
        let s = Stil::from_text(TEXT.to_string());
        assert_eq!(s.len(), 3);
        let e = s.entry("/MUSICIANS/T/Test/Tiny.sid").unwrap();
        assert_eq!(e.global.len(), 1);
        assert_eq!(e.global[0].key, "COMMENT");
        assert_eq!(
            e.global[0].value,
            "A tiny tune written by hand in 6502 machine code."
        );
        let two = e.for_subtune(2).unwrap();
        assert_eq!(two[0].key, "TITLE");
        assert_eq!(two[0].value, "Cover Song (from Original Game)");
        assert_eq!(two[1].key, "ARTIST");
        assert_eq!(two[1].value, "Original Composer");
        assert_eq!(e.for_subtune(3).unwrap()[0].value, "Jingle");
        assert!(e.for_subtune(4).is_none());
        // A colon in a value does not start a new field.
        let o = s.entry("/MUSICIANS/T/Test/Other.sid").unwrap();
        assert_eq!(o.global[0].value, "Other: A Subtitle");
        let f = s.folder("/MUSICIANS/T/Test/Tiny.sid").unwrap();
        assert_eq!(f.global[0].value, "A folder of test tunes.");
        assert!(s.entry("/MUSICIANS/T/Test/Missing.sid").is_none());
    }

    #[test]
    fn reads_entries_from_disk() {
        let d = std::env::temp_dir().join(format!("nirusid-stil-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("STIL.txt");
        std::fs::write(&p, TEXT).unwrap();
        let s = Stil::open(p).unwrap();
        let e = s.entry("/MUSICIANS/T/Test/Tiny.sid").unwrap();
        assert_eq!(e.subtunes.len(), 2);
        std::fs::remove_dir_all(d).unwrap();
    }
}
