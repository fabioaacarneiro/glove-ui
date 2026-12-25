//! Primitivas de desenho e o `Canvas`, que desenha em coordenadas lógicas
//! e gera pixels na escala da tela (1×, 1.5×, 2×…), sempre nítido.

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point,
    RadialGradient, Rect, Shader, SpreadMode, Stroke, Transform,
};

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

/// Mistura duas cores (t = 0 → a, t = 1 → b).
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Color::from_rgba(l(a.red(), b.red()), l(a.green(), b.green()), l(a.blue(), b.blue()), l(a.alpha(), b.alpha()))
        .unwrap_or(a)
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    let mut c = c;
    c.set_alpha(a.clamp(0.0, 1.0));
    c
}

pub fn lighten(c: Color, t: f32) -> Color {
    mix(c, with_alpha(Color::WHITE, c.alpha()), t)
}

pub fn darken(c: Color, t: f32) -> Color {
    mix(c, with_alpha(Color::BLACK, c.alpha()), t)
}

pub fn solid(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

fn stops(s: &[(f32, Color)]) -> Vec<GradientStop> {
    eff_stops(s).into_iter().map(|(p, c)| GradientStop::new(p, c)).collect()
}

/// The stops as painted: the dark appearance and the flat modern bars applied.
fn eff_stops(s: &[(f32, Color)]) -> Vec<(f32, Color)> {
    let (dark, flat) = GRAD_REMAP.with(|r| r.get());
    // Moderno: degradê cinza-claro (barras de ferramentas, faixas) vira liso.
    let flatten = flat && s.len() > 1 && s.iter().all(|(_, c)| c.alpha() >= 0.9 && lum_sat(*c).1 <= 0.12 && lum_sat(*c).0 >= 0.7);
    let avg = if flatten {
        let n = s.len() as f32;
        let (r, g, b) = s.iter().fold((0.0, 0.0, 0.0), |a, (_, c)| (a.0 + c.red() / n, a.1 + c.green() / n, a.2 + c.blue() / n));
        Some(rgba((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, 255))
    } else {
        None
    };
    s.iter()
        .map(|(p, c)| {
            let c = avg.unwrap_or(*c);
            (p.clamp(0.0, 1.0), if dark { dark_grey(c).unwrap_or(c) } else { c })
        })
        .collect()
}

thread_local! {
    /// Enquanto um app desenha a janela: degradês cinza-claros viram escuros (modo
    /// escuro) e lisos (moderno).
    static GRAD_REMAP: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

/// Troca dos degradês claros nas aparências modernas: (escurecer, alisar). O kit liga
/// durante o quadro da janela; os ícones desligam enquanto se desenham. Devolve o que
/// estava.
pub fn set_grad_remap(mode: (bool, bool)) -> (bool, bool) {
    GRAD_REMAP.with(|r| r.replace(mode))
}

/// Desenha `f` com as cores verdadeiras, em qualquer tema: sem clarear a tinta escura nem
/// escurecer os fundos e degradês claros do modo escuro. Para objetos que têm a cor
/// deles (o mostrador de um relógio, as peças do xadrez, a folha de um documento).
pub fn true_colors<R>(c: &mut Canvas, f: impl FnOnce(&mut Canvas) -> R) -> R {
    let remap = std::mem::replace(&mut c.dark_remap, false);
    let grad = set_grad_remap((false, false));
    let r = f(c);
    set_grad_remap(grad);
    c.dark_remap = remap;
    r
}

/// A turn of `deg` degrees (clockwise) around a point: something drawn at an angle (the
/// thumb keys of a split keyboard) and the clicks on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    pub deg: f32,
    pub cx: f32,
    pub cy: f32,
}

impl Turn {
    pub fn new(deg: f32, cx: f32, cy: f32) -> Self {
        Self { deg, cx, cy }
    }
    pub fn is_none(&self) -> bool {
        self.deg % 360.0 == 0.0
    }
    fn by(&self, deg: f32, (x, y): (f32, f32)) -> (f32, f32) {
        let (s, c) = deg.to_radians().sin_cos();
        let (dx, dy) = (x - self.cx, y - self.cy);
        (self.cx + dx * c - dy * s, self.cy + dx * s + dy * c)
    }
    /// Where a point goes.
    pub fn apply(&self, p: (f32, f32)) -> (f32, f32) {
        self.by(self.deg, p)
    }
    /// The point that goes there.
    pub fn undo(&self, p: (f32, f32)) -> (f32, f32) {
        self.by(-self.deg, p)
    }
    /// x, y, width and height of the box around a rectangle after the turn.
    pub fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        let c = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|p| self.apply(p));
        let min = c.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let max = c.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        (min.0, min.1, max.0 - min.0, max.1 - min.1)
    }
    /// The shape turned: the GPU draws it as any free shape.
    pub fn path(&self, p: Option<Path>) -> Option<Path> {
        if self.is_none() { p } else { p?.transform(Transform::from_rotate_at(self.deg, self.cx, self.cy)) }
    }
}

/// Painéis do compositor (central de controle, avisos, busca…) nas aparências modernas:
/// enquanto a guarda vive, os degradês cinza-claros ficam lisos (e escuros no escuro).
/// Ao sair, volta o que estava.
pub struct PanelStyle((bool, bool));

impl PanelStyle {
    /// Liga para um painel e marca o Canvas dele para o modo escuro.
    pub fn begin(c: &mut Canvas) -> Self {
        c.dark_remap = crate::theme::dark();
        Self(set_grad_remap((crate::theme::dark(), crate::theme::modern())))
    }
}

impl Drop for PanelStyle {
    fn drop(&mut self) {
        set_grad_remap(self.0);
    }
}

/// O cinza claro opaco correspondente no escuro (None = não é um cinza claro).
fn dark_grey(c: Color) -> Option<Color> {
    let (l, sat) = lum_sat(c);
    if c.alpha() < 0.9 || sat > 0.12 || l < 0.7 {
        return None;
    }
    let v = (30.0 + (1.0 - l) * 180.0) as u8;
    Some(rgba(v, v, v.saturating_add(3), 255))
}

thread_local! {
    /// Os últimos degradês criados e a impressão digital dos parâmetros deles: o
    /// redesenho parcial reconhece a tinta por comparação, sem ter de resumi-la.
    static RECENT: std::cell::RefCell<(Vec<Recent>, usize)> = const { std::cell::RefCell::new((Vec::new(), 0)) };
}

/// A gradient created a moment ago: its fingerprint, the shader and, for a linear one, its
/// two points and stops (as painted, after the dark/modern changes).
type Recent = (u64, Shader<'static>, Option<([f32; 4], Vec<(f32, Color)>)>);

fn remember(tag: u64, p: [f32; 4], s: &[(f32, Color)], shader: &Shader<'static>) {
    if matches!(shader, Shader::SolidColor(_)) {
        return;
    }
    let mut k = Fp::new(tag);
    for v in p {
        k.f(v);
    }
    for (t, c) in s {
        k.f(*t);
        k.color(*c);
        // Cores fora de 8 bits (misturas) também contam.
        k.f(c.red() + c.green() * 3.0 + c.blue() * 7.0 + c.alpha() * 13.0);
    }
    RECENT.with(|r| {
        let mut r = r.borrow_mut();
        let (list, at) = &mut *r;
        let geom = (tag == 21 || tag == 22).then(|| (p, eff_stops(s)));
        if list.len() < 8 {
            list.push((k.finish(), shader.clone(), geom));
        } else {
            list[*at] = (k.finish(), shader.clone(), geom);
            *at = (*at + 1) % 8;
        }
    });
}

fn recall(shader: &Shader) -> Option<u64> {
    RECENT.with(|r| r.borrow().0.iter().find(|(_, s, _)| s == shader).map(|(k, _, _)| *k))
}

/// The points and stops of a linear gradient created a moment ago.
fn recall_linear(shader: &Shader) -> Option<([f32; 4], Vec<(f32, Color)>)> {
    if !matches!(shader, Shader::LinearGradient(_)) {
        return None;
    }
    RECENT.with(|r| r.borrow().0.iter().find(|(_, s, _)| s == shader).and_then(|(_, _, g)| g.clone()))
}

/// The center, radius and stops of a radial gradient created a moment ago (`radial`).
fn recall_radial(shader: &Shader) -> Option<([f32; 4], Vec<(f32, Color)>)> {
    if !matches!(shader, Shader::RadialGradient(_)) {
        return None;
    }
    RECENT.with(|r| r.borrow().0.iter().find(|(_, s, _)| s == shader).and_then(|(_, _, g)| g.clone()))
}

/// A shape made a moment ago by `rrect4`, `circle` or `oval` (points): what the GPU draws
/// by its distance (see `gpu::GCmd::Shape`), without painting the path on the CPU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeGeo {
    /// x, y, w, h and the corners (top-left, top-right, bottom-right, bottom-left).
    RRect([f32; 4], [f32; 4]),
    /// The oval inside x, y, w, h.
    Oval([f32; 4]),
}

thread_local! {
    /// The last shapes made, by the fingerprint of their path.
    static SHAPES: std::cell::RefCell<([(u64, ShapeGeo); 16], usize)> = const { std::cell::RefCell::new(([(0, ShapeGeo::Oval([0.0; 4])); 16], 0)) };
}

fn path_key(p: &Path) -> u64 {
    let mut k = Fp::new(31);
    k.path(p);
    k.finish()
}

fn remember_shape(p: &Option<Path>, g: ShapeGeo) {
    if let Some(p) = p {
        let key = path_key(p);
        SHAPES.with(|r| {
            let mut r = r.borrow_mut();
            let at = r.1;
            r.0[at] = (key, g);
            r.1 = (at + 1) % 16;
        });
    }
}

/// The rectangle `a` (x, y, w, h) cut by the rounded rectangle `c` with corners `rc`: the
/// rectangle left and its corners, when that is exact — no edge of `a` crosses the curve of
/// a corner of `c`. An empty result is a rectangle without size.
pub fn rect_in_rrect(a: [f32; 4], c: [f32; 4], rc: [f32; 4]) -> Option<([f32; 4], [f32; 4])> {
    let (x0, y0) = (a[0].max(c[0]), a[1].max(c[1]));
    let (x1, y1) = ((a[0] + a[2]).min(c[0] + c[2]), (a[1] + a[3]).min(c[1] + c[3]));
    if x1 <= x0 || y1 <= y0 {
        return Some(([x0, y0, 0.0, 0.0], [0.0; 4]));
    }
    let max = c[2].min(c[3]) / 2.0;
    // Top-left, top-right, bottom-right, bottom-left: of what is left and of `c`.
    let mine = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let theirs = [(c[0], c[1]), (c[0] + c[2], c[1]), (c[0] + c[2], c[1] + c[3]), (c[0], c[1] + c[3])];
    let mut radii = [0.0f32; 4];
    for k in 0..4 {
        let r = rc[k].clamp(0.0, max);
        // Every corner of `c` is checked against every corner of what is left: an edge
        // that ends inside the square of a curve would be cut by it.
        for (j, m) in mine.iter().enumerate() {
            let (dx, dy) = ((m.0 - theirs[k].0).abs(), (m.1 - theirs[k].1).abs());
            if dx < 0.01 && dy < 0.01 {
                if j != k {
                    return None;
                }
                radii[k] = r;
            } else if dx < r && dy < r {
                return None;
            }
        }
        // An edge passing through the square without a corner in it (a thin slice).
        let (zx0, zx1) = (theirs[k].0.min(theirs[k].0 + if k == 0 || k == 3 { r } else { -r }), theirs[k].0.max(theirs[k].0 + if k == 0 || k == 3 { r } else { -r }));
        let (zy0, zy1) = (theirs[k].1.min(theirs[k].1 + if k < 2 { r } else { -r }), theirs[k].1.max(theirs[k].1 + if k < 2 { r } else { -r }));
        let overlaps = x0 < zx1 - 0.01 && x1 > zx0 + 0.01 && y0 < zy1 - 0.01 && y1 > zy0 + 0.01;
        if overlaps && radii[k] == 0.0 && r > 0.0 {
            return None;
        }
    }
    Some(([x0, y0, x1 - x0, y1 - y0], radii))
}

thread_local! {
    /// The small drawings the GPU keeps (`Canvas::gpu_small`): the key of each, its
    /// picture id and its pixels.
    static SMALL: std::cell::RefCell<std::collections::HashMap<u64, (u64, crate::gpu::Pic)>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

fn recall_shape(p: &Path) -> Option<ShapeGeo> {
    let key = path_key(p);
    SHAPES.with(|r| r.borrow().0.iter().find(|(k, _)| *k == key).map(|(_, g)| *g))
}

/// The color of a gradient at `t` (stops clamped at the ends), mixed as tiny-skia does:
/// without the alpha multiplied in.
fn grad_at(stops: &[(f32, Color)], t: f32) -> Color {
    let first = stops[0];
    if t <= first.0 {
        return first.1;
    }
    for w in stops.windows(2) {
        let ((p0, c0), (p1, c1)) = (w[0], w[1]);
        if t <= p1 {
            let k = if p1 > p0 { (t - p0) / (p1 - p0) } else { 1.0 };
            let l = |a: f32, b: f32| a + (b - a) * k;
            return Color::from_rgba(l(c0.red(), c1.red()), l(c0.green(), c1.green()), l(c0.blue(), c1.blue()), l(c0.alpha(), c1.alpha())).unwrap_or(c1);
        }
    }
    stops[stops.len() - 1].1
}

/// Gradiente linear entre dois pontos.
pub fn linear(x0: f32, y0: f32, x1: f32, y1: f32, s: &[(f32, Color)]) -> Paint<'static> {
    let shader = LinearGradient::new(Point::from_xy(x0, y0), Point::from_xy(x1, y1), stops(s), SpreadMode::Pad, Transform::identity())
        .unwrap_or(Shader::SolidColor(s[0].1));
    remember(21, [x0, y0, x1, y1], s, &shader);
    Paint { shader, anti_alias: true, ..Default::default() }
}

/// Gradiente vertical (o mais usado).
pub fn vgrad(y0: f32, y1: f32, s: &[(f32, Color)]) -> Paint<'static> {
    linear(0.0, y0, 0.0, y1, s)
}

/// Gradiente radial simples (centro → raio).
pub fn radial(cx: f32, cy: f32, r: f32, s: &[(f32, Color)]) -> Paint<'static> {
    let c = Point::from_xy(cx, cy);
    let shader = RadialGradient::new(c, 0.0, c, r, stops(s), SpreadMode::Pad, Transform::identity())
        .unwrap_or(Shader::SolidColor(s[s.len() - 1].1));
    remember(22, [cx, cy, r, 0.0], s, &shader);
    Paint { shader, anti_alias: true, ..Default::default() }
}

/// Retângulo com cantos arredondados independentes (tl, tr, br, bl).
pub fn rrect4(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Option<Path> {
    // Área vazia (ex.: janela encolhendo numa animação): nada a desenhar.
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let max = w.min(h) / 2.0;
    let [tl, tr, br, bl] = r.map(|v| v.clamp(0.0, max));
    const K: f32 = 1.0 - 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + tl, y);
    pb.line_to(x + w - tr, y);
    if tr > 0.0 {
        pb.cubic_to(x + w - tr * K, y, x + w, y + tr * K, x + w, y + tr);
    }
    pb.line_to(x + w, y + h - br);
    if br > 0.0 {
        pb.cubic_to(x + w, y + h - br * K, x + w - br * K, y + h, x + w - br, y + h);
    }
    pb.line_to(x + bl, y + h);
    if bl > 0.0 {
        pb.cubic_to(x + bl * K, y + h, x, y + h - bl * K, x, y + h - bl);
    }
    pb.line_to(x, y + tl);
    if tl > 0.0 {
        pb.cubic_to(x, y + tl * K, x + tl * K, y, x + tl, y);
    }
    pb.close();
    let p = pb.finish();
    remember_shape(&p, ShapeGeo::RRect([x, y, w, h], [tl, tr, br, bl]));
    p
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    rrect4(x, y, w, h, [r; 4])
}

pub fn circle(cx: f32, cy: f32, r: f32) -> Option<Path> {
    let p = PathBuilder::from_circle(cx, cy, r);
    remember_shape(&p, ShapeGeo::Oval([cx - r, cy - r, 2.0 * r, 2.0 * r]));
    p
}

pub fn oval(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    let p = Rect::from_xywh(x, y, w, h).and_then(PathBuilder::from_oval);
    remember_shape(&p, ShapeGeo::Oval([x, y, w, h]));
    p
}

/// Ruído determinístico barato.
#[inline]
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
fn blend_px(data: &mut [u8], i: usize, r: f32, g: f32, b: f32, a: f32) {
    let inv = 1.0 - a;
    data[i] = (r * a * 255.0 + data[i] as f32 * inv) as u8;
    data[i + 1] = (g * a * 255.0 + data[i + 1] as f32 * inv) as u8;
    data[i + 2] = (b * a * 255.0 + data[i + 2] as f32 * inv) as u8;
    data[i + 3] = (a * 255.0 + data[i + 3] as f32 * inv) as u8;
}

// ---------------------------------------------------------------------------
// Canvas
// ---------------------------------------------------------------------------

/// Uma operação de desenho anotada (redesenho parcial): onde pinta, em pixels
/// da imagem inteira e já recortada, e uma impressão digital de tudo o que
/// decide os pixels dela. Duas iguais, na mesma ordem, pintam igual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub rect: [i32; 4],
    pub key: u64,
}

/// Where a group that fades starts (`Canvas::fade_mark`).
#[derive(Clone, Copy, Debug, Default)]
pub struct FadeMark {
    cmds: usize,
    ops: usize,
}

/// Impressão digital rápida (não criptográfica) dos parâmetros de um desenho.
#[derive(Clone, Copy)]
pub struct Fp(u64);

