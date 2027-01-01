//! Diálogo Abrir/Salvar em colunas, como folha da janela (10.3): lugares à
//! esquerda, pastas em colunas, "Salvar como:" e Nova Pasta no modo salvar.
//! O app guarda um `FileBrowser` enquanto a folha está aberta e chama
//! `Ui::file_sheet` a cada quadro, até vir uma escolha.

use glove_config::tr;
use std::path::{Path, PathBuf};

use glove_paint::{
    draw::*,
    icons::{self, Icon},
};

use crate::{ui::Key, Rect, Ui};

const ROW: f32 = 18.0;
const COL_W: f32 = 168.0;
const SIDE_W: f32 = 120.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Open,
    Save,
    /// Escolher uma pasta (a que está aberta na última coluna).
    Folder,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Picked(PathBuf),
    Cancelled,
}

pub struct FileBrowser {
    pub mode: Mode,
    /// Colunas abertas (a primeira é a pasta inicial).
    columns: Vec<PathBuf>,
    /// Arquivo escolhido (modo abrir).
    selected: Option<PathBuf>,
    /// Nome do arquivo (modo salvar).
    pub name: String,
    /// Extensões aceitas ao abrir (vazio = todas), sem ponto e em minúsculas.
    pub filter: Vec<String>,
    scroll: Vec<f32>,
    error: Option<String>,
    first: bool,
    /// Nova pasta: o nome sendo digitado e se o campo acabou de aparecer (pega o teclado).
    new_folder: Option<String>,
    new_folder_first: bool,
    /// O nome padrão ainda está intacto: aparece selecionado e a primeira tecla o troca.
    new_folder_fresh: bool,
    /// O conteúdo de cada pasta, lido uma vez (ler o disco a cada quadro travava a folha).
    listing: std::collections::HashMap<PathBuf, std::rc::Rc<Vec<(String, PathBuf, bool)>>>,
    /// Ocupa a janela toda (janela própria de Abrir/Salvar), sem folha nem fundo escurecido.
    pub whole_window: bool,
    /// Tamanho da janela antes de crescer para caber a folha (volta a ele ao fechar).
    grown_from: Option<(f32, f32)>,
    /// Título e botão próprios (Inserir Imagem…), no lugar de Abrir.
    labels: Option<(String, String)>,
    /// Tamanho que o usuário deu à folha arrastando o canto (dentro da janela do app).
    sheet_size: Option<(f32, f32)>,
    /// Arrastando o canto da folha: onde o mouse pegou e o tamanho naquele momento.
    grip: Option<(f32, f32, f32, f32)>,
    /// In the Glove the sheet opens as a window of its own: the request it is waiting on.
    pub(crate) native_key: Option<u64>,
    /// Save: the formats offered (name shown, extension without the dot) and the one chosen;
    /// choosing one changes the extension of the name.
    pub formats: Vec<(String, String)>,
    pub format: usize,
    /// The disks for the sidebar, read again every 2 s: the mounted ones (pendrives, a
    /// second disk) and the ones nobody mounted (a click mounts them).
    volumes: Option<(std::time::Instant, Vec<glove_config::discos::Mount>, Vec<glove_config::discos::Unmounted>)>,
    /// A disk being mounted (udisks may be asking the admin password): its device and the answer.
    mounting: Option<(String, std::sync::mpsc::Receiver<Result<PathBuf, String>>)>,
    /// The file chosen, shown in a column of its own after the folders (as the Finder does).
    preview: Option<Preview>,
}

/// The preview of the file chosen: its picture (read in a thread, made small), its size on
/// the disk and, for a picture, its size in pixels.
struct Preview {
    path: PathBuf,
    bytes: Option<u64>,
    reading: Option<std::sync::mpsc::Receiver<Option<(glove_paint::Pixmap, u32, u32)>>>,
    image: Option<(glove_paint::Pixmap, u32, u32)>,
}

/// The longest side of a preview picture, in pixels (a photo of 5K is read once and made this
/// small: drawn at every frame, the whole one would weigh).
const PREVIEW_PX: u32 = 480;

impl Preview {
    fn new(path: PathBuf) -> Self {
        let bytes = std::fs::metadata(&path).ok().map(|m| m.len());
        let reading = glove_paint::image::format_of(&path).map(|_| {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(glove_paint::image::decode(&p).ok().map(|img| {
                    let (w, h) = (img.width(), img.height());
                    (shrink(img, PREVIEW_PX), w, h)
                }));
            });
            rx
        });
        Preview { path, bytes, reading, image: None }
    }
}

