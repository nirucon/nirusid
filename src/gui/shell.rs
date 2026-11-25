//! The event loop: one X window and the canvas, live theme reload, and no
//! work while idle. It sleeps in poll() on the X connection, an eventfd
//! that background threads write to, and inotify on the NIRUWM
//! configuration. A timer runs only when the program asks for one (the
//! animation while music plays in a visible window).
use super::canvas::{Canvas, Rect};
use super::text::Text;
use super::theme::{self, Theme};
use super::x::{Pointer, Res, X};
use std::os::fd::AsRawFd;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, KeyButMask, Visibility};
use x11rb::protocol::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redraw {
    None,
    /// Only the animated parts.
    Anim,
    Full,
}

impl Redraw {
    pub fn max(self, o: Redraw) -> Redraw {
        use Redraw::*;
        match (self, o) {
            (Full, _) | (_, Full) => Full,
            (Anim, _) | (_, Anim) => Anim,
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct KeyEv {
    pub sym: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The character the key types, if any.
    pub ch: Option<char>,
}

#[derive(Clone, Copy, Debug)]
pub enum Mouse {
    Press { x: i32, y: i32, button: u8 },
    Release { x: i32, y: i32, button: u8 },
    Motion { x: i32, y: i32, dragging: bool },
    Leave,
}

pub struct Frame<'a> {
    pub cv: &'a mut Canvas,
    pub text: &'a mut Text,
    pub theme: &'a Theme,
}

pub trait App {
    /// Draw everything (`full`) or only the animated parts; returns the
    /// rectangles that changed (ignored for a full frame).
    fn draw(&mut self, f: &mut Frame, full: bool) -> Vec<Rect>;
    fn key(&mut self, k: &KeyEv) -> Redraw;
    fn mouse(&mut self, m: Mouse) -> Redraw;
    /// Background work signalled the waker.
    fn poll(&mut self) -> Redraw;
    /// When `tick` should run next (None: never).
    fn next_tick(&self) -> Option<Instant>;
    fn tick(&mut self) -> Redraw;
    /// The window became visible or hidden (unmapped, minimised, another
    /// workspace, fully covered).
    fn visible(&mut self, v: bool);
    fn title(&self) -> String;
    fn pointer(&self) -> Pointer {
        Pointer::Arrow
    }
    fn wants_quit(&self) -> bool;
    /// True once to ask the window manager to raise the window.
    fn take_raise(&mut self) -> bool {
        false
    }
    fn quit(&mut self) {}
}

/// Wakes the event loop from another thread.
#[derive(Clone, Copy, Debug)]
pub struct Waker(i32);

impl Waker {
    pub fn wake(&self) {
        let one: u64 = 1;
        unsafe { libc::write(self.0, &one as *const u64 as *const libc::c_void, 8) };
    }
}

static WAKE_FD: OnceLock<i32> = OnceLock::new();

pub fn waker() -> Waker {
    Waker(
        *WAKE_FD
            .get_or_init(|| unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) }),
    )
}

/// Window icons in several sizes: (width, height, ARGB pixels).
pub type Icons = Vec<(u32, u32, Vec<u32>)>;

pub struct Opts {
    pub title: &'static str,
    pub class: &'static str,
    pub size: (u16, u16),
    pub min: (i32, i32),
    pub timing_env: &'static str,
    pub icon: fn(&theme::Palette) -> Icons,
}

fn watch(ino: i32) {
    use std::os::unix::ffi::OsStrExt;
    for dir in theme::watch_dirs() {
        if let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) {
            unsafe {
                libc::inotify_add_watch(
                    ino,
                    c.as_ptr(),
                    libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE,
                )
            };
        }
    }
}

fn drain(fd: i32) {
    let mut buf = [0u8; 4096];
    while unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) } > 0 {}
}

/// The character a keysym types: Latin-1 directly, Unicode keysyms
/// (0x01000000 + code point), and nothing for function keys.
pub fn keysym_char(ks: u32) -> Option<char> {
    match ks {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(ks),
        0x0100_0000..=0x0110_ffff => char::from_u32(ks - 0x0100_0000),
        _ => None,
    }
}

pub fn trace_on() -> bool {
    static T: OnceLock<bool> = OnceLock::new();
    *T.get_or_init(|| std::env::var_os("NIRUSID_TRACE").is_some())
}

