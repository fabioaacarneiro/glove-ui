//! The designer of a screen (`Studio`): the palette and the component tree on the left, the
//! screen in the middle (drawn by the same loader the apps use, `glove_ui::form`, inside a
//! window whose size can be dragged) and the attributes on the right.
//!
//! In a `<constraints>` it works like the layout editor of Android Studio: the selected
//! component shows a circle on each side; dragging a circle to the edge of the parent, to a
//! side of another component or to a guide makes the rule (`top="logo.bottom"`) with the
//! margin of where it is, so nothing jumps; dragging the component changes its margins (or
//! its bias, when it is held between two anchors); the eight handles change its size.
//! Shift+click selects more components; the Organize menu (the button on top, or the right
//! button on the screen) anchors, centers, stretches, aligns, chains, wraps in a column, a row
//! or a stack, and clears the rules.
//!
//! The Studio does not own the text: `show` takes it and gives back an edit, and the owner
//! (the window of `gforms`, or the tab of Glove Code) keeps the undo. Every edit touches only
//! its place in the text (edit.rs).

use super::edit::{self, Drop, is_container};
use crate::tr;
use crate::Cursor;
use crate::form::{COMMON, Form, FormError, LAYOUT, Node, TAGS};
use crate::layout::Problem;
use crate::paint::draw::{circle, rgba, rrect, solid};
use crate::paint::tiny_skia::{Path, PathBuilder};
use crate::{Rect, Ui, SCROLLBAR_W};
use std::collections::HashMap;

mod menus;
use menus::{is_menu_part, menu_warning, palette_menu_tag, MB_GAP, MB_H};

const SIDE: [&str; 4] = ["start", "top", "end", "bottom"];
/// How near (points) a drag snaps to an edge, a center or a guide.
const SNAP: f32 = 8.0;
const BAR_H: f32 = 34.0;
/// The title bar of the preview window.
const WIN_BAR: f32 = 26.0;
/// The width of the rulers.
const RULER: f32 = 22.0;
/// The room around the window in the view.
const VIEW_M: f32 = 20.0;
const ZOOM_MIN: f32 = 0.1;
const ZOOM_MAX: f32 = 8.0;

/// The zoom asked by a key or a button, done in the next frame of the canvas.
#[derive(Clone, Copy, Debug)]
enum ZoomAsk {
    In,
    Out,
    Actual,
    Fit,
}

fn zoom_labels(pct: &str) -> [&str; 4] {
    ["−", pct, "+", tr!("Ajustar")]
}

/// The widths of the segments of the box of the zoom (the percentage as wide as "800%").
fn zoom_widths(ui: &Ui, labels: &[&str; 4]) -> [f32; 4] {
    let pct = ui.fonts.measure("800%", 12.0, true).max(ui.fonts.measure(labels[1], 12.0, true));
    [28.0, pct + 18.0, 28.0, ui.fonts.measure(labels[3], 12.0, false) + 20.0]
}

fn zoom_box_width(ui: &Ui) -> f32 {
    zoom_widths(ui, &zoom_labels("800%")).iter().sum()
}

/// The next step of the zoom: the usual ones (25%, 33%, 50%, 67%, 100%, 150%, 200%…).
fn zoom_step(z: f32, larger: bool) -> f32 {
    const STEPS: [f32; 13] = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 8.0];
    if larger {
        STEPS.iter().copied().find(|s| *s > z + 0.005).unwrap_or(ZOOM_MAX)
    } else {
        STEPS.iter().rev().copied().find(|s| *s < z - 0.005).unwrap_or(ZOOM_MIN)
    }
}

/// The sizes of the preview ready to pick (the size classes of Android, and full HD).
const PRESETS: [(&str, f32, f32); 4] = [("Compacta", 360.0, 800.0), ("Média", 700.0, 900.0), ("Expandida", 1280.0, 800.0), ("Full HD", 1920.0, 1080.0)];

/// A variant by its size: "até 599 de largura", "a partir de 600 de largura"…
fn variant_name(n: &Node) -> String {
    let mut parts = Vec::new();
    if let Some(v) = n.attr("min-width") {
        parts.push(tr!("a partir de {} de largura", v).to_string());
    }
    if let Some(v) = n.attr("max-width") {
        parts.push(tr!("até {} de largura", v).to_string());
    }
    if let Some(v) = n.attr("min-height") {
        parts.push(tr!("a partir de {} de altura", v).to_string());
    }
    if let Some(v) = n.attr("max-height") {
        parts.push(tr!("até {} de altura", v).to_string());
    }
    if parts.is_empty() { tr!("sempre").to_string() } else { parts.join(" e ") }
}

/// The palette: groups of (tag, name). `guia-v`/`guia-h` are guides with their orientation.
pub fn palette() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        (
            tr!("Disposição"),
            vec![
                ("constraints", tr!("Restrições")),
                ("column", tr!("Coluna")),
                ("row", tr!("Linha")),
                ("grid", tr!("Grade")),
                ("stack", tr!("Camadas")),
                ("panel", tr!("Painel")),
                ("scroll", tr!("Rolagem")),
                ("tabs", tr!("Abas")),
            ],
        ),
        (tr!("Ajudantes"), vec![("guide-v", tr!("Guia vertical")), ("guide-h", tr!("Guia horizontal")), ("barrier", tr!("Barreira")), ("flow", tr!("Fluxo"))]),
        (tr!("Texto"), vec![("title", tr!("Título")), ("label", tr!("Rótulo")), ("small", tr!("Texto pequeno")), ("paragraph", tr!("Parágrafo"))]),
        (
            tr!("Entrada"),
            vec![
                ("button", tr!("Botão")),
                ("field", tr!("Campo")),
                ("password", tr!("Senha")),
                ("search", tr!("Busca")),
                ("textarea", tr!("Texto longo")),
                ("checkbox", tr!("Caixa de marcar")),
                ("radio", tr!("Opções")),
                ("dropdown", tr!("Menu")),
                ("segmented", tr!("Segmentos")),
                ("segment", tr!("Segmento")),
                ("slider", tr!("Deslizante")),
                ("list", tr!("Lista")),
            ],
        ),
        (tr!("Outros"), vec![("output", tr!("Saída")), ("progress", tr!("Progresso")), ("image", tr!("Imagem")), ("icon", tr!("Ícone")), ("charmap", tr!("Mapa de caracteres")), ("glyph", tr!("Caractere")), ("keyboard", tr!("Teclado")), ("clock", tr!("Relógio")), ("separator", tr!("Separador")), ("spacer", tr!("Espaço"))]),
        // The menus of the app, in the bar of Glove (drawn above the window).
        (tr!("Menus"), vec![("menu", tr!("Menu da barra")), ("menu-item", tr!("Item de menu")), ("submenu", tr!("Submenu")), ("menu-separator", tr!("Separador de menu"))]),
    ]
}

/// A change of the Studio for its owner to apply (and keep in the undo). `coalesce`: changes
/// with the same key in a row are one step of undo (typing in a field, a drag).
pub struct StudioEdit {
    pub text: String,
    pub coalesce: Option<(usize, String)>,
}

/// Which panels the Studio draws (the split mode shows only the screen and the attributes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panels {
    pub left: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    /// A component of the palette being dragged.
    New(&'static str),
    /// A component pressed at a point: it starts to move after a few points.
    Press(usize, (f32, f32)),
    /// Moving in a container in flow (column, row…): it goes between the others.
    Move(usize),
    /// Moving in a `<restricoes>`: the rect at the press, and the margins and biases then.
    Free { node: usize, at: (f32, f32), r0: Rect, m0: [f32; 4] },
    /// The circle of a side being dragged to a target.
    Anchor { node: usize, slot: usize },
    /// A press on a circle that has a rule: a click takes the rule out, a drag moves it.
    AnchorPress { node: usize, slot: usize, at: (f32, f32) },
    /// A handle of the size: its direction in each axis (-1, 0, 1).
    Resize { node: usize, dir: (i8, i8), at: (f32, f32), r0: Rect, m0: [f32; 4] },
    /// The corner of the preview window (the zoom kept while it is dragged).
    Preview { at: (f32, f32), s0: (f32, f32), z: f32 },
    /// The view dragged with the middle button (or Space): the pointer and the offset then.
    Pan { at: (f32, f32), pan0: (f32, f32) },
    /// The right edge of the left panel: its width then.
    LeftEdge { at: f32, w0: f32 },
    /// The line between the palette and the tree: the height of the tree then.
    TreeSplit { at: f32, h0: f32 },
    /// A part of the menus pressed (where it starts in the text): past a few points it moves.
    MenuRow { node: usize, at: (f32, f32), moving: bool },
}

/// Where an anchor being dragged would go.
#[derive(Clone, Debug)]
struct Target {
    /// `pai` or the index of a sibling.
    who: Option<usize>,
    side: usize,
    /// The line to light.
    line: Rect,
}

pub struct Studio {
    src: String,
    form: Option<Form>,
    error: Option<FormError>,
    /// The component selected: where it starts in the text.
    sel: Option<usize>,
    drag: Option<Drag>,
    /// The fields of the attributes for the selection (attribute → text).
    fields: HashMap<String, String>,
    fields_for: Option<usize>,
    filter: String,
    palette_filter: String,
    /// The size of the preview window (None: the size in the file).
    preview: Option<(f32, f32)>,
    pub testing: bool,
    /// The height the screen used in the last frame (the window follows it without `altura`).
    content_h: f32,
    out: Option<StudioEdit>,
    insp_scroll: f32,
    insp_h: f32,
    left_scroll: f32,
    left_h: f32,
    /// A message for the owner to show ("Salvo." and the like come from it).
    pub notice: Option<String>,
    rtl: bool,
    tree_scroll: f32,
    /// The height of the box of the rules in the last frame.
    rules_h_last: f32,
    /// The other components selected with Shift+click (indices in the nodes): the selection is
    /// the first, the one the others align to.
    extra: Vec<usize>,
    /// The keyboard belongs to the designer (the last click was on it, not on a code editor
    /// beside it): the arrows move the selection, Ctrl+C/X/V/D copy, cut, paste and duplicate.
    keys_here: bool,
    /// Ctrl+V asked for the clipboard: where its components go when it comes.
    paste_to: Option<Drop>,
    /// A copy just put in a `<constraints>`: moved a little once it is drawn (not over the
    /// original).
    offset_new: bool,
    /// The zoom of the screen (1 = 100%); `None`: fit, the window whole in view (at most 100%).
    zoom: Option<f32>,
    /// The zoom of the last frame (what "fit" came to).
    zoom_last: f32,
    /// How far the view is moved, in points of the window, when the screen is larger than it.
    pan: (f32, f32),
    /// How far the open menus go past the window, right and down from its corner (points
    /// of the window, the last frame): the view scrolls to them too.
    menu_ext: (f32, f32),
    /// The rulers along the screen.
    pub rulers: bool,
    zoom_ask: Option<ZoomAsk>,
    /// The width of the left panel (dragged at its edge).
    pub left_w: f32,
    /// The height of the tree (dragged at the line over it); 0 = not set yet.
    tree_h: f32,
    /// The groups of the palette closed (by their name), and the tree closed whole.
    closed_groups: std::collections::HashSet<String>,
    tree_open: bool,
    /// The nodes of the tree closed (by their place: "0/2/1").
    closed_nodes: std::collections::HashSet<String>,
    /// The menus open above the preview (where each starts in the text), from the bar down;
    /// and the selection they were opened for (they follow it).
    menu_open: Vec<usize>,
    menu_seen: Option<Option<usize>>,
    /// The folder of the screen (for its `<style src>`) and the style files read, with their time.
    dir: Option<std::path::PathBuf>,
    style_seen: Vec<(std::path::PathBuf, Option<std::time::SystemTime>)>,
}

impl Default for Studio {
    fn default() -> Self {
        Studio::new()
    }
}

/// The marks of a bias hold the thumb (0, 25, 50, 75 and 100%): near one, the value is that
/// one, and it takes a little more to leave it. The middle is exact.
fn bias_detent(v: f32) -> f32 {
    let v = (v * 100.0).round() / 100.0;
    [0.0, 0.25, 0.5, 0.75, 1.0].into_iter().find(|m: &f32| (v - m).abs() <= 0.03).unwrap_or(v)
}

/// A spring from `a` to `b` (the zigzag of a rule), `w` points thick.
fn spring(ui: &mut Ui, a: (f32, f32), b: (f32, f32), horizontal: bool, col: crate::paint::Color, w: f32) {
    let len = if horizontal { (b.0 - a.0).abs() } else { (b.1 - a.1).abs() };
    if len < 2.0 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    let steps = (len / 6.0).floor().max(1.0) as i32;
    for k in 1..=steps {
        let f = k as f32 / steps as f32;
        let off = if k == steps { 0.0 } else if k % 2 == 0 { 3.0 } else { -3.0 };
        let (x, y) = if horizontal { (a.0 + (b.0 - a.0) * f, a.1 + off) } else { (a.0 + off, a.1 + (b.1 - a.1) * f) };
        pb.line_to(x, y);
    }
    ui.c.stroke(pb.finish(), &solid(col), w);
}

/// The edge under a header that stays over a list: a line, and while the list runs under
/// it (scrolled), a soft shadow going down, so what is there is behind and not cut.
fn header_edge(ui: &mut Ui, x: f32, y: f32, w: f32, line: crate::paint::Color, scrolled: bool) {
    if scrolled {
        for (k, a) in [34u8, 24, 15, 8, 3].iter().enumerate() {
            ui.c.fill_rect(x, y + 1.0 + k as f32, w, 1.0, &solid(rgba(0, 0, 0, *a)));
        }
    }
    ui.c.fill_rect(x, y, w, 1.0, &solid(line));
}

/// A color with another alpha.
fn fade(c: crate::paint::Color, a: u8) -> crate::paint::Color {
    let u = c.to_color_u8();
    rgba(u.red(), u.green(), u.blue(), a)
}

fn preset_name(k: usize) -> &'static str {
    match k {
        0 => tr!("Compacta"),
        1 => tr!("Média"),
        2 => tr!("Expandida"),
        _ => tr!("Full HD"),
    }
}

fn seg(x0: f32, y0: f32, x1: f32, y1: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    pb.finish()
}

fn num(n: &Node, k: &str) -> Option<f32> {
    n.attr(k).and_then(|v| v.trim().parse().ok())
}

/// The margin of a side as the engine reads it (`margem-topo`, else `margem-v`, else `margem`).
fn margin_of(n: &Node, slot: usize) -> f32 {
    let alias = match slot {
        0 => Some("margin-left"),
        2 => Some("margin-right"),
        _ => None,
    };
    num(n, &format!("margin-{}", SIDE[slot]))
        .or_else(|| alias.and_then(|a| num(n, a)))
        .or_else(|| num(n, if slot % 2 == 0 { "margin-h" } else { "margin-v" }))
        .or_else(|| num(n, "margin"))
        .unwrap_or(0.0)
}

fn padding_of(n: &Node) -> [f32; 4] {
    let mut p = if n.tag == "screen" { [20.0; 4] } else { [0.0; 4] };
    let mut read = |base: &str| {
        if let Some(v) = num(n, base) {
            p = [v; 4];
        }
        if let Some(v) = num(n, &format!("{base}-h")) {
            p[0] = v;
            p[2] = v;
        }
        if let Some(v) = num(n, &format!("{base}-v")) {
            p[1] = v;
            p[3] = v;
        }
        for (k, s) in SIDE.iter().enumerate() {
            if let Some(v) = num(n, &format!("{base}-{s}")) {
                p[k] = v;
            }
        }
    };
    read("padding");
    p
}

/// The attribute of the anchor of a side, if any (`inicio`, or its alias `esquerda`).
fn anchor_attr(n: &Node, slot: usize) -> Option<&'static str> {
    let names: &[&'static str] = match slot {
        0 => &["start", "left"],
        1 => &["top"],
        2 => &["end", "right"],
        _ => &["bottom"],
    };
    names.iter().copied().find(|k| n.attr(k).is_some())
}

/// The anchor of a side: the target (`pai` or an id) and the side of the target.
fn anchor_of(n: &Node, slot: usize) -> Option<(String, usize)> {
    let v = n.attr(anchor_attr(n, slot)?)?.trim();
    let (who, side) = match v.split_once('.') {
        Some((w, s)) => (w.trim(), Some(s.trim())),
        None => (v, None),
    };
    let side = match side {
        None => slot,
        Some("start" | "left") => 0,
        Some("top") => 1,
        Some("end" | "right") => 2,
        Some("bottom") => 3,
        Some(_) => return None,
    };
    Some((who.to_string(), side))
}

impl Studio {
    pub fn new() -> Self {
        Studio {
            src: String::new(),
            form: None,
            error: None,
            sel: None,
            drag: None,
            fields: HashMap::new(),
            fields_for: None,
            filter: String::new(),
            palette_filter: String::new(),
            preview: None,
            zoom: None,
            zoom_last: 1.0,
            pan: (0.0, 0.0),
            menu_ext: (0.0, 0.0),
            rulers: true,
            zoom_ask: None,
            left_w: 210.0,
            tree_h: 0.0,
            closed_groups: Default::default(),
            tree_open: true,
            closed_nodes: Default::default(),
            testing: false,
            content_h: 0.0,
            out: None,
            insp_scroll: 0.0,
            insp_h: 0.0,
            left_scroll: 0.0,
            left_h: 0.0,
            notice: None,
            rtl: false,
            tree_scroll: 0.0,
            rules_h_last: 150.0,
            extra: Vec::new(),
            keys_here: false,
            paste_to: None,
            offset_new: false,
            menu_open: Vec::new(),
            menu_seen: None,
            dir: None,
            style_seen: Vec::new(),
        }
    }

    /// The folder of the screen: its `<style src>` are read from there. None: a screen not
    /// saved yet (its style files are looked for from the current folder).
    pub fn set_dir(&mut self, dir: Option<&std::path::Path>) {
        let dir = dir.map(std::path::Path::to_path_buf);
        if dir != self.dir {
            self.dir = dir;
            self.reparse();
        }
    }

    /// A style file of the screen changed (in the editor or outside): the screen is read again.
    fn styles_changed(&self) -> bool {
        self.style_seen.iter().any(|(p, t)| std::fs::metadata(p).and_then(|m| m.modified()).ok() != *t)
    }

    /// The text changed (an undo, the code editor, the disk): it is read again.
    pub fn sync(&mut self, src: &str) {
        if src == self.src && self.styles_changed() {
            self.reparse();
        }
        if src != self.src || (self.form.is_none() && self.error.is_none()) {
            self.src = src.to_string();
            self.reparse();
            if self.sel_index().is_none() {
                self.sel = None;
            }
        }
    }

    fn reparse(&mut self) {
        let parsed = Form::parse_in(&self.src, self.dir.as_deref());
        self.style_seen = match &parsed {
            Ok(f) => f.style_files().iter().map(|p| (p.clone(), std::fs::metadata(p).and_then(|m| m.modified()).ok())).collect(),
            // A wrong style file: watched too, so fixing it brings the screen back.
            Err(_) => self.style_seen.clone(),
        };
        match parsed {
            Ok(mut f) => {
                f.set_design(!self.testing);
                f.set_rtl(self.rtl);
                self.form = Some(f);
                self.error = None;
            }
            Err(e) => {
                self.form = None;
                self.error = Some(e);
            }
        }
        self.fields_for = None;
    }