/// A picture made as small as `max` on its longest side (smaller ones as they are).
fn shrink(img: glove_paint::Pixmap, max: u32) -> glove_paint::Pixmap {
    let (w, h) = (img.width(), img.height());
    if w.max(h) <= max {
        return img;
    }
    let k = max as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let Some(mut out) = glove_paint::Pixmap::new(nw, nh) else { return img };
    let paint = glove_paint::tiny_skia::PixmapPaint { quality: glove_paint::tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    out.draw_pixmap(0, 0, img.as_ref(), &paint, glove_paint::tiny_skia::Transform::from_scale(k, k), None);
    out
}

/// "12 KB", "1,5 MB" (as the Finder: 1000 to the kilobyte).
fn size_label(b: u64) -> String {
    let v = glove_config::virgula();
    let one = |x: f64, unit: &str| if x >= 100.0 || (x.fract() * 10.0).round() == 0.0 { format!("{} {unit}", x.round() as u64) } else { format!("{}{v}{} {unit}", x.trunc() as u64, ((x.fract() * 10.0).round() as u64).min(9)) };
    match b {
        0..1000 => tr!("{} bytes", b),
        1000..1_000_000 => one(b as f64 / 1e3, "KB"),
        1_000_000..1_000_000_000 => one(b as f64 / 1e6, "MB"),
        _ => one(b as f64 / 1e9, "GB"),
    }
}

/// Tamanho da folha dentro de uma janela `(w, h)`: o que o usuário pediu (ou o
/// padrão), sem passar da janela nem ficar pequena demais para usar.
fn sheet_fit(asked: Option<(f32, f32)>, default_h: f32, w: f32, h: f32) -> (f32, f32) {
    let (aw, ah) = asked.unwrap_or((620.0, default_h));
    let max_h = (h - 8.0).max(0.0);
    (aw.min(w - 24.0).max(320.0), ah.max(240.0).min(max_h))
}

/// A path to show in `max_w` points: the home as "~"; too long, "…/" in place of the first
/// folders, and the name itself cut in the middle (keeping its end, the extension) only when
/// it alone does not fit.
fn path_label(fonts: &glove_paint::Fonts, p: &Path, px: f32, max_w: f32) -> String {
    let h = home();
    let shown = match p.strip_prefix(&h) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    };
    let fits = |t: &str| fonts.measure(t, px, false) <= max_w;
    if fits(&shown) {
        return shown;
    }
    let parts: Vec<&str> = shown.split('/').collect();
    for skip in 1..parts.len() {
        let t = format!("…/{}", parts[skip..].join("/"));
        if fits(&t) {
            return t;
        }
    }
    // The name alone is too long: its middle goes.
    let name: Vec<char> = parts.last().copied().unwrap_or("").chars().collect();
    let (mut a, mut b) = (name.len() / 2, name.len() / 2);
    while a > 0 {
        let t: String = name[..a].iter().chain(std::iter::once(&'…')).chain(name[b..].iter()).collect();
        if fits(&t) {
            return t;
        }
        a -= 1;
        b = (b + 1).min(name.len());
    }
    "…".to_string()
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()))
}

/// Pasta do usuário (user-dirs.dirs), se existir.
fn user_dir(key: &str) -> Option<PathBuf> {
    let h = home();
    let text = std::fs::read_to_string(h.join(".config/user-dirs.dirs")).ok()?;
    let line = text.lines().find(|l| l.starts_with(&format!("XDG_{key}_DIR=")))?;
    let v = line.split_once('=')?.1.trim().trim_matches('"');
    let p = match v.strip_prefix("$HOME") {
        Some(rest) => h.join(rest.trim_start_matches('/')),
        None => PathBuf::from(v),
    };
    (p != h && p.is_dir()).then_some(p)
}

fn icon_for(p: &Path, dir: bool) -> Icon {
    if dir {
        return Icon::Folder;
    }
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => Icon::Picture,
        "txt" | "md" | "rs" | "toml" | "json" | "log" | "conf" | "csv" | "sh" | "py" => Icon::Document,
        _ => Icon::File,
    }
}

/// Itens de uma pasta (sem ocultos): pastas primeiro, por nome.
fn list(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<(String, PathBuf, bool)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (!name.starts_with('.')).then(|| {
                let p = e.path();
                let d = p.is_dir();
                (name, p, d)
            })
        })
        .collect();
    v.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    v
}

impl FileBrowser {
    /// Abrir, começando em `dir` (ou na pasta pessoal).
    pub fn open(dir: Option<PathBuf>, filter: &[&str]) -> Self {
        Self::new(Mode::Open, dir, String::new(), filter)
    }

    /// Troca o título e o botão (Abrir) por outros: "Inserir Imagem", "Inserir".
    pub fn labeled(mut self, title: &str, button: &str) -> Self {
        self.labels = Some((title.to_string(), button.to_string()));
        self
    }

    /// Escolher uma pasta, começando em `dir` (ou na pasta pessoal).
    pub fn folder(dir: Option<PathBuf>) -> Self {
        Self::new(Mode::Folder, dir, String::new(), &[])
    }

    /// Salvar como `name`, começando em `dir` (ou em Documentos).
    pub fn save(dir: Option<PathBuf>, name: &str) -> Self {
        Self::new(Mode::Save, dir.or_else(|| user_dir("DOCUMENTS")), name.to_string(), &[])
    }

    fn new(mode: Mode, dir: Option<PathBuf>, name: String, filter: &[&str]) -> Self {
        let dir = dir.filter(|d| d.is_dir()).unwrap_or_else(home);
        Self { mode, columns: vec![dir], selected: None, name, filter: filter.iter().map(|s| s.to_lowercase()).collect(), scroll: vec![0.0], error: None, first: true, new_folder: None, new_folder_first: false, new_folder_fresh: false, listing: Default::default(), whole_window: false, grown_from: None, labels: None, sheet_size: None, grip: None, native_key: None, formats: Vec::new(), format: 0, volumes: None, mounting: None, preview: None }
    }

    /// The same request, for the window of its own (Open or Save in a new window, in the
    /// Glove): it starts where this one is, with the same name, filter and labels.
    pub(crate) fn window_copy(&self) -> FileBrowser {
        let mut f = FileBrowser::new(self.mode, self.columns.last().cloned(), self.name.clone(), &[]);
        f.filter = self.filter.clone();
        f.labels = self.labels.clone();
        f.formats = self.formats.clone();
        f.format = self.format;
        f.whole_window = true;
        f
    }

