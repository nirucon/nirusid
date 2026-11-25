//! Playlists, favourites and history as M3U files in
//! `~/.local/share/nirusid/`: `playlist.m3u`, `favourites.m3u`,
//! `history.m3u` and named playlists in `playlists/NAME.m3u`. A subtune
//! other than the start song is kept in a `#NIRUSID subtune=N` line before
//! the path, which other players ignore.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    /// 0 is the tune's start song.
    pub subtune: u16,
}

impl Item {
    pub fn new(path: PathBuf, subtune: u16) -> Item {
        Item { path, subtune }
    }
    pub fn is_ogg(&self) -> bool {
        self.path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ogg"))
    }
}

pub const HISTORY_MAX: usize = 300;

pub fn parse(text: &str, base: &Path) -> Vec<Item> {
    let mut out = Vec::new();
    let mut sub = 0u16;
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("#NIRUSID subtune=") {
            sub = v.trim().parse().unwrap_or(0);
            continue;
        }
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let p = Path::new(l);
        let path = if p.is_absolute() {
            p.to_path_buf()
        } else {
            base.join(p)
        };
        out.push(Item::new(path, sub));
        sub = 0;
    }
    out
}

pub fn render(items: &[Item]) -> String {
    let mut s = String::from("#EXTM3U\n");
    for i in items {
        if i.subtune != 0 {
            s.push_str(&format!("#NIRUSID subtune={}\n", i.subtune));
        }
        s.push_str(&i.path.to_string_lossy());
        s.push('\n');
    }
    s
}

pub fn load(path: &Path) -> Vec<Item> {
    let base = path.parent().unwrap_or(Path::new("/"));
    std::fs::read_to_string(path)
        .map(|t| parse(&t, base))
        .unwrap_or_default()
}

pub fn save(path: &Path, items: &[Item]) -> std::io::Result<()> {
    crate::config::write_atomic(path, render(items).as_bytes())
}

pub fn playlist_path() -> PathBuf {
    crate::config::data_dir().join("playlist.m3u")
}
pub fn favourites_path() -> PathBuf {
    crate::config::data_dir().join("favourites.m3u")
}
pub fn history_path() -> PathBuf {
    crate::config::data_dir().join("history.m3u")
}
pub fn playlists_dir() -> PathBuf {
    crate::config::data_dir().join("playlists")
}

/// A file name for a playlist the user named: letters, digits, space,
/// dot, dash and underscore.
pub fn safe_name(name: &str) -> Option<String> {
    let n: String = name
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .collect();
    let n = n.trim().trim_start_matches('.').to_string();
    (!n.is_empty()).then_some(n)
}

/// Saved playlists, sorted by name.
pub fn saved() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(playlists_dir())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "m3u"))
                .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), p))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|(n, _)| n.to_lowercase());
    out
}

/// Put `item` first in the history, without duplicates, capped.
pub fn push_history(history: &mut Vec<Item>, item: Item) {
    history.retain(|i| i != &item);
    history.insert(0, item);
    history.truncate(HISTORY_MAX);
}

/// Move entry `from` by `delta` places; returns its new index.
pub fn move_item(items: &mut [Item], from: usize, delta: isize) -> usize {
    if items.is_empty() || from >= items.len() {
        return from;
    }
    let to = (from as isize + delta).clamp(0, items.len() as isize - 1) as usize;
    if to < from {
        items[to..=from].rotate_right(1);
    } else {
        items[from..=to].rotate_left(1);
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m3u_round_trip_with_subtunes() {
        let items = vec![
            Item::new(PathBuf::from("/m/a.sid"), 0),
            Item::new(PathBuf::from("/m/b c.sid"), 3),
        ];
        let text = render(&items);
        assert!(text.contains("#NIRUSID subtune=3\n/m/b c.sid"));
        assert_eq!(parse(&text, Path::new("/")), items);
        let rel = parse("#EXTM3U\n#EXTINF:1,x\nsub/x.sid\n", Path::new("/base"));
        assert_eq!(rel, vec![Item::new(PathBuf::from("/base/sub/x.sid"), 0)]);
    }

    #[test]
    fn history_moves_and_names() {
        let a = Item::new(PathBuf::from("/a.sid"), 0);
        let b = Item::new(PathBuf::from("/b.sid"), 0);
        let mut h = vec![];
        push_history(&mut h, a.clone());
        push_history(&mut h, b.clone());
        push_history(&mut h, a.clone());
        assert_eq!(h, vec![a.clone(), b.clone()]);
        let c = Item::new(PathBuf::from("/c.sid"), 2);
        let mut l = vec![a.clone(), b.clone(), c.clone()];
        assert_eq!(move_item(&mut l, 0, 2), 2);
        assert_eq!(l, vec![b.clone(), c.clone(), a.clone()]);
        assert_eq!(move_item(&mut l, 2, -1), 1);
        assert_eq!(l, vec![b.clone(), a.clone(), c.clone()]);
        assert_eq!(move_item(&mut l, 0, -5), 0);
        assert_eq!(safe_name(" My/Mix: 1 ").as_deref(), Some("MyMix 1"));
        assert_eq!(safe_name("../.."), None);
        assert!(Item::new(PathBuf::from("/x/nirux-1-a.OGG"), 0).is_ogg());
    }
}