impl Fp {
    pub fn new(tag: u64) -> Self {
        let mut h = Fp(0x9E37_79B9_7F4A_7C15);
        h.u(tag);
        h
    }
    #[inline]
    pub fn u(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
    #[inline]
    pub fn f(&mut self, x: f32) {
        self.u(x.to_bits() as u64);
    }
    pub fn color(&mut self, c: Color) {
        let c = c.to_color_u8();
        self.u(u32::from_le_bytes([c.red(), c.green(), c.blue(), c.alpha()]) as u64);
    }
    pub fn rect(&mut self, r: [i32; 4]) {
        for v in r {
            self.u(v as u32 as u64);
        }
    }
    /// Bytes (pixels de imagens, texto): quatro faixas de 64 bits por vez.
    pub fn bytes(&mut self, b: &[u8]) {
        const P: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut lanes = [1u64, 2, 3, 4];
        let mut it = b.chunks_exact(32);
        for c in &mut it {
            for (k, l) in lanes.iter_mut().enumerate() {
                let v = u64::from_le_bytes(c[k * 8..k * 8 + 8].try_into().unwrap());
                *l = (*l ^ v).wrapping_mul(P).rotate_left(29);
            }
        }
        for l in lanes {
            self.u(l);
        }
        for &x in it.remainder() {
            self.u(x as u64);
        }
        self.u(b.len() as u64);
    }
    pub fn path(&mut self, p: &Path) {
        for pt in p.points() {
            self.f(pt.x);
            self.f(pt.y);
        }
        for v in p.verbs() {
            self.u(*v as u64);
        }
    }
    /// A tinta; `false` quando não dá para resumir (padrão com imagem).
    pub fn paint(&mut self, p: &Paint) -> bool {
        self.u(p.blend_mode as u64);
        self.u(p.anti_alias as u64);
        match &p.shader {
            Shader::SolidColor(c) => {
                self.color(*c);
                true
            }
            Shader::Pattern(_) => false,
            // Degradê: o criado há pouco é reconhecido; senão, pelo texto dele (mais lento).
            g => match recall(g) {
                Some(k) => {
                    self.u(k);
                    true
                }
                None => self.debug(g),
            },
        }
    }
    fn debug(&mut self, v: &dyn std::fmt::Debug) -> bool {
        use std::fmt::Write;
        let _ = write!(FpWriter(self), "{v:?}");
        true
    }
    pub fn finish(self) -> u64 {
        self.0
    }
}

/// The pictures drawn in GPU mode that came as pixels (`draw_pixmap_t`, `draw_canvas`), by
/// their content: the GPU keeps each one as a texture under the same id, so a picture drawn
/// again (an icon, a photo, a dial that did not change) is sent once and the pixels are not
/// copied again. The oldest go past `KEPT_BYTES`.
const KEPT_BYTES: usize = 192 << 20;

/// The metal of the GPU (`brushed_metal`): key, id of the picture, its pixels.
type MetalGpuKey = (i32, i32, i32, i32, u32, u32, [(u32, u32, u32); 2]);

thread_local! {
    static METAL_GPU: std::cell::RefCell<Vec<(MetalGpuKey, u64, std::rc::Rc<Vec<u8>>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    static KEPT: std::cell::RefCell<(std::collections::HashMap<u64, (std::rc::Rc<Vec<u8>>, u64, u64)>, usize, u64)> = std::cell::RefCell::new((std::collections::HashMap::new(), 0, 0));
}

/// The id and the pixels of a picture of `w`×`h` pixels (`data`, RGBA premultiplied), kept.
fn kept_picture(data: &[u8], w: u32, h: u32) -> (u64, std::rc::Rc<Vec<u8>>) {
    let mut k = Fp::new(0x6b65_7074);
    k.u(w as u64);
    k.u(h as u64);
    k.bytes(data);
    let key = k.finish();
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        let (map, bytes, tick) = &mut *kept;
        *tick += 1;
        let now = *tick;
        if let Some(e) = map.get_mut(&key) {
            e.2 = now;
            return (e.1, e.0.clone());
        }
        while *bytes + data.len() > KEPT_BYTES && !map.is_empty() {
            let Some((&old, _)) = map.iter().min_by_key(|(_, v)| v.2) else { break };
            if let Some(v) = map.remove(&old) {
                *bytes -= v.0.len();
            }
        }
        let id = crate::gpu::new_picture_id();
        let pic = std::rc::Rc::new(data.to_vec());
        *bytes += pic.len();
        map.insert(key, (pic.clone(), id, now));
        (id, pic)
    })
}

struct FpWriter<'a>(&'a mut Fp);

impl std::fmt::Write for FpWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for c in s.as_bytes().chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            self.0.u(u64::from_le_bytes(b));
        }
        Ok(())
    }
}

/// Chave única: desenho que não dá para resumir é sempre tido como mudado.
fn unique_key() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0xA24B_AED4_963E_E407)
}

fn inter(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

fn is_empty(r: [i32; 4]) -> bool {
    r[0] >= r[2] || r[1] >= r[3]
}

fn area(r: [i32; 4]) -> i64 {
    if is_empty(r) { 0 } else { (r[2] - r[0]) as i64 * (r[3] - r[1]) as i64 }
}

fn union(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Áreas onde dois quadros anotados diferem: as operações que não casam (de um
/// lado ou do outro). Uma operação que entrou ou saiu no meio não desalinha o
/// resto (procura o reencontro até 48 operações adiante).
pub fn diff_ops(old: &[Op], new: &[Op]) -> Vec<[i32; 4]> {
    const W: usize = 48;
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            i += 1;
            j += 1;
            continue;
        }
        // Entrou algo em `new`? Saiu algo de `old`? Fica com o salto menor.
        let ins = (1..=W).take_while(|b| j + b < new.len()).find(|b| new[j + b] == old[i]);
        let del = (1..=W).take_while(|a| i + a < old.len()).find(|a| old[i + a] == new[j]);
        match (ins, del) {
            (Some(b), d) if d.is_none_or(|a| b <= a) => {
                out.extend(new[j..j + b].iter().map(|o| o.rect));
                j += b;
            }
            (_, Some(a)) => {
                out.extend(old[i..i + a].iter().map(|o| o.rect));
                i += a;
            }
            _ => {
                out.push(old[i].rect);
                out.push(new[j].rect);
                i += 1;
                j += 1;
            }
        }
    }
    out.extend(old[i..].iter().map(|o| o.rect));
    out.extend(new[j..].iter().map(|o| o.rect));
    out.retain(|r| !is_empty(*r));
    out
}

/// Junta retângulos em no máximo `max`: dois viram um quando a união não
/// custa muito mais que os dois separados (cada área a mais é uma passada).
pub fn merge_rects(mut rs: Vec<[i32; 4]>, max: usize) -> Vec<[i32; 4]> {
    // Quanto vale, em pixels, uma passada a mais do app.
    const PASS: i64 = 100_000;
    // A busca do melhor par, abaixo, custa o cubo da quantidade: só com poucos.
    const EXACT: usize = 24;
    rs.retain(|r| !is_empty(*r));
    let extra = |a: [i32; 4], b: [i32; 4]| area(union(a, b)) - area(a) - area(b) + area(inter(a, b));
    if rs.len() > EXACT {
        // Muitos (uma tela de texto que rolou): primeiro, numa passada só, junta
        // os vizinhos que se encostam (as letras de uma linha viram um trecho)…
        rs.sort_unstable_by_key(|r| (r[1], r[0]));
        let mut out: Vec<[i32; 4]> = Vec::with_capacity(rs.len().min(256));
        for r in rs {
            match out.last_mut() {
                Some(l) if extra(*l, r) <= 256 => *l = union(*l, r),
                _ => out.push(r),
            }
        }
        rs = out;
        // …e, se ainda sobram muitos, junta por faixas horizontais cada vez mais altas.
        let mut band = 16;
        while rs.len() > EXACT {
            let mut out: Vec<[i32; 4]> = Vec::new();
            for r in rs {
                match out.last_mut() {
                    Some(l) if r[1].div_euclid(band) == l[1].div_euclid(band) => *l = union(*l, r),
                    _ => out.push(r),
                }
            }
            rs = out;
            band *= 2;
        }
    }
    loop {
        let mut best: Option<(i64, usize, usize)> = None;
        for a in 0..rs.len() {
            for b in a + 1..rs.len() {
                let extra = extra(rs[a], rs[b]);
                if best.is_none_or(|(e, _, _)| extra < e) {
                    best = Some((extra, a, b));
                }
            }
        }
        match best {
            Some((extra, a, b)) if extra <= PASS || rs.len() > max => {
                rs[a] = union(rs[a], rs[b]);
                rs.swap_remove(b);
            }
            _ => return rs,
        }
    }
}

/// Anotação em curso.
struct Rec {
    ops: Vec<Op>,
    /// Só anota, não pinta.
    dry: bool,
}

/// Superfície de desenho em coordenadas lógicas.
pub struct Canvas {
    /// Onde se desenha: a tela toda ou, com recorte, só a área recortada.
    pub pm: Pixmap,
    pub scale: f32,
    /// Tamanho lógico.
    pub w: f32,
    pub h: f32,
    /// Com recorte (redesenho parcial): a imagem inteira guardada e a posição,
    /// em pixels, da área recortada que está em `pm`.
    /// As imagens de fora, da mais externa para a mais interna (a inteira, depois
    /// a da região do redesenho parcial…), com a posição e o miolo de cada uma.
    /// The surfaces outside the regions entered (`push`): `None` in GPU mode, where a
    /// region is only a smaller box on the same (clear) surface.
    saved: Vec<(Option<Pixmap>, (i32, i32), [i32; 4])>,
    off: (i32, i32),
    region_on: bool,
    clip_on: bool,
    empty_region: bool,
    /// Recorte pedido pelo app (áreas com rolagem) e o do redesenho parcial;
    /// vale a interseção dos dois.
    user_clip: Option<[i32; 4]>,
    region: Option<[i32; 4]>,
    /// A parte de `pm` que volta para a imagem (o recorte de verdade); `pm` tem
    /// uma folga em volta, porque traços finos na beirada de uma superfície
    /// saem diferentes do que sairiam no meio dela.
    inner: [i32; 4],
    /// O recorte não deixa nada à vista: nenhum desenho pinta.
    empty: bool,
    rec: Option<Rec>,
    /// GPU mode (PLANO, Fase 27.5): rectangles and letters listed for the GPU.
    gpu: Option<Box<crate::gpu::GpuRec>>,
    /// A picture that will not change any more (`freeze`): its number and pixels, for the
    /// GPU to keep it.
    stable: Option<(u64, std::rc::Rc<Vec<u8>>)>,
    /// Aparência escura numa janela de app: o texto quase preto vira claro e os
    /// fundos cinza-claros opacos (escritos fixos nos apps) viram escuros. Os ícones
    /// e as imagens ficam como são.
    pub dark_remap: bool,
}

/// Luminância simples (0 a 1) e quanto a cor é colorida.
fn lum_sat(c: Color) -> (f32, f32) {
    let (r, g, b) = (c.red(), c.green(), c.blue());
    let l = 0.3 * r + 0.59 * g + 0.11 * b;
    let sat = r.max(g).max(b) - r.min(g).min(b);
    (l, sat)
}

/// a·b/255 arredondado, só com inteiros.
#[inline]
fn mul255(a: u32, b: u32) -> u32 {
    let x = a * b + 128;
    (x + (x >> 8)) >> 8
}

/// Compõe uma linha de pixels pré-multiplicados (`src` sobre `dst`).
#[inline]
fn blend_row(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        match s[3] {
            0 => {}
            255 => d.copy_from_slice(s),
            a => {
                let inv = 255 - a as u32;
                for k in 0..4 {
                    d[k] = (s[k] as u32 + mul255(d[k] as u32, inv)) as u8;
                }
            }
        }
    }
}

/// Cor como RGBA pré-multiplicado em bytes.
fn premul(c: Color) -> [u8; 4] {
    let c = c.premultiply().to_color_u8();
    [c.red(), c.green(), c.blue(), c.alpha()]
}

/// Copia um retângulo de pixels entre pixmaps (`w`×`h` a partir das origens dadas).
fn copy_px(src: &Pixmap, sx: i32, sy: i32, dst: &mut Pixmap, dx: i32, dy: i32, w: i32, h: i32) {
    let (sw, dw) = (src.width() as usize, dst.width() as usize);
    let n = w as usize * 4;
    let s = src.data();
    let d = dst.data_mut();
    for y in 0..h as usize {
        let si = ((sy as usize + y) * sw + sx as usize) * 4;
        let di = ((dy as usize + y) * dw + dx as usize) * 4;
        d[di..di + n].copy_from_slice(&s[si..si + n]);
    }
}

type MetalKey = (i32, i32, i32, i32, i32, u32, u32, [(u32, u32, u32, u32); 2]);

