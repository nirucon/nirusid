//! NIRUSID's keys: one table for what a key does and for the help overlay
//! (`?`, `F1`), so the two cannot drift apart. The suite's standard keys
//! come first; the keys NIRUSID had before stay (`q` quits, as before).
//! The media keys (play, stop, next, previous) are read before the table
//! and work in every mode.
use nirukit::keys::{Keymap, Standard};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    Help,
    Close,
    Quit,
    Find,
    PlayPause,
    Restart,
    Pause,
    Stop,
    Play,
    NextTune,
    PrevTune,
    NextSub,
    PrevSub,
    /// Left or Right: 5 seconds back or forward.
    Seek,
    /// Shift with Left or Right: 30 seconds.
    SeekLong,
    /// `+` (or `=`) and `-`.
    Volume,
    Mute,
    AllVoices,
    NextChip,
    Model,
    Clock,
    Repeat,
    Shuffle,
    NextView,
    PrevView,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Parent,
    Sort,
    Goto,
    Add,
    AddPlaying,
    Favourite,
    Remove,
    MoveUp,
    MoveDown,
    SavePlaylist,
    /// `e` WAV, `E` FLAC.
    Export,
    Settings,
    ChipView,
    PixelFont,
    Rescan,
}

pub fn table() -> Keymap<K> {
    // Before the key table a character worked with Alt (and Shift) too,
    // most named keys with any modifier, and Ctrl+S, Ctrl+F and Ctrl+Q
    // with Shift or Alt: those stay, hidden.
    let alt = &["Alt"];
    let ctrl = &["Shift", "Alt", "Alt+Shift"];
    let no_shift = &["Ctrl", "Alt", "Ctrl+Alt"];
    Keymap::new()
        .standard(Standard {
            help: K::Help,
            close: K::Close,
            quit: None,
            close_window: None,
            find: Some(K::Find),
        })
        .bind(&format!("{}, ~Alt+?", also("~F1", ANY)), K::Help, "")
        .bind(&also("~Esc", ANY), K::Close, "")
        .bind(&also("~Alt+/", &[]), K::Find, "")
        .bind(&also("~Ctrl+F", ctrl), K::Find, "")
        .bind(
            &format!("{}, Ctrl+W, {}", also("Ctrl+Q", ctrl), also("q", alt)),
            K::Quit,
            "Quit",
        )
        .section("Playing")
        .bind(
            &also("Space", &["Shift", "Alt", "Alt+Shift"]),
            K::PlayPause,
            "Play or pause",
        )
        .bind(
            &also("x", alt),
            K::Restart,
            "Play; restart the tune while it plays",
        )
        .bind(&also("c", alt), K::Pause, "Pause")
        .bind(&also("v", alt), K::Stop, "Stop")
        .bind(&also("n, b", alt), K::NextTune, "Next tune")
        .bind(&also("p, z", alt), K::PrevTune, "Previous tune")
        .bind(&also("], .", alt), K::NextSub, "Next subtune")
        .bind(&also("[, Comma", alt), K::PrevSub, "Previous subtune")
        .bind(
            &also("Left, Right", no_shift),
            K::Seek,
            "Seek 5 seconds back or forward",
        )
        .bind(
            &also("Shift+Left, Shift+Right", no_shift),
            K::SeekLong,
            "Seek 30 seconds",
        )
        .bind(&also("+, -, ~=", alt), K::Volume, "Volume up or down")
        .bind(
            &also("1, ~2, ~3, ~4, ~5, ~6, ~7, ~8, ~9", alt),
            K::Mute,
            "Mute a voice: 1 2 3 chip 1, 4 to 9 chips 2 and 3",
        )
        .bind(&also("0", alt), K::AllVoices, "All voices on")
        .bind(
            &also("k", alt),
            K::NextChip,
            "Show the next chip of a 2SID or 3SID tune",
        )
        .bind(&also("m", alt), K::Model, "Chip model: auto, 6581, 8580")
        .bind(&also("t", alt), K::Clock, "Clock: auto, PAL, NTSC")
        .bind(&also("r", alt), K::Repeat, "Repeat: off, all, one")
        .bind(&also("s", alt), K::Shuffle, "Shuffle on or off")
        .bind(
            &also("e, E", alt),
            K::Export,
            "Export the subtune: e WAV, E FLAC",
        )
        .section("Lists")
        .bind(&also("Tab", no_shift), K::NextView, "Next view")
        .bind(&also("Shift+Tab", no_shift), K::PrevView, "Previous view")
        .bind(&also("Up", alt), K::Up, "Move up")
        .bind(&also("Down", alt), K::Down, "Move down")
        .bind(&also("PgUp", ANY), K::PageUp, "Up a page")
        .bind(&also("PgDn", ANY), K::PageDown, "Down a page")
        .bind(&also("Home", ANY), K::Home, "To the first")
        .bind(&also("End", ANY), K::End, "To the last")
        .bind(
            &also("Enter, ~KP_Enter", ANY),
            K::Play,
            "Play the selected tune, open a folder",
        )
        .bind(&also("Backspace", ANY), K::Parent, "Up one folder")
        .bind(
            &also("o", alt),
            K::Sort,
            "Sort by name, title, author or year",
        )
        .bind(&also("g", alt), K::Goto, "Go to the playing tune")
        .bind(
            &also("a", alt),
            K::Add,
            "Add the selected tune to the playlist",
        )
        .bind(
            &also("A", alt),
            K::AddPlaying,
            "Add the playing tune to the playlist",
        )
        .bind(&also("f", alt), K::Favourite, "Favourite on or off")
        .bind(
            &also("Delete", ANY),
            K::Remove,
            "Remove from the playlist, favourites or history",
        )
        .bind(
            &also("Shift+Up, ~Ctrl+Up, ~Ctrl+Shift+Up, ~Ctrl+Alt+Up", &["Alt"]),
            K::MoveUp,
            "Move up in the playlist",
        )
        .bind(
            &also(
                "Shift+Down, ~Ctrl+Down, ~Ctrl+Shift+Down, ~Ctrl+Alt+Down",
                &["Alt"],
            ),
            K::MoveDown,
            "Move down in the playlist",
        )
        .bind(
            &also("Ctrl+S", ctrl),
            K::SavePlaylist,
            "Save the playlist under a name",
        )
        .section("Window")
        .bind(
            &also("F2", ANY),
            K::Settings,
            "Settings (library folder, lengths, look)",
        )
        .bind(&also("F3", ANY), K::ChipView, "Chip view on or off")
        .bind(&also("F4", ANY), K::PixelFont, "Pixel font on or off")
        .bind(&also("F5", ANY), K::Rescan, "Rescan the library")
}

