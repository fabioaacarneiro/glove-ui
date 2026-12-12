//! The mouse cursors, drawn by Glove: black shapes with a white rim and a soft shadow, white
//! gloves with a black rim, and the arrow with a sign beside it (copy, alias, not allowed,
//! busy, context menu), in the look of the classic Mac cursors. Every one is drawn here in
//! points (no image files), at any scale; the compositor shows them and the cursor theme
//! for the other apps (GTK, Qt, X11) is made from the same drawings.

use crate::draw::*;
use tiny_skia::Color;

/// What the cursor shows. The names follow the CSS / cursor-shape names they stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Arrow,
    /// The pointing glove (links, buttons of pages).
    Hand,
    /// The open glove (something that can be grabbed and moved).
    OpenHand,
    /// The closed glove (grabbing it).
    Grabbing,
    Text,
    VerticalText,
    Crosshair,
    /// The thick white plus (cells of a sheet).
    Cell,
    /// ↔ ↕ ⤡ ⤢: a window edge or anything resized that way.
    ResizeEw,
    ResizeNs,
    ResizeNwse,
    ResizeNesw,
    /// ←|→ and the one up and down: a divider between two parts.
    ColResize,
    RowResize,
    /// The four arrows (moving something anywhere).
    Move,
    NotAllowed,
    /// The arrow with the green plus (dropping makes a copy).
    Copy,
    /// The arrow with the curved arrow (dropping makes an alias).
    Alias,
    ContextMenu,
    Help,
    ZoomIn,
    ZoomOut,
    /// The arrow with the busy ball (working, but it can still be used).
    Progress,
    /// The busy ball alone.
    Wait,
}

impl Shape {
    pub const ALL: [Shape; 24] = [
        Shape::Arrow,
        Shape::Hand,
        Shape::OpenHand,
        Shape::Grabbing,
        Shape::Text,
        Shape::VerticalText,
        Shape::Crosshair,
        Shape::Cell,
        Shape::ResizeEw,
        Shape::ResizeNs,
        Shape::ResizeNwse,
        Shape::ResizeNesw,
        Shape::ColResize,
        Shape::RowResize,
        Shape::Move,
        Shape::NotAllowed,
        Shape::Copy,
        Shape::Alias,
        Shape::ContextMenu,
        Shape::Help,
        Shape::ZoomIn,
        Shape::ZoomOut,
        Shape::Progress,
        Shape::Wait,
    ];

    /// The point that clicks, in points from the top left of the picture.
    pub fn hotspot(self) -> (f32, f32) {
        match self {
            Shape::Arrow | Shape::NotAllowed | Shape::Copy | Shape::Alias | Shape::ContextMenu | Shape::Progress => ARROW_TIP,
            Shape::Hand => (9.5, 2.0),
            Shape::Help => (12.0, 13.0),
            Shape::ZoomIn | Shape::ZoomOut => (11.0, 11.0),
            _ => (SIDE / 2.0, SIDE / 2.0),
        }
    }