thread_local! {
    /// Faixas de metal escovado já calculadas (ver `brushed_metal`).
    static METAL: std::cell::RefCell<Vec<(MetalKey, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Bytes das faixas de metal guardadas (para medir a memória).
pub fn metal_bytes() -> (usize, usize) {
    METAL.with(|m| (m.borrow().len(), m.borrow().iter().map(|(_, v)| v.len()).sum()))
}

impl Canvas {
    pub fn new(w: f32, h: f32, scale: f32) -> Option<Self> {
        let pw = (w * scale).ceil().max(1.0) as u32;
        let ph = (h * scale).ceil().max(1.0) as u32;
        Some(Self { pm: Pixmap::new(pw, ph)?, scale, w, h, saved: Vec::new(), off: (0, 0), region_on: false, clip_on: false, empty_region: false, user_clip: None, region: None, inner: [0, 0, pw as i32, ph as i32], empty: false, rec: None, gpu: None, stable: None, dark_remap: false })
    }

    /// Cor de texto no modo escuro: o preto e os cinzas escuros clareiam (as cores vivas
    /// e o texto já claro ficam).
    pub fn remap_ink(&self, c: Color) -> Color {
        if !self.dark_remap {
            return c;
        }
        let (l, sat) = lum_sat(c);
        if sat > 0.25 {
            return c;
        }
        let v = if l < 0.3 {
            232
        } else if l < 0.55 {
            (200.0 - (l - 0.3) * 120.0) as u8
        } else if l < 0.72 {
            150
        } else {
            return c;
        };
        rgba(v, v, v.saturating_add(4), (c.alpha() * 255.0) as u8)
    }

    /// Fundo no modo escuro: cinza-claro ou branco opaco vira grafite (o mais claro
    /// fica o mais escuro, como numa inversão).
    fn remap_paint<'a>(&self, p: &Paint<'a>) -> Option<Paint<'a>> {
        if !self.dark_remap {
            return None;
        }
        let tiny_skia::Shader::SolidColor(c) = p.shader else { return None };
        let d = dark_grey(c).filter(|_| lum_sat(c).0 >= 0.78)?;
        let mut q = p.clone();
        q.shader = tiny_skia::Shader::SolidColor(d);
        Some(q)
    }

    /// Limita o desenho a um retângulo em pixels físicos (`None` = a tela toda).
    /// Enquanto houver recorte, desenha-se numa superfície do tamanho dele (com
    /// os pixels atuais) que volta para a imagem ao tirar o recorte: o resultado
    /// é idêntico ao de redesenhar tudo, gastando só com a área recortada.
    /// Vale dentro da região do redesenho parcial (`set_region`), se houver.
    pub fn set_clip(&mut self, r: Option<[i32; 4]>) {
        self.gpu_flush();
        if self.clip_on {
            self.pop();
            self.clip_on = false;
        }
        self.user_clip = r;
        self.empty = self.empty_region;
        if self.empty || self.rec.as_ref().is_some_and(|r| r.dry) {
            return;
        }
        if let Some(r) = r {
            if self.push(r) {
                self.clip_on = true;
            } else {
                self.empty = true;
            }
        }
    }

    /// Região do redesenho parcial (o kit): só ela é pintada.
    pub fn set_region(&mut self, r: Option<[i32; 4]>) {
        self.gpu_flush();
        if self.clip_on {
            self.pop();
            self.clip_on = false;
        }
        if self.region_on {
            self.pop();
            self.region_on = false;
        }
        self.region = r;
        self.empty_region = false;
        if !self.rec.as_ref().is_some_and(|r| r.dry) {
            if let Some(r) = r {
                if self.push(r) {
                    self.region_on = true;
                } else {
                    self.empty_region = true;
                }
            }
        }
        self.set_clip(self.user_clip);
    }

    /// Entra numa superfície só com `r` (mais uma folga). `false`: nada à vista.
    fn push(&mut self, r: [i32; 4]) -> bool {
        let [x0, y0, x1, y1] = inter(r, self.inner);
        if x0 >= x1 || y0 >= y1 {
            return false;
        }
        // GPU mode: the surface is clear (what the CPU paints between two GPU commands is
        // cut out and cleared by `gpu_flush`, which keeps only the part inside the region):
        // no surface of the region's size (at 4K, tens of MB made and zeroed per region).
        if self.gpu.is_some() {
            self.saved.push((None, self.off, self.inner));
            self.inner = [x0, y0, x1, y1];
            return true;
        }
        const PAD: i32 = 3;
        let (ox, oy) = self.off;
        let (pw, ph) = (self.pm.width() as i32, self.pm.height() as i32);
        let [px0, py0, px1, py1] = [(x0 - PAD).max(ox), (y0 - PAD).max(oy), (x1 + PAD).min(ox + pw), (y1 + PAD).min(oy + ph)];
        let Some(mut sub) = Pixmap::new((px1 - px0) as u32, (py1 - py0) as u32) else { return false };
        // In GPU mode the pixels are only what the CPU paints between two GPU commands, cut
        // out (and cleared) by `gpu_flush` before each one: the surface is clear, and copying
        // it was 32 MB twice for each region of a 4K window.
        if self.gpu.is_none() {
            copy_px(&self.pm, px0 - ox, py0 - oy, &mut sub, 0, 0, px1 - px0, py1 - py0);
        }
        self.saved.push((Some(std::mem::replace(&mut self.pm, sub)), self.off, self.inner));
        self.off = (px0, py0);
        self.inner = [x0, y0, x1, y1];
        true
    }

    /// Sai da superfície recortada: o miolo dela volta para a de fora.
    fn pop(&mut self) {
        if self.saved.is_empty() {
            return;
        }
        if self.gpu.is_some() {
            // What the CPU painted here goes to the list first (the surface is clear then).
            self.gpu_flush();
        }
        let Some((pm, off, inner)) = self.saved.pop() else { return };
        let Some(mut pm) = pm else {
            self.off = off;
            self.inner = inner;
            return;
        };
        let [x0, y0, x1, y1] = self.inner;
        if self.gpu.is_none() {
            copy_px(&self.pm, x0 - self.off.0, y0 - self.off.1, &mut pm, x0 - off.0, y0 - off.1, x1 - x0, y1 - y0);
        }
        self.pm = pm;
        self.off = off;
        self.inner = inner;
    }

    fn apply_clip(&mut self) {
        self.set_region(self.region);
    }

    fn base(&self) -> &Pixmap {
        self.saved.iter().find_map(|s| s.0.as_ref()).unwrap_or(&self.pm)
    }

    /// Prepara um canvas de rascunho que vai ser copiado para este em (x, y):
    /// só anotando, ele também só anota; com recorte, pinta só a parte à vista.
    /// Only noting what would be drawn (the first pass of a frame): nothing is painted.
    pub fn is_dry(&self) -> bool {
        self.rec.as_ref().is_some_and(|r| r.dry)
    }

    pub fn begin_sub(&self, sc: &mut Canvas, x: f32, y: f32) {
        if let Some(rec) = &self.rec {
            sc.start_record(rec.dry);
        }
        if self.rec.as_ref().is_some_and(|r| r.dry) {
        } else if !self.saved.is_empty() || self.empty {
            let (ox, oy) = ((x * self.scale).round() as i32, (y * self.scale).round() as i32);
            let b = self.bounds();
            sc.set_region(Some([b[0] - ox, b[1] - oy, b[2] - ox, b[3] - oy]));
        } else {
            sc.set_region(None);
        }
    }

    /// Copia o rascunho preparado com `begin_sub` para (x, y).
    pub fn end_sub(&mut self, sc: &mut Canvas, x: f32, y: f32) {
        if sc.recording() {
            // As operações do rascunho entram na lista deste, no lugar onde ele
            // é copiado: muda só uma linha dele, repinta só essa linha.
            let ops = sc.take_record();
            let s = self.scale;
            let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
            let sb = [ox, oy, ox + sc.px_width() as i32, oy + sc.px_height() as i32];
            let mut skip = self.empty;
            for o in ops {
                let r = inter([o.rect[0] + ox, o.rect[1] + oy, o.rect[2] + ox, o.rect[3] + oy], sb);
                let mut k = Fp(o.key);
                k.rect(sb);
                skip |= self.note(r, k.finish());
            }
            sc.set_region(None);
            if !skip {
                self.blit_canvas(sc, ox, oy);
            }
            return;
        }
        sc.set_region(None);
        self.draw_canvas(sc, x, y);
    }

    /// O recorte pedido pelo app (para guardar e devolver).
    pub fn clip(&self) -> Option<[i32; 4]> {
        self.user_clip
    }

    /// Começa a anotar as operações. `dry`: só anota, sem pintar nada.
    pub fn start_record(&mut self, dry: bool) {
        let cap = self.rec.as_ref().map_or(256, |r| r.ops.capacity());
        self.rec = Some(Rec { ops: Vec::with_capacity(cap), dry });
        self.apply_clip();
    }

    /// Starts GPU mode (PLANO, Fase 27.5): from here on, solid rectangles and letters are
    /// listed for the GPU and the rest is cut out, in order, as pictures (`take_gpu`). The
    /// canvas has to be clear (transparent).
    pub fn start_gpu(&mut self) {
        self.set_clip(None);
        self.set_region(None);
        self.pm.fill(Color::TRANSPARENT);
        self.start_gpu_clean();
    }

    /// GPU mode on a canvas that is already clear (only ever painted in GPU mode: every
    /// `take_gpu` leaves it clear), keeping the clip and the region.
    pub fn start_gpu_clean(&mut self) {
        self.gpu = Some(Box::default());
        // Every drawing notes where it paints (as in the partial redraw): that is how the
        // part painted on the CPU is known.
        self.rec = Some(Rec { ops: Vec::new(), dry: false });
        self.apply_clip();
    }

    /// Ends GPU mode and gives the list of commands.
    pub fn take_gpu(&mut self) -> Vec<crate::gpu::GCmd> {
        self.gpu_flush();
        let g = self.gpu.take();
        self.rec = None;
        self.apply_clip();
        g.map(|g| g.cmds).unwrap_or_default()
    }

    /// The pixels of a canvas in GPU mode (its list played on the CPU, then what is still
    /// painted in it on top), as a canvas of its own.
    pub fn flattened(&self) -> Option<Canvas> {
        let mut c = Canvas::new(self.w, self.h, self.scale)?;
        if let Some(g) = &self.gpu {
            crate::gpu::replay(&g.cmds, &mut c.pm);
        }
        let base = self.base();
        if base.width() == c.pm.width() && base.height() == c.pm.height() {
            blend_row(c.pm.data_mut(), base.data());
        }
        Some(c)
    }

    /// This picture will not change any more: in GPU mode, drawing it (`draw_canvas`) lets
    /// the GPU keep it and send it only once.
    pub fn freeze(&mut self) {
        let id = crate::gpu::new_picture_id();
        self.stable = Some((id, std::rc::Rc::new(self.data().to_vec())));
    }

    /// In GPU mode?
    #[inline]
    pub fn gpu_on(&self) -> bool {
        self.gpu.is_some()
    }

    /// Where the drawing is now, to fade what is drawn after it (`fade_since`).
    pub fn fade_mark(&mut self) -> FadeMark {
        if self.gpu.is_some() {
            self.gpu_flush();
        }
        FadeMark { cmds: self.gpu.as_ref().map_or(0, |g| g.cmds.len()), ops: self.rec.as_ref().map_or(0, |r| r.ops.len()) }
    }

    /// What was drawn since `mark` (`fade_mark`) shows times `a`, 0 to 1 — a group that fades
    /// in or out as one (the controls over a video), done by the GPU: the colors of the
    /// shapes, rectangles and letters times `a`, and the pictures kept by the GPU drawn as
    /// sprites with that alpha. A picture painted on the CPU in the group shows whole, and so
    /// does the whole group on the CPU. The notes of the drawings (what tells the frames
    /// apart) take `a` along, so the window paints the group again at each step of the fade.
    pub fn fade_since(&mut self, mark: FadeMark, a: f32) {
        use crate::gpu::{GCmd, GFill};
        let a = a.clamp(0.0, 1.0);
        if a >= 1.0 {
            return;
        }
        if let Some(rec) = &mut self.rec {
            for op in rec.ops.iter_mut().skip(mark.ops) {
                let mut h = Fp(op.key);
                h.f(a);
                op.key = h.finish();
            }
        }
        if self.gpu.is_none() {
            return;
        }
        self.gpu_flush();
        let Some(g) = &mut self.gpu else { return };
        let times = |c: &mut [f32; 4]| c.iter_mut().for_each(|v| *v *= a);
        for cmd in g.cmds.iter_mut().skip(mark.cmds) {
            match cmd {
                GCmd::Rect { color, .. } | GCmd::Glyph { color, .. } => times(color),
                GCmd::Sprite { alpha, .. } => *alpha *= a,
                GCmd::Shape(sh) => match &mut sh.fill {
                    GFill::Solid(c) => times(c),
                    GFill::Linear(_, stops) | GFill::Radial(_, stops) => stops.iter_mut().for_each(|(_, c)| times(c)),
                },
                GCmd::Cached { x, y, w, h, id, data, clip } => {
                    let dst = [*x as f32, *y as f32, (*x + *w as i32) as f32, (*y + *h as i32) as f32];
                    *cmd = GCmd::Sprite { dst, w: *w, h: *h, id: *id, data: data.clone(), clip: *clip, alpha: a };
                }
                GCmd::Image { .. } | GCmd::Clear { .. } | GCmd::Mask { .. } => {}
            }
        }
    }

    /// Before a GPU command: what was painted on the CPU goes in the list first. Gives the
    /// crop (pixels of the whole canvas), or `None` when nothing shows.
    pub fn gpu_begin(&mut self) -> Option<[i32; 4]> {
        if self.empty {
            return None;
        }
        self.gpu_flush();
        Some(self.inner)
    }

    /// GPU mode: the list of a scratch canvas (`take_gpu`) painted with its top left at
    /// (`x`, `y`) points, cropped to its `w`×`h` points and to what shows here.
    pub fn embed_gpu(&mut self, cmds: Vec<crate::gpu::GCmd>, x: f32, y: f32, w: f32, h: f32) {
        let Some(clip) = self.gpu_begin() else { return };
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let clip = inter(clip, [ox, oy, ox + (w * s).round() as i32, oy + (h * s).round() as i32]);
        if is_empty(clip) {
            return;
        }
        // A list that needs a canvas of its own (a mask): played on one, as a picture.
        if crate::gpu::needs_own_canvas(&cmds) {
            let (pw, ph) = (((w * s).ceil() as u32).max(1), ((h * s).ceil() as u32).max(1));
            let Some(mut pm) = Pixmap::new(pw, ph) else { return };
            if crate::audit::on() {
                crate::audit::painted_on_cpu([ox, oy, ox + pw as i32, oy + ph as i32]);
            }
            crate::gpu::replay(&cmds, &mut pm);
            let (id, data) = kept_picture(pm.data(), pw, ph);
            if let Some(g) = &mut self.gpu {
                g.cmds.push(crate::gpu::GCmd::Cached { x: ox, y: oy, w: pw, h: ph, id, data: crate::gpu::Pic::Vec(data), clip });
            }
            return;
        }
        if let Some(g) = &mut self.gpu {
            g.cmds.extend(cmds.into_iter().filter_map(|c| crate::gpu::moved(c, ox, oy, clip)));
        }
    }

    pub fn gpu_push_all(&mut self, v: Vec<crate::gpu::GCmd>) {
        if let Some(g) = &mut self.gpu {
            g.cmds.extend(v);
        }
    }

    /// GPU mode: a rounded rectangle, circle or oval (made a moment ago by `rrect4`,
    /// `circle`, `oval`) filled (`width` 0) or outlined, with a solid color or a linear or
    /// radial gradient, goes in the list as a shape the GPU draws by its distance; the CPU
    /// paints nothing. `true` = listed. Anything else (other paths, patterns, other blend
    /// modes, more than 8 stops) is painted on the CPU as before.
    fn gpu_shape(&mut self, p: &Path, paint: &Paint, width: f32) -> bool {
        self.gpu_shape_in(p, paint, width, None)
    }

    /// `gpu_shape`, only what falls inside `within` (a rounded rectangle or an oval, or it
    /// is not done: `false`).
    fn gpu_shape_in(&mut self, p: &Path, paint: &Paint, width: f32, within: Option<&Path>) -> bool {
        if self.gpu.is_none() || self.empty || paint.blend_mode != tiny_skia::BlendMode::SourceOver {
            return false;
        }
        let Some(geo) = recall_shape(p) else { return false };
        let k = self.scale;
        let within = match within {
            None => None,
            Some(w) => {
                let (r, radii, oval) = match recall_shape(w) {
                    Some(ShapeGeo::RRect(r, c)) => (r, c, false),
                    Some(ShapeGeo::Oval(r)) => (r, [0.0; 4], true),
                    None => return false,
                };
                Some(std::rc::Rc::new(crate::gpu::Within { rect: [r[0] * k, r[1] * k, (r[0] + r[2]) * k, (r[1] + r[3]) * k], radii: radii.map(|v| v * k), oval, path: w.clone() }))
            }
        };
        let fill = match &paint.shader {
            Shader::SolidColor(c) => crate::gpu::GFill::Solid(crate::gpu::premul_f(*c)),
            Shader::LinearGradient(_) => match recall_linear(&paint.shader) {
                Some((g, stops)) if stops.len() <= 8 => crate::gpu::GFill::Linear([g[0] * k, g[1] * k, g[2] * k, g[3] * k], stops.iter().map(|(t, c)| (*t, [c.red(), c.green(), c.blue(), c.alpha()])).collect()),
                _ => return false,
            },
            Shader::RadialGradient(_) => match recall_radial(&paint.shader) {
                Some((g, stops)) if stops.len() <= 8 => crate::gpu::GFill::Radial([g[0] * k, g[1] * k, g[2] * k, 0.0], stops.iter().map(|(t, c)| (*t, [c.red(), c.green(), c.blue(), c.alpha()])).collect()),
                _ => return false,
            },
            _ => return false,
        };
        // The paint for the CPU, if the list is played there (no borrowed picture in it).
        let shader: Shader<'static> = match &paint.shader {
            Shader::SolidColor(c) => Shader::SolidColor(*c),
            Shader::LinearGradient(g) => Shader::LinearGradient(g.clone()),
            Shader::RadialGradient(g) => Shader::RadialGradient(g.clone()),
            _ => return false,
        };
        let mut owned = Paint::default();
        owned.shader = shader;
        owned.blend_mode = paint.blend_mode;
        owned.anti_alias = paint.anti_alias;
        owned.colorspace = paint.colorspace;
        owned.force_hq_pipeline = paint.force_hq_pipeline;
        let (rect, radii, oval) = match geo {
            ShapeGeo::RRect(r, c) => (r, c, false),
            ShapeGeo::Oval(r) => (r, [0.0; 4], true),
        };
        let pad = width / 2.0 + 1.0;
        if !self.visible(rect[0] - pad, rect[1] - pad, rect[2] + 2.0 * pad, rect[3] + 2.0 * pad) {
            return true;
        }
        let Some(clip) = self.gpu_begin() else { return true };
        let rect = [rect[0] * k, rect[1] * k, (rect[0] + rect[2]) * k, (rect[1] + rect[3]) * k];
        if let Some(g) = &mut self.gpu {
            g.cmds.push(crate::gpu::GCmd::Shape(Box::new(crate::gpu::ShapeCmd {
                rect,
                radii: radii.map(|r| r * k),
                oval,
                stroke: width * k,
                fill,
                clip,
                path: p.clone(),
                paint: owned,
                scale: k,
                mesh: None,
                within,
                blur: 0.0,
                segs: None,
            })));
        }
        true
    }

    /// GPU mode: any path (not a rounded box nor an oval) filled with a solid color or a
    /// gradient goes in the list as a free shape (`ShapeCmd::segs`): its edges, flattened
    /// into segments, which the GPU walks for each pixel — the CPU paints nothing. `true` =
    /// listed. Too many segments or too big (the cost grows with both): `false`.
    fn gpu_path(&mut self, p: &Path, paint: &Paint, rule: FillRule, within: Option<&Path>) -> bool {
        if self.gpu.is_none() || self.empty || paint.blend_mode != tiny_skia::BlendMode::SourceOver {
            return false;
        }
        let k = self.scale;
        let b = p.bounds();
        if !self.visible(b.left() - 1.0, b.top() - 1.0, b.width() + 2.0, b.height() + 2.0) {
            return true;
        }
        let (bw, bh) = (b.width() * k, b.height() * k);
        if bw > crate::gpu::MAX_SEG_SPAN || bh > crate::gpu::MAX_SEG_SPAN {
            return false;
        }
        let within = match within {
            None => None,
            Some(w) => {
                let (r, radii, oval) = match recall_shape(w) {
                    Some(ShapeGeo::RRect(r, c)) => (r, c, false),
                    Some(ShapeGeo::Oval(r)) => (r, [0.0; 4], true),
                    None => return false,
                };
                Some(std::rc::Rc::new(crate::gpu::Within { rect: [r[0] * k, r[1] * k, (r[0] + r[2]) * k, (r[1] + r[3]) * k], radii: radii.map(|v| v * k), oval, path: w.clone() }))
            }
        };
        let Some((fill, owned)) = gpu_fill(paint, k) else { return false };
        let segs = flatten(p, k);
        // What each pixel costs is a walk over all the segments: a big shape with many of
        // them stays painted once on the CPU (`gpu_small`) or as before.
        if segs.is_empty() || segs.len() > crate::gpu::MAX_SEGS || (bw + 3.0) * (bh + 3.0) * segs.len() as f32 > 64.0e6 {
            return false;
        }
        let origin = [(b.left() * k).floor() - 2.0, (b.top() * k).floor() - 2.0];
        let Some(sg) = crate::gpu::Segs::new(&segs, origin, rule == FillRule::EvenOdd) else { return false };
        let Some(clip) = self.gpu_begin() else { return true };
        if let Some(g) = &mut self.gpu {
            g.cmds.push(crate::gpu::GCmd::Shape(Box::new(crate::gpu::ShapeCmd {
                rect: [origin[0], origin[1], b.right() * k, b.bottom() * k],
                radii: [0.0; 4],
                oval: false,
                stroke: 0.0,
                fill,
                clip,
                path: p.clone(),
                paint: owned,
                scale: k,
                mesh: None,
                within,
                blur: 0.0,
                segs: Some(std::rc::Rc::new(sg)),
            })));
        }
        true
    }

    /// GPU mode: the outline of `p` drawn with `stroke` as a free shape (the shape tiny-skia
    /// fills for it). `false`: not listed.
    fn gpu_outline(&mut self, p: &Path, paint: &Paint, stroke: &Stroke) -> bool {
        if self.gpu.is_none() || self.empty || stroke.width <= 0.0 {
            return false;
        }
        let Some(o) = p.stroke(stroke, self.scale) else { return false };
        let n = self.gpu.as_ref().map_or(0, |g| g.cmds.len());
        if !self.gpu_path(&o, paint, FillRule::Winding, None) {
            return false;
        }
        // Played on the CPU: the stroke as it is (thin lines are drawn as hairlines there).
        if let Some(g) = &mut self.gpu {
            if g.cmds.len() > n {
                if let Some(crate::gpu::GCmd::Shape(sh)) = g.cmds.last_mut() {
                    if let Some(sg) = sh.segs.as_mut().and_then(std::rc::Rc::get_mut) {
                        sg.cpu_stroke = Some(stroke.clone());
                        sh.path = p.clone();
                    }
                }
            }
        }
        true
    }

    /// Fills the band between two lines of points (`top` left to right, `bottom` under it at
    /// the same x, as many points; points): in GPU mode as quads the GPU fills (smoothed
    /// at the top and bottom), else `exact` (the band as a path; the points joined if None).
    pub fn fill_strip(&mut self, top: &[(f32, f32)], bottom: &[(f32, f32)], exact: Option<Path>, paint: &Paint) {
        let mut pb = PathBuilder::new();
        let Some(&(x0, y0)) = top.first() else { return };
        pb.move_to(x0, y0);
        for &(x, y) in top.iter().skip(1).chain(bottom.iter().rev()) {
            pb.line_to(x, y);
        }
        pb.close();
        let Some(joined) = pb.finish() else { return };
        let path = exact.unwrap_or(joined);
        if self.gpu.is_some() && !self.empty && top.len() == bottom.len() && top.len() >= 2 && paint.blend_mode == tiny_skia::BlendMode::SourceOver {
            let mapped = self.remap_paint(paint);
            let paint = mapped.as_ref().unwrap_or(paint);
            let k = self.scale;
            let fill = match &paint.shader {
                Shader::SolidColor(c) => Some(crate::gpu::GFill::Solid(crate::gpu::premul_f(*c))),
                Shader::LinearGradient(_) => recall_linear(&paint.shader).filter(|(_, st)| st.len() <= 8).map(|(g, stops)| crate::gpu::GFill::Linear([g[0] * k, g[1] * k, g[2] * k, g[3] * k], stops.iter().map(|(t, c)| (*t, [c.red(), c.green(), c.blue(), c.alpha()])).collect())),
                Shader::RadialGradient(_) => recall_radial(&paint.shader).filter(|(_, st)| st.len() <= 8).map(|(g, stops)| crate::gpu::GFill::Radial([g[0] * k, g[1] * k, g[2] * k, 0.0], stops.iter().map(|(t, c)| (*t, [c.red(), c.green(), c.blue(), c.alpha()])).collect())),
                _ => None,
            };
            let shader: Option<Shader<'static>> = match &paint.shader {
                Shader::SolidColor(c) => Some(Shader::SolidColor(*c)),
                Shader::LinearGradient(g) => Some(Shader::LinearGradient(g.clone())),
                Shader::RadialGradient(g) => Some(Shader::RadialGradient(g.clone())),
                _ => None,
            };
            if let (Some(fill), Some(shader)) = (fill, shader) {
                let b = path.bounds();
                if !self.visible(b.left(), b.top(), b.width(), b.height()) {
                    return;
                }
                let Some(clip) = self.gpu_begin() else { return };
                let mut owned = Paint::default();
                owned.shader = shader;
                owned.anti_alias = paint.anti_alias;
                let quads: Vec<[f32; 8]> = top.windows(2).zip(bottom.windows(2)).map(|(t, b)| [t[0].0 * k, t[0].1 * k, t[1].0 * k, t[1].1 * k, b[0].0 * k, b[0].1 * k, b[1].0 * k, b[1].1 * k]).collect();
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Shape(Box::new(crate::gpu::ShapeCmd {
                        rect: [b.left() * k, b.top() * k, b.right() * k, b.bottom() * k],
                        radii: [0.0; 4],
                        oval: false,
                        stroke: 0.0,
                        fill,
                        clip,
                        path,
                        paint: owned,
                        scale: k,
                        mesh: Some(std::rc::Rc::new(quads)),
                        within: None,
                        blur: 0.0,
                        segs: None,
                    })));
                }
                return;
            }
        }
        self.fill(Some(path), paint);
    }

    /// GPU mode: a rectangle of one color in pixels (cropped). `true` = listed.
    fn gpu_rect(&mut self, r: [i32; 4], c: Color) -> bool {
        if self.gpu.is_none() {
            return false;
        }
        if c.alpha() <= 0.0 {
            return true;
        }
        let Some(clip) = self.gpu_begin() else { return true };
        let r = inter(r, clip);
        if !is_empty(r) {
            let color = crate::gpu::premul_f(c);
            if let Some(g) = &mut self.gpu {
                g.cmds.push(crate::gpu::GCmd::Rect { r, color });
            }
        }
        true
    }

    /// A rectangle on whole pixels with a vertical or horizontal linear gradient: each row (or
    /// column) has one color, worked out once (tiny-skia works out every pixel). In GPU mode
    /// the rows go in the list as rectangles. `false`: not this case.
    fn grad_rows(&mut self, x: f32, y: f32, w: f32, h: f32, paint: &Paint) -> bool {
        if !matches!(paint.shader, Shader::LinearGradient(_)) || paint.blend_mode != tiny_skia::BlendMode::SourceOver {
            return false;
        }
        let s = self.scale;
        let e = [x * s, y * s, (x + w) * s, (y + h) * s];
        if paint.anti_alias && !e.iter().all(|v| (v - v.round()).abs() < 0.001) {
            return false;
        }
        let Some((p, stops)) = recall_linear(&paint.shader) else { return false };
        if stops.is_empty() {
            return false;
        }
        let vertical = p[0] == p[2] && p[1] != p[3];
        let horizontal = p[1] == p[3] && p[0] != p[2];
        if !vertical && !horizontal {
            return false;
        }
        let r = e.map(|v| v.round() as i32);
        // Where it can paint: the crop (GPU) or the pixels at hand (CPU).
        let area = if self.gpu.is_some() {
            match self.gpu_begin() {
                Some(c) => c,
                None => return true,
            }
        } else {
            inter(self.bounds(), self.inner)
        };
        let r = inter(r, area);
        if is_empty(r) {
            return true;
        }
        let (a0, a1, lo, hi) = if vertical { (p[1], p[3], r[1], r[3]) } else { (p[0], p[2], r[0], r[2]) };
        let color = |at: i32| grad_at(&stops, ((at as f32 + 0.5) / s - a0) / (a1 - a0));
        let mut at = lo;
        while at < hi {
            let c = color(at);
            // Rows of the same color go together.
            let mut end = at + 1;
            while end < hi && color(end) == c {
                end += 1;
            }
            let band = if vertical { [r[0], at, r[2], end] } else { [at, r[1], end, r[3]] };
            if self.gpu.is_some() {
                self.gpu_rect(band, c);
            } else {
                self.blend_band(band, c);
            }
            at = end;
        }
        true
    }

    /// Paints a band of one color over what is there (pixels of the whole image, inside
    /// `bounds`).
    fn blend_band(&mut self, r: [i32; 4], c: Color) {
        let n = ((r[2] - r[0]) * 4) as usize;
        if n == 0 || c.alpha() <= 0.0 {
            return;
        }
        let row = premul(c).repeat(n / 4);
        for yy in r[1]..r[3] {
            let i = self.idx(r[0], yy);
            let dst = &mut self.pm.data_mut()[i..i + n];
            if row[3] == 255 {
                dst.copy_from_slice(&row);
            } else {
                blend_row(dst, &row);
            }
        }
    }

    /// GPU mode: a rectangle of one color with edges between pixels, smoothed as the CPU
    /// does (the edge pixels take the part of them it covers): the whole pixels inside, and
    /// strips of lighter color around. `false`: too thin, painted on the CPU.
    fn gpu_rect_aa(&mut self, e: [f32; 4], c: Color) -> bool {
        // Scaled, tiny-skia fills the rectangle as a path, smoothed with 4 samples per pixel:
        // its edges fall on quarters of a pixel (at scale 1 it covers them exactly).
        let q = if self.scale == 1.0 { e } else { e.map(|v| (v * 4.0).round() / 4.0) };
        let [x0, y0, x1, y1] = q;
        let (ix0, iy0, ix1, iy1) = (x0.ceil(), y0.ceil(), x1.floor(), y1.floor());
        if ix1 < ix0 || iy1 < iy0 {
            return false;
        }
        let cov = |k: f32| {
            let mut c2 = c;
            c2.set_alpha(c.alpha() * k);
            c2
        };
        let (l, r, t, b) = (ix0 - x0, x1 - ix1, iy0 - y0, y1 - iy1);
        let (ix0i, iy0i, ix1i, iy1i) = (ix0 as i32, iy0 as i32, ix1 as i32, iy1 as i32);
        let mut parts: Vec<([i32; 4], f32)> = Vec::with_capacity(9);
        parts.push(([ix0i, iy0i, ix1i, iy1i], 1.0));
        if l > 0.001 {
            parts.push(([ix0i - 1, iy0i, ix0i, iy1i], l));
        }
        if r > 0.001 {
            parts.push(([ix1i, iy0i, ix1i + 1, iy1i], r));
        }
        if t > 0.001 {
            parts.push(([ix0i, iy0i - 1, ix1i, iy0i], t));
            if l > 0.001 {
                parts.push(([ix0i - 1, iy0i - 1, ix0i, iy0i], t * l));
            }
            if r > 0.001 {
                parts.push(([ix1i, iy0i - 1, ix1i + 1, iy0i], t * r));
            }
        }
        if b > 0.001 {
            parts.push(([ix0i, iy1i, ix1i, iy1i + 1], b));
            if l > 0.001 {
                parts.push(([ix0i - 1, iy1i, ix0i, iy1i + 1], b * l));
            }
            if r > 0.001 {
                parts.push(([ix1i, iy1i, ix1i + 1, iy1i + 1], b * r));
            }
        }
        for (rect, k) in parts {
            if rect[2] > rect[0] && rect[3] > rect[1] {
                self.gpu_rect(rect, cov(k));
            }
        }
        true
    }

    /// Cuts out, as a picture, what was painted on the CPU since the last GPU command (and
    /// clears it from the canvas, which stays transparent).
    fn gpu_flush(&mut self) {
        let Some(seg) = self.gpu.as_mut().and_then(|g| g.seg.take()) else { return };
        let (ox, oy) = self.off;
        let (pw, ph) = (self.pm.width() as i32, self.pm.height() as i32);
        let [x0, y0, x1, y1] = inter(inter(seg, self.inner), [ox, oy, ox + pw, oy + ph]);
        if x0 >= x1 || y0 >= y1 {
            // Nothing of it inside the region: only cleared.
            let [ax0, ay0, ax1, ay1] = inter(seg, [ox, oy, ox + pw, oy + ph]);
            if ax0 < ax1 && ay0 < ay1 {
                let stride = pw as usize * 4;
                let data = self.pm.data_mut();
                for y in ay0..ay1 {
                    let i = (y - oy) as usize * stride + (ax0 - ox) as usize * 4;
                    data[i..i + (ax1 - ax0) as usize * 4].fill(0);
                }
            }
            return;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let stride = pw as usize * 4;
        let data = self.pm.data_mut();
        let mut out = Vec::with_capacity(w * h * 4);
        let mut any = false;
        for y in 0..h {
            let i = (y0 - oy) as usize * stride + y * stride + (x0 - ox) as usize * 4;
            let row = &mut data[i..i + w * 4];
            any |= row.chunks_exact(4).any(|p| p[3] != 0);
            out.extend_from_slice(row);
            row.fill(0);
        }
        // What was painted outside the region (the surface is shared with it in GPU
        // mode) is cleared too: it does not show, and the surface stays clear.
        let [ax0, ay0, ax1, ay1] = inter(seg, [ox, oy, ox + pw, oy + ph]);
        if [ax0, ay0, ax1, ay1] != [x0, y0, x1, y1] && ax0 < ax1 && ay0 < ay1 {
            for y in ay0..ay1 {
                let i = (y - oy) as usize * stride + (ax0 - ox) as usize * 4;
                data[i..i + (ax1 - ax0) as usize * 4].fill(0);
            }
        }
        if any {
            if let Some(g) = &mut self.gpu {
                g.cmds.push(crate::gpu::GCmd::Image { x: x0, y: y0, w: w as u32, h: h as u32, data: out });
            }
        }
    }

    /// Está anotando as operações?
    pub fn recording(&self) -> bool {
        self.rec.is_some()
    }

    /// Para de anotar e devolve as operações do quadro.
    pub fn take_record(&mut self) -> Vec<Op> {
        let ops = self.rec.take().map(|r| r.ops).unwrap_or_default();
        self.apply_clip();
        ops
    }

    /// Retângulo lógico (com folga) em pixels da imagem inteira.
    pub fn px_box(&self, x: f32, y: f32, w: f32, h: f32, pad: f32) -> [i32; 4] {
        let s = self.scale;
        [((x - pad) * s).floor() as i32, ((y - pad) * s).floor() as i32, ((x + w + pad) * s).ceil() as i32, ((y + h + pad) * s).ceil() as i32]
    }

    /// Anota uma operação que pinta em `r` (pixels). Devolve `true` quando ela
    /// não deve ser pintada agora (só anotando, ou nada à vista).
    #[inline]
    pub fn note(&mut self, r: [i32; 4], key: u64) -> bool {
        if self.rec.is_some() {
            let full = [0, 0, self.px_width() as i32, self.px_height() as i32];
            let clip = self.user_clip.map_or(full, |c| inter(c, full));
            let b = inter(r, clip);
            if self.gpu.is_some() {
                // GPU mode: this drawing is painted on the CPU, here.
                if !self.empty {
                    // Far from what was painted on the CPU before (a thin line at the top of
                    // a window, another at the bottom): that goes in the list first, on its
                    // own. One box around both was most of a 4K window sent as a picture.
                    let wasteful = self.gpu.as_ref().and_then(|g| g.seg).is_some_and(|s| {
                        let area = |r: [i32; 4]| (r[2] - r[0]).max(0) as i64 * (r[3] - r[1]).max(0) as i64;
                        let u = [s[0].min(b[0]), s[1].min(b[1]), s[2].max(b[2]), s[3].max(b[3])];
                        area(u) > 2 * (area(s) + area(b)) + 64 * 64
                    });
                    if wasteful {
                        self.gpu_flush();
                    }
                    if crate::audit::on() {
                        crate::audit::painted_on_cpu(b);
                    }
                    // All of it (not only inside the clip): the surface is shared with the
                    // regions in GPU mode, so all it paints is cleared afterwards.
                    let all = inter(r, full);
                    if let Some(g) = &mut self.gpu {
                        g.touch(all);
                    }
                }
                return self.empty;
            }
            let rec = self.rec.as_mut().unwrap();
            if !is_empty(b) {
                // O mesmo desenho com outro recorte pinta outros pixels.
                let mut h = Fp(key);
                h.rect(clip);
                rec.ops.push(Op { rect: b, key: h.finish() });
            }
            if rec.dry {
                return true;
            }
        }
        self.empty
    }

    /// GPU mode: a small free drawing (the stroke of an icon, a little triangle, a shade cut
    /// by a curve) is painted once into a picture of its own, which the GPU keeps under the
    /// key of the drawing and places from then on — the same pixels the CPU would paint,
    /// painted only the first time. `draw` paints it with the transform given. False when
    /// this is not the case (no GPU, too big, a paint that cannot be told apart): the caller
    /// paints as before.
    fn gpu_small(&mut self, tag: u64, p: &Path, paint: &Paint, extra: f32, pad: f32, draw: impl FnOnce(&mut Pixmap, Transform)) -> bool {
        // Up to a strip as long as a field, or a square the size of a big icon.
        const MAX: i32 = 1024;
        const AREA: i32 = 128 * 128;
        if self.gpu.is_none() || self.empty || paint.blend_mode != tiny_skia::BlendMode::SourceOver {
            return false;
        }
        let b = p.bounds();
        let r = self.px_box(b.x(), b.y(), b.width(), b.height(), pad);
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if w <= 0 || h <= 0 || w > MAX || h > MAX || w * h > AREA {
            return false;
        }
        let mut k = Fp::new(0x5ea1 ^ tag);
        k.path(p);
        k.f(extra);
        k.f(self.scale);
        if !k.paint(paint) {
            return false;
        }
        let key = k.finish();
        if !self.path_visible(p, pad) {
            return true;
        }
        let kept = SMALL.with(|c| c.borrow().get(&key).cloned());
        let (id, pic) = match kept {
            Some(v) => v,
            None => {
                let Some(mut pm) = Pixmap::new(w as u32, h as u32) else { return false };
                if crate::audit::on() {
                    crate::audit::painted_on_cpu(r);
                }
                draw(&mut pm, Transform::from_scale(self.scale, self.scale).post_translate(-r[0] as f32, -r[1] as f32));
                let v = (crate::gpu::new_picture_id(), crate::gpu::Pic::Vec(std::rc::Rc::new(pm.take())));
                SMALL.with(|c| {
                    let mut c = c.borrow_mut();
                    // Drawings that move (a key each place) do not pile up for ever.
                    if c.len() >= 2048 {
                        c.clear();
                    }
                    c.insert(key, v.clone());
                });
                v
            }
        };
        let Some(clip) = self.gpu_begin() else { return true };
        if let Some(g) = &mut self.gpu {
            g.cmds.push(crate::gpu::GCmd::Cached { x: r[0], y: r[1], w: w as u32, h: h as u32, id, data: pic, clip });
        }
        true
    }

    fn note_path(&mut self, tag: u64, p: &Path, paint: &Paint, extra: f32, pad: f32) -> bool {
        if self.rec.is_none() {
            return self.empty;
        }
        let mut h = Fp::new(tag);
        h.path(p);
        h.f(extra);
        let key = if h.paint(paint) { h.finish() } else { unique_key() };
        let b = p.bounds();
        let r = self.px_box(b.x(), b.y(), b.width(), b.height(), pad);
        self.note(r, key)
    }

    /// Área em pixels (da imagem inteira) onde se pode desenhar.
    pub fn bounds(&self) -> [i32; 4] {
        if self.empty {
            return [0, 0, 0, 0];
        }
        let (ox, oy) = self.off;
        [ox, oy, ox + self.pm.width() as i32, oy + self.pm.height() as i32]
    }

    /// Posição, em pixels da imagem inteira, do pixel (0, 0) de `pm`.
    pub fn offset(&self) -> (i32, i32) {
        self.off
    }

    /// O retângulo lógico cai (ao menos em parte) dentro do recorte?
    pub fn visible(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        if self.empty {
            return false;
        }
        // Só anotando: vale o recorte do app (o que o quadro inteiro pintaria).
        let dry = self.rec.as_ref().is_some_and(|r| r.dry);
        let bounds = if dry {
            match self.user_clip {
                Some(c) => c,
                None => return true,
            }
        } else if self.saved.is_empty() {
            return true;
        } else {
            self.bounds()
        };
        let [x0, y0, x1, y1] = bounds;
        let s = self.scale;
        ((x * s).floor() as i32) < x1 && (((x + w) * s).ceil() as i32) > x0 && ((y * s).floor() as i32) < y1 && (((y + h) * s).ceil() as i32) > y0
    }

    fn path_visible(&self, p: &Path, pad: f32) -> bool {
        let b = p.bounds();
        self.visible(b.x() - pad, b.y() - pad, b.width() + pad * 2.0, b.height() + pad * 2.0)
    }

    /// Draws a picture that does not change (`id` names it: a new picture needs a new id),
    /// scaled by `f` with its corner at `(x, y)` points, not rounded to the pixel. On the GPU
    /// it is kept as a texture and moved and scaled there (sent once); on the CPU it is
    /// painted with smoothing. For what moves every frame of an animation.
    pub fn draw_sprite(&mut self, id: u64, img: tiny_skia::PixmapRef, data: &std::rc::Rc<Vec<u8>>, x: f32, y: f32, f: f32) {
        let k = self.scale;
        let dst = [x * k, y * k, x * k + img.width() as f32 * f, y * k + img.height() as f32 * f];
        if self.gpu.is_some() {
            if let Some(clip) = self.gpu_begin() {
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Sprite { dst, w: img.width(), h: img.height(), id, data: crate::gpu::Pic::Vec(data.clone()), clip, alpha: 1.0 });
                }
            }
            return;
        }
        // Being noted: the id stands for the pixels (a picture never changes under its id),
        // so megabytes of them are not read every frame.
        if self.rec.is_some() || self.empty {
            let mut h = Fp::new(9917);
            for v in dst {
                h.f(v);
            }
            h.u(id);
            h.u(img.width() as u64);
            h.u(img.height() as u64);
            let r = [dst[0].floor() as i32 - 1, dst[1].floor() as i32 - 1, dst[2].ceil() as i32 + 1, dst[3].ceil() as i32 + 1];
            if self.note(r, h.finish()) {
                return;
            }
        }
        let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
        let t = Transform::from_scale(f, f).post_translate(dst[0] - self.off.0 as f32, dst[1] - self.off.1 as f32);
        self.pm.draw_pixmap(0, 0, img, &paint, t, None);
    }

    /// Desenha um pixmap com uma transformação em pixels da imagem inteira.
    pub fn draw_pixmap_t(&mut self, img: tiny_skia::PixmapRef, paint: &PixmapPaint, t: Transform) {
        // GPU mode: moved and scaled (no turn nor slant), mixed over what is there, at any
        // opacity — a texture the GPU keeps (`kept_picture`), not pixels painted here.
        if self.gpu.is_some() && t.kx == 0.0 && t.ky == 0.0 && t.sx > 0.0 && t.sy > 0.0 && paint.blend_mode == tiny_skia::BlendMode::SourceOver {
            if let Some(clip) = self.gpu_begin() {
                let (w, h) = (img.width(), img.height());
                let dst = [t.tx, t.ty, t.tx + t.sx * w as f32, t.ty + t.sy * h as f32];
                let (id, data) = kept_picture(img.data(), w, h);
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Sprite { dst, w, h, id, data: crate::gpu::Pic::Vec(data), clip, alpha: paint.opacity });
                }
            }
            return;
        }
        if self.rec.is_some() || self.empty {
            let mut h = Fp::new(16);
            for v in [t.sx, t.kx, t.ky, t.sy, t.tx, t.ty, paint.opacity] {
                h.f(v);
            }
            h.u(paint.blend_mode as u64);
            h.u(paint.quality as u64);
            h.u(img.width() as u64);
            h.u(img.height() as u64);
            h.bytes(img.data());
            let (iw, ih) = (img.width() as f32, img.height() as f32);
            let pts = [(0.0, 0.0), (iw, 0.0), (0.0, ih), (iw, ih)].map(|(x, y)| (t.sx * x + t.kx * y + t.tx, t.ky * x + t.sy * y + t.ty));
            let (x0, x1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
            let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
            let r = [x0.floor() as i32 - 1, y0.floor() as i32 - 1, x1.ceil() as i32 + 1, y1.ceil() as i32 + 1];
            if self.note(r, h.finish()) {
                return;
            }
        }
        let t = t.post_translate(-self.off.0 as f32, -self.off.1 as f32);
        self.pm.draw_pixmap(0, 0, img, paint, t, None);
    }

    pub fn px_width(&self) -> u32 {
        self.base().width()
    }
    pub fn px_height(&self) -> u32 {
        self.base().height()
    }
    pub fn data(&self) -> &[u8] {
        self.base().data()
    }
    /// Os pixels (RGBA pré-multiplicado, linha a linha) de um canvas avulso, para quem
    /// os preenche direto (ex.: a página do navegador vinda do motor).
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.pm.data_mut()
    }

    fn t(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale).post_translate(-self.off.0 as f32, -self.off.1 as f32)
    }

    /// Índice em `pm` do pixel (x, y) da imagem inteira (que precisa estar em `bounds`).
    #[inline]
    fn idx(&self, x: i32, y: i32) -> usize {
        (((y - self.off.1) * self.pm.width() as i32 + (x - self.off.0)) * 4) as usize
    }

    pub fn clear(&mut self, c: Color) {
        let c = if self.dark_remap && lum_sat(c).0 >= 0.78 { dark_grey(c).unwrap_or(c) } else { c };
        let mut h = Fp::new(1);
        h.color(c);
        let full = [0, 0, self.px_width() as i32, self.px_height() as i32];
        if self.gpu.is_some() {
            // GPU mode: the visible part becomes this color (all of it: what was listed
            // before is covered).
            let Some(clip) = self.gpu_begin() else { return };
            if let Some(g) = &mut self.gpu {
                if clip == full {
                    g.cmds.clear();
                }
                g.cmds.push(crate::gpu::GCmd::Clear { r: clip });
            }
            self.gpu_rect(full, c);
            return;
        }
        if self.note(full, h.finish()) {
            return;
        }
        self.pm.fill(c);
    }

}

