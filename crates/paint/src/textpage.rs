//! A prévia dos arquivos de texto e de código: uma folha em pé com o canto dobrado,
//! o começo do arquivo em letra de máquina e a extensão grande em cinza (".TXT",
//! ".RS", ".JAVA"…), como o Finder. Serve ao Arquivos, à mesa e à pilha do Dock.

use std::io::Read;
use std::path::Path;

use tiny_skia::Pixmap;

use crate::draw::{rgba, solid, vgrad, Canvas};
use crate::font::Fonts;

/// Quanto do começo do arquivo se lê.
pub const HEAD_BYTES: usize = 8 * 1024;
/// O menor lado (em pontos) em que a prévia vale a pena (abaixo, o ícone de sempre).
pub const MIN_SIZE: f32 = 32.0;

/// Extensões de texto e de código (sem conferir o conteúdo).
const TEXT_EXT: &[&str] = &[
    "txt", "md", "markdown", "rst", "log", "csv", "tsv", "json", "jsonc", "toml", "yaml", "yml", "ini", "cfg", "conf", "xml", "html", "htm", "css", "scss", "less", "js", "mjs", "cjs", "jsx", "ts", "tsx", "rs", "c", "h", "cc", "cpp", "cxx", "hpp", "hh", "java", "kt", "kts", "scala", "go", "py", "rb", "php", "pl", "lua", "sh", "bash", "zsh", "fish", "swift", "m", "cs", "fs", "dart", "sql", "r", "jl", "hs", "ml", "ex", "exs", "erl", "clj", "vue", "svelte", "gradle", "cmake", "mk", "tex", "bib", "srt", "vtt", "diff", "patch", "po", "desktop", "service", "env", "gitignore", "dockerfile", "makefile",
];

/// Extensões que nunca são texto (mesmo que o começo pareça).
const BINARY_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "svg", "pdf", "zip", "gz", "xz", "bz2", "zst", "7z", "rar", "tar", "deb", "rpm", "iso", "img", "mp3", "ogg", "flac", "wav", "m4a", "mp4", "mkv", "webm", "avi", "mov", "doc", "docx", "odt", "ods", "odp", "xls", "xlsx", "ppt", "pptx", "rtf", "epub", "exe", "dll", "so", "o", "a", "class", "jar", "wasm", "ttf", "otf", "woff", "woff2", "sqlite", "db", "appimage",
];

fn ext_of(path: &Path) -> Option<String> {
    path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)
}

/// O começo é texto: UTF-8 válido (o último caractere pode estar cortado) e sem zeros.
pub fn looks_like_text(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // Cortado no meio de um caractere, no fim do pedaço lido.
        Err(e) => e.error_len().is_none() && head.len() - e.valid_up_to() < 4,
    }
}

/// O começo do arquivo (no máximo `HEAD_BYTES`).
pub fn read_head(path: &Path) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(HEAD_BYTES);
    (&mut f).take(HEAD_BYTES as u64).read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// É um arquivo de texto ou de código? Pela extensão; sem extensão conhecida, pelo
/// começo do conteúdo (só arquivos comuns e não vazios).
pub fn is_text(path: &Path) -> bool {
    let ext = ext_of(path);
    if ext.as_deref().is_some_and(|e| BINARY_EXT.contains(&e)) {
        return false;
    }
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    if ext.as_deref().is_some_and(|e| TEXT_EXT.contains(&e)) {
        return true;
    }
    read_head(path).is_some_and(|h| looks_like_text(&h))
}

/// A etiqueta grande da folha: a extensão em maiúsculas (até 5 letras).
pub fn badge(path: &Path) -> Option<String> {
    let e = path.extension()?.to_str()?.to_uppercase();
    (!e.is_empty() && e.chars().count() <= 5).then_some(e)
}

