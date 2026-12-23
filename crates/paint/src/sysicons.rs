//! Ícones dos temas do sistema (padrão freedesktop: /usr/share/icons, ~/.local/share/icons),
//! em PNG ou SVG, seguindo a herança dos temas (Inherits) até o hicolor. Usado para
//! os apps de fora (o ícone de verdade de cada um) e, com um tema escolhido nas
//! Preferências, também para os apps e as pastas do Glove.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tiny_skia::{IntSize, Pixmap};

/// Uma pasta de um tema: tamanho nominal, escala e se é vetorial.
struct Dir {
    path: String,
    size: u32,
    scale: u32,
    scalable: bool,
}

struct Theme {
    roots: Vec<PathBuf>,
    dirs: Vec<Dir>,
    inherits: Vec<String>,
}

fn base_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        v.push(h.join(".local/share/icons"));
        v.push(h.join(".icons"));
    }
    let data = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(data.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("icons")));
    v
}

fn load_theme(name: &str) -> Option<Theme> {
    let roots: Vec<PathBuf> = base_dirs().into_iter().map(|b| b.join(name)).filter(|p| p.is_dir()).collect();
    let index = roots.iter().find_map(|r| std::fs::read_to_string(r.join("index.theme")).ok())?;
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut cur = String::new();
    for l in index.lines() {
        let l = l.trim();
        if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            cur = s.to_string();
        } else if let Some((k, v)) = l.split_once('=') {
            sections.entry(cur.clone()).or_default().insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let head = sections.get("Icon Theme")?;
    let inherits = head.get("Inherits").map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    let mut list: Vec<String> = head.get("Directories").map(|v| v.split(',').map(|s| s.trim().to_string()).collect()).unwrap_or_default();
    if let Some(more) = head.get("ScaledDirectories") {
        list.extend(more.split(',').map(|s| s.trim().to_string()));
    }
    let dirs = list
        .into_iter()
        .filter(|d| !d.is_empty())
        .map(|d| {
            let s = sections.get(&d);
            let num = |k: &str, def: u32| s.and_then(|s| s.get(k)).and_then(|v| v.parse().ok()).unwrap_or(def);
            let size = num("Size", 48);
            Dir { scalable: s.and_then(|s| s.get("Type")).is_some_and(|t| t == "Scalable"), size, scale: num("Scale", 1), path: d }
        })
        .collect();
    Some(Theme { roots, dirs, inherits })
}

/// O tema está instalado (alguma pasta de ícones tem o index.theme dele).
pub fn has_theme(id: &str) -> bool {
    base_dirs().iter().any(|b| b.join(id).join("index.theme").is_file())
}

/// Temas instalados com ícones (não os só de cursor): (pasta, nome para mostrar).
pub fn installed_themes() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for b in base_dirs() {
        let Ok(rd) = std::fs::read_dir(&b) else { continue };
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if out.iter().any(|(i, _)| *i == id) || id == "hicolor" || id == "default" || id == "locolor" {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path().join("index.theme")) else { continue };
            if !text.contains("Directories=") {
                continue;
            }
            let name = text.lines().find_map(|l| l.strip_prefix("Name=")).unwrap_or(&id).trim().to_string();
            out.push((id, name));
        }
    }
    out.sort_by_key(|(_, n)| n.to_lowercase());
    out
}

struct Lookup {
    themes: HashMap<String, Option<Theme>>,
    found: HashMap<(String, String, u32), Option<PathBuf>>,
}

fn lookup() -> &'static Mutex<Lookup> {
    static L: OnceLock<Mutex<Lookup>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(Lookup { themes: HashMap::new(), found: HashMap::new() }))
}

/// Arquivo do ícone `name` no tema `theme` (ou nos que ele herda), perto de `px`.
pub fn find(theme: &str, name: &str, px: u32) -> Option<PathBuf> {
    find_with(theme, name, px, false)
}

