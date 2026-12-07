//! The NIRUSID window: state, keys, mouse and the play queue. Drawing is in
//! `draw.rs`.
use crate::gui::canvas::Rect;
use crate::gui::shell::{self, App, Frame, KeyEv, Mouse, Redraw, Waker};
use crate::gui::text::Text;
use crate::gui::theme::Theme;
use crate::gui::x::Pointer;
use crate::keymap::{self, K};
use nirukit::keys::{self, Help, Keymap};
use nirukit::look;
use nirusid::config::{self, Config, Repeat};
use nirusid::engine::{LoadOpts, Roms};
use nirusid::index::{self, Library, Sort};
use nirusid::lists::{self, Item};
use nirusid::mpris::{self, Ctl, Mpris};
use nirusid::nirux_music::{self, Song};
use nirusid::player::{self, Cmd, Player, Source, State};
use nirusid::sidfile::Header;
use nirusid::songlengths::Songlengths;
use nirusid::stil::{self, Stil};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Msg {
    /// A library (from the cache or a scan); true when final.
    Library(Arc<Library>, bool),
    Songlengths(Arc<Songlengths>),
    Stil(Option<Arc<Stil>>),
    Nirux(Vec<Song>),
    Instance(Vec<String>),
    Ctl(Ctl),
    Mpris(Result<Arc<Mpris>, String>),
    Exported(Result<PathBuf, String>),
    Player,
    Progress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Library,
    Search,
    Playlist,
    Favourites,
    History,
    Nirux,
    Saved(usize),
}