/// The fill of `paint` for a GPU shape (solid or a gradient of up to 8 stops), and the paint
/// kept for the CPU if the list is played there. `None`: something else (a pattern).
fn gpu_fill(paint: &Paint, k: f32) -> Option<(crate::gpu::GFill, Paint<'static>)> {
    let fill = match &paint.shader {
        Shader::SolidColor(c) => crate::gpu::GFill::Solid(crate::gpu::premul_f(*c)),
        Shader::LinearGradient(_) => match recall_linear(&paint.shader) {
            Some((g, stops)) if stops.len() <= 8 => crate::gpu::GFill::Linear([g[0] * k, g[1] * k, g[2] * k, g[3] * k], stops.iter().map(|(t, c)| (*t, [c.red(), c.green(), c.blue(), c.alpha()])).collect()),
            _ => return None,
        },
        Shader::RadialGradient(_) => match recall_radial(&paint.shader) {
            Some((g, stops)) if stops.len() <= 8 => crate::gpu::GFill::Radial([g[0] * k, g[1] * k, g[2] * k, 0.0], stops.iter().map(|(t, c)| (*t, [c.red(), c.green(), c.blue(), c.alpha()])).collect()),
            _ => return None,
        },
        _ => return None,
    };
    let shader: Shader<'static> = match &paint.shader {
        Shader::SolidColor(c) => Shader::SolidColor(*c),
        Shader::LinearGradient(g) => Shader::LinearGradient(g.clone()),
        Shader::RadialGradient(g) => Shader::RadialGradient(g.clone()),
        _ => return None,
    };
    let mut owned = Paint::default();
    owned.shader = shader;
    owned.blend_mode = paint.blend_mode;
    owned.anti_alias = paint.anti_alias;
    owned.colorspace = paint.colorspace;
    owned.force_hq_pipeline = paint.force_hq_pipeline;
    Some((fill, owned))
}