/// The color of an extension's badge (the color people know the language by); plain text
/// and the unknown ones stay grey.
pub fn badge_color(ext: &str) -> (u8, u8, u8) {
    match ext.to_ascii_lowercase().as_str() {
        "js" | "mjs" | "cjs" | "jsx" => (214, 168, 0),
        "ts" | "tsx" => (49, 120, 198),
        "rs" => (206, 90, 38),
        "py" => (55, 118, 171),
        "java" | "jar" => (200, 60, 40),
        "kt" | "kts" => (127, 82, 255),
        "c" | "h" => (85, 85, 170),
        "cpp" | "cc" | "cxx" | "hpp" => (0, 89, 156),
        "cs" => (104, 33, 122),
        "go" => (0, 160, 200),
        "rb" => (204, 52, 45),
        "php" => (119, 123, 180),
        "swift" => (240, 81, 56),
        "lua" => (0, 0, 128),
        "sh" | "bash" | "zsh" | "fish" => (60, 150, 60),
        "html" | "htm" => (228, 77, 38),
        "css" | "scss" | "sass" | "less" => (102, 51, 153),
        "json" => (40, 140, 90),
        "xml" | "svg" => (230, 120, 20),
        "yaml" | "yml" => (203, 23, 30),
        "toml" | "ini" | "conf" | "cfg" => (156, 66, 33),
        "md" | "markdown" => (50, 50, 60),
        "sql" => (0, 117, 143),
        "csv" | "tsv" => (33, 115, 70),
        "vue" => (65, 184, 131),
        "dart" => (1, 117, 194),
        _ => (140, 140, 146),
    }
}

thread_local! {
    static FONTS: (Option<Fonts>, Option<Fonts>) = (Fonts::load_mono(), Fonts::load_system());
}

/// Desenha a folha de `size` pixels de lado com o texto e a etiqueta.
pub fn render(text: &str, badge: Option<&str>, size: u32) -> Option<Pixmap> {
    let s = size as f32;
    let mut c = Canvas::new(s, s, 1.0)?;
    let (pw, ph) = (s * 0.74, s * 0.94);
    let (px, py) = (((s - pw) / 2.0).round(), ((s - ph) / 2.0).round());
    let r = s * 0.035;
    let fold = pw * 0.24;
    let page = || {
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(px + r, py);
        pb.line_to(px + pw - fold, py);
        pb.line_to(px + pw, py + fold);
        pb.line_to(px + pw, py + ph - r);
        pb.quad_to(px + pw, py + ph, px + pw - r, py + ph);
        pb.line_to(px + r, py + ph);
        pb.quad_to(px, py + ph, px, py + ph - r);
        pb.line_to(px, py + r);
        pb.quad_to(px, py, px + r, py);
        pb.close();
        pb.finish()
    };
    // Sombra no formato da folha, em camadas finas para baixo.
    for i in 1..=4 {
        let d = i as f32 * s * 0.004;
        let p = page().and_then(|p| p.transform(tiny_skia::Transform::from_translate(0.0, d)));
        c.fill(p, &solid(rgba(0, 0, 0, 14)));
    }
    c.fill(page(), &vgrad(py, py + ph, &[(0.0, rgba(255, 255, 255, 255)), (1.0, rgba(242, 242, 244, 255))]));
    c.stroke(page(), &solid(rgba(0, 0, 0, 40)), 1.0);
    FONTS.with(|(mono, sys)| {
        // As linhas: letra proporcional à folha (nos ícones pequenos vira só a textura).
        if let Some(mono) = mono {
            let font = (s / 18.0).clamp(2.2, 9.0);
            let line_h = font * 1.35;
            let margin = pw * 0.1;
            let max_lines = ((ph - 2.0 * margin) / line_h).floor().max(0.0) as usize;
            let cw = mono.measure("M", font, false).max(0.5);
            for (i, line) in text.lines().take(max_lines).enumerate() {
                let line = line.replace('\t', "    ");
                if line.trim().is_empty() {
                    continue;
                }
                let y = py + margin + i as f32 * line_h;
                // As de cima param antes da dobra.
                let room = if y < py + fold + line_h * 0.2 { pw - 2.0 * margin - fold * 0.8 } else { pw - 2.0 * margin };
                let n = (room / cw).floor().max(0.0) as usize;
                let cut: String = line.chars().take(n).collect();
                mono.draw(&mut c, &cut, px + margin, y + font, font, false, rgba(46, 46, 52, 255));
            }
        }
        // A extensão grande, na cor do tipo, por cima do conteúdo.
        if let (Some(sys), Some(b)) = (sys, badge.filter(|_| s >= MIN_SIZE)) {
            let mut fs = pw * 0.24;
            let mut w = sys.measure(b, fs, true);
            if w > pw * 0.8 {
                fs *= pw * 0.8 / w;
                w = sys.measure(b, fs, true);
            }
            let (ex, ey) = (px + (pw - w) / 2.0, py + ph * 0.66 + fs * 0.4);
            let (r, g, bl) = badge_color(b);
            sys.draw(&mut c, b, ex, ey, fs, true, rgba(r, g, bl, 225));
        }
    });
    // A dobra do canto: o verso da folha, cinza claro.
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(px + pw - fold, py);
    pb.line_to(px + pw - fold, py + fold - r);
    pb.quad_to(px + pw - fold, py + fold, px + pw - fold + r, py + fold);
    pb.line_to(px + pw, py + fold);
    pb.close();
    let flap = pb.finish();
    c.fill(flap.clone(), &solid(rgba(226, 226, 230, 255)));
    c.stroke(flap, &solid(rgba(0, 0, 0, 40)), 1.0);
    Some(c.pm)
}

