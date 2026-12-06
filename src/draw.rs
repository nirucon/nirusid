//! Drawing the NIRUSID window: the C64 frame, the header and transport,
//! raster bars, the chip view with three oscilloscopes, the piano roll, the
//! library list, the information panel and the overlays.
//!
//! A full frame draws everything and records the click targets. An
//! animation frame redraws only the moving parts (time and progress, raster
//! bars, chip view, piano roll) and returns their rectangles, which are the
//! only pixels sent to the X server.
use crate::app::{lock_status, Hit, LibState, Overlay, PromptKind, Row, SidApp, View, SETTINGS};
use crate::gui::canvas::Rect;
use crate::gui::paint::{Colors, Painter};
use crate::gui::shell::Frame;
use crate::gui::theme::{blend, luminance};
use nirusid::config;
use nirusid::player::{self, Snap, State, Status};
use nirusid::songlengths::format_ms;
use nirusid::voices::{self, Filter, Voice};

pub struct Layout {
    pub frame: Rect,
    pub inner: Rect,
    pub header: Rect,
    pub now: Rect,
    pub time: Rect,
    pub raster: Option<Rect>,
    pub chips: Option<Rect>,
    pub roll: Option<Rect>,
    pub side: Option<Rect>,
    pub list: Rect,
    pub info: Option<Rect>,
    pub footer: Rect,
}

pub fn layout(w: i32, h: i32, visuals: bool) -> Layout {
    let b = if w < 700 { 6 } else { 12 };
    let frame = Rect::new(0, 0, w, h);
    let inner = Rect::new(b, b, (w - 2 * b).max(1), (h - 2 * b).max(1));
    let pad = 10;
    let x = inner.x + pad;
    let cw = inner.w - 2 * pad;
    let header = Rect::new(x, inner.y + 8, cw, 34);
    let now = Rect::new(x, header.bottom() + 4, cw, 66);
    let time = Rect::new(x + 190, now.y + 40, cw - 190, 24);
    let footer = Rect::new(x, inner.bottom() - 26, cw, 22);
    let vis_h = 36 + 6 + 156 + 6 + 58 + 6;
    let room = footer.y - now.bottom() - 8;
    let show = visuals && room - vis_h >= 130;
    let (raster, chips, roll, lower_top) = if show {
        let r = Rect::new(x, now.bottom() + 6, cw, 36);
        let c = Rect::new(x, r.bottom() + 6, cw, 156);
        let p = Rect::new(x, c.bottom() + 6, cw, 58);
        (Some(r), Some(c), Some(p), p.bottom() + 8)
    } else {
        (None, None, None, now.bottom() + 8)
    };
    let lower_h = (footer.y - 6 - lower_top).max(20);
    let side_w = if cw >= 760 { 180 } else { 0 };
    let info_w = if cw >= 1000 { 320 } else { 0 };
    let side = (side_w > 0).then(|| Rect::new(x, lower_top, side_w, lower_h));
    let info = (info_w > 0).then(|| Rect::new(x + cw - info_w, lower_top, info_w, lower_h));
    let lx = x + if side_w > 0 { side_w + 8 } else { 0 };
    let lw = cw - (lx - x) - if info_w > 0 { info_w + 8 } else { 0 };
    let list = Rect::new(lx, lower_top, lw.max(40), lower_h);
    Layout {
        frame,
        inner,
        header,
        now,
        time,
        raster,
        chips,
        roll,
        side,
        list,
        info,
        footer,
    }
}

fn hex4(v: u16) -> String {
    format!("${v:04X}")
}

/// A small horizontal gauge.
fn bar(p: &mut Painter, r: Rect, frac: f32, on: u32, off: u32) {
    p.fill(r, off);
    let w = ((r.w as f32) * frac.clamp(0.0, 1.0)).round() as i32;
    p.fill(Rect::new(r.x, r.y, w, r.h), on);
}

fn tri_right(p: &mut Painter, x: i32, y: i32, h: i32, c: u32) {
    for i in 0..h {
        let d = (i.min(h - 1 - i)) * 2 / 2 + 1;
        p.fill(Rect::new(x, y + i, d, 1), c);
    }
}

fn tri_left(p: &mut Painter, x: i32, y: i32, h: i32, c: u32) {
    let wmax = h / 2 + 1;
    for i in 0..h {
        let d = i.min(h - 1 - i) + 1;
        p.fill(Rect::new(x + wmax - d, y + i, d, 1), c);
    }
}

impl SidApp {
    fn colors(&self, f: &Frame) -> Colors {
        if self.cfg.palette == "c64" {
            Colors::c64()
        } else {
            Colors::from_theme(&f.theme.palette)
        }
    }

    /// The player's state for one redraw, read once so every tile of the
    /// frame shows the same moment.
    pub fn snapshot(&mut self) {
        let sh = player::lock(&self.player.shared);
        let cur = sh.current(self.cfg.av_delay_ms).copied();
        let played = sh.played_frame(self.cfg.av_delay_ms);
        let horizon = 4 * sh.status.rate.max(1) as u64;
        let roll: Vec<Snap> = sh
            .snaps
            .iter()
            .filter(|s| s.frame <= played && s.frame + horizon >= played)
            .copied()
            .collect();
        self.frame_snap = Some((sh.status.clone(), cur, roll));
    }

    /// The animated parts (time, raster, chips, roll): what a partial
    /// redraw paints. None while an overlay covers them.
    pub fn anim_rects(&self, out: &mut Vec<Rect>) {
        if self.overlay != Overlay::None {
            return;
        }
        let lay = layout(self.win.0, self.win.1, self.cfg.visuals);
        out.push(lay.time);
        out.extend(lay.raster);
        out.extend(lay.chips);
        out.extend(lay.roll);
    }

    /// Draw what falls into the canvas's tile: everything in a full redraw,
    /// else only the animated parts the tile touches. Each part paints its
    /// whole rectangle, so a fresh tile needs nothing from the last frame.
    pub fn render(&mut self, f: &mut Frame) {
        let full = self.full_pass;
        if !full && self.overlay != Overlay::None {
            return;
        }
        let tile = f.cv.clip();
        let touches = |r: Rect| !r.intersect(&tile).is_empty();
        let colors = self.colors(f);
        let body = f.text.size(f.theme.font_px);
        let small = f.text.size((f.theme.font_px * 0.86).round().max(9.0));
        let lay = layout(self.win.0, self.win.1, self.cfg.visuals);
        if self.frame_snap.is_none() {
            self.snapshot();
        }
        let Some((st, cur, roll)) = self.frame_snap.take() else {
            return;
        };
        let mut p = Painter {
            cv: f.cv,
            text: f.text,
            c: colors,
            body,
            small,
            petscii: self.cfg.petscii(),
        };
        if full {
            p.fill(lay.frame, p.c.frame);
            p.fill(lay.inner, p.c.screen);
            self.draw_header(&mut p, &lay);
            self.draw_now(&mut p, &lay, &st);
            self.draw_lower(&mut p, &lay);
            self.draw_footer(&mut p, &lay, &st);
        }
        if full || touches(lay.time) {
            self.draw_time(&mut p, &lay, &st, cur.as_ref());
        }
        if let Some(r) = lay.raster.filter(|&r| full || touches(r)) {
            self.draw_raster(&mut p, r, &st, cur.as_ref());
        }
        if let Some(r) = lay.chips.filter(|&r| full || touches(r)) {
            self.draw_chips(&mut p, r, &st, cur.as_ref(), full);
        }
        if let Some(r) = lay.roll.filter(|&r| full || touches(r)) {
            self.draw_roll(&mut p, r, &st, &roll);
        }
        if full {
            self.draw_overlay(&mut p, &lay);
        }
        self.frame_snap = Some((st, cur, roll));
    }