/// The edges of `p` (points) in pixels (`k` pixels a point), curves flattened to within a
/// fifth of a pixel, every contour closed: (x0, y0, x1, y1) each.
pub(crate) fn flatten(p: &Path, k: f32) -> Vec<[f32; 4]> {
    use tiny_skia::PathSegment as S;
    let mut out: Vec<[f32; 4]> = Vec::new();
    let (mut start, mut cur) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let mut open = false;
    let line = |out: &mut Vec<[f32; 4]>, a: (f32, f32), b: (f32, f32)| {
        if a != b {
            out.push([a.0, a.1, b.0, b.1]);
        }
    };
    // How many pieces a curve needs (its control points' distance from the chord).
    let pieces = |dev: f32| ((dev / 0.2).sqrt().ceil() as usize).clamp(1, 64);
    for seg in p.segments() {
        match seg {
            S::MoveTo(q) => {
                if open {
                    line(&mut out, cur, start);
                }
                start = (q.x * k, q.y * k);
                cur = start;
                open = true;
            }
            S::LineTo(q) => {
                let n = (q.x * k, q.y * k);
                line(&mut out, cur, n);
                cur = n;
            }
            S::QuadTo(c, q) => {
                let (c, e) = ((c.x * k, c.y * k), (q.x * k, q.y * k));
                let dev = ((cur.0 - 2.0 * c.0 + e.0).abs() + (cur.1 - 2.0 * c.1 + e.1).abs()) * 0.25;
                let n = pieces(dev);
                let mut last = cur;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let pt = (u * u * cur.0 + 2.0 * u * t * c.0 + t * t * e.0, u * u * cur.1 + 2.0 * u * t * c.1 + t * t * e.1);
                    line(&mut out, last, pt);
                    last = pt;
                }
                cur = e;
            }
            S::CubicTo(c1, c2, q) => {
                let (a, b, c, e) = (cur, (c1.x * k, c1.y * k), (c2.x * k, c2.y * k), (q.x * k, q.y * k));
                let d1 = (a.0 - 2.0 * b.0 + c.0).abs() + (a.1 - 2.0 * b.1 + c.1).abs();
                let d2 = (b.0 - 2.0 * c.0 + e.0).abs() + (b.1 - 2.0 * c.1 + e.1).abs();
                let n = pieces(d1.max(d2) * 0.75);
                let mut last = cur;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let pt = (
                        u * u * u * a.0 + 3.0 * u * u * t * b.0 + 3.0 * u * t * t * c.0 + t * t * t * e.0,
                        u * u * u * a.1 + 3.0 * u * u * t * b.1 + 3.0 * u * t * t * c.1 + t * t * t * e.1,
                    );
                    line(&mut out, last, pt);
                    last = pt;
                }
                cur = e;
            }
            S::Close => {
                line(&mut out, cur, start);
                cur = start;
                open = false;
            }
        }
    }
    if open {
        line(&mut out, cur, start);
    }
    out
}

impl Canvas {
    pub fn fill(&mut self, path: Option<Path>, paint: &Paint) {
        self.fill_rule(path, paint, FillRule::Winding);
    }

    pub fn fill_rule(&mut self, path: Option<Path>, paint: &Paint, rule: FillRule) {
        let mapped = self.remap_paint(paint);
        let paint = mapped.as_ref().unwrap_or(paint);
        if let Some(p) = path {
            if rule == FillRule::Winding && self.gpu_shape(&p, paint, 0.0) {
                return;
            }
            if self.gpu_path(&p, paint, rule, None) {
                return;
            }
            if self.gpu_small(2 + rule as u64 * 100, &p, paint, 0.0, 1.0, |pm, t| pm.fill_path(&p, paint, rule, t, None)) {
                return;
            }
            if self.note_path(2 + rule as u64 * 100, &p, paint, 0.0, 1.0) || !self.path_visible(&p, 1.0) {
                return;
            }
            let t = self.t();
            self.pm.fill_path(&p, paint, rule, t, None);
        }
    }

    pub fn stroke(&mut self, path: Option<Path>, paint: &Paint, width: f32) {
        // Contornos finos em cinza (bordas de listas e campos) seguem as linhas no escuro.
        let mapped = match paint.shader {
            tiny_skia::Shader::SolidColor(c) if self.dark_remap && width <= 1.5 => {
                let d = self.remap_line(c);
                (d != c).then(|| {
                    let mut q = paint.clone();
                    q.shader = tiny_skia::Shader::SolidColor(d);
                    q
                })
            }
            _ => None,
        };
        let paint = mapped.as_ref().unwrap_or(paint);
        if let Some(p) = path {
            if width > 0.0 && self.gpu_shape(&p, paint, width) {
                return;
            }
            // Any other outline: its outline as a shape (the same one tiny-skia would fill).
            if width > 0.0 && self.gpu_outline(&p, paint, &Stroke { width, ..Default::default() }) {
                return;
            }
            if self.gpu_small(3, &p, paint, width, width + 1.0, |pm, t| pm.stroke_path(&p, paint, &Stroke { width, ..Default::default() }, t, None)) {
                return;
            }
            if self.note_path(3, &p, paint, width, width + 1.0) || !self.path_visible(&p, width + 1.0) {
                return;
            }
            let t = self.t();
            let s = Stroke { width, ..Default::default() };
            self.pm.stroke_path(&p, paint, &s, t, None);
        }
    }

