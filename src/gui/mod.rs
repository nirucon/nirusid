//! The NIRU X11 toolkit comes from NIRUKIT (the crate shared by the NIRUX
//! GUI apps); NIRUSID adds its painter (labels, bars, PETSCII) and its
//! window icons.
#![allow(dead_code)]
pub mod paint;
pub use nirukit::{canvas, pixfont, shell, text, theme, x};

use canvas::{Canvas, Rect};
use theme::{blend, Palette};

/// ARGB window icons: the C64 frame with raster stripes and a pixel S.
pub fn icons(p: &Palette) -> Vec<(u32, u32, Vec<u32>)> {
    [16u32, 32, 48]
        .iter()
        .map(|&s| {
            let si = s as i32;
            let mut cv = Canvas::new(si, si);
            let b = (si / 8).max(2);
            cv.fill(Rect::new(0, 0, si, si), blend(p.border, p.accent, 0.6));
            cv.fill(Rect::new(b, b, si - 2 * b, si - 2 * b), p.background);
            let bands = [p.accent, p.success, p.warning];
            for (i, c) in bands.iter().enumerate() {
                let y = b + (si - 2 * b) * (i as i32 + 1) / 4;
                cv.fill(Rect::new(b, y - si / 32, si - 2 * b, (si / 16).max(1)), *c);
            }
            let scale = (si / 16).max(1);
            let gw = 8 * scale;
            pixfont::draw(
                &mut cv,
                (si - gw) / 2,
                (si - gw) / 2,
                "S",
                scale,
                p.foreground,
            );
            let argb = cv.pixels().iter().map(|v| 0xff00_0000 | v).collect();
            (s, s, argb)
        })
        .collect()
}