/// Como `find`; com `full`, o desenho vetorial (o colorido) vem antes das pastas de
/// tamanho fixo: nos temas do Mide (WhiteSur), os de 16 a 24 px são só contorno.
fn find_with(theme: &str, name: &str, px: u32, full: bool) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Path::new(name).is_file().then(|| PathBuf::from(name));
    }
    let mut l = lookup().lock().ok()?;
    let key = (theme.to_string(), name.to_string(), if full { px | 1 << 31 } else { px });
    if let Some(f) = l.found.get(&key) {
        return f.clone();
    }
    // Cadeia de temas: o escolhido, os que ele herda, e o hicolor no fim.
    let mut chain: Vec<String> = vec![theme.to_string()];
    let mut i = 0;
    while i < chain.len() && chain.len() < 12 {
        let t = chain[i].clone();
        if !l.themes.contains_key(&t) {
            let loaded = load_theme(&t);
            l.themes.insert(t.clone(), loaded);
        }
        if let Some(Some(th)) = l.themes.get(&t) {
            for inh in &th.inherits {
                if !chain.contains(inh) {
                    chain.push(inh.clone());
                }
            }
        }
        i += 1;
    }
    if !chain.iter().any(|t| t == "hicolor") {
        chain.push("hicolor".into());
        if !l.themes.contains_key("hicolor") {
            let h = load_theme("hicolor");
            l.themes.insert("hicolor".into(), h);
        }
    }
    let mut result = None;
    'themes: for t in &chain {
        let Some(Some(th)) = l.themes.get(t) else { continue };
        // A pasta de tamanho mais próximo (vetorial conta como qualquer tamanho).
        let mut best: Option<(u32, PathBuf)> = None;
        for d in &th.dirs {
            for root in &th.roots {
                for ext in ["svg", "png"] {
                    let f = root.join(&d.path).join(format!("{name}.{ext}"));
                    if f.is_file() {
                        let dist = size_distance(d, px, full);
                        if best.as_ref().is_none_or(|(b, _)| dist < *b) {
                            best = Some((dist, f));
                        }
                    }
                }
            }
        }
        if let Some((_, f)) = best {
            result = Some(f);
            break 'themes;
        }
    }
    if result.is_none() {
        result = ["/usr/share/pixmaps"].iter().flat_map(|d| ["png", "svg", "xpm"].map(|e| Path::new(d).join(format!("{name}.{e}")))).find(|p| p.is_file() && p.extension().is_some_and(|e| e != "xpm"));
    }
    l.found.insert(key, result.clone());
    result
}

thread_local! {
    /// Imagens já prontas: (arquivo, lado em pixels) → imagem.
    static RASTER: RefCell<Vec<((PathBuf, u32), Option<(std::rc::Rc<Pixmap>, u64)>)>> = const { RefCell::new(Vec::new()) };
}

/// Bytes das imagens de tema guardadas (para medir a memória).
pub fn raster_bytes() -> (usize, usize) {
    RASTER.with(|m| (m.borrow().len(), m.borrow().iter().filter_map(|(_, p)| p.as_ref()).map(|p| p.0.data().len()).sum()))
}

/// How far the pictures of the folder `d` are from an icon of `px` pixels (0 = the size
/// itself; `find_with` takes the nearest). Bigger ones come first (reduced, they stay sharp);
/// with `full`, the vector drawing first.
///
/// A folder for a scale above 1 (`22x22@2`) holds the drawing of a smaller icon (22) in
/// more pixels (44), with the details of the small one (an icon theme leaves out text and
/// fine lines below some size). Taken for a 44-pixel icon, it came out as at 22 (in the
/// Dock between 33 and 44 pixels, the keys of Characters without the letters and the
/// Calculator without the number): now only when no other folder has the icon.
fn size_distance(d: &Dir, px: u32, full: bool) -> u32 {
    let eff = d.size * d.scale;
    let dist = if d.scalable {
        if full { 0 } else { 1 }
    } else if full && d.size < 32 {
        // Fixos pequenos: só se não houver o vetorial.
        1000 + eff.abs_diff(px)
    } else if eff >= px {
        eff - px
    } else {
        (px - eff) * 2 + 8
    };
    if d.scale > 1 && !d.scalable {
        dist + 10_000
    } else {
        dist
    }
}

