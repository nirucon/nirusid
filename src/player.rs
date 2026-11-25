//! The player thread: one emulated C64 (or an Ogg Vorbis decoder for the
//! NIRUX music), the audio sink, and the register snapshots the window
//! draws from.
//!
//! The thread produces 10 ms blocks and writes them to the sink; the
//! blocking write paces it. Paused or stopped, it sleeps in `recv()` and
//! uses no CPU. After each block it stores a snapshot (registers, the
//! modelled envelopes, the output level) stamped with its position in the
//! stream, so the window can show the block that is being heard now.
use crate::engine::{Engine, LoadOpts, Roms};
use crate::sidfile::{Clock, Header};
use crate::sink::Sink;
use crate::voices::{Envelope, Voice, NTSC_CLOCK, PAL_CLOCK};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const RATE: u32 = 44100;
const BLOCK_MS: u32 = 10;
const SNAPS: usize = 640;
/// The fade at the end of a tune played for the default length.
const FADE_MS: u32 = 1500;

#[derive(Clone, Debug)]
pub enum Source {
    Sid(Arc<Vec<u8>>),
    Ogg(PathBuf),
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Load {
        source: Source,
        subtune: u16,
        /// Known length; None plays `default_ms` with a fade.
        length_ms: Option<u32>,
        default_ms: u32,
        paused: bool,
        /// Drop what is still buffered (a jump); false for auto-advance.
        flush: bool,
    },
    Toggle,
    Play,
    Pause,
    Stop,
    Seek(u32),
    Volume(u8),
    Mute(usize, usize, bool),
    Opts(LoadOpts),
    Length(Option<u32>),
    Audio(String),
    Roms(Arc<Roms>),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Copy, Debug)]
pub struct Snap {
    /// Stream frame where this block starts.
    pub frame: u64,
    pub ms: u32,
    pub chips: u8,
    pub regs: [[u8; 32]; 3],
    pub env: [f32; 9],
    /// RMS of the block, 0..1.
    pub level: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Increases with every load.
    pub gen: u64,
    pub state: State,
    pub subtune: u16,
    pub length_ms: u32,
    pub length_known: bool,
    pub ms: u32,
    pub error: Option<String>,
    /// The generation that reached its end.
    pub ended: Option<u64>,
    pub seeking: Option<u32>,
    pub sink: String,
    pub rate: u32,
    pub chips: usize,
    pub chip_bases: Vec<u16>,
    /// The C64 clock in Hz (for note names), 0 for Ogg.
    pub clock: f64,
    pub ogg: bool,
}

pub struct Shared {
    pub status: Status,
    pub snaps: VecDeque<Snap>,
    written: u64,
    queued: u64,
    measured: Option<Instant>,
}

impl Shared {
    /// The stream frame being heard now, estimated from what was written,
    /// what is still in the pipe and the sink's own delay.
    pub fn played_frame(&self, delay_ms: u32) -> u64 {
        let rate = self.status.rate.max(1) as u64;
        let mut at = self.written.saturating_sub(self.queued);
        if self.status.state == State::Playing {
            if let Some(t) = self.measured {
                at += (t.elapsed().as_secs_f64() * rate as f64) as u64;
            }
        }
        at.min(self.written)
            .saturating_sub(delay_ms as u64 * rate / 1000)
    }

    /// The snapshot for the frame being heard (the oldest if none fits).
    pub fn current(&self, delay_ms: u32) -> Option<&Snap> {
        let f = self.played_frame(delay_ms);
        self.snaps
            .iter()
            .rev()
            .find(|s| s.frame <= f)
            .or_else(|| self.snaps.front())
    }
}

pub struct Player {
    pub tx: Sender<Cmd>,
    pub shared: Arc<Mutex<Shared>>,
}