/// A folha do arquivo `path` (lê o começo; `None` se não der para ler).
pub fn render_file(path: &Path, size: u32) -> Option<Pixmap> {
    let head = read_head(path)?;
    let text = String::from_utf8_lossy(&head);
    render(&text, badge(path).as_deref(), size)
}

// --- O cache das folhas ---------------------------------------------------------

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

/// A chave de uma folha: o arquivo, a marca da versão dele (data e tamanho) e o lado.
type Key = (PathBuf, u64, u32);

/// O que o cache sabe de um arquivo.
#[derive(Clone)]
pub enum Lookup {
    /// A folha pronta.
    Ready(Arc<Pixmap>),
    /// Não é texto: fica o ícone de sempre.
    NotText,
    /// Sendo feita numa thread (por ora, o ícone de sempre; pergunte de novo depois).
    Pending,
}

/// Folhas guardadas, no máximo.
const CACHE_MAX: usize = 600;

struct Cache {
    done: HashMap<Key, Option<Arc<Pixmap>>>,
    pending: std::collections::HashSet<Key>,
    jobs: Option<Sender<Key>>,
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache { done: HashMap::new(), pending: Default::default(), jobs: None }))
}

/// A marca da versão de um arquivo a partir da data (segundos) e do tamanho.
pub fn stamp(modified: Option<std::time::SystemTime>, len: u64) -> u64 {
    let t = modified.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
    t ^ len.rotate_left(32)
}

/// A marca da versão lida do disco.
pub fn stamp_of(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| stamp(m.modified().ok(), m.len()))
}

/// A folha de `path` com `side` pixels de lado: pronta, não é texto, ou pedida agora a
/// uma thread (uma só, os pedidos em fila). `stamp` muda quando o arquivo muda.
pub fn cached(path: &Path, stamp: u64, side: u32) -> Lookup {
    let key: Key = (path.to_path_buf(), stamp, side.clamp(16, 1024));
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = c.done.get(&key) {
        return v.clone().map_or(Lookup::NotText, Lookup::Ready);
    }
    if c.pending.contains(&key) {
        return Lookup::Pending;
    }
    if c.jobs.is_none() {
        let (tx, rx) = channel::<Key>();
        std::thread::Builder::new()
            .name("glove-textpage".into())
            .spawn(move || {
                while let Ok(k) = rx.recv() {
                    let page = if is_text(&k.0) { render_file(&k.0, k.2).map(Arc::new) } else { None };
                    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
                    c.pending.remove(&k);
                    if c.done.len() >= CACHE_MAX {
                        // Simples: começa de novo (as que estão à vista voltam logo).
                        c.done.clear();
                    }
                    c.done.insert(k, page);
                }
            })
            .ok();
        c.jobs = Some(tx);
    }
    if c.jobs.as_ref().is_some_and(|j| j.send(key.clone()).is_ok()) {
        c.pending.insert(key);
    }
    Lookup::Pending
}

/// Ainda há folhas sendo feitas (o app pede um quadro daqui a pouco para mostrá-las).
pub fn pending() -> bool {
    !cache().lock().unwrap_or_else(|e| e.into_inner()).pending.is_empty()
}

/// O lado (pixels) em que a folha é feita para um ícone de `px` pixels: o degrau acima.
pub fn side_step(px: u32) -> u32 {
    const STEPS: [u32; 11] = [32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024];
    STEPS.iter().copied().find(|&s| s >= px).unwrap_or(1024)
}