/// An icon file (PNG, SVG or XPM) as a square image of `px` pixels: the icon of an app that
/// is not installed yet (inside a package).
pub fn rasterize_file(path: &Path, px: u32) -> Option<Pixmap> {
    rasterize(path, px)
}

fn rasterize(path: &Path, px: u32) -> Option<Pixmap> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext == "svg" {
        let data = std::fs::read(path).ok()?;
        let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let k = px as f32 / size.width().max(size.height()).max(1.0);
        let mut pm = resvg::tiny_skia::Pixmap::new(px, px)?;
        let (dw, dh) = (size.width() * k, size.height() * k);
        let t = resvg::tiny_skia::Transform::from_row(k, 0.0, 0.0, k, (px as f32 - dw) / 2.0, (px as f32 - dh) / 2.0);
        resvg::render(&tree, t, &mut pm.as_mut());
        // O resvg usa outra versão do tiny-skia: os bytes (RGBA pré-multiplicado) são os mesmos.
        return Pixmap::from_vec(pm.take(), IntSize::from_wh(px, px)?);
    }
    let img = if ext.eq_ignore_ascii_case("xpm") { load_xpm(&std::fs::read_to_string(path).ok()?)? } else { Pixmap::load_png(path).ok()? };
    if img.width() == px && img.height() == px {
        return Some(img);
    }
    let mut out = Pixmap::new(px, px)?;
    let k = px as f32 / img.width().max(img.height()) as f32;
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    let (dw, dh) = (img.width() as f32 * k, img.height() as f32 * k);
    out.draw_pixmap(0, 0, img.as_ref(), &paint, tiny_skia::Transform::from_row(k, 0.0, 0.0, k, (px as f32 - dw) / 2.0, (px as f32 - dh) / 2.0), None);
    Some(out)
}

/// An XPM image (the old X11 text format some programs still ship as their icon, like
/// Eclipse and Python): the quoted strings are the header ("width height colors
/// chars-per-pixel"), the colors and the rows. Colors: `#RGB`, `#RRGGBB`, `#RRRRGGGGBBBB`,
/// `None` (transparent) or a few common names (anything else is black).
fn load_xpm(text: &str) -> Option<Pixmap> {
    // The quoted strings in order (comments and the C around them are skipped).
    let mut strings = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let end = after.find('"')?;
        strings.push(&after[..end]);
        rest = &after[end + 1..];
    }
    let mut lines = strings.into_iter();
    let head: Vec<usize> = lines.next()?.split_whitespace().take(4).map(|v| v.parse().ok()).collect::<Option<_>>()?;
    let (w, h, ncolors, cpp) = (*head.first()?, *head.get(1)?, *head.get(2)?, *head.get(3)?);
    if w == 0 || h == 0 || cpp == 0 || cpp > 4 || w > 4096 || h > 4096 {
        return None;
    }
    let mut colors: HashMap<&str, [u8; 4]> = HashMap::new();
    for _ in 0..ncolors {
        let line = lines.next()?;
        let key = line.get(..cpp)?;
        let words: Vec<&str> = line.get(cpp..)?.split_whitespace().collect();
        // The "c" (color) value; failing that, "g" (gray) or "m" (mono).
        let value = ["c", "g", "g4", "m"].iter().find_map(|k| words.iter().position(|w| w == k).and_then(|i| words.get(i + 1)));
        colors.insert(key, value.map_or([0, 0, 0, 255], |v| xpm_color(v)));
    }
    let mut pm = Pixmap::new(w as u32, h as u32)?;
    let pixels = pm.pixels_mut();
    for y in 0..h {
        let row = lines.next()?;
        for x in 0..w {
            let key = row.get(x * cpp..(x + 1) * cpp)?;
            let [r, g, b, a] = colors.get(key).copied().unwrap_or([0, 0, 0, 0]);
            pixels[y * w + x] = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
        }
    }
    Some(pm)
}