impl View {
    pub fn label(&self) -> &'static str {
        match self {
            View::Library => "LIBRARY",
            View::Search => "SEARCH",
            View::Playlist => "PLAYLIST",
            View::Favourites => "FAVOURITES",
            View::History => "HISTORY",
            View::Nirux => "NIRUX MUSIC",
            View::Saved(_) => "SAVED",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Up,
    Dir(u32),
    Entry(u32),
    /// An item of the current list view.
    Item(usize),
    Song(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Row(usize),
    View(View),
    Prev,
    Play,
    Stop,
    Next,
    SubPrev,
    SubNext,
    Seek,
    Voice(usize),
    Chip(usize),
    Repeat,
    Shuffle,
    Model,
    Clock,
    Volume,
    Help,
    Setting(usize),
    Overlay,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PromptKind {
    SavePlaylist,
    Library,
    ExportDir,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    None,
    Settings,
    Prompt(PromptKind, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibState {
    Loading,
    Scanning,
    Ready,
}

/// What is loaded in the player.
pub struct NowPlaying {
    pub item: Item,
    pub title: String,
    pub author: String,
    pub released: String,
    pub header: Option<Header>,
    pub hvsc: Option<String>,
    pub lengths: Vec<u32>,
    pub stil: Option<stil::Entry>,
    pub folder: Option<stil::Entry>,
    pub song: Option<Song>,
    pub data: Option<Arc<Vec<u8>>>,
    pub track: u64,
}

pub const SETTINGS: &[&str] = &[
    "Library folder",
    "Default length",
    "Play all subtunes",
    "Chip model",
    "Clock",
    "Resampling filter",
    "Frames per second",
    "Pixel font",
    "Colours",
    "Chip view and raster bars",
    "Export folder",
    "Rescan the library",
];

pub struct SidApp {
    pub cfg: Config,
    cfg_writable: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    waker: Waker,
    pub player: Player,
    pub lib: Arc<Library>,
    pub lib_state: LibState,
    pub scan_count: Arc<AtomicUsize>,
    pub songlengths: Option<Arc<Songlengths>>,
    pub stil: Option<Arc<Stil>>,
    pub view: View,
    pub dir: String,
    pub rows: Vec<Row>,
    pub sel: usize,
    pub scroll: usize,
    pub list_rows: usize,
    pub sort: Sort,
    pub query: String,
    pub typing: bool,
    pub playlist: Vec<Item>,
    pub favourites: Vec<Item>,
    pub history: Vec<Item>,
    pub saved: Vec<(String, PathBuf)>,
    pub saved_items: Vec<Item>,
    pub nirux: Option<Vec<Song>>,
    nirux_asked: bool,
    pub queue: Vec<Item>,
    pub queue_pos: usize,
    pub now: Option<NowPlaying>,
    pub gen: u64,
    pub audible: [bool; 9],
    pub chip_view: usize,
    pub overlay: Overlay,
    /// The keys, and the help overlay drawn from them (`?`, `F1`).
    pub keymap: Keymap<K>,
    pub help: Help,
    pub settings_sel: usize,
    pub toast: Option<(String, Instant)>,
    pub visible: bool,
    pub last_anim: Instant,
    pub hits: Vec<(Rect, Hit)>,
    pub hover: Option<Hit>,
    mpris: Option<Arc<Mpris>>,
    mpris_state: mpris::State,
    last_click: Option<(Instant, usize)>,
    pub export: Option<(Arc<AtomicU32>, String)>,
    roms: Arc<Roms>,
    quit: bool,
    raise: bool,
    rng: u64,
    pub track_counter: u64,
    pub seek_drag: bool,
    pub seek_rect: Rect,
    pub frames_drawn: u64,
    last_second: u32,
    /// The window size.
    pub win: (i32, i32),
    /// This redraw covers the whole window (see `App::full_redraw`).
    pub full_pass: bool,
    /// The player's state for the redraw being painted.
    pub frame_snap: Option<(player::Status, Option<player::Snap>, Vec<player::Snap>)>,
    /// The left button is down (a drag).
    button1: bool,
    title_text: String,
}

fn trace(s: &str) {
    if shell::trace_on() {
        eprintln!("trace|{s}");
    }
}

fn load_opts(cfg: &Config) -> LoadOpts {
    LoadOpts {
        model: cfg.chip_model.code(),
        clock: cfg.clock.code(),
        rate: player::RATE,
        resample: cfg.resample,
    }
}

impl SidApp {
    pub fn new(cfg: Config, cfg_writable: bool, waker: Waker, open: Vec<PathBuf>) -> SidApp {
        let (tx, rx) = std::sync::mpsc::channel();
        let roms = Arc::new(Roms::find(&cfg));
        let ptx = tx.clone();
        let player = Player::start(
            cfg.volume,
            load_opts(&cfg),
            cfg.audio.clone(),
            roms.clone(),
            Box::new(move || {
                let _ = ptx.send(Msg::Player);
                waker.wake();
            }),
        );
        let root = cfg.library_dir();
        let mut app = SidApp {
            cfg_writable,
            tx,
            rx,
            waker,
            player,
            lib: Arc::new(Library::empty(root)),
            lib_state: LibState::Loading,
            scan_count: Arc::new(AtomicUsize::new(0)),
            songlengths: None,
            stil: None,
            view: View::Library,
            dir: String::new(),
            rows: Vec::new(),
            sel: 0,
            scroll: 0,
            list_rows: 10,
            sort: Sort::Name,
            query: String::new(),
            typing: false,
            playlist: lists::load(&lists::playlist_path()),
            favourites: lists::load(&lists::favourites_path()),
            history: lists::load(&lists::history_path()),
            saved: lists::saved(),
            saved_items: Vec::new(),
            nirux: None,
            nirux_asked: false,
            queue: Vec::new(),
            queue_pos: 0,
            now: None,
            gen: 0,
            audible: [true; 9],
            chip_view: 0,
            overlay: Overlay::None,
            keymap: keymap::table(),
            help: Help::default(),
            settings_sel: 0,
            toast: None,
            visible: true,
            last_anim: Instant::now(),
            hits: Vec::new(),
            hover: None,
            mpris: None,
            mpris_state: mpris::State::default(),
            last_click: None,
            export: None,
            roms,
            quit: false,
            raise: false,
            rng: std::process::id() as u64 ^ 0x9e37_79b9_7f4a_7c15,
            track_counter: 0,
            seek_drag: false,
            seek_rect: Rect::default(),
            frames_drawn: 0,
            win: (1120, 760),
            full_pass: true,
            frame_snap: None,
            button1: false,
            title_text: "NIRUSID".into(),
            last_second: u32::MAX,
            cfg,
        };
        app.start_library(false);
        app.start_mpris();
        app.start_instance();
        app.rebuild_rows();
        if !open.is_empty() {
            app.queue = open.into_iter().map(|p| Item::new(p, 0)).collect();
            app.queue_pos = 0;
            app.play_queue(true);
        }
        app
    }

    fn wake_tx(&self) -> (Sender<Msg>, Waker) {
        (self.tx.clone(), self.waker)
    }

    // ------------------------------------------------------- background

    /// Load the cached index, then check the files again (or scan for the
    /// first time), then read Songlengths and STIL. All on one worker.
    fn start_library(&mut self, force_scan: bool) {
        let (tx, w) = self.wake_tx();
        let root = self.cfg.library_dir();
        let count = self.scan_count.clone();
        count.store(0, Ordering::Relaxed);
        self.lib_state = LibState::Loading;
        std::thread::Builder::new()
            .name("nirusid-library".into())
            .spawn(move || {
                let send = |m: Msg| {
                    let _ = tx.send(m);
                    w.wake();
                };
                let sl_file = index::songlengths_file(&root);
                let stamp = index::stamp_of(sl_file.as_deref());
                let cached = if force_scan {
                    None
                } else {
                    Library::load_cache(&root).map(|(l, s)| (Arc::new(l), s))
                };
                let cached_lib = cached.as_ref().map(|(l, _)| &**l);
                let cache_stamp = cached.as_ref().map(|(_, s)| *s);
                if let Some((lib, _)) = &cached {
                    send(Msg::Library(lib.clone(), false));
                }
                // Songlengths: needed to fill lengths when they changed or
                // for a first scan, and kept as an MD5 table for files
                // outside the library.
                let mut songlengths = sl_file
                    .as_ref()
                    .and_then(|p| std::fs::read(p).ok())
                    .map(|b| Songlengths::parse(&String::from_utf8_lossy(&b)));
                let lengths_changed = cache_stamp != Some(stamp);
                let progress = {
                    let tx = tx.clone();
                    let count = count.clone();
                    move |n: usize| {
                        count.store(n, Ordering::Relaxed);
                        let _ = tx.send(Msg::Progress);
                        w.wake();
                    }
                };
                let still = !lengths_changed && cached_lib.is_some_and(|c| c.unchanged());
                if still {
                    let (lib, _) = cached.as_ref().unwrap();
                    send(Msg::Library(lib.clone(), true));
                } else {
                    let lib = Library::scan(
                        &root,
                        cached_lib,
                        if lengths_changed || cached_lib.is_none() {
                            songlengths.as_ref()
                        } else {
                            None
                        },
                        &progress,
                    );
                    if !lib.is_empty() || cached_lib.is_some() {
                        let _ = lib.save_cache(stamp);
                    }
                    send(Msg::Library(Arc::new(lib), true));
                }
                drop(cached);
                if let Some(sl) = songlengths.as_mut() {
                    sl.drop_paths();
                }
                if let Some(sl) = songlengths {
                    send(Msg::Songlengths(Arc::new(sl)));
                }
                let stil = index::stil_file(&root).and_then(|p| Stil::open(p).ok());
                send(Msg::Stil(stil.map(Arc::new)));
                // The scan, the Songlengths path table and the STIL text
                // were temporary: give that memory back to the system.
                unsafe { libc::malloc_trim(0) };
            })
            .ok();
    }

    fn start_mpris(&self) {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
            && std::env::var_os("XDG_RUNTIME_DIR")
                .map(|d| !Path::new(&d).join("bus").exists())
                .unwrap_or(true)
        {
            return;
        }
        let (tx, w) = self.wake_tx();
        std::thread::Builder::new()
            .name("nirusid-mpris-start".into())
            .spawn(move || {
                let (ctx, crx) = std::sync::mpsc::channel::<Ctl>();
                let tx2 = tx.clone();
                // Forward MPRIS calls into the window's queue.
                std::thread::Builder::new()
                    .name("nirusid-mpris-fwd".into())
                    .spawn(move || {
                        while let Ok(c) = crx.recv() {
                            let _ = tx2.send(Msg::Ctl(c));
                            w.wake();
                        }
                    })
                    .ok();
                let r = Mpris::start(ctx, Box::new(|| {}))
                    .map(Arc::new)
                    .map_err(|e| e.to_string());
                let _ = tx.send(Msg::Mpris(r));
                w.wake();
            })
            .ok();
    }

    fn start_instance(&self) {
        let (tx, w) = self.wake_tx();
        if let Some(l) = nirusid::instance::listen(Box::new(move |lines| {
            let _ = tx.send(Msg::Instance(lines));
            w.wake();
        })) {
            // Kept for the life of the process; removes the socket at exit.
            std::mem::forget(l);
        }
    }

    fn ask_nirux(&mut self) {
        if self.nirux_asked {
            return;
        }
        self.nirux_asked = true;
        let (tx, w) = self.wake_tx();
        std::thread::Builder::new()
            .name("nirusid-nirux".into())
            .spawn(move || {
                let _ = tx.send(Msg::Nirux(nirux_music::discover()));
                w.wake();
            })
            .ok();
    }

    // ------------------------------------------------------------ lists

    pub fn toast(&mut self, s: impl Into<String>) {
        let s = s.into();
        trace(&format!("toast|{s}"));
        self.toast = Some((s, Instant::now() + Duration::from_secs(4)));
    }

    fn save_cfg(&mut self) {
        if self.cfg_writable {
            if let Err(e) = self.cfg.save() {
                self.toast(look::could_not("save the settings", &e.to_string()));
            }
        }
    }

    fn view_items(&self) -> &[Item] {
        match self.view {
            View::Playlist => &self.playlist,
            View::Favourites => &self.favourites,
            View::History => &self.history,
            View::Saved(_) => &self.saved_items,
            _ => &[],
        }
    }

    pub fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        match self.view {
            View::Library => {
                if let Some(d) = self.lib.dir(&self.dir) {
                    if !self.dir.is_empty() {
                        rows.push(Row::Up);
                    }
                    rows.extend(d.dirs.iter().map(|&i| Row::Dir(i)));
                    let mut files = d.files.clone();
                    self.lib.sort(&mut files, self.sort);
                    rows.extend(files.into_iter().map(Row::Entry));
                } else if !self.dir.is_empty() {
                    self.dir.clear();
                    return self.rebuild_rows();
                }
            }
            View::Search => {
                let t = Instant::now();
                let mut ids = self.lib.search(&self.query);
                self.lib.sort(&mut ids, self.sort);
                trace(&format!(
                    "search|{}|{}|{:.1}ms",
                    self.query,
                    ids.len(),
                    t.elapsed().as_secs_f64() * 1000.0
                ));
                rows.extend(ids.into_iter().map(Row::Entry));
            }
            View::Nirux => {
                if let Some(s) = &self.nirux {
                    rows.extend((0..s.len()).map(Row::Song));
                }
            }
            _ => rows.extend((0..self.view_items().len()).map(Row::Item)),
        }
        self.rows = rows;
        self.sel = self.sel.min(self.rows.len().saturating_sub(1));
        self.keep_visible();
    }

    fn keep_visible(&mut self) {
        let n = self.list_rows.max(1);
        if self.sel < self.scroll {
            self.scroll = self.sel;
        } else if self.sel >= self.scroll + n {
            self.scroll = self.sel + 1 - n;
        }
        let max = self.rows.len().saturating_sub(n);
        self.scroll = self.scroll.min(max);
    }

    pub fn set_view(&mut self, v: View) {
        if self.view == v {
            return;
        }
        self.view = v;
        self.sel = 0;
        self.scroll = 0;
        if let View::Saved(i) = v {
            self.saved_items = self
                .saved
                .get(i)
                .map(|(_, p)| lists::load(p))
                .unwrap_or_default();
        }
        if v == View::Nirux {
            self.ask_nirux();
        }
        trace(&format!("view|{}", v.label()));
        self.rebuild_rows();
    }

    pub fn views(&self) -> Vec<View> {
        let mut v = vec![
            View::Library,
            View::Search,
            View::Playlist,
            View::Favourites,
            View::History,
            View::Nirux,
        ];
        v.extend((0..self.saved.len()).map(View::Saved));
        v
    }

    fn cycle_view(&mut self, d: isize) {
        let vs = self.views();
        let i = vs.iter().position(|v| *v == self.view).unwrap_or(0) as isize;
        let n = vs.len() as isize;
        let next = vs[((i + d) % n + n) as usize % vs.len()];
        self.set_view(next);
    }

    /// The item a row stands for (None for folders).
    pub fn row_item(&self, r: &Row) -> Option<Item> {
        match r {
            Row::Entry(i) => Some(Item::new(self.lib.abs(&self.lib.entries[*i as usize]), 0)),
            Row::Item(i) => self.view_items().get(*i).cloned(),
            Row::Song(i) => self
                .nirux
                .as_ref()
                .and_then(|s| s.get(*i))
                .map(|s| Item::new(s.file.clone(), 0)),
            _ => None,
        }
    }

    fn selected_item(&self) -> Option<Item> {
        self.rows.get(self.sel).and_then(|r| self.row_item(r))
    }

    fn activate_row(&mut self, idx: usize) {
        let Some(r) = self.rows.get(idx).cloned() else {
            return;
        };
        match r {
            Row::Up => self.go_up(),
            Row::Dir(d) => {
                self.dir = self.lib.dirs[d as usize].path.clone();
                self.sel = 0;
                self.scroll = 0;
                self.rebuild_rows();
                trace(&format!("dir|{}", self.dir));
            }
            _ => {
                // The listing becomes the queue.
                let mut q = Vec::new();
                let mut pos = 0;
                for (i, row) in self.rows.iter().enumerate() {
                    if let Some(it) = self.row_item(row) {
                        if i == idx {
                            pos = q.len();
                        }
                        q.push(it);
                    }
                }
                self.queue = q;
                self.queue_pos = pos;
                self.play_queue(true);
            }
        }
    }

    fn go_up(&mut self) {
        if self.view != View::Library || self.dir.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.dir);
        self.dir = old
            .rfind('/')
            .map(|p| old[..p].to_string())
            .unwrap_or_default();
        self.rebuild_rows();
        // Select the folder we came from.
        if let Some(i) = self
            .rows
            .iter()
            .position(|r| matches!(r, Row::Dir(d) if self.lib.dirs[*d as usize].path == old))
        {
            self.sel = i;
            self.keep_visible();
        }
    }

    // ---------------------------------------------------------- playing

    fn song_for(&self, path: &Path) -> Option<Song> {
        self.nirux
            .as_ref()
            .and_then(|s| s.iter().find(|s| s.file == path).cloned())
    }

    fn play_queue(&mut self, flush: bool) {
        let Some(item) = self.queue.get(self.queue_pos).cloned() else {
            return;
        };
        self.play_item(item, flush);
    }

    pub fn play_item(&mut self, item: Item, flush: bool) {
        self.track_counter += 1;
        let track = self.track_counter;
        if item.is_ogg() {
            if self.nirux.is_none() {
                self.ask_nirux();
            }
            let song = self.song_for(&item.path);
            let title = song.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| {
                item.path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            });
            let len = song.as_ref().map(|s| s.seconds * 1000).filter(|&l| l > 0);
            self.player.send(Cmd::Load {
                source: Source::Ogg(item.path.clone()),
                subtune: 1,
                length_ms: len,
                default_ms: 3_600_000,
                paused: false,
                flush,
            });
            trace(&format!("play|ogg|{}", item.path.display()));
            self.now = Some(NowPlaying {
                title,
                author: "NIRUX".into(),
                released: song.as_ref().map(|s| s.about.clone()).unwrap_or_default(),
                header: None,
                hvsc: None,
                lengths: len.into_iter().collect(),
                stil: None,
                folder: None,
                song,
                data: None,
                item: item.clone(),
                track,
            });
        } else {
            let data = match std::fs::read(&item.path) {
                Ok(d) => d,
                Err(e) => {
                    self.toast(look::could_not(
                        &format!("play {}", item.path.display()),
                        &e.to_string(),
                    ));
                    return;
                }
            };
            let header = match Header::parse(&data) {
                Ok(h) => h,
                Err(e) => {
                    self.toast(look::could_not(
                        &format!("play {}", item.path.display()),
                        &e.to_string(),
                    ));
                    return;
                }
            };
            let rel = item
                .path
                .strip_prefix(&self.lib.root)
                .ok()
                .map(|p| p.to_string_lossy().into_owned());
            let hvsc = rel.as_deref().and_then(|r| self.lib.hvsc_path(r));
            let mut lengths = rel
                .as_deref()
                .and_then(|r| self.lib.find(r))
                .map(|e| e.lengths.to_vec())
                .unwrap_or_default();
            if lengths.is_empty() {
                if let Some(sl) = &self.songlengths {
                    lengths = sl.lookup(hvsc.as_deref(), &data).unwrap_or_default();
                }
            }
            let subtune = if item.subtune == 0 {
                header.start_song
            } else {
                item.subtune.min(header.songs)
            };
            let length = lengths
                .get(subtune as usize - 1)
                .copied()
                .filter(|&l| l > 0);
            let data = Arc::new(data);
            self.player.send(Cmd::Load {
                source: Source::Sid(data.clone()),
                subtune,
                length_ms: length,
                default_ms: self.cfg.default_length * 1000,
                paused: false,
                flush,
            });
            trace(&format!("play|sid|{}|{}", item.path.display(), subtune));
            let (stil, folder) = match (&self.stil, &hvsc) {
                (Some(s), Some(p)) => (s.entry(p), s.folder(p)),
                _ => (None, None),
            };
            self.now = Some(NowPlaying {
                title: header.title.clone(),
                author: header.author.clone(),
                released: header.released.clone(),
                header: Some(header),
                hvsc,
                lengths,
                stil,
                folder,
                song: None,
                data: Some(data),
                item: Item::new(item.path.clone(), subtune),
                track,
            });
        }
        lists::push_history(&mut self.history, Item::new(item.path.clone(), 0));
        let _ = lists::save(&lists::history_path(), &self.history);
        if self.view == View::History {
            self.rebuild_rows();
        }
        self.chip_view = 0;
    }

    /// Change subtune of the loaded SID by `d` (wrapping).
    fn subtune(&mut self, d: i32) {
        let Some(np) = &self.now else { return };
        let Some(h) = &np.header else { return };
        let songs = h.songs as i32;
        let cur = lock_status(&self.player).subtune.max(1) as i32;
        let next = ((cur - 1 + d).rem_euclid(songs)) + 1;
        let item = Item::new(np.item.path.clone(), next as u16);
        self.play_item(item, true);
    }

    fn next_index(&mut self, d: isize) -> Option<usize> {
        let n = self.queue.len();
        if n == 0 {
            return None;
        }
        if self.cfg.shuffle && n > 1 && d > 0 {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 7;
            self.rng ^= self.rng << 17;
            let mut i = (self.rng % n as u64) as usize;
            if i == self.queue_pos {
                i = (i + 1) % n;
            }
            return Some(i);
        }
        let next = self.queue_pos as isize + d;
        if next < 0 || next >= n as isize {
            if self.cfg.repeat == Repeat::All {
                return Some(((next % n as isize + n as isize) % n as isize) as usize);
            }
            return None;
        }
        Some(next as usize)
    }

    fn next_tune(&mut self, d: isize, flush: bool) -> bool {
        match self.next_index(d) {
            Some(i) => {
                self.queue_pos = i;
                self.play_queue(flush);
                true
            }
            None => false,
        }
    }

    /// The tune reached its length.
    fn advance(&mut self) {
        let st = lock_status(&self.player);
        if self.cfg.repeat == Repeat::One {
            if let Some(np) = &self.now {
                let item = np.item.clone();
                return self.play_item(item, false);
            }
        }
        if self.cfg.play_all_subtunes {
            if let Some(h) = self.now.as_ref().and_then(|n| n.header.as_ref()) {
                if st.subtune < h.songs {
                    let item =
                        Item::new(self.now.as_ref().unwrap().item.path.clone(), st.subtune + 1);
                    return self.play_item(item, false);
                }
            }
        }
        if !self.next_tune(1, false) {
            self.player.send(Cmd::Stop);
            trace("stopped|end of queue");
        }
    }

    fn toggle(&mut self) {
        let st = lock_status(&self.player);
        if self.now.is_none() || st.state == State::Stopped {
            if let Some(np) = &self.now {
                let it = np.item.clone();
                self.play_item(it, true);
            } else if let Some(i) = self.rows.get(self.sel).and_then(|r| self.row_item(r)) {
                let _ = i;
                let s = self.sel;
                self.activate_row(s);
            }
            return;
        }
        self.player.send(Cmd::Toggle);
    }

    pub fn position_ms(&self) -> u32 {
        let sh = player::lock(&self.player.shared);
        sh.current(self.cfg.av_delay_ms)
            .map(|s| s.ms)
            .unwrap_or(sh.status.ms)
    }

    fn seek_by(&mut self, delta_ms: i64) {
        let st = lock_status(&self.player);
        if self.now.is_none() || st.state == State::Stopped {
            return;
        }
        let pos = self.position_ms() as i64;
        let target = (pos + delta_ms).clamp(0, st.length_ms.saturating_sub(500) as i64);
        self.seek_to(target as u32);
    }

    pub fn seek_to(&mut self, ms: u32) {
        trace(&format!("seek|{ms}"));
        self.player.send(Cmd::Seek(ms));
        if let Some(m) = &self.mpris {
            m.seeked(ms as i64 * 1000);
        }
    }

    fn set_volume(&mut self, v: i32) {
        self.cfg.volume = v.clamp(0, 100) as u8;
        self.player.send(Cmd::Volume(self.cfg.volume));
        self.toast(format!("Volume {}%", self.cfg.volume));
        self.save_cfg();
    }

    fn toggle_mute(&mut self, i: usize) {
        if i >= 9 {
            return;
        }
        self.audible[i] = !self.audible[i];
        self.player.send(Cmd::Mute(i / 3, i % 3, self.audible[i]));
        trace(&format!("mute|{}|{}", i + 1, !self.audible[i]));
        self.toast(format!(
            "Voice {} of chip {} {}",
            i % 3 + 1,
            i / 3 + 1,
            if self.audible[i] { "on" } else { "muted" }
        ));
    }

    fn unmute_all(&mut self) {
        for i in 0..9 {
            if !self.audible[i] {
                self.audible[i] = true;
                self.player.send(Cmd::Mute(i / 3, i % 3, true));
            }
        }
        self.toast("All voices on");
    }

    fn apply_opts(&mut self) {
        self.player.send(Cmd::Opts(load_opts(&self.cfg)));
        self.save_cfg();
    }

    fn toggle_favourite(&mut self) {
        let item = match self.view {
            View::Library
            | View::Search
            | View::Nirux
            | View::Playlist
            | View::History
            | View::Saved(_) => self.selected_item(),
            View::Favourites => self.selected_item(),
        }
        .or_else(|| self.now.as_ref().map(|n| Item::new(n.item.path.clone(), 0)));
        let Some(mut item) = item else { return };
        item.subtune = 0;
        if let Some(i) = self.favourites.iter().position(|f| f.path == item.path) {
            self.favourites.remove(i);
            self.toast("Removed from favourites");
        } else {
            self.favourites.push(item);
            self.toast("Added to favourites");
        }
        let _ = lists::save(&lists::favourites_path(), &self.favourites);
        trace(&format!("favourites|{}", self.favourites.len()));
        if self.view == View::Favourites {
            self.rebuild_rows();
        }
    }

    pub fn is_favourite(&self, p: &Path) -> bool {
        self.favourites.iter().any(|f| f.path == p)
    }

    fn add_to_playlist(&mut self, current: bool) {
        let item = if current {
            self.now.as_ref().map(|n| n.item.clone())
        } else {
            self.selected_item()
        };
        let Some(item) = item else { return };
        self.playlist.push(item);
        let _ = lists::save(&lists::playlist_path(), &self.playlist);
        trace(&format!("playlist|{}", self.playlist.len()));
        self.toast(format!("Added to the playlist ({})", self.playlist.len()));
        if self.view == View::Playlist {
            self.rebuild_rows();
        }
    }

    fn remove_selected(&mut self) {
        let Some(Row::Item(i)) = self.rows.get(self.sel).cloned() else {
            return;
        };
        let (list, path) = match self.view {
            View::Playlist => (&mut self.playlist, lists::playlist_path()),
            View::Favourites => (&mut self.favourites, lists::favourites_path()),
            View::History => (&mut self.history, lists::history_path()),
            View::Saved(s) => (
                &mut self.saved_items,
                self.saved.get(s).map(|x| x.1.clone()).unwrap_or_default(),
            ),
            _ => return,
        };
        if i < list.len() {
            list.remove(i);
            let _ = lists::save(&path, list);
        }
        self.rebuild_rows();
    }

    fn move_selected(&mut self, d: isize) {
        let Some(Row::Item(i)) = self.rows.get(self.sel).cloned() else {
            return;
        };
        let (list, path) = match self.view {
            View::Playlist => (&mut self.playlist, lists::playlist_path()),
            View::Saved(s) => (
                &mut self.saved_items,
                self.saved.get(s).map(|x| x.1.clone()).unwrap_or_default(),
            ),
            _ => return,
        };
        let to = lists::move_item(list, i, d);
        let _ = lists::save(&path, list);
        self.sel = to;
        self.rebuild_rows();
    }

    fn save_playlist_as(&mut self, name: &str) {
        let Some(n) = lists::safe_name(name) else {
            self.toast("Not a usable name");
            return;
        };
        let src = if matches!(self.view, View::Saved(_)) {
            self.saved_items.clone()
        } else {
            self.playlist.clone()
        };
        let p = lists::playlists_dir().join(format!("{n}.m3u"));
        match lists::save(&p, &src) {
            Ok(()) => {
                self.saved = lists::saved();
                self.toast(format!("Saved playlist {n}"));
                trace(&format!("saved|{n}"));
            }
            Err(e) => self.toast(look::could_not("save the playlist", &e.to_string())),
        }
    }

    fn export(&mut self, flac: bool) {
        if self.export.is_some() {
            self.toast("An export is already running");
            return;
        }
        let Some(np) = &self.now else {
            self.toast("Play a tune first");
            return;
        };
        let Some(data) = np.data.clone() else {
            self.toast("Only SID tunes can be exported");
            return;
        };
        if flac && nirusid::export::flac_tool().is_none() {
            self.toast("FLAC export needs flac or ffmpeg");
            return;
        }
        let st = lock_status(&self.player);
        let sub = st.subtune.max(1);
        let length = st.length_ms.max(1000);
        let format = if flac {
            nirusid::export::Format::Flac
        } else {
            nirusid::export::Format::Wav
        };
        let dir = self.cfg.export_path();
        let title = if np.title.is_empty() {
            "tune".to_string()
        } else {
            np.title.clone()
        };
        let out = nirusid::export::out_path(&dir, &title, sub, if flac { "flac" } else { "wav" });
        let job = nirusid::export::Job {
            data: data.to_vec(),
            subtune: sub,
            length_ms: length,
            opts: load_opts(&self.cfg),
            audible: self.audible,
            roms: self.roms.clone(),
            out: out.clone(),
            format,
        };
        let progress = Arc::new(AtomicU32::new(0));
        self.export = Some((
            progress.clone(),
            out.file_name().unwrap().to_string_lossy().into(),
        ));
        let (tx, w) = self.wake_tx();
        trace(&format!("export|{}", out.display()));
        std::thread::Builder::new()
            .name("nirusid-export".into())
            .spawn(move || {
                let r = nirusid::export::run(job, &progress);
                let _ = tx.send(Msg::Exported(r));
                w.wake();
            })
            .ok();
    }

    /// Select the playing tune in the library.
    fn goto_current(&mut self) {
        let Some(np) = &self.now else { return };
        let Ok(rel) = np.item.path.strip_prefix(&self.lib.root) else {
            return;
        };
        let rel = rel.to_string_lossy().into_owned();
        let Some(pos) = self.lib.position(&rel) else {
            return;
        };
        self.view = View::Library;
        self.dir = rel
            .rfind('/')
            .map(|p| rel[..p].to_string())
            .unwrap_or_default();
        self.rebuild_rows();
        if let Some(i) = self.rows.iter().position(|r| *r == Row::Entry(pos as u32)) {
            self.sel = i;
            self.keep_visible();
        }
    }

    // ------------------------------------------------------- settings

    fn setting_change(&mut self, i: usize, d: i32) {
        match i {
            0 => {
                self.overlay = Overlay::Prompt(PromptKind::Library, self.cfg.library.clone());
                return;
            }
            1 => {
                let v = self.cfg.default_length as i32 + d * 10;
                self.cfg.default_length = v.clamp(10, 3600) as u32;
                self.player.send(Cmd::Length(None));
            }
            2 => self.cfg.play_all_subtunes = !self.cfg.play_all_subtunes,
            3 => {
                self.cfg.chip_model = if d < 0 {
                    self.cfg.chip_model.next().next()
                } else {
                    self.cfg.chip_model.next()
                };
                return self.apply_opts();
            }
            4 => {
                self.cfg.clock = if d < 0 {
                    self.cfg.clock.next().next()
                } else {
                    self.cfg.clock.next()
                };
                return self.apply_opts();
            }
            5 => {
                self.cfg.resample = !self.cfg.resample;
                return self.apply_opts();
            }
            6 => {
                let opts = [25, 30, 50, 60];
                let cur = opts.iter().position(|&f| f == self.cfg.fps).unwrap_or(2) as i32;
                self.cfg.fps = opts[(cur + d).rem_euclid(4) as usize];
            }
            7 => {
                self.cfg.font = if self.cfg.petscii() { "ttf" } else { "petscii" }.into();
            }
            8 => {
                self.cfg.palette = if self.cfg.palette == "c64" {
                    "theme"
                } else {
                    "c64"
                }
                .into();
            }
            9 => self.cfg.visuals = !self.cfg.visuals,
            10 => {
                self.overlay = Overlay::Prompt(PromptKind::ExportDir, self.cfg.export_dir.clone());
                return;
            }
            11 => {
                self.start_library(true);
                self.toast("Rescanning the library");
                return;
            }
            _ => {}
        }
        self.save_cfg();
    }

    pub fn setting_value(&self, i: usize) -> String {
        match i {
            0 => self.cfg.library.clone(),
            1 => format!(
                "{}:{:02}",
                self.cfg.default_length / 60,
                self.cfg.default_length % 60
            ),
            2 => yes(self.cfg.play_all_subtunes),
            3 => self.cfg.chip_model.label().into(),
            4 => self.cfg.clock.label().into(),
            5 => yes(self.cfg.resample),
            6 => self.cfg.fps.to_string(),
            7 => yes(self.cfg.petscii()),
            8 => if self.cfg.palette == "c64" {
                "C64"
            } else {
                "NIRUX theme"
            }
            .into(),
            9 => yes(self.cfg.visuals),
            10 => self.cfg.export_dir.clone(),
            11 => format!("{} tunes", self.lib.len()),
            _ => String::new(),
        }
    }

    fn prompt_done(&mut self, kind: PromptKind, text: String) {
        match kind {
            PromptKind::SavePlaylist => self.save_playlist_as(&text),
            PromptKind::Library => {
                let t = text.trim();
                if t.is_empty() {
                    return;
                }
                if !config::expand(t).is_dir() {
                    self.toast(format!("{t} is not a folder"));
                    return;
                }
                self.cfg.library = t.to_string();
                self.save_cfg();
                self.lib = Arc::new(Library::empty(self.cfg.library_dir()));
                self.dir.clear();
                self.songlengths = None;
                self.stil = None;
                self.rebuild_rows();
                self.start_library(false);
                self.toast(format!("Library: {t}"));
                trace(&format!("library|{t}"));
            }
            PromptKind::ExportDir => {
                if !text.trim().is_empty() {
                    self.cfg.export_dir = text.trim().to_string();
                    self.save_cfg();
                }
            }
        }
    }

    // ------------------------------------------------------------ MPRIS

    fn sync_mpris(&mut self) {
        let Some(m) = self.mpris.clone() else { return };
        let st = lock_status(&self.player);
        let mut s = mpris::State {
            status: match st.state {
                State::Playing => "Playing",
                State::Paused => "Paused",
                State::Stopped => "Stopped",
            }
            .into(),
            volume: self.cfg.volume as f64 / 100.0,
            loop_status: match self.cfg.repeat {
                Repeat::Off => "None",
                Repeat::One => "Track",
                Repeat::All => "Playlist",
            }
            .into(),
            shuffle: self.cfg.shuffle,
            ..Default::default()
        };
        if let Some(np) = &self.now {
            let songs = np.header.as_ref().map(|h| h.songs).unwrap_or(1);
            s.title = if np.title.is_empty() {
                np.item
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else if songs > 1 {
                format!("{} ({}/{})", np.title, st.subtune, songs)
            } else {
                np.title.clone()
            };
            s.artist = np.author.clone();
            s.album = np.released.clone();
            s.url = format!("file://{}", np.item.path.display());
            s.track = np.track * 1000 + st.subtune as u64;
            s.length_us = st.length_ms as i64 * 1000;
        }
        s.position_us = self.position_ms() as i64 * 1000;
        if s != self.mpris_state {
            self.mpris_state = s.clone();
            m.update(s);
        }
    }

    fn ctl(&mut self, c: Ctl) -> Redraw {
        trace(&format!("mpris|{c:?}"));
        match c {
            Ctl::PlayPause => self.toggle(),
            Ctl::Play => {
                if lock_status(&self.player).state != State::Playing {
                    self.toggle()
                }
            }
            Ctl::Pause => self.player.send(Cmd::Pause),
            Ctl::Stop => self.player.send(Cmd::Stop),
            Ctl::Next => {
                self.next_tune(1, true);
            }
            Ctl::Previous => {
                self.next_tune(-1, true);
            }
            Ctl::Seek(us) => self.seek_by(us / 1000),
            Ctl::SetPosition(us) => self.seek_to((us / 1000).max(0) as u32),
            Ctl::Volume(v) => self.set_volume((v * 100.0).round() as i32),
            Ctl::Loop(l) => {
                self.cfg.repeat = match l.as_str() {
                    "Track" => Repeat::One,
                    "Playlist" => Repeat::All,
                    _ => Repeat::Off,
                };
                self.save_cfg();
            }
            Ctl::Shuffle(b) => {
                self.cfg.shuffle = b;
                self.save_cfg();
            }
            Ctl::Raise => self.raise = true,
            Ctl::Quit => self.quit = true,
        }
        Redraw::Full
    }

    // ------------------------------------------------------------- keys

    fn key_overlay(&mut self, k: &KeyEv) -> bool {
        match self.overlay.clone() {
            Overlay::None => false,
            Overlay::Prompt(kind, mut text) => {
                match k.sym {
                    0xff1b => self.overlay = Overlay::None,
                    0xff0d | 0xff8d => {
                        self.overlay = Overlay::None;
                        self.prompt_done(kind, text);
                    }
                    0xff08 => {
                        text.pop();
                        self.overlay = Overlay::Prompt(kind, text);
                    }
                    _ => {
                        if let Some(c) = k.ch.filter(|c| !c.is_control()) {
                            if !k.ctrl {
                                text.push(c);
                                self.overlay = Overlay::Prompt(kind, text);
                            }
                        }
                    }
                }
                true
            }
            Overlay::Settings => {
                match k.sym {
                    0xff1b | 0xffbf => self.overlay = Overlay::None,
                    0xff52 => self.settings_sel = self.settings_sel.saturating_sub(1),
                    0xff54 => self.settings_sel = (self.settings_sel + 1).min(SETTINGS.len() - 1),
                    0xff51 => self.setting_change(self.settings_sel, -1),
                    0xff53 | 0xff0d | 0x20 => self.setting_change(self.settings_sel, 1),
                    _ => {}
                }
                true
            }
        }
    }

    fn key_list(&mut self, act: Option<K>) -> bool {
        let n = self.rows.len();
        let page = self.list_rows.max(1);
        match act {
            Some(K::Up) => self.sel = self.sel.saturating_sub(1),
            Some(K::Down) => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            Some(K::PageUp) => self.sel = self.sel.saturating_sub(page),
            Some(K::PageDown) => self.sel = (self.sel + page).min(n.saturating_sub(1)),
            Some(K::Home) => self.sel = 0,
            Some(K::End) => self.sel = n.saturating_sub(1),
            _ => return false,
        }
        self.keep_visible();
        true
    }

    fn key_main(&mut self, k: &KeyEv) -> Redraw {
        // Media keys first: they work in every mode.
        match k.sym {
            0x1008ff14 | 0x1008ff31 => {
                self.toggle();
                return Redraw::Full;
            }
            0x1008ff15 => {
                self.player.send(Cmd::Stop);
                return Redraw::Full;
            }
            0x1008ff16 => {
                self.next_tune(-1, true);
                return Redraw::Full;
            }
            0x1008ff17 => {
                self.next_tune(1, true);
                return Redraw::Full;
            }
            _ => {}
        }
        let act = self.keymap.lookup(k);
        if self.typing {
            match k.sym {
                0xff1b => {
                    self.typing = false;
                    if self.query.is_empty() {
                        self.set_view(View::Library);
                    }
                }
                0xff0d | 0xff8d => {
                    self.typing = false;
                    let s = self.sel;
                    if !self.rows.is_empty() {
                        self.activate_row(s);
                    }
                }
                0xff08 => {
                    self.query.pop();
                    self.sel = 0;
                    self.scroll = 0;
                    self.rebuild_rows();
                }
                0xff52 | 0xff54 | 0xff55 | 0xff56 => {
                    self.key_list(act);
                }
                _ => {
                    if k.ctrl && k.sym == 0x75 {
                        self.query.clear();
                        self.rebuild_rows();
                    } else if let Some(c) = k.ch.filter(|c| !c.is_control() && !k.ctrl) {
                        self.query.push(c);
                        self.sel = 0;
                        self.scroll = 0;
                        self.rebuild_rows();
                    }
                }
            }
            return Redraw::Full;
        }
        if self.key_list(act) {
            return Redraw::Full;
        }
        let Some(act) = act else {
            return Redraw::None;
        };
        match act {
            // Shown by `key` before anything else; here for completeness.
            K::Help => self.help.show(),
            K::Close => {
                if self.view == View::Search {
                    self.set_view(View::Library);
                }
            }
            K::Quit => self.quit = true,
            K::Find => {
                self.set_view(View::Search);
                self.typing = true;
            }
            K::Play => {
                let s = self.sel;
                self.activate_row(s);
            }
            K::Parent => self.go_up(),
            K::NextView => self.cycle_view(1),
            K::PrevView => self.cycle_view(-1),
            K::Settings => self.overlay = Overlay::Settings,
            K::ChipView => {
                self.cfg.visuals = !self.cfg.visuals;
                self.save_cfg();
            }
            K::PixelFont => {
                self.setting_change(7, 1);
            }
            K::Rescan => {
                self.start_library(true);
                self.toast("Rescanning the library");
            }
            K::Seek | K::SeekLong => {
                let ms = if act == K::SeekLong { 30_000 } else { 5_000 };
                self.seek_by(if k.sym == keys::sym::LEFT { -ms } else { ms });
            }
            K::MoveUp => self.move_selected(-1),
            K::MoveDown => self.move_selected(1),
            K::Remove => self.remove_selected(),
            K::SavePlaylist => {
                self.overlay = Overlay::Prompt(PromptKind::SavePlaylist, String::new())
            }
            K::PlayPause => self.toggle(),
            K::Restart => {
                if lock_status(&self.player).state == State::Playing {
                    // Winamp's X restarts the tune.
                    self.seek_to(0);
                } else {
                    self.toggle();
                }
            }
            K::Pause => self.player.send(Cmd::Pause),
            K::Stop => {
                self.player.send(Cmd::Stop);
                trace("stop");
            }
            K::NextTune => {
                self.next_tune(1, true);
            }
            K::PrevTune => {
                self.next_tune(-1, true);
            }
            K::NextSub => self.subtune(1),
            K::PrevSub => self.subtune(-1),
            K::Volume => {
                let d = if k.ch == Some('-') { -5 } else { 5 };
                self.set_volume(self.cfg.volume as i32 + d);
            }
            K::Mute => {
                if let Some(d) = k.ch.and_then(|c| c.to_digit(10)).filter(|d| *d >= 1) {
                    self.toggle_mute(d as usize - 1);
                }
            }
            K::AllVoices => self.unmute_all(),
            K::Model => {
                self.cfg.chip_model = self.cfg.chip_model.next();
                self.toast(format!("Chip model: {}", self.cfg.chip_model.label()));
                trace(&format!("model|{}", self.cfg.chip_model.label()));
                self.apply_opts();
            }
            K::Clock => {
                self.cfg.clock = self.cfg.clock.next();
                self.toast(format!("Clock: {}", self.cfg.clock.label()));
                self.apply_opts();
            }
            K::Repeat => {
                self.cfg.repeat = self.cfg.repeat.next();
                self.toast(format!("Repeat {}", self.cfg.repeat.label()));
                self.save_cfg();
            }
            K::Shuffle => {
                self.cfg.shuffle = !self.cfg.shuffle;
                self.toast(if self.cfg.shuffle {
                    "Shuffle on"
                } else {
                    "Shuffle off"
                });
                self.save_cfg();
            }
            K::Favourite => self.toggle_favourite(),
            K::Add => self.add_to_playlist(false),
            K::AddPlaying => self.add_to_playlist(true),
            K::Sort => {
                self.sort = self.sort.next();
                self.toast(format!("Sorted by {}", self.sort.label()));
                self.rebuild_rows();
            }
            K::Export => self.export(k.ch == Some('E')),
            K::Goto => self.goto_current(),
            K::NextChip => {
                let chips = lock_status(&self.player).chips.max(1);
                self.chip_view = (self.chip_view + 1) % chips;
            }
            K::Up | K::Down | K::PageUp | K::PageDown | K::Home | K::End => {}
        }
        Redraw::Full
    }

    fn click_hit(&mut self, h: Hit, x: i32, double: bool) -> Redraw {
        match h {
            Hit::Row(i) => {
                if double {
                    self.activate_row(i);
                } else {
                    self.sel = i;
                }
            }
            Hit::View(v) => {
                self.set_view(v);
                if v == View::Search {
                    self.typing = true;
                }
            }
            Hit::Prev => {
                self.next_tune(-1, true);
            }
            Hit::Next => {
                self.next_tune(1, true);
            }
            Hit::Play => self.toggle(),
            Hit::Stop => self.player.send(Cmd::Stop),
            Hit::SubPrev => self.subtune(-1),
            Hit::SubNext => self.subtune(1),
            Hit::Seek => {
                self.seek_drag = true;
                self.seek_at(x);
            }
            Hit::Voice(i) => self.toggle_mute(i),
            Hit::Chip(c) => self.chip_view = c,
            Hit::Repeat => {
                self.cfg.repeat = self.cfg.repeat.next();
                self.save_cfg();
            }
            Hit::Shuffle => {
                self.cfg.shuffle = !self.cfg.shuffle;
                self.save_cfg();
            }
            Hit::Model => {
                self.cfg.chip_model = self.cfg.chip_model.next();
                self.apply_opts();
            }
            Hit::Clock => {
                self.cfg.clock = self.cfg.clock.next();
                self.apply_opts();
            }
            Hit::Volume => {}
            Hit::Help => self.help.show(),
            Hit::Setting(i) => {
                self.settings_sel = i;
                self.setting_change(i, 1);
            }
            Hit::Overlay => {}
        }
        Redraw::Full
    }

    fn seek_at(&mut self, x: i32) {
        let r = self.seek_rect;
        if r.w <= 0 {
            return;
        }
        let len = lock_status(&self.player).length_ms;
        let f = ((x - r.x) as f32 / r.w as f32).clamp(0.0, 1.0);
        self.seek_to((f * len as f32) as u32);
    }

    fn hit_at(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, h)| h.clone())
    }

    /// Animation is needed: playing, visible, something moving.
    fn animating(&self) -> bool {
        let st = lock_status(&self.player);
        self.visible && (st.state == State::Playing || st.seeking.is_some())
    }
}

fn yes(b: bool) -> String {
    if b { "on" } else { "off" }.into()
}

pub fn lock_status(p: &Player) -> player::Status {
    player::lock(&p.shared).status.clone()
}

impl App for SidApp {
    fn prepare(&mut self, _text: &mut Text, _theme: &Theme) {
        self.frames_drawn += 1;
        self.full_pass = false;
        self.snapshot();
        let title = match &self.now {
            Some(np) if !np.title.is_empty() => format!("{} - NIRUSID", np.title),
            _ => "NIRUSID".into(),
        };
        if title != self.title_text {
            self.title_text = title;
        }
    }

