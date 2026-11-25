//! MPRIS2 on the session bus, so NIRUBAR's media module (and anything else
//! that uses `playerctl`, like NIRUWM's media keys) shows and controls
//! NIRUSID. Bus name `org.mpris.MediaPlayer2.nirusid` (with `.instanceN`
//! appended when another NIRUSID holds it), object `/org/mpris/MediaPlayer2`.
//!
//! Method calls arrive on zbus's thread and are handed to the window as
//! `Ctl` values through a channel plus a wake-up; properties are answered
//! from a snapshot the window keeps current. No session bus: `start`
//! returns an error and nothing else changes.
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Clone, Debug, PartialEq)]
pub enum Ctl {
    PlayPause,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    /// Relative, in microseconds.
    Seek(i64),
    /// Absolute, in microseconds.
    SetPosition(i64),
    Volume(f64),
    Loop(String),
    Shuffle(bool),
    Raise,
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// "Playing", "Paused" or "Stopped".
    pub status: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub url: String,
    pub track: u64,
    pub length_us: i64,
    pub position_us: i64,
    pub volume: f64,
    /// "None", "Track" or "Playlist".
    pub loop_status: String,
    pub shuffle: bool,
}

struct Shared {
    tx: Sender<Ctl>,
    wake: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
}

impl Shared {
    fn send(&self, c: Ctl) {
        let _ = self.tx.send(c);
        (self.wake)();
    }
    fn st(&self) -> State {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

fn ov<'a>(v: impl Into<Value<'a>>) -> OwnedValue {
    v.into()
        .try_to_owned()
        .unwrap_or_else(|_| OwnedValue::from(0u8))
}

pub fn metadata(st: &State) -> HashMap<String, OwnedValue> {
    let mut m = HashMap::new();
    if st.title.is_empty() && st.url.is_empty() {
        return m;
    }
    let path = format!("/se/nirucon/nirusid/track/{}", st.track);
    if let Ok(p) = ObjectPath::try_from(path) {
        m.insert("mpris:trackid".into(), ov(p));
    }
    m.insert("xesam:title".into(), ov(st.title.clone()));
    m.insert("xesam:artist".into(), ov(vec![st.artist.clone()]));
    m.insert("xesam:album".into(), ov(st.album.clone()));
    if st.length_us > 0 {
        m.insert("mpris:length".into(), ov(st.length_us));
    }
    if !st.url.is_empty() {
        m.insert("xesam:url".into(), ov(st.url.clone()));
    }
    m
}

struct Root(Arc<Shared>);

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        self.0.send(Ctl::Raise);
    }
    fn quit(&self) {
        self.0.send(Ctl::Quit);
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> String {
        "NIRUSID".into()
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        "nirusid".into()
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".into()]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec!["audio/prs.sid".into()]
    }
}

