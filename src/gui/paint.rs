//! Drawing helpers on top of the canvas: the theme font, the pixel font and
//! the colours NIRUSID derives from the NIRUX palette (or the C64's own).
use super::canvas::{Canvas, Rect};
use super::pixfont;
use super::text::{Size, Text};
use super::theme::{blend, luminance, Palette};

#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    /// The "screen" inside the C64 frame.
    pub screen: u32,
    /// The frame around it.
    pub frame: u32,
    pub panel: u32,
    pub surface: u32,
    pub fg: u32,
    pub muted: u32,
    pub line: u32,
    pub accent: u32,
    pub ok: u32,
    pub warn: u32,
    pub err: u32,
    pub voice: [u32; 3],
    pub light: bool,
}

/// `c`, moved toward `toward` until it stands out from `bg` (some themes
/// have a grey accent close to their background).
fn contrast(c: u32, bg: u32, toward: u32) -> u32 {
    let mut out = c;
    let mut t = 0.0;
    while (luminance(out) - luminance(bg)).abs() < 0.28 && t < 0.8 {
        t += 0.1;
        out = blend(c, toward, t);
    }
    out
}

impl Colors {
    pub fn from_theme(p: &Palette) -> Colors {
        let accent = contrast(p.accent, p.panel, p.foreground);
        let frame = if p.light {
            blend(p.background, p.accent, 0.45)
        } else {
            blend(p.border, p.accent, 0.55)
        };
        Colors {
            screen: p.background,
            frame,
            panel: p.panel,
            surface: p.surface,
            fg: p.foreground,
            muted: p.muted,
            line: blend(p.background, p.foreground, 0.16),
            accent,
            ok: p.success,
            warn: p.warning,
            err: p.error,
            voice: [
                accent,
                contrast(blend(p.success, p.foreground, 0.15), p.panel, p.foreground),
                contrast(blend(p.warning, p.foreground, 0.15), p.panel, p.foreground),
            ],
            light: p.light,
        }
    }

    /// The C64's blue screen and light blue frame.
    pub fn c64() -> Colors {
        Colors {
            screen: 0x352879,
            frame: 0x6c5eb5,
            panel: 0x2a1f66,
            surface: 0x3f3290,
            fg: 0xb4acf5,
            muted: 0x8478d0,
            line: 0x4a3da0,
            accent: 0xb8c76f,
            ok: 0x9ad284,
            warn: 0xc9a06a,
            err: 0xc07a6c,
            voice: [0xd4868a, 0x9ad284, 0x70c4d2],
            light: false,
        }
    }
}

pub struct Painter<'a> {
    pub cv: &'a mut Canvas,
    pub text: &'a mut Text,
    pub c: Colors,
    pub body: Size,
    pub small: Size,
    pub petscii: bool,
    /// Whole device pixels per pixel-font dot on a HiDPI screen (the
    /// suite's scale, rounded down; 1 on a normal screen).
    pub dot: i32,
}

impl Painter<'_> {
    pub fn fill(&mut self, r: Rect, color: u32) {
        self.cv.fill(r, color);
    }
    pub fn frame(&mut self, r: Rect, color: u32) {
        self.cv.frame(r, color, 1);
    }
    pub fn tint(&mut self, r: Rect, color: u32, a: u32) {
        self.cv.tint(r, color, a);
    }
    pub fn clip(&mut self, r: Rect) {
        self.cv.set_clip(r);
    }
    pub fn unclip(&mut self) {
        self.cv.unclip();
    }

    /// Body text with its top at `y`; returns the width.
    pub fn text(&mut self, x: i32, y: i32, s: &str, color: u32) -> i32 {
        let size = self.body;
        self.text.draw(self.cv, x, y, s, size, color)
    }
    pub fn small_text(&mut self, x: i32, y: i32, s: &str, color: u32) -> i32 {
        let size = self.small;
        self.text.draw(self.cv, x, y, s, size, color)
    }
    pub fn tw(&mut self, s: &str) -> i32 {
        let size = self.body;
        self.text.width(s, size)
    }
    pub fn small_w(&mut self, s: &str) -> i32 {
        let size = self.small;
        self.text.width(s, size)
    }
    pub fn fit(&mut self, s: &str, max: i32) -> String {
        let size = self.body;
        if max <= 0 {
            return String::new();
        }
        self.text.ellipsize(s, size, max)
    }
    pub fn fit_small(&mut self, s: &str, max: i32) -> String {
        let size = self.small;
        if max <= 0 {
            return String::new();
        }
        self.text.ellipsize(s, size, max)
    }
    pub fn wrap(&mut self, s: &str, max: i32) -> Vec<String> {
        let size = self.small;
        self.text.wrap(s, size, max.max(20))
    }

    fn pixel(&self, s: &str) -> bool {
        self.petscii && pixfont::covers(s)
    }

    /// A label in the pixel font (`scale` pixels per dot) when it is on and
    /// has every character, else in the theme font, in a box 8 * scale high.
    pub fn label(&mut self, x: i32, y: i32, s: &str, scale: i32, color: u32) -> i32 {
        let ps = scale * self.dot;
        if self.pixel(s) {
            return pixfont::draw(self.cv, x, y, s, ps, color);
        }
        let size = if scale >= 2 { self.body } else { self.small };
        let dy = (8 * ps - size.height) / 2;
        self.text.draw(self.cv, x, y + dy, s, size, color)
    }
    pub fn label_w(&mut self, s: &str, scale: i32) -> i32 {
        let ps = scale * self.dot;
        if self.pixel(s) {
            return pixfont::width(s, ps);
        }
        let size = if scale >= 2 { self.body } else { self.small };
        self.text.width(s, size)
    }
    /// Cut a label to `max` pixels.
    pub fn fit_label(&mut self, s: &str, scale: i32, max: i32) -> String {
        let ps = scale * self.dot;
        if self.pixel(s) {
            let n = (max / (8 * ps)).max(0) as usize;
            if s.chars().count() <= n {
                return s.to_string();
            }
            let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
            t.push('.');
            return t;
        }
        let size = if scale >= 2 { self.body } else { self.small };
        self.text.ellipsize(s, size, max.max(0))
    }

    /// A one-pixel line between two points (for the scopes).
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u32) {
        let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
        let n = dx.max(dy).max(1);
        for i in 0..=n {
            let x = x0 + (x1 - x0) * i / n;
            let y = y0 + (y1 - y0) * i / n;
            self.cv.fill(Rect::new(x, y, 1, 1), color);
        }
    }
}