    fn full_redraw(&mut self) {
        self.full_pass = true;
        self.hits.clear();
    }

    fn dirty(&mut self, out: &mut Vec<Rect>) {
        self.anim_rects(out);
    }

    fn paint(&mut self, f: &mut Frame) {
        self.render(f);
        // The help overlay goes over everything, in full redraws only (the
        // animated parts stand still while it is open).
        if self.full_pass {
            let area = Rect::new(0, 0, self.win.0, self.win.1);
            self.help.paint(f, area, "NIRUSID keys", &self.keymap);
        }
    }

    fn resize(&mut self, w: i32, h: i32) {
        self.win = (w, h);
    }

    fn release(&mut self, _x: i32, _y: i32, button: u8) -> Redraw {
        if button == 1 {
            self.button1 = false;
        }
        self.seek_drag = false;
        Redraw::None
    }

    fn key(&mut self, k: &KeyEv) -> Redraw {
        // The help overlay holds every key while it is open.
        if self.help.key(k) {
            return Redraw::Full;
        }
        // `?` types where text is typed (the search, a name); F1 always
        // shows the keys. Ctrl+Q and Ctrl+W quit from anywhere.
        let act = self.keymap.lookup(k);
        let typing = self.typing || matches!(self.overlay, Overlay::Prompt(..));
        if act == Some(K::Help) && (k.ch != Some('?') || !typing) {
            self.help.show();
            trace("help|open");
            return Redraw::Full;
        }
        if act == Some(K::Quit) && k.ctrl {
            self.quit = true;
            return Redraw::Full;
        }
        if self.key_overlay(k) {
            return Redraw::Full;
        }
        if k.sym == 0xff1b && self.view != View::Search && !self.typing {
            return Redraw::None;
        }
        self.key_main(k)
    }