struct Player(Arc<Shared>);

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&self) {
        self.0.send(Ctl::PlayPause);
    }
    fn play(&self) {
        self.0.send(Ctl::Play);
    }
    fn pause(&self) {
        self.0.send(Ctl::Pause);
    }
    fn stop(&self) {
        self.0.send(Ctl::Stop);
    }
    fn next(&self) {
        self.0.send(Ctl::Next);
    }
    fn previous(&self) {
        self.0.send(Ctl::Previous);
    }
    fn seek(&self, offset: i64) {
        self.0.send(Ctl::Seek(offset));
    }
    fn set_position(&self, _track: ObjectPath<'_>, position: i64) {
        self.0.send(Ctl::SetPosition(position));
    }
    fn open_uri(&self, _uri: String) {}

    #[zbus(property)]
    fn playback_status(&self) -> String {
        let s = self.0.st().status;
        if s.is_empty() {
            "Stopped".into()
        } else {
            s
        }
    }
    #[zbus(property)]
    fn loop_status(&self) -> String {
        let s = self.0.st().loop_status;
        if s.is_empty() {
            "None".into()
        } else {
            s
        }
    }
    #[zbus(property)]
    fn set_loop_status(&self, v: String) {
        self.0.send(Ctl::Loop(v));
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.0.st().shuffle
    }
    #[zbus(property)]
    fn set_shuffle(&self, v: bool) {
        self.0.send(Ctl::Shuffle(v));
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        metadata(&self.0.st())
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.0.st().volume
    }
    #[zbus(property)]
    fn set_volume(&self, v: f64) {
        if v.is_finite() {
            self.0.send(Ctl::Volume(v.clamp(0.0, 1.0)));
        }
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.0.st().position_us
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

pub struct Mpris {
    shared: Arc<Shared>,
    conn: zbus::blocking::Connection,
    pub name: String,
}

impl Mpris {
    /// Connect and serve. Call from a worker thread: connecting can take a
    /// few milliseconds.
    pub fn start(tx: Sender<Ctl>, wake: Box<dyn Fn() + Send + Sync>) -> zbus::Result<Mpris> {
        let shared = Arc::new(Shared {
            tx,
            wake,
            state: Mutex::new(State::default()),
        });
        let conn = zbus::blocking::Connection::session()?;
        conn.object_server().at(OBJECT_PATH, Root(shared.clone()))?;
        conn.object_server()
            .at(OBJECT_PATH, Player(shared.clone()))?;
        use zbus::fdo::{RequestNameFlags, RequestNameReply};
        let mut name = "org.mpris.MediaPlayer2.nirusid".to_string();
        for n in 0..8 {
            if n > 0 {
                name = format!(
                    "org.mpris.MediaPlayer2.nirusid.instance{}",
                    std::process::id()
                );
            }
            match conn.request_name_with_flags(name.as_str(), RequestNameFlags::DoNotQueue.into()) {
                Ok(RequestNameReply::PrimaryOwner) | Ok(RequestNameReply::AlreadyOwner) => {
                    return Ok(Mpris { shared, conn, name })
                }
                _ if n == 0 => continue,
                Ok(_) => return Err(zbus::Error::NameTaken),
                Err(e) => return Err(e),
            }
        }
        Err(zbus::Error::NameTaken)
    }

    /// Publish a new state; emits PropertiesChanged for what changed.
    pub fn update(&self, new: State) {
        let old = {
            let mut s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            std::mem::replace(&mut *s, new.clone())
        };
        let mut changed: HashMap<String, OwnedValue> = HashMap::new();
        if old.status != new.status {
            changed.insert("PlaybackStatus".into(), ov(new.status.clone()));
        }
        if old.title != new.title
            || old.track != new.track
            || old.length_us != new.length_us
            || old.artist != new.artist
        {
            changed.insert("Metadata".into(), ov(Value::from(metadata(&new))));
        }
        if old.volume != new.volume {
            changed.insert("Volume".into(), ov(new.volume));
        }
        if old.loop_status != new.loop_status {
            changed.insert("LoopStatus".into(), ov(new.loop_status.clone()));
        }
        if old.shuffle != new.shuffle {
            changed.insert("Shuffle".into(), ov(new.shuffle));
        }
        if changed.is_empty() {
            return;
        }
        let c = self.conn.inner().clone();
        let c2 = c.clone();
        c.executor()
            .spawn(
                async move {
                    let _ = c2
                        .emit_signal(
                            None::<zbus::names::BusName<'_>>,
                            OBJECT_PATH,
                            "org.freedesktop.DBus.Properties",
                            "PropertiesChanged",
                            &(PLAYER, changed, Vec::<String>::new()),
                        )
                        .await;
                },
                "nirusid-mpris",
            )
            .detach();
    }

    /// Position only (no signal; clients ask for it).
    pub fn position(&self, us: i64) {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .position_us = us;
    }

    /// Tell clients that the position jumped.
    pub fn seeked(&self, us: i64) {
        self.position(us);
        let c = self.conn.inner().clone();
        let c2 = c.clone();
        c.executor()
            .spawn(
                async move {
                    let _ = c2
                        .emit_signal(
                            None::<zbus::names::BusName<'_>>,
                            OBJECT_PATH,
                            PLAYER,
                            "Seeked",
                            &(us,),
                        )
                        .await;
                },
                "nirusid-mpris-seeked",
            )
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_for_a_tune() {
        assert!(metadata(&State::default()).is_empty());
        let st = State {
            title: "Tiny".into(),
            artist: "NIRUSID Tests".into(),
            album: "2026 Nirucon".into(),
            url: "file:///m/t.sid".into(),
            track: 7,
            length_us: 180_000_000,
            ..Default::default()
        };
        let m = metadata(&st);
        assert_eq!(m.len(), 6);
        let id: ObjectPath<'_> = m["mpris:trackid"].clone().try_into().unwrap();
        assert_eq!(id.as_str(), "/se/nirucon/nirusid/track/7");
        let len: i64 = m["mpris:length"].clone().try_into().unwrap();
        assert_eq!(len, 180_000_000);
    }
}