    // ------------------------------------------------------------ header

    fn badge(&mut self, p: &mut Painter, right: &mut i32, y: i32, s: &str, on: bool, hit: Hit) {
        let w = p.label_w(s, 1) + 14;
        let r = Rect::new(*right - w, y, w, 20);
        let hover = self.hover.as_ref() == Some(&hit);
        let bg = if on { p.c.accent } else { p.c.surface };
        let fg = if on {
            if luminance(p.c.accent) > 0.5 {
                0x101010
            } else {
                0xf0f0f0
            }
        } else if hover {
            p.c.fg
        } else {
            p.c.muted
        };
        p.fill(r, bg);
        if hover && !on {
            p.frame(r, p.c.muted);
        }
        p.label(r.x + 7, r.y + 6, s, 1, fg);
        self.hits.push((r, hit));
        *right -= w + 6;
    }

    fn draw_header(&mut self, p: &mut Painter, l: &Layout) {
        let r = l.header;
        // The logo: pixel letters with a raster gradient, C64 style.
        let logo = "NIRUSID";
        let scale = 3;
        let lw = crate::gui::pixfont::width(logo, scale);
        let ly = r.y + (r.h - 8 * scale) / 2 + 2;
        crate::gui::pixfont::draw(
            p.cv,
            r.x + 2,
            ly + 2,
            logo,
            scale,
            blend(p.c.screen, 0, 0.5),
        );
        p.clip(Rect::new(r.x, ly, lw + 4, 8 * scale));
        for row in 0..8 {
            let t = row as f32 / 7.0;
            let c = if t < 0.5 {
                blend(p.c.accent, 0xffffff, 0.35 - t * 0.5)
            } else {
                blend(p.c.accent, p.c.voice[1], (t - 0.5) * 1.2)
            };
            p.clip(Rect::new(r.x, ly + row * scale, lw + 4, scale));
            crate::gui::pixfont::draw(p.cv, r.x, ly, logo, scale, c);
        }
        p.unclip();
        let sub = "SID PLAYER";
        p.label(r.x + lw + 14, ly + 8, sub, 1, p.c.muted);
        let mut right = r.right();
        let y = r.y + (r.h - 20) / 2;
        self.badge(p, &mut right, y, "?", false, Hit::Help);
        let vol = format!("VOL {}%", self.cfg.volume);
        self.badge(p, &mut right, y, &vol, false, Hit::Volume);
        let clock = format!("CLOCK {}", self.cfg.clock.label().to_uppercase());
        self.badge(
            p,
            &mut right,
            y,
            &clock,
            self.cfg.clock != config::ClockMode::Auto,
            Hit::Clock,
        );
        let model = format!("SID {}", self.cfg.chip_model.label().to_uppercase());
        self.badge(
            p,
            &mut right,
            y,
            &model,
            self.cfg.chip_model != config::ChipModel::Auto,
            Hit::Model,
        );
        self.badge(p, &mut right, y, "SHUFFLE", self.cfg.shuffle, Hit::Shuffle);
        let rep = format!("REPEAT {}", self.cfg.repeat.label().to_uppercase());
        self.badge(
            p,
            &mut right,
            y,
            &rep,
            self.cfg.repeat != config::Repeat::Off,
            Hit::Repeat,
        );
    }

    // --------------------------------------------------------- now playing

    fn button(
        &mut self,
        p: &mut Painter,
        r: Rect,
        hit: Hit,
        draw: impl Fn(&mut Painter, Rect, u32),
    ) {
        let hover = self.hover.as_ref() == Some(&hit);
        p.fill(r, if hover { p.c.panel } else { p.c.surface });
        p.frame(r, if hover { p.c.accent } else { p.c.line });
        let c = if hover { p.c.accent } else { p.c.fg };
        draw(p, r, c);
        self.hits.push((r, hit));
    }

    fn draw_now(&mut self, p: &mut Painter, l: &Layout, st: &Status) {
        let r = l.now;
        p.fill(r, p.c.panel);
        let (title, _sub) = match &self.now {
            Some(np) => {
                let t = if np.title.is_empty() {
                    np.item
                        .path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                } else {
                    np.title.clone()
                };
                let mut s = np.author.clone();
                if !np.released.is_empty() {
                    if !s.is_empty() {
                        s.push_str("  \u{b7}  ");
                    }
                    s.push_str(&np.released);
                }
                (t, s)
            }
            None => (
                "READY.".to_string(),
                "Pick a tune and press Enter. ? shows every key.".to_string(),
            ),
        };
        // Subtune selector on the right.
        let mut right = r.right() - 8;
        if let Some(h) = self.now.as_ref().and_then(|n| n.header.as_ref()) {
            let label = format!("SONG {}/{}", st.subtune.max(1), h.songs);
            let bw = 22;
            let next = Rect::new(right - bw, r.y + 8, bw, 22);
            self.button(p, next, Hit::SubNext, |p, b, c| {
                tri_right(p, b.x + 8, b.y + 5, 12, c)
            });
            right = next.x - 4;
            let lw = p.label_w(&label, 1) + 12;
            let lr = Rect::new(right - lw, r.y + 8, lw, 22);
            p.fill(lr, p.c.surface);
            p.label(lr.x + 6, lr.y + 7, &label, 1, p.c.fg);
            right = lr.x - 4;
            let prev = Rect::new(right - bw, r.y + 8, bw, 22);
            self.button(p, prev, Hit::SubPrev, |p, b, c| {
                tri_left(p, b.x + 6, b.y + 5, 12, c)
            });
            right = prev.x - 10;
        }
        let tmax = right - r.x - 12;
        let t = p.fit_label(&title, 2, tmax);
        p.label(r.x + 10, r.y + 8, &t, 2, p.c.fg);
        // Transport buttons.
        let by = r.y + 40;
        let bh = 22;
        let mut bx = r.x + 10;
        let bw = 34;
        let playing = st.state == State::Playing;
        let items: [(Hit, u8); 4] = [
            (Hit::Prev, 0),
            (Hit::Play, 1),
            (Hit::Stop, 2),
            (Hit::Next, 3),
        ];
        for (hit, kind) in items {
            let b = Rect::new(bx, by, bw, bh);
            self.button(p, b, hit, move |p, b, c| {
                let (cx, cy) = (b.x + b.w / 2, b.y + b.h / 2);
                match kind {
                    0 => {
                        p.fill(Rect::new(cx - 7, cy - 5, 2, 11), c);
                        tri_left(p, cx - 5, cy - 5, 11, c);
                        tri_left(p, cx + 1, cy - 5, 11, c);
                    }
                    1 if playing => {
                        p.fill(Rect::new(cx - 5, cy - 5, 3, 11), c);
                        p.fill(Rect::new(cx + 2, cy - 5, 3, 11), c);
                    }
                    1 => tri_right(p, cx - 3, cy - 6, 13, c),
                    2 => p.fill(Rect::new(cx - 5, cy - 5, 10, 10), c),
                    _ => {
                        tri_right(p, cx - 6, cy - 5, 11, c);
                        tri_right(p, cx, cy - 5, 11, c);
                        p.fill(Rect::new(cx + 6, cy - 5, 2, 11), c);
                    }
                }
            });
            bx += bw + 4;
        }
    }