/// Desenha a folha pronta em `(x, y)` com `s` pontos de lado (no canvas de escala
/// qualquer). Falso quando não há folha (o app desenha o ícone de sempre).
pub fn draw_cached(c: &mut Canvas, path: &Path, stamp: u64, x: f32, y: f32, s: f32) -> bool {
    if s < MIN_SIZE {
        return false;
    }
    let k = c.scale;
    // Em degraus: um ícone que muda de tamanho (nas transições) usa a mesma folha, escalada.
    let side = side_step((s * k).round() as u32);
    let Lookup::Ready(pm) = cached(path, stamp, side) else { return false };
    let f = s * k / pm.width() as f32;
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    let remap = std::mem::replace(&mut c.dark_remap, false);
    c.draw_pixmap_t(pm.as_ref().as_ref(), &paint, tiny_skia::Transform::from_scale(f, f).post_translate((x * k).round(), (y * k).round()));
    c.dark_remap = remap;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("glove-textpage-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn knows_text_from_binary() {
        assert!(is_text(&tmp("a.rs", b"fn main() {}\n")));
        assert!(is_text(&tmp("LEIAME", "Olá, mundo\n".as_bytes())));
        assert!(!is_text(&tmp("blob", &[0x7f, b'E', b'L', b'F', 0, 0, 1])));
        assert!(!is_text(&tmp("foto.png", b"not really a png")));
        assert!(!is_text(&tmp("vazio.txt", b"")));
        // Cortado no meio de um "ã" no fim do pedaço: ainda é texto.
        let mut b = "maçã".as_bytes().to_vec();
        b.pop();
        assert!(looks_like_text(&b));
    }

    #[test]
    fn sizes_go_in_steps() {
        assert_eq!(side_step(20), 32);
        assert_eq!(side_step(64), 64);
        assert_eq!(side_step(65), 96);
        assert_eq!(side_step(5000), 1024);
    }

    #[test]
    fn badges_have_the_language_color() {
        assert_eq!(badge_color("JS"), (214, 168, 0));
        assert_ne!(badge_color("CSS"), badge_color("TXT"));
        assert_eq!(badge_color("TXT"), (140, 140, 146));
    }

    #[test]
    fn badge_is_the_short_extension() {
        assert_eq!(badge(Path::new("x/Main.java")).as_deref(), Some("JAVA"));
        assert_eq!(badge(Path::new("a.txt")).as_deref(), Some("TXT"));
        assert_eq!(badge(Path::new("a.verylong")), None);
        assert_eq!(badge(Path::new("Makefile")), None);
    }

    #[test]
    fn page_has_lines_and_the_badge() {
        let text = "fn main() {\n    println!(\"olá\");\n}\n".repeat(10);
        let Some(pm) = render(&text, Some("RS"), 128) else { panic!("sem folha") };
        let px = |x: u32, y: u32| {
            let p = pm.pixel(x, y).unwrap();
            (p.red(), p.green(), p.blue(), p.alpha())
        };
        // Fora da folha: transparente nos cantos.
        assert_eq!(px(1, 1).3, 0);
        // Linhas escuras no alto da folha (onde está o texto).
        let dark = (20..60).flat_map(|y| (25..90).map(move |x| (x, y))).filter(|&(x, y)| { let p = px(x, y); p.3 > 200 && (p.0 as u32) < 120 }).count();
        assert!(dark > 30, "linhas escuras: {dark}");
        // A etiqueta: pixels cinza-médios perto de 2/3 da altura.
        let grey = (75..100).flat_map(|y| (30..98).map(move |x| (x, y))).filter(|&(x, y)| { let p = px(x, y); p.3 > 200 && (110..175).contains(&p.0) && (p.0 as i32 - p.2 as i32).abs() < 12 }).count();
        assert!(grey > 40, "etiqueta: {grey}");
    }

    /// Grava folhas de exemplo em $GLOVE_TEXTPAGE_OUT (para olhar): `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn write_samples() {
        let Some(dir) = std::env::var_os("GLOVE_TEXTPAGE_OUT") else { return };
        let src = "fn main() {\n    let page = render(text, badge, 128);\n    println!(\"{page:?}\");\n}\n".repeat(8);
        for (size, b) in [(128, "RS"), (64, "TXT"), (48, "JAVA"), (256, "JS")] {
            render(&src, Some(b), size).unwrap().save_png(std::path::Path::new(&dir).join(format!("page-{size}.png"))).unwrap();
        }
    }
}