/// Every set of Ctrl, Alt and Shift.
const ANY: &[&str] = &[
    "Ctrl",
    "Alt",
    "Shift",
    "Ctrl+Alt",
    "Ctrl+Shift",
    "Alt+Shift",
    "Ctrl+Alt+Shift",
];

/// `keys` and, hidden, each of them with each modifier set in `mods`: the
/// modifiers that did not change a key before the key table. An upper-case
/// letter is Shift and its key under Ctrl or Alt.
fn also(keys: &str, mods: &[&str]) -> String {
    let mut out = keys.to_string();
    for k in keys.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        let k = k.trim_start_matches('~');
        let mut cs = k.chars();
        let key = match (cs.next(), cs.next()) {
            (Some(c), None) if c.is_ascii_uppercase() => {
                format!("Shift+{}", c.to_ascii_lowercase())
            }
            _ => k.to_string(),
        };
        for m in mods {
            out.push_str(&format!(", ~{m}+{key}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nirukit::shell::KeyEv;

    #[test]
    fn the_key_table_is_sound() {
        let t = table();
        assert!(t.problems().is_empty(), "{:?}", t.problems());
        assert_eq!(t.keys_for(K::Find), "/, Ctrl+F");
        assert_eq!(t.keys_for(K::Help), "?, F1");
        assert_eq!(t.keys_for(K::Quit), "Ctrl+Q, Ctrl+W, q");
    }

    fn ev(sym: u32, ctrl: bool, shift: bool, alt: bool, ch: Option<char>) -> KeyEv {
        let base = match ch {
            Some(c) if c.is_ascii_alphabetic() => c.to_ascii_lowercase() as u32,
            _ => sym,
        };
        KeyEv {
            sym,
            ctrl,
            shift,
            alt,
            logo: false,
            base,
            ch,
        }
    }

    #[test]
    fn the_keys_from_before_the_table_still_work() {
        let t = table();
        let l = |sym: u32, c, s, a, ch| t.lookup(&ev(sym, c, s, a, ch));
        assert_eq!(l(0x6e, false, false, true, Some('n')), Some(K::NextTune));
        assert_eq!(l(0x41, false, true, true, Some('A')), Some(K::AddPlaying));
        assert_eq!(l(0x20, false, true, false, Some(' ')), Some(K::PlayPause));
        assert_eq!(l(0x53, true, true, false, Some('S')), Some(K::SavePlaylist));
        assert_eq!(l(0x46, true, true, false, Some('F')), Some(K::Find));
        assert_eq!(l(0x51, true, true, false, Some('Q')), Some(K::Quit));
        assert_eq!(l(0x71, false, false, true, Some('q')), Some(K::Quit));
        assert_eq!(l(0xff51, true, false, false, None), Some(K::Seek));
        assert_eq!(l(0xff53, true, true, false, None), Some(K::SeekLong));
        assert_eq!(l(0xff52, false, false, true, None), Some(K::Up));
        assert_eq!(l(0xff52, true, false, false, None), Some(K::MoveUp));
        assert_eq!(l(0xff0d, true, false, false, None), Some(K::Play));
        assert_eq!(l(0xffbf, false, true, false, None), Some(K::Settings));
        assert_eq!(l(0x2b, false, true, true, Some('+')), Some(K::Volume));
        assert_eq!(l(0x2c, false, false, true, Some(',')), Some(K::PrevSub));
    }
}
