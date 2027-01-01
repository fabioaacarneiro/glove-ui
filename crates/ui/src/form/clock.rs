//! `<clock>`: the analog face of a clock with the time now (white in any theme, as a real one),
//! and the time and the date for the bindings: `@id` (`14:05:09`), `.short` (`14:05`),
//! `.date` (the date in full), `.hour`, `.minute`, `.second`.

use super::Form;
use crate::{tr, Ui};
use glove_paint::draw::*;
use glove_paint::tiny_skia::PathBuilder;
use glove_paint::Color;
use std::f32::consts::{FRAC_PI_2, TAU};

const DAYS: [&str; 7] = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];
const MONTHS: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

/// The value of a clock: the time now, or a part of it (`m` the modifier after the dot).
pub(super) fn value(m: &str) -> String {
    let (y, mo, d, wd, h, mi, s) = crate::local_time();
    match m {
        "short" => format!("{h:02}:{mi:02}"),
        "hour" => h.to_string(),
        "minute" => mi.to_string(),
        "second" => s.to_string(),
        "date" => tr!("{0}, {1} de {2} de {3}", crate::tr(DAYS[wd as usize % 7]), d, crate::tr(MONTHS[(mo as usize + 11) % 12]), y).to_string(),
        _ => format!("{h:02}:{mi:02}:{s:02}"),
    }
}

/// A hand thinning at the tip, from the center to `len`, with a tail of `tail`.
#[allow(clippy::too_many_arguments)]
fn hand(c: &mut Canvas, cx: f32, cy: f32, angle: f32, len: f32, tail: f32, width: f32, color: Color) {
    let (dx, dy) = (angle.cos(), angle.sin());
    let (nx, ny) = (-dy, dx);
    let mut sh = PathBuilder::new();
    sh.move_to(cx - dx * tail + nx * width * 0.5, cy + 2.0 - dy * tail + ny * width * 0.5);
    sh.line_to(cx + dx * len, cy + 2.0 + dy * len);
    sh.line_to(cx - dx * tail - nx * width * 0.5, cy + 2.0 - dy * tail - ny * width * 0.5);
    sh.close();
    c.fill(sh.finish(), &solid(rgba(0, 0, 0, 40)));
    let mut pb = PathBuilder::new();
    pb.move_to(cx - dx * tail + nx * width * 0.5, cy - dy * tail + ny * width * 0.5);
    pb.line_to(cx + dx * len + nx * width * 0.18, cy + dy * len + ny * width * 0.18);
    pb.line_to(cx + dx * len - nx * width * 0.18, cy + dy * len - ny * width * 0.18);
    pb.line_to(cx - dx * tail - nx * width * 0.5, cy - dy * tail - ny * width * 0.5);
    pb.close();
    c.fill(pb.finish(), &solid(color));
}

