//! The library index: every .sid file below the library folder with its
//! header text, subtune count and HVSC song lengths, a folder tree, instant
//! search and sorting.
//!
//! The index is built on a worker thread and cached in
//! `~/.cache/nirusid/index-HASH.bin` with each file's size and mtime. A later
//! start loads the cache (on the worker, after the first frame) and then
//! checks the files again in the background: only new or changed files are
//! read, and only their first 128 bytes.
use crate::sidfile::Header;
use crate::songlengths::Songlengths;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub const FLAG_RSID: u8 = 1;
pub const FLAG_MULTI: u8 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The relative path (with `/`), title, author and released text, one
    /// after the other: one allocation instead of four (60k entries).
    text: Box<str>,
    ends: [u32; 4],
    /// The same in lower case with newlines between, for search.
    hay: Box<str>,
    pub songs: u16,
    pub start: u16,
    pub flags: u8,
    pub size: u64,
    pub mtime: i64,
    /// Milliseconds per subtune from Songlengths (empty when unknown).
    pub lengths: Box<[u32]>,
}

impl Entry {
    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        rel: &str,
        title: &str,
        author: &str,
        released: &str,
        songs: u16,
        start: u16,
        flags: u8,
        size: u64,
        mtime: i64,
        lengths: Box<[u32]>,
    ) -> Entry {
        let mut text =
            String::with_capacity(rel.len() + title.len() + author.len() + released.len());
        let mut ends = [0u32; 4];
        for (i, part) in [rel, title, author, released].iter().enumerate() {
            text.push_str(part);
            ends[i] = text.len() as u32;
        }
        let hay = format!("{title}\n{author}\n{released}\n{rel}")
            .to_lowercase()
            .into_boxed_str();
        Entry {
            text: text.into_boxed_str(),
            ends,
            hay,
            songs,
            start,
            flags,
            size,
            mtime,
            lengths,
        }
    }

    fn new(rel: String, h: &Header, size: u64, mtime: i64) -> Entry {
        let mut flags = 0;
        if h.rsid {
            flags |= FLAG_RSID;
        }
        if h.multi_sid() {
            flags |= FLAG_MULTI;
        }
        Entry::from_parts(
            &rel,
            &h.title,
            &h.author,
            &h.released,
            h.songs,
            h.start_song,
            flags,
            size,
            mtime,
            Box::new([]),
        )
    }

    fn part(&self, i: usize) -> &str {
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        &self.text[start..self.ends[i] as usize]
    }
    /// Path relative to the library root, with `/`.
    pub fn rel(&self) -> &str {
        self.part(0)
    }
    pub fn title(&self) -> &str {
        self.part(1)
    }
    pub fn author(&self) -> &str {
        self.part(2)
    }
    pub fn released(&self) -> &str {
        self.part(3)
    }

    /// The file name without folder.
    pub fn name(&self) -> &str {
        self.rel().rsplit('/').next().unwrap_or(self.rel())
    }

    pub fn year(&self) -> u32 {
        let digits: String = self
            .released()
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.get(..4).and_then(|d| d.parse().ok()).unwrap_or(0)
    }

    pub fn length_ms(&self, subtune: u16) -> Option<u32> {
        self.lengths
            .get(subtune.max(1) as usize - 1)
            .copied()
            .filter(|&l| l > 0)
    }

    /// Display title: the header title, else the file name.
    pub fn display_title(&self) -> &str {
        let t = self.title();
        if t.is_empty() || t == "<?>" {
            self.name()
        } else {
            t
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Dir {
    /// Relative path without a trailing slash; "" is the root.
    pub path: String,
    pub dirs: Vec<u32>,
    pub files: Vec<u32>,
}

impl Dir {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Title,
    Author,
    Year,
}

impl Sort {
    pub fn next(self) -> Sort {
        match self {
            Sort::Name => Sort::Title,
            Sort::Title => Sort::Author,
            Sort::Author => Sort::Year,
            Sort::Year => Sort::Name,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::Title => "title",
            Sort::Author => "author",
            Sort::Year => "year",
        }
    }
}

#[derive(Default)]
pub struct Library {
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    pub dirs: Vec<Dir>,
    dir_of: HashMap<String, u32>,
    /// The HVSC root relative to the library ("" or "C64Music").
    pub hvsc_prefix: Option<String>,
}

/// Where the HVSC documents are: the library itself or `C64Music` in it.
pub fn hvsc_root(library: &Path) -> Option<(PathBuf, String)> {
    for sub in ["", "C64Music"] {
        let base = if sub.is_empty() {
            library.to_path_buf()
        } else {
            library.join(sub)
        };
        let docs = base.join("DOCUMENTS");
        if docs.join("Songlengths.md5").is_file()
            || docs.join("Songlengths.txt").is_file()
            || docs.join("STIL.txt").is_file()
        {
            return Some((base, sub.to_string()));
        }
    }
    None
}

pub fn songlengths_file(library: &Path) -> Option<PathBuf> {
    let (base, _) = hvsc_root(library)?;
    ["Songlengths.md5", "Songlengths.txt"]
        .iter()
        .map(|n| base.join("DOCUMENTS").join(n))
        .find(|p| p.is_file())
}

pub fn stil_file(library: &Path) -> Option<PathBuf> {
    let (base, _) = hvsc_root(library)?;
    Some(base.join("DOCUMENTS/STIL.txt")).filter(|p| p.is_file())
}

fn is_sid(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".sid") || l.ends_with(".psid") || l.ends_with(".rsid")
}

impl Library {
    pub fn empty(root: PathBuf) -> Library {
        let mut l = Library {
            root,
            ..Default::default()
        };
        l.finish();
        l
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Sort the entries, build the folder tree and the lookup tables.
    fn finish(&mut self) {
        self.entries.sort_by(|a, b| a.rel().cmp(b.rel()));
        self.hvsc_prefix = hvsc_root(&self.root).map(|(_, p)| p);
        self.dirs = vec![Dir::default()];
        self.dir_of = HashMap::from([(String::new(), 0)]);
        for (i, e) in self.entries.iter().enumerate() {
            let rel = e.rel();
            let parent = rel.rfind('/').map(|p| &rel[..p]).unwrap_or("");
            let d = Self::ensure_dir(&mut self.dirs, &mut self.dir_of, parent);
            self.dirs[d as usize].files.push(i as u32);
        }
        for i in 0..self.dirs.len() {
            let mut subs = std::mem::take(&mut self.dirs[i].dirs);
            subs.sort_by(|a, b| {
                self.dirs[*a as usize]
                    .path
                    .to_lowercase()
                    .cmp(&self.dirs[*b as usize].path.to_lowercase())
            });
            self.dirs[i].dirs = subs;
        }
    }

    fn ensure_dir(dirs: &mut Vec<Dir>, dir_of: &mut HashMap<String, u32>, path: &str) -> u32 {
        if let Some(&d) = dir_of.get(path) {
            return d;
        }
        let parent = path.rfind('/').map(|p| &path[..p]).unwrap_or("");
        let p = Self::ensure_dir(dirs, dir_of, parent);
        let id = dirs.len() as u32;
        dirs.push(Dir {
            path: path.to_string(),
            ..Default::default()
        });
        dirs[p as usize].dirs.push(id);
        dir_of.insert(path.to_string(), id);
        id
    }

    pub fn dir(&self, path: &str) -> Option<&Dir> {
        self.dir_of.get(path).map(|&i| &self.dirs[i as usize])
    }

    /// The entry for a relative path (the entries are sorted by path).
    pub fn find(&self, rel: &str) -> Option<&Entry> {
        self.position(rel).map(|i| &self.entries[i])
    }

    pub fn position(&self, rel: &str) -> Option<usize> {
        self.entries.binary_search_by(|e| e.rel().cmp(rel)).ok()
    }

    pub fn find_path(&self, path: &Path) -> Option<&Entry> {
        let rel = path.strip_prefix(&self.root).ok()?;
        self.find(&rel.to_string_lossy())
    }

    pub fn abs(&self, e: &Entry) -> PathBuf {
        self.root.join(e.rel())
    }

    /// The HVSC path (`/MUSICIANS/...`) of a file below the library.
    pub fn hvsc_path(&self, rel: &str) -> Option<String> {
        let prefix = self.hvsc_prefix.as_ref()?;
        let rest = if prefix.is_empty() {
            rel
        } else {
            rel.strip_prefix(prefix.as_str())?.strip_prefix('/')?
        };
        Some(format!("/{rest}"))
    }

    /// Every entry matching all words of `query` (title, author, released
    /// or path, ignoring case).
    pub fn search(&self, query: &str) -> Vec<u32> {
        let q = query.to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| words.iter().all(|w| e.hay.contains(w)))
            .map(|(i, _)| i as u32)
            .collect()
    }

    pub fn sort(&self, ids: &mut [u32], by: Sort) {
        let e = |i: &u32| &self.entries[*i as usize];
        match by {
            Sort::Name => ids.sort_by(|a, b| e(a).rel().cmp(e(b).rel())),
            Sort::Title => ids.sort_by_cached_key(|i| e(i).display_title().to_lowercase()),
            Sort::Author => ids.sort_by_cached_key(|i| {
                (e(i).author().to_lowercase(), e(i).title().to_lowercase())
            }),
            Sort::Year => {
                ids.sort_by(|a, b| (e(a).year(), e(a).rel()).cmp(&(e(b).year(), e(b).rel())))
            }
        }
    }

    // ------------------------------------------------------------ scanning

    /// Walk the library. `old` gives entries to reuse when size and mtime
    /// match; `lengths` fills in song lengths by HVSC path. `progress` is
    /// called with the number of files seen so far.
    pub fn scan(
        root: &Path,
        old: Option<&Library>,
        lengths: Option<&Songlengths>,
        progress: &dyn Fn(usize),
    ) -> Library {
        let mut lib = Library {
            root: root.to_path_buf(),
            ..Default::default()
        };
        lib.hvsc_prefix = hvsc_root(root).map(|(_, p)| p);
        let mut stack = vec![root.to_path_buf()];
        let mut seen = 0usize;
        let mut buf = [0u8; 128];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for de in rd.flatten() {
                let name = de.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(ft) = de.file_type() else { continue };
                let path = de.path();
                if ft.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !(ft.is_file() || ft.is_symlink()) || !is_sid(&name) {
                    continue;
                }
                let Ok(md) = std::fs::metadata(&path) else {
                    continue;
                };
                if !md.is_file() {
                    continue;
                }
                seen += 1;
                if seen % 500 == 0 {
                    progress(seen);
                }
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned();
                let (size, mtime) = (md.len(), md.mtime());
                if let Some(e) = old.and_then(|o| o.find(&rel)) {
                    if e.size == size && e.mtime == mtime {
                        lib.entries.push(e.clone());
                        continue;
                    }
                }
                let Ok(mut f) = std::fs::File::open(&path) else {
                    continue;
                };
                let mut n = 0;
                while n < buf.len() {
                    match f.read(&mut buf[n..]) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => n += k,
                    }
                }
                if let Ok(h) = Header::parse(&buf[..n]) {
                    lib.entries.push(Entry::new(rel, &h, size, mtime));
                }
            }
        }
        progress(seen);
        if let Some(sl) = lengths {
            for i in 0..lib.entries.len() {
                let hp = lib.hvsc_path(lib.entries[i].rel());
                lib.entries[i].lengths = hp
                    .as_deref()
                    .and_then(|p| sl.by_path(p))
                    .map(Box::from)
                    .unwrap_or_default();
            }
        }
        lib.finish();
        lib
    }

    /// True when the files below the root are exactly the indexed ones
    /// (same paths, sizes and mtimes). Only stats the files: a start with
    /// an unchanged library builds nothing new.
    pub fn unchanged(&self) -> bool {
        let mut stack = vec![self.root.clone()];
        let mut seen = 0usize;
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for de in rd.flatten() {
                let name = de.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(ft) = de.file_type() else { continue };
                let path = de.path();
                if ft.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !(ft.is_file() || ft.is_symlink()) || !is_sid(&name) {
                    continue;
                }
                let Ok(md) = std::fs::metadata(&path) else {
                    continue;
                };
                let rel = path.strip_prefix(&self.root).unwrap_or(&path);
                match self.find(&rel.to_string_lossy()) {
                    Some(e) if e.size == md.len() && e.mtime == md.mtime() => seen += 1,
                    // A file that does not parse is not indexed; it only
                    // counts as a change when it is new or changed.
                    _ => return false,
                }
            }
        }
        seen == self.entries.len()
    }

    /// True when both describe the same files with the same data.
    pub fn same_as(&self, other: &Library) -> bool {
        self.root == other.root && self.entries == other.entries
    }

    // --------------------------------------------------------------- cache

    pub fn cache_path(root: &Path) -> PathBuf {
        // FNV-1a of the root path: one cache per library folder.
        let mut h: u64 = 0xcbf29ce484222325;
        for b in root.as_os_str().as_encoded_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        crate::config::cache_dir().join(format!("index-{h:016x}.bin"))
    }

    const MAGIC: &'static [u8; 8] = b"NSIDX01\n";

    pub fn encode(&self, songlengths_stamp: (u64, i64)) -> Vec<u8> {
        let mut o = Vec::with_capacity(self.entries.len() * 96 + 64);
        o.extend_from_slice(Self::MAGIC);
        put_str(&mut o, &self.root.to_string_lossy());
        o.extend_from_slice(&songlengths_stamp.0.to_le_bytes());
        o.extend_from_slice(&songlengths_stamp.1.to_le_bytes());
        o.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for e in &self.entries {
            put_str(&mut o, e.rel());
            put_str(&mut o, e.title());
            put_str(&mut o, e.author());
            put_str(&mut o, e.released());
            o.extend_from_slice(&e.songs.to_le_bytes());
            o.extend_from_slice(&e.start.to_le_bytes());
            o.push(e.flags);
            o.extend_from_slice(&e.size.to_le_bytes());
            o.extend_from_slice(&e.mtime.to_le_bytes());
            o.extend_from_slice(&(e.lengths.len() as u16).to_le_bytes());
            for l in e.lengths.iter() {
                o.extend_from_slice(&l.to_le_bytes());
            }
        }
        o
    }

    /// The library and the Songlengths stamp it was built with.
    pub fn decode(b: &[u8]) -> Option<(Library, (u64, i64))> {
        let mut r = Reader { b, at: 0 };
        if r.take(8)? != Self::MAGIC {
            return None;
        }
        let root = PathBuf::from(r.str()?);
        let stamp = (r.u64()?, r.u64()? as i64);
        let n = r.u32()? as usize;
        let mut entries = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n {
            let rel = r.str()?;
            let title = r.str()?;
            let author = r.str()?;
            let released = r.str()?;
            let songs = r.u16()?;
            let start = r.u16()?;
            let flags = *r.take(1)?.first()?;
            let size = r.u64()?;
            let mtime = r.u64()? as i64;
            let nl = r.u16()? as usize;
            let mut lengths = Vec::with_capacity(nl);
            for _ in 0..nl {
                lengths.push(r.u32()?);
            }
            let e = Entry::from_parts(
                &rel,
                &title,
                &author,
                &released,
                songs,
                start,
                flags,
                size,
                mtime,
                lengths.into_boxed_slice(),
            );
            entries.push(e);
        }
        let mut lib = Library {
            root,
            entries,
            ..Default::default()
        };
        lib.finish();
        Some((lib, stamp))
    }

    pub fn save_cache(&self, stamp: (u64, i64)) -> std::io::Result<()> {
        let path = Self::cache_path(&self.root);
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&self.encode(stamp))?;
        f.sync_all()?;
        std::fs::rename(tmp, path)
    }

    pub fn load_cache(root: &Path) -> Option<(Library, (u64, i64))> {
        let b = std::fs::read(Self::cache_path(root)).ok()?;
        let (lib, stamp) = Self::decode(&b)?;
        (lib.root == root).then_some((lib, stamp))
    }
}