    pub fn set_testing(&mut self, on: bool) {
        if on != self.testing {
            self.testing = on;
            self.drag = None;
            self.reparse();
        }
    }

    pub fn error(&self) -> Option<&FormError> {
        self.error.as_ref()
    }

    pub fn form(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    fn sel_index(&self) -> Option<usize> {
        let f = self.form.as_ref()?;
        let s = self.sel?;
        f.nodes().iter().position(|n| n.start == s)
    }

    pub fn has_selection(&self) -> bool {
        self.sel_index().is_some_and(|i| i != 0)
    }

    pub fn deselect(&mut self) {
        self.sel = None;
        self.extra.clear();
        self.drag = None;
    }

    /// A new text: the Studio reads it at once (the next frame already shows it) and gives it to
    /// the owner. `keep`: the node (by index) to stay selected, when the edit only changed
    /// attributes; `start`: where the selected node starts in the new text.
    fn emit(&mut self, text: String, coalesce: Option<(usize, String)>, keep: Option<usize>, start: Option<usize>) {
        if text == self.src {
            return;
        }
        self.src = text.clone();
        self.reparse();
        if let Some(i) = keep {
            self.sel = self.form.as_ref().and_then(|f| f.nodes().get(i)).map(|n| n.start);
        } else if start.is_some() {
            self.sel = start;
        }
        if self.sel_index().is_none() {
            self.sel = None;
        }
        // A change of the structure (a tag in or out) moves the indices: the others go.
        if keep.is_none() {
            self.extra.clear();
        }
        let len = self.form.as_ref().map_or(0, |f| f.nodes().len());
        self.extra.retain(|&k| k < len);
        self.fields_for = None;
        self.out = Some(StudioEdit { text, coalesce });
    }

    fn set_attrs(&mut self, changes: Vec<(usize, &str, String)>, coalesce: Option<(usize, String)>) {
        let Some(f) = &self.form else { return };
        if changes.is_empty() {
            return;
        }
        let keep = self.sel_index();
        let t = edit::set_many(&self.src, f, &changes);
        self.emit(t, coalesce, keep, None);
    }

    /// Where the selection's new component goes: inside it when it is a container, after it
    /// otherwise, at the end of the screen without a selection.
    fn drop_for_click(&self, tag: &str) -> Drop {
        let (Some(f), Some(mut i)) = (self.form.as_ref(), self.sel_index()) else {
            let n = self.form.as_ref().map_or(0, |f| f.nodes()[0].children.len());
            return Drop { parent: 0, index: n };
        };
        let nodes = f.nodes();
        // A <segment> goes only into a <segmented>: after the one chosen, or at its end.
        if tag == "segment" {
            return match nodes[i].tag.as_str() {
                "segmented" => Drop { parent: i, index: nodes[i].children.len() },
                "segment" => {
                    let p = nodes[i].parent.unwrap_or(0);
                    Drop { parent: p, index: nodes[p].children.iter().position(|c| *c == i).map_or(0, |k| k + 1) }
                }
                _ => Drop { parent: usize::MAX, index: 0 },
            };
        }
        // Anything else, with a segment chosen: after its <segmented>.
        if nodes[i].tag == "segment" {
            i = nodes[i].parent.unwrap_or(0);
        }
        let n = &nodes[i];
        if is_container(&n.tag) && n.tag != "segmented" {
            return Drop { parent: i, index: n.children.len() };
        }
        let p = n.parent.unwrap_or(0);
        let pos = f.nodes()[p].children.iter().position(|c| *c == i).map_or(0, |k| k + 1);
        Drop { parent: p, index: pos }
    }

    /// Puts a new component; in a `<restricoes>`, at the point `at` (with its rules to the
    /// parent, as the autoconnect of Android Studio).
    fn insert(&mut self, tag: &str, drop: Drop, at: Option<(f32, f32)>) {
        if palette_menu_tag(tag) {
            return self.menu_add(tag, None);
        }
        let Some(f) = &self.form else { return };
        let e = edit::insert(&self.src, f, drop, &edit::snippet(tag));
        let parent_is_constraint = f.nodes()[drop.parent].tag == "constraints";
        let content = self.content_rect(drop.parent);
        let mut text = e.text;
        let mut start = e.start;
        if parent_is_constraint && !matches!(tag, "guide-v" | "guide-h" | "barrier" | "flow") {
            if let (Ok(nf), Some(c)) = (Form::parse_in(&text, self.dir.as_deref()), content) {
                if let Some(i) = nf.nodes().iter().position(|n| n.start == start) {
                    let (x, y) = at.unwrap_or((c.x + 16.0, c.y + 16.0));
                    let mx = (x - c.x).max(0.0).round();
                    let my = (y - c.y).max(0.0).round();
                    let ch = vec![(i, "top", "parent.top".to_string()), (i, "start", "parent.start".to_string()), (i, "margin-top", my.to_string()), (i, "margin-start", mx.to_string())];
                    text = edit::set_many(&text, &nf, &ch);
                    start = nf.nodes()[i].start;
                }
            }
        }
        self.emit(text, None, None, Some(start));
    }

    pub fn delete_sel(&mut self) {
        let Some(f) = self.form.as_ref() else { return };
        // All of the selection, from the end of the text (the places before stay valid).
        let mut starts: Vec<usize> = self.group().iter().map(|&k| f.nodes()[k].start).collect();
        starts.sort_unstable_by(|a, b| b.cmp(a));
        let mut text = self.src.clone();
        for st in starts {
            let Ok(f) = Form::parse_in(&text, self.dir.as_deref()) else { break };
            let Some(k) = f.nodes().iter().position(|n| n.start == st) else { continue };
            if let Some(t) = edit::remove(&text, &f, k) {
                text = t;
            }
        }
        if text != self.src {
            self.emit(text, None, None, None);
            self.sel = None;
            self.extra.clear();
        }
    }

    /// The text of the selection (its tags as they are in the file), one after the other.
    fn selection_text(&self) -> String {
        let Some(f) = self.form.as_ref() else { return String::new() };
        let mut g = self.group();
        g.sort_by_key(|&k| f.nodes()[k].start);
        // A node inside another selected one goes with it.
        let all = g.clone();
        g.retain(|&k| !all.iter().any(|&o| o != k && edit::within(f, k, o)));
        g.iter().map(|&k| self.src[f.nodes()[k].start..f.nodes()[k].end].to_string()).collect::<Vec<_>>().join("\n")
    }

    /// Puts components (the text of tags) at `drop`. The ids already in the screen are taken
    /// out of the copy (they must be unique); the rules that pointed to them stay.
    fn paste_at(&mut self, text: &str, drop: Drop) {
        let Some(f) = self.form.as_ref() else { return };
        // Only tags of the format.
        // Components, or parts of the menus (items in a menu, or menus of the bar).
        let probe = [format!("<screen>{text}</screen>"), format!("<screen><menubar><menu title=\"m\">{text}</menu></menubar></screen>"), format!("<screen><menubar>{text}</menubar></screen>")].into_iter().find_map(|w| Form::parse(&w).ok());
        let Some(probe) = probe else {
            self.notice = Some(tr!("A área de transferência não tem componentes de uma tela.").to_string());
            return;
        };
        let taken: Vec<String> = f.nodes().iter().filter_map(|n| n.attr("id").map(str::to_string)).collect();
        let mut snippet = text.trim().to_string();
        for n in probe.nodes() {
            if let Some(id) = n.attr("id").filter(|id| taken.iter().any(|t| t == id)) {
                snippet = snippet.replacen(&format!(" id=\"{id}\""), "", 1);
            }
        }
        let in_c = f.nodes()[drop.parent].tag == "constraints";
        let e = edit::insert(&self.src, f, drop, &snippet);
        // Not every part goes everywhere (an item outside a menu, a button in a menu).
        if let Err(err) = Form::parse_in(&e.text, self.dir.as_deref()) {
            self.notice = Some(tr!("Não cabe aqui: {}", err.msg).to_string());
            return;
        }
        self.emit(e.text, None, None, Some(e.start));
        self.offset_new = in_c;
    }

    /// The keys of the designer (when the keyboard is its own).
    fn keys(&mut self, ui: &mut Ui) {
        if let (Some(d), Some(t)) = (self.paste_to, ui.take_paste()) {
            self.paste_to = None;
            self.paste_at(&t, d);
        }
        if self.offset_new && self.sel_index().and_then(|i| self.rect(i)).is_some() {
            self.offset_new = false;
            self.nudge(16.0, 16.0);
        }
        if !self.keys_here || self.testing || ui.has_focus() {
            return;
        }
        for k in ui.keys().to_vec() {
            if self.menu_key(&k.combo) {
                continue;
            }
            let step = if k.combo.starts_with("Shift+") { 8.0 } else { 1.0 };
            let dir = match k.combo.trim_start_matches("Shift+") {
                "Left" => Some((-step, 0.0)),
                "Right" => Some((step, 0.0)),
                "Up" => Some((0.0, -step)),
                "Down" => Some((0.0, step)),
                _ => None,
            };
            if let Some((dx, dy)) = dir {
                self.nudge(dx, dy);
                continue;
            }
            match k.combo.as_str() {
                "Ctrl+equal" | "Ctrl+plus" | "Ctrl+Shift+plus" | "Ctrl+Shift+equal" | "Ctrl+KP_Add" => self.zoom_ask = Some(ZoomAsk::In),
                "Ctrl+minus" | "Ctrl+KP_Subtract" => self.zoom_ask = Some(ZoomAsk::Out),
                "Ctrl+0" | "Ctrl+KP_0" => self.zoom_ask = Some(ZoomAsk::Fit),
                "Ctrl+C" | "Ctrl+X" => {
                    let t = self.selection_text();
                    if !t.is_empty() {
                        ui.copy(&t);
                        if k.combo == "Ctrl+X" {
                            self.delete_sel();
                        }
                    }
                }
                "Ctrl+V" => {
                    self.paste_to = Some(self.drop_for_click(""));
                    ui.request_paste();
                }
                "Ctrl+D" => self.duplicate_sel(),
                _ => {}
            }
        }
    }

    /// A copy of the selection right after it.
    fn duplicate_sel(&mut self) {
        let t = self.selection_text();
        let Some(f) = self.form.as_ref() else { return };
        let Some(i) = self.sel_index().filter(|&i| i != 0) else { return };
        let p = f.nodes()[i].parent.unwrap_or(0);
        // After the last of the selection.
        let last = self.group().into_iter().max_by_key(|&k| f.nodes()[k].start).unwrap_or(i);
        let pos = f.nodes()[p].children.iter().position(|c| *c == last).map_or(0, |k| k + 1);
        if !t.is_empty() {
            self.paste_at(&t, Drop { parent: p, index: pos });
        }
    }

    /// The zoom from a menu of the owner: `in`, `out`, `actual` (100%) or `fit`.
    pub fn zoom(&mut self, what: &str) {
        self.zoom_ask = match what {
            "in" => Some(ZoomAsk::In),
            "out" => Some(ZoomAsk::Out),
            "actual" => Some(ZoomAsk::Actual),
            "fit" => Some(ZoomAsk::Fit),
            _ => None,
        };
    }

    /// The arrows: moves the selection in its `<constraints>` (its margins or biases follow).
    fn nudge(&mut self, dx: f32, dy: f32) {
        let Some(f) = self.form.as_ref() else { return };
        let mut ch = Vec::new();
        for i in self.group() {
            if self.constraint_parent(i).is_none() {
                continue;
            }
            let Some(r) = self.rect(i) else { continue };
            let m0 = [0, 1, 2, 3].map(|s| margin_of(&f.nodes()[i], s));
            if dx != 0.0 {
                self.place(i, 0, r.x + dx, r.w, m0, &mut ch);
            }
            if dy != 0.0 {
                self.place(i, 1, r.y + dy, r.h, m0, &mut ch);
            }
        }
        let key = self.sel_index().map(|i| (i, "nudge".to_string()));
        self.set_attrs(ch, key);
    }

    /// The rect of a node in the last frame.
    fn rect(&self, i: usize) -> Option<Rect> {
        self.form.as_ref()?.rects().iter().find(|(k, _)| *k == i).map(|(_, r)| *r)
    }

    /// The area of a container without its padding (where the rules to `pai` go).
    fn content_rect(&self, i: usize) -> Option<Rect> {
        let r = self.rect(i)?;
        let p = padding_of(&self.form.as_ref()?.nodes()[i]);
        Some(Rect::new(r.x + p[0], r.y + p[1], (r.w - p[0] - p[2]).max(0.0), (r.h - p[1] - p[3]).max(0.0)))
    }

    fn sibling(&self, parent: usize, id: &str) -> Option<usize> {
        let f = self.form.as_ref()?;
        f.nodes()[parent].children.iter().copied().find(|&c| f.nodes()[c].attr("id") == Some(id))
    }

    /// The position of a side of the target of an anchor.
    fn edge_of(&self, parent: usize, who: Option<usize>, side: usize) -> Option<f32> {
        let r = match who {
            None => self.content_rect(parent)?,
            Some(j) => self.rect(j)?,
        };
        Some(match side {
            0 => r.x,
            1 => r.y,
            2 => r.x + r.w,
            _ => r.y + r.h,
        })
    }

    fn who(&self, parent: usize, name: &str) -> Option<Option<usize>> {
        if name == "parent" { Some(None) } else { self.sibling(parent, name).map(Some) }
    }

    /// The id of a node, made (and put in the text) when it has none.
    fn id_for(&self, j: usize, changes: &mut Vec<(usize, &'static str, String)>) -> String {
        let f = self.form.as_ref().unwrap();
        if let Some(id) = f.nodes()[j].attr("id") {
            return id.to_string();
        }
        if let Some((_, _, v)) = changes.iter().find(|(k, a, _)| *k == j && *a == "id") {
            return v.clone();
        }
        let tag = &f.nodes()[j].tag;
        let taken = |s: &str| f.nodes().iter().any(|n| n.attr("id") == Some(s)) || changes.iter().any(|(_, a, v)| *a == "id" && v == s);
        let mut n = 1;
        let id = loop {
            let c = format!("{tag}{n}");
            if !taken(&c) {
                break c;
            }
            n += 1;
        };
        changes.push((j, "id", id.clone()));
        id
    }

    /// The changes that make the rule of the side `slot` of `i` go to `t`, keeping `i` where it is.
    fn link(&self, i: usize, slot: usize, t: &Target) -> Vec<(usize, &'static str, String)> {
        let f = self.form.as_ref().unwrap();
        let n = &f.nodes()[i];
        let parent = n.parent.unwrap_or(0);
        let Some(r) = self.rect(i) else { return Vec::new() };
        let Some(edge) = self.edge_of(parent, t.who, t.side) else { return Vec::new() };
        let mut ch: Vec<(usize, &'static str, String)> = Vec::new();
        let who = match t.who {
            None => "parent".to_string(),
            Some(j) => self.id_for(j, &mut ch),
        };
        let a = slot % 2;
        // An alias of the side (`esquerda`) goes out, so the new rule is the one that counts.
        if let Some(old) = anchor_attr(n, slot) {
            if old != SIDE[slot] {
                ch.push((i, old, String::new()));
            }
        }
        ch.push((i, SIDE[slot], format!("{who}.{}", SIDE[t.side])));
        let (start, len) = if a == 0 { (r.x, r.w) } else { (r.y, r.h) };
        let opposite = (slot + 2) % 4;
        let margin_key = |s: usize| -> &'static str { ["margin-start", "margin-top", "margin-end", "margin-bottom"][s] };
        match anchor_of(n, opposite).and_then(|(w, s)| Some((self.who(parent, &w)?, s))) {
            Some((ow, os)) => {
                // Held between two: the margin of the new side is 0, the bias keeps the place.
                let oedge = self.edge_of(parent, ow, os).unwrap_or(edge);
                let (lo, hi) = if slot < 2 { (edge, oedge - margin_of(n, opposite)) } else { (oedge + margin_of(n, opposite), edge) };
                let free = hi - lo - len;
                ch.push((i, margin_key(slot), String::new()));
                if free > 0.5 {
                    let b = ((start - lo) / free).clamp(0.0, 1.0);
                    ch.push((i, if a == 0 { "bias-h" } else { "bias-v" }, format!("{:.2}", b).trim_end_matches('0').trim_end_matches('.').to_string()));
                }
            }
            None => {
                let d = if slot < 2 { start - edge } else { edge - (start + len) };
                let d = d.max(0.0).round();
                ch.push((i, margin_key(slot), if d == 0.0 { String::new() } else { d.to_string() }));
            }
        }
        ch
    }

    /// The changes that take the rule of a side out.
    fn unlink(&self, i: usize, slot: usize) -> Vec<(usize, &'static str, String)> {
        let n = &self.form.as_ref().unwrap().nodes()[i];
        let mut ch = Vec::new();
        if let Some(k) = anchor_attr(n, slot) {
            ch.push((i, k, String::new()));
        }
        ch.push((i, ["margin-start", "margin-top", "margin-end", "margin-bottom"][slot], String::new()));
        ch.push((i, if slot % 2 == 0 { "bias-h" } else { "bias-v" }, String::new()));
        ch
    }

    /// The changes that put `i` at `pos` in the axis `a` (a drag): the margin of its rule, its
    /// bias between two, or a new rule to the parent when it has none.
    fn place(&self, i: usize, a: usize, pos: f32, size: f32, m0: [f32; 4], ch: &mut Vec<(usize, &'static str, String)>) {
        let f = self.form.as_ref().unwrap();
        let n = &f.nodes()[i];
        let parent = n.parent.unwrap_or(0);
        let s = anchor_of(n, a).and_then(|(w, sd)| Some((self.who(parent, &w)?, sd)));
        let e = anchor_of(n, a + 2).and_then(|(w, sd)| Some((self.who(parent, &w)?, sd)));
        let mk = |s: usize| -> &'static str { ["margin-start", "margin-top", "margin-end", "margin-bottom"][s] };
        let fmt = |v: f32| v.round().to_string();
        match (s, e) {
            (Some((sw, ss)), Some((ew, es))) => {
                let lo = self.edge_of(parent, sw, ss).unwrap_or(0.0) + m0[a];
                let hi = self.edge_of(parent, ew, es).unwrap_or(0.0) - m0[a + 2];
                let free = hi - lo - size;
                if free > 0.5 {
                    // The marks hold here too: dragged near the middle, it is the middle.
                    let b = bias_detent(((pos - lo) / free).clamp(0.0, 1.0));
                    ch.push((i, if a == 0 { "bias-h" } else { "bias-v" }, format!("{:.2}", b)));
                }
            }
            (Some((sw, ss)), None) => {
                let edge = self.edge_of(parent, sw, ss).unwrap_or(0.0);
                ch.push((i, mk(a), fmt(pos - edge)));
            }
            (None, Some((ew, es))) => {
                let edge = self.edge_of(parent, ew, es).unwrap_or(0.0);
                ch.push((i, mk(a + 2), fmt(edge - pos - size)));
            }
            (None, None) => {
                if let Some(c) = self.content_rect(parent) {
                    let edge = if a == 0 { c.x } else { c.y };
                    ch.push((i, SIDE[a], format!("parent.{}", SIDE[a])));
                    ch.push((i, mk(a), fmt((pos - edge).max(0.0))));
                }
            }
        }
    }

    // ---- Organize (the menu of Android Studio's layout editor) ----

    /// The selection: the first one, then the others of Shift+click.
    fn group(&self) -> Vec<usize> {
        let Some(i) = self.sel_index().filter(|&i| i != 0) else { return Vec::new() };
        let mut g = vec![i];
        g.extend(self.extra.iter().copied().filter(|&k| k != i));
        g
    }

    /// The Organize menu for the selection now (the owner can put it in its menu bar too).
    pub fn organize_items(&self) -> Vec<crate::menu::MenuItem> {
        use crate::menu::MenuItem as M;
        let g = self.group();
        let in_c = !g.is_empty() && g.iter().all(|&k| self.constraint_parent(k).is_some());
        let any = !g.is_empty();
        let many = g.len() > 1;
        let one = |id: &str, label: &str, on: bool| M::new(&format!("studio.{id}"), label, "").enabled(on);
        vec![
            M::submenu(
                tr!("Ancorar no pai"),
                vec![
                    one("anchor.0", tr!("À esquerda (início)"), in_c),
                    one("anchor.2", tr!("À direita (fim)"), in_c),
                    one("anchor.1", tr!("Em cima"), in_c),
                    one("anchor.3", tr!("Embaixo"), in_c),
                    M::Separator,
                    one("anchor.all", tr!("Nos quatro lados"), in_c),
                ],
            )
            .enabled(in_c),
            M::submenu(
                tr!("Centralizar"),
                vec![one("center.h", tr!("Na horizontal"), in_c), one("center.v", tr!("Na vertical"), in_c), one("center.both", tr!("Nas duas direções"), in_c)],
            )
            .enabled(in_c),
            M::submenu(
                tr!("Esticar"),
                vec![
                    one("expand.h", tr!("Na horizontal (entre as âncoras)"), in_c),
                    one("expand.v", tr!("Na vertical (entre as âncoras)"), in_c),
                    M::Separator,
                    // The way back: the size of the content again (the anchors stay).
                    one("shrink.h", tr!("Largura do conteúdo (desfaz o esticar)"), any),
                    one("shrink.v", tr!("Altura do conteúdo (desfaz o esticar)"), any),
                ],
            )
            .enabled(in_c),
            M::submenu(
                tr!("Alinhar ao primeiro"),
                vec![
                    one("align.0", tr!("Bordas da esquerda"), in_c && many),
                    one("align.2", tr!("Bordas da direita"), in_c && many),
                    one("align.1", tr!("Bordas de cima"), in_c && many),
                    one("align.3", tr!("Bordas de baixo"), in_c && many),
                    M::Separator,
                    one("align.center-h", tr!("Centros na horizontal"), in_c && many),
                    one("align.center-v", tr!("Centros na vertical"), in_c && many),
                    one("align.baseline", tr!("Linhas de base do texto"), in_c && many),
                ],
            )
            .enabled(in_c && many),
            M::submenu(
                tr!("Cadeia"),
                vec![
                    one("chain.h.spread", tr!("Horizontal, espalhada"), in_c && many),
                    one("chain.h.spread-inside", tr!("Horizontal, nas pontas"), in_c && many),
                    one("chain.h.packed", tr!("Horizontal, agrupada"), in_c && many),
                    M::Separator,
                    one("chain.v.spread", tr!("Vertical, espalhada"), in_c && many),
                    one("chain.v.spread-inside", tr!("Vertical, nas pontas"), in_c && many),
                    one("chain.v.packed", tr!("Vertical, agrupada"), in_c && many),
                ],
            )
            .enabled(in_c && many),
            M::Separator,
            M::submenu(
                tr!("Envolver em"),
                vec![
                    one("wrap.column", tr!("Coluna (um embaixo do outro)"), !g.is_empty()),
                    one("wrap.row", tr!("Linha (um ao lado do outro)"), !g.is_empty()),
                    one("wrap.stack", tr!("Camadas (um sobre o outro)"), !g.is_empty()),
                    one("wrap.constraints", tr!("Restrições"), !g.is_empty()),
                ],
            )
            .enabled(!g.is_empty()),
            M::submenu(
                tr!("Telas estreitas (até 599)"),
                vec![
                    one("narrow.hide", tr!("Esconder a seleção nelas"), !g.is_empty()),
                    one("narrow.stretch", tr!("Esticar a seleção nelas (de uma borda à outra)"), in_c),
                    one("narrow.below", tr!("Pôr a seleção embaixo do primeiro nelas"), in_c && many),
                ],
            )
            .enabled(!g.is_empty()),
            one("unpad", tr!("Tirar o recuo do contêiner (as regras vão até a borda)"), self.padded_container().is_some()),
            M::Separator,
            one("clear", tr!("Limpar as regras da seleção"), in_c),
            one("clear.all", tr!("Limpar todas as regras"), self.form.as_ref().is_some_and(|f| f.nodes().iter().any(|n| n.tag == "constraints"))),
            one("infer", tr!("Inferir regras"), true),
        ]
    }

    /// The anchors, margins and biases of a side (to clear it).
    fn clear_side(i: usize, slot: usize, ch: &mut Vec<(usize, &'static str, String)>) {
        let names: &[&'static str] = match slot {
            0 => &["start", "left", "margin-start", "margin-left", "gone-margin-start"],
            1 => &["top", "baseline", "margin-top", "gone-margin-top"],
            2 => &["end", "right", "margin-end", "margin-right", "gone-margin-end"],
            _ => &["bottom", "margin-bottom", "gone-margin-bottom"],
        };
        for k in names {
            ch.push((i, k, String::new()));
        }
        ch.push((i, if slot % 2 == 0 { "bias-h" } else { "bias-v" }, String::new()));
    }

    /// Does what the Organize menu picked (`anchor.0`, `center.h`, `chain.h.packed`…).
    pub fn organize(&mut self, action: &str) {
        let Some(f) = self.form.as_ref() else { return };
        let nodes = f.nodes().to_vec();
        let g = self.group();
        let mut ch: Vec<(usize, &'static str, String)> = Vec::new();
        let parent_side = |slot: usize| format!("parent.{}", SIDE[slot]);
        let (kind, arg) = action.split_once('.').unwrap_or((action, ""));
        match kind {
            "anchor" => {
                let slots: Vec<usize> = if arg == "all" { vec![0, 1, 2, 3] } else { arg.parse().ok().into_iter().collect() };
                for &i in &g {
                    for &slot in &slots {
                        let t = Target { who: None, side: slot, line: Rect::default() };
                        let mut c = self.link(i, slot, &t);
                        if c.is_empty() {
                            // Not drawn yet (no place to keep): only the rule.
                            c.push((i, SIDE[slot], parent_side(slot)));
                        }
                        ch.extend(c);
                    }
                }
            }
            "center" | "expand" => {
                let axes: &[usize] = match arg {
                    "h" => &[0],
                    "v" => &[1],
                    _ => &[0, 1],
                };
                let nodes = self.form.as_ref().map(|f| f.nodes().to_vec()).unwrap_or_default();
                for &i in &g {
                    for &a in axes {
                        // Between the anchors it has, with their margins (the space it keeps
                        // from each side stays); a side without one goes to the edge of the
                        // parent.
                        for slot in [a, a + 2] {
                            if anchor_of(&nodes[i], slot).is_none() {
                                ch.push((i, SIDE[slot], parent_side(slot)));
                            }
                        }
                        if kind == "expand" {
                            ch.push((i, if a == 0 { "width" } else { "height" }, "match".into()));
                        } else {
                            // Centered: the bias back to the middle (its default).
                            ch.push((i, if a == 0 { "bias-h" } else { "bias-v" }, String::new()));
                        }
                    }
                }
            }
            "shrink" => {
                for &i in &g {
                    ch.push((i, if arg == "v" { "height" } else { "width" }, "wrap".into()));
                }
            }
            "align" if g.len() > 1 => {
                let first = g[0];
                let id = self.id_for(first, &mut ch);
                for &k in &g[1..] {
                    match arg {
                        "center-h" | "center-v" => {
                            let a = if arg == "center-h" { 0 } else { 1 };
                            Self::clear_side(k, a, &mut ch);
                            Self::clear_side(k, a + 2, &mut ch);
                            ch.push((k, SIDE[a], format!("{id}.{}", SIDE[a])));
                            ch.push((k, SIDE[a + 2], format!("{id}.{}", SIDE[a + 2])));
                        }
                        "baseline" => {
                            Self::clear_side(k, 1, &mut ch);
                            Self::clear_side(k, 3, &mut ch);
                            ch.push((k, "baseline", id.clone()));
                        }
                        _ => {
                            let Ok(slot) = arg.parse::<usize>() else { return };
                            Self::clear_side(k, slot, &mut ch);
                            Self::clear_side(k, (slot + 2) % 4, &mut ch);
                            ch.push((k, SIDE[slot], format!("{id}.{}", SIDE[slot])));
                        }
                    }
                }
            }
            "chain" if g.len() > 1 => {
                let (axis, style) = arg.split_once('.').unwrap_or((arg, "spread"));
                let a = if axis == "v" { 1 } else { 0 };
                // In the order they are on the screen.
                let mut order = g.clone();
                order.sort_by(|&x, &y| {
                    let px = self.rect(x).map_or(0.0, |r| if a == 0 { r.x } else { r.y });
                    let py = self.rect(y).map_or(0.0, |r| if a == 0 { r.x } else { r.y });
                    px.total_cmp(&py)
                });
                let ids: Vec<String> = order.iter().map(|&k| self.id_for(k, &mut ch)).collect();
                for (n, &k) in order.iter().enumerate() {
                    Self::clear_side(k, a, &mut ch);
                    Self::clear_side(k, a + 2, &mut ch);
                    ch.push((k, if a == 0 { "chain-h" } else { "chain-v" }, String::new()));
                    let start = if n == 0 { parent_side(a) } else { format!("{}.{}", ids[n - 1], SIDE[a + 2]) };
                    let end = if n + 1 == order.len() { parent_side(a + 2) } else { format!("{}.{}", ids[n + 1], SIDE[a]) };
                    ch.push((k, SIDE[a], start));
                    ch.push((k, SIDE[a + 2], end));
                }
                ch.push((order[0], if a == 0 { "chain-h" } else { "chain-v" }, style.to_string()));
            }
            "clear" => {
                let all: Vec<usize> = if arg == "all" { (0..nodes.len()).filter(|&k| self.constraint_parent(k).is_some()).collect() } else { g.clone() };
                for k in all {
                    for slot in 0..4 {
                        Self::clear_side(k, slot, &mut ch);
                    }
                    for a in ["chain-h", "chain-v", "circle", "radius", "angle"] {
                        ch.push((k, a, String::new()));
                    }
                    for (a, key) in [(0, "width"), (1, "height")] {
                        if nodes[k].attr(key) == Some("match") {
                            let r = self.rect(k).unwrap_or_default();
                            ch.push((k, key, (if a == 0 { r.w } else { r.h }).round().to_string()));
                        }
                    }
                }
            }
            "wrap" => return self.wrap(arg, &g),
            "narrow" => return self.narrow(arg, &g),
            "unpad" => {
                // The padding goes into the margins of the children held to the parent: nothing
                // moves, and `parent.start` becomes the edge of the container.
                let Some(k) = self.padded_container() else { return };
                let pad = padding_of(&nodes[k]);
                for key in ["padding", "padding-h", "padding-v", "padding-top", "padding-bottom", "padding-start", "padding-end", "padding-left", "padding-right"] {
                    ch.push((k, key, String::new()));
                }
                let mk = ["margin-start", "margin-top", "margin-end", "margin-bottom"];
                for &c in &nodes[k].children {
                    if matches!(nodes[c].tag.as_str(), "guide" | "barrier" | "group" | "flow") {
                        continue;
                    }
                    for slot in 0..4 {
                        if let Some((who, side)) = anchor_of(&nodes[c], slot) {
                            if who == "parent" && side == slot && pad[slot] > 0.5 {
                                ch.push((c, mk[slot], (margin_of(&nodes[c], slot) + pad[slot]).round().to_string()));
                            }
                        }
                    }
                }
            }
            "infer" => return self.infer(None),
            _ => return,
        }
        // Only the attributes there: an empty value of one not there changes nothing.
        ch.retain(|(k, a, v)| !v.is_empty() || nodes[*k].attr(a).is_some());
        self.set_attrs(ch, None);
    }

    /// Changes of the selection for the narrow screens: a `<set>` in the `<variant
    /// max-width="599">` (made at the end of the screen when it is not there).
    fn narrow(&mut self, what: &str, g: &[usize]) {
        let Some(f) = self.form.as_ref() else { return };
        if g.is_empty() {
            return;
        }
        // The ids first (a <set> needs one).
        let mut ch: Vec<(usize, &'static str, String)> = Vec::new();
        let ids: Vec<String> = g.iter().map(|&k| self.id_for(k, &mut ch)).collect();
        let first = ids[0].clone();
        let sets: Vec<String> = ids
            .iter()
            .enumerate()
            .filter_map(|(n, id)| match what {
                "hide" => Some(format!(r#"<set id="{id}" visible="gone"/>"#)),
                "stretch" => Some(format!(r#"<set id="{id}" start="parent.start" end="parent.end" width="match"/>"#)),
                "below" if n > 0 => Some(format!(r#"<set id="{id}" top="{}.bottom" start="{first}.start" margin-top="8"/>"#, ids[n - 1])),
                _ => None,
            })
            .collect();
        let t1 = if ch.is_empty() { self.src.clone() } else { edit::set_many(&self.src, f, &ch) };
        let Ok(f1) = Form::parse_in(&t1, self.dir.as_deref()) else { return };
        let narrow = f1.variants().0.iter().copied().find(|&v| f1.nodes()[v].attr("max-width") == Some("599") && f1.nodes()[v].attr("min-width").is_none());
        let text = match narrow {
            Some(v) => {
                let at = f1.nodes()[v].inner_end;
                let sets = sets.join("\n    ");
                if t1[at..].starts_with("/>") {
                    // A <variant .../> closed on itself opens.
                    format!("{}>\n    {sets}\n  </variant>{}", &t1[..at], &t1[at + 2..])
                } else {
                    format!("{}\n    {sets}\n  {}", t1[..at].trim_end(), &t1[at..])
                }
            }
            None => {
                let at = f1.nodes()[0].inner_end;
                let block = format!("  <variant max-width=\"599\">\n    {}\n  </variant>\n", sets.join("\n    "));
                let head = t1[..at].trim_end_matches([' ', '\t']);
                format!("{head}{block}{}", &t1[at..])
            }
        };
        if Form::parse_in(&text, self.dir.as_deref()).is_err() {
            self.notice = Some(tr!("Não deu para escrever a variante: confira o XML.").to_string());
            return;
        }
        self.emit(text, None, g.first().copied(), None);
        self.notice = Some(tr!("Feito na variante das telas estreitas: mude a prévia para Compacta para ver.").to_string());
    }

    /// The `<constraints>` of the selection (itself, or its parent) when it has a padding.
    fn padded_container(&self) -> Option<usize> {
        let f = self.form.as_ref()?;
        let i = self.sel_index()?;
        let k = if f.nodes()[i].tag == "constraints" { i } else { self.constraint_parent(i)? };
        padding_of(&f.nodes()[k]).iter().any(|v| *v > 0.5).then_some(k)
    }

    /// Puts the selection inside a new container (`column`, `row`, `stack`, `constraints`). In
    /// a `<constraints>`, the container takes the place of the selection (anchored to the parent
    /// where the selection was) and the components lose their rules (in a column they follow
    /// the column); in a `<constraints>` they keep them.
    fn wrap(&mut self, tag: &str, g: &[usize]) {
        let Some(f) = self.form.as_ref() else { return };
        let nodes = f.nodes();
        if g.is_empty() || !g.iter().all(|&k| nodes[k].parent == nodes[g[0]].parent) {
            self.notice = Some(tr!("Escolha componentes do mesmo contêiner.").to_string());
            return;
        }
        let parent = nodes[g[0]].parent.unwrap_or(0);
        let mut order = g.to_vec();
        order.sort_by_key(|&k| nodes[k].start);
        // They must be one after the other in the file.
        let kids = &nodes[parent].children;
        let pos: Vec<usize> = order.iter().filter_map(|k| kids.iter().position(|c| c == k)).collect();
        if pos.windows(2).any(|w| w[1] != w[0] + 1) {
            self.notice = Some(tr!("Para envolver, os componentes precisam estar um depois do outro no arquivo (veja a árvore).").to_string());
            return;
        }
        let in_c = nodes[parent].tag == "constraints";
        let mut ch: Vec<(usize, &'static str, String)> = Vec::new();
        let mut wrapper = String::new();
        if in_c {
            // Where the selection is: the box of all of it.
            let rs: Vec<Rect> = order.iter().filter_map(|&k| self.rect(k)).collect();
            if let (Some(c), false) = (self.content_rect(parent), rs.is_empty()) {
                let x0 = rs.iter().map(|r| r.x).fold(f32::MAX, f32::min);
                let y0 = rs.iter().map(|r| r.y).fold(f32::MAX, f32::min);
                let x1 = rs.iter().map(|r| r.x + r.w).fold(f32::MIN, f32::max);
                let y1 = rs.iter().map(|r| r.y + r.h).fold(f32::MIN, f32::max);
                // Held to the nearest edge of the parent on each axis (the bottom buttons stay
                // at the bottom when the window grows).
                let (l, rr) = ((x0 - c.x).max(0.0).round(), (c.x + c.w - x1).max(0.0).round());
                let (t, bb) = ((y0 - c.y).max(0.0).round(), (c.y + c.h - y1).max(0.0).round());
                let h = if l <= rr { format!(r#" start="parent.start" margin-start="{l}""#) } else { format!(r#" end="parent.end" margin-end="{rr}""#) };
                let v = if t <= bb { format!(r#" top="parent.top" margin-top="{t}""#) } else { format!(r#" bottom="parent.bottom" margin-bottom="{bb}""#) };
                wrapper = format!("{v}{h}");
                wrapper = wrapper.replace(r#" margin-start="0""#, "").replace(r#" margin-end="0""#, "").replace(r#" margin-top="0""#, "").replace(r#" margin-bottom="0""#, "");
            }
            if tag != "constraints" {
                for &k in &order {
                    for slot in 0..4 {
                        Self::clear_side(k, slot, &mut ch);
                    }
                    for a in ["chain-h", "chain-v", "circle", "radius", "angle"] {
                        ch.push((k, a, String::new()));
                    }
                    if nodes[k].attr("width") == Some("match") {
                        ch.push((k, "width", String::new()));
                    }
                }
                ch.retain(|(k, a, v)| !v.is_empty() || nodes[*k].attr(a).is_some());
            }
        }
        if tag == "constraints" || tag == "stack" {
            let r: Vec<Rect> = order.iter().filter_map(|&k| self.rect(k)).collect();
            if !r.is_empty() {
                let w = r.iter().map(|q| q.x + q.w).fold(f32::MIN, f32::max) - r.iter().map(|q| q.x).fold(f32::MAX, f32::min);
                let h = r.iter().map(|q| q.y + q.h).fold(f32::MIN, f32::max) - r.iter().map(|q| q.y).fold(f32::MAX, f32::min);
                wrapper.push_str(&format!(r#" width="{}" height="{}""#, w.round(), h.round()));
            }
        }
        let t1 = if ch.is_empty() { self.src.clone() } else { edit::set_many(&self.src, f, &ch) };
        let Ok(f1) = Form::parse_in(&t1, self.dir.as_deref()) else { return };
        let (a, b) = (f1.nodes()[order[0]].start, f1.nodes()[*order.last().unwrap()].end);
        let ls = t1[..a].rfind('\n').map_or(0, |k| k + 1);
        let indent: String = t1[ls..a].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        // The inside one step more to the right.
        let inner = t1[a..b].replace(&format!("\n{indent}"), &format!("\n{indent}  "));
        let text = format!("{}<{tag}{wrapper}>\n{indent}  {inner}\n{indent}</{tag}>{}", &t1[..a], &t1[b..]);
        self.extra.clear();
        self.emit(text, None, None, Some(a));
    }

    /// Infer the rules: each component of a `<restricoes>` without a rule in an axis gets one, to
    /// the nearest neighbor before it in that axis (or the parent), with the margin of now.
    /// `only`: just this component.
    pub fn infer(&mut self, only: Option<usize>) {
        let Some(f) = &self.form else { return };
        let nodes = f.nodes().to_vec();
        let mut ch: Vec<(usize, &'static str, String)> = Vec::new();
        for (p, pn) in nodes.iter().enumerate() {
            if pn.tag != "constraints" {
                continue;
            }
            let Some(c) = self.content_rect(p) else { continue };
            for &k in &pn.children {
                if only.is_some_and(|o| o != k) || matches!(nodes[k].tag.as_str(), "guide" | "barrier" | "group" | "flow") {
                    continue;
                }
                let Some(r) = self.rect(k) else { continue };
                for a in 0..2 {
                    if anchor_attr(&nodes[k], a).is_some() || anchor_attr(&nodes[k], a + 2).is_some() || (a == 1 && nodes[k].attr("baseline").is_some()) {
                        continue;
                    }
                    let (start, cstart) = if a == 0 { (r.x, c.x) } else { (r.y, c.y) };
                    // The nearest one before, overlapping in the other axis.
                    let mut best: Option<(usize, f32)> = None;
                    for &j in &pn.children {
                        if j == k || matches!(nodes[j].tag.as_str(), "guide" | "barrier" | "group" | "flow") {
                            continue;
                        }
                        let Some(q) = self.rect(j) else { continue };
                        let (end, overlap) = if a == 0 { (q.x + q.w, q.y < r.y + r.h && r.y < q.y + q.h) } else { (q.y + q.h, q.x < r.x + r.w && r.x < q.x + q.w) };
                        let d = start - end;
                        if overlap && d >= -0.5 && best.is_none_or(|(_, bd)| d < bd) {
                            best = Some((j, d));
                        }
                    }
                    let mk = ["margin-start", "margin-top"][a];
                    match best {
                        Some((j, d)) if d < start - cstart => {
                            let id = self.id_for(j, &mut ch);
                            ch.push((k, SIDE[a], format!("{id}.{}", SIDE[a + 2])));
                            ch.push((k, mk, d.max(0.0).round().to_string()));
                        }
                        _ => {
                            ch.push((k, SIDE[a], format!("parent.{}", SIDE[a])));
                            ch.push((k, mk, (start - cstart).max(0.0).round().to_string()));
                        }
                    }
                }
            }
        }
        if ch.is_empty() {
            self.notice = Some(tr!("Todos os componentes já têm regras.").to_string());
        }
        self.set_attrs(ch, None);
    }

    /// Draws the Studio in `r`. Gives the edit of the frame, if any.
    pub fn show(&mut self, ui: &mut Ui, r: Rect, src: &str, panels: Panels) -> Option<StudioEdit> {
        self.sync(src);
        if ui.mouse_pressed() {
            self.keys_here = r.contains(ui.pointer());
        }
        self.keys(ui);
        // A pick of the Organize menu (it comes back as a menu action).
        for a in ui.menu_actions().to_vec() {
            if let Some(a) = a.strip_prefix("studio.") {
                match a.strip_prefix("menu.") {
                    Some(m) => self.menu_action(m),
                    None => self.organize(a),
                }
            }
        }
        let lw = if panels.left { self.left_w.clamp(150.0, (r.w * 0.4).max(150.0)) } else { 0.0 };
        let rw = if panels.right { 300.0 } else { 0.0 };
        let canvas = Rect::new(r.x + lw, r.y, r.w - lw - rw, r.h);
        if panels.left {
            self.left(ui, Rect::new(r.x, r.y, lw, r.h));
        }
        self.canvas(ui, canvas);
        if panels.right {
            let ir = Rect::new(r.x + r.w - rw, r.y, rw, r.h);
            ui.unreserved(|ui| self.inspector(ui, ir));
        }
        // The component being dragged from the palette, beside the pointer.
        if let Some(Drag::New(tag)) = self.drag {
            let p = ui.pointer();
            let label = format!("<{tag}>");
            let tw = ui.fonts.measure(&label, 12.0, false);
            ui.c.fill(rrect(p.0 + 12.0, p.1 + 8.0, tw + 16.0, 22.0, 5.0), &solid(ui.theme.accent));
            ui.fonts.draw(ui.c, &label, p.0 + 20.0, p.1 + 23.0, 12.0, false, rgba(255, 255, 255, 255));
            ui.redraw = true;
            if ui.mouse_released() {
                self.drag = None;
            }
        }
        if self.drag.is_some() {
            ui.redraw = true;
        }
        if ui.mouse_released() && !matches!(self.drag, Some(Drag::New(_))) {
            self.drag = None;
        }
        self.out.take()
    }

    // ---- the left: the palette and the tree ----

    fn left(&mut self, ui: &mut Ui, r: Rect) {
        let t = ui.theme.clone();
        ui.c.fill_rect(r.x, r.y, r.w, r.h, &solid(t.list_bg));
        ui.c.fill_rect(r.x + r.w - 1.0, r.y, 1.0, r.h, &solid(t.separator));
        // The edge: dragged, the panel is wider or narrower.
        let p = ui.pointer();
        let edge = Rect::new(r.x + r.w - 4.0, r.y, 8.0, r.h);
        if edge.contains(p) || matches!(self.drag, Some(Drag::LeftEdge { .. })) {
            ui.set_cursor(Cursor::ColResize);
        }
        if ui.mouse_pressed() && edge.contains(p) && self.drag.is_none() {
            self.drag = Some(Drag::LeftEdge { at: p.0, w0: r.w });
        }
        if let Some(Drag::LeftEdge { at, w0 }) = self.drag {
            self.left_w = (w0 + p.0 - at).clamp(150.0, 480.0).round();
        }
        // The palette above, with a search; the tree below (its height dragged at the line
        // between them; closed, only its title).
        if self.tree_h <= 0.0 {
            self.tree_h = (r.h * 0.38).max(140.0);
        }
        let tree_h = if self.tree_open { self.tree_h.clamp(80.0, (r.h - 120.0).max(80.0)) } else { 28.0 };
        let split = Rect::new(r.x, r.y + r.h - tree_h - 3.0, r.w - 4.0, 6.0);
        if self.tree_open {
            if split.contains(p) || matches!(self.drag, Some(Drag::TreeSplit { .. })) {
                ui.set_cursor(Cursor::RowResize);
            }
            if ui.mouse_pressed() && split.contains(p) && self.drag.is_none() {
                self.drag = Some(Drag::TreeSplit { at: p.1, h0: tree_h });
            }
            if let Some(Drag::TreeSplit { at, h0 }) = self.drag {
                self.tree_h = (h0 - (p.1 - at)).clamp(80.0, (r.h - 120.0).max(80.0)).round();
            }
        }
        let pr = Rect::new(r.x, r.y, r.w, r.h - tree_h);
        ui.area(Rect::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, 24.0), |ui| {
            ui.search_field(&mut self.palette_filter, tr!("Buscar componente"), r.w - 16.0);
        });
        // One point short of the edge: the line of the border stays beside the scroll bar.
        let body = Rect::new(pr.x, pr.y + 38.0, pr.w - 1.0, pr.h - 38.0);
        let mut add = None;
        let filter = self.palette_filter.to_lowercase();
        let mut off = self.left_scroll;
        let content = self.left_h;
        let mut used = 0.0;
        let testing = self.testing;
        let mut start_drag = None;
        ui.scroll_view(body, &mut off, content, |ui| {
            let (x0, y0) = ui.cursor();
            // The width beside the scroll bar, when there is one (the names never under it).
            let iw = ui.available_width().min(body.w);
            let gap = if iw < body.w - 0.5 { 6.0 } else { 0.0 };
            let iw = iw - gap;
            let mut y = y0;
            for (group, items) in palette() {
                let items: Vec<_> = items.into_iter().filter(|(tag, name)| filter.is_empty() || name.to_lowercase().contains(&filter) || tag.contains(&filter)).collect();
                if items.is_empty() {
                    continue;
                }
                // The title of the group: a click opens or closes it (a search shows all).
                let closed = filter.is_empty() && self.closed_groups.contains(group);
                let hr = Rect::new(x0 + 4.0, y, iw - 8.0, 18.0);
                let hit = ui.hit(hr);
                if hit.hover {
                    ui.set_cursor(Cursor::Hand);
                }
                crate::ui::disclosure_triangle(ui.c, x0 + 12.0, y + 8.5, !closed, t.text_dim);
                ui.fonts.draw(ui.c, &group.to_uppercase(), x0 + 22.0, y + 12.0, 10.5, true, if hit.hover { t.text } else { t.text_dim });
                if hit.clicked && filter.is_empty() {
                    if closed {
                        self.closed_groups.remove(group);
                    } else {
                        self.closed_groups.insert(group.to_string());
                    }
                }
                y += 18.0;
                if closed {
                    y += 4.0;
                    continue;
                }
                for (tag, name) in items {
                    let ir = Rect::new(x0 + 6.0, y, iw - 12.0, 22.0);
                    let hit = ui.hit(ir);
                    if hit.hover {
                        ui.c.fill(rrect(ir.x, ir.y, ir.w, ir.h, 5.0), &solid(rgba(128, 128, 128, 40)));
                        ui.set_cursor(Cursor::Hand);
                    }
                    ui.fonts.draw(ui.c, name, ir.x + 10.0, ir.y + 15.5, 12.5, false, t.text);
                    let shown = match tag {
                        t if t.starts_with("guide") => "guide",
                        "menu-item" => "item",
                        "submenu" => "menu",
                        "menu-separator" => "separator",
                        t => t,
                    };
                    let tw = ui.fonts.measure(shown, 10.5, false);
                    ui.fonts.draw(ui.c, shown, ir.x + ir.w - tw - 8.0, ir.y + 15.0, 10.5, false, t.text_dim);
                    if hit.pressed && !testing {
                        start_drag = Some(tag);
                    }
                    if hit.clicked && !testing {
                        add = Some(tag);
                    }
                    y += 22.0;
                }
                y += 6.0;
            }
            used = y - y0;
            ui.alloc(iw, used);
        });
        self.left_scroll = off;
        header_edge(ui, body.x, body.y, body.w, t.separator, off > 0.5);
        if (used - self.left_h).abs() > 0.5 {
            self.left_h = used;
            ui.redraw = true;
        }
        if let Some(tag) = start_drag {
            self.drag = Some(Drag::New(tag));
        }
        // A click (without dragging out of the item): where the selection says.
        if let Some(tag) = add {
            if matches!(self.drag, Some(Drag::New(_)) | None) {
                self.drag = None;
                let d = self.drop_for_click(tag);
                if d.parent != usize::MAX {
                    self.insert(tag, d, None);
                }
            }
        }
        // The tree of the components.
        let tr_ = Rect::new(r.x, r.y + r.h - tree_h, r.w, tree_h);
        ui.c.fill_rect(tr_.x, tr_.y, tr_.w - 1.0, 1.0, &solid(t.separator));
        let hr = Rect::new(tr_.x + 4.0, tr_.y + 4.0, tr_.w - 12.0, 20.0);
        let hit = ui.hit(hr);
        if hit.hover {
            ui.set_cursor(Cursor::Hand);
        }
        crate::ui::disclosure_triangle(ui.c, tr_.x + 12.0, tr_.y + 14.5, self.tree_open, t.text_dim);
        ui.fonts.draw(ui.c, &tr!("Árvore").to_uppercase(), tr_.x + 22.0, tr_.y + 18.0, 10.5, true, if hit.hover { t.text } else { t.text_dim });
        if hit.clicked {
            self.tree_open = !self.tree_open;
        }
        if !self.tree_open {
            return;
        }
        let Some(f) = &self.form else { return };
        let nodes = f.nodes().to_vec();
        let problems = self.problem_nodes();
        let sel = self.sel_index();
        let mut rows = Vec::new();
        // The rows: (node, depth, place, has children). Below a closed one, nothing.
        fn walk(nodes: &[Node], i: usize, depth: usize, place: String, closed: &std::collections::HashSet<String>, out: &mut Vec<(usize, usize, String, bool)>) {
            let kids = !nodes[i].children.is_empty();
            out.push((i, depth, place.clone(), kids));
            if kids && !closed.contains(&place) {
                for (k, &c) in nodes[i].children.iter().enumerate() {
                    walk(nodes, c, depth + 1, format!("{place}/{k}"), closed, out);
                }
            }
        }
        walk(&nodes, 0, 0, "0".into(), &self.closed_nodes, &mut rows);
        // The menus after the components (they are not drawn in the window).
        if let Some(mb) = f.menubar() {
            walk(&nodes, mb, 1, "m".into(), &self.closed_nodes, &mut rows);
        }
        let mut toggle_node = None;
        let area = Rect::new(tr_.x, tr_.y + 26.0, tr_.w - 1.0, tr_.h - 26.0);
        let mut off = self.tree_scroll_get();
        let mut pick = None;
        ui.scroll_view(area, &mut off, rows.len() as f32 * 20.0, |ui| {
            let (x0, y0) = ui.cursor();
            let iw = ui.available_width().min(area.w);
            let iw = if iw < area.w - 0.5 { iw - 6.0 } else { iw };
            for (k, (i, depth, place, kids)) in rows.iter().enumerate() {
                let (i, depth) = (*i, *depth);
                let rr = Rect::new(x0, y0 + k as f32 * 20.0, iw, 20.0);
                // The triangle of a node with children: opens or closes it.
                let tri = Rect::new(rr.x + 2.0 + depth as f32 * 14.0, rr.y, 14.0, 20.0);
                let on_tri = *kids && tri.contains(ui.pointer());
                let hit = ui.hit(rr);
                if Some(i) == sel {
                    ui.c.fill_rect(rr.x, rr.y, rr.w, rr.h, &solid(t.accent));
                } else if hit.hover {
                    ui.c.fill_rect(rr.x, rr.y, rr.w, rr.h, &solid(rgba(128, 128, 128, 40)));
                }
                let n = &nodes[i];
                let fg = if Some(i) == sel { rgba(255, 255, 255, 255) } else { t.text };
                let dim = if Some(i) == sel { rgba(235, 235, 255, 255) } else { t.text_dim };
                let x = rr.x + 16.0 + depth as f32 * 14.0;
                if *kids {
                    crate::ui::disclosure_triangle(ui.c, tri.x + 6.0, rr.y + 10.0, !self.closed_nodes.contains(place), dim);
                }
                ui.fonts.draw(ui.c, &n.tag, x, rr.y + 14.0, 12.0, false, fg);
                let tw = ui.fonts.measure(&n.tag, 12.0, false);
                let extra = n.attr("id").map(|s| s.to_string()).or_else(|| n.attr("text").or(n.attr("title")).or(n.attr("role")).map(|s| format!("\"{s}\""))).unwrap_or_default();
                let extra = ui.fonts.ellipsize(&extra, 11.0, false, (rr.x + rr.w - x - tw - 30.0).max(0.0));
                ui.fonts.draw(ui.c, &extra, x + tw + 6.0, rr.y + 14.0, 11.0, false, dim);
                if problems.contains(&i) {
                    ui.c.fill(circle(rr.x + rr.w - 12.0, rr.y + 10.0, 4.5), &solid(rgba(230, 160, 20, 255)));
                }
                ui.alloc(iw, 20.0);
                if hit.pressed && on_tri {
                    toggle_node = Some(place.clone());
                } else if hit.pressed {
                    pick = Some(n.start);
                }
            }
        });
        header_edge(ui, area.x, area.y, area.w, t.separator, off > 0.5);
        self.tree_scroll_set(off);
        if let Some(pl) = toggle_node {
            if !self.closed_nodes.remove(&pl) {
                self.closed_nodes.insert(pl);
            }
        }
        if let Some(s) = pick {
            self.sel = Some(s);
            ui.drop_focus();
        }
    }

    fn tree_scroll_get(&self) -> f32 {
        self.tree_scroll
    }
    fn tree_scroll_set(&mut self, v: f32) {
        self.tree_scroll = v;
    }

    /// The nodes with a warning (a rule missing, a cycle, an unknown id).
    fn problem_nodes(&self) -> Vec<usize> {
        let Some(f) = &self.form else { return Vec::new() };
        let mut v: Vec<usize> = f
            .layout_problems()
            .iter()
            .map(|p| match p {
                Problem::Cycle { node, .. } | Problem::NoAnchors { node, .. } => *node,
            })
            .collect();
        v.extend(f.menu_problems().iter().map(|p| p.node()));
        for p in f.build_problems() {
            use crate::layout::build::BuildProblem as B;
            v.push(match p {
                B::UnknownId { node, .. } | B::DuplicateId { node, .. } | B::BadValue { node, .. } | B::WrongAxis { node, .. } => *node,
            });
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The warnings, in words, with the node and whether "Infer" fixes it.
    fn warnings(&self) -> Vec<(usize, String, bool)> {
        let Some(f) = &self.form else { return Vec::new() };
        let name = |i: usize| {
            let n = &f.nodes()[i];
            match n.attr("id") {
                Some(id) => format!("<{}> \"{id}\"", n.tag),
                None => format!("<{}>", n.tag),
            }
        };
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for p in f.layout_problems() {
            match p {
                Problem::NoAnchors { node, axis } => {
                    if seen.contains(&(*node, *axis)) {
                        continue;
                    }
                    seen.push((*node, *axis));
                    let m = if *axis == 0 { tr!("{} não tem regra na horizontal: no app ele fica no começo.", name(*node)) } else { tr!("{} não tem regra na vertical: no app ele fica no topo.", name(*node)) };
                    out.push((*node, m.to_string(), true));
                }
                Problem::Cycle { node, .. } => out.push((*node, tr!("As regras de {} dão uma volta (um depende do outro).", name(*node)).to_string(), false)),
            }
        }
        for p in f.build_problems() {
            use crate::layout::build::BuildProblem as B;
            let (node, m) = match p {
                B::UnknownId { node, attr, id } => (*node, tr!("{}: \"{}\" em {} não é um vizinho.", name(*node), id, attr).to_string()),
                B::DuplicateId { node, id } => (*node, tr!("O id \"{}\" se repete.", id).to_string()),
                B::BadValue { node, attr, value } => (*node, tr!("{}: o valor \"{}\" de {} não vale.", name(*node), value, attr).to_string()),
                B::WrongAxis { node, attr } => (*node, tr!("{}: a regra {} aponta para um lado do outro eixo.", name(*node), attr).to_string()),
            };
            out.push((node, m, false));
        }
        for p in f.menu_problems() {
            out.push((p.node(), menu_warning(f, &p), false));
        }
        out
    }

    // ---- the screen ----

    /// The window around the screen, as the app will have it; gives the area of the screen.
    /// The frame of the preview window at `wr` (its corner and size), drawn: the area of the
    /// screen inside it.
    fn window(&self, ui: &mut Ui, wr: Rect, title: &str) -> Rect {
        let t = ui.theme.clone();
        let bar = WIN_BAR;
        ui.c.fill(rrect(wr.x + 2.0, wr.y + 4.0, wr.w, wr.h, 9.0), &solid(rgba(0, 0, 0, 40)));
        ui.c.fill(rrect(wr.x, wr.y, wr.w, wr.h, 8.0), &solid(t.body_a));
        ui.c.stroke(rrect(wr.x + 0.5, wr.y + 0.5, wr.w - 1.0, wr.h - 1.0, 8.0), &solid(t.separator), 1.0);
        ui.c.fill_rect(wr.x + 1.0, wr.y + bar, wr.w - 2.0, 1.0, &solid(t.separator));
        for (i, c) in [t.close, t.minimize, t.zoom].iter().enumerate() {
            ui.c.fill(circle(wr.x + 16.0 + i as f32 * 18.0, wr.y + bar / 2.0, 5.5), &solid(*c));
        }
        let title = ui.fonts.ellipsize(title, 12.5, true, wr.w - 140.0);
        let tw = ui.fonts.measure(&title, 12.5, true);
        ui.fonts.draw(ui.c, &title, wr.x + (wr.w - tw) / 2.0, wr.y + 17.0, 12.5, true, t.title_text);
        Rect::new(wr.x + 1.0, wr.y + bar + 1.0, wr.w - 2.0, wr.h - bar - 2.0)
    }

    fn top_bar(&mut self, ui: &mut Ui, r: Rect, size: (f32, f32), from_file: Option<(f32, f32)>, fixed: bool) {
        let t = ui.theme.clone();
        ui.c.fill_rect(r.x, r.y + r.h - 1.0, r.w, 1.0, &solid(t.separator));
        let mut names: Vec<String> = vec![match from_file {
            Some((w, h)) if fixed => tr!("Tamanho fixo ({} × {})", w, h).to_string(),
            Some((w, h)) => tr!("Do arquivo ({} × {})", w, h).to_string(),
            None => tr!("Do arquivo").to_string(),
        }];
        names.extend(PRESETS.iter().enumerate().map(|(k, (_, w, h))| format!("{} ({} × {})", preset_name(k), w, h)));
        let mut pick = match self.preview {
            None => 0,
            Some(s) => PRESETS.iter().position(|(_, w, h)| (*w, *h) == s).map_or(usize::MAX, |k| k + 1),
        };
        let was = pick;
        if pick == usize::MAX {
            names.push(tr!("{} × {} (arrastado)", size.0.round(), size.1.round()).to_string());
            pick = names.len() - 1;
        }
        let mut infer = false;
        let mut organize = None;
        let mut rtl = self.rtl;
        ui.area(Rect::new(r.x + 10.0, r.y + 6.0, r.w - 20.0, 24.0), |ui| {
            ui.horizontal(|ui| {
                ui.spacing(8.0);
                ui.popup(&mut pick, &names, if r.w > 640.0 { 230.0 } else { 170.0 });
                if !self.testing {
                    if ui.small_button(tr!("Organizar")) {
                        let (x, y) = ui.cursor();
                        organize = Some((x - 60.0, y + 24.0));
                    }
                    if ui.small_button(tr!("Inferir regras")) {
                        infer = true;
                    }
                }
                // Without room (the split mode), the shorter name.
                ui.checkbox(&mut rtl, if r.w > 640.0 { tr!("Direita para a esquerda") } else { tr!("RTL") });
                // The variants of the screen: which one holds at the size of the preview.
                if let Some(f) = self.form.as_ref().filter(|f| !f.variants().0.is_empty()) {
                    let (_, on) = f.variants();
                    let text = if on.is_empty() {
                        tr!("Variante: a base").to_string()
                    } else {
                        let names: Vec<String> = on.iter().map(|&v| variant_name(&f.nodes()[v])).collect();
                        tr!("Variante: {}", names.join(", ")).to_string()
                    };
                    ui.small(&text);
                }
            });
        });
        if pick != was && !(was == usize::MAX && pick == names.len() - 1) {
            self.preview = if pick == 0 { None } else { PRESETS.get(pick - 1).map(|(_, w, h)| (*w, *h)) };
        }
        if rtl != self.rtl {
            self.rtl = rtl;
            if let Some(f) = self.form.as_mut() {
                f.set_rtl(rtl);
            }
        }
        if infer {
            self.infer(None);
        }
        if let Some(at) = organize {
            let items = self.organize_items();
            ui.context_menu(at, &items);
        }
    }

    fn canvas(&mut self, ui: &mut Ui, r: Rect) {
        let t = ui.theme.clone();
        ui.c.fill_rect(r.x, r.y, r.w, r.h, &solid(if t.dark { rgba(28, 28, 31, 255) } else { rgba(226, 227, 231, 255) }));
        if let Some(e) = &self.error {
            // The message of the parser ends with the place again ("… at 16:3"): once is enough.
            let m = e.msg.strip_suffix(&format!(" at {}:{}", e.line, e.col)).unwrap_or(&e.msg);
            let msg = tr!("O XML tem um erro na linha {}, coluna {}: {}", e.line, e.col, m).to_string();
            ui.area(Rect::new(r.x + 30.0, r.y + 30.0, r.w - 60.0, 120.0), |ui| {
                ui.heading(tr!("A tela não abre"));
                ui.small_wrapped(&msg);
            });
            return;
        }
        let Some(form) = self.form.as_ref() else { return };
        let root = &form.nodes()[0];
        let file = num(root, "width").zip(num(root, "height"));
        // A window that is not resized (`resizable="no"`): the preview is the size of the file.
        let fixed = !form.window().resizable && file.is_some();
        if fixed {
            self.preview = None;
            if matches!(self.drag, Some(Drag::Preview { .. })) {
                self.drag = None;
            }
        }
        // Without a height in the file, the window follows the screen; with a `<restricoes>` that
        // fills it, that would be circular: a height like the one of a new screen, then.
        let fills = form.nodes().iter().any(|n| matches!(n.tag.as_str(), "constraints" | "stack") && matches!(n.attr("height").map(str::trim), Some("fill" | "*")) || n.attr("height").is_some_and(|v| v.trim().ends_with('%')));
        let natural_h = if fills { 480.0 } else { self.content_h.max(120.0) };
        let (w, h) = self.preview.unwrap_or_else(|| (num(root, "width").unwrap_or(480.0), num(root, "height").unwrap_or(natural_h)));
        let title = form.title().to_string();
        // The menu bar of Glove above the window (in Test, only when the screen has menus).
        let show_mb = !self.testing || form.menubar().is_some();
        let mbh = if show_mb { MB_H + MB_GAP } else { 0.0 };
        self.sync_menu_open();
        self.top_bar(ui, Rect::new(r.x, r.y, r.w, BAR_H), (w, h), file, fixed);
        if fixed {
            self.preview = None;
        }
        let warns = if self.testing { Vec::new() } else { self.warnings() };
        let warn_h = if warns.is_empty() { 0.0 } else { (warns.len().min(4) as f32 * 22.0 + 12.0).min(100.0) };
        let area = Rect::new(r.x, r.y + BAR_H, r.w, r.h - BAR_H - warn_h);
        let ruler = if self.rulers { RULER } else { 0.0 };
        let mut view = Rect::new(area.x + ruler, area.y + ruler, (area.w - ruler).max(40.0), (area.h - ruler).max(40.0));
        // The window in points of the screen: the screen, its frame and its title bar.
        let (ww, wh) = (w.max(160.0) + 2.0, h.max(60.0) + WIN_BAR + 2.0 + mbh);
        // What there is to see: the window and the menus open past it.
        let (cw, chh) = (ww.max(self.menu_ext.0), wh.max(self.menu_ext.1));
        let fit = ((view.w - 2.0 * VIEW_M) / ww).min((view.h - 2.0 * VIEW_M) / wh).clamp(ZOOM_MIN, 1.0);
        let mut z = match self.drag {
            Some(Drag::Preview { z, .. }) => z,
            _ => self.zoom.unwrap_or(fit),
        };
        // The scroll bars, when what there is to see does not fit (the room they take first).
        let (mut bar_h, mut bar_v) = (false, false);
        for _ in 0..2 {
            bar_h = cw * z + 2.0 * VIEW_M > view.w - if bar_v { SCROLLBAR_W } else { 0.0 };
            bar_v = chh * z + 2.0 * VIEW_M > view.h - if bar_h { SCROLLBAR_W } else { 0.0 };
        }
        if bar_v {
            view.w -= SCROLLBAR_W;
        }
        if bar_h {
            view.h -= SCROLLBAR_W;
        }
        let place = |z: f32, pan: (f32, f32)| -> ((f32, f32), (f32, f32)) {
            let (sw, sh) = (cw * z, chh * z);
            let (x, px) = if sw + 2.0 * VIEW_M <= view.w {
                // In the middle by the window, moved left only as much as the menus need.
                let mid = (view.x + (view.w - ww * z) / 2.0).round();
                (mid.min(view.x + view.w - VIEW_M - sw).max(view.x + VIEW_M).round(), 0.0)
            } else {
                let px = pan.0.clamp(0.0, sw + 2.0 * VIEW_M - view.w);
                (view.x + VIEW_M - px, px)
            };
            let (y, py) = if sh + 2.0 * VIEW_M <= view.h {
                (view.y + VIEW_M, 0.0)
            } else {
                let py = pan.1.clamp(0.0, sh + 2.0 * VIEW_M - view.h);
                (view.y + VIEW_M - py, py)
            };
            ((x, y), (px, py))
        };
        // The zoom: Ctrl with the wheel or the pinch about the pointer, the keys and the box.
        let p0 = ui.pointer();
        let mut want: Option<f32> = self.zoom_ask.take().map(|a| match a {
            ZoomAsk::In => zoom_step(z, true),
            ZoomAsk::Out => zoom_step(z, false),
            ZoomAsk::Actual => 1.0,
            ZoomAsk::Fit => f32::NAN,
        });
        if let Some((d, steps)) = ui.take_ctrl_scroll_in(view) {
            let k = if steps != 0.0 { steps } else { d / 40.0 };
            want = Some(z * 1.15f32.powf(-k));
        }
        let pinch = ui.pinch_in(view);
        if pinch != 1.0 {
            want = Some(z * pinch);
        }
        if let Some(nz) = want {
            if nz.is_nan() {
                self.zoom = None;
                self.pan = (0.0, 0.0);
                z = fit;
            } else {
                let nz = nz.clamp(ZOOM_MIN, ZOOM_MAX);
                // The point under the pointer (or the middle of the view) stays where it is.
                let anchor = if view.contains(p0) { p0 } else { (view.x + view.w / 2.0, view.y + view.h / 2.0) };
                let ((ox, oy), pan) = place(z, self.pan);
                let (fx, fy) = ((anchor.0 - ox) / z, (anchor.1 - oy) / z);
                self.pan = (pan.0 + fx * (nz - z), pan.1 + fy * (nz - z));
                self.zoom = Some(nz);
                z = nz;
            }
            ui.redraw = true;
        }
        // Moving the view: the wheel, and the middle button dragged.
        if !self.testing {
            let (mut dy, mut dx) = (ui.scroll_in(view), ui.scroll_x_in(view));
            // Shift with the wheel: to the sides.
            if ui.mods().shift && dx == 0.0 {
                (dx, dy) = (dy, 0.0);
            }
            if dy != 0.0 || dx != 0.0 {
                self.pan = (self.pan.0 + dx, self.pan.1 + dy);
            }
        }
        if self.drag.is_none() && ui.middle_button(view) == Some(true) {
            self.drag = Some(Drag::Pan { at: p0, pan0: self.pan });
        }
        if let Some(Drag::Pan { at, pan0 }) = self.drag {
            self.pan = (pan0.0 - (p0.0 - at.0), pan0.1 - (p0.1 - at.1));
            ui.set_cursor(Cursor::Hand);
            if ui.middle_button(Rect::new(-1e6, -1e6, 2e6, 2e6)) == Some(false) || ui.mouse_released() {
                self.drag = None;
            }
        }
        let ((ox, oy), pan) = place(z, self.pan);
        self.pan = pan;
        if (z - self.zoom_last).abs() > 1e-4 {
            self.zoom_last = z;
        }
        // The box of the zoom, in the corner of the view: the mouse there is not the screen's.
        let zw = zoom_box_width(ui);
        let zbox = Rect::new(view.x + view.w - zw - 10.0, view.y + view.h - 34.0, zw, 26.0);
        ui.reserve(zbox);
        let sc = ui.c.scale;
        let old_clip = ui.c.clip();
        let mut vclip = [(view.x * sc).round() as i32, (view.y * sc).round() as i32, ((view.x + view.w) * sc).round() as i32, ((view.y + view.h) * sc).round() as i32];
        if let Some(o) = old_clip {
            vclip = [vclip[0].max(o[0]), vclip[1].max(o[1]), vclip[2].min(o[2]), vclip[3].min(o[3])];
        }
        let testing = self.testing;
        let in_view = view.contains(p0) && !zbox.contains(p0);
        ui.c.set_clip(Some(vclip));
        // A screen made for one look of Glove (`look` on the <screen>) is shown in that look,
        // whatever the look of the editor: the classic one of an app with a screen for each look
        // light in a dark editor, the modern dark one dark in a light one.
        let look = self.form.as_ref().and_then(|f| f.nodes().first()).and_then(|n| n.attr("look")).and_then(look_theme);
        let body = ui.zoomed(z, |ui| {
            let kept = look.map(|t| {
                let before = (ui.theme, ui.c.dark_remap);
                ui.theme = t;
                ui.c.dark_remap = t.dark;
                let grad = crate::paint::draw::set_grad_remap((t.dark, t.modern));
                let style = (crate::paint::theme::modern(), crate::paint::theme::dark());
                crate::paint::theme::set_style(t);
                (before, grad, style)
            });
            let wr = Rect::new(ox / z, oy / z + mbh, ww, wh - mbh);
            let body = self.window(ui, wr, &title);
            let lay = if show_mb { Some(self.menu_layout(ui, wr)) } else { None };
            // How far the open menus go, for the scroll of the next frame.
            let ext = lay.as_ref().map_or((0.0, 0.0), |l| {
                l.panels.iter().fold((0.0f32, 0.0f32), |(a, b), p| (a.max(p.rect.x + p.rect.w + 12.0 - ox / z), b.max(p.rect.y + p.rect.h + 12.0 - oy / z)))
            });
            if (ext.0 - self.menu_ext.0).abs() > 0.5 || (ext.1 - self.menu_ext.1).abs() > 0.5 {
                self.menu_ext = ext;
                ui.redraw = true;
            }
            let k = ui.c.scale;
            let clip = [((body.x * k).round() as i32).max(vclip[0]), ((body.y * k).round() as i32).max(vclip[1]), (((body.x + body.w) * k).round() as i32).min(vclip[2]), (((body.y + body.h) * k).round() as i32).min(vclip[3])];
            let p = ui.pointer();
            let over = body.contains(p) && in_view && !lay.as_ref().is_some_and(|l| l.covers(p));
            let form = self.form.as_mut().unwrap();
            form.set_fill_height(Some(body.h));
            if let Some(l) = &lay {
                Studio::menu_reserve(ui, l);
            }
            if !testing {
                // The screen does not take the mouse while it is designed: the designer takes it.
                ui.reserve(body);
            }
            ui.c.set_clip(Some(clip));
            let (_, ch) = ui.area_size(body, |ui| form.show(ui));
            if let Some(((theme, remap), grad, (modern, dark))) = kept {
                ui.theme = theme;
                ui.c.dark_remap = remap;
                crate::paint::draw::set_grad_remap(grad);
                let mut t = theme.clone();
                (t.modern, t.dark) = (modern, dark);
                crate::paint::theme::set_style(&t);
            }
            ui.c.set_clip(Some(vclip));
            if (ch - self.content_h).abs() > 0.5 {
                self.content_h = ch;
                ui.redraw = true;
            }
            // The corner of the window: its size (only the preview, not the file). A window of
            // a fixed size has none (as in the app).
            let grip = if fixed { Rect::new(0.0, 0.0, 0.0, 0.0) } else { Rect::new(wr.x + wr.w - 14.0, wr.y + wr.h - 14.0, 14.0, 14.0) };
            for k in (0..3).filter(|_| !fixed) {
                let o = 4.0 + k as f32 * 3.5;
                ui.c.stroke(seg(grip.x + grip.w - 2.0, grip.y + o, grip.x + o, grip.y + grip.h - 2.0), &solid(rgba(120, 120, 126, 200)), 1.0);
            }
            let on_grip = grip.contains(p) && in_view;
            if on_grip || matches!(self.drag, Some(Drag::Preview { .. })) {
                ui.set_cursor(Cursor::Hand);
            }
            if ui.mouse_pressed() && on_grip && self.drag.is_none() {
                self.drag = Some(Drag::Preview { at: p, s0: (w, h), z });
            }
            if let Some(Drag::Preview { at, s0, .. }) = self.drag {
                // A window in the middle of the view grows on both sides: twice the move.
                let k = if ww * z + 2.0 * VIEW_M <= view.w { 2.0 } else { 1.0 };
                let nw = (s0.0 + k * (p.0 - at.0)).round().max(200.0);
                let nh = (s0.1 + (p.1 - at.1)).round().max(120.0);
                self.preview = Some((nw, nh));
            }
            if !testing {
                self.edit_layer(ui, body, over);
            }
            if let Some(l) = &lay {
                ui.unreserved(|ui| self.menu_ui(ui, l));
            }
            body
        });
        ui.c.set_clip(old_clip);
        let screen_body = Rect::new(body.x * z, body.y * z, body.w * z, body.h * z);
        if self.rulers {
            self.draw_rulers(ui, area, view, screen_body, z, p0);
        }
        self.zoom_box(ui, zbox, z);
        // The scroll bars: dragged, or a click in the track, move the view like the wheel.
        if bar_h {
            let sb = Rect::new(view.x, view.y + view.h, view.w, SCROLLBAR_W);
            ui.hscrollbar(sb, &mut self.pan.0, cw * z + 2.0 * VIEW_M, view.w, 40.0);
        }
        if bar_v {
            let sb = Rect::new(view.x + view.w, view.y, SCROLLBAR_W, view.h);
            ui.vscrollbar_in(sb, &mut self.pan.1, chh * z + 2.0 * VIEW_M, view.h, 40.0);
        }
        if bar_h && bar_v {
            let t = ui.theme.clone();
            ui.c.fill_rect(view.x + view.w, view.y + view.h, SCROLLBAR_W, SCROLLBAR_W, &solid(if t.dark { rgba(40, 40, 44, 255) } else { rgba(236, 236, 238, 255) }));
        }
        if !warns.is_empty() {
            self.warnings_ui(ui, Rect::new(r.x, r.y + r.h - warn_h, r.w, warn_h), &warns);
        }
    }

    /// The rulers along the top and the left of the view, in points of the screen from its
    /// corner: the span of the selection in the color of the accent, and where the pointer is.
    fn draw_rulers(&self, ui: &mut Ui, area: Rect, view: Rect, body: Rect, z: f32, p: (f32, f32)) {
        let t = ui.theme.clone();
        let bg = if t.dark { rgba(40, 40, 44, 255) } else { rgba(244, 244, 246, 255) };
        let ink = if t.dark { rgba(170, 170, 178, 255) } else { rgba(110, 110, 118, 255) };
        let top = Rect::new(view.x, area.y, view.w, RULER);
        let left = Rect::new(area.x, view.y, RULER, view.h);
        ui.c.fill_rect(area.x, area.y, area.w, RULER, &solid(bg));
        ui.c.fill_rect(area.x, area.y, RULER, area.h, &solid(bg));
        ui.c.fill_rect(area.x, area.y + RULER - 1.0, area.w, 1.0, &solid(t.separator));
        ui.c.fill_rect(area.x + RULER - 1.0, area.y, 1.0, area.h, &solid(t.separator));
        // The step with a number: at least 50 points of the view apart.
        let major = [1.0f32, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0].into_iter().find(|s| s * z >= 50.0).unwrap_or(5000.0);
        let minor = if major / 10.0 * z >= 5.0 { major / 10.0 } else if major / 5.0 * z >= 5.0 { major / 5.0 } else { major / 2.0 };
        let sel = self.sel_index().and_then(|i| self.rect(i)).map(|r| Rect::new(r.x * z, r.y * z, r.w * z, r.h * z));
        let sc = ui.c.scale;
        let old = ui.c.clip();
        for horizontal in [true, false] {
            let strip = if horizontal { top } else { left };
            let mut clip = [(strip.x * sc).round() as i32, (strip.y * sc).round() as i32, ((strip.x + strip.w) * sc).round() as i32, ((strip.y + strip.h) * sc).round() as i32];
            if let Some(o) = old {
                clip = [clip[0].max(o[0]), clip[1].max(o[1]), clip[2].min(o[2]), clip[3].min(o[3])];
            }
            ui.c.set_clip(Some(clip));
            let (o, lo, hi) = if horizontal { (body.x, view.x, view.x + view.w) } else { (body.y, view.y, view.y + view.h) };
            // The selection.
            if let Some(r) = sel {
                if horizontal {
                    ui.c.fill_rect(r.x, strip.y, r.w, RULER - 1.0, &solid(fade(t.accent, 50)));
                } else {
                    ui.c.fill_rect(strip.x, r.y, RULER - 1.0, r.h, &solid(fade(t.accent, 50)));
                }
            }
            let mut v = ((lo - o) / z / minor).floor() * minor;
            while o + v * z <= hi {
                let at = (o + v * z).round() + 0.5;
                let k = (v / major).round();
                let is_major = (v - k * major).abs() < minor * 0.01;
                let half = !is_major && ((v / (major / 2.0)).round() * (major / 2.0) - v).abs() < minor * 0.01;
                let len = if is_major { RULER - 2.0 } else if half { 7.0 } else { 4.0 };
                if horizontal {
                    ui.c.fill_rect(at - 0.5, strip.y + RULER - 1.0 - len, 1.0, len, &solid(ink));
                    if is_major {
                        let label = format!("{}", v.round() as i64);
                        let lw = ui.fonts.measure(&label, 9.0, false);
                        // Over the small ticks: the number on the color of the ruler.
                        ui.c.fill_rect(at + 1.5, strip.y + 1.0, lw + 3.0, 11.0, &solid(bg));
                        ui.fonts.draw(ui.c, &label, at + 3.0, strip.y + 10.0, 9.0, false, ink);
                    }
                } else {
                    ui.c.fill_rect(strip.x + RULER - 1.0 - len, at - 0.5, len, 1.0, &solid(ink));
                    if is_major {
                        // Up the strip, one figure under the other when it does not fit across.
                        let label = format!("{}", v.round() as i64);
                        let lw = ui.fonts.measure(&label, 8.5, false);
                        if lw <= RULER - 4.0 {
                            ui.c.fill_rect(strip.x + 1.0, at + 1.5, lw + 2.0, 10.5, &solid(bg));
                            ui.fonts.draw(ui.c, &label, strip.x + 2.0, at + 10.0, 8.5, false, ink);
                        } else {
                            ui.c.fill_rect(strip.x + 2.0, at + 1.5, 8.0, label.chars().count() as f32 * 9.0 + 1.0, &solid(bg));
                            for (n, ch) in label.chars().enumerate() {
                                ui.fonts.draw(ui.c, &ch.to_string(), strip.x + 3.0, at + 10.0 + n as f32 * 9.0, 9.0, false, ink);
                            }
                        }
                    }
                }
                v += minor;
            }
            // The pointer.
            if view.contains(p) {
                if horizontal {
                    ui.c.fill_rect(p.0.round(), strip.y, 1.0, RULER - 1.0, &solid(t.accent));
                } else {
                    ui.c.fill_rect(strip.x, p.1.round(), RULER - 1.0, 1.0, &solid(t.accent));
                }
            }
        }
        ui.c.set_clip(old);
    }

    /// The box of the zoom: smaller, the percentage (a click: 100%), larger, and fit. One
    /// rounded box with its segments measured by their text (it fits in any language).
    fn zoom_box(&mut self, ui: &mut Ui, r: Rect, z: f32) {
        let t = ui.theme.clone();
        ui.c.fill(rrect(r.x + 1.0, r.y + 2.0, r.w, r.h, 7.0), &solid(rgba(0, 0, 0, 30)));
        ui.c.fill(rrect(r.x, r.y, r.w, r.h, 7.0), &solid(if t.dark { rgba(50, 50, 55, 250) } else { rgba(255, 255, 255, 250) }));
        ui.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 7.0), &solid(t.separator), 1.0);
        let pct = format!("{}%", (z * 100.0).round());
        let labels = zoom_labels(&pct);
        let widths = zoom_widths(ui, &labels);
        let tips = [tr!("Diminuir o zoom (Ctrl+−)"), tr!("Tamanho real (100%)"), tr!("Aumentar o zoom (Ctrl+=)"), tr!("Ajustar à vista (Ctrl+0)")];
        let asks = [ZoomAsk::Out, ZoomAsk::Actual, ZoomAsk::In, ZoomAsk::Fit];
        let mut x = r.x;
        let mut ask = None;
        ui.unreserved(|ui| {
            for k in 0..4 {
                let seg_r = Rect::new(x, r.y, widths[k], r.h);
                let hit = ui.hit(seg_r);
                if hit.hover {
                    ui.c.fill(rrect(seg_r.x + 2.0, seg_r.y + 2.0, seg_r.w - 4.0, seg_r.h - 4.0, 5.0), &solid(rgba(128, 128, 128, if hit.down { 70 } else { 36 })));
                    ui.set_cursor(Cursor::Hand);
                    ui.tooltip(seg_r, tips[k]);
                }
                let tw = ui.fonts.measure(labels[k], 12.0, k == 1);
                ui.fonts.draw(ui.c, labels[k], seg_r.x + (seg_r.w - tw) / 2.0, r.y + 17.0, 12.0, k == 1, t.text);
                if k > 0 {
                    ui.c.fill_rect(x, r.y + 6.0, 1.0, r.h - 12.0, &solid(t.separator));
                }
                if hit.clicked {
                    ask = Some(asks[k]);
                }
                x += widths[k];
            }
        });
        if ask.is_some() {
            self.zoom_ask = ask;
            self.keys_here = true;
            ui.redraw = true;
        }
    }

    fn warnings_ui(&mut self, ui: &mut Ui, r: Rect, warns: &[(usize, String, bool)]) {
        let t = ui.theme.clone();
        ui.c.fill_rect(r.x, r.y, r.w, r.h, &solid(if t.dark { rgba(48, 40, 20, 255) } else { rgba(255, 246, 220, 255) }));
        ui.c.fill_rect(r.x, r.y, r.w, 1.0, &solid(t.separator));
        let mut fix = None;
        let mut pick = None;
        let mut off = 0.0;
        ui.scroll_view(Rect::new(r.x, r.y + 6.0, r.w, r.h - 6.0), &mut off, warns.len() as f32 * 22.0, |ui| {
            let (x0, y0) = ui.cursor();
            for (k, (node, msg, fixable)) in warns.iter().enumerate() {
                let y = y0 + k as f32 * 22.0;
                ui.c.fill(circle(x0 + 16.0, y + 10.0, 4.5), &solid(rgba(230, 160, 20, 255)));
                let room = r.w - 40.0 - if *fixable { 90.0 } else { 0.0 };
                let m = ui.fonts.ellipsize(msg, 11.5, false, room);
                let hit = ui.hit(Rect::new(x0 + 26.0, y, room, 20.0));
                ui.fonts.draw(ui.c, &m, x0 + 26.0, y + 14.0, 11.5, false, t.text);
                if hit.clicked {
                    pick = Some(*node);
                }
                if *fixable {
                    let mut f = false;
                    ui.area(Rect::new(x0 + r.w - 100.0, y, 86.0, 20.0), |ui| f = ui.small_button(tr!("Consertar")));
                    if f {
                        fix = Some(*node);
                    }
                }
                ui.alloc(r.w, 22.0);
            }
        });
        if let Some(n) = pick {
            self.sel = self.form.as_ref().map(|f| f.nodes()[n].start);
        }
        if let Some(n) = fix {
            self.infer(Some(n));
        }
    }

    /// The parent `<restricoes>` of a node, if it is in one.
    fn constraint_parent(&self, i: usize) -> Option<usize> {
        let f = self.form.as_ref()?;
        let p = f.nodes()[i].parent?;
        (f.nodes()[p].tag == "constraints").then_some(p)
    }

    /// The selection, the circles of the rules, the handles, the drags.
    fn edit_layer(&mut self, ui: &mut Ui, body: Rect, over: bool) {
        let t = ui.theme.clone();
        let accent = t.accent;
        let p = ui.pointer();
        let rects = self.form.as_ref().map(|f| f.rects().to_vec()).unwrap_or_default();
        let nodes = self.form.as_ref().map(|f| f.nodes().to_vec()).unwrap_or_default();
        let sel = self.sel_index();
        let rect_of = |i: usize| rects.iter().find(|(k, _)| *k == i).map(|(_, r)| *r);
        // The guides of every `<restricoes>`: a dashed line.
        for (i, n) in nodes.iter().enumerate() {
            if n.tag == "guide" {
                if let Some(g) = rect_of(i) {
                    let vertical = g.w < 1.0;
                    let len = if vertical { g.h } else { g.w };
                    let mut k = 0.0;
                    while k < len {
                        let l = (len - k).min(5.0);
                        let path = if vertical { seg(g.x, g.y + k, g.x, g.y + k + l) } else { seg(g.x + k, g.y, g.x + k + l, g.y) };
                        ui.c.stroke(path, &solid(fade(accent, 200)), 1.0);
                        k += 9.0;
                    }
                }
            }
        }
        // The component under the pointer.
        let under = rects.iter().filter(|(k, r)| r.contains(p) && !matches!(nodes[*k].tag.as_str(), "guide" | "barrier" | "group")).next_back().copied();
        if over && self.drag.is_none() {
            if let Some((i, hr)) = under {
                if Some(i) != sel && i != 0 {
                    ui.c.stroke(rrect(hr.x - 1.5, hr.y - 1.5, hr.w + 3.0, hr.h + 3.0, 3.0), &solid(rgba(128, 128, 128, 160)), 1.0);
                }
            }
        }
        // The selection: its outline, its rules and its handles.
        let mut circles: Vec<(usize, (f32, f32), bool)> = Vec::new();
        let mut handles: Vec<((i8, i8), Rect)> = Vec::new();
        if let Some(i) = sel {
            if let Some(sr) = rect_of(i) {
                ui.c.stroke(rrect(sr.x - 1.5, sr.y - 1.5, sr.w + 3.0, sr.h + 3.0, 2.0), &solid(accent), 1.5);
                if let Some(parent) = self.constraint_parent(i) {
                    let n = &nodes[i];
                    let mid = [(sr.x, sr.y + sr.h / 2.0), (sr.x + sr.w / 2.0, sr.y), (sr.x + sr.w, sr.y + sr.h / 2.0), (sr.x + sr.w / 2.0, sr.y + sr.h)];
                    for slot in 0..4 {
                        let anchored = anchor_of(n, slot);
                        // The line of the rule to its target, with the margin.
                        if let Some((who, side)) = &anchored {
                            if let Some(w) = self.who(parent, who) {
                                if let Some(e) = self.edge_of(parent, w, *side) {
                                    let (x0, y0) = mid[slot];
                                    let (x1, y1) = if slot % 2 == 0 { (e, y0) } else { (x0, e) };
                                    self.rule_line(ui, (x0, y0), (x1, y1), margin_of(n, slot), slot % 2 == 0);
                                }
                            }
                        }
                        circles.push((slot, mid[slot], anchored.is_some()));
                    }
                }
                if i != 0 {
                    let (x0, x1, xm) = (sr.x - 4.0, sr.x + sr.w - 3.0, sr.x + sr.w / 2.0 - 3.5);
                    let (y0, y1, ym) = (sr.y - 4.0, sr.y + sr.h - 3.0, sr.y + sr.h / 2.0 - 3.5);
                    let free = self.constraint_parent(i).is_some();
                    for (dir, x, y) in [((-1, -1), x0, y0), ((1, -1), x1, y0), ((-1, 1), x0, y1), ((1, 1), x1, y1), ((0, -1), xm, y0), ((0, 1), xm, y1), ((-1, 0), x0, ym), ((1, 0), x1, ym)] {
                        // Outside a `<restricoes>`: only the right, the bottom and their corner.
                        if !free && (dir.0 < 0 || dir.1 < 0) {
                            continue;
                        }
                        // The side handles stay out of the way of the circles.
                        if free && (dir.0 == 0 || dir.1 == 0) {
                            continue;
                        }
                        let hr = Rect::new(x, y, 7.0, 7.0);
                        ui.c.fill_rect(hr.x, hr.y, hr.w, hr.h, &solid(rgba(255, 255, 255, 255)));
                        ui.c.stroke(rrect(hr.x + 0.5, hr.y + 0.5, hr.w - 1.0, hr.h - 1.0, 0.0), &solid(accent), 1.0);
                        handles.push((dir, Rect::new(hr.x - 3.0, hr.y - 3.0, hr.w + 6.0, hr.h + 6.0)));
                    }
                }
                for &(slot, (cx, cy), on) in &circles {
                    let hover = (p.0 - cx).hypot(p.1 - cy) < 7.0;
                    let rad = if hover { 6.0 } else { 4.5 };
                    ui.c.fill(circle(cx, cy, rad), &solid(if on { accent } else { rgba(255, 255, 255, 255) }));
                    ui.c.stroke(circle(cx, cy, rad), &solid(accent), 1.5);
                    let _ = slot;
                }
            }
        }
        // The others of the selection: a thinner outline.
        for &k in &self.extra {
            if let Some(er) = rect_of(k) {
                ui.c.stroke(rrect(er.x - 1.5, er.y - 1.5, er.w + 3.0, er.h + 3.0, 2.0), &solid(fade(accent, 170)), 1.0);
            }
        }
        // The right button: the Organize menu, for the component under it (or the selection).
        if over && self.drag.is_none() && ui.unreserved(|ui| ui.right_clicked(body)) {
            if let Some((i, _)) = under {
                if Some(i) != sel && !self.extra.contains(&i) {
                    self.sel = Some(nodes[i].start);
                    self.extra.clear();
                }
            }
            let items = self.organize_items();
            ui.context_menu(p, &items);
        }
        let on_circle = circles.iter().find(|(_, (cx, cy), _)| (p.0 - cx).hypot(p.1 - cy) < 7.0).copied();
        let on_handle = handles.iter().find(|(_, r)| r.contains(p)).copied();
        if on_circle.is_some() || on_handle.is_some() {
            ui.set_cursor(Cursor::Hand);
        }
        // The press.
        if ui.mouse_pressed() && self.drag.is_none() && (over || on_circle.is_some() || on_handle.is_some()) {
            ui.drop_focus();
            let i = sel.unwrap_or(0);
            if let Some((slot, _, on)) = on_circle {
                self.drag = Some(if on { Drag::AnchorPress { node: i, slot, at: p } } else { Drag::Anchor { node: i, slot } });
            } else if let Some((dir, _)) = on_handle {
                let r0 = rect_of(i).unwrap_or_default();
                let m0 = [0, 1, 2, 3].map(|s| margin_of(&nodes[i], s));
                self.drag = Some(Drag::Resize { node: i, dir, at: p, r0, m0 });
            } else {
                let shift = ui.mods().shift;
                match under {
                    // Shift+click: one more (or one less) in the selection.
                    Some((i, _)) if shift && i != 0 && sel.is_some_and(|s| s != 0 && s != i && nodes[s].parent == nodes[i].parent) => {
                        match self.extra.iter().position(|&k| k == i) {
                            Some(k) => {
                                self.extra.remove(k);
                            }
                            None => self.extra.push(i),
                        }
                    }
                    Some((i, _)) => {
                        if !self.extra.contains(&i) {
                            self.extra.clear();
                        }
                        self.sel = Some(nodes[i].start);
                        if i != 0 {
                            self.drag = Some(Drag::Press(i, p));
                        }
                    }
                    None => {
                        self.sel = None;
                        self.extra.clear();
                    }
                }
            }
        }
        match self.drag {
            // A press that moves becomes a move.
            Some(Drag::Press(i, at)) if (p.0 - at.0).abs() + (p.1 - at.1).abs() > 4.0 => {
                self.drag = Some(match self.constraint_parent(i) {
                    Some(_) => {
                        let n = &nodes[i];
                        Drag::Free { node: i, at, r0: rect_of(i).unwrap_or_default(), m0: [0, 1, 2, 3].map(|s| margin_of(n, s)) }
                    }
                    None => Drag::Move(i),
                });
            }
            Some(Drag::AnchorPress { node, slot, at }) if (p.0 - at.0).abs() + (p.1 - at.1).abs() > 4.0 => {
                self.drag = Some(Drag::Anchor { node, slot });
            }
            _ => {}
        }
        match self.drag {
            Some(Drag::Free { node, at, r0, m0, .. }) => self.drag_free(ui, node, at, r0, m0, p),
            Some(Drag::Resize { node, dir, at, r0, m0 }) => self.drag_resize(node, dir, at, r0, m0, p),
            Some(Drag::Anchor { node, slot }) => {
                let target = self.anchor_target(node, slot, p);
                let from = circles.iter().find(|(s, _, _)| *s == slot).map(|c| c.1).unwrap_or(p);
                ui.c.stroke(seg(from.0, from.1, p.0, p.1), &solid(accent), 1.5);
                self.draw_targets(ui, node, slot);
                if let Some(tg) = &target {
                    ui.c.fill(rrect(tg.line.x, tg.line.y, tg.line.w, tg.line.h, 1.0), &solid(rgba(40, 200, 90, 255)));
                }
                if ui.mouse_released() {
                    if let Some(tg) = target {
                        let ch = self.link(node, slot, &tg);
                        self.set_attrs(ch, None);
                    }
                    self.drag = None;
                }
            }
            _ => {}
        }
        if ui.mouse_released() {
            if let Some(Drag::AnchorPress { node, slot, .. }) = self.drag {
                let ch = self.unlink(node, slot);
                self.set_attrs(ch, None);
            }
        }
        // Dragging a component of the palette, or moving one in a container in flow.
        let dragging = matches!(self.drag, Some(Drag::New(_) | Drag::Move(_)));
        let target = if dragging && over { self.drop_at(p, body) } else { None };
        if let Some((_, line, _)) = target {
            ui.c.fill(rrect(line.x, line.y, line.w, line.h, 1.0), &solid(accent));
        }
        if ui.mouse_released() {
            match self.drag {
                Some(Drag::New("segment")) => {
                    // A segment: into the <segmented> under the pointer, after the segment there.
                    let place = self.form.as_ref().and_then(|f| {
                        let nodes = f.nodes();
                        let &(k, _) = f.rects().iter().filter(|(k, r)| r.contains(p) && matches!(nodes[*k].tag.as_str(), "segment" | "segmented")).next_back()?;
                        Some(if nodes[k].tag == "segmented" {
                            Drop { parent: k, index: nodes[k].children.len() }
                        } else {
                            let par = nodes[k].parent.unwrap_or(0);
                            Drop { parent: par, index: nodes[par].children.iter().position(|c| *c == k).map_or(0, |x| x + 1) }
                        })
                    });
                    if let Some(d) = place {
                        self.insert("segment", d, None);
                    }
                    self.drag = None;
                }
                Some(Drag::New(tag)) => {
                    if let Some((d, _, at)) = target {
                        self.insert(tag, d, at);
                    }
                    self.drag = None;
                }
                Some(Drag::Move(i)) => {
                    if let (Some((d, _, at)), Some(f)) = (target, self.form.as_ref()) {
                        if at.is_none() {
                            if let Some(e) = edit::move_node(&self.src, f, i, d) {
                                self.emit(e.text, None, None, Some(e.start));
                            }
                        }
                    }
                    self.drag = None;
                }
                _ => {}
            }
        }
    }

    /// The line of a rule: from the side of the component to its target, with the margin.
    /// The line of a rule, as Android Studio draws it: from the target, the margin as a straight
    /// line with a bar at each end (`|------|`, a fixed size); what is left to the component,
    /// the room the rule takes up or gives (two rules pulling against each other), as a spring.
    fn rule_line(&self, ui: &mut Ui, a: (f32, f32), b: (f32, f32), margin: f32, horizontal: bool) {
        let accent = ui.theme.accent;
        let col = fade(accent, 220);
        let len = if horizontal { (b.0 - a.0).abs() } else { (b.1 - a.1).abs() };
        if len < 2.0 {
            return;
        }
        // From the target (b) toward the component (a).
        let dir = if horizontal { (a.0 - b.0).signum() } else { (a.1 - b.1).signum() };
        let fixed = margin.max(0.0).min(len);
        let at = |d: f32| if horizontal { (b.0 + dir * d, b.1) } else { (b.0, b.1 + dir * d) };
        let bar = |ui: &mut Ui, p: (f32, f32)| {
            let path = if horizontal { seg(p.0, p.1 - 4.0, p.0, p.1 + 4.0) } else { seg(p.0 - 4.0, p.1, p.0 + 4.0, p.1) };
            ui.c.stroke(path, &solid(col), 1.0);
        };
        if fixed >= 1.0 {
            let e = at(fixed);
            ui.c.stroke(seg(b.0, b.1, e.0, e.1), &solid(col), 1.0);
            bar(ui, b);
            bar(ui, e);
        }
        let spring = len - fixed;
        if spring >= 2.0 {
            let s0 = at(fixed);
            let mut pb = PathBuilder::new();
            pb.move_to(s0.0, s0.1);
            let steps = (spring / 6.0).floor().max(1.0) as i32;
            for k in 1..=steps {
                let f = fixed + spring * k as f32 / steps as f32;
                let off = if k == steps { 0.0 } else if k % 2 == 0 { 3.0 } else { -3.0 };
                let (x, y) = at(f);
                pb.line_to(if horizontal { x } else { x + off }, if horizontal { y + off } else { y });
            }
            ui.c.stroke(pb.finish(), &solid(col), 1.0);
        }
        if margin != 0.0 {
            let label = margin.round().to_string();
            let tw = ui.fonts.measure(&label, 10.5, false);
            // On the straight part: the number is that length.
            let (mx, my) = if fixed >= 1.0 { at(fixed / 2.0) } else { ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0) };
            let (lx, ly) = if horizontal { (mx - tw / 2.0, my - 6.0) } else { (mx + 6.0, my + 4.0) };
            ui.c.fill(rrect(lx - 3.0, ly - 10.0, tw + 6.0, 13.0, 3.0), &solid(col));
            ui.fonts.draw(ui.c, &label, lx, ly, 10.5, false, rgba(255, 255, 255, 255));
        }
    }

    /// The sides an anchor can go to, lit while it is dragged.
    fn draw_targets(&self, ui: &mut Ui, i: usize, slot: usize) {
        let Some(f) = &self.form else { return };
        let Some(parent) = f.nodes()[i].parent else { return };
        let a = slot % 2;
        let col = rgba(40, 200, 90, 200);
        for &j in &f.nodes()[parent].children {
            if j == i || matches!(f.nodes()[j].tag.as_str(), "group" | "flow") {
                continue;
            }
            let Some(r) = self.rect(j) else { continue };
            for s in [a, a + 2] {
                let (cx, cy) = match s {
                    0 => (r.x, r.y + r.h / 2.0),
                    1 => (r.x + r.w / 2.0, r.y),
                    2 => (r.x + r.w, r.y + r.h / 2.0),
                    _ => (r.x + r.w / 2.0, r.y + r.h),
                };
                ui.c.stroke(circle(cx, cy, 4.0), &solid(col), 1.5);
            }
        }
        if let Some(c) = self.content_rect(parent) {
            // The padding of the parent: the band between its edge and where its rules start,
            // shaded and with its value (`parent.start` is the inner line, not the window).
            if let Some(o) = self.rect(parent) {
                let pad = padding_of(&f.nodes()[parent]);
                if pad.iter().any(|v| *v > 0.5) {
                    let band = rgba(40, 200, 90, 40);
                    ui.c.fill_rect(o.x, o.y, o.w, c.y - o.y, &solid(band));
                    ui.c.fill_rect(o.x, c.y + c.h, o.w, o.y + o.h - c.y - c.h, &solid(band));
                    ui.c.fill_rect(o.x, c.y, c.x - o.x, c.h, &solid(band));
                    ui.c.fill_rect(c.x + c.w, c.y, o.x + o.w - c.x - c.w, c.h, &solid(band));
                    let same = pad.iter().all(|v| (*v - pad[0]).abs() < 0.5);
                    let label = if same { format!("padding {}", pad[0]) } else { format!("padding {} {} {} {}", pad[1], pad[2], pad[3], pad[0]) };
                    let tw = ui.fonts.measure(&label, 10.0, false);
                    let (lx, ly) = (o.x + o.w - tw - 10.0, o.y + o.h - 16.0);
                    ui.c.fill(rrect(lx - 4.0, ly - 1.0, tw + 8.0, 14.0, 3.0), &solid(rgba(40, 160, 80, 230)));
                    ui.fonts.draw(ui.c, &label, lx, ly + 10.0, 10.0, false, rgba(255, 255, 255, 255));
                }
            }
            ui.c.stroke(rrect(c.x + 0.5, c.y + 0.5, c.w - 1.0, c.h - 1.0, 0.0), &solid(col), 1.0);
        }
    }

    /// The target under the pointer for the anchor of `slot` of `i`.
    fn anchor_target(&self, i: usize, slot: usize, p: (f32, f32)) -> Option<Target> {
        let f = self.form.as_ref()?;
        let parent = f.nodes()[i].parent?;
        let a = slot % 2;
        let c = self.content_rect(parent)?;
        let pa = if a == 0 { p.0 } else { p.1 };
        let mut best: Option<(f32, Target)> = None;
        let mut consider = |d: f32, t: Target| {
            if d < 12.0 && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, t));
            }
        };
        // The edges of the parent.
        for s in [a, a + 2] {
            let e = match s {
                0 => c.x,
                1 => c.y,
                2 => c.x + c.w,
                _ => c.y + c.h,
            };
            let line = if a == 0 { Rect::new(e - 1.0, c.y, 2.0, c.h) } else { Rect::new(c.x, e - 1.0, c.w, 2.0) };
            consider((pa - e).abs(), Target { who: None, side: s, line });
        }
        // The sides of the others (and the guides of this axis).
        for &j in &f.nodes()[parent].children {
            if j == i || matches!(f.nodes()[j].tag.as_str(), "group" | "flow") {
                continue;
            }
            let Some(r) = self.rect(j) else { continue };
            let tag = f.nodes()[j].tag.as_str();
            if tag == "guide" || tag == "barrier" {
                let vertical = r.w < 1.0;
                if vertical != (a == 0) {
                    continue;
                }
                let e = if a == 0 { r.x } else { r.y };
                let line = if a == 0 { Rect::new(e - 1.0, r.y, 2.0, r.h) } else { Rect::new(r.x, e - 1.0, r.w, 2.0) };
                consider((pa - e).abs(), Target { who: Some(j), side: slot % 2, line });
                continue;
            }
            let inside_other = if a == 0 { p.1 >= r.y - 12.0 && p.1 <= r.y + r.h + 12.0 } else { p.0 >= r.x - 12.0 && p.0 <= r.x + r.w + 12.0 };
            if !inside_other {
                continue;
            }
            for s in [a, a + 2] {
                let e = match s {
                    0 => r.x,
                    1 => r.y,
                    2 => r.x + r.w,
                    _ => r.y + r.h,
                };
                let line = if a == 0 { Rect::new(e - 1.0, r.y, 2.0, r.h) } else { Rect::new(r.x, e - 1.0, r.w, 2.0) };
                consider((pa - e).abs() * 0.9, Target { who: Some(j), side: s, line });
            }
        }
        best.map(|b| b.1)
    }

    /// Moving a component in a `<restricoes>`: it snaps to the edges and centers of the parent
    /// and of the others, and its margins (or biases) follow.
    fn drag_free(&mut self, ui: &mut Ui, i: usize, at: (f32, f32), r0: Rect, m0: [f32; 4], p: (f32, f32)) {
        let Some(parent) = self.constraint_parent(i) else { return };
        let mut x = r0.x + p.0 - at.0;
        let mut y = r0.y + p.1 - at.1;
        let accent = ui.theme.accent;
        // The snap: the edges and the center of the parent and of the others.
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        if let Some(c) = self.content_rect(parent) {
            xs.extend([c.x, c.x + c.w / 2.0, c.x + c.w]);
            ys.extend([c.y, c.y + c.h / 2.0, c.y + c.h]);
        }
        let kids = self.form.as_ref().unwrap().nodes()[parent].children.clone();
        for j in kids {
            if j == i {
                continue;
            }
            if let Some(q) = self.rect(j) {
                xs.extend([q.x, q.x + q.w / 2.0, q.x + q.w]);
                ys.extend([q.y, q.y + q.h / 2.0, q.y + q.h]);
            }
        }
        let snap = |v: f32, size: f32, cands: &[f32]| -> (f32, Option<f32>) {
            let mut best: Option<(f32, f32, f32)> = None;
            for &c in cands {
                for (k, off) in [0.0, size / 2.0, size].into_iter().enumerate() {
                    let d = (v + off - c).abs();
                    if d < SNAP && best.is_none_or(|b| d < b.0) {
                        best = Some((d, c - off, c));
                    }
                    let _ = k;
                }
            }
            match best {
                Some((_, nv, line)) => (nv, Some(line)),
                None => (v, None),
            }
        };
        let (sx, lx) = snap(x, r0.w, &xs);
        let (sy, ly) = snap(y, r0.h, &ys);
        x = sx;
        y = sy;
        let c = self.content_rect(parent).unwrap_or_default();
        if let Some(l) = lx {
            ui.c.fill_rect(l - 0.5, c.y, 1.0, c.h, &solid(rgba(230, 60, 140, 200)));
        }
        if let Some(l) = ly {
            ui.c.fill_rect(c.x, l - 0.5, c.w, 1.0, &solid(rgba(230, 60, 140, 200)));
        }
        ui.c.stroke(rrect(x + 0.5, y + 0.5, r0.w - 1.0, r0.h - 1.0, 2.0), &solid(accent), 1.0);
        let mut ch = Vec::new();
        self.place(i, 0, x, r0.w, m0, &mut ch);
        self.place(i, 1, y, r0.h, m0, &mut ch);
        let start = self.form.as_ref().unwrap().nodes()[i].start;
        self.set_attrs(ch, Some((start, "mover".into())));
    }

    /// A handle of the size: the width and the height become numbers; the left and top handles
    /// also move the start (like a drag).
    fn drag_resize(&mut self, i: usize, dir: (i8, i8), at: (f32, f32), r0: Rect, m0: [f32; 4], p: (f32, f32)) {
        let dx = p.0 - at.0;
        let dy = p.1 - at.1;
        let mut ch = Vec::new();
        let free = self.constraint_parent(i).is_some();
        if dir.0 != 0 {
            let w = (r0.w + dir.0 as f32 * dx).round().max(8.0);
            ch.push((i, "width", w.to_string()));
            if dir.0 < 0 && free {
                self.place(i, 0, r0.x + r0.w - w, w, m0, &mut ch);
            }
        }
        if dir.1 != 0 {
            let h = (r0.h + dir.1 as f32 * dy).round().max(8.0);
            ch.push((i, "height", h.to_string()));
            if dir.1 < 0 && free {
                self.place(i, 1, r0.y + r0.h - h, h, m0, &mut ch);
            }
        }
        let start = self.form.as_ref().unwrap().nodes()[i].start;
        self.set_attrs(ch, Some((start, "size".into())));
    }

    /// Where something dropped at `p` goes, the line that shows it and, in a `<restricoes>`, the
    /// point where it goes.
    fn drop_at(&self, p: (f32, f32), body: Rect) -> Option<(Drop, Rect, Option<(f32, f32)>)> {
        let f = self.form.as_ref()?;
        let rects = f.rects();
        let nodes = f.nodes();
        // The deepest container under the pointer that is a `<restricoes>`: the new one goes
        // where it is dropped.
        if let Some(&(hit, hr)) = rects.iter().filter(|(k, r)| r.contains(p) && nodes[*k].tag == "constraints").next_back() {
            let deeper = rects.iter().filter(|(k, r)| r.contains(p) && is_container(&nodes[*k].tag) && edit::within(f, *k, hit) && *k != hit).next_back();
            if deeper.is_none() {
                return Some((Drop { parent: hit, index: nodes[hit].children.len() }, Rect::new(p.0 - 1.0, hr.y, 2.0, 0.0), Some(p)));
            }
        }
        // The deepest component under the pointer (the rects come from the outer to the inner).
        let Some(&(hit, hr)) = rects.iter().filter(|(_, r)| r.contains(p)).next_back() else {
            // The empty part of the window, below what is there: the end of the screen.
            let kids = &nodes[0].children;
            let last = kids.last().and_then(|c| rects.iter().find(|(k, _)| k == c)).map(|(_, r)| *r);
            let line = match last {
                Some(l) => Rect::new(l.x, l.y + l.h + 1.0, l.w.max(40.0), 2.0),
                None => Rect::new(body.x + 20.0, body.y + 20.0, body.w - 40.0, 2.0),
            };
            return Some((Drop { parent: 0, index: kids.len() }, line, None));
        };
        let horiz = |i: usize| matches!(nodes[i].tag.as_str(), "row" | "grid");
        let rect_of = |i: usize| rects.iter().find(|(k, _)| *k == i).map(|(_, r)| *r);
        if is_container(&nodes[hit].tag) && !matches!(nodes[hit].tag.as_str(), "tabs" | "segmented") {
            let kids = &nodes[hit].children;
            if kids.is_empty() {
                return Some((Drop { parent: hit, index: 0 }, Rect::new(hr.x, hr.y, hr.w, 2.0), None));
            }
            for (k, &c) in kids.iter().enumerate() {
                let Some(cr) = rect_of(c) else { continue };
                let before = if horiz(hit) { p.1 < cr.y + cr.h && p.0 < cr.x + cr.w / 2.0 } else { p.1 < cr.y + cr.h / 2.0 };
                if before {
                    let line = if horiz(hit) { Rect::new(cr.x - 3.0, cr.y, 2.0, cr.h) } else { Rect::new(cr.x, cr.y - 3.0, cr.w.max(40.0), 2.0) };
                    return Some((Drop { parent: hit, index: k }, line, None));
                }
            }
            let last = rect_of(*kids.last()?)?;
            let line = if horiz(hit) { Rect::new(last.x + last.w + 1.0, last.y, 2.0, last.h) } else { Rect::new(last.x, last.y + last.h + 1.0, last.w.max(40.0), 2.0) };
            return Some((Drop { parent: hit, index: kids.len() }, line, None));
        }
        let parent = nodes[hit].parent?;
        let pos = nodes[parent].children.iter().position(|c| *c == hit)?;
        let after = if horiz(parent) { p.0 > hr.x + hr.w / 2.0 } else { p.1 > hr.y + hr.h / 2.0 };
        let line = match (horiz(parent), after) {
            (true, false) => Rect::new(hr.x - 3.0, hr.y, 2.0, hr.h),
            (true, true) => Rect::new(hr.x + hr.w + 1.0, hr.y, 2.0, hr.h),
            (false, false) => Rect::new(hr.x, hr.y - 3.0, hr.w.max(40.0), 2.0),
            (false, true) => Rect::new(hr.x, hr.y + hr.h + 1.0, hr.w.max(40.0), 2.0),
        };
        Some((Drop { parent, index: pos + after as usize }, line, None))
    }

    // ---- the attributes ----

    /// The box of the rules (as in Android Studio): the four anchors, their margins, the biases
    /// and the mode of the width and the height. Gives its height.
    fn rules_box(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, i: usize) -> f32 {
        let t = ui.theme.clone();
        let accent = t.accent;
        let n = self.form.as_ref().unwrap().nodes()[i].clone();
        let size = 150.0;
        let bx = x + (w - size) / 2.0;
        let b = Rect::new(bx, y, size, size);
        ui.c.stroke(rrect(b.x + 0.5, b.y + 0.5, b.w - 1.0, b.h - 1.0, 4.0), &solid(t.separator), 1.0);
        let inner = Rect::new(b.x + 45.0, b.y + 50.0, 60.0, 50.0);
        ui.c.fill(rrect(inner.x, inner.y, inner.w, inner.h, 3.0), &solid(if t.dark { rgba(60, 60, 66, 255) } else { rgba(240, 240, 244, 255) }));
        ui.c.stroke(rrect(inner.x + 0.5, inner.y + 0.5, inner.w - 1.0, inner.h - 1.0, 3.0), &solid(accent), 1.0);
        let mid = [(inner.x, inner.y + inner.h / 2.0), (inner.x + inner.w / 2.0, inner.y), (inner.x + inner.w, inner.y + inner.h / 2.0), (inner.x + inner.w / 2.0, inner.y + inner.h)];
        let outer = [(b.x + 6.0, mid[0].1), (mid[1].0, b.y + 6.0), (b.x + b.w - 6.0, mid[2].1), (mid[3].0, b.y + b.h - 6.0)];
        let mut toggle = None;
        let mut margin_edit: Option<(usize, String)> = None;
        // The mode of the width is changed on the whole line across the box (the springs too),
        // and the one of the height on the line down; not on the circles.
        let p = ui.pointer();
        let near_circle = mid.iter().any(|&(cx, cy)| (p.0 - cx).abs() <= 8.0 && (p.1 - cy).abs() <= 8.0);
        let bands = [Rect::new(b.x + 2.0, mid[0].1 - 7.0, b.w - 4.0, 14.0), Rect::new(mid[1].0 - 7.0, b.y + 2.0, 14.0, b.h - 4.0)];
        let band_on = |a: usize| bands[a].contains(p) && !near_circle && !(a == 1 && bands[0].contains(p) && !inner.contains(p));
        for slot in 0..4 {
            let on = anchor_of(&n, slot).is_some();
            let (cx, cy) = mid[slot];
            if on {
                let (ox, oy) = outer[slot];
                let w = if band_on(slot % 2) { 2.0 } else { 1.0 };
                spring(ui, (cx, cy), (ox, oy), slot % 2 == 0, fade(accent, 220), w);
                // The margin, editable.
                let key = format!("margin-{}", SIDE[slot]);
                let fr = match slot {
                    0 => Rect::new(b.x + 8.0, cy - 24.0, 34.0, 20.0),
                    1 => Rect::new(cx + 6.0, b.y + 14.0, 34.0, 20.0),
                    2 => Rect::new(b.x + b.w - 42.0, cy - 24.0, 34.0, 20.0),
                    _ => Rect::new(cx + 6.0, b.y + b.h - 34.0, 34.0, 20.0),
                };
                let v = self.fields.entry(format!("#{key}")).or_insert_with(|| margin_of(&n, slot).round().to_string());
                let mut changed = false;
                ui.push_id(("margin", slot, n.start), |ui| {
                    ui.area(fr, |ui| {
                        changed = ui.text_field(v, fr.w);
                    });
                });
                if changed {
                    margin_edit = Some((slot, v.clone()));
                }
            }
            let hit = ui.hit(Rect::new(cx - 7.0, cy - 7.0, 14.0, 14.0));
            ui.c.fill(circle(cx, cy, if hit.hover { 6.0 } else { 5.0 }), &solid(if on { accent } else { rgba(255, 255, 255, 255) }));
            ui.c.stroke(circle(cx, cy, 5.0), &solid(accent), 1.5);
            if hit.hover {
                ui.set_cursor(Cursor::Hand);
                ui.tooltip(Rect::new(cx - 7.0, cy - 7.0, 14.0, 14.0), if on { tr!("Tirar a regra") } else { tr!("Prender no pai") });
            }
            if hit.clicked {
                toggle = Some((slot, on));
            }
        }
        // The mode of the width (across) and of the height (down), inside: a click changes it.
        let mode_of = |k: &str| match n.attr(k).map(str::trim) {
            Some("match") => 2,
            Some("wrap") | None => 1,
            Some("fill" | "*") => 3,
            Some(_) => 0,
        };
        let mut mode_change = None;
        for (a, key) in [(0, "width"), (1, "height")] {
            let m = mode_of(key);
            let r = if a == 0 { Rect::new(inner.x + 6.0, inner.y + inner.h / 2.0 - 6.0, inner.w - 12.0, 12.0) } else { Rect::new(inner.x + inner.w / 2.0 - 6.0, inner.y + 5.0, 12.0, inner.h - 10.0) };
            let hit = ui.hit(bands[a]);
            let hover = hit.hover && band_on(a);
            let col = if hover { accent } else { t.text_dim };
            self.mode_symbol(ui, r, a == 0, m, col, if hover { 2.0 } else { 1.2 });
            if hover {
                ui.set_cursor(Cursor::Hand);
                let name = [tr!("fixo"), tr!("do conteúdo"), tr!("de uma regra à outra"), tr!("preenche o pai")][m];
                ui.tooltip(bands[a], &tr!("{}: {} (clique para trocar)", key, name));
            }
            if hit.clicked && band_on(a) {
                mode_change = Some((key, m));
            }
        }
        let mut h = size + 8.0;
        // The biases, when held between two.
        let mut bias_change = None;
        for a in 0..2 {
            if anchor_of(&n, a).is_some() && anchor_of(&n, a + 2).is_some() {
                let key = if a == 0 { "bias-h" } else { "bias-v" };
                let mut v = num(&n, key).unwrap_or(0.5);
                let mut changed = false;
                let name = if a == 0 { tr!("Viés horizontal") } else { tr!("Viés vertical") };
                // The name and the value above, the slider the whole width below: the marks
                // (0, 25, 50, 75, 100%) hold the thumb, so the middle is easy to hit.
                let label = format!("{}: {}%", name, (v * 100.0).round());
                ui.fonts.draw(ui.c, &label, x + 14.0, y + h + 13.0, 12.0, false, t.text);
                ui.area(Rect::new(x + 6.0, y + h + 18.0, w - 12.0, 42.0), |ui| {
                    let ticks = crate::ui::Ticks { count: 5, labels: &[(0.0, "0"), (0.25, "25"), (0.5, "50"), (0.75, "75"), (1.0, "100")], snap: false };
                    changed = ui.slider_ticks(&mut v, 0.0, 1.0, w - 12.0, &ticks, true);
                });
                if changed {
                    bias_change = Some((key, bias_detent(v)));
                }
                h += 62.0;
            }
        }
        let start = n.start;
        if let Some((slot, on)) = toggle {
            let ch = if on {
                self.unlink(i, slot)
            } else {
                self.link(i, slot, &Target { who: None, side: slot, line: Rect::default() })
            };
            self.set_attrs(ch, None);
        }
        if let Some((slot, v)) = margin_edit {
            let key = ["margin-start", "margin-top", "margin-end", "margin-bottom"][slot];
            let v = v.trim().to_string();
            if v.is_empty() || v.parse::<f32>().is_ok() {
                self.set_attrs(vec![(i, key, v)], Some((start, key.to_string())));
                self.fields_for = self.sel;
            }
        }
        if let Some((key, m)) = mode_change {
            let r = self.rect(i).unwrap_or_default();
            let a = if key == "width" { 0 } else { 1 };
            let both = anchor_of(&n, a).is_some() && anchor_of(&n, a + 2).is_some();
            // fixo → conteudo → restricao (only between two anchors) → fixo.
            let next = match m {
                0 => "wrap".to_string(),
                1 if both => "match".to_string(),
                _ => (if a == 0 { r.w } else { r.h }).round().max(8.0).to_string(),
            };
            self.set_attrs(vec![(i, key, next)], None);
        }
        if let Some((key, v)) = bias_change {
            self.set_attrs(vec![(i, key, format!("{:.2}", v))], Some((start, key.to_string())));
        }
        h
    }

    /// The symbol of a mode of size: a bar (fixed), arrows to the inside (content), a spring
    /// (between the rules), arrows to the outside (fills).
    fn mode_symbol(&self, ui: &mut Ui, r: Rect, horizontal: bool, mode: usize, col: crate::paint::Color, lw: f32) {
        let (a, b, c) = if horizontal { ((r.x, r.y + r.h / 2.0), (r.x + r.w, r.y + r.h / 2.0), r.h / 2.0) } else { ((r.x + r.w / 2.0, r.y), (r.x + r.w / 2.0, r.y + r.h), r.w / 2.0) };
        let p = solid(col);
        match mode {
            0 => {
                ui.c.stroke(seg(a.0, a.1, b.0, b.1), &p, lw);
                if horizontal {
                    ui.c.stroke(seg(a.0, a.1 - c, a.0, a.1 + c), &p, lw);
                    ui.c.stroke(seg(b.0, b.1 - c, b.0, b.1 + c), &p, lw);
                } else {
                    ui.c.stroke(seg(a.0 - c, a.1, a.0 + c, a.1), &p, lw);
                    ui.c.stroke(seg(b.0 - c, b.1, b.0 + c, b.1), &p, lw);
                }
            }
            2 => {
                let mut pb = PathBuilder::new();
                pb.move_to(a.0, a.1);
                let len = if horizontal { b.0 - a.0 } else { b.1 - a.1 };
                let steps = 8;
                for k in 1..=steps {
                    let f = k as f32 / steps as f32;
                    let off = if k == steps { 0.0 } else if k % 2 == 0 { c * 0.8 } else { -c * 0.8 };
                    if horizontal {
                        pb.line_to(a.0 + len * f, a.1 + off);
                    } else {
                        pb.line_to(a.0 + off, a.1 + len * f);
                    }
                }
                ui.c.stroke(pb.finish(), &p, lw);
            }
            _ => {
                // Two chevrons: in (content) or out (fills).
                let inward = mode == 1;
                let k = c * 0.9;
                // A point by its place along the axis and across it.
                let pt = |along: f32, across: f32| if horizontal { (along, a.1 + across) } else { (a.0 + across, along) };
                let (s0, s1) = if horizontal { (a.0, b.0) } else { (a.1, b.1) };
                for (end, dir) in [(s0, 1.0f32), (s1, -1.0f32)] {
                    let d = if inward { dir } else { -dir };
                    let tip = if inward { end + dir * 2.0 * k } else { end };
                    let (tx, ty) = pt(tip, 0.0);
                    let (ax, ay) = pt(tip - d * k, -k);
                    let (bx, by) = pt(tip - d * k, k);
                    ui.c.stroke(seg(ax, ay, tx, ty), &p, lw);
                    ui.c.stroke(seg(bx, by, tx, ty), &p, lw);
                }
                ui.c.stroke(seg(a.0, a.1, b.0, b.1), &p, lw);
            }
        }
    }

    fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        let t = ui.theme.clone();
        ui.c.fill_rect(r.x, r.y, r.w, r.h, &solid(t.list_bg));
        ui.c.fill_rect(r.x, r.y, 1.0, r.h, &solid(t.separator));
        let sel = self.sel_index().or(self.form.as_ref().map(|_| 0));
        let Some(i) = sel else { return };
        let Some(f) = self.form.as_ref() else { return };
        if is_menu_part(f, i) {
            return self.menu_inspector(ui, r, i);
        }
        let n = f.written(i);
        let in_constraint = self.constraint_parent(i).is_some();
        let own: &[&str] = TAGS.iter().find(|(tg, _)| *tg == n.tag).map_or(&[], |(_, a)| a);
        let filter = self.filter.to_lowercase();
        let keep = |k: &&str| filter.is_empty() || k.contains(&filter);
        let mut main: Vec<&str> = own.iter().chain(COMMON.iter()).copied().filter(|k| !(n.tag == "screen" && matches!(*k, "visible" | "enabled" | "tooltip"))).filter(keep).collect();
        // Once each (the screen has its own width and height).
        let mut seen = std::collections::HashSet::new();
        main.retain(|k| seen.insert(*k));
        let mut seen = main.clone();
        let layout: Vec<&str> = LAYOUT
            .iter()
            .copied()
            .filter(|k| {
                if seen.contains(k) {
                    return false;
                }
                seen.push(k);
                // The anchors only in a `<restricoes>`; the others only when they are in use.
                let anchor = matches!(*k, "top" | "bottom" | "start" | "end" | "left" | "right" | "baseline" | "bias-h" | "bias-v" | "chain-h" | "chain-v" | "circle" | "radius" | "angle") || k.starts_with("gone-margin");
                (in_constraint || !anchor) && (!matches!(*k, "left" | "right" | "margin-left" | "margin-right" | "padding-left" | "padding-right") || n.attr(k).is_some())
            })
            .filter(keep)
            .collect();
        if self.fields_for != Some(n.start) {
            self.fields = main.iter().chain(layout.iter()).map(|k| (k.to_string(), n.attr(k).unwrap_or("").to_string())).collect();
            self.fields_for = Some(n.start);
        }
        let lw = 112.0;
        let mut change = None;
        let mut delete = false;
        let mut off = self.insp_scroll;
        let content = self.insp_h;
        let inner_w = r.w - 32.0;
        let mut used = 0.0;
        let mut rules_h = 0.0;
        let area = Rect::new(r.x + 1.0, r.y, r.w - 1.0, r.h);
        let mut box_at = None;
        ui.scroll_view(area, &mut off, content, |ui| {
            let (x0, y0) = ui.cursor();
            ui.area_size(Rect::new(x0 + 15.0, y0 + 14.0, inner_w, 0.0), |ui| {
                ui.heading(&format!("<{}>", n.tag));
                ui.small(&tr!("Linha {} do arquivo", n.line));
                ui.space(6.0);
                if in_constraint {
                    let (bx, by) = ui.cursor();
                    box_at = Some((bx, by));
                    ui.alloc(inner_w, self.rules_h_last);
                    ui.space(4.0);
                }
                ui.search_field(&mut self.filter, tr!("Buscar atributo"), inner_w);
                ui.space(6.0);
                ui.push_id(n.start, |ui| {
                    for (title, keys) in [(tr!("Atributos"), &main), (tr!("Disposição"), &layout)] {
                        if keys.is_empty() {
                            continue;
                        }
                        ui.label_ex(&title.to_uppercase(), 10.5, true, t.text_dim);
                        for k in keys.iter() {
                            let v = self.fields.entry(k.to_string()).or_default();
                            let fw = inner_w - lw - 12.0;
                            ui.form_row(k, lw, |ui| match crate::form::choices(&n.tag, k) {
                                // Only these values: a list to choose from ("—": not written,
                                // the default). A value of the file that is not on the list
                                // stays on it, to be seen.
                                Some(crate::form::Choices::Closed(vals)) => {
                                    let mut names: Vec<String> = std::iter::once("—".to_string()).chain(vals.iter().map(|s| s.to_string())).collect();
                                    let cur = v.trim().to_string();
                                    if !cur.is_empty() && !vals.contains(&cur.as_str()) {
                                        names.push(cur.clone());
                                    }
                                    let mut pick = if cur.is_empty() { 0 } else { names.iter().position(|o| *o == cur).unwrap_or(0) };
                                    if ui.popup(&mut pick, &names, fw) {
                                        *v = if pick == 0 { String::new() } else { names[pick].clone() };
                                        change = Some((k.to_string(), v.clone()));
                                    }
                                }
                                // These or another typed: the field, and the list beside it.
                                Some(crate::form::Choices::Open(vals)) => {
                                    ui.horizontal(|ui| {
                                        ui.spacing(4.0);
                                        if ui.text_field(v, fw - 34.0) {
                                            change = Some((k.to_string(), v.clone()));
                                        }
                                        let names: Vec<String> = std::iter::once(String::new()).chain(vals.iter().map(|s| s.to_string())).collect();
                                        let mut pick = 0;
                                        if ui.popup(&mut pick, &names, 30.0) && pick > 0 {
                                            *v = names[pick].clone();
                                            change = Some((k.to_string(), v.clone()));
                                        }
                                    });
                                }
                                None => {
                                    if ui.text_field(v, fw) {
                                        change = Some((k.to_string(), v.clone()));
                                    }
                                }
                            });
                        }
                        ui.space(6.0);
                    }
                });
                if i != 0 {
                    ui.space(6.0);
                    if ui.button(tr!("Apagar")) {
                        delete = true;
                    }
                }
                ui.space(14.0);
            });
            if let Some((bx, by)) = box_at {
                rules_h = self.rules_box(ui, bx, by, inner_w, i);
            }
            used = ui.cursor().1 - y0;
        });
        let used = used.max(0.0) + 0.0;
        let _ = used;
        self.insp_scroll = off;
        if in_constraint && (rules_h - self.rules_h_last).abs() > 0.5 {
            self.rules_h_last = rules_h;
            ui.redraw = true;
        }
        // The height of the content: the scroll view gives it by the alloc of the area.
        let ch = self.measure_inspector(&main, &layout, in_constraint, i != 0);
        if (ch - self.insp_h).abs() > 0.5 {
            self.insp_h = ch;
            ui.redraw = true;
        }
        if let Some((k, v)) = change {
            let start = n.start;
            self.set_attrs(vec![(i, leak(&k), v)], Some((start, k)));
            // The fields stay as typed (the text kept its start).
            self.fields_for = self.sel;
        }
        if delete {
            self.delete_sel();
        }
    }

    /// The height of the attributes panel (for its scroll).
    fn measure_inspector(&self, main: &[&str], layout: &[&str], rules: bool, delete: bool) -> f32 {
        let row = 30.0;
        let mut h = 14.0 + 18.0 + 15.0 + 6.0;
        if rules {
            h += self.rules_h_last + 4.0;
        }
        h += 24.0 + 6.0;
        for keys in [main, layout] {
            if !keys.is_empty() {
                h += 15.0 + keys.len() as f32 * row + 6.0;
            }
        }
        if delete {
            h += 6.0 + 30.0;
        }
        h + 14.0
    }
}

/// The attribute names come from the static lists; the inspector gets them back as `&'static`.
fn leak(k: &str) -> &'static str {
    TAGS.iter().flat_map(|(_, a)| a.iter()).chain(COMMON.iter()).chain(LAYOUT.iter()).copied().find(|a| *a == k).unwrap_or("id")
}

/// The theme of a `look` of a screen (`classic`, `modern`, `modern-dark`), made once.
fn look_theme(look: &str) -> Option<&'static crate::paint::theme::Theme> {
    use crate::paint::theme::{Theme, Variant};
    thread_local! {
        static THEMES: std::cell::RefCell<HashMap<&'static str, &'static Theme>> = Default::default();
    }
    let (key, variant) = match look.trim() {
        "classic" => ("classic", Variant::Claro),
        "modern" => ("modern", Variant::Moderno),
        "modern-dark" => ("modern-dark", Variant::ModernoEscuro),
        _ => return None,
    };
    Some(THEMES.with(|m| *m.borrow_mut().entry(key).or_insert_with(|| Box::leak(Box::new(Theme::new(variant))))))
}