    /// The names of the cursor theme files (X11 and freedesktop names, then the old aliases
    /// that apps still ask for). The first is the file; the others link to it.
    pub fn theme_names(self) -> &'static [&'static str] {
        match self {
            Shape::Arrow => &["default", "left_ptr", "arrow", "top_left_arrow", "left-arrow"],
            Shape::Hand => &["pointer", "hand2", "hand1", "hand", "pointing_hand", "e29285e634086352946a0e7090d73106", "9d800788f1b08800ae810202380a0822"],
            Shape::OpenHand => &["grab", "openhand", "fleur-open", "5aca4d189052212118709018842178c0", "9141b49c8149039304290b508d208c40"],
            Shape::Grabbing => &["grabbing", "closedhand", "dnd-none", "208530c400c041818281048008011002", "fcf21c00b30f7e3f83fe0dfd12e71cff"],
            Shape::Text => &["text", "xterm", "ibeam"],
            Shape::VerticalText => &["vertical-text"],
            Shape::Crosshair => &["crosshair", "cross", "tcross", "cross_reverse", "diamond_cross"],
            Shape::Cell => &["cell", "plus"],
            Shape::ResizeEw => &["ew-resize", "e-resize", "w-resize", "h_double_arrow", "sb_h_double_arrow", "right_side", "left_side", "size_hor", "028006030e0e7ebffc7f7070c0600140", "14fef782d02440884392942c11205230"],
            Shape::ResizeNs => &["ns-resize", "n-resize", "s-resize", "v_double_arrow", "sb_v_double_arrow", "top_side", "bottom_side", "size_ver", "00008160000006810000408080010102", "2870a09082c103050810ffdffffe0204"],
            Shape::ResizeNwse => &["nwse-resize", "nw-resize", "se-resize", "top_left_corner", "bottom_right_corner", "size_fdiag", "c7088f0f3e6c8088236ef8e1e3e70000", "38c5dff7c7b8962045400281044508d2"],
            Shape::ResizeNesw => &["nesw-resize", "ne-resize", "sw-resize", "top_right_corner", "bottom_left_corner", "size_bdiag", "fcf1c3c7cd4491d801f1e1c78f100000", "50585d75b494802d0151028115016902"],
            Shape::ColResize => &["col-resize", "split_h"],
            Shape::RowResize => &["row-resize", "split_v"],
            Shape::Move => &["move", "all-scroll", "fleur", "size_all", "4498f0e0c1937ffe01fd06f973665830", "9081237383d90e509aa00f00170e968f"],
            Shape::NotAllowed => &["not-allowed", "no-drop", "crossed_circle", "forbidden", "circle", "03b6e0fcb3499374a867c041f52298f0"],
            Shape::Copy => &["copy", "dnd-copy", "1081e37283d90000800003c07f3ef6bf", "6407b0e94181790501fd1e167b474872", "08ffe1cb5fe6fc01f906f1c063814ccf"],
            Shape::Alias => &["alias", "link", "dnd-link", "3085a0e285430894940527032f8b26df", "640fb0e74195791501fd1ed57b41487f", "0876e1c15ff2fc01f906f1c363074c0f"],
            Shape::ContextMenu => &["context-menu"],
            Shape::Help => &["help", "question_arrow", "whats_this", "left_ptr_help", "5c6cd98b3f3ebcb1f9c7f1c204630408", "d9ce0ab605698f320427677b458ad60b"],
            Shape::ZoomIn => &["zoom-in"],
            Shape::ZoomOut => &["zoom-out"],
            Shape::Progress => &["progress", "left_ptr_watch", "half-busy", "00000000000000020006000e7e9ffc3f", "08e8e1c95fe2fc01f976f1e063a24ccd", "3ecb610c1bf2410f44200f48c40d3599"],
            Shape::Wait => &["wait", "watch"],
        }
    }
}

/// The side of every cursor picture, in points.
pub const SIDE: f32 = 32.0;
/// Where the tip of the arrow is.
const ARROW_TIP: (f32, f32) = (4.0, 3.0);

fn poly(pts: &[(f32, f32)]) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
    }
    pb.close();
    pb.finish()
}

/// Turns `pts` (around the origin) by `angle` degrees and puts them at `(cx, cy)`.
fn placed(pts: &[(f32, f32)], angle: f32, cx: f32, cy: f32) -> Vec<(f32, f32)> {
    let (s, c) = angle.to_radians().sin_cos();
    pts.iter().map(|&(x, y)| (cx + x * c - y * s, cy + x * s + y * c)).collect()
}

fn shifted(p: &Option<tiny_skia::Path>, dx: f32, dy: f32) -> Option<tiny_skia::Path> {
    p.clone().and_then(|p| p.transform(tiny_skia::Transform::from_translate(dx, dy)))
}