pub fn run(app: &mut dyn App, o: Opts, started: Instant) -> Res<()> {
    let mut x = X::open(o.size.0, o.size.1, o.min, o.title, o.class)?;
    let mut theme: Theme = theme::load(x.root_theme().as_deref());
    let mut text = Text::new(theme.font_path.as_deref())?;
    let _ = x.set_icon(&(o.icon)(&theme.palette));
    x.map()?;
    let wake = waker().0;
    let ino = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if ino >= 0 {
        watch(ino);
    }
    let theme_atom: Atom = x.atoms.niruwm_theme;
    let xfd = x.c.stream().as_raw_fd();
    let mut cv = Canvas::new(o.size.0 as i32, o.size.1 as i32);
    let mut redraw = Redraw::Full;
    let mut shown = false;
    let mut reload: Option<Instant> = None;
    let mut mapped = false;
    let mut obscured = false;
    let mut was_visible = false;
    let mut button_down = false;
    let mut title = String::new();
    let mut frames = 0u32;
    let mut fps_at = Instant::now();
    loop {
        while let Some(ev) = x.c.poll_for_event()? {
            match ev {
                Event::Expose(e) if e.count == 0 => redraw = Redraw::Full,
                Event::ConfigureNotify(e) if e.window == x.win => {
                    let (w, h) = (e.width as i32, e.height as i32);
                    if w != cv.w || h != cv.h {
                        cv.resize(w, h);
                        redraw = Redraw::Full;
                    }
                }
                Event::MapNotify(_) => {
                    mapped = true;
                    redraw = Redraw::Full;
                }
                Event::UnmapNotify(_) => mapped = false,
                Event::VisibilityNotify(e) => {
                    obscured = e.state == Visibility::FULLY_OBSCURED;
                    if !obscured {
                        redraw = redraw.max(Redraw::Full);
                    }
                }
                Event::KeyPress(e) => {
                    let ks = x.keysym(e.detail, e.state);
                    if (0xffe1..=0xffee).contains(&ks) || ks == 0xfe03 {
                        continue;
                    }
                    let k = KeyEv {
                        sym: ks,
                        ctrl: e.state.contains(KeyButMask::CONTROL),
                        shift: e.state.contains(KeyButMask::SHIFT),
                        alt: e.state.contains(KeyButMask::MOD1),
                        ch: keysym_char(ks),
                    };
                    redraw = redraw.max(app.key(&k));
                }
                Event::ButtonPress(e) => {
                    button_down = e.detail == 1;
                    redraw = redraw.max(app.mouse(Mouse::Press {
                        x: e.event_x as i32,
                        y: e.event_y as i32,
                        button: e.detail,
                    }));
                }
                Event::ButtonRelease(e) => {
                    if e.detail == 1 {
                        button_down = false;
                    }
                    redraw = redraw.max(app.mouse(Mouse::Release {
                        x: e.event_x as i32,
                        y: e.event_y as i32,
                        button: e.detail,
                    }));
                }
                Event::MotionNotify(e) => {
                    redraw = redraw.max(app.mouse(Mouse::Motion {
                        x: e.event_x as i32,
                        y: e.event_y as i32,
                        dragging: button_down,
                    }));
                    x.set_pointer(app.pointer());
                }
                Event::LeaveNotify(_) => redraw = redraw.max(app.mouse(Mouse::Leave)),
                Event::ClientMessage(e) => {
                    if e.format == 32 && e.data.as_data32()[0] == x.atoms.wm_delete {
                        app.quit();
                        return Ok(());
                    }
                }
                Event::PropertyNotify(e) if e.window == x.root && e.atom == theme_atom => {
                    reload = Some(Instant::now());
                }
                _ => {}
            }
        }
        let visible = mapped && !obscured;
        if visible != was_visible {
            was_visible = visible;
            app.visible(visible);
            if visible {
                redraw = Redraw::Full;
            }
        }
        if app.wants_quit() {
            app.quit();
            return Ok(());
        }
        if app.take_raise() {
            let _ = x.activate();
        }
        let now = Instant::now();
        if reload.is_some_and(|t| now >= t) {
            reload = None;
            let new = theme::load(x.root_theme().as_deref());
            if new != theme {
                if new.font_path != theme.font_path {
                    if let Ok(t) = Text::new(new.font_path.as_deref()) {
                        text = t;
                    }
                }
                theme = new;
                let _ = x.set_icon(&(o.icon)(&theme.palette));
                if trace_on() {
                    eprintln!(
                        "trace|theme|{}|{:06x}",
                        theme.name, theme.palette.background
                    );
                }
                redraw = Redraw::Full;
            }
        }
        if app.next_tick().is_some_and(|t| now >= t) {
            redraw = redraw.max(app.tick());
        }
        if redraw != Redraw::None && (visible || !shown) {
            let full = redraw == Redraw::Full || !shown;
            redraw = Redraw::None;
            let rects = {
                let mut f = Frame {
                    cv: &mut cv,
                    text: &mut text,
                    theme: &theme,
                };
                app.draw(&mut f, full)
            };
            if full {
                x.present(&cv)?;
            } else if !rects.is_empty() {
                x.present_rects(&cv, &rects)?;
            }
            frames += 1;
            let t = app.title();
            if t != title {
                let _ = x.set_title(&t);
                title = t;
            }
            if !shown {
                shown = true;
                if std::env::var_os(o.timing_env).is_some() {
                    eprintln!(
                        "{}: first frame after {:.1} ms",
                        o.class,
                        started.elapsed().as_secs_f64() * 1000.0
                    );
                }
            }
            // Replies to the present may have queued events: read them
            // before sleeping.
            continue;
        } else if !visible {
            redraw = Redraw::None;
        }
        if trace_on() && fps_at.elapsed() >= Duration::from_secs(1) {
            eprintln!("trace|fps|{frames}");
            frames = 0;
            fps_at = Instant::now();
        }
        x.c.flush()?;
        let mut timeout: i32 = -1;
        let mut at = |t: Instant| {
            let ms = t.saturating_duration_since(Instant::now()).as_millis() as i32;
            timeout = if timeout < 0 { ms } else { timeout.min(ms) };
        };
        if let Some(t) = reload {
            at(t);
        }
        if let Some(t) = app.next_tick() {
            at(t.max(Instant::now()));
        }
        if trace_on() && timeout < 0 {
            // Keep the fps trace line coming once a second while idle.
            timeout = 1000;
        }
        let mut fds = [
            libc::pollfd {
                fd: xfd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: ino,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let n = if ino >= 0 { 3 } else { 2 };
        unsafe { libc::poll(fds.as_mut_ptr(), n, timeout) };
        if fds[1].revents & libc::POLLIN != 0 {
            drain(wake);
            redraw = redraw.max(app.poll());
        }
        if n == 3 && fds[2].revents & libc::POLLIN != 0 {
            drain(ino);
            // A theme directory created after start is watched from now on.
            watch(ino);
            reload = Some(Instant::now() + Duration::from_millis(150));
        }
    }
}