    /// Retângulo de cor lisa alinhado aos pixels da tela, sem antisserrilhado: blocos
    /// vizinhos (células do terminal) se encostam sem fresta entre eles.
    pub fn fill_cell(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let s = self.scale;
        let (x0, y0) = ((x * s).round(), (y * s).round());
        let (x1, y1) = (((x + w) * s).round(), ((y + h) * s).round());
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        if self.gpu_rect([x0 as i32, y0 as i32, x1 as i32, y1 as i32], color) {
            return;
        }
        let mut k = Fp::new(4);
        k.color(color);
        if self.note([x0 as i32, y0 as i32, x1 as i32, y1 as i32], { k.rect([x0 as i32, y0 as i32, x1 as i32, y1 as i32]); k.finish() }) {
            return;
        }
        let (x, y, w, h) = (x0 / s, y0 / s, (x1 - x0) / s, (y1 - y0) / s);
        if !self.visible(x, y, w, h) {
            return;
        }
        let mut paint = solid(color);
        paint.anti_alias = false;
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            let t = self.t();
            self.pm.fill_rect(r, &paint, t, None);
        }
    }

    /// Apaga um retângulo (fica transparente): o buraco por onde aparece o que está
    /// embaixo da janela do kit (ex.: a página de um navegador, num widget do sistema).
    pub fn clear_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if self.gpu.is_some() {
            let s = self.scale;
            let r = [x * s, y * s, (x + w) * s, (y + h) * s].map(|v| v.round() as i32);
            if let Some(clip) = self.gpu_begin() {
                let r = inter(r, clip);
                if !is_empty(r) {
                    if let Some(g) = &mut self.gpu {
                        g.cmds.push(crate::gpu::GCmd::Clear { r });
                    }
                }
            }
            return;
        }
        let mut k = Fp::new(91);
        for v in [x, y, w, h] {
            k.f(v);
        }
        if self.note(self.px_box(x, y, w, h, 0.0), k.finish()) || !self.visible(x, y, w, h) {
            return;
        }
        let mut paint = solid(Color::TRANSPARENT);
        paint.blend_mode = tiny_skia::BlendMode::Clear;
        paint.anti_alias = false;
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            let t = self.t();
            self.pm.fill_rect(r, &paint, t, None);
        }
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, paint: &Paint) {
        let mapped = self.remap_paint(paint);
        let paint = mapped.as_ref().unwrap_or(paint);
        if self.gpu.is_some() && paint.blend_mode == tiny_skia::BlendMode::SourceOver {
            // On whole pixels (or without smoothing), one color: the GPU draws it the same.
            if let Shader::SolidColor(c) = paint.shader {
                let s = self.scale;
                let e = [x * s, y * s, (x + w) * s, (y + h) * s];
                let whole = e.iter().all(|v| (v - v.round()).abs() < 0.001);
                if whole || !paint.anti_alias {
                    let r = e.map(|v| v.round() as i32);
                    if r[2] > r[0] && r[3] > r[1] {
                        self.gpu_rect(r, c);
                    }
                    return;
                }
                if self.gpu_rect_aa(e, c) {
                    return;
                }
            }
            if self.grad_rows(x, y, w, h, paint) {
                return;
            }
            // Any other gradient: the shape program of the GPU paints it as a square box.
            if matches!(paint.shader, Shader::LinearGradient(_) | Shader::RadialGradient(_)) {
                if let Some(p) = rrect4(x, y, w, h, [0.0; 4]) {
                    if self.gpu_shape(&p, paint, 0.0) {
                        return;
                    }
                }
            }
        }
        if self.rec.is_some() {
            let mut k = Fp::new(5);
            for v in [x, y, w, h] {
                k.f(v);
            }
            let key = if k.paint(paint) { k.finish() } else { unique_key() };
            if self.note(self.px_box(x, y, w, h, 1.0), key) {
                return;
            }
        }
        if !self.visible(x, y, w, h) {
            return;
        }
        if self.grad_rows(x, y, w, h, paint) {
            return;
        }
        // Na escala 1, dentro de um recorte: o tiny-skia desenha retângulos por
        // outro caminho quando há deslocamento, e as beiradas fracionárias saem
        // um tom diferente. Deslocando o retângulo e a tinta, o caminho é o mesmo
        // do quadro inteiro.
        if self.scale == 1.0 && self.off != (0, 0) {
            let (ox, oy) = (self.off.0 as f32, self.off.1 as f32);
            if let Some(r) = Rect::from_xywh(x - ox, y - oy, w, h) {
                if matches!(paint.shader, Shader::SolidColor(_)) {
                    self.pm.fill_rect(r, paint, Transform::identity(), None);
                } else {
                    let mut p = paint.clone();
                    p.shader.transform(Transform::from_translate(-ox, -oy));
                    self.pm.fill_rect(r, &p, Transform::identity(), None);
                }
            }
            return;
        }
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            let t = self.t();
            self.pm.fill_rect(r, paint, t, None);
        }
    }

    /// Linha de 1 pixel físico (para bordas sempre finas e nítidas).
    /// Linha fina no modo escuro: separador claro vira um cinza um pouco acima do
    /// fundo; borda cinza-média vira quase preta (como no tema escuro de hoje).
    fn remap_line(&self, c: Color) -> Color {
        if !self.dark_remap {
            return c;
        }
        let (l, sat) = lum_sat(c);
        if sat > 0.12 || l < 0.5 {
            return c;
        }
        let v = if l >= 0.8 { 66 } else { 20 };
        rgba(v, v, v + 2, (c.alpha() * 255.0) as u8)
    }

    pub fn hline(&mut self, x: f32, y: f32, w: f32, c: Color) {
        let c = self.remap_line(c);
        let s = self.scale;
        let (px, py, pw) = ((x * s).round() as i32, (y * s).floor() as i32, (w * s).round() as i32);
        self.px_rect(px, py, pw, 1, c);
    }

    pub fn vline(&mut self, x: f32, y: f32, h: f32, c: Color) {
        let c = self.remap_line(c);
        let s = self.scale;
        let (px, py, ph) = ((x * s).floor() as i32, (y * s).round() as i32, (h * s).round() as i32);
        self.px_rect(px, py, 1, ph, c);
    }

    fn px_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if self.gpu_rect([x, y, x + w, y + h], c) {
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(6);
            k.color(c);
            k.rect([x, y, w, h]);
            if self.note([x, y, x + w, y + h], k.finish()) {
                return;
            }
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        for yy in y.max(by0)..(y + h).min(by1) {
            for xx in x.max(bx0)..(x + w).min(bx1) {
                let i = self.idx(xx, yy);
                blend_px(self.pm.data_mut(), i, c.red(), c.green(), c.blue(), c.alpha());
            }
        }
    }

    fn px_range(&self, x: f32, y: f32, w: f32, h: f32) -> (i32, i32, i32, i32) {
        let s = self.scale;
        let [bx0, by0, bx1, by1] = self.bounds();
        let x0 = ((x * s).round() as i32).clamp(bx0, bx1);
        let y0 = ((y * s).round() as i32).clamp(by0, by1);
        let x1 = (((x + w) * s).round() as i32).clamp(bx0, bx1);
        let y1 = (((y + h) * s).round() as i32).clamp(by0, by1);
        (x0, y0, x1.max(x0), y1.max(y0))
    }

    /// Listras finas horizontais; `a` e `b` alternam a cada 2 linhas lógicas.
    /// Na aparência Moderno não há listras: o fundo fica liso, na cor média das duas.
    pub fn pinstripes(&mut self, x: f32, y: f32, w: f32, h: f32, a: Color, b: Color) {
        if crate::theme::modern() {
            self.fill_rect(x, y, w, h, &solid(a));
            let mut half = b;
            half.apply_opacity(0.5);
            self.fill_rect(x, y, w, h, &solid(half));
            return;
        }
        // GPU mode: each run of rows of one color is a rectangle (nothing painted, nor
        // noted as painted, on the CPU).
        if self.gpu.is_some() {
            let (x0, y0, x1, y1) = self.px_range(x, y, w, h);
            let s = self.scale;
            if x0 >= x1 {
                return;
            }
            let color_of = |yy: i32| if ((((yy as f32 + 0.5) / s - y).floor() as i32) / 2) % 2 == 0 { a } else { b };
            let mut start = y0;
            while start < y1 {
                let c = color_of(start);
                let mut end = start + 1;
                while end < y1 && color_of(end) == c {
                    end += 1;
                }
                self.gpu_rect([x0, start, x1, end], c);
                start = end;
            }
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(7);
            for v in [x, y, w, h] {
                k.f(v);
            }
            k.color(a);
            k.color(b);
            if self.note(self.px_box(x, y, w, h, 1.0), k.finish()) {
                return;
            }
        }
        let (x0, y0, x1, y1) = self.px_range(x, y, w, h);
        let s = self.scale;
        if x0 >= x1 {
            return;
        }
        // Linha pronta de cada cor: copiada (opaca) ou composta com inteiros.
        let n = ((x1 - x0) * 4) as usize;
        let rows = [a, b].map(|c| premul(c).repeat(n / 4));
        for yy in y0..y1 {
            let ly = ((yy as f32 + 0.5) / s - y).floor() as i32;
            let k = if (ly / 2) % 2 == 0 { 0 } else { 1 };
            let at = self.idx(x0, yy);
            let dst = &mut self.pm.data_mut()[at..at + n];
            match rows[k][3] {
                0 => {}
                255 => dst.copy_from_slice(&rows[k]),
                _ => blend_row(dst, &rows[k]),
            }
        }
    }

    /// Metal escovado: gradiente vertical + riscos horizontais aleatórios.
    /// O resultado de cada faixa fica guardado (é o mesmo a cada quadro): só a
    /// primeira vez faz a conta pixel a pixel.
    /// Na aparência Moderno não há metal: a faixa fica lisa, no tom médio (e escurece no
    /// Moderno Escuro como os outros fundos claros).
    pub fn brushed_metal(&mut self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
        if crate::theme::modern() {
            self.fill_rect(x, y, w, h, &solid(mix(top, bottom, 0.35)));
            return;
        }
        // GPU mode (opaque): the metal is a picture the GPU keeps, made once for these rows
        // and colors and as wide as the next multiple of 1024 pixels (its grain does not
        // depend on the width: a window being resized does not make it again every frame).
        if self.gpu.is_some() && top.alpha() >= 1.0 && bottom.alpha() >= 1.0 {
            let s = self.scale;
            let (pw, ph) = (self.px_width() as i32, self.px_height() as i32);
            let fx0 = ((x * s).round() as i32).clamp(0, pw);
            let fy0 = ((y * s).round() as i32).clamp(0, ph);
            let fx1 = (((x + w) * s).round() as i32).clamp(fx0, pw);
            let fy1 = (((y + h) * s).round() as i32).clamp(fy0, ph);
            if fx1 <= fx0 || fy1 <= fy0 {
                return;
            }
            let Some(clip) = self.gpu_begin() else { return };
            let ys = (y * s).round() as i32;
            let span = (((y + h) * s).round() as i32 - ys).max(1) as f32;
            let wide = (fx1 + 1023) / 1024 * 1024;
            let key = (wide, fy0, fy1, ys, span.to_bits(), s.to_bits(), [top, bottom].map(|c| (c.red().to_bits(), c.green().to_bits(), c.blue().to_bits())));
            let (id, data) = METAL_GPU.with(|m| {
                let mut m = m.borrow_mut();
                if let Some((_, id, d)) = m.iter().find(|(k, _, _)| *k == key) {
                    return (*id, d.clone());
                }
                let mut strip = Vec::with_capacity(wide as usize * 4 * (fy1 - fy0) as usize);
                for yy in fy0..fy1 {
                    let base = mix(top, bottom, (yy - ys) as f32 / span);
                    let row = hash(yy as u32 * 7919) as f32 / u32::MAX as f32;
                    for xx in 0..wide {
                        let seg = hash(((xx as f32 / (70.0 * s)) as u32) ^ (yy as u32).wrapping_mul(2_654_435_761));
                        let n = (row - 0.5) * 0.028 + ((seg & 0xff) as f32 / 255.0 - 0.5) * 0.012;
                        let c = |v: f32| ((v + n).clamp(0.0, 1.0) * 255.0) as u8;
                        strip.extend_from_slice(&[c(base.red()), c(base.green()), c(base.blue()), 255]);
                    }
                }
                if m.len() >= 12 {
                    m.remove(0);
                }
                let v = (crate::gpu::new_picture_id(), std::rc::Rc::new(strip));
                m.push((key, v.0, v.1.clone()));
                v
            });
            let clip = [clip[0].max(fx0), clip[1].max(fy0), clip[2].min(fx1), clip[3].min(fy1)];
            if clip[0] < clip[2] && clip[1] < clip[3] {
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Cached { x: 0, y: fy0, w: wide as u32, h: (fy1 - fy0) as u32, id, data: crate::gpu::Pic::Vec(data), clip });
                }
            }
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(8);
            for v in [x, y, w, h] {
                k.f(v);
            }
            k.color(top);
            k.color(bottom);
            if self.note(self.px_box(x, y, w, h, 1.0), k.finish()) {
                return;
            }
        }
        let (x0, y0, x1, y1) = self.px_range(x, y, w, h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let s = self.scale;
        // O gradiente usa a altura pedida, não só a parte visível.
        let ys = (y * s).round() as i32;
        let span = (((y + h) * s).round() as i32 - ys).max(1) as f32;
        let opaque = top.alpha() >= 1.0 && bottom.alpha() >= 1.0;
        let px = |xx: i32, yy: i32| -> [f32; 4] {
            let base = mix(top, bottom, (yy - ys) as f32 / span);
            let row = hash(yy as u32 * 7919) as f32 / u32::MAX as f32;
            // Riscos longos e fracos (o escovado do Tiger mal se vê).
            let seg = hash(((xx as f32 / (70.0 * s)) as u32) ^ (yy as u32).wrapping_mul(2_654_435_761));
            let n = (row - 0.5) * 0.028 + ((seg & 0xff) as f32 / 255.0 - 0.5) * 0.012;
            let c = |v: f32| (v + n).clamp(0.0, 1.0);
            [c(base.red()), c(base.green()), c(base.blue()), base.alpha()]
        };
        if !opaque {
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let [r, g, b, a] = px(xx, yy);
                    let i = self.idx(xx, yy);
                    blend_px(self.pm.data_mut(), i, r, g, b, a);
                }
            }
            return;
        }
        // Opaco: a faixa inteira (sem o recorte) fica guardada; com recorte, copia
        // só a parte à vista.
        let (pw, ph) = (self.px_width() as i32, self.px_height() as i32);
        let fx0 = ((x * s).round() as i32).clamp(0, pw);
        let fy0 = ((y * s).round() as i32).clamp(0, ph);
        let fx1 = (((x + w) * s).round() as i32).clamp(fx0, pw);
        let fy1 = (((y + h) * s).round() as i32).clamp(fy0, ph);
        let fw = (fx1 - fx0) as usize;
        let key = (fx0, fy0, fx1, fy1, ys, span.to_bits(), s.to_bits(), [top, bottom].map(|c| (c.red().to_bits(), c.green().to_bits(), c.blue().to_bits(), c.alpha().to_bits())));
        METAL.with(|m| {
            let mut m = m.borrow_mut();
            if !m.iter().any(|(k, _)| *k == key) {
                let mut strip = Vec::with_capacity(fw * 4 * (fy1 - fy0) as usize);
                for yy in fy0..fy1 {
                    for xx in fx0..fx1 {
                        let [r, g, b, _] = px(xx, yy);
                        strip.extend_from_slice(&[(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, 255]);
                    }
                }
                // Poucas faixas por app (barra de cima, de baixo, margens).
                if m.len() >= 12 {
                    m.remove(0);
                }
                m.push((key, strip));
            }
            let Some((_, strip)) = m.iter().find(|(k, _)| *k == key) else { return };
            let n = ((x1 - x0) * 4) as usize;
            for yy in y0..y1 {
                let from = ((yy - fy0) as usize * fw + (x0 - fx0) as usize) * 4;
                let at = self.idx(x0, yy);
                self.pm.data_mut()[at..at + n].copy_from_slice(&strip[from..from + n]);
            }
        });
    }

    /// Arredonda os cantos superiores apagando os pixels de fora.
    /// Brilho do metal escovado do Tiger: um pouco mais claro no meio da janela
    /// (`full_w` = largura dela, para as faixas separadas casarem).
    /// Brilho do metal: branco que vai de 0 nas pontas a 34 no meio de `full_w`.
    /// Só muda na horizontal: uma linha calculada e repetida (bem mais barato que o
    /// degradê genérico, e esta faixa é desenhada várias vezes por quadro).
    pub fn metal_sheen(&mut self, x: f32, y: f32, w: f32, h: f32, full_w: f32) {
        if crate::theme::modern() {
            return;
        }
        // GPU mode: a horizontal gradient of white, clear at the edges of the window and
        // 34/255 in its middle, that the GPU draws.
        if self.gpu.is_some() && full_w > 0.0 {
            let white = |a: f32| Color::from_rgba(1.0, 1.0, 1.0, a).unwrap_or(Color::TRANSPARENT);
            let paint = linear(0.0, 0.0, full_w, 0.0, &[(0.0, white(0.0)), (0.5, white(34.0 / 255.0)), (1.0, white(0.0))]);
            if let Some(p) = rrect4(x, y, w, h, [0.0; 4]) {
                if self.gpu_shape(&p, &paint, 0.0) {
                    return;
                }
            }
        }
        if self.rec.is_some() {
            let mut k = Fp::new(9);
            for v in [x, y, w, h, full_w] {
                k.f(v);
            }
            if self.note(self.px_box(x, y, w, h, 1.0), k.finish()) {
                return;
            }
        }
        let (x0, y0, x1, y1) = self.px_range(x, y, w, h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let s = self.scale;
        let fw = (full_w * s).max(1.0);
        let mut row = Vec::with_capacity(((x1 - x0) * 4) as usize);
        for xx in x0..x1 {
            let t = ((xx as f32 + 0.5) / fw).clamp(0.0, 1.0);
            let a = (34.0 * (1.0 - (2.0 * t - 1.0).abs())).round() as u8;
            // Branco pré-multiplicado: cor = alfa.
            row.extend_from_slice(&[a, a, a, a]);
        }
        let n = row.len();
        for yy in y0..y1 {
            let at = self.idx(x0, yy);
            blend_row(&mut self.pm.data_mut()[at..at + n], &row);
        }
    }

    /// Arredonda os cantos de baixo (janelas de metal do Tiger), apagando os pixels de fora.
    pub fn clip_bottom_corners(&mut self, r: f32) {
        let r = r * self.scale;
        let (w, h) = (self.px_width() as i32, self.px_height() as i32);
        let ri = r.ceil() as i32;
        if self.gpu_corners(r, [(0, h - ri), (w - ri, h - ri)], false) {
            return;
        }
        if self.corner_notes(10, r, [[0, h - ri, ri, h], [w - ri, h - ri, w, h]]) {
            return;
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        for dy in 0..ri {
            for dx in 0..ri {
                let (px, py) = (dx as f32 + 0.5, dy as f32 + 0.5);
                if px >= r || py >= r {
                    continue;
                }
                let d = ((r - px).powi(2) + (r - py).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                if cov >= 1.0 {
                    continue;
                }
                let y = h - 1 - dy;
                for x in [dx, w - 1 - dx] {
                    if x < bx0 || x >= bx1 || y < by0 || y >= by1 {
                        continue;
                    }
                    let i = self.idx(x, y);
                    let data = self.pm.data_mut();
                    for k in 0..4 {
                        data[i + k] = (data[i + k] as f32 * cov) as u8;
                    }
                }
            }
        }
    }

    pub fn clip_top_corners(&mut self, r: f32) {
        let r = r * self.scale;
        let w = self.px_width() as i32;
        let ri = r.ceil() as i32;
        if self.gpu_corners(r, [(0, 0), (w - ri, 0)], true) {
            return;
        }
        if self.corner_notes(11, r, [[0, 0, ri, ri], [w - ri, 0, w, ri]]) {
            return;
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        for y in 0..ri {
            for dx in 0..ri {
                let (px, py) = (dx as f32 + 0.5, y as f32 + 0.5);
                if px >= r || py >= r {
                    continue;
                }
                let d = ((r - px).powi(2) + (r - py).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                if cov >= 1.0 {
                    continue;
                }
                for x in [dx, w - 1 - dx] {
                    if x < bx0 || x >= bx1 || y < by0 || y >= by1 {
                        continue;
                    }
                    let i = self.idx(x, y);
                    let data = self.pm.data_mut();
                    for k in 0..4 {
                        data[i + k] = (data[i + k] as f32 * cov) as u8;
                    }
                }
            }
        }
    }

    /// GPU mode: the two rounded corners as masks (`at`: top-left of the left and the right
    /// one). The same coverage as painting them on the CPU. `true` = listed.
    fn gpu_corners(&mut self, r: f32, at: [(i32, i32); 2], top: bool) -> bool {
        if self.gpu.is_none() {
            return false;
        }
        let Some(clip) = self.gpu_begin() else { return true };
        let ri = r.ceil() as i32;
        if ri <= 0 {
            return true;
        }
        for (side, (x0, y0)) in at.into_iter().enumerate() {
            let mut cov = vec![255u8; (ri * ri) as usize];
            let mut any = false;
            for row in 0..ri {
                for col in 0..ri {
                    let (x, y) = (x0 + col, y0 + row);
                    if x < clip[0] || x >= clip[2] || y < clip[1] || y >= clip[3] {
                        continue;
                    }
                    // Distance from the corner of the window, as the CPU counts it.
                    let dx = if side == 0 { col } else { ri - 1 - col };
                    let dy = if top { row } else { ri - 1 - row };
                    let (px, py) = (dx as f32 + 0.5, dy as f32 + 0.5);
                    if px >= r || py >= r {
                        continue;
                    }
                    let d = ((r - px).powi(2) + (r - py).powi(2)).sqrt();
                    let c = (r - d + 0.5).clamp(0.0, 1.0);
                    if c < 1.0 {
                        cov[(row * ri + col) as usize] = (c * 255.0 + 0.5) as u8;
                        any = true;
                    }
                }
            }
            if any {
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Mask { x: x0, y: y0, w: ri as u32, h: ri as u32, cov });
                }
            }
        }
        true
    }

    /// Os dois cantos arredondados são duas operações (cada uma na sua ponta).
    fn corner_notes(&mut self, tag: u64, r: f32, corners: [[i32; 4]; 2]) -> bool {
        if self.rec.is_none() {
            return self.empty;
        }
        let mut skip = false;
        for c in corners {
            let mut k = Fp::new(tag);
            k.f(r);
            k.rect(c);
            skip |= self.note(c, k.finish());
        }
        skip
    }

    /// Preenche `path` só dentro de `clip` (recorte com borda suave).
    pub fn fill_clipped(&mut self, path: Option<Path>, paint: &Paint, clip: Option<Path>) {
        let (Some(p), Some(cl)) = (path, clip) else { return };
        // A plain rectangle inside a rounded one (a segment of a control, a bar inside its
        // track): what is left is itself a rectangle with some corners rounded, a shape the
        // GPU fills — no mask painted on the CPU.
        if let (Some(ShapeGeo::RRect(a, ra)), Some(ShapeGeo::RRect(c, rc))) = (recall_shape(&p), recall_shape(&cl)) {
            if ra == [0.0; 4] {
                if let Some((r, radii)) = rect_in_rrect(a, c, rc) {
                    self.fill(rrect4(r[0], r[1], r[2], r[3], radii), paint);
                    return;
                }
            }
        }
        // A rounded rectangle or an oval inside another: the GPU draws it cut to the other.
        if self.gpu_shape_in(&p, paint, 0.0, Some(&cl)) {
            return;
        }
        // Any other shape inside a rounded one or an oval: a free shape cut to it.
        if self.gpu_path(&p, paint, FillRule::Winding, Some(&cl)) {
            return;
        }
        let mut k = Fp::new(0);
        k.path(&cl);
        let masked = |pm: &mut Pixmap, t: Transform| {
            if let Some(mut mask) = tiny_skia::Mask::new(pm.width(), pm.height()) {
                mask.fill_path(&cl, FillRule::Winding, true, t);
                pm.fill_path(&p, paint, FillRule::Winding, t, Some(&mask));
            }
        };
        if self.gpu_small(12 ^ k.finish(), &p, paint, 0.0, 1.0, masked) {
            return;
        }
        if self.note_path(12 ^ k.finish(), &p, paint, 0.0, 1.0) || !self.path_visible(&p, 1.0) {
            return;
        }
        let Some(mut mask) = tiny_skia::Mask::new(self.pm.width(), self.pm.height()) else { return };
        let t = self.t();
        mask.fill_path(&cl, FillRule::Winding, true, t);
        self.pm.fill_path(&p, paint, FillRule::Winding, t, Some(&mask));
    }

    /// Traço de caneta: pontas e cantos arredondados (desenho à mão livre).
    pub fn stroke_pen(&mut self, path: Option<Path>, paint: &Paint, width: f32) {
        if let Some(p) = path {
            if self.gpu_outline(&p, paint, &Stroke { width, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() }) {
                return;
            }
            if self.gpu_small(19, &p, paint, width, width + 1.0, |pm, t| pm.stroke_path(&p, paint, &Stroke { width, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() }, t, None)) {
                return;
            }
            if self.note_path(19, &p, paint, width, width + 1.0) || !self.path_visible(&p, width + 1.0) {
                return;
            }
            let t = self.t();
            let s = Stroke { width, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
            self.pm.stroke_path(&p, paint, &s, t, None);
        }
    }

    /// Traço com pontas arredondadas.
    pub fn stroke_round(&mut self, path: Option<Path>, paint: &Paint, width: f32) {
        if let Some(p) = path {
            if self.gpu_outline(&p, paint, &Stroke { width, line_cap: tiny_skia::LineCap::Round, ..Default::default() }) {
                return;
            }
            if self.gpu_small(13, &p, paint, width, width + 1.0, |pm, t| pm.stroke_path(&p, paint, &Stroke { width, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, t, None)) {
                return;
            }
            if self.note_path(13, &p, paint, width, width + 1.0) || !self.path_visible(&p, width + 1.0) {
                return;
            }
            let t = self.t();
            let s = Stroke { width, line_cap: tiny_skia::LineCap::Round, ..Default::default() };
            self.pm.stroke_path(&p, paint, &s, t, None);
        }
    }

    /// Copia outro canvas (mesma escala) na posição lógica (x, y).
    /// Copia um pixmap (pixels do aparelho, pré-multiplicado) com o canto em (x, y)
    /// lógicos, sem escala: bem mais rápido que `draw_pixmap_t` para imagens prontas.
    pub fn blit_pixmap(&mut self, img: &Pixmap, x: f32, y: f32) {
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (sw, sh) = (img.width() as i32, img.height() as i32);
        if self.rec.is_some() {
            let mut k = Fp::new(14);
            k.rect([ox, oy, sw, sh]);
            k.bytes(img.data());
            if self.note([ox, oy, ox + sw, oy + sh], k.finish()) {
                return;
            }
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        let (x0, x1) = (ox.max(bx0), (ox + sw).min(bx1));
        let (y0, y1) = (oy.max(by0), (oy + sh).min(by1));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let n = (x1 - x0) as usize * 4;
        let src = img.data();
        for yy in y0..y1 {
            let si = ((yy - oy) as usize * sw as usize + (x0 - ox) as usize) * 4;
            let di = self.idx(x0, yy);
            blend_row(&mut self.pm.data_mut()[di..di + n], &src[si..si + n]);
        }
    }

    pub fn draw_canvas(&mut self, other: &Canvas, x: f32, y: f32) {
        // A canvas recorded for the GPU (a piece of the compositor inside another one): its
        // list played on the CPU first.
        // A canvas in GPU mode drawn into another in GPU mode (a shadow, a piece): its list
        // goes in, moved and cropped, nothing played on the CPU (if nothing in it is still
        // waiting to be cut out as a picture).
        if self.gpu.is_some() {
            if let Some(g) = other.gpu.as_ref().filter(|g| g.seg.is_none() && !crate::gpu::needs_own_canvas(&g.cmds)) {
                let s = self.scale;
                let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
                if let Some(clip) = self.gpu_begin() {
                    let r = [ox, oy, ox + other.px_width() as i32, oy + other.px_height() as i32];
                    let clip = [clip[0].max(r[0]), clip[1].max(r[1]), clip[2].min(r[2]), clip[3].min(r[3])];
                    if clip[0] < clip[2] && clip[1] < clip[3] {
                        let moved: Vec<_> = g.cmds.iter().cloned().filter_map(|c| crate::gpu::moved(c, ox, oy, clip)).collect();
                        if let Some(me) = &mut self.gpu {
                            me.cmds.extend(moved);
                        }
                    }
                }
                return;
            }
        }
        let flat;
        let other = if other.gpu.is_some() {
            match other.flattened() {
                Some(c) => {
                    flat = c;
                    &flat
                }
                None => return,
            }
        } else {
            other
        };
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (sw, sh) = (other.px_width() as i32, other.px_height() as i32);
        if self.gpu.is_some() {
            if let Some((id, data)) = &other.stable {
                // A picture that does not change: the GPU keeps it (sent once).
                if let Some(clip) = self.gpu_begin() {
                    let (id, data) = (*id, data.clone());
                    if let Some(g) = &mut self.gpu {
                        g.cmds.push(crate::gpu::GCmd::Cached { x: ox, y: oy, w: sw as u32, h: sh as u32, id, data: crate::gpu::Pic::Vec(data), clip });
                    }
                }
                return;
            }
            // A picture painted on the CPU elsewhere (a dial, a preview): a texture the GPU
            // keeps while it does not change (`kept_picture`), not copied here every frame.
            if let Some(clip) = self.gpu_begin() {
                let (id, data) = kept_picture(other.data(), sw as u32, sh as u32);
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Cached { x: ox, y: oy, w: sw as u32, h: sh as u32, id, data: crate::gpu::Pic::Vec(data), clip });
                }
            }
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(15);
            k.rect([ox, oy, sw, sh]);
            k.bytes(other.data());
            if self.note([ox, oy, ox + sw, oy + sh], k.finish()) {
                return;
            }
        }
        self.blit_canvas(other, ox, oy);
    }

    /// Copia uma imagem opaca (sem misturar com o fundo) com o canto em (x, y). `key`
    /// muda quando a imagem muda (no lugar de conferir os bytes: imagens grandes,
    /// como a página de um navegador, a cada quadro).
    pub fn draw_opaque_keyed(&mut self, other: &Canvas, x: f32, y: f32, key: u64) {
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (sw, sh) = (other.px_width() as i32, other.px_height() as i32);
        if self.rec.is_some() {
            let mut k = Fp::new(16);
            k.rect([ox, oy, sw, sh]);
            k.u(key);
            if self.note([ox, oy, ox + sw, oy + sh], k.finish()) {
                return;
            }
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        let (x0, x1) = (ox.max(bx0), (ox + sw).min(bx1));
        let (y0, y1) = (oy.max(by0), (oy + sh).min(by1));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let n = (x1 - x0) as usize * 4;
        let src = other.data();
        for yy in y0..y1 {
            let si = ((yy - oy) as usize * sw as usize + (x0 - ox) as usize) * 4;
            let di = self.idx(x0, yy);
            self.pm.data_mut()[di..di + n].copy_from_slice(&src[si..si + n]);
        }
    }

    /// Como `draw_opaque_keyed`, só as linhas de pixel `rows` (início, fim) da imagem:
    /// imagens grandes em faixas, cada uma com a sua chave (só as que mudaram são
    /// recopiadas e mandadas de novo para a tela).
    pub fn draw_opaque_rows(&mut self, other: &Canvas, x: f32, y: f32, rows: (i32, i32), key: u64) {
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (sw, sh) = (other.px_width() as i32, other.px_height() as i32);
        let (r0, r1) = (rows.0.clamp(0, sh), rows.1.clamp(0, sh));
        if r0 >= r1 {
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(17);
            k.rect([ox, oy + r0, sw, r1 - r0]);
            k.u(key);
            if self.note([ox, oy + r0, ox + sw, oy + r1], k.finish()) {
                return;
            }
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        let (x0, x1) = (ox.max(bx0), (ox + sw).min(bx1));
        let (y0, y1) = ((oy + r0).max(by0), (oy + r1).min(by1));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let n = (x1 - x0) as usize * 4;
        let src = other.data();
        for yy in y0..y1 {
            let si = ((yy - oy) as usize * sw as usize + (x0 - ox) as usize) * 4;
            let di = self.idx(x0, yy);
            self.pm.data_mut()[di..di + n].copy_from_slice(&src[si..si + n]);
        }
    }

    /// A window of a taller retained layer (`other`): its pixel rows from `src_y` on, as
    /// tall as `h_px`, opaque, at (x, y). One operation with `key` for the whole window: a
    /// scroll inside the layer is one copy, not a repaint of its content.
    pub fn draw_layer_window(&mut self, other: &Canvas, src_y: i32, h_px: i32, x: f32, y: f32, key: u64) {
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (sw, sh) = (other.px_width() as i32, other.px_height() as i32);
        let src_y = src_y.clamp(0, sh);
        let h_px = h_px.min(sh - src_y);
        if h_px <= 0 {
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(18);
            k.rect([ox, oy, sw, h_px]);
            k.u(src_y as u32 as u64);
            k.u(key);
            if self.note([ox, oy, ox + sw, oy + h_px], k.finish()) {
                return;
            }
        }
        let [bx0, by0, bx1, by1] = self.bounds();
        let (x0, x1) = (ox.max(bx0), (ox + sw).min(bx1));
        let (y0, y1) = (oy.max(by0), (oy + h_px).min(by1));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let n = (x1 - x0) as usize * 4;
        let src = other.data();
        for yy in y0..y1 {
            let si = ((yy - oy + src_y) as usize * sw as usize + (x0 - ox) as usize) * 4;
            let di = self.idx(x0, yy);
            self.pm.data_mut()[di..di + n].copy_from_slice(&src[si..si + n]);
        }
    }

    /// Compõe outro canvas com o canto em (ox, oy), em pixels (sem anotar).
    fn blit_canvas(&mut self, other: &Canvas, ox: i32, oy: i32) {
        self.blit_bytes(other.data(), other.px_width() as i32, other.px_height() as i32, ox, oy);
    }

    /// A picture that does not change (`id` names it; a new picture needs a new id, from
    /// `gpu::new_picture_id`), `pw`×`ph` pixels, with its corner at (x, y) points rounded to
    /// the pixel. On the GPU only a reference goes in the list: the GPU keeps the picture
    /// (sent once) and places it; on the CPU it is blended in. The icons of the Dock, the
    /// desk and the menus.
    pub fn draw_frozen(&mut self, id: u64, pic: &crate::gpu::Pic, pw: u32, ph: u32, x: f32, y: f32) {
        if pic.len() < (pw * ph * 4) as usize {
            return;
        }
        let s = self.scale;
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        if self.gpu.is_some() {
            if let Some(clip) = self.gpu_begin() {
                if let Some(g) = &mut self.gpu {
                    g.cmds.push(crate::gpu::GCmd::Cached { x: ox, y: oy, w: pw, h: ph, id, data: pic.clone(), clip });
                }
            }
            return;
        }
        if self.rec.is_some() {
            let mut k = Fp::new(17);
            k.rect([ox, oy, pw as i32, ph as i32]);
            k.u(id);
            if self.note([ox, oy, ox + pw as i32, oy + ph as i32], k.finish()) {
                return;
            }
        }
        self.blit_bytes(pic, pw as i32, ph as i32, ox, oy);
    }

    fn blit_bytes(&mut self, src: &[u8], sw: i32, sh: i32, ox: i32, oy: i32) {
        let [bx0, by0, bx1, by1] = self.bounds();
        let (x0, x1) = (ox.max(bx0), (ox + sw).min(bx1));
        let (y0, y1) = (oy.max(by0), (oy + sh).min(by1));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let n = (x1 - x0) as usize * 4;
        for yy in y0..y1 {
            let si = ((yy - oy) as usize * sw as usize + (x0 - ox) as usize) * 4;
            let di = self.idx(x0, yy);
            blend_row(&mut self.pm.data_mut()[di..di + n], &src[si..si + n]);
        }
    }

    /// Sombra suave de um retângulo arredondado (rw × rh) cobrindo a região
    /// lógica que começa em (ox, oy) relativa ao retângulo.
    /// `shadow`, drawn by the GPU when the pieces go to it (`chrome::set_chrome_gpu`): a
    /// canvas in GPU mode with one shape (the GPU computes the same falloff per pixel), not
    /// pixels computed on the CPU (again at every size: each frame of a window resized).
    pub fn shadow_gpu(ox: f32, oy: f32, w: f32, h: f32, rw: f32, rh: f32, spec: &ShadowSpec, scale: f32) -> Option<Canvas> {
        if !crate::chrome::chrome_gpu() {
            return Self::shadow(ox, oy, w, h, rw, rh, spec, scale);
        }
        let mut c = Canvas::new(w, h, scale)?;
        c.start_gpu_clean();
        let (x0, y0) = (2.0 - ox, spec.offset_y + 2.0 - oy);
        let (x1, y1) = (rw - 2.0 - ox, rh + spec.offset_y - 1.0 - oy);
        let k = scale;
        let r = spec.radius;
        let path = rrect4(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0), [r; 4])?;
        let clip = c.gpu_begin()?;
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba(0.0, 0.0, 0.0, spec.alpha.clamp(0.0, 1.0))?);
        if let Some(g) = &mut c.gpu {
            g.cmds.push(crate::gpu::GCmd::Shape(Box::new(crate::gpu::ShapeCmd {
                rect: [x0 * k, y0 * k, x1 * k, y1 * k],
                radii: [r * k; 4],
                oval: false,
                stroke: 0.0,
                fill: crate::gpu::GFill::Solid([0.0, 0.0, 0.0, spec.alpha.clamp(0.0, 1.0)]),
                clip,
                path,
                paint,
                scale: k,
                mesh: None,
                within: None,
                blur: spec.blur * k,
                segs: None,
            })));
        }
        Some(c)
    }

    pub fn shadow(ox: f32, oy: f32, w: f32, h: f32, rw: f32, rh: f32, spec: &ShadowSpec, scale: f32) -> Option<Canvas> {
        let mut c = Canvas::new(w, h, scale)?;
        let (pw, ph) = (c.pm.width(), c.pm.height());
        let data = c.pm.data_mut();
        let (x0, y0) = (2.0, spec.offset_y + 2.0);
        let (x1, y1) = (rw - 2.0, rh + spec.offset_y - 1.0);
        let r = spec.radius;
        for j in 0..ph {
            let py = oy + (j as f32 + 0.5) / scale;
            for i in 0..pw {
                let px = ox + (i as f32 + 0.5) / scale;
                let qx = (x0 + r - px).max(px - (x1 - r)).max(0.0);
                let qy = (y0 + r - py).max(py - (y1 - r)).max(0.0);
                let d = (qx * qx + qy * qy).sqrt() - r;
                let t = (d / spec.blur).clamp(0.0, 1.0);
                let a = spec.alpha * (1.0 - t).powi(3);
                if a > 0.002 {
                    data[((j * pw + i) * 4 + 3) as usize] = (a * 255.0) as u8;
                }
            }
        }
        Some(c)
    }
}

pub struct ShadowSpec {
    pub blur: f32,
    pub offset_y: f32,
    pub radius: f32,
    pub alpha: f32,
}

// ---------------------------------------------------------------------------
// Gel
// ---------------------------------------------------------------------------

/// Bolha de "gel" redonda: borda escura, corpo com brilho inferior
/// e reflexo branco na metade de cima.
pub fn gel_circle(c: &mut Canvas, cx: f32, cy: f32, r: f32, base: Color) {
    if crate::theme::modern() {
        let (fill, edge) = modern_colors(base);
        c.fill(circle(cx, cy, r), &solid(fill));
        c.stroke(circle(cx, cy, r - 0.5), &solid(edge), 1.0);
        return;
    }
    c.fill(circle(cx, cy, r), &solid(darken(base, 0.45)));
    let inner = r - 0.9;
    c.fill(
        circle(cx, cy, inner),
        &radial(cx, cy + inner * 0.55, inner * 1.25, &[(0.0, lighten(base, 0.55)), (0.55, base), (1.0, darken(base, 0.2))]),
    );
    let hw = inner * 1.3;
    let hh = inner * 0.95;
    c.fill(
        oval(cx - hw / 2.0, cy - inner + 0.6, hw, hh),
        &vgrad(cy - inner, cy - inner + hh, &[(0.0, rgba(255, 255, 255, 235)), (1.0, rgba(255, 255, 255, 20))]),
    );
}

/// No moderno, o "gel" é liso: a cor (as coloridas) ou o fundo de controle (as neutras,
/// claras no claro e grafite no escuro), com um contorno fino.
fn modern_colors(base: Color) -> (Color, Color) {
    modern_colors_in(base, crate::theme::dark())
}

fn modern_colors_in(base: Color, dark: bool) -> (Color, Color) {
    let (r, g, b) = (base.red(), base.green(), base.blue());
    let colored = (r - b).abs() + (g - b).abs() + (r - g).abs() > 0.15;
    if colored {
        return (base, with_alpha(darken(base, 0.25), 0.7));
    }
    let l = 0.3 * r + 0.59 * g + 0.11 * b;
    if dark {
        // Os mais escuros (apertados) ficam um pouco mais claros no escuro.
        let v = if l > 0.88 { 92 } else { 112 };
        (rgba(v, v, v + 4, 255), rgba(255, 255, 255, 30))
    } else {
        (if l > 0.88 { rgba(255, 255, 255, 255) } else { darken(base, 0.05) }, rgba(0, 0, 0, 46))
    }
}

/// Pílula/retângulo de gel (botões, destaque de menu, barras).
pub fn gel_rect(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, base: Color) {
    gel_rect_styled(c, x, y, w, h, r, base, crate::theme::modern(), crate::theme::dark());
}

/// `gel_rect` in a given style (modern or not, dark or not), whatever the style of the
/// process: for drawing the controls of every visual at once (the themes of the apps from
/// outside Glove), without touching the look of what the process shows.
#[allow(clippy::too_many_arguments)]
pub fn gel_rect_styled(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, base: Color, modern: bool, dark: bool) {
    if modern {
        // Moderno: retângulo liso de cantos suaves e uma sombrinha de 1 ponto embaixo.
        let r = r.min(6.0);
        let (fill, edge) = modern_colors_in(base, dark);
        c.fill(rrect(x, y + 0.5, w, h, r), &solid(rgba(0, 0, 0, if dark { 60 } else { 18 })));
        c.fill(rrect(x, y, w, h, r), &solid(fill));
        c.stroke(rrect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0)), &solid(edge), 1.0);
        return;
    }
    // Vidro polido da era Aqua, em camadas: sombrinha embaixo, borda escura fina,
    // corpo com a cor mais funda logo abaixo do reflexo e acesa embaixo (a luz que
    // atravessa o vidro), um brilho difuso no fundo e o reflexo forte em cima, com
    // a borda de baixo bem definida.
    let colored = (base.red() - base.blue()).abs() + (base.green() - base.blue()).abs() + (base.red() - base.green()).abs() > 0.15;
    c.fill(rrect(x, y + 1.0, w, h, r), &solid(rgba(0, 0, 0, if colored { 45 } else { 28 })));
    c.fill(rrect(x, y, w, h, r), &solid(darken(base, if colored { 0.22 } else { 0.4 })));
    let (ix, iy, iw, ih) = (x + 1.0, y + 1.0, w - 2.0, h - 2.0);
    let ir = (r - 1.0).max(0.0);
    let body = || rrect(ix, iy, iw, ih, ir);
    if colored {
        c.fill(body(), &vgrad(iy, iy + ih, &[(0.0, lighten(base, 0.42)), (0.48, lighten(base, 0.28)), (0.56, lighten(base, 0.34)), (1.0, lighten(base, 0.88))]));
        // Brilho que vem de dentro, no fundo do botão.
        if iw > 8.0 && ih > 6.0 {
            let (cx, cy) = (ix + iw / 2.0, iy + ih * 1.05);
            let k = iw / ih.max(1.0);
            let glow = radial(0.0, 0.0, ih * 0.8, &[(0.0, with_alpha(lighten(base, 0.9), 1.0)), (1.0, with_alpha(lighten(base, 0.6), 0.0))]);
            let mut g = glow;
            g.shader.transform(tiny_skia::Transform::from_row(k * 0.6, 0.0, 0.0, 1.0, cx, cy));
            c.fill(body(), &g);
        }
    } else {
        c.fill(body(), &vgrad(iy, iy + ih, &[(0.0, darken(base, 0.04)), (0.5, darken(base, 0.1)), (0.75, darken(base, 0.04)), (1.0, lighten(base, 0.85))]));
    }
    let hh = ih * 0.48;
    let rr = (ir - 1.0).max(0.0);
    // Muito estreito ou baixo para o reflexo de cima.
    if iw <= 4.0 || hh <= 0.0 {
        return;
    }
    let inset = if colored { 1.5 } else { 2.0 };
    c.fill(
        rrect4(ix + inset, iy + 0.5, iw - 2.0 * inset, hh, [rr, rr, (rr * 0.35).min(3.0), (rr * 0.35).min(3.0)]),
        &vgrad(iy, iy + hh, &[(0.0, rgba(255, 255, 255, if colored { 250 } else { 230 })), (0.6, rgba(255, 255, 255, if colored { 150 } else { 70 })), (1.0, rgba(255, 255, 255, if colored { 95 } else { 40 }))]),
    );
}

// ---------------------------------------------------------------------------
// Progresso
// ---------------------------------------------------------------------------

/// Barra de progresso da era: trilho em gel cinza claro e preenchimento em gel azul.
/// `value` de 0 a 1; `None` = indeterminada, com listras diagonais que andam conforme
/// `phase` (0 a 1 = um período).
pub fn progress_bar(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, value: Option<f32>, phase: f32, accent: Color) {
    if crate::theme::modern() {
        // Moderno: trilho fino e arredondado, preenchimento liso.
        let th = h.min(6.0);
        let ty = y + (h - th) / 2.0;
        let track = if crate::theme::dark() { rgba(70, 70, 74, 255) } else { rgba(220, 220, 224, 255) };
        c.fill(rrect(x, ty, w, th, th / 2.0), &solid(track));
        match value {
            Some(v) => {
                let fw = (w * v.clamp(0.0, 1.0)).max(th);
                c.fill(rrect(x, ty, fw, th, th / 2.0), &solid(accent));
            }
            None => {
                // Indeterminada: um pedaço que vai e volta.
                let seg = w * 0.3;
                let t = (phase * 2.0) % 2.0;
                let p = if t < 1.0 { t } else { 2.0 - t };
                c.fill(rrect(x + (w - seg) * p, ty, seg, th, th / 2.0), &solid(accent));
            }
        }
        return;
    }
    let r = (h / 4.0).min(3.0);
    c.fill(rrect(x, y, w, h, r), &solid(rgba(150, 150, 156, 255)));
    let (ix, iy, iw, ih) = (x + 1.0, y + 1.0, w - 2.0, h - 2.0);
    let inner = || rrect(ix, iy, iw, ih, (r - 1.0).max(0.0));
    c.fill(
        inner(),
        &vgrad(iy, iy + ih, &[(0.0, rgba(233, 233, 233, 255)), (0.3, rgba(226, 226, 226, 255)), (0.55, rgba(236, 236, 236, 255)), (0.75, rgba(248, 248, 248, 255)), (1.0, rgba(228, 228, 228, 255))]),
    );
    // Gel azul do 10.4: claro em cima, faixa mais forte no meio, bem claro embaixo.
    let blue = vgrad(iy, iy + ih, &[(0.0, lighten(accent, 0.45)), (0.4, lighten(accent, 0.3)), (0.5, lighten(accent, 0.12)), (1.0, lighten(accent, 0.65))]);
    match value {
        Some(v) => {
            let fw = (iw * v.clamp(0.0, 1.0)).round();
            if fw >= 1.0 {
                let fill = rrect(ix, iy, fw, ih, (r - 1.0).max(0.0));
                c.fill_clipped(fill, &blue, inner());
                // Textura leve de faixas verticais, como no original.
                let mut sx = ix + 3.0;
                while sx < ix + fw - 1.0 {
                    c.vline(sx, iy, ih, rgba(255, 255, 255, 22));
                    sx += 6.0;
                }
            }
        }
        None => {
            // "Poste de barbeiro": listras diagonais azuis sobre azul bem claro.
            c.fill_clipped(inner(), &vgrad(iy, iy + ih, &[(0.0, lighten(accent, 0.9)), (1.0, lighten(accent, 0.78))]), inner());
            let period = (ih * 2.0).max(8.0);
            let stripe = period / 2.0;
            let shift = phase.fract() * period;
            let mut sx = ix - ih - period + shift;
            let mut pb = tiny_skia::PathBuilder::new();
            while sx < ix + iw + ih {
                pb.move_to(sx, iy + ih);
                pb.line_to(sx + ih, iy);
                pb.line_to(sx + ih + stripe, iy);
                pb.line_to(sx + stripe, iy + ih);
                pb.close();
                sx += period;
            }
            c.fill_clipped(pb.finish(), &blue, inner());
        }
    }
    // Brilho em cima (vale para trilho e preenchimento).
    c.fill_clipped(
        rrect(ix, iy, iw, ih * 0.45, 0.0),
        &vgrad(iy, iy + ih * 0.45, &[(0.0, rgba(255, 255, 255, 110)), (1.0, rgba(255, 255, 255, 20))]),
        inner(),
    );
}

/// Giratório de 12 raios (espera). `phase` de 0 a 1 = uma volta; o raio mais forte
/// é o da vez e os seguintes vão sumindo.
pub fn spinner(c: &mut Canvas, cx: f32, cy: f32, r: f32, phase: f32, color: Color) {
    let head = (phase.fract() * 12.0).floor() as i32;
    let width = (r * 0.2).max(1.5);
    for i in 0..12 {
        let k = (head - i).rem_euclid(12) as f32;
        let alpha = 1.0 - k / 12.0 * 0.85;
        let a = i as f32 / 12.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (s, co) = a.sin_cos();
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(cx + co * r * 0.5, cy + s * r * 0.5);
        pb.line_to(cx + co * (r - width / 2.0), cy + s * (r - width / 2.0));
        c.stroke_round(pb.finish(), &solid(with_alpha(color, color.alpha() * alpha)), width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPU mode: a drawing still painted on the CPU (a big free shape) inside a clip comes
    /// out cut to the clip, and the surface (shared with the clip) is left clear.
    #[test]
    fn a_cpu_drawing_in_a_gpu_clip_is_cut_and_leaves_the_surface_clear() {
        let mut c = Canvas::new(300.0, 300.0, 1.0).unwrap();
        c.start_gpu();
        c.set_clip(Some([100, 100, 200, 160]));
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, 0.0);
        pb.line_to(300.0, 10.0);
        pb.line_to(290.0, 300.0);
        pb.line_to(5.0, 280.0);
        pb.close();
        c.fill(pb.finish(), &solid(rgba(200, 30, 30, 255)));
        c.set_clip(None);
        let cmds = c.take_gpu();
        assert!(c.data().iter().all(|v| *v == 0), "the surface is clear");
        let mut out = Pixmap::new(300, 300).unwrap();
        crate::gpu::replay(&cmds, &mut out);
        let at = |x: u32, y: u32| out.data()[((y * 300 + x) * 4 + 3) as usize];
        assert_eq!(at(150, 130), 255, "inside the clip");
        assert_eq!(at(50, 50), 0, "outside the clip");
        assert_eq!(at(250, 250), 0, "outside the clip");
        assert_eq!(at(150, 170), 0, "just below the clip");
    }

    fn px(c: &Canvas, x: u32, y: u32) -> (u8, u8, u8) {
        let i = ((y * c.px_width() + x) * 4) as usize;
        let d = c.data();
        (d[i], d[i + 1], d[i + 2])
    }

    #[test]
    fn progresso_pela_metade() {
        let mut c = Canvas::new(100.0, 12.0, 1.0).unwrap();
        c.clear(Color::WHITE);
        progress_bar(&mut c, 0.0, 0.0, 100.0, 12.0, Some(0.5), 0.0, rgba(45, 120, 230, 255));
        let (r, _, b) = px(&c, 25, 7);
        assert!(b > r + 40, "metade cheia deve ser azul: {r} {b}");
        let (r, g, b) = px(&c, 75, 7);
        assert!(r.abs_diff(b) < 10 && g.abs_diff(b) < 10, "metade vazia deve ser cinza: {r} {g} {b}");
    }

    #[test]
    fn listras_andam_com_a_fase() {
        let accent = rgba(45, 120, 230, 255);
        let mut a = Canvas::new(60.0, 12.0, 1.0).unwrap();
        let mut b = Canvas::new(60.0, 12.0, 1.0).unwrap();
        progress_bar(&mut a, 0.0, 0.0, 60.0, 12.0, None, 0.0, accent);
        progress_bar(&mut b, 0.0, 0.0, 60.0, 12.0, None, 0.5, accent);
        assert_ne!(a.data(), b.data());
    }

    /// Cena de teste: fundo listrado, área recortada copiada e um botão de gel
    /// cuja cor depende de `t` (como o pulso do botão padrão).
    fn scene(c: &mut Canvas, t: f32) {
        let (a, b) = (rgba(236, 236, 236, 255), rgba(242, 242, 242, 255));
        c.clear(a);
        c.pinstripes(0.0, 0.0, c.w, c.h, a, b);
        let mut sc = Canvas::new(60.0, 30.0, c.scale).unwrap();
        sc.fill(rrect(2.0, 2.0, 56.0, 26.0, 6.0), &solid(rgba(30, 90, 200, 160)));
        c.draw_canvas(&sc, 5.0, 5.0);
        gel_rect(c, 40.0, 50.0, 70.0, 22.0, 11.0, mix(rgba(40, 110, 220, 255), rgba(150, 200, 250, 255), t));
        c.stroke(rrect(1.0, 1.0, c.w - 2.0, c.h - 2.0, 4.0), &solid(rgba(0, 0, 0, 90)), 1.0);
    }

    #[test]
    fn redesenho_parcial_igual_ao_inteiro() {
        for scale in [1.0, 1.5, 2.0] {
            let mut full = Canvas::new(120.0, 90.0, scale).unwrap();
            scene(&mut full, 0.8);
            let mut part = Canvas::new(120.0, 90.0, scale).unwrap();
            scene(&mut part, 0.1);
            // Só a área do botão (com folga) é refeita.
            let r = [((38.0 * scale) as i32), ((48.0 * scale) as i32), ((112.0 * scale).ceil() as i32), ((74.0 * scale).ceil() as i32)];
            part.set_clip(Some(r));
            scene(&mut part, 0.8);
            part.set_clip(None);
            let pw = full.px_width() as usize;
            // Os degradês podem arredondar 1 nível diferente com a origem deslocada
            // (invisível); mais que isso é erro.
            let far = |a: &[u8], b: &[u8]| a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > 1);
            let bad: Vec<_> = full.data().chunks(4).zip(part.data().chunks(4)).enumerate().filter(|(_, (a, b))| far(a, b)).map(|(i, (a, b))| (i % pw, i / pw, a.to_vec(), b.to_vec())).take(5).collect();
            assert!(bad.is_empty(), "escala {scale}: parcial difere do inteiro: {bad:?}");
        }
    }

    #[test]
    fn recorte_nao_toca_fora() {
        let mut c = Canvas::new(40.0, 40.0, 1.0).unwrap();
        c.clear(rgba(255, 0, 0, 255));
        let before = c.data().to_vec();
        c.set_clip(Some([10, 10, 20, 20]));
        c.clear(rgba(0, 0, 255, 255));
        c.pinstripes(0.0, 0.0, 40.0, 40.0, rgba(0, 255, 0, 255), rgba(0, 0, 0, 255));
        c.fill(rrect(0.0, 0.0, 40.0, 40.0, 5.0), &solid(rgba(0, 0, 0, 128)));
        c.set_clip(None);
        for y in 0..40 {
            for x in 0..40 {
                let i = (y * 40 + x) * 4;
                let inside = (10..20).contains(&x) && (10..20).contains(&y);
                assert_eq!(c.data()[i..i + 4] == before[i..i + 4], !inside, "pixel ({x}, {y})");
            }
        }
    }

    /// Uma cena com o que as janelas usam: fundo listrado, metal, degradê,
    /// caminhos, linhas finas, imagem, área com recorte e cantos arredondados.
    fn cena(c: &mut Canvas, sel: usize, scroll: f32, extra: bool) {
        c.clear(Color::WHITE);
        c.pinstripes(0.0, 0.0, 200.0, 150.0, rgba(236, 236, 236, 255), rgba(244, 244, 244, 255));
        c.brushed_metal(0.0, 0.0, 200.0, 30.0, rgba(220, 220, 220, 255), rgba(180, 180, 180, 255));
        c.metal_sheen(0.0, 0.0, 200.0, 30.0, 200.0);
        c.fill_rect(10.0, 40.0, 80.0, 20.0, &vgrad(40.0, 60.0, &[(0.0, rgba(250, 250, 250, 255)), (1.0, rgba(200, 200, 210, 255))]));
        // Beiradas fracionárias (folha do Editor com zoom), lisas e em degradê.
        c.fill_rect(100.3, 34.6, 40.4, 110.2, &solid(rgba(255, 255, 255, 255)));
        c.fill_rect(99.3, 34.6, 1.0, 110.2, &solid(rgba(90, 90, 96, 120)));
        c.fill_rect(141.7, 36.2, 9.5, 100.0, &vgrad(36.2, 136.2, &[(0.0, rgba(250, 120, 120, 255)), (1.0, rgba(100, 200, 210, 255))]));
        // Lista com rolagem: só dentro da caixa.
        let s = c.scale;
        let old = c.clip();
        c.set_clip(Some([(20.0 * s) as i32, (70.0 * s) as i32, (180.0 * s) as i32, (140.0 * s) as i32]));
        for i in 0..8 {
            let y = 70.0 + i as f32 * 12.0 - scroll;
            if i == sel {
                c.fill_rect(20.0, y, 160.0, 12.0, &solid(rgba(56, 117, 215, 255)));
            }
            c.fill(rrect(24.0, y + 2.0, 8.0, 8.0, 2.0), &solid(rgba(90, 90, 200, 255)));
            c.hline(20.0, y + 11.5, 160.0, rgba(0, 0, 0, 30));
        }
        c.set_clip(old);
        c.stroke(rrect(20.5, 70.5, 159.0, 69.0, 3.0), &solid(rgba(0, 0, 0, 90)), 1.0);
        let mut img = Pixmap::new(6, 6).unwrap();
        img.fill(Color::from_rgba8(200, 30, 30, 255));
        c.blit_pixmap(&img, 150.0, 40.0);
        if extra {
            c.fill(circle(100.0, 50.0, 6.0), &solid(rgba(0, 160, 0, 200)));
        }
        c.clip_bottom_corners(6.0);
    }

    /// Redesenhar só onde a lista de operações mudou dá o mesmo que redesenhar tudo.
    #[test]
    fn anotado_parcial_igual_ao_inteiro() {
        let cases: [((usize, f32, bool), (usize, f32, bool)); 5] = [
            ((1, 0.0, false), (3, 0.0, false)),
            ((1, 0.0, false), (1, 0.0, true)),
            ((1, 0.0, true), (1, 0.0, false)),
            ((2, 0.0, false), (2, 7.0, false)),
            ((0, 0.0, false), (0, 0.0, false)),
        ];
        for scale in [1.0, 1.5] {
            for (a, b) in cases {
                let mut c = Canvas::new(200.0, 150.0, scale).unwrap();
                c.start_record(false);
                cena(&mut c, a.0, a.1, a.2);
                let old = c.take_record();
                // Anota B sem pintar.
                c.start_record(true);
                cena(&mut c, b.0, b.1, b.2);
                let new = c.take_record();
                let rects = merge_rects(diff_ops(&old, &new), 3);
                if a == b {
                    assert!(rects.is_empty(), "nada mudou: {rects:?}");
                }
                for r in &rects {
                    c.set_region(Some(*r));
                    cena(&mut c, b.0, b.1, b.2);
                    c.set_region(None);
                }
                let mut full = Canvas::new(200.0, 150.0, scale).unwrap();
                cena(&mut full, b.0, b.1, b.2);
                let (w, d1, d2) = (c.px_width() as usize, c.data(), full.data());
                let bad = (0..d1.len() / 4).find(|i| d1[i * 4..i * 4 + 4] != d2[i * 4..i * 4 + 4]);
                assert!(bad.is_none(), "escala {scale}, {a:?} → {b:?}: pixel ({}, {}) difere; áreas {rects:?}", bad.unwrap() % w, bad.unwrap() / w);
                // E a área redesenhada é bem menor que a janela.
                let total: i64 = rects.iter().map(|r| area(*r)).sum();
                assert!(total < (c.px_width() * c.px_height()) as i64 / 2, "{a:?} → {b:?}: {rects:?}");
            }
        }
    }

    /// Uma tela de texto que rolou (milhares de letras mudadas) não pode custar
    /// segundos para juntar: era o cubo da quantidade.
    #[test]
    fn junta_milhares_de_retangulos_depressa() {
        let mut rs = Vec::new();
        for row in 0..60 {
            for col in 0..200 {
                rs.push([col * 8 - 4, row * 16 - 4, col * 8 + 12, row * 16 + 20]);
            }
        }
        let t = std::time::Instant::now();
        let out = merge_rects(rs.clone(), 3);
        assert!(t.elapsed() < std::time::Duration::from_millis(100), "{:?}", t.elapsed());
        assert!(!out.is_empty() && out.len() <= 3);
        // Nada do que mudou fica de fora.
        for r in &rs {
            assert!(out.iter().any(|o| o[0] <= r[0] && o[1] <= r[1] && o[2] >= r[2] && o[3] >= r[3]), "{r:?} fora de {out:?}");
        }
        // Duas letras distantes na mesma linha continuam duas áreas pequenas... com muitas outras juntas.
        let mut few: Vec<[i32; 4]> = (0..40).map(|k| [k * 8, 0, k * 8 + 8, 16]).collect();
        few.push([1500, 900, 1508, 916]);
        let out = merge_rects(few, 3);
        assert_eq!(out.len(), 2, "{out:?}");
    }

    #[test]
    fn diferencas_com_insercao() {
        let op = |k: u64, x: i32| Op { rect: [x, 0, x + 10, 10], key: k };
        let old = [op(1, 0), op(2, 10), op(3, 20), op(4, 30)];
        let new = [op(1, 0), op(9, 50), op(2, 10), op(3, 20), op(4, 30)];
        assert_eq!(diff_ops(&old, &new), vec![[50, 0, 60, 10]]);
        assert_eq!(diff_ops(&new, &old), vec![[50, 0, 60, 10]]);
        let changed = [op(1, 0), op(7, 10), op(3, 20), op(4, 30)];
        let mut d = diff_ops(&old, &changed);
        d.sort();
        d.dedup();
        assert_eq!(d, vec![[10, 0, 20, 10]]);
        // Dois retângulos longe um do outro ficam separados; perto, viram um.
        assert_eq!(merge_rects(vec![[0, 0, 10, 10], [1000, 1000, 1010, 1010]], 3).len(), 2);
        assert_eq!(merge_rects(vec![[0, 0, 10, 10], [12, 0, 20, 10]], 3), vec![[0, 0, 20, 10]]);
    }
}

#[cfg(test)]
mod rect_in_rrect_tests {
    use super::rect_in_rrect;

    #[test]
    fn a_segment_keeps_the_corners_it_touches() {
        let c = [10.0, 10.0, 90.0, 22.0];
        let rc = [5.0; 4];
        // The first segment: the left corners; the middle one: none; the last: the right.
        assert_eq!(rect_in_rrect([0.0, 0.0, 40.0, 50.0], c, rc), Some(([10.0, 10.0, 30.0, 22.0], [5.0, 0.0, 0.0, 5.0])));
        assert_eq!(rect_in_rrect([40.0, 10.0, 30.0, 22.0], c, rc), Some(([40.0, 10.0, 30.0, 22.0], [0.0; 4])));
        assert_eq!(rect_in_rrect([70.0, 0.0, 60.0, 50.0], c, rc), Some(([70.0, 10.0, 30.0, 22.0], [0.0, 5.0, 5.0, 0.0])));
        // The whole of it.
        assert_eq!(rect_in_rrect([0.0, 0.0, 200.0, 200.0], c, rc), Some((c, rc)));
        // Outside: nothing.
        assert_eq!(rect_in_rrect([200.0, 0.0, 10.0, 10.0], c, rc).unwrap().0[2], 0.0);
        // An edge that crosses the curve of a corner is not a rounded rectangle: the mask.
        assert_eq!(rect_in_rrect([12.0, 0.0, 40.0, 50.0], c, rc), None);
        assert_eq!(rect_in_rrect([10.0, 12.0, 2.0, 5.0], c, rc), None);
        assert_eq!(rect_in_rrect([0.0, 0.0, 12.0, 50.0], c, rc), None);
    }
}