    fn mouse(&mut self, m: Mouse) -> Redraw {
        match m {
            Mouse::Press { x, y, button } => {
                if self.help.mouse(m) {
                    return Redraw::Full;
                }
                if button == 1 {
                    self.button1 = true;
                }
                if self.overlay != Overlay::None {
                    match self.hit_at(x, y) {
                        Some(Hit::Setting(i)) => return self.click_hit(Hit::Setting(i), x, false),
                        Some(Hit::Overlay) => return Redraw::None,
                        _ => {
                            self.overlay = Overlay::None;
                            return Redraw::Full;
                        }
                    }
                }
                match button {
                    4 | 5 => {
                        let d = if button == 4 { -3isize } else { 3 };
                        let max = self.rows.len().saturating_sub(self.list_rows.max(1));
                        self.scroll = (self.scroll as isize + d).clamp(0, max as isize) as usize;
                        Redraw::Full
                    }
                    1 => {
                        let Some(h) = self.hit_at(x, y) else {
                            return Redraw::None;
                        };
                        let mut double = false;
                        if let Hit::Row(i) = h {
                            let now = Instant::now();
                            double = self.last_click.is_some_and(|(t, j)| {
                                j == i && now.duration_since(t) < Duration::from_millis(400)
                            });
                            self.last_click = Some((now, i));
                        }
                        self.click_hit(h, x, double)
                    }
                    3 => {
                        if let Some(Hit::Row(i)) = self.hit_at(x, y) {
                            self.sel = i;
                            self.add_to_playlist(false);
                            return Redraw::Full;
                        }
                        Redraw::None
                    }
                    _ => Redraw::None,
                }
            }
            Mouse::Motion { x, y } => {
                if self.button1 && self.seek_drag {
                    self.seek_at(x);
                    return Redraw::Partial;
                }
                let h = self.hit_at(x, y);
                if h != self.hover {
                    self.hover = h;
                    return Redraw::Full;
                }
                Redraw::None
            }
            Mouse::Leave => {
                if self.hover.take().is_some() {
                    return Redraw::Full;
                }
                Redraw::None
            }
        }
    }

