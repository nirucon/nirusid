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
    Keymap::new()
        .standard(Standard {
            help: K::Help,
            close: K::Close,
            quit: None,
            close_window: None,
            find: Some(K::Find),
        })
        .bind("Ctrl+Q, Ctrl+W, q", K::Quit, "Quit")
        .section("Playing")
        .bind("Space", K::PlayPause, "Play or pause")
        .bind("x", K::Restart, "Play; restart the tune while it plays")
        .bind("c", K::Pause, "Pause")
        .bind("v", K::Stop, "Stop")
        .bind("n, b", K::NextTune, "Next tune")
        .bind("p, z", K::PrevTune, "Previous tune")
        .bind("], .", K::NextSub, "Next subtune")
        .bind("[, Comma", K::PrevSub, "Previous subtune")
        .bind("Left, Right", K::Seek, "Seek 5 seconds back or forward")
        .bind("Shift+Left, Shift+Right", K::SeekLong, "Seek 30 seconds")
        .bind("+, -, ~=", K::Volume, "Volume up or down")
        .bind(
            "1, ~2, ~3, ~4, ~5, ~6, ~7, ~8, ~9",
            K::Mute,
            "Mute a voice: 1 2 3 chip 1, 4 to 9 chips 2 and 3",
        )
        .bind("0", K::AllVoices, "All voices on")
        .bind(
            "k",
            K::NextChip,
            "Show the next chip of a 2SID or 3SID tune",
        )
        .bind("m", K::Model, "Chip model: auto, 6581, 8580")
        .bind("t", K::Clock, "Clock: auto, PAL, NTSC")
        .bind("r", K::Repeat, "Repeat: off, all, one")
        .bind("s", K::Shuffle, "Shuffle on or off")
        .bind("e, E", K::Export, "Export the subtune: e WAV, E FLAC")
        .section("Lists")
        .bind("Tab", K::NextView, "Next view")
        .bind("Shift+Tab", K::PrevView, "Previous view")
        .bind("Up", K::Up, "Move up")
        .bind("Down", K::Down, "Move down")
        .bind(
            "PgUp, ~Shift+PgUp, ~Ctrl+PgUp, ~Alt+PgUp",
            K::PageUp,
            "Up a page",
        )
        .bind(
            "PgDn, ~Shift+PgDn, ~Ctrl+PgDn, ~Alt+PgDn",
            K::PageDown,
            "Down a page",
        )
        .bind(
            "Home, ~Shift+Home, ~Ctrl+Home, ~Alt+Home",
            K::Home,
            "To the first",
        )
        .bind(
            "End, ~Shift+End, ~Ctrl+End, ~Alt+End",
            K::End,
            "To the last",
        )
        .bind(
            "Enter, ~KP_Enter",
            K::Play,
            "Play the selected tune, open a folder",
        )
        .bind("Backspace", K::Parent, "Up one folder")
        .bind("o", K::Sort, "Sort by name, title, author or year")
        .bind("g", K::Goto, "Go to the playing tune")
        .bind("a", K::Add, "Add the selected tune to the playlist")
        .bind("A", K::AddPlaying, "Add the playing tune to the playlist")
        .bind("f", K::Favourite, "Favourite on or off")
        .bind(
            "Delete",
            K::Remove,
            "Remove from the playlist, favourites or history",
        )
        .bind("Shift+Up, ~Ctrl+Up", K::MoveUp, "Move up in the playlist")
        .bind(
            "Shift+Down, ~Ctrl+Down",
            K::MoveDown,
            "Move down in the playlist",
        )
        .bind("Ctrl+S", K::SavePlaylist, "Save the playlist under a name")
        .section("Window")
        .bind(
            "F2",
            K::Settings,
            "Settings (library folder, lengths, look)",
        )
        .bind("F3", K::ChipView, "Chip view on or off")
        .bind("F4", K::PixelFont, "Pixel font on or off")
        .bind("F5", K::Rescan, "Rescan the library")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_table_is_sound() {
        let t = table();
        assert!(t.problems().is_empty(), "{:?}", t.problems());
        assert_eq!(t.keys_for(K::Find), "/, Ctrl+F");
        assert_eq!(t.keys_for(K::Help), "?, F1");
        assert_eq!(t.keys_for(K::Quit), "Ctrl+Q, Ctrl+W, q");
    }
}