/// Size and mtime of the Songlengths file (0, 0 when there is none).
pub fn stamp_of(p: Option<&Path>) -> (u64, i64) {
    p.and_then(|p| std::fs::metadata(p).ok())
        .map(|m| (m.len(), m.mtime()))
        .unwrap_or((0, 0))
}

fn put_str(o: &mut Vec<u8>, s: &str) {
    o.extend_from_slice(&(s.len() as u32).to_le_bytes());
    o.extend_from_slice(s.as_bytes());
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidfile::tests::tiny_psid;

    fn lib_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nirusid-index-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (rel, title, songs) in [
            (
                "MUSICIANS/H/Hubbard_Tiny/Commando_Tiny.sid",
                "Commando Tiny",
                3,
            ),
            ("MUSICIANS/H/Hubbard_Tiny/Delta_Tiny.sid", "Delta Tiny", 1),
            ("GAMES/A-F/Arcade.sid", "Arcade Thing", 2),
        ] {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let mut f = tiny_psid(2, songs, false, title);
            if title.starts_with("Arcade") {
                f[0x56..0x5a].copy_from_slice(b"1985");
                f[0x5a..0x76].fill(0);
            }
            std::fs::write(p, f).unwrap();
        }
        std::fs::write(d.join("GAMES/readme.txt"), "not a tune").unwrap();
        std::fs::write(d.join("GAMES/broken.sid"), "PSIDxx").unwrap();
        std::fs::create_dir_all(d.join("DOCUMENTS")).unwrap();
        d
    }

    #[test]
    fn scan_tree_search_sort_and_lengths() {
        let d = lib_dir("scan");
        let a = std::fs::read(d.join("GAMES/A-F/Arcade.sid")).unwrap();
        let sl = Songlengths::parse(&format!(
            "[Database]\n; /MUSICIANS/H/Hubbard_Tiny/Commando_Tiny.sid\n{}=0:10 0:20 0:30.5\n",
            crate::sidfile::hex(&crate::sidfile::md5_new(&a))
        ));
        std::fs::write(d.join("DOCUMENTS/Songlengths.md5"), "[Database]\n").unwrap();
        let lib = Library::scan(&d, None, Some(&sl), &|_| {});
        assert_eq!(lib.len(), 3);
        assert_eq!(lib.hvsc_prefix.as_deref(), Some(""));
        let root = lib.dir("").unwrap();
        let names: Vec<&str> = root
            .dirs
            .iter()
            .map(|&i| lib.dirs[i as usize].name())
            .collect();
        assert_eq!(names, vec!["GAMES", "MUSICIANS"]);
        let h = lib.dir("MUSICIANS/H/Hubbard_Tiny").unwrap();
        assert_eq!(h.files.len(), 2);
        let c = lib
            .find("MUSICIANS/H/Hubbard_Tiny/Commando_Tiny.sid")
            .unwrap();
        assert_eq!(c.songs, 3);
        assert_eq!(&*c.lengths, &[10_000, 20_000, 30_500]);
        assert_eq!(c.length_ms(3), Some(30_500));
        assert_eq!(c.length_ms(4), None);
        assert_eq!(
            lib.hvsc_path(c.rel()).as_deref(),
            Some("/MUSICIANS/H/Hubbard_Tiny/Commando_Tiny.sid")
        );
        // Search: every word must match title, author, year or path.
        assert_eq!(lib.search("tiny").len(), 2);
        assert_eq!(lib.search("HUBBARD delta").len(), 1);
        assert_eq!(lib.search("1985").len(), 1);
        assert_eq!(lib.search("nirusid tests").len(), 3);
        assert!(lib.search("zzz").is_empty());
        assert!(lib.search("  ").is_empty());
        let mut ids = lib.search("tests");
        lib.sort(&mut ids, Sort::Title);
        let t: Vec<&str> = ids
            .iter()
            .map(|&i| lib.entries[i as usize].title())
            .collect();
        assert_eq!(t, vec!["Arcade Thing", "Commando Tiny", "Delta Tiny"]);
        lib.sort(&mut ids, Sort::Year);
        assert_eq!(lib.entries[ids[2] as usize].year(), 2026);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn cache_round_trip_and_rescan_reuses_entries() {
        let d = lib_dir("cache");
        let lib = Library::scan(&d, None, None, &|_| {});
        let bytes = lib.encode((12, 34));
        let (back, stamp) = Library::decode(&bytes).unwrap();
        assert_eq!(stamp, (12, 34));
        assert!(back.same_as(&lib));
        assert_eq!(back.search("delta").len(), 1);
        assert!(Library::decode(&bytes[..bytes.len() - 3]).is_none());
        assert!(Library::decode(b"garbage").is_none());
        // A rescan with nothing changed gives the same index; a new file
        // shows up.
        let again = Library::scan(&d, Some(&back), None, &|_| {});
        assert!(again.same_as(&lib));
        std::fs::write(d.join("GAMES/New.sid"), tiny_psid(2, 1, false, "Brand New")).unwrap();
        let more = Library::scan(&d, Some(&back), None, &|_| {});
        assert_eq!(more.len(), 4);
        assert_eq!(more.search("brand").len(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn hvsc_below_c64music() {
        let d = std::env::temp_dir().join(format!("nirusid-c64music-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("C64Music/DOCUMENTS")).unwrap();
        std::fs::write(d.join("C64Music/DOCUMENTS/STIL.txt"), "").unwrap();
        let lib = Library::empty(d.clone());
        assert_eq!(lib.hvsc_prefix.as_deref(), Some("C64Music"));
        assert_eq!(
            lib.hvsc_path("C64Music/GAMES/X.sid").as_deref(),
            Some("/GAMES/X.sid")
        );
        assert_eq!(lib.hvsc_path("Other/X.sid"), None);
        assert!(stil_file(&d).is_some());
        std::fs::remove_dir_all(d).unwrap();
    }
}