/// A color of an XPM file.
fn xpm_color(v: &str) -> [u8; 4] {
    if let Some(hex) = v.strip_prefix('#') {
        let n = hex.len() / 3;
        if n >= 1 && hex.len() == n * 3 && hex.is_ascii() {
            // Each channel keeps its two most significant digits ("#fff" counts as "#ffffff").
            let ch = |i: usize| {
                let d = &hex[i * n..(i + 1) * n];
                let d = if n == 1 { format!("{d}{d}") } else { d[..2].to_string() };
                u8::from_str_radix(&d, 16).unwrap_or(0)
            };
            return [ch(0), ch(1), ch(2), 255];
        }
        return [0, 0, 0, 255];
    }
    match v.to_ascii_lowercase().as_str() {
        "none" => [0, 0, 0, 0],
        "white" => [255, 255, 255, 255],
        "red" => [255, 0, 0, 255],
        "green" => [0, 255, 0, 255],
        "blue" => [0, 0, 255, 255],
        "yellow" => [255, 255, 0, 255],
        "gray" | "grey" => [190, 190, 190, 255],
        _ => [0, 0, 0, 255],
    }
}

/// O ícone `name` do tema, pronto para desenhar com `px` pixels de lado.
pub fn image(theme: &str, name: &str, px: u32) -> Option<std::rc::Rc<Pixmap>> {
    image_with(theme, name, px, false, None)
}

/// O desenho colorido (vetorial) do ícone, mesmo pequeno (ver `find_with`).
pub fn image_full(theme: &str, name: &str, px: u32) -> Option<std::rc::Rc<Pixmap>> {
    image_with(theme, name, px, true, None)
}

/// Um ícone simbólico (`*-symbolic`) pintado de `tint` (só a forma dele vale).
pub fn image_tinted(theme: &str, name: &str, px: u32, tint: tiny_skia::Color) -> Option<std::rc::Rc<Pixmap>> {
    image_with(theme, name, px, false, Some(tint))
}

/// The icon `name` ready, with the id the GPU keeps it by (`gpu::new_picture_id`).
/// `full`: as `image_full`.
pub fn image_keyed(theme: &str, name: &str, px: u32, full: bool) -> Option<(std::rc::Rc<Pixmap>, u64)> {
    keyed_with(theme, name, px, full, None)
}

fn image_with(theme: &str, name: &str, px: u32, full: bool, tint: Option<tiny_skia::Color>) -> Option<std::rc::Rc<Pixmap>> {
    keyed_with(theme, name, px, full, tint).map(|(p, _)| p)
}

fn keyed_with(theme: &str, name: &str, px: u32, full: bool, tint: Option<tiny_skia::Color>) -> Option<(std::rc::Rc<Pixmap>, u64)> {
    let px = px.clamp(8, 512);
    let tint = tint.map(|c| c.to_color_u8()).map(|c| [c.red(), c.green(), c.blue(), c.alpha()]);
    // A painting with a time limit (`budget`) never waits for the disk: an icon not known
    // yet is found and drawn off the frame, and comes in a next painting.
    let off_frame = crate::budget::on();
    if off_frame && !name.starts_with('/') {
        let key = (theme.to_string(), name.to_string(), if full { px | 1 << 31 } else { px });
        // Busy: the one off the frame is looking for a file right now.
        let known = lookup().try_lock().is_ok_and(|l| l.found.contains_key(&key));
        if !known {
            make_off_frame(theme, name, px, full, tint);
            return None;
        }
    }
    let path = find_with(theme, name, px, full)?;
    let key = raster_key(&path, px, tint);
    if let Some(hit) = RASTER.with(|r| r.borrow().iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
        return hit;
    }
    let img = if off_frame {
        let made = off_frame_work().lock().ok().and_then(|mut w| w.ready.remove(&key));
        let Some(made) = made else {
            make_off_frame(theme, name, px, full, tint);
            return None;
        };
        made
    } else {
        rasterize_tinted(&path, px, tint)
    };
    let img = img.map(|pm| (std::rc::Rc::new(pm), crate::gpu::new_picture_id()));
    RASTER.with(|r| {
        let mut r = r.borrow_mut();
        if r.len() >= 160 {
            r.remove(0);
        }
        r.push((key, img.clone()));
    });
    img
}