/// Black shapes with one white rim around them all (the rims are drawn first, so where the
/// shapes meet there is no line) and a soft shadow below and to the right.
fn black(c: &mut Canvas, shapes: &[Option<tiny_skia::Path>]) {
    for p in shapes {
        c.fill(shifted(p, 0.8, 1.4), &solid(rgba(0, 0, 0, 60)));
    }
    for p in shapes {
        c.stroke(p.clone(), &solid(Color::WHITE), 2.4);
    }
    for p in shapes {
        c.fill(p.clone(), &solid(Color::BLACK));
    }
}

/// White shapes (the gloves) with a black rim and the same shadow.
fn white(c: &mut Canvas, shapes: &[Option<tiny_skia::Path>]) {
    for p in shapes {
        c.fill(shifted(p, 0.8, 1.4), &solid(rgba(0, 0, 0, 55)));
    }
    for p in shapes {
        c.stroke(p.clone(), &solid(Color::BLACK), 1.7);
    }
    for p in shapes {
        c.fill(p.clone(), &solid(Color::WHITE));
    }
}

/// A line with a white rim (lines of the crosshair, the help mark, the lens).
fn line(c: &mut Canvas, p: Option<tiny_skia::Path>, w: f32) {
    c.stroke_round(p.clone(), &solid(Color::WHITE), w + 2.2);
    c.stroke_round(p, &solid(Color::BLACK), w);
}

fn arrow(c: &mut Canvas) {
    let (ox, oy) = ARROW_TIP;
    let pts: Vec<(f32, f32)> = [(0.0, 0.0), (0.0, 16.5), (4.0, 12.8), (6.8, 19.2), (9.6, 18.0), (6.9, 11.8), (12.2, 11.8)].iter().map(|&(x, y)| (ox + x, oy + y)).collect();
    black(c, &[poly(&pts)]);
}

/// ⟷ around the origin, lying: the shaft and the two heads.
fn double_arrow(half: f32) -> Vec<(f32, f32)> {
    let (hl, hw, sw) = (4.6, 4.6, 1.4);
    vec![(-half, 0.0), (-half + hl, -hw), (-half + hl, -sw), (half - hl, -sw), (half - hl, -hw), (half, 0.0), (half - hl, hw), (half - hl, sw), (-half + hl, sw), (-half + hl, hw)]
}

/// ←|→ lying (turned for the one up and down).
fn divider(c: &mut Canvas, angle: f32) {
    let m = SIDE / 2.0;
    let (hl, hw, sw) = (4.4, 4.4, 1.3);
    let left = [(-12.0, 0.0), (-12.0 + hl, -hw), (-12.0 + hl, -sw), (-2.6, -sw), (-2.6, sw), (-12.0 + hl, sw), (-12.0 + hl, hw)];
    let right: Vec<(f32, f32)> = left.iter().map(|&(x, y)| (-x, y)).collect();
    let bar = [(-1.3, -9.0), (1.3, -9.0), (1.3, 9.0), (-1.3, 9.0)];
    black(c, &[poly(&placed(&left, angle, m, m)), poly(&placed(&right, angle, m, m)), poly(&placed(&bar, angle, m, m))]);
}

fn ibeam(c: &mut Canvas, vertical: bool) {
    let m = SIDE / 2.0;
    let mut pb = tiny_skia::PathBuilder::new();
    let pts = |x: f32, y: f32| if vertical { (m + y, m + x) } else { (m + x, m + y) };
    let mv = |pb: &mut tiny_skia::PathBuilder, x: f32, y: f32| {
        let (a, b) = pts(x, y);
        pb.move_to(a, b);
    };
    let ln = |pb: &mut tiny_skia::PathBuilder, x: f32, y: f32| {
        let (a, b) = pts(x, y);
        pb.line_to(a, b);
    };
    let qd = |pb: &mut tiny_skia::PathBuilder, x1: f32, y1: f32, x: f32, y: f32| {
        let (a, b) = pts(x1, y1);
        let (cc, d) = pts(x, y);
        pb.quad_to(a, b, cc, d);
    };
    mv(&mut pb, -3.5, -9.0);
    qd(&mut pb, 0.0, -9.0, 0.0, -6.5);
    qd(&mut pb, 0.0, -9.0, 3.5, -9.0);
    mv(&mut pb, 0.0, -6.5);
    ln(&mut pb, 0.0, 6.5);
    mv(&mut pb, -3.5, 9.0);
    qd(&mut pb, 0.0, 9.0, 0.0, 6.5);
    qd(&mut pb, 0.0, 9.0, 3.5, 9.0);
    mv(&mut pb, -2.2, 0.0);
    ln(&mut pb, 2.2, 0.0);
    let p = pb.finish();
    c.stroke_round(p.clone(), &solid(Color::WHITE), 3.4);
    c.stroke_round(p, &solid(Color::BLACK), 1.4);
}