    /// Author line, time and progress: redrawn on every animation frame.
    fn draw_time(&mut self, p: &mut Painter, l: &Layout, st: &Status, cur: Option<&Snap>) -> Rect {
        let r = l.time;
        p.fill(r, p.c.panel);
        let ms = cur.map(|s| s.ms).unwrap_or(st.ms);
        let ms = if st.state == State::Stopped { 0 } else { ms };
        let len = st.length_ms;
        let time = format!(
            "{} / {}{}",
            format_ms(ms),
            format_ms(len),
            if st.length_known || self.now.is_none() {
                ""
            } else {
                "?"
            }
        );
        let tw = p.label_w(&time, 1).max(p.label_w("00:00 / 00:00?", 1));
        let ty = r.y + (r.h - 8) / 2;
        p.label(r.right() - tw - 8, ty, &time, 1, p.c.fg);
        let bar_r = Rect::new(r.x, r.y + r.h - 8, (r.w - tw - 22).max(10), 6);
        let frac = if len > 0 { ms as f32 / len as f32 } else { 0.0 };
        bar(p, bar_r, frac, p.c.accent, p.c.surface);
        self.seek_rect = Rect::new(bar_r.x, r.y, bar_r.w, r.h);
        if !self.hits.iter().any(|(_, h)| *h == Hit::Seek) {
            self.hits.push((self.seek_rect, Hit::Seek));
        }
        // The line above the bar: author and release, or what is going on.
        let line = if let Some(target) = st.seeking {
            format!("Seeking to {} \u{2026}", format_ms(target))
        } else if let Some(np) = &self.now {
            let mut s = np.author.clone();
            if !np.released.is_empty() {
                if !s.is_empty() {
                    s.push_str("  \u{b7}  ");
                }
                s.push_str(&np.released);
            }
            match st.state {
                State::Paused => format!("{s}  (paused)"),
                State::Stopped => format!("{s}  (stopped)"),
                _ => s,
            }
        } else {
            "Pick a tune and press Enter. ? shows every key.".to_string()
        };
        let line = p.fit_small(&line, bar_r.w);
        p.small_text(r.x, r.y - 1, &line, p.c.muted);
        r
    }

    // ------------------------------------------------------------ raster

    fn draw_raster(&mut self, p: &mut Painter, r: Rect, st: &Status, cur: Option<&Snap>) {
        let base = blend(p.c.screen, 0x000000, if p.c.light { 0.12 } else { 0.35 });
        p.fill(r, base);
        let t = self.last_anim.elapsed().as_secs_f32() + self.frames_drawn as f32 * 0.02;
        let active = st.state == State::Playing;
        let snap = cur.copied();
        let level = snap.map(|s| s.level).unwrap_or(0.0);
        // Three bars, one per voice of the shown chip: height follows the
        // pitch, thickness and brightness the envelope.
        let chip = self.chip_view.min(2);
        for v in 0..3 {
            let (env, midi) = match &snap {
                Some(s) if !st.ogg => {
                    let voice = Voice::from_regs(&s.regs[chip], v);
                    (s.env[chip * 3 + v], voice.midi(st.clock.max(1.0)))
                }
                Some(_) => (level * (1.0 - v as f32 * 0.25), Some(48 + v as i32 * 12)),
                None => (0.0, None),
            };
            let env = if active { env } else { env * 0.3 };
            let pos = match midi {
                Some(m) => 1.0 - ((m - 24) as f32 / 72.0).clamp(0.0, 1.0),
                None => 0.5 + 0.35 * (t * 0.7 + v as f32 * 2.1).sin(),
            };
            let half = 2.0 + env * 9.0;
            let cy = r.y as f32 + 4.0 + pos * (r.h as f32 - 8.0);
            let col = p.c.voice[v];
            let y0 = (cy - half).floor() as i32;
            let y1 = (cy + half).ceil() as i32;
            for y in y0..=y1 {
                let d = ((y as f32 - cy).abs() / half).min(1.0);
                let k = (1.0 - d) * (0.25 + 0.75 * env);
                if k <= 0.02 {
                    continue;
                }
                let mut c = blend(base, col, k);
                if d < 0.3 {
                    c = blend(c, 0xffffff, (0.3 - d) * env);
                }
                p.tint(Rect::new(r.x, y, r.w, 1), c, (k * 255.0) as u32);
            }
        }
        // The output level as a sweep along the bottom.
        let lw = (r.w as f32 * level.min(1.0)) as i32;
        p.fill(
            Rect::new(r.x + (r.w - lw) / 2, r.bottom() - 2, lw, 2),
            p.c.accent,
        );
        // Scanlines.
        let mut y = r.y;
        while y < r.bottom() {
            p.tint(Rect::new(r.x, y, r.w, 1), 0, 40);
            y += 2;
        }
    }

    // --------------------------------------------------------- chip view