fn raster_key(path: &Path, px: u32, tint: Option<[u8; 4]>) -> (PathBuf, u32) {
    let tag = tint.map(|c| format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3])).unwrap_or_default();
    (PathBuf::from(format!("{}{tag}", path.display())), px)
}

/// The icon drawn at `px`, in one colour when `tint` is given.
fn rasterize_tinted(path: &Path, px: u32, tint: Option<[u8; 4]>) -> Option<Pixmap> {
    let mut pm = rasterize(path, px)?;
    if let Some(c) = tint {
        // Pré-multiplicado: cada pixel vira a cor pedida com o alfa dele.
        for p in pm.pixels_mut() {
            let a = p.alpha() as u32 * c[3] as u32 / 255;
            let k = |v: u8| (v as u32 * a / 255) as u8;
            *p = tiny_skia::PremultipliedColorU8::from_rgba(k(c[0]), k(c[1]), k(c[2]), a as u8).unwrap_or(*p);
        }
    }
    Some(pm)
}

type OffFrameJob = (String, String, u32, bool, Option<[u8; 4]>);

/// Icons found and drawn off the frame, for the paintings with a time limit.
struct OffFrame {
    /// Asked and not finished yet.
    pending: std::collections::HashSet<OffFrameJob>,
    /// Finished, waiting for the painting that takes them (by the key of `RASTER`).
    ready: HashMap<(PathBuf, u32), Option<Pixmap>>,
    queue: Option<std::sync::mpsc::Sender<OffFrameJob>>,
}

fn off_frame_work() -> &'static Mutex<OffFrame> {
    static W: OnceLock<Mutex<OffFrame>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(OffFrame { pending: Default::default(), ready: HashMap::new(), queue: None }))
}

/// Asks for the icon off the frame (once) and notes it as left for a next painting.
fn make_off_frame(theme: &str, name: &str, px: u32, full: bool, tint: Option<[u8; 4]>) {
    crate::budget::leave();
    let Ok(mut w) = off_frame_work().lock() else { return };
    let job: OffFrameJob = (theme.to_string(), name.to_string(), px, full, tint);
    if !w.pending.insert(job.clone()) {
        return;
    }
    if w.queue.is_none() {
        let (tx, rx) = std::sync::mpsc::channel::<OffFrameJob>();
        let started = std::thread::Builder::new().name("glove-icons".into()).spawn(move || {
            for job in rx {
                let (theme, name, px, full, tint) = &job;
                let made = find_with(theme, name, *px, *full).map(|path| (raster_key(&path, *px, *tint), rasterize_tinted(&path, *px, *tint)));
                if let Ok(mut w) = off_frame_work().lock() {
                    w.pending.remove(&job);
                    if let Some((key, img)) = made {
                        // Never taken (the painter went away): the old ones go.
                        if w.ready.len() >= 64 {
                            w.ready.clear();
                        }
                        w.ready.insert(key, img);
                    }
                }
            }
        });
        if started.is_ok() {
            w.queue = Some(tx);
        }
    }
    let sent = w.queue.as_ref().is_some_and(|q| q.send(job.clone()).is_ok());
    if !sent {
        w.pending.remove(&job);
    }
}

#[cfg(test)]
mod tests {
    use super::{size_distance, Dir};

    /// The folder `find_with` takes among `dirs` for an icon of `px` pixels.
    fn nearest(dirs: &[Dir], px: u32, full: bool) -> String {
        dirs.iter().min_by_key(|d| size_distance(d, px, full)).map(|d| d.path.clone()).unwrap_or_default()
    }