fn hand(c: &mut Canvas) {
    let shapes = vec![
        rrect(7.5, 1.0, 4.2, 13.0, 2.1),
        rrect(11.2, 8.6, 3.6, 6.0, 1.8),
        rrect(14.4, 9.4, 3.6, 5.6, 1.8),
        rrect(17.6, 10.4, 3.4, 5.2, 1.7),
        rrect(6.2, 11.0, 14.8, 10.6, 4.0),
        rrect(2.6, 12.6, 6.6, 4.0, 2.0),
    ];
    white(c, &shapes);
    creases(c, &[(14.6, 10.6, 14.0), (17.8, 10.6, 14.0)]);
}

fn open_hand(c: &mut Canvas) {
    let shapes = vec![
        rrect(8.2, 6.0, 3.6, 12.0, 1.8),
        rrect(11.8, 3.6, 3.6, 13.0, 1.8),
        rrect(15.4, 4.6, 3.6, 12.0, 1.8),
        rrect(19.0, 7.4, 3.4, 10.0, 1.7),
        rrect(8.0, 13.0, 14.4, 11.8, 4.6),
        // The thumb, open to the side.
        poly(&[(3.4, 14.2), (5.8, 12.4), (11.0, 17.4), (9.6, 20.6)]),
    ];
    white(c, &shapes);
    creases(c, &[(11.9, 14.0, 18.0), (15.5, 14.0, 18.0), (19.1, 14.6, 18.0)]);
}

fn grabbing(c: &mut Canvas) {
    let shapes = vec![
        rrect(8.4, 9.0, 3.6, 5.6, 1.8),
        rrect(11.8, 8.2, 3.6, 6.0, 1.8),
        rrect(15.2, 8.4, 3.6, 5.8, 1.8),
        rrect(18.6, 9.4, 3.4, 5.0, 1.7),
        rrect(8.0, 11.6, 14.4, 11.4, 4.6),
        rrect(4.6, 14.0, 6.0, 4.0, 2.0),
    ];
    white(c, &shapes);
    creases(c, &[(11.9, 13.0, 17.0), (15.3, 13.0, 17.0), (18.7, 13.4, 17.0)]);
}

/// The lines between the fingers of a glove: (x, from y, to y).
fn creases(c: &mut Canvas, lines: &[(f32, f32, f32)]) {
    let mut pb = tiny_skia::PathBuilder::new();
    for &(x, y0, y1) in lines {
        pb.move_to(x, y0);
        pb.line_to(x, y1);
    }
    c.stroke(pb.finish(), &solid(rgba(90, 90, 96, 255)), 0.8);
}

fn plus_lines(cx: f32, cy: f32, r: f32, vertical: bool) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(cx - r, cy);
    pb.line_to(cx + r, cy);
    if vertical {
        pb.move_to(cx, cy - r);
        pb.line_to(cx, cy + r);
    }
    pb.finish()
}