    fn pointer(&self) -> Pointer {
        match &self.hover {
            Some(Hit::Row(_)) | None | Some(Hit::Overlay) => Pointer::Arrow,
            Some(_) => Pointer::Hand,
        }
    }

    fn poll(&mut self) -> Redraw {
        let mut r = Redraw::None;
        while let Ok(m) = self.rx.try_recv() {
            r = r.max(match m {
                Msg::Library(lib, done) => {
                    let n = lib.len();
                    self.lib = lib;
                    self.lib_state = if done {
                        LibState::Ready
                    } else {
                        LibState::Scanning
                    };
                    trace(&format!(
                        "library|{}|{}",
                        n,
                        if done { "ready" } else { "cached" }
                    ));
                    let sel = self.sel;
                    self.rebuild_rows();
                    self.sel = sel.min(self.rows.len().saturating_sub(1));
                    if done {
                        // The previous index was just dropped.
                        unsafe { libc::malloc_trim(0) };
                    }
                    Redraw::Full
                }
                Msg::Progress => {
                    if self.lib_state == LibState::Loading {
                        self.lib_state = LibState::Scanning;
                    }
                    Redraw::Full
                }
                Msg::Songlengths(sl) => {
                    trace(&format!("songlengths|{}", sl.len()));
                    // A tune opened before the table was there.
                    if let Some(np) = &mut self.now {
                        if np.lengths.is_empty() {
                            if let Some(d) = &np.data {
                                np.lengths = sl.lookup(np.hvsc.as_deref(), d).unwrap_or_default();
                                let sub = np.item.subtune.max(1) as usize;
                                if let Some(&l) = np.lengths.get(sub - 1) {
                                    if l > 0 {
                                        self.player.send(Cmd::Length(Some(l)));
                                    }
                                }
                            }
                        }
                    }
                    self.songlengths = Some(sl);
                    Redraw::Full
                }
                Msg::Stil(s) => {
                    trace(&format!(
                        "stil|{}",
                        s.as_ref().map(|s| s.len()).unwrap_or(0)
                    ));
                    if let (Some(st), Some(np)) = (&s, &mut self.now) {
                        if let Some(p) = &np.hvsc {
                            np.stil = st.entry(p);
                            np.folder = st.folder(p);
                        }
                    }
                    self.stil = s;
                    Redraw::Full
                }
                Msg::Nirux(songs) => {
                    trace(&format!("nirux|{}", songs.len()));
                    if let Some(np) = &mut self.now {
                        if np.item.is_ogg() && np.song.is_none() {
                            if let Some(s) = songs.iter().find(|s| s.file == np.item.path) {
                                np.title = s.title.clone();
                                np.released = s.about.clone();
                                np.song = Some(s.clone());
                            }
                        }
                    }
                    self.nirux = Some(songs);
                    if self.view == View::Nirux {
                        self.rebuild_rows();
                    }
                    Redraw::Full
                }
                Msg::Instance(lines) => {
                    trace(&format!("instance|{}", lines.join(" ")));
                    let mut files = Vec::new();
                    for l in &lines {
                        if let Some(p) = l.strip_prefix("open\t") {
                            files.push(PathBuf::from(p));
                        }
                    }
                    if !files.is_empty() {
                        self.queue = files.into_iter().map(|p| Item::new(p, 0)).collect();
                        self.queue_pos = 0;
                        self.play_queue(true);
                    }
                    self.raise = true;
                    Redraw::Full
                }
                Msg::Ctl(c) => self.ctl(c),
                Msg::Mpris(res) => {
                    match res {
                        Ok(m) => {
                            trace(&format!("mpris|ready|{}", m.name));
                            self.mpris = Some(m);
                            self.mpris_state = mpris::State::default();
                        }
                        Err(e) => trace(&format!("mpris|unavailable|{e}")),
                    }
                    Redraw::None
                }
                Msg::Exported(res) => {
                    self.export = None;
                    match res {
                        Ok(p) => {
                            trace(&format!("exported|{}", p.display()));
                            self.toast(format!("Exported {}", config::tilde(&p)))
                        }
                        Err(e) => self.toast(look::could_not("export the tune", &e)),
                    }
                    Redraw::Full
                }
                Msg::Player => {
                    let st = lock_status(&self.player);
                    if let Some(e) = &st.error {
                        if st.gen != self.gen || st.state == State::Stopped {
                            let e = e.clone();
                            self.toast(e);
                        }
                    }
                    let mut red = Redraw::Full;
                    if st.gen != self.gen {
                        self.gen = st.gen;
                        trace(&format!(
                            "loaded|{}|{}|{}",
                            st.subtune, st.length_ms, st.chips
                        ));
                    }
                    if let Some(g) = st.ended {
                        if g == self.gen {
                            // Mark handled so it fires once.
                            player::lock(&self.player.shared).status.ended = None;
                            trace("ended");
                            self.advance();
                        }
                    }
                    if st.state == State::Playing {
                        self.last_anim = Instant::now();
                        red = Redraw::Full;
                    }
                    red
                }
            });
        }
        self.sync_mpris();
        r
    }

