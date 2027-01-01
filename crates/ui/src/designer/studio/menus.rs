//! The menus of the screen in the designer. Above the preview window, the menu bar of Glove as
//! the app will have it: the name of the app, the menus of the file, Window and a `+`. A click
//! on a menu opens it as Glove draws it, with its items, separators and submenus; an item is
//! chosen to change it in the attributes panel, dragged to another place (or to another menu,
//! over its title), and the row at the bottom of each menu puts an item, a submenu or a
//! separator. The parts of the menus Glove itself puts (Hide, Quit, Minimize…) are shown
//! faded, so what is drawn is what the app gets.
//!
//! In Test, the bar works: the menus open, a submenu opens under the pointer, and choosing an
//! item is what `form.clicked(id)` sees in the app (an item with `checked` changes its mark).

use super::*;
use crate::form::{normalize_shortcut, MenuProblem, MAX_MENUS};

pub(super) const MB_H: f32 = 24.0;
pub(super) const MB_GAP: f32 = 16.0;
const ROW: f32 = 22.0;
const SEP: f32 = 9.0;
const ADD: f32 = 26.0;
/// The menus of Glove itself in `menu_open` (they have no node when the file has no items
/// for them).
const OPEN_APP: usize = usize::MAX - 1;
const OPEN_WINDOW: usize = usize::MAX - 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Entry {
    /// The menu with the name of the app (its `role="app"` menu, if any).
    App(Option<usize>),
    Menu(usize),
    /// Window (its `role="window"` menu, if any).
    Window(Option<usize>),
    Add,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    Node(usize),
    /// A row Glove puts by itself (not in the file).
    System(String),
    SystemSep,
}

pub(super) struct Panel {
    /// The menu of the file shown (`None`: the menu of the app or Window without items yet).
    pub menu: Option<usize>,
    pub role: Option<&'static str>,
    pub rect: Rect,
    pub rows: Vec<(Rect, Row)>,
    /// The buttons at the bottom: item, submenu, separator.
    pub add: Option<[Rect; 3]>,
}

pub(super) struct MenuLayout {
    pub strip: Rect,
    pub entries: Vec<(Rect, Entry)>,
    pub panels: Vec<Panel>,
}

impl MenuLayout {
    pub fn covers(&self, p: (f32, f32)) -> bool {
        self.strip.contains(p) || self.panels.iter().any(|pn| pn.rect.contains(p))
    }
    fn rects(&self) -> Vec<Rect> {
        std::iter::once(self.strip).chain(self.panels.iter().map(|p| p.rect)).collect()
    }
}

/// Where a new item goes.
#[derive(Clone, Copy, Debug)]
pub(super) enum AddTo {
    Menu(usize),
    Role(&'static str),
}

/// A shortcut as the menus of Glove show it ("Ctrl+Shift+S" → "⌃⇧S").
fn shown_shortcut(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let (m, k) = crate::paint::chrome::shortcut_parts(s);
    format!("{m}{k}")
}

/// The buttons at the bottom of an open menu.
fn add_labels() -> [&'static str; 3] {
    [tr!("+ Item"), tr!("+ Submenu"), tr!("+ Separador")]
}

fn escape(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

/// An id from a text: "Salvar como…" → "salvar_como".
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    if out.is_empty() {
        "item".into()
    } else if out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("item_{out}")
    } else {
        out
    }
}

/// An id the designer made (`item`, `item2`…): it follows the text until the person names it.
fn auto_id(id: &str) -> bool {
    id.strip_prefix("item").is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()))
}

/// The tag of the palette of a part of the menus (`None`: not one).
pub(super) fn palette_menu_tag(tag: &str) -> bool {
    matches!(tag, "menu" | "menu-item" | "submenu" | "menu-separator")
}

/// A part of the menus (the bar, a menu, an item, or a separator of a menu).
pub(super) fn is_menu_part(f: &Form, i: usize) -> bool {
    let n = &f.nodes()[i];
    match n.tag.as_str() {
        "menubar" | "menu" | "item" => true,
        "separator" => n.parent.is_some_and(|p| f.nodes()[p].tag == "menu"),
        _ => false,
    }
}

/// The menus from the bar down to `i` (itself, when it is a menu).
fn chain(f: &Form, i: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut k = Some(i);
    while let Some(j) = k {
        let n = &f.nodes()[j];
        if n.tag == "menubar" {
            break;
        }
        if n.tag == "menu" {
            out.push(j);
        }
        k = n.parent;
    }
    out.reverse();
    out
}

/// The name of a part, for the warnings: `<menu> "File"`, `<item> "Save"`.
fn part_name(f: &Form, i: usize) -> String {
    let n = &f.nodes()[i];
    let name = match n.tag.as_str() {
        "menu" => match n.attr("role") {
            Some("app") => Some(tr!("do app").to_string()),
            Some("window") => Some(tr!("Janela").to_string()),
            _ => n.attr("title").map(str::to_string),
        },
        "item" => n.attr("text").or(n.attr("id")).map(str::to_string),
        _ => None,
    };
    match name.filter(|s| !s.trim().is_empty()) {
        Some(s) => format!("<{}> \"{s}\"", n.tag),
        None => format!("<{}>", n.tag),
    }
}

/// A warning of the menus in words.
pub(super) fn menu_warning(f: &Form, p: &MenuProblem) -> String {
    let name = |i: usize| part_name(f, i);
    match p {
        MenuProblem::NoTitle { node } => tr!("{} não tem título: o menu fica sem nome.", name(*node)).to_string(),
        MenuProblem::NoText { node } => tr!("{} não tem texto: a linha fica vazia no menu.", name(*node)).to_string(),
        MenuProblem::NoId { node } => tr!("{} não tem id: o código não sabe quando ele é escolhido.", name(*node)).to_string(),
        MenuProblem::Empty { node } => tr!("{} não tem itens: o Glove não mostra um menu vazio.", name(*node)).to_string(),
        MenuProblem::LooseSeparator { node } => {
            let m = f.nodes()[*node].parent.map(name).unwrap_or_default();
            tr!("Um separador sobra em {} (no começo, no fim ou logo após outro): o Glove não o mostra.", m).to_string()
        }
        MenuProblem::TooDeep { node } => tr!("{} é um submenu dentro de outro submenu: difícil de alcançar com o mouse.", name(*node)).to_string(),
        MenuProblem::TooLong { node, max } => tr!("{}: o nome passa de {} letras e alarga o menu (ou aperta a barra).", name(*node), max).to_string(),
        MenuProblem::SameName { node, name: n } => {
            let _ = node;
            tr!("Dois com o nome \"{}\" no mesmo lugar: quem usa não sabe qual escolher.", n).to_string()
        }
        MenuProblem::SameShortcut { node, other, shortcut } => tr!("{} usa {}, que já é de {}: só o primeiro responde.", name(*node), crate::ui::pretty_combo(shortcut), name(*other)).to_string(),
        MenuProblem::BadShortcut { node, shortcut } => tr!("{}: \"{}\" não é um atalho (por exemplo: Ctrl+S, Ctrl+Shift+Z, F5).", name(*node), shortcut).to_string(),
        MenuProblem::SystemShortcut { node, shortcut } => tr!("{}: {} usa Super, que é das teclas do Glove; o atalho não vale.", name(*node), crate::ui::pretty_combo(shortcut)).to_string(),
        MenuProblem::BareKey { node, shortcut } => tr!("{}: {} escreve nos campos; use Ctrl ou Alt junto.", name(*node), crate::ui::pretty_combo(shortcut)).to_string(),
        MenuProblem::TooManyMenus { node } => {
            let _ = node;
            tr!("Mais de {} menus não cabem na barra numa tela pequena: junte alguns.", MAX_MENUS).to_string()
        }
        MenuProblem::SameRole { node } => tr!("{}: já há um menu com este papel antes dele; só o primeiro aparece.", name(*node)).to_string(),
        MenuProblem::RoleInSubmenu { node } => tr!("{}: o papel (app ou window) só vale nos menus da barra.", name(*node)).to_string(),
        MenuProblem::WindowByName { node } => tr!("{} se chama Janela, e o Glove já tem esse menu: use o papel \"window\" para pôr itens nele.", name(*node)).to_string(),
    }
}