    #[test]
    fn with_a_time_limit_the_icon_comes_from_off_the_frame() {
        // An icon file of its own (no theme of the system needed).
        let dir = std::env::temp_dir().join(format!("glove-sysicons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("dot.svg");
        std::fs::write(&file, r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#f00"/></svg>"##).unwrap();
        let name = file.to_str().unwrap();
        crate::budget::start(std::time::Duration::from_secs(60));
        // The first painting does not wait for it...
        assert!(super::keyed_with("hicolor", name, 16, false, None).is_none());
        assert!(crate::budget::end());
        // ...and one of the next ones has it.
        let mut got = None;
        for _ in 0..500 {
            crate::budget::start(std::time::Duration::from_secs(60));
            got = super::keyed_with("hicolor", name, 16, false, None);
            let left = crate::budget::end();
            if got.is_some() {
                assert!(!left);
                break;
            }
            assert!(left);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(got.map(|(pm, _)| pm.width()), Some(16));
        // Without a limit it is made on the spot.
        assert!(super::keyed_with("hicolor", name, 24, false, None).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn as_pastas_arroba2_nao_servem_para_icones_maiores() {
        let dir = |size: u32, scale: u32| Dir { path: if scale > 1 { format!("{size}x{size}@{scale}") } else { format!("{size}x{size}") }, size, scale, scalable: false };
        let dirs: Vec<Dir> = [16, 22, 24, 32, 48, 64, 96, 128].iter().flat_map(|&s| [dir(s, 1), dir(s, 2)]).collect();
        // 33 to 44 pixels: the 48 reduced, not the 22 drawn in 44.
        for px in [36, 40, 44] {
            assert_eq!(nearest(&dirs, px, false), "48x48", "{px}");
        }
        assert_eq!(nearest(&dirs, 46, false), "48x48");
        assert_eq!(nearest(&dirs, 32, false), "32x32");
        assert_eq!(nearest(&dirs, 64, false), "64x64");
        assert_eq!(nearest(&dirs, 20, false), "22x22");
        // A theme with only the @2 folder: it still serves.
        assert_eq!(nearest(&[dir(22, 2)], 44, false), "22x22@2");
    }

    /// An XPM like the ones programs ship: comments, a color by name, "None", short and
    /// long hex colors, two characters per pixel.
    #[test]
    fn reads_xpm_icons() {
        let text = r#"/* XPM */
static char *icon[] = {
/* columns rows colors chars-per-pixel */
"3 2 4 2 ",
"   c None",
".. c #FF0000",
"XX c white",
"oo c #00008080ffff",
/* pixels */
"  ..XX",
"oo..  "
};"#;
        let pm = super::load_xpm(text).unwrap();
        assert_eq!((pm.width(), pm.height()), (3, 2));
        let px = |x: usize, y: usize| {
            let p = pm.pixels()[y * 3 + x].demultiply();
            (p.red(), p.green(), p.blue(), p.alpha())
        };
        assert_eq!(px(0, 0).3, 0);
        assert_eq!(px(1, 0), (255, 0, 0, 255));
        assert_eq!(px(2, 0), (255, 255, 255, 255));
        assert_eq!(px(0, 1), (0, 0x80, 0xff, 255));
        assert_eq!(px(2, 1).3, 0);
        // Broken files give nothing (no panic).
        assert!(super::load_xpm("\"2 2 1 1\", \". c #000\", \"..\"").is_none());
        assert!(super::load_xpm("not an image").is_none());
        // The real icons on this computer, when present.
        for f in ["/opt/eclipse/jee-2026-09/eclipse/icon.xpm", "/opt/sts-5.4.0.RELEASE/icon.xpm", "/usr/share/pixmaps/python3.13.xpm"] {
            if let Ok(t) = std::fs::read_to_string(f) {
                let pm = super::load_xpm(&t).unwrap_or_else(|| panic!("{f}"));
                assert!(pm.pixels().iter().any(|p| p.alpha() > 0), "{f}");
                assert!(super::rasterize(std::path::Path::new(f), 48).is_some(), "{f}");
            }
        }
    }
}