    fn next_tick(&self) -> Option<Instant> {
        let mut t: Option<Instant> = None;
        let mut at = |i: Instant| t = Some(t.map_or(i, |x| x.min(i)));
        if let Some((_, until)) = &self.toast {
            at(*until);
        }
        if self.export.is_some() {
            at(self.last_anim + Duration::from_millis(250));
        }
        if self.lib_state == LibState::Scanning {
            at(self.last_anim + Duration::from_millis(500));
        }
        if self.animating() {
            let fps = if self.cfg.visuals {
                self.cfg.fps.max(10)
            } else {
                4
            };
            at(self.last_anim + Duration::from_micros(1_000_000 / fps as u64));
        }
        t
    }

    fn tick(&mut self) -> Redraw {
        let now = Instant::now();
        let mut r = Redraw::None;
        if self.toast.as_ref().is_some_and(|(_, t)| now >= *t) {
            self.toast = None;
            r = Redraw::Full;
        }
        if self.animating() || self.export.is_some() || self.lib_state == LibState::Scanning {
            self.last_anim = now;
            r = r.max(Redraw::Partial);
            if self.export.is_some() || self.lib_state == LibState::Scanning {
                r = Redraw::Full;
            }
            let sec = self.position_ms() / 1000;
            if sec != self.last_second {
                self.last_second = sec;
                if let Some(m) = &self.mpris {
                    m.position(sec as i64 * 1_000_000);
                }
            }
        }
        r
    }

