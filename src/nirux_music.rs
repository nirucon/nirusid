//! The "NIRUX music" collection: the eleven NIRUX chiptunes, which are not
//! SID files but Ogg Vorbis, installed as `~/.local/share/nirux/music/
//! nirux-N-key.ogg`. Titles and descriptions come from `nirudemo --songs`
//! (tab separated: number, key, title, seconds, file name, description);
//! without nirudemo the same list is built in.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub number: u32,
    pub key: String,
    pub title: String,
    pub seconds: u32,
    pub file: PathBuf,
    pub about: String,
}

const BUILT_IN: &str = "\
1\tginnungagap\tGinnungagap\t0\tnirux-1-ginnungagap.ogg\tD minor, 76 BPM: the void, a waking arpeggio, a bouncing bass and a lead with its echo
2\tyggdrasil\tYggdrasil\t0\tnirux-2-yggdrasil.ogg\tA minor, 84 BPM: the world tree rising, a bouncing bass and two lead themes
3\thel\tHel\t0\tnirux-3-hel.ogg\tE minor, 3/4: a calm, Satie-like sway between two chords
4\tfimbulvetr\tFimbulvetr\t0\tnirux-4-fimbulvetr.ogg\tC minor, 56 BPM: wind, deep pads, a slow heartbeat and far bells
5\tmimir\tMimir\t0\tnirux-5-mimir.ogg\tF sharp minor, 60 BPM: slow and free like a gnossienne
6\tsurtr\tSurtr\t0\tnirux-6-surtr.ogg\tE minor, 104 BPM: the most driving piece, with a growling breakdown
7\tnorns\tNorns\t0\tnirux-7-norns.ogg\tG minor, 72 BPM: three figures of different lengths drift against each other
8\tnidhogg\tNidhogg\t0\tnirux-8-nidhogg.ogg\tB Phrygian, 68 BPM: a heavy growl and circling bells
9\tvanaheim\tVanaheim\t0\tnirux-9-vanaheim.ogg\tF minor, 3/4: a pastoral, Satie-like waltz
10\tragnarok\tRagnarok\t0\tnirux-10-ragnarok.ogg\tC sharp minor, 96 BPM: a heartbeat, a climax and a collapse into wind
11\tgimle\tGimle\t0\tnirux-11-gimle.ogg\tA minor, 64 BPM: a calm, hopeful close that ends on a major chord
";

pub fn music_dir() -> PathBuf {
    crate::config::data_home().join("nirux/music")
}

/// Parse `nirudemo --songs` output; files are looked up in `dir`.
pub fn parse_songs(text: &str, dir: &Path) -> Vec<Song> {
    let mut out: Vec<Song> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 5 {
                return None;
            }
            let file = Path::new(f[4].trim());
            if file.components().count() != 1 {
                return None;
            }
            Some(Song {
                number: f[0].trim().parse().ok()?,
                key: f[1].trim().to_string(),
                title: f[2].trim().to_string(),
                seconds: f[3].trim().parse::<f32>().map(|s| s as u32).unwrap_or(0),
                file: dir.join(file),
                about: f.get(5).map(|s| s.trim().to_string()).unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by_key(|s| s.number);
    out
}

/// The collection: listed songs whose file exists, then any other
/// `nirux-*.ogg` in the folder.
pub fn discover() -> Vec<Song> {
    let dir = music_dir();
    let listed = std::process::Command::new("nirudemo")
        .arg("--songs")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| BUILT_IN.to_string());
    collect(&listed, &dir)
}

pub fn collect(listing: &str, dir: &Path) -> Vec<Song> {
    let mut songs: Vec<Song> = parse_songs(listing, dir)
        .into_iter()
        .filter(|s| s.file.is_file())
        .collect();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut extra: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "ogg")
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("nirux-"))
                    && !songs.iter().any(|s| &s.file == p)
            })
            .collect();
        extra.sort();
        for p in extra {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy();
            songs.push(Song {
                number: 0,
                key: stem.to_string(),
                title: stem.trim_start_matches("nirux-").replace('-', " "),
                seconds: 0,
                file: p.clone(),
                about: String::new(),
            });
        }
    }
    songs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_listing_and_keeps_existing_files() {
        let d = std::env::temp_dir().join(format!("nirusid-nirux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("nirux-1-ginnungagap.ogg"), b"x").unwrap();
        std::fs::write(d.join("nirux-12-extra-song.ogg"), b"x").unwrap();
        let text = "2\tyggdrasil\tYggdrasil\t95\tnirux-2-yggdrasil.ogg\tA minor\n1\tginnungagap\tGinnungagap\t120.4\tnirux-1-ginnungagap.ogg\tD minor, 76 BPM\nbad line\n3\tx\tEvil\t1\t../../etc/passwd\tno\n";
        let all = parse_songs(text, &d);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].number, 1);
        assert_eq!(all[0].seconds, 120);
        assert_eq!(all[0].about, "D minor, 76 BPM");
        let songs = collect(text, &d);
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].title, "Ginnungagap");
        assert_eq!(songs[1].title, "12 extra song");
        assert_eq!(parse_songs(BUILT_IN, &d).len(), 11);
        std::fs::remove_dir_all(d).unwrap();
    }
}