/// The busy ball: four quarters in two blues, with a light rim.
fn ball(c: &mut Canvas, cx: f32, cy: f32, r: f32) {
    c.fill(circle(cx + 0.6, cy + 1.0, r + 0.8), &solid(rgba(0, 0, 0, 60)));
    c.fill(circle(cx, cy, r + 0.9), &solid(rgba(255, 255, 255, 235)));
    for q in 0..4 {
        let a0 = q as f32 * std::f32::consts::FRAC_PI_2;
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(cx, cy);
        let n = 8;
        for i in 0..=n {
            let a = a0 + std::f32::consts::FRAC_PI_2 * i as f32 / n as f32;
            pb.line_to(cx + r * a.cos(), cy + r * a.sin());
        }
        pb.close();
        let col = if q % 2 == 0 { rgba(92, 182, 250, 255) } else { rgba(38, 112, 226, 255) };
        c.fill(pb.finish(), &solid(col));
    }
    c.fill(circle(cx, cy, r), &radial(cx - r * 0.3, cy - r * 0.4, r * 1.3, &[(0.0, rgba(255, 255, 255, 90)), (1.0, rgba(255, 255, 255, 0))]));
}

/// Draws `shape` at `scale` (pixels per point). The picture is `SIDE`×`SIDE` points.
pub fn draw(shape: Shape, scale: f32) -> Option<Canvas> {
    // In the compositor, recorded for its GPU (the cursor is a texture drawn by it).
    let mut c = crate::chrome::gpu_canvas(SIDE, SIDE, scale)?;
    let m = SIDE / 2.0;
    match shape {
        Shape::Arrow => arrow(&mut c),
        Shape::Hand => hand(&mut c),
        Shape::OpenHand => open_hand(&mut c),
        Shape::Grabbing => grabbing(&mut c),
        Shape::Text => ibeam(&mut c, false),
        Shape::VerticalText => ibeam(&mut c, true),
        Shape::Crosshair => line(&mut c, plus_lines(m, m, 10.0, true), 1.4),
        Shape::Cell => {
            let (a, b) = (2.8, 9.0);
            let pts = [(-a, -b), (a, -b), (a, -a), (b, -a), (b, a), (a, a), (a, b), (-a, b), (-a, a), (-b, a), (-b, -a), (-a, -a)];
            white(&mut c, &[poly(&placed(&pts, 0.0, m, m))]);
        }
        Shape::ResizeEw => black(&mut c, &[poly(&placed(&double_arrow(10.0), 0.0, m, m))]),
        Shape::ResizeNs => black(&mut c, &[poly(&placed(&double_arrow(10.0), 90.0, m, m))]),
        Shape::ResizeNwse => black(&mut c, &[poly(&placed(&double_arrow(11.0), 45.0, m, m))]),
        Shape::ResizeNesw => black(&mut c, &[poly(&placed(&double_arrow(11.0), -45.0, m, m))]),
        Shape::ColResize => divider(&mut c, 0.0),
        Shape::RowResize => divider(&mut c, 90.0),
        Shape::Move => {
            let a = poly(&placed(&double_arrow(11.5), 0.0, m, m));
            let b = poly(&placed(&double_arrow(11.5), 90.0, m, m));
            black(&mut c, &[a, b]);
        }
        Shape::NotAllowed => {
            arrow(&mut c);
            let (cx, cy, r) = (19.0, 21.0, 7.4);
            c.fill(circle(cx, cy, r + 1.2), &solid(rgba(255, 255, 255, 220)));
            c.stroke(circle(cx, cy, r - 0.6), &solid(rgba(150, 150, 154, 255)), 2.2);
            let d = (r - 0.6) * std::f32::consts::FRAC_1_SQRT_2;
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(cx - d, cy - d);
            pb.line_to(cx + d, cy + d);
            c.stroke(pb.finish(), &solid(rgba(150, 150, 154, 255)), 2.2);
        }
        Shape::Copy => {
            arrow(&mut c);
            let (cx, cy, r) = (19.0, 21.0, 7.0);
            c.fill(circle(cx + 0.6, cy + 1.0, r + 0.8), &solid(rgba(0, 0, 0, 60)));
            c.fill(circle(cx, cy, r + 1.0), &solid(Color::WHITE));
            c.fill(circle(cx, cy, r), &vgrad(cy - r, cy + r, &[(0.0, rgba(88, 196, 72, 255)), (1.0, rgba(28, 132, 30, 255))]));
            c.stroke_round(plus_lines(cx, cy, 3.6, true), &solid(Color::WHITE), 2.2);
        }
        Shape::Alias => {
            arrow(&mut c);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(14.0, 28.0);
            pb.quad_to(13.0, 20.0, 21.0, 18.0);
            line(&mut c, pb.finish(), 2.2);
            black(&mut c, &[poly(&[(19.6, 14.0), (26.0, 18.0), (20.2, 22.4)])]);
        }
        Shape::ContextMenu => {
            arrow(&mut c);
            black(&mut c, &[rrect(15.0, 15.0, 11.0, 10.0, 1.0)]);
            let mut pb = tiny_skia::PathBuilder::new();
            for y in [17.8f32, 20.0, 22.2] {
                pb.move_to(17.0, y);
                pb.line_to(24.0, y);
            }
            c.stroke(pb.finish(), &solid(Color::WHITE), 1.0);
        }
        Shape::Help => {
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(8.0, 9.0);
            pb.cubic_to(8.0, 4.6, 16.4, 4.2, 16.4, 9.2);
            pb.cubic_to(16.4, 12.6, 12.2, 12.4, 12.2, 16.0);
            pb.line_to(12.2, 17.0);
            line(&mut c, pb.finish(), 2.8);
            c.fill(circle(12.2, 21.6, 2.9), &solid(Color::WHITE));
            c.fill(circle(12.2, 21.6, 1.8), &solid(Color::BLACK));
        }
        Shape::ZoomIn | Shape::ZoomOut => {
            let (cx, cy, r) = (11.0, 11.0, 7.0);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(cx + r * 0.72, cy + r * 0.72);
            pb.line_to(23.0, 23.0);
            line(&mut c, pb.finish(), 3.0);
            c.fill(circle(cx + 0.6, cy + 1.0, r + 1.2), &solid(rgba(0, 0, 0, 50)));
            c.fill(circle(cx, cy, r + 1.4), &solid(Color::WHITE));
            c.fill(circle(cx, cy, r), &solid(Color::WHITE));
            c.stroke(circle(cx, cy, r), &solid(Color::BLACK), 2.0);
            c.stroke(plus_lines(cx, cy, 3.6, shape == Shape::ZoomIn), &solid(Color::BLACK), 2.0);
        }
        Shape::Progress => {
            arrow(&mut c);
            ball(&mut c, 19.0, 21.0, 6.6);
        }
        Shape::Wait => ball(&mut c, m, m, 9.0),
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_draws_something_at_its_hotspot_side() {
        for s in Shape::ALL {
            let c = draw(s, 1.0).unwrap();
            let px = c.pm.pixels();
            assert!(px.iter().any(|p| p.alpha() > 200), "{s:?} is empty");
            let (x, y) = s.hotspot();
            assert!(x >= 0.0 && y >= 0.0 && x < SIDE && y < SIDE, "{s:?}");
        }
    }

    /// GLOVE_CURSOR_SHEET=file.png: all the cursors side by side, at 3× (to look at them).
    #[test]
    #[ignore]
    fn sheet() {
        let Some(out) = std::env::var_os("GLOVE_CURSOR_SHEET") else { return };
        let k = 3.0;
        let n = Shape::ALL.len();
        let mut sheet = Canvas::new(SIDE * 8.0, SIDE * n.div_ceil(8) as f32, k).unwrap();
        sheet.fill_rect(0.0, 0.0, SIDE * 8.0, SIDE * 4.0, &solid(rgba(150, 170, 185, 255)));
        for (i, s) in Shape::ALL.into_iter().enumerate() {
            let c = draw(s, k).unwrap();
            let (x, y) = ((i % 8) as i32 * (SIDE * k) as i32, (i / 8) as i32 * (SIDE * k) as i32);
            sheet.pm.draw_pixmap(x, y, c.pm.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        }
        sheet.pm.save_png(out).unwrap();
    }

    #[test]
    fn theme_names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for s in Shape::ALL {
            for n in s.theme_names() {
                assert!(seen.insert(*n), "{n} twice");
            }
        }
    }
}