pub fn lock(m: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

enum Now {
    Sid {
        engine: Engine,
        header: Header,
        data: Arc<Vec<u8>>,
    },
    Ogg {
        reader: Box<lewton::inside_ogg::OggStreamReader<std::io::BufReader<std::fs::File>>>,
        channels: usize,
        pending: VecDeque<i16>,
        frames: u64,
        eof: bool,
    },
}

struct Worker {
    rx: Receiver<Cmd>,
    shared: Arc<Mutex<Shared>>,
    notify: Box<dyn Fn() + Send>,
    now: Option<Now>,
    sink: Option<Sink>,
    sink_skip: usize,
    audio: String,
    state: State,
    volume: u8,
    audible: [bool; 9],
    opts: LoadOpts,
    roms: Arc<Roms>,
    subtune: u16,
    length: u32,
    length_known: bool,
    envs: [Envelope; 9],
    frame: u64,
    rate: u32,
    buf: Vec<i16>,
    /// Wall clock and stream frame where pacing started (see `pace`).
    pace_from: Option<(Instant, u64)>,
}

impl Player {
    /// Start the thread. `notify` wakes the window after a state change.
    pub fn start(
        volume: u8,
        opts: LoadOpts,
        audio: String,
        roms: Arc<Roms>,
        notify: Box<dyn Fn() + Send>,
    ) -> Player {
        let (tx, rx) = std::sync::mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared {
            status: Status {
                rate: RATE,
                ..Default::default()
            },
            snaps: VecDeque::with_capacity(SNAPS),
            written: 0,
            queued: 0,
            measured: None,
        }));
        let mut w = Worker {
            rx,
            shared: shared.clone(),
            notify,
            now: None,
            sink: None,
            sink_skip: 0,
            audio,
            state: State::Stopped,
            volume,
            audible: [true; 9],
            opts: LoadOpts { rate: RATE, ..opts },
            roms,
            subtune: 1,
            length: 0,
            length_known: false,
            envs: [Envelope::default(); 9],
            frame: 0,
            rate: RATE,
            buf: Vec::new(),
            pace_from: None,
        };
        std::thread::Builder::new()
            .name("nirusid-player".into())
            .spawn(move || w.run())
            .expect("player thread");
        Player { tx, shared }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

impl Worker {
    fn run(&mut self) {
        loop {
            let cmd = if self.state == State::Playing && self.now.is_some() {
                match self.rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(_) => return,
                }
            } else {
                // Idle: sleep until a command. After 5 s of pause the sink
                // is closed, so no audio stream is held open.
                let wait = if self.sink.is_some() {
                    Duration::from_secs(5)
                } else {
                    Duration::from_secs(3600)
                };
                match self.rx.recv_timeout(wait) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => {
                        if self.state != State::Playing {
                            self.close_sink();
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            if let Some(c) = cmd {
                if !self.command(c) {
                    return;
                }
                continue;
            }
            self.block();
        }
    }

    fn close_sink(&mut self) {
        self.sink = None;
        let mut s = lock(&self.shared);
        s.queued = 0;
        s.written = self.frame;
        s.measured = None;
    }

    fn publish(&self, f: impl FnOnce(&mut Status)) {
        {
            let mut s = lock(&self.shared);
            f(&mut s.status);
        }
        (self.notify)();
    }

    fn apply_mutes(&mut self) {
        if let Some(Now::Sid { engine, .. }) = &mut self.now {
            for (i, a) in self.audible.iter().enumerate() {
                engine.mute(i / 3, i % 3, *a);
            }
        }
    }

    fn reset_stream(&mut self, flush: bool) {
        if flush {
            self.sink = None;
            self.pace_from = None;
        }
        self.envs = [Envelope::default(); 9];
        let mut s = lock(&self.shared);
        s.snaps.clear();
        if flush {
            s.queued = 0;
            s.written = self.frame;
            s.measured = None;
        }
    }

    /// Returns false to end the thread.
    fn command(&mut self, c: Cmd) -> bool {
        match c {
            Cmd::Quit => return false,
            Cmd::Load {
                source,
                subtune,
                length_ms,
                default_ms,
                paused,
                flush,
            } => self.load(source, subtune, length_ms, default_ms, paused, flush),
            Cmd::Toggle => {
                let next = match self.state {
                    State::Playing => State::Paused,
                    _ if self.now.is_some() => State::Playing,
                    _ => State::Stopped,
                };
                self.set_state(next);
            }
            Cmd::Play if self.now.is_some() => self.set_state(State::Playing),
            Cmd::Play => {}
            Cmd::Pause if self.state == State::Playing => self.set_state(State::Paused),
            Cmd::Pause => {}
            Cmd::Stop => {
                self.now = None;
                self.reset_stream(true);
                self.set_state(State::Stopped);
                self.publish(|s| s.ms = 0);
            }
            Cmd::Seek(ms) => self.seek(ms),
            Cmd::Volume(v) => self.volume = v.min(100),
            Cmd::Mute(chip, voice, audible) => {
                if let Some(slot) = self.audible.get_mut(chip * 3 + voice) {
                    *slot = audible;
                }
                self.apply_mutes();
            }
            Cmd::Opts(o) => {
                let o = LoadOpts { rate: RATE, ..o };
                if o != self.opts {
                    self.opts = o;
                    if matches!(self.now, Some(Now::Sid { .. })) {
                        // Reload with the new chip or clock, at the same place.
                        let ms = lock(&self.shared).status.ms;
                        self.seek_from_start(ms);
                    }
                }
            }
            Cmd::Length(l) => {
                if let Some(l) = l {
                    self.length = l;
                    self.length_known = true;
                }
                let (len, known) = (self.length, self.length_known);
                self.publish(|s| {
                    s.length_ms = len;
                    s.length_known = known;
                });
            }
            Cmd::Audio(a) => {
                self.audio = a;
                self.sink = None;
                self.sink_skip = 0;
            }
            Cmd::Roms(r) => self.roms = r,
        }
        true
    }

    fn set_state(&mut self, st: State) {
        self.state = st;
        if st != State::Playing {
            let mut s = lock(&self.shared);
            // Freeze the position estimate where it is now.
            if let Some(t) = s.measured.take() {
                let rate = s.status.rate.max(1) as f64;
                let drained = (t.elapsed().as_secs_f64() * rate) as u64;
                s.queued = s.queued.saturating_sub(drained);
            }
        } else {
            lock(&self.shared).measured = Some(Instant::now());
            self.pace_from = None;
        }
        self.publish(|s| s.state = st);
    }

    fn load(
        &mut self,
        source: Source,
        subtune: u16,
        length: Option<u32>,
        default_ms: u32,
        paused: bool,
        flush: bool,
    ) {
        self.reset_stream(flush);
        self.now = None;
        let result = match source {
            Source::Sid(data) => self.load_sid(data, subtune),
            Source::Ogg(path) => self.load_ogg(&path),
        };
        match result {
            Ok(()) => {
                self.length = length.unwrap_or(default_ms);
                self.length_known = length.is_some();
                let (len, known, sub) = (self.length, self.length_known, self.subtune);
                let (chips, bases, clock, ogg, rate) = match &self.now {
                    Some(Now::Sid { engine, header, .. }) => {
                        let ntsc = match self.opts.clock {
                            1 => false,
                            2 => true,
                            _ => header.clock == Clock::Ntsc,
                        };
                        (
                            engine.chips,
                            (0..engine.chips).map(|i| engine.chip_base(i)).collect(),
                            if ntsc { NTSC_CLOCK } else { PAL_CLOCK },
                            false,
                            RATE,
                        )
                    }
                    Some(Now::Ogg { .. }) => (0, Vec::new(), 0.0, true, self.rate),
                    None => (0, Vec::new(), 0.0, false, RATE),
                };
                if self.sink.as_ref().is_some_and(|s| s.rate != rate) {
                    self.sink = None;
                }
                self.rate = rate;
                {
                    let mut s = lock(&self.shared);
                    s.status.rate = rate;
                    if self.sink.is_none() {
                        s.written = self.frame;
                        s.queued = 0;
                    }
                }
                self.publish(|s| {
                    s.gen += 1;
                    s.subtune = sub;
                    s.length_ms = len;
                    s.length_known = known;
                    s.ms = 0;
                    s.error = None;
                    s.ended = None;
                    s.seeking = None;
                    s.chips = chips;
                    s.chip_bases = bases;
                    s.clock = clock;
                    s.ogg = ogg;
                });
                self.set_state(if paused {
                    State::Paused
                } else {
                    State::Playing
                });
            }
            Err(e) => {
                self.now = None;
                self.state = State::Stopped;
                self.publish(|s| {
                    s.gen += 1;
                    s.error = Some(e);
                    s.state = State::Stopped;
                    s.ended = None;
                });
            }
        }
    }

    fn load_sid(&mut self, data: Arc<Vec<u8>>, subtune: u16) -> Result<(), String> {
        let header = Header::parse(&data)?;
        let mut engine = Engine::new()?;
        engine.set_roms(&self.roms);
        let sub = engine.load(&data, subtune, self.opts)?;
        self.subtune = sub;
        self.now = Some(Now::Sid {
            engine,
            header,
            data,
        });
        self.apply_mutes();
        Ok(())
    }

    fn load_ogg(&mut self, path: &std::path::Path) -> Result<(), String> {
        let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let reader = lewton::inside_ogg::OggStreamReader::new(std::io::BufReader::new(f))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let channels = reader.ident_hdr.audio_channels.clamp(1, 2) as usize;
        self.rate = reader.ident_hdr.audio_sample_rate.clamp(8000, 192_000);
        self.subtune = 1;
        self.now = Some(Now::Ogg {
            reader: Box::new(reader),
            channels,
            pending: VecDeque::new(),
            frames: 0,
            eof: false,
        });
        Ok(())
    }

    /// Seek: forward runs the emulation on; backward starts the tune again
    /// and runs it to the place (the C64 cannot run backwards).
    fn seek(&mut self, ms: u32) {
        let cur = lock(&self.shared).status.ms;
        match &mut self.now {
            Some(Now::Sid { .. }) => {
                if ms < cur {
                    self.seek_from_start(ms);
                } else {
                    self.run_to(ms);
                }
            }
            Some(Now::Ogg {
                reader,
                pending,
                frames,
                eof,
                ..
            }) => {
                let target = ms as u64 * self.rate as u64 / 1000;
                if reader.seek_absgp_pg(target).is_ok() {
                    pending.clear();
                    *frames = target;
                    *eof = false;
                }
                self.reset_stream(true);
                self.publish(|s| s.ms = ms);
            }
            None => {}
        }
    }

    fn seek_from_start(&mut self, ms: u32) {
        let Some(Now::Sid { engine, data, .. }) = &mut self.now else {
            return;
        };
        let data = data.clone();
        if let Err(e) = engine.load(&data, self.subtune, self.opts) {
            self.publish(|s| s.error = Some(e));
            return;
        }
        self.apply_mutes();
        self.run_to(ms);
    }

    /// Run the emulation silently to `ms` in steps, so a newer seek (or any
    /// other command) cuts in.
    fn run_to(&mut self, target: u32) {
        self.reset_stream(true);
        self.publish(|s| s.seeking = Some(target));
        while let Some(Now::Sid { engine, .. }) = &mut self.now {
            let now = engine.time_ms();
            if now >= target {
                break;
            }
            if let Err(e) = engine.skip_to(target.min(now + 4000)) {
                self.publish(|s| s.error = Some(e));
                break;
            }
            match self.rx.try_recv() {
                Ok(Cmd::Seek(ms)) => {
                    let cur = match &self.now {
                        Some(Now::Sid { engine, .. }) => engine.time_ms(),
                        _ => 0,
                    };
                    if ms < cur {
                        return self.seek_from_start(ms);
                    }
                    return self.run_to(ms);
                }
                Ok(c) => {
                    self.publish(|s| s.seeking = None);
                    self.command(c);
                    return;
                }
                Err(_) => {}
            }
        }
        let ms = match &self.now {
            Some(Now::Sid { engine, .. }) => engine.time_ms(),
            _ => target,
        };
        self.publish(|s| {
            s.seeking = None;
            s.ms = ms;
        });
    }

    fn block(&mut self) {
        let frames = (self.rate * BLOCK_MS / 1000) as usize;
        self.buf.resize(frames * 2, 0);
        let mut snap = Snap {
            frame: self.frame,
            ms: 0,
            chips: 0,
            regs: [[0; 32]; 3],
            env: [0.0; 9],
            level: 0.0,
        };
        let mut ended;
        match &mut self.now {
            Some(Now::Sid { engine, .. }) => {
                if let Err(e) = engine.play(&mut self.buf) {
                    self.now = None;
                    self.state = State::Stopped;
                    let gen = lock(&self.shared).status.gen;
                    self.publish(|s| {
                        s.error = Some(format!("emulation stopped: {e}"));
                        s.state = State::Stopped;
                        s.ended = Some(gen);
                    });
                    return;
                }
                snap.ms = engine.time_ms();
                snap.chips = engine.chips as u8;
                for c in 0..engine.chips.min(3) {
                    if let Some(r) = engine.regs(c) {
                        snap.regs[c] = r;
                        for v in 0..3 {
                            let voice = Voice::from_regs(&r, v);
                            let e = &mut self.envs[c * 3 + v];
                            e.step(&voice, BLOCK_MS as f32);
                            snap.env[c * 3 + v] = if self.audible[c * 3 + v] {
                                e.level
                            } else {
                                0.0
                            };
                        }
                    }
                }
                ended = snap.ms >= self.length;
            }
            Some(Now::Ogg {
                reader,
                channels,
                pending,
                frames: done,
                eof,
            }) => {
                while pending.len() < frames * 2 && !*eof {
                    match reader.read_dec_packet_itl() {
                        Ok(Some(p)) => {
                            if *channels == 1 {
                                for s in p {
                                    pending.push_back(s);
                                    pending.push_back(s);
                                }
                            } else {
                                pending.extend(p);
                            }
                        }
                        Ok(None) | Err(_) => *eof = true,
                    }
                }
                for s in self.buf.iter_mut() {
                    *s = pending.pop_front().unwrap_or(0);
                }
                *done += frames as u64;
                snap.ms = (*done * 1000 / self.rate as u64) as u32;
                ended = *eof && pending.is_empty();
                if self.length_known {
                    ended |= snap.ms >= self.length;
                }
            }
            None => return,
        }
        // Volume, and a fade at the end of a tune of unknown length.
        let mut gain = (self.volume as f32 / 100.0).powi(2);
        if !self.length_known && self.length > FADE_MS && matches!(self.now, Some(Now::Sid { .. }))
        {
            let left = self.length.saturating_sub(snap.ms);
            if left < FADE_MS {
                gain *= left as f32 / FADE_MS as f32;
            }
        }
        let g = (gain * 65536.0) as i32;
        let mut sum = 0f64;
        for s in self.buf.iter_mut() {
            let v = (*s as i32 * g) >> 16;
            *s = v.clamp(-32768, 32767) as i16;
            sum += (v as f64) * (v as f64);
        }
        snap.level = ((sum / self.buf.len().max(1) as f64).sqrt() / 12000.0).min(1.0) as f32;
        {
            let mut s = lock(&self.shared);
            if s.snaps.len() >= SNAPS {
                s.snaps.pop_front();
            }
            s.snaps.push_back(snap);
            s.status.ms = snap.ms;
        }
        self.write_block();
        self.frame += frames as u64;
        if ended {
            self.state = State::Paused;
            let gen = lock(&self.shared).status.gen;
            self.publish(|s| {
                s.ended = Some(gen);
                s.state = State::Paused;
            });
        }
    }

    /// Never run more than a quarter second ahead of the wall clock, even
    /// when the sink swallows data faster than it plays (a large buffer or
    /// a test command writing to a file). Sleeps; no polling.
    fn pace(&mut self) {
        let end = self.frame + (self.buf.len() / 2) as u64;
        let rate = self.rate.max(1) as f64;
        let (t0, f0) = *self.pace_from.get_or_insert((Instant::now(), self.frame));
        let due = f0 as f64 + t0.elapsed().as_secs_f64() * rate;
        let ahead = (end as f64 - due) / rate;
        if ahead < -0.5 {
            self.pace_from = Some((Instant::now(), end));
        } else if ahead > 0.25 {
            std::thread::sleep(Duration::from_secs_f64(ahead - 0.15));
        }
    }

    fn write_block(&mut self) {
        for _ in 0..4 {
            if self.sink.is_none() {
                match Sink::open(&self.audio, self.rate, self.sink_skip) {
                    Ok(s) => {
                        let name = s.name.clone();
                        self.sink = Some(s);
                        let mut sh = lock(&self.shared);
                        sh.status.sink = name;
                        sh.written = self.frame;
                        sh.queued = 0;
                    }
                    Err(e) => {
                        self.state = State::Paused;
                        self.sink_skip = 0;
                        self.publish(|s| {
                            s.error = Some(e);
                            s.state = State::Paused;
                        });
                        return;
                    }
                }
            }
            let sink = self.sink.as_mut().unwrap();
            if sink.write(&self.buf).is_ok() {
                let q = sink.queued_frames();
                {
                    let mut s = lock(&self.shared);
                    s.written = self.frame + (self.buf.len() / 2) as u64;
                    s.queued = q;
                    s.measured = Some(Instant::now());
                }
                self.pace();
                return;
            }
            // The helper ended (no sound server?): try the next one.
            self.sink = None;
            self.sink_skip += 1;
        }
    }
}