    fn visible(&mut self, v: bool) {
        trace(&format!("visible|{v}"));
        self.visible = v;
        self.last_anim = Instant::now();
    }

    fn title(&self) -> &str {
        &self.title_text
    }

    fn wants_quit(&self) -> bool {
        self.quit
    }

    fn take_raise(&mut self) -> bool {
        std::mem::take(&mut self.raise)
    }

    fn quit(&mut self) {
        self.player.send(Cmd::Quit);
        let _ = std::fs::remove_file(nirusid::instance::socket_path());
        trace("quit");
    }
}

/// `nirusid --info FILE`: the header, length and STIL entry as text.
pub fn info_text(path: &Path, cfg: &Config) -> Result<String, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let h = Header::parse(&data)?;
    let root = cfg.library_dir();
    let rel = path.canonicalize().ok().and_then(|p| {
        root.canonicalize().ok().and_then(|r| {
            p.strip_prefix(r)
                .ok()
                .map(|x| x.to_string_lossy().into_owned())
        })
    });
    let lib = Library::empty(root.clone());
    let hvsc = rel.as_deref().and_then(|r| lib.hvsc_path(r));
    let lengths = index::songlengths_file(&root)
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| Songlengths::parse(&String::from_utf8_lossy(&b)))
        .and_then(|sl| sl.lookup(hvsc.as_deref(), &data));
    let mut o = String::new();
    let line = |o: &mut String, k: &str, v: String| o.push_str(&format!("{k:<10} {v}\n"));
    line(&mut o, "title", h.title.clone());
    line(&mut o, "author", h.author.clone());
    line(&mut o, "released", h.released.clone());
    line(&mut o, "format", h.format());
    line(
        &mut o,
        "chips",
        h.chip_bases
            .iter()
            .zip(&h.models)
            .map(|(b, m)| format!("{} at ${b:04X}", m.label()))
            .collect::<Vec<_>>()
            .join(", "),
    );
    line(&mut o, "clock", h.clock.label().into());
    line(&mut o, "flags", h.flag_words().join(", "));
    line(
        &mut o,
        "addresses",
        format!(
            "load ${:04X} init ${:04X} play ${:04X}",
            h.load, h.init, h.play
        ),
    );
    line(
        &mut o,
        "songs",
        format!("{} (start {})", h.songs, h.start_song),
    );
    if let Some(l) = &lengths {
        line(
            &mut o,
            "lengths",
            l.iter()
                .map(|&ms| nirusid::songlengths::format_ms(ms))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    line(
        &mut o,
        "md5",
        nirusid::sidfile::hex(&nirusid::sidfile::md5_new(&data)),
    );
    line(
        &mut o,
        "md5 (old)",
        nirusid::sidfile::md5_old(&data)
            .map(|d| nirusid::sidfile::hex(&d))
            .unwrap_or_default(),
    );
    if let Some(p) = &hvsc {
        line(&mut o, "hvsc", p.clone());
        if let Some(s) = index::stil_file(&root).and_then(|f| Stil::open(f).ok()) {
            if let Some(e) = s.entry(p) {
                for f in &e.global {
                    line(&mut o, &f.key.to_lowercase(), f.value.clone());
                }
                for (n, fs) in &e.subtunes {
                    for f in fs {
                        line(
                            &mut o,
                            &format!("#{n} {}", f.key.to_lowercase()),
                            f.value.clone(),
                        );
                    }
                }
            }
        }
    }
    Ok(o)
}