impl Studio {
    /// The menus open follow the selection: a part of the menus selected (in the tree, in a
    /// warning, after an edit) opens the menus down to it.
    pub(super) fn sync_menu_open(&mut self) {
        if self.testing || self.menu_seen == Some(self.sel) {
            return;
        }
        self.menu_seen = Some(self.sel);
        let Some(f) = self.form.as_ref() else { return };
        self.menu_open = match self.sel_index().filter(|&i| is_menu_part(f, i)) {
            Some(i) => chain(f, i).into_iter().map(|m| f.nodes()[m].start).collect(),
            None => Vec::new(),
        };
    }

    /// Selects a part of the menus and opens the menus down to it.
    fn menu_select(&mut self, i: usize) {
        let Some(f) = self.form.as_ref() else { return };
        self.sel = Some(f.nodes()[i].start);
        self.extra.clear();
        self.menu_open = chain(f, i).into_iter().map(|m| f.nodes()[m].start).collect();
        self.menu_seen = Some(self.sel);
    }

    /// The open menus, as nodes (or the menus of Glove without a node), from the bar down.
    fn open_menus(&self) -> Vec<Result<usize, &'static str>> {
        let Some(f) = self.form.as_ref() else { return Vec::new() };
        let mut out = Vec::new();
        for (k, &s) in self.menu_open.iter().enumerate() {
            if k == 0 && s == OPEN_APP {
                out.push(Err("app"));
                break;
            }
            if k == 0 && s == OPEN_WINDOW {
                out.push(Err("window"));
                break;
            }
            let Some(i) = f.nodes().iter().position(|n| n.start == s && n.tag == "menu") else { break };
            // Each one inside the one before.
            if let Some(Ok(prev)) = out.last() {
                if f.nodes()[i].parent != Some(*prev) {
                    break;
                }
            }
            out.push(Ok(i));
        }
        out
    }

    /// Where the bar and the open menus are, above the preview window `wr`.
    pub(super) fn menu_layout(&self, ui: &Ui, wr: Rect) -> MenuLayout {
        let strip = Rect::new(wr.x, wr.y - MB_GAP - MB_H, wr.w, MB_H);
        let mut lay = MenuLayout { strip, entries: Vec::new(), panels: Vec::new() };
        let Some(f) = self.form.as_ref() else { return lay };
        let nodes = f.nodes();
        let menus: Vec<usize> = f.menubar().map(|m| nodes[m].children.clone()).unwrap_or_default();
        let role = |r: &str| menus.iter().copied().find(|&m| nodes[m].attr("role") == Some(r));
        let fs = 12.5;
        let mut x = strip.x + 8.0;
        let mut push = |lay: &mut MenuLayout, text: &str, bold: bool, e: Entry| {
            let w = ui.fonts.measure(text, fs, bold) + 18.0;
            lay.entries.push((Rect::new(x, strip.y + 2.0, w, strip.h - 4.0), e));
            x += w;
        };
        push(&mut lay, &self.app_name(), true, Entry::App(role("app")));
        for &m in &menus {
            let n = &nodes[m];
            if n.attr("role").is_some() || (self.testing && !n.attr("visible").is_none_or(|v| v == "yes")) {
                continue;
            }
            let t = n.attr("title").filter(|t| !t.trim().is_empty()).unwrap_or(tr!("(sem título)"));
            push(&mut lay, t, false, Entry::Menu(m));
        }
        push(&mut lay, tr!("Janela"), false, Entry::Window(role("window")));
        if !self.testing {
            lay.entries.push((Rect::new(x + 2.0, strip.y + 3.0, 22.0, strip.h - 6.0), Entry::Add));
        }
        // The open menus: the first under its title, each submenu beside its row.
        let mut at: Option<(f32, f32)> = None;
        for (level, open) in self.open_menus().into_iter().enumerate() {
            let (menu, role) = match open {
                Ok(m) => (Some(m), nodes[m].attr("role").and_then(|r| match r {
                    "app" => Some("app"),
                    "window" => Some("window"),
                    _ => None,
                })),
                Err(r) => (None, Some(r)),
            };
            let menu = menu.or(role.and_then(|r| self::role_menu(f, r)));
            let (px, py) = match at {
                Some(p) => p,
                None => {
                    let e = lay.entries.iter().find(|(_, e)| match (e, menu, role) {
                        (Entry::App(_), _, Some("app")) | (Entry::Window(_), _, Some("window")) => true,
                        (Entry::Menu(k), Some(m), None) => *k == m,
                        _ => false,
                    });
                    match e {
                        Some((r, _)) => (r.x, strip.y + strip.h + 1.0),
                        None => break,
                    }
                }
            };
            let _ = level;
            let mut rows: Vec<Row> = Vec::new();
            let system = |items: &[String]| items.iter().map(|s| Row::System(s.clone())).collect::<Vec<_>>();
            let app = self.app_name();
            let own: Vec<Row> = menu
                .map(|m| nodes[m].children.iter().copied().filter(|&c| !self.testing || nodes[c].attr("visible").is_none_or(|v| v == "yes")).map(Row::Node).collect())
                .unwrap_or_default();
            match role {
                Some("app") => {
                    rows.push(Row::System(tr!("Sobre {}", app).to_string()));
                    if !own.is_empty() {
                        rows.push(Row::SystemSep);
                        rows.extend(own);
                    }
                    rows.push(Row::SystemSep);
                    rows.extend(system(&[tr!("Ocultar {}", app).to_string(), tr!("Ocultar Outros").to_string(), tr!("Mostrar Todos").to_string()]));
                    rows.push(Row::SystemSep);
                    rows.push(Row::System(tr!("Encerrar {}", app).to_string()));
                }
                Some("window") => {
                    rows.extend(system(&[tr!("Minimizar").to_string(), tr!("Zoom").to_string(), tr!("Entrar em Tela Cheia").to_string()]));
                    rows.push(Row::SystemSep);
                    rows.push(Row::System(tr!("Trazer Todas para a Frente").to_string()));
                    if !own.is_empty() {
                        rows.push(Row::SystemSep);
                        rows.extend(own);
                    }
                }
                _ => rows.extend(own),
            }
            // The width: the longest text with its shortcut and arrow.
            let mut w: f32 = if self.testing { 170.0 } else { 236.0 };
            for r in &rows {
                let rw = match r {
                    Row::Node(i) => {
                        let n = &nodes[*i];
                        let text = if n.tag == "menu" { n.attr("title") } else { n.attr("text") }.unwrap_or("");
                        let sc = n.attr("shortcut").and_then(normalize_shortcut).map(|s| shown_shortcut(&s)).unwrap_or_default();
                        28.0 + ui.fonts.measure(text, 13.0, false) + if sc.is_empty() { 0.0 } else { 26.0 + ui.fonts.measure(&sc, 12.0, false) } + if n.tag == "menu" { 22.0 } else { 0.0 } + 16.0
                    }
                    Row::System(s) => 28.0 + ui.fonts.measure(s, 13.0, false) + 16.0,
                    Row::SystemSep => 0.0,
                };
                w = w.max(rw);
            }
            let mut y = py + 5.0;
            let mut placed = Vec::new();
            for r in rows {
                let h = match &r {
                    Row::Node(i) if nodes[*i].tag == "separator" => SEP,
                    Row::SystemSep => SEP,
                    _ => ROW,
                };
                placed.push((Rect::new(px + 5.0, y, w - 10.0, h), r));
                y += h;
            }
            let add = if self.testing {
                None
            } else {
                let ay = y + 3.0;
                y += ADD;
                // Each as wide as its name, the room left shared among them.
                let lw = add_labels().map(|l| ui.fonts.measure(l, 11.5, false));
                let extra = ((w - 16.0 - lw.iter().sum::<f32>()) / 3.0).max(8.0);
                let mut bx = px + 8.0;
                Some([0, 1, 2].map(|k| {
                    let r = Rect::new(bx, ay, lw[k] + extra, ADD - 6.0);
                    bx += r.w;
                    r
                }))
            };
            let rect = Rect::new(px, py, w, y - py + 5.0);
            // The next one beside the open submenu of this one.
            let next = self.open_menus().get(level + 1).and_then(|o| o.ok());
            at = next.and_then(|sub| placed.iter().find(|(_, r)| *r == Row::Node(sub)).map(|(rr, _)| (rect.x + rect.w - 4.0, rr.y - 5.0)));
            lay.panels.push(Panel { menu, role, rect, rows: placed, add });
            if at.is_none() {
                break;
            }
        }
        lay
    }

    /// The name of the app on the bar: the title of the screen.
    fn app_name(&self) -> String {
        self.form.as_ref().map(|f| f.title().trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| tr!("App").to_string())
    }

    /// Takes the mouse from what is under the menus (the screen in Test, the designer).
    pub(super) fn menu_reserve(ui: &mut Ui, lay: &MenuLayout) {
        for r in lay.rects() {
            ui.reserve(r);
        }
    }

    /// Draws the bar and the open menus, and takes their clicks and drags.
    pub(super) fn menu_ui(&mut self, ui: &mut Ui, lay: &MenuLayout) {
        let t = ui.theme.clone();
        let p = ui.pointer();
        let Some(f) = self.form.as_ref() else { return };
        let nodes = f.nodes().to_vec();
        let problems: Vec<usize> = f.menu_problems().iter().map(|p| p.node()).collect();
        let has_bar = f.menubar().is_some();
        let sel = self.sel_index();
        let open = self.open_menus();
        let s = lay.strip;
        // The bar.
        ui.c.fill(rrect(s.x + 1.0, s.y + 2.0, s.w, s.h, 6.0), &solid(rgba(0, 0, 0, 28)));
        ui.c.fill(rrect(s.x, s.y, s.w, s.h, 6.0), &solid(t.menu_bg_a));
        ui.c.stroke(rrect(s.x + 0.5, s.y + 0.5, s.w - 1.0, s.h - 1.0, 6.0), &solid(t.separator), 1.0);
        let mut last_x = s.x;
        for (r, e) in &lay.entries {
            let is_open = match (e, open.first()) {
                (Entry::App(_), Some(Err("app"))) | (Entry::Window(_), Some(Err("window"))) => true,
                (Entry::App(Some(m)) | Entry::Window(Some(m)) | Entry::Menu(m), Some(Ok(o))) => m == o,
                _ => false,
            };
            let hover = r.contains(p);
            if is_open {
                ui.c.fill(rrect(r.x, r.y, r.w, r.h, 4.0), &solid(t.menu_hot));
            } else if hover {
                ui.c.fill(rrect(r.x, r.y, r.w, r.h, 4.0), &solid(rgba(128, 128, 128, 40)));
            }
            let ink = if is_open { rgba(255, 255, 255, 255) } else { t.menu_text };
            match e {
                Entry::Add => {
                    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                    let c = if hover { t.accent } else { t.text_dim };
                    ui.c.fill_rect(cx - 5.0, cy - 0.75, 10.0, 1.5, &solid(c));
                    ui.c.fill_rect(cx - 0.75, cy - 5.0, 1.5, 10.0, &solid(c));
                    if hover {
                        ui.tooltip(*r, tr!("Pôr um menu na barra"));
                    }
                }
                _ => {
                    let (text, bold) = match e {
                        Entry::App(_) => (self.app_name(), true),
                        Entry::Window(_) => (tr!("Janela").to_string(), false),
                        Entry::Menu(m) => (nodes[*m].attr("title").filter(|t| !t.trim().is_empty()).unwrap_or(tr!("(sem título)")).to_string(), false),
                        Entry::Add => unreachable!(),
                    };
                    let faded = !is_open && matches!(e, Entry::App(None) | Entry::Window(None));
                    let hidden = matches!(e, Entry::Menu(m) if nodes[*m].attr("visible").is_some_and(|v| v != "yes"));
                    let ink = if faded || hidden { fade(ink, 150) } else { ink };
                    ui.fonts.draw(ui.c, &text, r.x + 9.0, r.y + 14.5, 12.5, bold, ink);
                    if let Entry::Menu(m) = e {
                        if problems.contains(m) {
                            ui.c.fill(circle(r.x + r.w - 4.0, r.y + 4.0, 3.0), &solid(rgba(230, 160, 20, 255)));
                        }
                    }
                }
            }
            last_x = r.x + r.w;
        }
        // What the bar is, where there is room.
        let hint = if !has_bar && !self.testing { tr!("Sem menus: o + põe o primeiro") } else { tr!("Barra de menus do Glove (no alto da tela)") };
        let hw = ui.fonts.measure(hint, 10.5, false);
        if s.x + s.w - 10.0 - hw > last_x + 16.0 {
            ui.fonts.draw(ui.c, hint, s.x + s.w - 10.0 - hw, s.y + 15.5, 10.5, false, t.text_dim);
        }
        // The open menus.
        for pn in &lay.panels {
            let r = pn.rect;
            ui.c.fill(rrect(r.x + 1.0, r.y + 3.0, r.w, r.h, 7.0), &solid(rgba(0, 0, 0, 45)));
            ui.c.fill(rrect(r.x, r.y, r.w, r.h, 6.0), &solid(t.menu_bg_a));
            ui.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 6.0), &solid(t.separator), 1.0);
            for (rr, row) in &pn.rows {
                match row {
                    Row::SystemSep => ui.c.fill_rect(rr.x + 4.0, rr.y + 4.0, rr.w - 8.0, 1.0, &solid(t.separator)),
                    Row::System(text) => ui.fonts.draw(ui.c, text, rr.x + 22.0, rr.y + 15.5, 13.0, false, fade(t.menu_text, 110)),
                    Row::Node(i) => {
                        let n = &nodes[*i];
                        if n.tag == "separator" {
                            let c = if Some(*i) == sel { t.accent } else { t.separator };
                            ui.c.fill_rect(rr.x + 4.0, rr.y + 4.0, rr.w - 8.0, if Some(*i) == sel { 2.0 } else { 1.0 }, &solid(c));
                            continue;
                        }
                        let on_path = open.iter().any(|o| *o == Ok(*i));
                        let selected = Some(*i) == sel && !self.testing;
                        let live = f.menu_live(*i);
                        let hot = selected || (on_path && n.tag == "menu") || (self.testing && rr.contains(p) && live);
                        if hot {
                            ui.c.fill(rrect(rr.x, rr.y, rr.w, rr.h, 4.0), &solid(t.menu_hot));
                        } else if rr.contains(p) && !self.testing {
                            ui.c.fill(rrect(rr.x, rr.y, rr.w, rr.h, 4.0), &solid(rgba(128, 128, 128, 40)));
                        }
                        let hidden = n.attr("visible").is_some_and(|v| v != "yes");
                        let mut ink = if hot { rgba(255, 255, 255, 255) } else { t.menu_text };
                        if !live && !hot {
                            ink = fade(t.text_dim, 200);
                        }
                        if hidden {
                            ink = fade(ink, 120);
                        }
                        let checked = if self.testing { f.checked(n.attr("id").unwrap_or("")) } else { n.attr("checked") == Some("yes") };
                        if n.tag == "item" && checked {
                            ui.fonts.draw(ui.c, "✓", rr.x + 6.0, rr.y + 15.5, 13.0, false, ink);
                        }
                        let text = if n.tag == "menu" { n.attr("title") } else { n.attr("text") }.unwrap_or("");
                        let text = if text.trim().is_empty() && !self.testing { tr!("(sem texto)") } else { text };
                        let mut right = rr.x + rr.w - 8.0;
                        if n.tag == "menu" {
                            ui.fonts.draw(ui.c, "▸", right - 8.0, rr.y + 15.5, 12.0, false, ink);
                            right -= 18.0;
                        }
                        let sc = n.attr("shortcut").and_then(normalize_shortcut).map(|s| shown_shortcut(&s)).unwrap_or_default();
                        if !sc.is_empty() {
                            let sw = ui.fonts.measure(&sc, 12.0, false);
                            ui.fonts.draw(ui.c, &sc, right - sw, rr.y + 15.5, 12.0, false, if hot { ink } else { fade(ink, 170) });
                            right -= sw + 14.0;
                        }
                        let shown = ui.fonts.ellipsize(text, 13.0, false, (right - rr.x - 22.0).max(10.0));
                        ui.fonts.draw(ui.c, &shown, rr.x + 22.0, rr.y + 15.5, 13.0, false, ink);
                        if problems.contains(i) && !self.testing {
                            ui.c.fill(circle(rr.x + 3.0, rr.y + rr.h / 2.0, 3.0), &solid(rgba(230, 160, 20, 255)));
                        }
                    }
                }
            }
            if let Some(add) = pn.add {
                ui.c.fill_rect(r.x + 6.0, add[0].y - 3.0, r.w - 12.0, 1.0, &solid(t.separator));
                for (k, b) in add.iter().enumerate() {
                    let label = add_labels()[k];
                    let hover = b.contains(p);
                    if hover {
                        ui.c.fill(rrect(b.x, b.y, b.w, b.h, 4.0), &solid(rgba(128, 128, 128, 40)));
                    }
                    let lw = ui.fonts.measure(label, 11.5, false);
                    ui.fonts.draw(ui.c, label, b.x + (b.w - lw) / 2.0, b.y + 13.5, 11.5, false, if hover { t.accent } else { t.text_dim });
                }
            }
        }
        if self.testing {
            self.menu_test_input(ui, lay);
        } else {
            self.menu_design_input(ui, lay);
        }
    }

    /// Test: the menus open and close, a submenu opens under the pointer, and an item is chosen.
    fn menu_test_input(&mut self, ui: &mut Ui, lay: &MenuLayout) {
        let p = ui.pointer();
        let pressed = ui.mouse_pressed();
        let Some(f) = self.form.as_ref() else { return };
        // A submenu opens under the pointer.
        for (level, pn) in lay.panels.iter().enumerate() {
            for (rr, row) in &pn.rows {
                if let Row::Node(i) = row {
                    if rr.contains(p) && f.nodes()[*i].tag == "menu" && f.menu_live(*i) {
                        let s = f.nodes()[*i].start;
                        if self.menu_open.get(level + 1) != Some(&s) {
                            self.menu_open.truncate(level + 1);
                            self.menu_open.push(s);
                            ui.redraw = true;
                        }
                    }
                }
            }
        }
        if !pressed {
            return;
        }
        if !lay.covers(p) {
            if !self.menu_open.is_empty() {
                self.menu_open.clear();
                ui.redraw = true;
            }
            return;
        }
        for (r, e) in &lay.entries {
            if !r.contains(p) {
                continue;
            }
            let s = match e {
                Entry::Menu(m) => f.nodes()[*m].start,
                Entry::App(_) => OPEN_APP,
                Entry::Window(_) => OPEN_WINDOW,
                Entry::Add => return,
            };
            if self.menu_open.first() == Some(&s) {
                self.menu_open.clear();
            } else {
                self.menu_open = vec![s];
            }
            return;
        }
        for pn in &lay.panels {
            for (rr, row) in &pn.rows {
                let Row::Node(i) = row else { continue };
                if !rr.contains(p) || f.nodes()[*i].tag != "item" {
                    continue;
                }
                let i = *i;
                let path: Vec<String> = chain(f, i).iter().map(|&m| match f.nodes()[m].attr("role") {
                    Some("app") => self.app_name(),
                    Some("window") => tr!("Janela").to_string(),
                    _ => f.nodes()[m].attr("title").unwrap_or("").to_string(),
                }).collect();
                let text = f.nodes()[i].attr("text").unwrap_or("").to_string();
                let id = f.nodes()[i].attr("id").map(str::to_string);
                if let Some(f) = self.form.as_mut() {
                    if f.choose_node(i) {
                        self.notice = Some(match id {
                            Some(id) => tr!("Menu: {} ▸ {}. No app: form.clicked(\"{}\")", path.join(" ▸ "), text, id).to_string(),
                            None => tr!("Menu: {} ▸ {} (sem id: o código não o vê)", path.join(" ▸ "), text).to_string(),
                        });
                        self.menu_open.clear();
                    }
                }
                ui.redraw = true;
                return;
            }
        }
    }

    /// Design: a title opens its menu, a row is selected (and dragged), the `+` puts a menu,
    /// and the buttons at the bottom of a menu put an item, a submenu or a separator.
    fn menu_design_input(&mut self, ui: &mut Ui, lay: &MenuLayout) {
        let p = ui.pointer();
        let Some(f) = self.form.as_ref() else { return };
        let nodes = f.nodes().to_vec();
        let mb = f.menubar();
        // A drag of a row (or of a menu of the bar) moving.
        if let Some(Drag::MenuRow { node, at, moving }) = self.drag {
            let Some(i) = nodes.iter().position(|n| n.start == node) else {
                self.drag = None;
                return;
            };
            let far = (p.0 - at.0).abs() > 4.0 || (p.1 - at.1).abs() > 4.0;
            if !moving && far {
                self.drag = Some(Drag::MenuRow { node, at, moving: true });
            }
            if moving || far {
                ui.set_cursor(Cursor::Hand);
                let top = nodes[i].parent == mb;
                // Over a title: that menu opens, to drop the row in it.
                if !top {
                    for (r, e) in &lay.entries {
                        if let Entry::Menu(m) | Entry::App(Some(m)) | Entry::Window(Some(m)) = e {
                            if r.contains(p) && self.menu_open.first() != Some(&nodes[*m].start) && *m != i {
                                self.menu_open = vec![nodes[*m].start];
                                ui.redraw = true;
                            }
                        }
                    }
                }
                let target = self.menu_drop(lay, i, p);
                if let Some((_, line)) = target {
                    ui.c.fill(rrect(line.x, line.y, line.w, line.h, 1.0), &solid(ui.theme.accent));
                }
                if ui.mouse_released() {
                    self.drag = None;
                    if let Some((d, _)) = target {
                        if let Some(e) = self.form.as_ref().and_then(|f| edit::move_node(&self.src, f, i, d)) {
                            self.emit(e.text, None, None, Some(e.start));
                            self.menu_seen = None;
                        }
                    }
                }
                return;
            }
        }
        let pressed = ui.mouse_pressed();
        let right = ui.right_clicked(Rect::new(-1e6, -1e6, 2e6, 2e6));
        if !(pressed || right) || !lay.covers(p) {
            return;
        }
        for (r, e) in &lay.entries {
            if !r.contains(p) {
                continue;
            }
            match *e {
                Entry::Add => {
                    if pressed {
                        let items = self.add_menu_items(f);
                        ui.context_menu((r.x, r.y + r.h + 2.0), &items);
                    }
                }
                Entry::Menu(m) => {
                    let s = nodes[m].start;
                    if pressed && self.menu_open.first() == Some(&s) && self.sel == Some(s) {
                        self.menu_open.clear();
                        self.sel = None;
                        self.menu_seen = Some(None);
                    } else {
                        self.menu_select(m);
                        if pressed {
                            self.drag = Some(Drag::MenuRow { node: s, at: p, moving: false });
                        }
                    }
                    if right {
                        let items = self.row_menu_items(m);
                        ui.context_menu(p, &items);
                    }
                }
                Entry::App(node) | Entry::Window(node) => {
                    let sentinel = if matches!(e, Entry::App(_)) { OPEN_APP } else { OPEN_WINDOW };
                    let s = node.map(|m| nodes[m].start).unwrap_or(sentinel);
                    if self.menu_open.first() == Some(&s) {
                        self.menu_open.clear();
                        self.sel = None;
                    } else if let Some(m) = node {
                        self.menu_select(m);
                    } else {
                        self.sel = None;
                        self.menu_open = vec![sentinel];
                    }
                    self.menu_seen = Some(self.sel);
                }
            }
            ui.drop_focus();
            return;
        }
        for pn in &lay.panels {
            if !pn.rect.contains(p) {
                continue;
            }
            if let Some(add) = pn.add {
                for (k, b) in add.iter().enumerate() {
                    if b.contains(p) && pressed {
                        let kind = ["menu-item", "submenu", "menu-separator"][k];
                        let to = match (pn.menu, pn.role) {
                            (Some(m), _) => AddTo::Menu(m),
                            (None, Some(r)) => AddTo::Role(r),
                            _ => return,
                        };
                        self.menu_add(kind, Some(to));
                        return;
                    }
                }
            }
            for (rr, row) in &pn.rows {
                let Row::Node(i) = row else { continue };
                if !rr.contains(p) {
                    continue;
                }
                let i = *i;
                self.menu_select(i);
                if nodes[i].tag == "menu" {
                    let s = nodes[i].start;
                    let mut c: Vec<usize> = self.menu_open.clone();
                    if c.last() != Some(&s) {
                        c.push(s);
                    }
                    self.menu_open = c;
                }
                if pressed {
                    self.drag = Some(Drag::MenuRow { node: nodes[i].start, at: p, moving: false });
                }
                if right {
                    let items = self.row_menu_items(i);
                    ui.context_menu(p, &items);
                }
                ui.drop_focus();
                return;
            }
            return;
        }
    }

    /// Where a dragged part goes: the place and the line that shows it.
    fn menu_drop(&self, lay: &MenuLayout, i: usize, p: (f32, f32)) -> Option<(Drop, Rect)> {
        let f = self.form.as_ref()?;
        let nodes = f.nodes();
        let mb = f.menubar()?;
        if nodes[i].parent == Some(mb) {
            // A menu of the bar: between the others (the menus of Glove stay where they are).
            if nodes[i].attr("role").is_some() || !lay.strip.contains(p) {
                return None;
            }
            let normal: Vec<(Rect, usize)> = lay.entries.iter().filter_map(|(r, e)| if let Entry::Menu(m) = e { Some((*r, *m)) } else { None }).collect();
            let k = normal.iter().filter(|(r, _)| r.x + r.w / 2.0 < p.0).count();
            let kids = &nodes[mb].children;
            let index = match normal.get(k) {
                Some((_, m)) => kids.iter().position(|c| c == m)?,
                None => normal.last().and_then(|(_, m)| kids.iter().position(|c| c == m)).map_or(kids.len(), |x| x + 1),
            };
            let x = normal.get(k).map(|(r, _)| r.x).or(normal.last().map(|(r, _)| r.x + r.w))?;
            return Some((Drop { parent: mb, index }, Rect::new(x - 1.0, lay.strip.y + 3.0, 2.0, lay.strip.h - 6.0)));
        }
        let pn = lay.panels.iter().rev().find(|pn| pn.rect.contains(p))?;
        let menu = pn.menu?;
        if edit::within(f, menu, i) {
            return None;
        }
        let rows: Vec<&(Rect, Row)> = pn.rows.iter().filter(|(_, r)| matches!(r, Row::Node(_))).collect();
        let k = rows.iter().filter(|(r, _)| r.y + r.h / 2.0 < p.1).count();
        let y = match rows.get(k) {
            Some((r, _)) => r.y,
            None => rows.last().map_or(pn.rect.y + 5.0, |(r, _)| r.y + r.h),
        };
        Some((Drop { parent: menu, index: k }, Rect::new(pn.rect.x + 8.0, y - 1.0, pn.rect.w - 16.0, 2.0)))
    }

    /// The menu of the `+` of the bar.
    fn add_menu_items(&self, f: &Form) -> Vec<crate::menu::MenuItem> {
        use crate::menu::MenuItem;
        let has = |r: &str| role_menu(f, r).is_some();
        vec![
            MenuItem::new("studio.menu.add-menu", tr!("Menu"), ""),
            MenuItem::Separator,
            MenuItem::new("studio.menu.add-app", tr!("Item no menu do app"), "").enabled(true).checked(has("app")),
            MenuItem::new("studio.menu.add-window", tr!("Item no menu Janela"), "").enabled(true).checked(has("window")),
        ]
    }

    /// The menu of the right button on a part of the menus.
    fn row_menu_items(&self, i: usize) -> Vec<crate::menu::MenuItem> {
        use crate::menu::MenuItem;
        let Some(f) = self.form.as_ref() else { return Vec::new() };
        let nodes = f.nodes();
        let parent = nodes[i].parent.unwrap_or(0);
        let kids = &nodes[parent].children;
        let pos = kids.iter().position(|&c| c == i).unwrap_or(0);
        let top = Some(parent) == f.menubar();
        let (back, fwd) = if top { (tr!("Mover para a esquerda"), tr!("Mover para a direita")) } else { (tr!("Mover para cima"), tr!("Mover para baixo")) };
        let mut items = vec![
            MenuItem::new("studio.menu.up", back, if top { "Alt+Left" } else { "Alt+Up" }).enabled(pos > 0),
            MenuItem::new("studio.menu.down", fwd, if top { "Alt+Right" } else { "Alt+Down" }).enabled(pos + 1 < kids.len()),
        ];
        if !top {
            let targets: Vec<MenuItem> = f
                .menubar()
                .map(|mb| nodes[mb].children.clone())
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .filter(|(_, m)| *m != parent && *m != i)
                .map(|(k, m)| {
                    let name = match nodes[m].attr("role") {
                        Some("app") => self.app_name(),
                        Some("window") => tr!("Janela").to_string(),
                        _ => nodes[m].attr("title").unwrap_or("").to_string(),
                    };
                    MenuItem::new(&format!("studio.menu.to.{k}"), &name, "")
                })
                .collect();
            if !targets.is_empty() {
                items.push(MenuItem::submenu(tr!("Mover para o menu"), targets));
            }
        }
        items.push(MenuItem::Separator);
        items.push(MenuItem::new("studio.menu.dup", tr!("Duplicar"), "Ctrl+D"));
        items.push(MenuItem::new("studio.menu.delete", tr!("Apagar"), "Delete"));
        items
    }

    /// A pick of a menu of the parts of the menus (`studio.menu.…`).
    pub(super) fn menu_action(&mut self, a: &str) {
        match a {
            "add-menu" => self.menu_add("menu", None),
            "add-app" => self.menu_add("menu-item", Some(AddTo::Role("app"))),
            "add-window" => self.menu_add("menu-item", Some(AddTo::Role("window"))),
            "up" => self.menu_move(-1),
            "down" => self.menu_move(1),
            "dup" => self.duplicate_sel(),
            "delete" => self.delete_sel(),
            _ => {
                if let Some(k) = a.strip_prefix("to.").and_then(|k| k.parse::<usize>().ok()) {
                    let Some(f) = self.form.as_ref() else { return };
                    let (Some(i), Some(mb)) = (self.sel_index(), f.menubar()) else { return };
                    let Some(&m) = f.nodes()[mb].children.get(k) else { return };
                    let d = Drop { parent: m, index: f.nodes()[m].children.len() };
                    if let Some(e) = edit::move_node(&self.src, f, i, d) {
                        self.emit(e.text, None, None, Some(e.start));
                        self.menu_seen = None;
                    }
                }
            }
        }
    }

    /// Moves the selected part one place back (-1) or forward (1) among its siblings.
    pub(super) fn menu_move(&mut self, dir: i32) {
        let Some(f) = self.form.as_ref() else { return };
        let Some(i) = self.sel_index() else { return };
        let Some(parent) = f.nodes()[i].parent else { return };
        let kids = &f.nodes()[parent].children;
        let Some(pos) = kids.iter().position(|&c| c == i) else { return };
        let index = if dir < 0 {
            if pos == 0 {
                return;
            }
            pos - 1
        } else {
            if pos + 1 >= kids.len() {
                return;
            }
            pos + 2
        };
        if let Some(e) = edit::move_node(&self.src, f, i, Drop { parent, index }) {
            self.emit(e.text, Some((usize::MAX - 7, "menu-move".into())), None, Some(e.start));
            self.menu_seen = None;
        }
    }

    /// The keys on a selected part of the menus: the arrows go from one to the other (into a
    /// submenu and out of it), and with Alt they move it. True when the key was for it.
    pub(super) fn menu_key(&mut self, combo: &str) -> bool {
        let Some(f) = self.form.as_ref() else { return false };
        let Some(i) = self.sel_index().filter(|&i| is_menu_part(f, i)) else { return false };
        let nodes = f.nodes();
        let Some(parent) = nodes[i].parent else { return false };
        let top = Some(parent) == f.menubar();
        let kids = nodes[parent].children.clone();
        let pos = kids.iter().position(|&c| c == i).unwrap_or(0);
        let (back, fwd, inward, outward) = if top { ("Left", "Right", "Down", "") } else { ("Up", "Down", "Right", "Left") };
        let go = |k: usize| Some(k);
        let next = match combo {
            c if c == back => pos.checked_sub(1).map(|k| kids[k]),
            c if c == fwd => kids.get(pos + 1).copied(),
            c if c == inward && nodes[i].tag == "menu" => nodes[i].children.first().copied(),
            c if !outward.is_empty() && c == outward && nodes[parent].tag == "menu" && nodes[parent].parent != f.menubar() => go(parent),
            c if !outward.is_empty() && c == outward && nodes[parent].tag == "menu" => go(parent),
            c if c == format!("Alt+{back}") => {
                self.menu_move(-1);
                return true;
            }
            c if c == format!("Alt+{fwd}") => {
                self.menu_move(1);
                return true;
            }
            _ => return matches!(combo, "Left" | "Right" | "Up" | "Down" | "Shift+Left" | "Shift+Right" | "Shift+Up" | "Shift+Down"),
        };
        if let Some(k) = next {
            self.menu_select(k);
        }
        true
    }

    /// Puts a part of the menus: `menu` (in the bar, with a first item), `menu-item`,
    /// `submenu` (with a first item) or `menu-separator`. Without a place, the selection says
    /// where (inside the selected menu, after the selected item); without menus, the first
    /// menu is made, and the bar with it.
    pub(super) fn menu_add(&mut self, kind: &str, to: Option<AddTo>) {
        let Some(f) = self.form.as_ref() else { return };
        let nodes = f.nodes();
        let mut text = self.src.clone();
        // The bar.
        let mut mb_start = f.menubar().map(|m| nodes[m].start);
        if mb_start.is_none() && (kind == "menu" || f.menubar().is_none()) {
            let Some((t, s)) = put(&text, Place::Screen(0), "<menubar/>") else { return };
            text = t;
            mb_start = Some(s);
        }
        let Some(mb_start) = mb_start else { return };
        let f = match Form::parse(&text) {
            Ok(f) => f,
            Err(_) => return,
        };
        let nodes = f.nodes();
        let Some(mb) = nodes.iter().position(|n| n.start == mb_start) else { return };
        let item = |f: &Form, parent: usize| -> String {
            let taken: Vec<&str> = f.nodes().iter().filter_map(|n| n.attr("id")).collect();
            let mut k = 1;
            let id = loop {
                let id = if k == 1 { "item".to_string() } else { format!("item{k}") };
                if !taken.contains(&id.as_str()) {
                    break id;
                }
                k += 1;
            };
            let names: Vec<&str> = f.nodes()[parent].children.iter().filter_map(|&c| f.nodes()[c].attr("text")).collect();
            let base = tr!("Novo item");
            let mut k = 1;
            let text = loop {
                let t = if k == 1 { base.to_string() } else { format!("{base} {k}") };
                if !names.contains(&t.as_str()) {
                    break t;
                }
                k += 1;
            };
            format!("<item id=\"{id}\" text=\"{}\"/>", escape(&text))
        };
        if kind == "menu" {
            let titles: Vec<&str> = nodes[mb].children.iter().filter_map(|&c| nodes[c].attr("title")).collect();
            let base = tr!("Menu");
            let mut k = 1;
            let title = loop {
                let t = if k == 1 { base.to_string() } else { format!("{base} {k}") };
                if !titles.contains(&t.as_str()) {
                    break t;
                }
                k += 1;
            };
            // After the last menu of the file that is not of Glove (their place does not matter).
            let Some((t, s)) = put(&text, Place::End(mb_start), &format!("<menu title=\"{}\"/>", escape(&title))) else { return };
            let Ok(nf) = Form::parse(&t) else { return };
            let Some(m) = nf.nodes().iter().position(|n| n.start == s) else { return };
            let Some((t, _)) = put(&t, Place::End(s), &item(&nf, m)) else { return };
            let _ = m;
            self.emit(t, None, None, Some(s));
            self.menu_seen = None;
            return;
        }
        // The menu (and the place in it) where the new part goes.
        let sel = self.sel_index().and_then(|i| {
            let old = self.form.as_ref()?;
            let s = old.nodes()[i].start;
            // The selection in the new text (the bar may have come before it).
            let shift = if text.len() > self.src.len() && s >= mb_start { text.len() - self.src.len() } else { 0 };
            nodes.iter().position(|n| n.start == s + shift)
        });
        let (parent, index) = match to {
            Some(AddTo::Menu(m)) => {
                let s = self.form.as_ref().map(|o| o.nodes()[m].start).unwrap_or(0);
                let Some(m) = nodes.iter().position(|n| n.start == s) else { return };
                (m, nodes[m].children.len())
            }
            Some(AddTo::Role(r)) => match role_menu(&f, r) {
                Some(m) => (m, nodes[m].children.len()),
                None => {
                    let Some((t, s)) = put(&text, Place::End(mb_start), &format!("<menu role=\"{r}\"/>")) else { return };
                    text = t;
                    let Ok(nf) = Form::parse(&text) else { return };
                    let Some(m) = nf.nodes().iter().position(|n| n.start == s) else { return };
                    return self.finish_add(text, nf, m, 0, kind, &item);
                }
            },
            None => match sel.filter(|&i| is_menu_part(&f, i)) {
                Some(i) if nodes[i].tag == "menu" => (i, nodes[i].children.len()),
                Some(i) if nodes[i].tag != "menubar" => {
                    let p = nodes[i].parent.unwrap_or(mb);
                    (p, nodes[p].children.iter().position(|&c| c == i).map_or(0, |k| k + 1))
                }
                _ => {
                    let open = self.open_menus().last().and_then(|o| o.ok()).and_then(|m| {
                        let s = self.form.as_ref()?.nodes()[m].start;
                        nodes.iter().position(|n| n.start == s)
                    });
                    match open.or(nodes[mb].children.iter().copied().find(|&m| nodes[m].attr("role").is_none())) {
                        Some(m) => (m, nodes[m].children.len()),
                        None => {
                            // No menu yet: the first one, with this part in it.
                            if kind == "menu-item" {
                                self.src_with(text);
                                return self.menu_add("menu", None);
                            }
                            let Some((t, s)) = put(&text, Place::End(mb_start), &format!("<menu title=\"{}\"/>", escape(tr!("Menu")))) else { return };
                            text = t;
                            let Ok(nf) = Form::parse(&text) else { return };
                            let Some(m) = nf.nodes().iter().position(|n| n.start == s) else { return };
                            return self.finish_add(text, nf, m, 0, kind, &item);
                        }
                    }
                }
            },
        };
        self.finish_add(text, f, parent, index, kind, &item);
    }

    /// The text with the bar just made, kept for the next step of an add.
    fn src_with(&mut self, text: String) {
        if text != self.src {
            self.emit(text, None, None, None);
        }
    }

    fn finish_add(&mut self, text: String, f: Form, parent: usize, index: usize, kind: &str, item: &dyn Fn(&Form, usize) -> String) {
        let snippet = match kind {
            "submenu" => format!("<menu title=\"{}\"/>", escape(tr!("Submenu"))),
            "menu-separator" => "<separator/>".to_string(),
            _ => item(&f, parent),
        };
        let e = edit::insert(&text, &f, Drop { parent, index }, &snippet);
        let mut out = e.text;
        let start = e.start;
        if kind == "submenu" {
            if let Ok(nf) = Form::parse(&out) {
                if let Some(m) = nf.nodes().iter().position(|n| n.start == start) {
                    if let Some((t, _)) = put(&out, Place::End(start), &item(&nf, m)) {
                        out = t;
                    }
                }
            }
        }
        if Form::parse(&out).is_err() {
            return;
        }
        self.emit(out, None, None, Some(start));
        self.menu_seen = None;
    }

    /// The attributes panel of a part of the menus: what matters for it, in words.
    pub(super) fn menu_inspector(&mut self, ui: &mut Ui, r: Rect, i: usize) {
        let t = ui.theme.clone();
        let Some(f) = self.form.as_ref() else { return };
        let n = f.written(i);
        let mb = f.menubar();
        let top = n.parent == mb && n.tag == "menu";
        let warns: Vec<String> = f.menu_problems().iter().filter(|p| p.node() == i).map(|p| menu_warning(f, p)).collect();
        let keys: &[&str] = match n.tag.as_str() {
            "menu" => &["title", "id"],
            "item" => &["text", "id", "action", "target", "value", "checked"],
            _ => &[],
        };
        if self.fields_for != Some(n.start) {
            self.fields = keys.iter().map(|k| (k.to_string(), n.attr(k).unwrap_or("").to_string())).collect();
            self.fields.insert("shortcut".into(), n.attr("shortcut").and_then(normalize_shortcut).unwrap_or_else(|| n.attr("shortcut").unwrap_or("").to_string()));
            self.fields_for = Some(n.start);
        }
        let lw = 84.0;
        let inner_w = r.w - 32.0;
        let fw = inner_w - lw - 12.0;
        let mut changes: Vec<(&'static str, String)> = Vec::new();
        let mut coalesce = None;
        let (mut delete, mut up, mut down, mut add) = (false, false, false, None);
        let mut off = self.insp_scroll;
        let area = Rect::new(r.x + 1.0, r.y, r.w - 1.0, r.h);
        let mut used = 0.0;
        let parent_kids = n.parent.map(|p| f.nodes()[p].children.clone()).unwrap_or_default();
        let pos = parent_kids.iter().position(|&c| c == i).unwrap_or(0);
        let has_children = !n.children.is_empty();
        let _ = has_children;
        ui.scroll_view(area, &mut off, self.insp_h, |ui| {
            let (x0, y0) = ui.cursor();
            let (_, h) = ui.area_size(Rect::new(x0 + 15.0, y0 + 14.0, inner_w, 0.0), |ui| {
                let what = match (n.tag.as_str(), top, n.attr("role")) {
                    ("menubar", ..) => tr!("Barra de menus"),
                    ("menu", true, Some("app")) => tr!("Itens do menu do app"),
                    ("menu", true, Some("window")) => tr!("Itens do menu Janela"),
                    ("menu", true, _) => tr!("Menu da barra"),
                    ("menu", false, _) => tr!("Submenu"),
                    ("item", ..) => tr!("Item de menu"),
                    _ => tr!("Separador de menu"),
                };
                ui.heading(what);
                ui.small(&tr!("<{}>, linha {} do arquivo", n.tag, n.line));
                ui.space(8.0);
                for w in &warns {
                    ui.label_ex(w, 11.5, false, rgba(200, 130, 10, 255));
                    ui.space(2.0);
                }
                if !warns.is_empty() {
                    ui.space(6.0);
                }
                match n.tag.as_str() {
                    "menubar" => {
                        ui.small_wrapped(tr!("Os menus do app ficam na barra de menus do Glove, no alto da tela, e não na janela. A ordem do arquivo é a ordem da barra; o menu com o nome do app e o menu Janela o Glove já põe, e eles levam itens seus pelo papel."));
                        ui.space(8.0);
                        if ui.button(tr!("Pôr um menu")) {
                            add = Some("menu");
                        }
                    }
                    "separator" => {
                        ui.small_wrapped(tr!("Uma linha entre grupos de itens. No começo, no fim ou depois de outra, ela não aparece."));
                    }
                    _ => {
                        let label = |k: &str| match k {
                            "title" => tr!("Título"),
                            "text" => tr!("Texto"),
                            "action" => tr!("Ação"),
                            "target" => tr!("Alvo"),
                            "value" => tr!("Valor"),
                            "checked" => tr!("Marcado"),
                            _ => "id",
                        };
                        let role_fixed = top && n.attr("role").is_some();
                        for k in keys {
                            if *k == "title" && role_fixed {
                                continue;
                            }
                            let v = self.fields.entry(k.to_string()).or_default();
                            ui.form_row(label(k), lw, |ui| {
                                if ui.text_field(v, fw) {
                                    changes.push((leak(k), v.clone()));
                                    coalesce = Some((n.start, k.to_string()));
                                }
                            });
                        }
                        if n.tag == "item" {
                            let v = self.fields.entry("shortcut".into()).or_default();
                            let mut clear = false;
                            ui.form_row(tr!("Atalho"), lw, |ui| {
                                ui.horizontal(|ui| {
                                    if ui.shortcut_field(v, if v.is_empty() { fw } else { fw - 38.0 }) {
                                        changes.push(("shortcut", v.clone()));
                                    }
                                    if !v.is_empty() && ui.small_button("×") {
                                        clear = true;
                                    }
                                });
                            });
                            if clear {
                                v.clear();
                                changes.push(("shortcut", String::new()));
                            }
                            let kinds = [tr!("Comum").to_string(), tr!("Com marca, desmarcado").to_string(), tr!("Com marca, marcado").to_string()];
                            let was = match n.attr("checked") {
                                None => 0,
                                Some("yes") => 2,
                                Some(_) => 1,
                            };
                            let mut k = was;
                            ui.form_row(tr!("Tipo"), lw, |ui| {
                                ui.popup(&mut k, &kinds, fw);
                            });
                            if k != was {
                                changes.push(("checked", ["", "no", "yes"][k].to_string()));
                            }
                        }
                        if top {
                            let roles = [tr!("Menu comum").to_string(), tr!("Itens no menu do app").to_string(), tr!("Itens no menu Janela").to_string()];
                            let was = match n.attr("role") {
                                Some("app") => 1,
                                Some("window") => 2,
                                _ => 0,
                            };
                            let mut k = was;
                            ui.form_row(tr!("Papel"), lw, |ui| {
                                ui.popup(&mut k, &roles, fw);
                            });
                            if k != was {
                                changes.push(("role", ["", "app", "window"][k].to_string()));
                            }
                        }
                        let mut visible = n.attr("visible").is_none_or(|v| v == "yes");
                        let mut enabled = n.attr("enabled").is_none_or(|v| v == "yes");
                        ui.space(4.0);
                        if ui.checkbox(&mut visible, tr!("Aparece")) {
                            changes.push(("visible", if visible { String::new() } else { "no".into() }));
                        }
                        if ui.checkbox(&mut enabled, tr!("Pode ser escolhido")) {
                            changes.push(("enabled", if enabled { String::new() } else { "no".into() }));
                        }
                        // How the code sees it.
                        if let Some(id) = n.attr("id").filter(|_| n.tag == "item") {
                            ui.space(10.0);
                            ui.label_ex(&tr!("No código").to_uppercase(), 10.5, true, t.text_dim);
                            ui.label_ex(&format!("if form.clicked(\"{id}\") {{ … }}"), 11.5, false, t.text);
                            if n.attr("checked").is_some() {
                                ui.label_ex(&format!("form.checked(\"{id}\")"), 11.5, false, t.text);
                            }
                            ui.label_ex(&format!("form.set(\"{id}\", \"enabled\", \"no\")"), 11.5, false, t.text);
                        }
                        if n.tag == "menu" {
                            ui.space(10.0);
                            ui.label_ex(&tr!("Pôr neste menu").to_uppercase(), 10.5, true, t.text_dim);
                            ui.horizontal(|ui| {
                                ui.spacing(6.0);
                                if ui.small_button(tr!("Item")) {
                                    add = Some("menu-item");
                                }
                                if ui.small_button(tr!("Submenu")) {
                                    add = Some("submenu");
                                }
                                if ui.small_button(tr!("Separador")) {
                                    add = Some("menu-separator");
                                }
                            });
                        }
                    }
                }
                if n.tag != "menubar" {
                    ui.space(12.0);
                    ui.horizontal(|ui| {
                        ui.spacing(6.0);
                        let (b, fw_) = if top { (tr!("◂ Esquerda"), tr!("Direita ▸")) } else { (tr!("▴ Subir"), tr!("▾ Descer")) };
                        if pos > 0 && ui.small_button(b) {
                            up = true;
                        }
                        if pos + 1 < parent_kids.len() && ui.small_button(fw_) {
                            down = true;
                        }
                    });
                }
                ui.space(10.0);
                if ui.button(tr!("Apagar")) {
                    delete = true;
                }
            });
            used = h + 28.0;
            ui.alloc(inner_w, used);
        });
        self.insp_scroll = off;
        if (used - self.insp_h).abs() > 0.5 {
            self.insp_h = used;
            ui.redraw = true;
        }
        if !changes.is_empty() {
            // A text typed into an item with the id the designer made: the id follows it.
            if let Some((_, text)) = changes.iter().find(|(k, _)| *k == "text") {
                // The id follows while it is one the designer made, or the one the old text gave.
                let old = slug(n.attr("text").unwrap_or(""));
                let follows = |id: &str| auto_id(id) || id.strip_prefix(old.as_str()).is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()));
                if n.tag == "item" && n.attr("id").is_none_or(follows) && !text.trim().is_empty() {
                    let f = self.form.as_ref().unwrap();
                    let base = slug(text);
                    let taken: Vec<&str> = f.nodes().iter().enumerate().filter(|(k, _)| *k != i).filter_map(|(_, n)| n.attr("id")).collect();
                    let mut k = 1;
                    let id = loop {
                        let id = if k == 1 { base.clone() } else { format!("{base}{k}") };
                        if !taken.contains(&id.as_str()) {
                            break id;
                        }
                        k += 1;
                    };
                    self.fields.insert("id".into(), id.clone());
                    changes.push(("id", id));
                }
            }
            let ch: Vec<(usize, &str, String)> = changes.into_iter().map(|(k, v)| (i, k, v)).collect();
            self.set_attrs(ch, coalesce);
            self.fields_for = self.sel;
        }
        if up {
            self.menu_move(-1);
        }
        if down {
            self.menu_move(1);
        }
        if let Some(kind) = add {
            let to = if n.tag == "menu" { Some(AddTo::Menu(i)) } else { None };
            self.menu_add(kind, to);
        }
        if delete {
            self.delete_sel();
        }
    }
}