    fn draw_chips(
        &mut self,
        p: &mut Painter,
        r: Rect,
        st: &Status,
        cur: Option<&Snap>,
        full: bool,
    ) {
        p.fill(r, p.c.screen);
        let gap = 6;
        let fw = (r.w / 5).clamp(150, 230);
        let vw = (r.w - fw - 3 * gap) / 3;
        let chip = self.chip_view.min(st.chips.saturating_sub(1)).min(2);
        let snap = cur.copied();
        if st.ogg || self.now.as_ref().is_some_and(|n| n.header.is_none()) {
            p.fill(r, p.c.panel);
            let s = "NIRUX MUSIC: OGG VORBIS, NO SID REGISTERS TO SHOW";
            let w = p.label_w(s, 1);
            p.label(r.x + (r.w - w) / 2, r.y + r.h / 2 - 4, s, 1, p.c.muted);
            return;
        }
        let regs = snap.map(|s| s.regs[chip]).unwrap_or([0; 32]);
        let clock = if st.clock > 0.0 {
            st.clock
        } else {
            voices::PAL_CLOCK
        };
        for v in 0..3 {
            let pr = Rect::new(r.x + v as i32 * (vw + gap), r.y, vw, r.h);
            let env = snap.map(|s| s.env[chip * 3 + v]).unwrap_or(0.0);
            self.draw_voice(p, pr, chip, v, &Voice::from_regs(&regs, v), env, clock, st);
            if full {
                self.hits.push((pr, Hit::Voice(chip * 3 + v)));
            }
        }
        let fr = Rect::new(r.right() - fw, r.y, fw, r.h);
        self.draw_filter(p, fr, &Filter::from_regs(&regs), chip, st, full);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_voice(
        &mut self,
        p: &mut Painter,
        r: Rect,
        chip: usize,
        v: usize,
        voice: &Voice,
        env: f32,
        clock: f64,
        st: &Status,
    ) {
        let audible = self.audible[chip * 3 + v];
        let col = if audible { p.c.voice[v] } else { p.c.muted };
        p.fill(r, p.c.panel);
        p.fill(Rect::new(r.x, r.y, r.w, 2), col);
        let x = r.x + 8;
        let mut y = r.y + 8;
        let tag = format!("VOICE {}", v + 1);
        p.label(x, y, &tag, 1, col);
        let note = if voice.gate() || env > 0.02 {
            voice
                .midi(clock)
                .map(voices::note_name)
                .unwrap_or_else(|| "---".into())
        } else {
            "---".into()
        };
        let nw = p.label_w(&note, 2);
        p.label(
            r.right() - nw - 8,
            y - 2,
            &note,
            2,
            if audible { p.c.fg } else { p.c.muted },
        );
        if !audible {
            p.label(x, y + 12, "MUTED", 1, p.c.err);
        }
        y += 22;
        let dim = blend(p.c.panel, p.c.muted, 0.45);
        let lit = |on: bool| if on { col } else { dim };
        // Waveform and frequency.
        p.label(x, y, &voice.wave_name(), 1, p.c.fg);
        let fq = hex4(voice.freq);
        let fqw = p.label_w(&fq, 1);
        p.label(r.right() - fqw - 8, y, &fq, 1, p.c.muted);
        y += 13;
        // Pulse width.
        p.label(x, y, "PW", 1, p.c.muted);
        let pct = format!("{:>3.0}%", voice.pulse_percent());
        let pw = p.label_w(&pct, 1);
        bar(
            p,
            Rect::new(x + 24, y + 1, (r.w - 48 - pw).max(10), 6),
            voice.pulse_percent() / 100.0,
            lit(voice.pulse_on()),
            p.c.surface,
        );
        p.label(r.right() - pw - 8, y, &pct, 1, p.c.fg);
        y += 13;
        // ADSR and a sketch of the envelope.
        let adsr = format!(
            "ADSR {:X}{:X}{:X}{:X}",
            voice.attack, voice.decay, voice.sustain, voice.release
        );
        p.label(x, y, &adsr, 1, p.c.fg);
        let gx = x + p.label_w(&adsr, 1) + 8;
        let gw = (r.right() - 8 - gx).max(8);
        let gy = y + 8;
        let a = voices::ATTACK_MS[voice.attack as usize].ln_1p();
        let d = (3.0 * voices::ATTACK_MS[voice.decay as usize]).ln_1p();
        let rl = (3.0 * voices::ATTACK_MS[voice.release as usize]).ln_1p();
        let sus = 2.0;
        let total = a + d + sus + rl;
        let sx = |t: f32| gx + (t / total * gw as f32) as i32;
        let lvl = |l: f32| gy - (l * 9.0) as i32;
        let s_l = voice.sustain as f32 / 15.0;
        let ec = lit(voice.gate());
        p.line(sx(0.0), lvl(0.0), sx(a), lvl(1.0), ec);
        p.line(sx(a), lvl(1.0), sx(a + d), lvl(s_l), ec);
        p.line(sx(a + d), lvl(s_l), sx(a + d + sus), lvl(s_l), ec);
        p.line(sx(a + d + sus), lvl(s_l), sx(total), lvl(0.0), ec);
        y += 13;
        // Flags.
        let mut fx = x;
        for (name, on) in [
            ("GATE", voice.gate()),
            ("SYNC", voice.sync()),
            ("RING", voice.ring()),
            ("TEST", voice.test()),
            ("FILT", voice.filtered),
        ] {
            let w = p.label_w(name, 1);
            if fx + w > r.right() - 4 {
                break;
            }
            p.label(fx, y, name, 1, lit(on));
            fx += w + 8;
        }
        y += 13;
        // The envelope level.
        bar(p, Rect::new(x, y, r.w - 16, 4), env, col, p.c.surface);
        y += 9;
        // The oscilloscope: the waveform the registers select, at the
        // modelled envelope level.
        let sr = Rect::new(x, y, r.w - 16, (r.bottom() - 8 - y).max(10));
        p.fill(sr, blend(p.c.panel, 0, 0.25));
        let mid = sr.y + sr.h / 2;
        p.fill(
            Rect::new(sr.x, mid, sr.w, 1),
            blend(p.c.panel, p.c.muted, 0.25),
        );
        let amp = env * (sr.h as f32 / 2.0 - 2.0) * if audible { 1.0 } else { 0.3 };
        if amp > 0.3 && st.state != State::Stopped {
            let hz = voice.hz(clock) as f32;
            let cycles = (hz / 110.0).clamp(1.0, 8.0);
            let t = self.last_anim.elapsed().as_secs_f32() + self.frames_drawn as f32 * 0.37;
            let phase0 = (t * hz.min(5000.0) * 0.013).fract();
            let mut seed = (self.frames_drawn as u32).wrapping_mul(2654435761) ^ (v as u32 * 977);
            let mut noise = 0.0f32;
            let mut prev: Option<i32> = None;
            for i in 0..sr.w {
                let ph = phase0 + i as f32 / sr.w as f32 * cycles;
                if voice.noise() && i % 3 == 0 {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    noise = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
                }
                let s = voices::wave_sample(voice, ph, noise);
                let yy = mid - (s * amp) as i32;
                let x0 = sr.x + i;
                match prev {
                    Some(py) => {
                        let (a, b) = if py < yy { (py, yy) } else { (yy, py) };
                        p.fill(Rect::new(x0, a, 1, b - a + 1), col);
                    }
                    None => p.fill(Rect::new(x0, yy, 1, 1), col),
                }
                prev = Some(yy);
            }
        }
    }

    fn draw_filter(
        &mut self,
        p: &mut Painter,
        r: Rect,
        f: &Filter,
        chip: usize,
        st: &Status,
        full: bool,
    ) {
        p.fill(r, p.c.panel);
        p.fill(Rect::new(r.x, r.y, r.w, 2), p.c.accent);
        let x = r.x + 8;
        let mut y = r.y + 8;
        p.label(x, y, "FILTER", 1, p.c.accent);
        let vol = format!("VOL {:X}", f.volume);
        let vw = p.label_w(&vol, 1);
        p.label(r.right() - vw - 8, y, &vol, 1, p.c.fg);
        y += 16;
        let cut = format!("CUT {:03X}", f.cutoff);
        p.label(x, y, &cut, 1, p.c.fg);
        let cw = p.label_w("CUT 000", 1) + 8;
        bar(
            p,
            Rect::new(x + cw, y + 1, r.w - cw - 16, 6),
            f.cutoff as f32 / 2047.0,
            p.c.accent,
            p.c.surface,
        );
        y += 13;
        let res = format!("RES {:X}", f.resonance);
        p.label(x, y, &res, 1, p.c.fg);
        bar(
            p,
            Rect::new(x + cw, y + 1, r.w - cw - 16, 6),
            f.resonance as f32 / 15.0,
            p.c.accent,
            p.c.surface,
        );
        y += 13;
        p.label(
            x,
            y,
            &format!("MODE {}", f.mode().to_uppercase()),
            1,
            p.c.fg,
        );
        y += 13;
        let dim = blend(p.c.panel, p.c.muted, 0.45);
        let mut fx = x;
        p.label(fx, y, "ROUTE", 1, p.c.muted);
        fx += p.label_w("ROUTE ", 1);
        for (i, name) in ["1", "2", "3", "E"].iter().enumerate() {
            let c = if f.route[i] {
                if i < 3 {
                    p.c.voice[i]
                } else {
                    p.c.accent
                }
            } else {
                dim
            };
            p.label(fx, y, name, 1, c);
            fx += 16;
        }
        y += 13;
        p.label(x, y, "3OFF", 1, if f.voice3_off { p.c.warn } else { dim });
        y += 16;
        // Which chip, its model and address; tabs for 2SID and 3SID.
        let model = self
            .now
            .as_ref()
            .and_then(|n| n.header.as_ref())
            .and_then(|h| h.models.get(chip))
            .map(|m| m.label())
            .unwrap_or("6581");
        let model = match self.cfg.chip_model {
            config::ChipModel::Auto => model.to_string(),
            m => m.label().to_string(),
        };
        let base = st.chip_bases.get(chip).copied().unwrap_or(0xd400);
        p.label(
            x,
            y,
            &format!("SID{} {} {}", chip + 1, model, hex4(base)),
            1,
            p.c.muted,
        );
        y += 14;
        if st.chips > 1 {
            let mut tx = x;
            for c in 0..st.chips.min(3) {
                let s = format!("SID{}", c + 1);
                let w = p.label_w(&s, 1) + 10;
                let tr = Rect::new(tx, y, w, 16);
                let on = c == chip;
                p.fill(tr, if on { p.c.accent } else { p.c.surface });
                p.label(
                    tr.x + 5,
                    tr.y + 4,
                    &s,
                    1,
                    if on { p.c.screen } else { p.c.fg },
                );
                if full {
                    self.hits.push((tr, Hit::Chip(c)));
                }
                tx += w + 4;
            }
        }
    }

    // -------------------------------------------------------- piano roll

    fn draw_roll(&mut self, p: &mut Painter, r: Rect, st: &Status, roll: &[Snap]) {
        p.fill(r, blend(p.c.screen, 0, if p.c.light { 0.06 } else { 0.25 }));
        let lo = 24;
        let hi = 96;
        let y_of = |m: i32| {
            r.bottom() - 2 - ((m - lo) as f32 / (hi - lo) as f32 * (r.h - 4) as f32) as i32
        };
        for oct in 1..8 {
            let m = 12 * (oct + 1);
            if m < lo || m > hi {
                continue;
            }
            let y = y_of(m);
            p.fill(
                Rect::new(r.x + 22, y, r.w - 22, 1),
                blend(p.c.screen, p.c.muted, 0.18),
            );
            // Label every other octave when the roll is short.
            let every = if r.h >= 100 { 1 } else { 2 };
            if r.h > 40 && oct % every == 0 {
                p.small_text(
                    r.x + 2,
                    y - p.small.height / 2,
                    &format!("C{oct}"),
                    p.c.muted,
                );
            }
        }
        if st.ogg || roll.is_empty() {
            return;
        }
        let rate = st.rate.max(1) as f32;
        let last = roll.last().map(|s| s.frame).unwrap_or(0) as f32;
        let span = 4.0 * rate;
        let px = (r.w - 24) as f32;
        let chip = self.chip_view.min(2);
        let clock = if st.clock > 0.0 {
            st.clock
        } else {
            voices::PAL_CLOCK
        };
        let step = (px * 0.01 * rate / span).ceil().max(1.0) as i32;
        for s in roll {
            let x = r.x + 24 + ((1.0 - (last - s.frame as f32) / span) * px) as i32;
            for v in 0..3 {
                let env = s.env[chip * 3 + v];
                if env < 0.03 {
                    continue;
                }
                let voice = Voice::from_regs(&s.regs[chip], v);
                let Some(m) = voice.midi(clock) else { continue };
                if !(lo..=hi).contains(&m) {
                    continue;
                }
                let c = blend(p.c.screen, p.c.voice[v], 0.35 + 0.65 * env);
                p.fill(Rect::new(x, y_of(m) - 1, step, 3), c);
            }
        }
    }

    // --------------------------------------------------- sidebar and list

    fn draw_lower(&mut self, p: &mut Painter, l: &Layout) {
        if let Some(s) = l.side {
            self.draw_side(p, s);
        }
        self.draw_list(p, l.list);
        if let Some(i) = l.info {
            self.draw_info(p, i);
        }
    }

    fn draw_side(&mut self, p: &mut Painter, r: Rect) {
        p.fill(r, p.c.panel);
        let mut y = r.y + 8;
        for v in self.views() {
            let (label, count) = match v {
                View::Playlist => (v.label().to_string(), Some(self.playlist.len())),
                View::Favourites => (v.label().to_string(), Some(self.favourites.len())),
                View::History => (v.label().to_string(), Some(self.history.len())),
                View::Saved(i) => (
                    self.saved
                        .get(i)
                        .map(|s| s.0.to_uppercase())
                        .unwrap_or_default(),
                    None,
                ),
                _ => (v.label().to_string(), None),
            };
            if matches!(v, View::Saved(0)) {
                y += 6;
                p.label(r.x + 10, y, "SAVED LISTS", 1, p.c.muted);
                y += 14;
            }
            let row = Rect::new(r.x + 4, y - 4, r.w - 8, 20);
            if row.bottom() > r.bottom() - 40 {
                break;
            }
            let on = v == self.view;
            if on {
                p.fill(row, p.c.surface);
                p.fill(Rect::new(row.x, row.y, 3, row.h), p.c.accent);
            } else if self.hover.as_ref() == Some(&Hit::View(v)) {
                p.fill(row, blend(p.c.panel, p.c.surface, 0.6));
            }
            let label = p.fit_label(&label, 1, r.w - 50);
            p.label(
                r.x + 12,
                y + 2,
                &label,
                1,
                if on { p.c.fg } else { p.c.muted },
            );
            if let Some(n) = count {
                let s = n.to_string();
                let w = p.label_w(&s, 1);
                p.label(r.right() - w - 10, y + 2, &s, 1, p.c.muted);
            }
            self.hits.push((row, Hit::View(v)));
            y += 22;
        }
        // Library status at the bottom.
        let status = match self.lib_state {
            LibState::Loading => "LOADING INDEX".to_string(),
            LibState::Scanning => format!(
                "SCANNING {}",
                self.scan_count.load(std::sync::atomic::Ordering::Relaxed)
            ),
            LibState::Ready if self.lib.is_empty() => "NO TUNES FOUND".to_string(),
            LibState::Ready => format!("{} TUNES", self.lib.len()),
        };
        p.label(r.x + 10, r.bottom() - 34, &status, 1, p.c.fg);
        let lib = config::tilde(&self.lib.root);
        let lib = p.fit_small(&lib, r.w - 20);
        p.small_text(r.x + 10, r.bottom() - 20, &lib, p.c.muted);
    }

    fn draw_list(&mut self, p: &mut Painter, r: Rect) {
        p.fill(r, p.c.panel);
        let row_h = p.body.height + 6;
        // The title line: where we are, or the search field.
        let head = Rect::new(r.x, r.y, r.w, row_h + 6);
        p.fill(head, p.c.surface);
        let title = match self.view {
            View::Library => {
                if self.dir.is_empty() {
                    "LIBRARY".to_string()
                } else {
                    format!("LIBRARY/{}", self.dir.to_uppercase())
                }
            }
            View::Search => String::new(),
            View::Saved(i) => self
                .saved
                .get(i)
                .map(|s| s.0.to_uppercase())
                .unwrap_or_default(),
            v => v.label().to_string(),
        };
        if self.view == View::Search {
            let prompt = "SEARCH ";
            let pw = p.label_w(prompt, 1);
            p.label(r.x + 10, head.y + (head.h - 8) / 2, prompt, 1, p.c.accent);
            let field = Rect::new(r.x + 14 + pw, head.y + 4, r.w - pw - 120, head.h - 8);
            p.fill(field, p.c.screen);
            p.frame(field, if self.typing { p.c.accent } else { p.c.line });
            let q = p.fit(&self.query, field.w - 12);
            let qw = p.text(
                field.x + 6,
                field.y + (field.h - p.body.height) / 2,
                &q,
                p.c.fg,
            );
            if self.typing {
                p.fill(
                    Rect::new(field.x + 7 + qw, field.y + 4, 2, field.h - 8),
                    p.c.accent,
                );
            }
            if self.query.is_empty() && !self.typing {
                p.small_text(
                    field.x + 6,
                    field.y + (field.h - p.small.height) / 2,
                    "press / to type",
                    p.c.muted,
                );
            }
            let n = format!("{} FOUND", self.rows.len());
            let nw = p.label_w(&n, 1);
            p.label(
                r.right() - nw - 10,
                head.y + (head.h - 8) / 2,
                &n,
                1,
                p.c.muted,
            );
        } else {
            let t = p.fit_label(&title, 1, r.w - 140);
            p.label(r.x + 10, head.y + (head.h - 8) / 2, &t, 1, p.c.fg);
            let s = format!("SORT {}", self.sort.label().to_uppercase());
            let sw = p.label_w(&s, 1);
            p.label(
                r.right() - sw - 10,
                head.y + (head.h - 8) / 2,
                &s,
                1,
                p.c.muted,
            );
        }
        let top = head.bottom() + 2;
        let n = ((r.bottom() - top) / row_h).max(1) as usize;
        self.list_rows = n;
        if self.sel >= self.scroll + n {
            self.scroll = self.sel + 1 - n;
        }
        if self.rows.is_empty() {
            let msg = match self.view {
                View::Library if self.lib_state != LibState::Ready => "Reading the library\u{2026}".to_string(),
                View::Library => format!(
                    "No SID files in {}. Put HVSC there, or choose another folder in the settings (F2).",
                    config::tilde(&self.lib.root)
                ),
                View::Search if self.query.is_empty() => "Type to search every title, author and path.".into(),
                View::Search => "Nothing found.".into(),
                View::Playlist => "The playlist is empty: press a on a tune to add it.".into(),
                View::Favourites => "No favourites yet: press f on a tune.".into(),
                View::History => "Nothing played yet.".into(),
                View::Nirux => {
                    if self.nirux.is_none() {
                        "Looking for the NIRUX music\u{2026}".into()
                    } else {
                        format!(
                            "No NIRUX music in {}.",
                            config::tilde(&nirusid::nirux_music::music_dir())
                        )
                    }
                }
                View::Saved(_) => "This playlist is empty.".into(),
            };
            for (i, line) in p.wrap(&msg, r.w - 24).iter().enumerate() {
                p.small_text(
                    r.x + 12,
                    top + 10 + i as i32 * (p.small.height + 2),
                    line,
                    p.c.muted,
                );
            }
            return;
        }
        let playing = self.now.as_ref().map(|n| n.item.path.clone());
        let mut y = top;
        let end = (self.scroll + n).min(self.rows.len());
        let right_w = 150.min(r.w / 3);
        for i in self.scroll..end {
            let row = self.rows[i].clone();
            let rr = Rect::new(r.x, y, r.w, row_h);
            let sel = i == self.sel;
            if sel {
                p.fill(rr, p.c.surface);
                p.fill(Rect::new(rr.x, rr.y, 3, rr.h), p.c.accent);
            } else if self.hover.as_ref() == Some(&Hit::Row(i)) {
                p.fill(rr, blend(p.c.panel, p.c.surface, 0.5));
            }
            let ty = y + (row_h - p.body.height) / 2;
            let (icon, title, author, right, path) = self.row_text(&row);
            let is_playing = path.is_some() && path == playing;
            let fg = if is_playing { p.c.accent } else { p.c.fg };
            let ic = if is_playing { ">" } else { icon };
            p.label(
                r.x + 10,
                y + (row_h - 8) / 2,
                ic,
                1,
                if is_playing { p.c.accent } else { p.c.muted },
            );
            let fav = path.as_ref().is_some_and(|pp| self.is_favourite(pp));
            let tx = r.x + 26;
            let avail = r.w - 26 - right_w - 10;
            let (tw_max, aw_max) = if author.is_empty() {
                (avail, 0)
            } else {
                ((avail as f32 * 0.6) as i32, (avail as f32 * 0.4) as i32 - 8)
            };
            let t = p.fit(&title, tw_max - if fav { 16 } else { 0 });
            let w = p.text(tx, ty, &t, fg);
            if fav {
                p.label(tx + w + 6, y + (row_h - 8) / 2, "*", 1, p.c.warn);
            }
            if aw_max > 10 {
                let a = p.fit(&author, aw_max);
                p.text(tx + tw_max + 8, ty, &a, p.c.muted);
            }
            let rt = p.fit_small(&right, right_w);
            let rw = p.small_w(&rt);
            p.small_text(
                r.right() - rw - 10,
                y + (row_h - p.small.height) / 2,
                &rt,
                p.c.muted,
            );
            self.hits.push((rr, Hit::Row(i)));
            y += row_h;
        }
        // A scroll indicator.
        if self.rows.len() > n {
            let track = Rect::new(r.right() - 3, top, 3, r.bottom() - top);
            let th = ((track.h as f32) * n as f32 / self.rows.len() as f32).max(12.0) as i32;
            let ty = track.y
                + ((track.h - th) as f32 * self.scroll as f32 / (self.rows.len() - n).max(1) as f32)
                    as i32;
            p.fill(Rect::new(track.x, ty, 3, th), p.c.muted);
        }
    }

    /// Icon, title, author, right column and the file of a row.
    fn row_text(
        &self,
        row: &Row,
    ) -> (
        &'static str,
        String,
        String,
        String,
        Option<std::path::PathBuf>,
    ) {
        match row {
            Row::Up => ("^", "..".into(), String::new(), "up".into(), None),
            Row::Dir(d) => {
                let dir = &self.lib.dirs[*d as usize];
                let n = dir.files.len() + dir.dirs.len();
                (
                    "/",
                    format!("{}/", dir.name()),
                    String::new(),
                    format!("{n} items"),
                    None,
                )
            }
            Row::Entry(i) => {
                let e = &self.lib.entries[*i as usize];
                let mut right = String::new();
                let y = e.year();
                if y > 0 {
                    right.push_str(&y.to_string());
                }
                if e.songs > 1 {
                    right.push_str(&format!("  x{}", e.songs));
                }
                if let Some(l) = e.length_ms(e.start) {
                    right.push_str(&format!("  {}", format_ms(l)));
                }
                let title = e.display_title().to_string();
                (
                    "-",
                    title,
                    e.author().to_string(),
                    right.trim().to_string(),
                    Some(self.lib.abs(e)),
                )
            }
            Row::Item(_) | Row::Song(_) => {
                let Some(it) = self.row_item(row) else {
                    return ("-", String::new(), String::new(), String::new(), None);
                };
                if let Row::Song(i) = row {
                    let s = &self.nirux.as_ref().unwrap()[*i];
                    let right = if s.seconds > 0 {
                        format_ms(s.seconds * 1000)
                    } else {
                        "ogg".into()
                    };
                    return (
                        "~",
                        format!("{}. {}", s.number, s.title),
                        s.about.clone(),
                        right,
                        Some(it.path),
                    );
                }
                let entry = it
                    .path
                    .strip_prefix(&self.lib.root)
                    .ok()
                    .and_then(|r| self.lib.find(&r.to_string_lossy()));
                let sub = if it.subtune > 0 {
                    format!("#{}", it.subtune)
                } else {
                    String::new()
                };
                match entry {
                    Some(e) => (
                        "-",
                        e.display_title().to_string(),
                        e.author().to_string(),
                        sub,
                        Some(it.path),
                    ),
                    None => {
                        let name = if it.is_ogg() {
                            self.nirux
                                .as_ref()
                                .and_then(|s| s.iter().find(|s| s.file == it.path))
                                .map(|s| s.title.clone())
                        } else {
                            None
                        }
                        .unwrap_or_else(|| {
                            it.path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        });
                        (
                            if it.is_ogg() { "~" } else { "-" },
                            name,
                            config::tilde(it.path.parent().unwrap_or(std::path::Path::new("/"))),
                            sub,
                            Some(it.path),
                        )
                    }
                }
            }
        }
    }

    // -------------------------------------------------------------- info

    fn draw_info(&mut self, p: &mut Painter, r: Rect) {
        p.fill(r, p.c.panel);
        let x = r.x + 10;
        let w = r.w - 20;
        let mut y = r.y + 10;
        let lh = p.small.height + 3;
        let bottom = r.bottom() - 6;
        p.label(x, y, "TUNE INFO", 1, p.c.accent);
        y += 16;
        let Some(np) = &self.now else {
            for line in p.wrap(
                "Nothing is playing. The header, the HVSC song length and the STIL comments of the playing tune are shown here.",
                w,
            ) {
                p.small_text(x, y, &line, p.c.muted);
                y += lh;
            }
            return;
        };
        let st = lock_status(&self.player);
        let mut rows: Vec<(String, String)> = Vec::new();
        if let Some(s) = &np.song {
            rows.push(("Title".into(), s.title.clone()));
            rows.push(("Number".into(), s.number.to_string()));
            rows.push(("Key".into(), s.key.clone()));
            rows.push(("Format".into(), "Ogg Vorbis (NIRUX music)".into()));
            rows.push(("File".into(), config::tilde(&s.file)));
            rows.push(("About".into(), s.about.clone()));
        } else if let Some(h) = &np.header {
            rows.push(("Title".into(), h.title.clone()));
            rows.push(("Author".into(), h.author.clone()));
            rows.push(("Released".into(), h.released.clone()));
            rows.push(("Format".into(), h.format()));
            let chips = h
                .chip_bases
                .iter()
                .zip(&h.models)
                .map(|(b, m)| format!("{} {}", m.label(), hex4(*b)))
                .collect::<Vec<_>>()
                .join(", ");
            rows.push(("Chips".into(), chips));
            let mut clock = h.clock.label().to_string();
            if self.cfg.clock != config::ClockMode::Auto {
                clock.push_str(&format!(" (playing {})", self.cfg.clock.label()));
            }
            rows.push(("Clock".into(), clock));
            let flags = h.flag_words();
            if !flags.is_empty() {
                rows.push(("Flags".into(), flags.join(", ")));
            }
            rows.push((
                "Addresses".into(),
                format!(
                    "load {} init {} play {}",
                    hex4(h.load),
                    hex4(h.init),
                    hex4(h.play)
                ),
            ));
            rows.push((
                "Songs".into(),
                format!(
                    "{} of {} (start {})",
                    st.subtune.max(1),
                    h.songs,
                    h.start_song
                ),
            ));
            let len = if st.length_known {
                format!("{} (Songlengths)", format_ms(st.length_ms))
            } else {
                format!("{} (default, unknown)", format_ms(st.length_ms))
            };
            rows.push(("Length".into(), len));
            if let Some(hp) = &np.hvsc {
                rows.push(("HVSC".into(), hp.clone()));
            } else {
                rows.push(("File".into(), config::tilde(&np.item.path)));
            }
        }
        let kw = 72;
        for (k, v) in rows {
            if y + lh > bottom {
                return;
            }
            p.small_text(x, y, &k, p.c.muted);
            let lines = p.wrap(&v, w - kw);
            for (i, line) in lines.iter().enumerate() {
                if y + lh > bottom {
                    return;
                }
                p.small_text(x + kw, y, line, p.c.fg);
                if i + 1 < lines.len() {
                    y += lh;
                }
            }
            y += lh;
        }
        // STIL: the subtune's own fields first, then the file's and the
        // folder's comments.
        let mut stil: Vec<(String, String)> = Vec::new();
        if let Some(e) = &np.stil {
            if let Some(fs) = e.for_subtune(st.subtune.max(1)) {
                for f in fs {
                    stil.push((f.key.clone(), f.value.clone()));
                }
            }
            for f in &e.global {
                stil.push((f.key.clone(), f.value.clone()));
            }
        }
        if let Some(e) = &np.folder {
            for f in &e.global {
                stil.push((format!("FOLDER {}", f.key), f.value.clone()));
            }
        }
        if stil.is_empty() {
            return;
        }
        y += 6;
        if y + 16 > bottom {
            return;
        }
        p.label(x, y, "STIL", 1, p.c.accent);
        y += 14;
        for (k, v) in stil {
            if y + lh > bottom {
                return;
            }
            p.label(x, y + 2, &k, 1, p.c.muted);
            y += 12;
            for line in p.wrap(&v, w) {
                if y + lh > bottom {
                    return;
                }
                p.small_text(x, y, &line, p.c.fg);
                y += lh;
            }
            y += 3;
        }
    }

    // ------------------------------------------------------------ footer

    fn draw_footer(&mut self, p: &mut Painter, l: &Layout, st: &Status) {
        let r = l.footer;
        let msg = if let Some((m, _)) = &self.toast {
            Some((m.clone(), p.c.fg))
        } else if let Some((pr, name)) = &self.export {
            let pm = pr.load(std::sync::atomic::Ordering::Relaxed);
            Some((format!("Exporting {name} {}%", pm / 10), p.c.accent))
        } else {
            st.error.as_ref().map(|e| (e.clone(), p.c.err))
        };
        let hint = "? KEYS  / SEARCH  SPACE PLAY  N P TUNE  [ ] SONG  1-9 MUTE  F2 SETTINGS";
        let hw = p.label_w(hint, 1);
        let hx = if msg.is_some() { r.right() - hw } else { r.x };
        if hw < r.w / 2 || msg.is_none() {
            let h = p.fit_label(hint, 1, r.w);
            p.label(hx.max(r.x), r.y + (r.h - 8) / 2, &h, 1, p.c.muted);
        }
        if let Some((m, c)) = msg {
            let max = if hw < r.w / 2 { r.w - hw - 20 } else { r.w };
            let m = p.fit_small(&m, max);
            p.small_text(r.x, r.y + (r.h - p.small.height) / 2, &m, c);
        }
    }

    // ---------------------------------------------------------- overlays

    fn overlay_box(&mut self, p: &mut Painter, l: &Layout, w: i32, h: i32, title: &str) -> Rect {
        p.tint(l.frame, 0, 140);
        let w = w.min(l.inner.w - 20);
        let h = h.min(l.inner.h - 20);
        let r = Rect::new(
            l.inner.x + (l.inner.w - w) / 2,
            l.inner.y + (l.inner.h - h) / 2,
            w,
            h,
        );
        p.fill(Rect::new(r.x - 6, r.y - 6, r.w + 12, r.h + 12), p.c.frame);
        p.fill(r, p.c.screen);
        p.label(r.x + 14, r.y + 12, title, 2, p.c.accent);
        self.hits.push((r, Hit::Overlay));
        r
    }

    fn draw_overlay(&mut self, p: &mut Painter, l: &Layout) {
        match self.overlay.clone() {
            Overlay::None => {}
            Overlay::Help => {
                let r = self.overlay_box(p, l, 820, 560, "KEYS");
                let keys: &[(&str, &str)] = &[
                    ("Space, x, c", "play or pause; x restarts, c pauses"),
                    ("v", "stop"),
                    ("Enter", "play the selected tune, open a folder"),
                    ("n b / p z", "next / previous tune"),
                    ("] . / [ ,", "next / previous subtune"),
                    ("Left Right", "seek 5 s (Shift: 30 s)"),
                    ("+ -", "volume"),
                    ("1 2 3", "mute voices of chip 1 (4-9: chips 2, 3)"),
                    ("0", "all voices on"),
                    ("k", "show the next chip (2SID, 3SID)"),
                    ("m / t", "chip model 6581/8580 / clock PAL/NTSC"),
                    ("r / s", "repeat off, all, one / shuffle"),
                    ("Tab", "next view (Shift+Tab: previous)"),
                    ("/ Ctrl+F", "search the whole library"),
                    ("Backspace", "up one folder"),
                    ("o", "sort by name, title, author, year"),
                    ("g", "go to the playing tune"),
                    ("a / A", "add the selected / playing tune to the playlist"),
                    ("f", "favourite on or off"),
                    ("Delete", "remove from the list"),
                    ("Shift+Up Down", "move in the playlist"),
                    ("Ctrl+S", "save the playlist under a name"),
                    ("e / E", "export the subtune to WAV / FLAC"),
                    ("F2", "settings (library folder, lengths, look)"),
                    ("F3 / F4", "chip view on or off / pixel font on or off"),
                    ("F5", "rescan the library"),
                    ("? F1", "this help"),
                    ("q Ctrl+Q", "quit"),
                ];
                let lh = p.small.height + 4;
                let rows_per = ((r.h - 70) / lh).max(1) as usize;
                let col_w = if keys.len() <= rows_per {
                    r.w - 40
                } else {
                    (r.w - 40) / 2
                };
                for (i, (k, d)) in keys.iter().enumerate() {
                    let col = (i / rows_per) as i32;
                    if col > 1 {
                        break;
                    }
                    let x = r.x + 16 + col * (col_w + 10);
                    let y = r.y + 50 + (i % rows_per) as i32 * lh;
                    p.small_text(x, y, k, p.c.accent);
                    let d = p.fit_small(d, col_w - 120);
                    p.small_text(x + 116, y, &d, p.c.fg);
                }
                p.small_text(
                    r.x + 16,
                    r.bottom() - p.small.height - 10,
                    "Mouse: click to select, double-click to play, right-click adds to the playlist, click a voice to mute it.",
                    p.c.muted,
                );
            }
            Overlay::Settings => {
                let r =
                    self.overlay_box(p, l, 640, 60 + SETTINGS.len() as i32 * 26 + 30, "SETTINGS");
                let mut y = r.y + 50;
                for (i, name) in SETTINGS.iter().enumerate() {
                    let rr = Rect::new(r.x + 10, y - 4, r.w - 20, 24);
                    if i == self.settings_sel {
                        p.fill(rr, p.c.surface);
                        p.fill(Rect::new(rr.x, rr.y, 3, rr.h), p.c.accent);
                    }
                    p.text(r.x + 20, y, name, p.c.fg);
                    let v = self.setting_value(i);
                    let v = p.fit(&v, r.w / 2 - 30);
                    let vw = p.tw(&v);
                    p.text(r.right() - vw - 20, y, &v, p.c.accent);
                    self.hits.push((rr, Hit::Setting(i)));
                    y += 26;
                }
                p.small_text(
                    r.x + 20,
                    r.bottom() - p.small.height - 10,
                    "Up/Down choose, Left/Right/Enter change, Esc closes. Saved to ~/.config/nirusid/config.toml.",
                    p.c.muted,
                );
            }
            Overlay::Prompt(kind, text) => {
                let title = match kind {
                    PromptKind::SavePlaylist => "SAVE PLAYLIST AS",
                    PromptKind::Library => "LIBRARY FOLDER",
                    PromptKind::ExportDir => "EXPORT FOLDER",
                };
                let r = self.overlay_box(p, l, 560, 130, title);
                let field = Rect::new(r.x + 14, r.y + 50, r.w - 28, p.body.height + 12);
                p.fill(field, p.c.panel);
                p.frame(field, p.c.accent);
                let shown = p.fit(&text, field.w - 16);
                let tw = p.text(field.x + 8, field.y + 6, &shown, p.c.fg);
                p.fill(
                    Rect::new(field.x + 9 + tw, field.y + 5, 2, field.h - 10),
                    p.c.accent,
                );
                p.small_text(
                    r.x + 14,
                    field.bottom() + 8,
                    "Enter saves, Esc cancels.",
                    p.c.muted,
                );
            }
        }
    }
}