/// The face: the rim of brushed metal, the white dial, the marks and (big enough) the numbers;
/// then the hands, the pin and the glare of the glass.
#[allow(clippy::too_many_arguments)]
fn face(c: &mut Canvas, fonts: &glove_paint::Fonts, cx: f32, cy: f32, r: f32, seconds: bool, numbers: bool, accent: Color) {
    c.fill(circle(cx, cy + 3.0, r + 2.0), &radial(cx, cy + 3.0, r + 6.0, &[(0.85, rgba(0, 0, 0, 70)), (1.0, rgba(0, 0, 0, 0))]));
    c.fill(circle(cx, cy, r), &linear(cx - r, cy - r, cx + r, cy + r, &[(0.0, rgba(245, 246, 250, 255)), (0.5, rgba(170, 174, 185, 255)), (1.0, rgba(235, 236, 240, 255))]));
    c.fill(circle(cx, cy, r * 0.93), &linear(cx + r, cy + r, cx - r, cy - r, &[(0.0, rgba(240, 241, 245, 255)), (1.0, rgba(140, 145, 158, 255))]));
    let fr = r * 0.88;
    c.fill(circle(cx, cy, fr), &radial(cx, cy + fr * 0.2, fr * 1.1, &[(0.0, rgba(255, 255, 255, 255)), (0.8, rgba(248, 248, 250, 255)), (1.0, rgba(215, 218, 226, 255))]));
    for i in 0..60 {
        let a = i as f32 / 60.0 * TAU - FRAC_PI_2;
        let hour = i % 5 == 0;
        let (r0, r1, w) = if hour { (fr * 0.80, fr * 0.94, (r / 45.0).max(1.2)) } else { (fr * 0.89, fr * 0.94, (r / 110.0).max(0.6)) };
        let mut pb = PathBuilder::new();
        pb.move_to(cx + a.cos() * r0, cy + a.sin() * r0);
        pb.line_to(cx + a.cos() * r1, cy + a.sin() * r1);
        c.stroke(pb.finish(), &solid(rgba(40, 42, 50, if hour { 255 } else { 170 })), w);
    }
    let big = r > 40.0;
    if numbers && big {
        let px = r * 0.16;
        for n in 1..=12 {
            let a = n as f32 / 12.0 * TAU - FRAC_PI_2;
            let t = n.to_string();
            let tw = fonts.measure(&t, px, false);
            let (x, y) = (cx + a.cos() * fr * 0.66, cy + a.sin() * fr * 0.66);
            fonts.draw(c, &t, x - tw / 2.0, y + px * 0.36, px, false, rgba(40, 42, 50, 255));
        }
    }
    let (_, _, _, _, h, m, s) = crate::local_time();
    let ha = ((h % 12) as f32 + m as f32 / 60.0) / 12.0 * TAU - FRAC_PI_2;
    let ma = (m as f32 + s as f32 / 60.0) / 60.0 * TAU - FRAC_PI_2;
    hand(c, cx, cy, ha, fr * 0.52, fr * 0.1, r * 0.075, rgba(35, 38, 46, 255));
    hand(c, cx, cy, ma, fr * 0.78, fr * 0.12, r * 0.055, rgba(35, 38, 46, 255));
    if seconds && big {
        let sa = s as f32 / 60.0 * TAU - FRAC_PI_2;
        hand(c, cx, cy, sa, fr * 0.86, fr * 0.2, r * 0.018, rgba(215, 50, 40, 255));
    }
    gel_circle(c, cx, cy, (r * 0.06).max(2.0), accent);
    c.fill(oval(cx - fr * 0.75, cy - fr * 0.95, fr * 1.5, fr * 0.9), &vgrad(cy - fr, cy - fr * 0.1, &[(0.0, rgba(255, 255, 255, 120)), (1.0, rgba(255, 255, 255, 0))]));
}

impl Form {
    /// `<clock seconds numbers>`: the face fills the smaller side of its box, in the middle;
    /// the screen wakes at the turn of the next second (of the next minute without seconds).
    pub(super) fn draw_clock(&mut self, ui: &mut Ui, i: usize) {
        let n = &self.nodes[i];
        let seconds = n.yes("seconds", true);
        let numbers = n.yes("numbers", true);
        let w = self.width(ui, n, 216.0);
        let h = self.height(n, 216.0);
        let r = ui.alloc(w, h);
        let rad = (r.w.min(r.h) / 2.0 - 4.0).max(8.0);
        let accent = ui.theme.accent;
        let fonts = ui.fonts;
        true_colors(ui.c, |c| face(c, fonts, r.x + r.w / 2.0, r.y + r.h / 2.0, rad, seconds, numbers, accent));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let ms = if seconds { 1000 - now.subsec_millis() as u64 } else { (60 - now.as_secs() % 60) * 1000 - now.subsec_millis() as u64 };
        ui.wake_after(std::time::Duration::from_millis(ms + 5));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_parts_of_the_time() {
        let t = super::value("");
        assert_eq!(t.len(), 8);
        assert_eq!(&t[..5], super::value("short"));
        assert!(super::value("date").contains(','));
    }
}