/// The menu of the file with a role (`app` or `window`).
fn role_menu(f: &Form, r: &str) -> Option<usize> {
    let mb = f.menubar()?;
    f.nodes()[mb].children.iter().copied().find(|&m| f.nodes()[m].attr("role") == Some(r))
}

/// Where `put` puts a tag: at the start of the screen, or at the end of the node that starts at
/// a byte.
enum Place {
    Screen(usize),
    End(usize),
}

/// Puts `snippet` in the text: the new text and where the tag starts.
fn put(text: &str, at: Place, snippet: &str) -> Option<(String, usize)> {
    let f = Form::parse(text).ok()?;
    let d = match at {
        Place::Screen(index) => Drop { parent: 0, index },
        Place::End(s) => {
            let p = f.nodes().iter().position(|n| n.start == s)?;
            Drop { parent: p, index: f.nodes()[p].children.len() }
        }
    };
    let e = edit::insert(text, &f, d, snippet);
    Form::parse(&e.text).ok()?;
    Some((e.text, e.start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_from_texts() {
        assert_eq!(slug("Salvar como…"), "salvar_como");
        assert_eq!(slug("Ação"), "acao");
        assert_eq!(slug("3D"), "item_3d");
        assert_eq!(slug("…"), "item");
        assert!(auto_id("item") && auto_id("item12") && !auto_id("items") && !auto_id("save"));
    }

    fn studio(src: &str) -> Studio {
        let mut s = Studio::new();
        s.sync(src);
        s
    }

    #[test]
    fn the_first_menu_makes_the_bar() {
        let mut s = studio("<screen title=\"T\">\n  <button id=\"ok\" text=\"OK\"/>\n</screen>\n");
        s.menu_add("menu", None);
        let f = s.form().unwrap();
        let m = f.menus();
        assert_eq!(m.len(), 1, "{}", s.src);
        assert_eq!(m[0].items.len(), 1);
        // The menu is selected, and so it is open.
        assert_eq!(f.nodes()[s.sel_index().unwrap()].tag, "menu");
        // An item goes in the selected menu, a second one with its own id and text.
        s.menu_add("menu-item", None);
        s.menu_add("menu-separator", None);
        s.menu_add("submenu", None);
        let f = s.form().unwrap();
        assert!(f.menu_problems().is_empty(), "{:?}\n{}", f.menu_problems(), s.src);
        let ids: Vec<&str> = f.menu_item_nodes().iter().filter_map(|&i| f.nodes()[i].attr("id")).collect();
        assert_eq!(ids, ["item", "item2", "item3"], "{}", s.src);
    }

    #[test]
    fn the_items_of_glove_menus_make_their_menu() {
        let mut s = studio("<screen title=\"T\"/>\n");
        s.menu_add("menu-item", Some(AddTo::Role("app")));
        let m = s.form().unwrap().menus();
        assert_eq!(m.len(), 1, "{}", s.src);
        assert_eq!(m[0].title, "@app");
    }

    #[test]
    fn moving_an_item() {
        let mut s = studio("<screen>\n  <menubar>\n    <menu title=\"F\">\n      <item id=\"a\" text=\"A\"/>\n      <item id=\"b\" text=\"B\"/>\n    </menu>\n  </menubar>\n</screen>\n");
        let f = s.form().unwrap();
        let b = f.nodes().iter().position(|n| n.attr("id") == Some("b")).unwrap();
        s.sel = Some(f.nodes()[b].start);
        s.menu_move(-1);
        let ids: Vec<String> = s.form().unwrap().menus()[0].items.iter().map(|i| match i {
            crate::menu::MenuItem::Item { id, .. } => id.clone(),
            _ => String::new(),
        }).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(s.form().unwrap().nodes()[s.sel_index().unwrap()].attr("id"), Some("b"));
    }
}