    /// Save with a format menu: `formats` as (name shown, extension). The one of the name's
    /// extension starts chosen.
    pub fn with_formats(mut self, formats: &[(&str, &str)]) -> Self {
        self.formats = formats.iter().map(|(l, e)| (l.to_string(), e.to_lowercase())).collect();
        let ext = std::path::Path::new(&self.name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        self.format = self.formats.iter().position(|(_, e)| *e == ext).unwrap_or(0);
        self
    }

    /// The name with the chosen format's extension in place of its own.
    fn set_format_ext(&mut self) {
        let Some((_, ext)) = self.formats.get(self.format) else { return };
        let stem = match self.name.rfind('.') {
            Some(i) if i > 0 => self.name[..i].to_string(),
            _ => self.name.clone(),
        };
        self.name = format!("{stem}.{ext}");
    }

    /// The title of that window.
    pub(crate) fn window_title(&self) -> String {
        match (&self.labels, self.mode) {
            (Some((t, _)), _) => t.clone(),
            (None, Mode::Save) => tr!("Salvar").to_string(),
            (None, Mode::Folder) => tr!("Escolher uma pasta").to_string(),
            (None, Mode::Open) => tr!("Abrir").to_string(),
        }
    }

    /// O conteúdo da pasta (lido do disco só na primeira vez).
    fn items(&mut self, dir: &Path) -> std::rc::Rc<Vec<(String, PathBuf, bool)>> {
        self.listing.entry(dir.to_path_buf()).or_insert_with(|| std::rc::Rc::new(list(dir))).clone()
    }

    /// Pasta em que se está (a última coluna).
    pub fn dir(&self) -> PathBuf {
        self.columns.last().cloned().unwrap_or_else(home)
    }

    fn accepts(&self, p: &Path) -> bool {
        self.filter.is_empty() || p.extension().is_some_and(|e| self.filter.contains(&e.to_string_lossy().to_lowercase()))
    }

    fn set_root(&mut self, p: PathBuf) {
        // Trocar de lugar relê as pastas (algo pode ter mudado fora daqui).
        self.listing.clear();
        self.columns = vec![p];
        self.scroll = vec![0.0];
        self.selected = None;
    }

    /// The disks of the sidebar (read again every 2 s while the chooser is open).
    fn volumes(&mut self) -> (Vec<glove_config::discos::Mount>, Vec<glove_config::discos::Unmounted>) {
        if self.volumes.as_ref().is_none_or(|v| v.0.elapsed().as_secs() >= 2) {
            self.volumes = Some((std::time::Instant::now(), glove_config::discos::removable_mounts(), glove_config::discos::unmounted_volumes()));
        }
        let v = self.volumes.as_ref().unwrap();
        (v.1.clone(), v.2.clone())
    }

    /// A click on a disk nobody mounted: mounts it apart (the admin password may be asked)
    /// and opens it when it is there.
    fn mount(&mut self, dev: String) {
        if self.mounting.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let d = dev.clone();
        std::thread::spawn(move || {
            let _ = tx.send(glove_config::discos::mount_volume(&d));
        });
        self.mounting = Some((dev, rx));
    }

    /// The answer of the mount, when it came: the disk opens, or the reason shows.
    fn mount_done(&mut self) {
        let Some((_, rx)) = &self.mounting else { return };
        let Ok(r) = rx.try_recv() else { return };
        self.mounting = None;
        self.volumes = None;
        match r {
            Ok(p) => {
                self.error = None;
                self.set_root(p);
            }
            Err(e) => self.error = Some(tr!("Não foi possível abrir o disco: {}", e)),
        }
    }

    /// Clique num item da coluna `ci`.
    fn click(&mut self, ci: usize, p: PathBuf, dir: bool) {
        self.columns.truncate(ci + 1);
        self.scroll.truncate(ci + 1);
        self.error = None;
        if dir {
            self.columns.push(p);
            self.scroll.push(0.0);
            self.selected = None;
        } else {
            if self.mode == Mode::Save {
                self.name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            }
            self.selected = Some(p);
        }
    }

    /// Can this item be chosen here (folders always; files when the mode takes them)?
    fn choosable(&self, p: &Path, dir: bool) -> bool {
        dir || self.mode == Mode::Save || (self.mode == Mode::Open && self.accepts(p))
    }

    /// The arrow keys, as in the Finder columns: up and down walk the column, right goes
    /// into the folder, left back to the one that holds it. `lr`: left and right count
    /// (not with the cursor in the name field). `view_h`: height of a column (scrolls to
    /// keep the item in view).
    fn arrow(&mut self, k: Key, lr: bool, view_h: f32) {
        // Where the keyboard is: the chosen file (in the last column) or the last folder
        // opened (in the column before it).
        let (ci, cur) = match &self.selected {
            Some(s) => (self.columns.len() - 1, Some(s.clone())),
            None if self.columns.len() > 1 => (self.columns.len() - 2, self.columns.last().cloned()),
            None => (0, None),
        };
        let (col, target) = match k {
            Key::Up | Key::Down => {
                let Some(dir) = self.columns.get(ci).cloned() else { return };
                let items = self.items(&dir);
                let ok: Vec<(PathBuf, bool)> = items.iter().filter(|(_, p, d)| self.choosable(p, *d)).map(|(_, p, d)| (p.clone(), *d)).collect();
                if ok.is_empty() {
                    return;
                }
                let at = cur.as_ref().and_then(|c| ok.iter().position(|(p, _)| p == c));
                let next = match (at, k) {
                    (None, Key::Up) => ok.len() - 1,
                    (None, _) => 0,
                    (Some(i), Key::Up) => i.saturating_sub(1),
                    (Some(i), _) => (i + 1).min(ok.len() - 1),
                };
                (ci, ok[next].clone())
            }
            Key::Right if lr => {
                // Into the open folder: its first item.
                if self.selected.is_some() || self.columns.len() < 2 {
                    return;
                }
                let dir = self.columns.last().cloned().unwrap_or_else(home);
                let items = self.items(&dir);
                let Some((p, d)) = items.iter().find(|(_, p, d)| self.choosable(p, *d)).map(|(_, p, d)| (p.clone(), *d)) else { return };
                (self.columns.len() - 1, (p, d))
            }
            Key::Left if lr => {
                // Back: the folder that holds the item, chosen in the column before.
                if ci == 0 {
                    return;
                }
                let Some(dir) = self.columns.get(ci).cloned() else { return };
                (ci - 1, (dir, true))
            }
            _ => return,
        };
        let (p, d) = target;
        self.click(col, p.clone(), d);
        // Keep it in view.
        if let Some(i) = self.columns.get(col).cloned().map(|dir| self.items(&dir)).and_then(|it| it.iter().position(|(_, q, _)| *q == p)) {
            if let Some(s) = self.scroll.get_mut(col) {
                let (top, bottom) = (i as f32 * ROW, (i + 1) as f32 * ROW);
                if top < *s {
                    *s = top;
                } else if bottom > *s + view_h {
                    *s = bottom - view_h;
                }
            }
        }
    }

    /// Confirma: no abrir, o arquivo escolhido; no salvar, a pasta + o nome.
    fn confirm(&mut self) -> Option<Choice> {
        match self.mode {
            Mode::Folder => Some(Choice::Picked(self.dir())),
            Mode::Open => {
                let p = self.selected.clone()?;
                if !self.accepts(&p) {
                    self.error = Some(tr!("Este app não abre esse tipo de arquivo.").into());
                    return None;
                }
                Some(Choice::Picked(p))
            }
            Mode::Save => {
                let name = self.name.trim();
                if name.is_empty() {
                    self.error = Some(tr!("Digite um nome.").into());
                    return None;
                }
                if name.contains('/') {
                    self.error = Some(tr!("O nome não pode ter “/”.").into());
                    return None;
                }
                Some(Choice::Picked(self.dir().join(name)))
            }
        }
    }
}

impl Ui<'_> {
    /// Desenha a folha Abrir/Salvar. Devolve a escolha quando o usuário decide.
    /// Enquanto aberta, nada embaixo responde.
    ///
    /// Janela pequena demais para a folha (um painel, como o do Vídeo): ela cresce
    /// enquanto a folha está aberta e volta ao tamanho de antes ao fechar.
    /// The column of the file chosen: its picture (or its icon), its name, its kind and size.
    fn file_preview(&mut self, fb: &mut FileBrowser, r: Rect, ink: glove_paint::Color) {
        let Some(pv) = fb.preview.as_mut() else { return };
        if let Some(rx) = &pv.reading {
            match rx.try_recv() {
                Ok(img) => {
                    pv.image = img;
                    pv.reading = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.redraw = true,
                Err(_) => pv.reading = None,
            }
        }
        let pad = 14.0;
        let bw = r.w - 2.0 * pad;
        let bh = (r.h * 0.55).min(bw).max(48.0);
        let (bx, by) = (r.x + pad, r.y + pad);
        match &pv.image {
            Some((img, _, _)) => {
                let k = (bw / img.width() as f32).min(bh / img.height() as f32).min(1.5);
                let (dw, dh) = (img.width() as f32 * k, img.height() as f32 * k);
                let (x, y) = (bx + (bw - dw) / 2.0, by + (bh - dh) / 2.0);
                let s = self.c.scale;
                let paint = glove_paint::tiny_skia::PixmapPaint { quality: glove_paint::tiny_skia::FilterQuality::Bicubic, ..Default::default() };
                let remap = std::mem::replace(&mut self.c.dark_remap, false);
                self.c.draw_pixmap_t(img.as_ref(), &paint, glove_paint::tiny_skia::Transform::from_row(k * s, 0.0, 0.0, k * s, (x * s).round(), (y * s).round()));
                self.c.dark_remap = remap;
            }
            None => {
                let side = 64.0f32.min(bw);
                icons::draw_bare(self.c, self.fonts, icon_for(&pv.path, false), (bx + (bw - side) / 2.0).round(), (by + (bh - side) / 2.0).round(), side, None);
            }
        }
        let name = pv.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut y = by + bh + 16.0;
        for line in glove_paint::chrome::wrap_two_lines(self.fonts, &name, 12.0, true, bw).iter().take(2) {
            let l = self.fonts.ellipsize(line, 12.0, true, bw);
            let w = self.fonts.measure(&l, 12.0, true);
            self.fonts.draw(self.c, &l, (bx + (bw - w) / 2.0).round(), y, 12.0, true, ink);
            y += 15.0;
        }
        let ext = pv.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
        let kind = match (&pv.image, ext.as_str()) {
            (Some(_), "JPG") => tr!("Imagem {}", "JPEG").to_string(),
            (Some(_), e) => tr!("Imagem {}", e).to_string(),
            (None, "") => tr!("Documento").to_string(),
            (None, e) => tr!("Documento {}", e).to_string(),
        };
        let mut lines = vec![kind];
        if let Some((_, w, h)) = &pv.image {
            lines.push(format!("{w} × {h}"));
        }
        if let Some(b) = pv.bytes {
            lines.push(size_label(b));
        }
        let dim = rgba(120, 120, 126, 255);
        y += 4.0;
        for l in lines {
            let l = self.fonts.ellipsize(&l, 11.0, false, bw);
            let w = self.fonts.measure(&l, 11.0, false);
            self.fonts.draw(self.c, &l, (bx + (bw - w) / 2.0).round(), y, 11.0, false, dim);
            y += 14.0;
        }
    }

    pub fn file_sheet(&mut self, fb: &mut FileBrowser) -> Option<Choice> {
        // In the Glove, Open and Save are a window of their own, tied to this one (as the
        // alerts): the choice comes back here, in a later frame.
        if self.mem.file_native && !fb.whole_window {
            let key = match fb.native_key {
                Some(k) => k,
                None => {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    (std::time::SystemTime::now(), self.mem.window_id, fb.columns.first()).hash(&mut h);
                    let k = h.finish();
                    fb.native_key = Some(k);
                    self.mem.file_new = Some((k, fb.window_copy()));
                    k
                }
            };
            if let Some(p) = self.mem.file_results.iter().position(|r| r.0 == key) {
                let (_, c) = self.mem.file_results.remove(p);
                fb.native_key = None;
                self.mem.alert_open = false;
                return Some(c);
            }
            self.mem.file_want = Some(key);
            self.set_enabled(false);
            return None;
        }
        const ROOM: (f32, f32) = (600.0, 400.0);
        let (w, h) = (self.c.w, self.c.h);
        if !fb.whole_window && fb.grown_from.is_none() && (w < ROOM.0 - 1.0 || h < ROOM.1 - 1.0) {
            fb.grown_from = Some((w, h));
            self.set_window_size(w.max(ROOM.0), h.max(ROOM.1), true);
        }
        let choice = self.file_sheet_inner(fb);
        if choice.is_some() {
            if let Some((w, h)) = fb.grown_from.take() {
                self.set_window_size(w, h, true);
            }
        }
        choice
    }

    fn file_sheet_inner(&mut self, fb: &mut FileBrowser) -> Option<Choice> {
        self.set_enabled(true);
        let (w, h) = (self.c.w, self.c.h);
        let ink = rgba(20, 20, 20, 255);
        let (sx, sw, sh) = if fb.whole_window || fb.grown_from.is_some() {
            // Janela própria: o conteúdo da folha é a janela inteira.
            self.c.fill_rect(0.0, 0.0, w, h, &solid(self.theme.body_b));
            self.c.pinstripes(0.0, 0.0, w, h, self.theme.body_a, self.theme.body_b);
            (0.0, w, h)
        } else {
            // Arrastando o canto: a folha é centrada, então a largura cresce dos dois lados.
            if let Some((px, py, w0, h0)) = fb.grip {
                let (mx, my) = self.pointer();
                fb.sheet_size = Some(sheet_fit(Some((w0 + (mx - px) * 2.0, h0 + my - py)), 0.0, w, h));
                if !self.mouse_down() && !self.mouse_pressed() {
                    fb.grip = None;
                }
            }
            let (sw, sh) = sheet_fit(fb.sheet_size, if fb.mode == Mode::Save { 400.0 } else { 370.0 }, w, h);
            let sx = ((w - sw) / 2.0).round();
            // Fundo escurecido e a folha listrada encostada no topo.
            self.c.fill_rect(0.0, 0.0, w, h, &solid(rgba(0, 0, 0, 40)));
            let shape = || rrect4(sx, 0.0, sw, sh, [0.0, 0.0, 6.0, 6.0]);
            self.c.fill(shape(), &solid(self.theme.body_b));
            self.c.pinstripes(sx, 0.0, sw, sh - 6.0, self.theme.body_a, self.theme.body_b);
            self.c.stroke(shape(), &solid(rgba(0, 0, 0, 90)), 1.0 / self.c.scale);
            (sx, sw, sh)
        };

        let mut y = 14.0;
        if fb.mode == Mode::Save {
            self.fonts.draw(self.c, tr!("Salvar como:"), sx + 18.0, y + 15.0, 13.0, false, ink);
            let mut name = std::mem::take(&mut fb.name);
            let (_, enter) = self.text_field_in(Rect::new(sx + 112.0, y, sw - 130.0, 22.0), &mut name, fb.first);
            fb.name = name;
            fb.first = false;
            if enter {
                if let Some(c) = fb.confirm() {
                    return Some(c);
                }
            }
            y += 34.0;
            if !fb.formats.is_empty() {
                self.fonts.draw(self.c, tr!("Formato:"), sx + 18.0, y + 15.0, 13.0, false, ink);
                let labels: Vec<String> = fb.formats.iter().map(|(l, _)| l.clone()).collect();
                let mut chosen = fb.format;
                let mut changed = false;
                self.area(Rect::new(sx + 112.0, y, (sw - 130.0).min(240.0), 22.0), |ui| changed = ui.popup(&mut chosen, &labels, (sw - 130.0).min(240.0)));
                if changed {
                    fb.format = chosen;
                    fb.set_format_ext();
                }
                y += 32.0;
            }
        } else {
            let title = match &fb.labels {
                Some((t, _)) => t.as_str(),
                None if fb.mode == Mode::Folder => tr!("Escolher uma pasta"),
                None => tr!("Abrir"),
            };
            self.fonts.draw(self.c, title, sx + 18.0, y + 15.0, 13.0, true, ink);
            y += 26.0;
        }

        // Lugares (à esquerda) e as colunas.
        let body = Rect::new(sx + 14.0, y, sw - 28.0, sh - y - 52.0);
        self.c.fill_rect(body.x, body.y, body.w, body.h, &solid(rgba(255, 255, 255, 255)));
        self.c.stroke(rrect(body.x - 0.5, body.y - 0.5, body.w + 1.0, body.h + 1.0, 0.0), &solid(rgba(130, 130, 136, 255)), 1.0);
        let modern = self.theme.modern;
        self.c.fill_rect(body.x, body.y, SIDE_W, body.h, &solid(if modern { rgba(240, 240, 242, 255) } else { rgba(231, 235, 241, 255) }));
        use glove_paint::icons::FolderKind as F;
        fb.mount_done();
        if fb.mounting.is_some() {
            self.wake_after(std::time::Duration::from_millis(200));
        }
        let (mounted, unmounted) = fb.volumes();
        // (name, folder or the device to mount, icon)
        let mut places: Vec<(String, Result<PathBuf, String>, Icon)> = vec![(tr!("Disco").into(), Ok("/".into()), Icon::Disk)];
        for m in mounted {
            places.push((m.name, Ok(m.path), Icon::Disk));
        }
        for u in unmounted {
            places.push((u.name, Err(u.dev), Icon::Disk));
        }
        places.push((tr!("Início").into(), Ok(home()), Icon::SpecialFolder(F::Home)));
        for (label, key, kind) in [(tr!("Mesa"), "DESKTOP", F::Desktop), (tr!("Documentos"), "DOCUMENTS", F::Documents), (tr!("Downloads"), "DOWNLOAD", F::Downloads), (tr!("Imagens"), "PICTURES", F::Pictures), (tr!("Música"), "MUSIC", F::Music)] {
            if let Some(p) = user_dir(key) {
                places.push((label.into(), Ok(p), Icon::SpecialFolder(kind)));
            }
        }
        let mut py = body.y + 4.0;
        for (label, p, special) in places {
            let r = Rect::new(body.x, py, SIDE_W, ROW + 2.0);
            let here = p.as_ref().is_ok_and(|p| fb.columns.first() == Some(p));
            // A disk nobody mounted shows grey until it is (while mounting, too).
            let busy = p.as_ref().err().is_some_and(|d| fb.mounting.as_ref().is_some_and(|m| m.0 == *d));
            if modern {
                // Moderno: pílula cinza na escolhida e ícones de contorno na cor de destaque.
                if here {
                    self.c.fill(rrect(r.x + 4.0, r.y, r.w - 8.0, r.h, 5.0), &solid(rgba(214, 214, 218, 255)));
                }
                icons::draw_sidebar(self.c, self.fonts, special, r.x + 8.0, r.y + 2.0, 16.0, self.theme.accent);
            } else {
                if here {
                    self.c.fill_rect(r.x, r.y, r.w, r.h, &solid(self.theme.menu_hot));
                }
                icons::draw_bare(self.c, self.fonts, if matches!(special, Icon::Disk) { Icon::Disk } else { Icon::Folder }, r.x + 8.0, r.y + 2.0, 16.0, None);
            }
            let here = here && !modern;
            let col = if here { glove_paint::Color::WHITE } else if p.is_err() { rgba(120, 120, 126, 255) } else { ink };
            let t = self.fonts.ellipsize(&label, 12.0, false, SIDE_W - 36.0);
            self.fonts.draw(self.c, &t, r.x + 30.0, r.y + 14.5, 12.0, false, col);
            if busy {
                self.fonts.draw(self.c, "…", r.x + SIDE_W - 16.0, r.y + 14.5, 12.0, false, col);
            }
            if self.hit(r).clicked {
                match p {
                    Ok(p) => fb.set_root(p),
                    Err(dev) => fb.mount(dev),
                }
            }
            py += ROW + 2.0;
        }

        // Colunas: mostra as últimas que cabem. A file chosen: a column more, its preview.
        let area_x = body.x + SIDE_W + 1.0;
        let fit = (((body.w - SIDE_W - 1.0) / COL_W).floor() as usize).max(1);
        let chosen_file = fb.selected.clone().filter(|p| !p.is_dir());
        if fb.preview.as_ref().map(|p| &p.path) != chosen_file.as_ref() {
            fb.preview = chosen_file.map(Preview::new);
        }
        let with_preview = fb.preview.is_some() && fit >= 2;
        let first = (fb.columns.len() + with_preview as usize).saturating_sub(fit).min(fb.columns.len().saturating_sub(1));
        let cols = fb.columns.clone();
        let mut click: Option<(usize, PathBuf, bool, bool)> = None;
        for (ci, dir) in cols.iter().enumerate().skip(first) {
            let x = area_x + (ci - first) as f32 * COL_W;
            let items = fb.items(dir);
            let r = Rect::new(x, body.y, COL_W, body.h);
            let mut off = fb.scroll.get(ci).copied().unwrap_or(0.0);
            let inner = self.scroll_area(r, &mut off, items.len() as f32 * ROW, ROW);
            if let Some(s) = fb.scroll.get_mut(ci) {
                *s = off;
            }
            let chosen = fb.columns.get(ci + 1).cloned().or_else(|| fb.selected.clone().filter(|s| s.parent() == Some(dir)));
            for (i, (name, p, is_dir)) in items.iter().enumerate() {
                let iy = inner.y + i as f32 * ROW - off;
                if iy + ROW < inner.y || iy > inner.y + inner.h {
                    continue;
                }
                let row = Rect::new(inner.x, iy.max(inner.y), inner.w, (iy + ROW).min(inner.y + inner.h) - iy.max(inner.y));
                let ok = *is_dir || fb.mode == Mode::Save || (fb.mode == Mode::Open && fb.accepts(p));
                let on = chosen.as_ref() == Some(p);
                if on {
                    self.c.fill_rect(row.x, row.y, row.w, row.h, &solid(self.theme.menu_hot));
                }
                if row.h >= ROW - 0.5 {
                    icons::draw_bare(self.c, self.fonts, icon_for(p, *is_dir), inner.x + 4.0, iy + 1.0, 16.0, None);
                    let col = if on { glove_paint::Color::WHITE } else if ok { ink } else { rgba(160, 160, 164, 255) };
                    let t = self.fonts.ellipsize(name, 12.0, false, inner.w - 36.0);
                    self.fonts.draw(self.c, &t, inner.x + 24.0, iy + 13.5, 12.0, false, col);
                    if *is_dir {
                        crate::ui::disclosure_triangle(self.c, inner.x + inner.w - 8.0, iy + ROW / 2.0, false, if on { glove_paint::Color::WHITE } else { rgba(90, 90, 96, 255) });
                    }
                }
                let resp = self.hit(row);
                // O nome inteiro, quando não coube na coluna (achar a ISO certa, por exemplo).
                self.tooltip_if_cut(row, name, 12.0, false, inner.w - 36.0);
                if resp.pressed && ok {
                    click = Some((ci, p.clone(), *is_dir, resp.double));
                }
            }
            self.c.vline(x + COL_W - 1.0, body.y, body.h, rgba(200, 200, 206, 255));
        }
        if with_preview {
            let x = area_x + (fb.columns.len() - first) as f32 * COL_W;
            let r = Rect::new(x, body.y, body.x + body.w - x, body.h);
            if r.w >= 100.0 {
                self.file_preview(fb, r, ink);
            }
        }
        // The arrow keys walk the columns (not while naming a new folder).
        if click.is_none() && fb.new_folder.is_none() {
            let lr = !(fb.mode == Mode::Save && self.has_focus());
            let arrows: Vec<Key> = self.keys().iter().map(|k| k.key).filter(|k| matches!(k, Key::Up | Key::Down | Key::Left | Key::Right)).collect();
            for k in arrows {
                fb.arrow(k, lr, body.h);
            }
        }
        let mut result = None;
        if let Some((ci, p, dir, double)) = click {
            fb.click(ci, p, dir);
            if double && !dir {
                result = fb.confirm();
            }
        }

        // Rodapé: Nova Pasta (salvar), aviso, Cancelar e Abrir/Salvar.
        let by = sh - 38.0;
        if let Some(e) = fb.error.clone() {
            self.fonts.draw(self.c, &e, sx + 18.0, by - 6.0, 11.0, true, rgba(190, 40, 40, 255));
        }
        // Esc com a pasta nova sendo nomeada só desiste dela (não fecha a folha).
        let mut esc_used = false;
        if fb.mode == Mode::Save {
            match fb.new_folder.clone() {
                Some(mut n) => {
                    // O campo pega o teclado assim que aparece (senão o que se digita ia
                    // para o "Salvar como:" e o Enter salvava o arquivo).
                    let first = std::mem::take(&mut fb.new_folder_first);
                    // Como no Mac: o nome padrão vem selecionado; digitar (ou apagar) troca tudo.
                    if fb.new_folder_fresh && (!self.typed().is_empty() || self.keys().iter().any(|k| matches!(k.key, Key::Backspace | Key::Delete))) {
                        n.clear();
                        fb.new_folder_fresh = false;
                    }
                    let fr = Rect::new(sx + 18.0, by, 160.0, 22.0);
                    let (_, enter) = self.text_field_in(fr, &mut n, first);
                    if fb.new_folder_fresh {
                        let tw = self.fonts.measure(&n, (fr.h * 0.62).min(13.0), false);
                        self.c.fill_rect(fr.x + 3.0, fr.y + 3.0, tw + 2.0, fr.h - 6.0, &solid(with_alpha(self.theme.accent, 0.3)));
                    }
                    let esc = self.keys().iter().any(|k| k.key == Key::Escape);
                    if esc {
                        fb.new_folder = None;
                        fb.first = true;
                        esc_used = true;
                    } else if enter && !n.trim().is_empty() {
                        let parent = fb.dir();
                        let p = parent.join(n.trim());
                        match std::fs::create_dir(&p) {
                            Ok(()) => {
                                fb.listing.remove(&parent);
                                fb.columns.push(p);
                                fb.scroll.push(0.0);
                                fb.new_folder = None;
                                fb.error = None;
                                // De volta ao nome do arquivo, para salvar na pasta nova.
                                fb.first = true;
                            }
                            Err(e) => {
                                fb.error = Some(tr!("Não foi possível criar a pasta: {}", e));
                                fb.new_folder = Some(n);
                            }
                        }
                    } else {
                        fb.new_folder = Some(n);
                    }
                }
                None => {
                    let mut clicked = false;
                    self.area(Rect::new(sx + 18.0, by, 110.0, 24.0), |ui| clicked = ui.button(tr!("Nova Pasta")));
                    if clicked {
                        fb.new_folder = Some(tr!("pasta sem título").into());
                        fb.new_folder_first = true;
                        fb.new_folder_fresh = true;
                    }
                }
            }
        }
        // What Open (or Choose) would give: the whole path, so a name cut in the columns can
        // be read. Too long, the start of the folders gives way first; the name stays.
        let picked = match fb.mode {
            Mode::Open => fb.selected.clone(),
            Mode::Folder => Some(fb.dir()),
            Mode::Save => None,
        };
        if let Some(p) = picked {
            let room = (sx + sw - 220.0 - 12.0) - (sx + 18.0);
            let label = path_label(self.fonts, &p, 12.0, room);
            self.fonts.draw(self.c, &label, sx + 18.0, by + 16.0, 12.0, false, with_alpha(ink, 0.8));
        }
        let (mut cancel, mut ok) = (false, false);
        let ok_label = match (&fb.labels, fb.mode) {
            (Some((_, b)), _) => b.as_str(),
            (None, Mode::Save) => tr!("Salvar"),
            (None, Mode::Folder) => tr!("Escolher"),
            (None, Mode::Open) => tr!("Abrir"),
        };
        self.area(Rect::new(sx + sw - 220.0, by, 95.0, 24.0), |ui| cancel = ui.button(tr!("Cancelar")));
        self.area(Rect::new(sx + sw - 115.0, by, 97.0, 24.0), |ui| ok = ui.default_button(ok_label));
        let keys: Vec<Key> = self.keys().iter().map(|k| k.key).collect();
        if keys.contains(&Key::Escape) && fb.new_folder.is_none() && !esc_used {
            cancel = true;
        }
        if keys.contains(&Key::Enter) && fb.mode != Mode::Save {
            ok = true;
        }
        if cancel {
            return Some(Choice::Cancelled);
        }
        if ok && result.is_none() {
            result = fb.confirm();
        }
        // Canto da folha: arrastar muda o tamanho dela (a janela própria usa o da janela).
        if !fb.whole_window && fb.grown_from.is_none() {
            self.grip_marks(sx + sw - 3.0, sh - 4.0);
            let corner = Rect::new(sx + sw - 18.0, sh - 18.0, 18.0, 18.0);
            let (mx, my) = self.pointer();
            // O canto da janela (logo ao lado, com a folha no máximo) é do puxador da janela.
            let window_corner = mx >= w - 15.0 && my >= h - 15.0;
            let hit = self.hit(corner);
            if (hit.hover && !window_corner) || fb.grip.is_some() {
                self.set_cursor(crate::ui::Cursor::ResizeNwse);
            }
            if hit.pressed && !window_corner {
                fb.grip = Some((mx, my, sw, sh));
            }
        }
        // Nada embaixo responde enquanto a folha está aberta.
        self.set_enabled(false);
        result
    }
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn setas_andam_pelas_colunas() {
        let t = std::env::temp_dir().join(format!("glove-fb-setas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        for d in ["a/x", "a/y", "b"] {
            std::fs::create_dir_all(t.join(d)).unwrap();
        }
        std::fs::write(t.join("c.txt"), "").unwrap();
        let mut fb = FileBrowser::folder(Some(t.clone()));
        // Down: the first folder (in the folder mode, the file does not count).
        fb.arrow(Key::Down, true, 100.0);
        assert_eq!(fb.columns.last(), Some(&t.join("a")));
        fb.arrow(Key::Down, true, 100.0);
        assert_eq!(fb.columns.last(), Some(&t.join("b")));
        fb.arrow(Key::Down, true, 100.0);
        assert_eq!(fb.columns.last(), Some(&t.join("b")));
        fb.arrow(Key::Up, true, 100.0);
        assert_eq!(fb.columns.last(), Some(&t.join("a")));
        // Right: into "a"; Left: back, with "a" still chosen.
        fb.arrow(Key::Right, true, 100.0);
        assert_eq!(fb.columns.last(), Some(&t.join("a/x")));
        fb.arrow(Key::Down, true, 100.0);
        assert_eq!(fb.columns.last(), Some(&t.join("a/y")));
        fb.arrow(Key::Left, true, 100.0);
        assert_eq!(fb.columns, vec![t.clone(), t.join("a")]);
        assert_eq!(fb.dir(), t.join("a"));
        // Without left and right (the name field has the cursor): nothing happens.
        fb.arrow(Key::Right, false, 100.0);
        assert_eq!(fb.dir(), t.join("a"));
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn folha_cabe_na_janela() {
        // Sem pedido: o tamanho de sempre.
        assert_eq!(sheet_fit(None, 370.0, 1000.0, 700.0), (620.0, 370.0));
        // O usuário aumentou: vale o que ele pediu, até a borda da janela.
        assert_eq!(sheet_fit(Some((800.0, 500.0)), 370.0, 1000.0, 700.0), (800.0, 500.0));
        assert_eq!(sheet_fit(Some((2000.0, 2000.0)), 370.0, 1000.0, 700.0), (976.0, 692.0));
        // Nem pequena demais.
        assert_eq!(sheet_fit(Some((100.0, 50.0)), 370.0, 1000.0, 700.0), (320.0, 240.0));
        // Janela baixa: a folha não passa dela.
        assert_eq!(sheet_fit(None, 400.0, 700.0, 300.0), (620.0, 292.0));
    }
}

#[cfg(test)]
mod path_label_tests {
    use super::path_label;
    use std::path::Path;

    #[test]
    fn the_name_stays_whole_while_it_fits() {
        let Some(f) = glove_paint::Fonts::load_system() else { return };
        let h = super::home();
        let p = h.join("Downloads/pt-br_windows_11_consumer_editions_version_24h2.iso");
        // Room for everything: the home as "~".
        assert_eq!(path_label(&f, &p, 12.0, 2000.0), "~/Downloads/pt-br_windows_11_consumer_editions_version_24h2.iso");
        // Less room: the folders go first, the name stays whole.
        let name_w = f.measure("…/pt-br_windows_11_consumer_editions_version_24h2.iso", 12.0, false);
        assert_eq!(path_label(&f, &p, 12.0, name_w + 1.0), "…/pt-br_windows_11_consumer_editions_version_24h2.iso");
        // Not even the name fits: cut in its middle, the extension kept.
        let t = path_label(&f, &p, 12.0, 150.0);
        assert!(t.contains('…') && t.ends_with(".iso") && t.starts_with("pt-br"), "{t}");
        assert!(f.measure(&t, 12.0, false) <= 150.0);
        // Outside the home: the whole path.
        assert_eq!(path_label(&f, Path::new("/media/pendrive/a.iso"), 12.0, 2000.0), "/media/pendrive/a.iso");
    }
}
