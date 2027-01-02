//! Glove Forms: telas descritas em XML (`.gform`), desenhadas com os widgets do glove-ui.
//!
//! ```xml
//! <tela titulo="Cadastro" margem="20">
//!   <grade colunas="2" largura-rotulo="90">
//!     <rotulo texto="Nome:"/>  <campo id="nome" largura="220"/>
//!     <rotulo texto="Plano:"/> <menu id="plano" itens="Grátis|Pro"/>
//!   </grade>
//!   <caixa id="avisos" texto="Receber avisos" marcado="sim"/>
//!   <linha><botao id="cancelar" texto="Cancelar"/><botao id="salvar" texto="Salvar" padrao="sim"/></linha>
//! </tela>
//! ```
//!
//! O código fala com a tela pelos ids, no modo imediato do glove-ui:
//!
//! ```ignore
//! form.show(ui);
//! if form.clicked("salvar") { salvar(form.text("nome")); }
//! form.set("aviso", "texto", "Salvo");
//! ```
//!
//! O arquivo é lido uma vez (a árvore fica guardada, com a linha e a coluna de cada tag) e,
//! a cada quadro, `show` a percorre chamando os mesmos widgets que um app escrito à mão
//! chamaria. Sem estilo nenhum, tudo fica com a cara do Glove e segue o tema do usuário.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::{Rect, TextBuffer, Ui};

mod clock;
mod live;
use live::{labels_of, CharMap, Keys};
use glove_paint::Color;

/// Um erro no `.gform`, com o lugar (linha e coluna a partir de 1).
#[derive(Clone, Debug, PartialEq)]
pub struct FormError {
    pub line: u32,
    pub col: u32,
    pub msg: String,
}

impl std::fmt::Display for FormError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)
    }
}

impl std::error::Error for FormError {}

/// As tags que a tela conhece e os atributos próprios de cada uma (os comuns valem para
/// todas: `id`, `visivel`, `ativo`, `dica`, `largura`, `altura`).
pub const TAGS: &[(&str, &[&str])] = &[
    ("screen", &["title", "spacing", "width", "height", "min-width", "min-height", "resizable", "resize", "look"]),
    ("constraints", &["padding"]),
    ("stack", &["gravity"]),
    ("guide", &["orientation", "position"]),
    ("barrier", &["side", "ids"]),
    ("group", &["ids", "visible"]),
    ("flow", &["ids", "wrap", "spacing", "gravity"]),
    ("column", &["spacing", "gravity"]),
    ("row", &["spacing", "gravity"]),
    ("grid", &["columns", "label-width", "spacing"]),
    ("panel", &["title", "spacing"]),
    ("scroll", &["spacing", "direction"]),
    ("tabs", &["selected"]),
    ("tab", &["title", "spacing"]),
    ("label", &["text", "color", "bold", "size"]),
    ("title", &["text", "color"]),
    ("small", &["text", "color"]),
    ("paragraph", &["text"]),
    ("button", &["text", "default", "action", "target", "value", "what", "delay", "open"]),
    ("field", &["value"]),
    ("password", &["value"]),
    ("search", &["value", "placeholder"]),
    ("textarea", &["value"]),
    // The output of a command (ping, a build): monospace, read only; it scrolls, and follows
    // the end while the user does not scroll up. The code fills it (`set_output`).
    ("output", &["value"]),
    ("checkbox", &["text", "checked"]),
    ("radio", &["items", "selected"]),
    ("dropdown", &["items", "selected", "value", "source"]),
    // A row of segments, one of them chosen (the look of the tabs, without the pages: the code
    // shows what goes with each one).
    ("segmented", &["items", "selected"]),
    ("segment", &["text", "value"]),
    ("slider", &["min", "max", "value"]),
    ("list", &["items", "selected", "value", "source"]),
    ("progress", &["value"]),
    ("image", &["src"]),
    ("icon", &["name", "size"]),
    ("charmap", &["range", "font", "cell", "size", "copy"]),
    ("glyph", &["text", "font", "size", "lines"]),
    ("keyboard", &["layout", "target"]),
    ("clock", &["seconds", "numbers"]),
    ("separator", &[]),
    ("spacer", &["size"]),
    // A variant of the screen for a size (the alternative layouts of Android): its `<set>`
    // change attributes of components while the window fits it.
    ("variant", &["min-width", "max-width", "min-height", "max-height"]),
    ("set", &[]),
    // The menus of the app, in the global menu bar of Glove (never drawn in the window): a
    // `<menubar>` right inside `<screen>`, its `<menu>`s (a `<menu>` inside a `<menu>` is a
    // submenu), their `<item>`s and `<separator/>`s. The order of the file is the order shown.
    ("menubar", &[]),
    ("menu", &["title", "role"]),
    // The style of the screen: a small CSS (`formcss`), right inside `<screen>`: in a file of
    // its own (`src`, from the folder of the screen) or as the text of the tag.
    ("style", &["src"]),
    ("item", &["text", "shortcut", "checked", "action", "target", "value", "what", "delay", "open"]),
];

/// The tags of the menus: the attributes of the layout do not go in them.
pub const MENU_TAGS: &[&str] = &["menubar", "menu", "item"];

/// The common attributes a menu, an item or a separator of a menu take.
const MENU_COMMON: &[&str] = &["id", "visible", "enabled"];

pub const COMMON: &[&str] = &["id", "visible", "enabled", "tooltip", "width", "height", "class"];

pub const CONTAINERS: &[&str] = &["screen", "column", "row", "grid", "panel", "scroll", "tabs", "tab", "segmented", "constraints", "stack", "variant", "menubar", "menu"];

/// The values an attribute takes, for a list to choose from (the designer) and the completion
/// of an editor: `Closed`, only these; `Open`, these or another typed (a number, a percent, a
/// color of its own).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choices {
    Closed(&'static [&'static str]),
    Open(&'static [&'static str]),
}

impl Choices {
    pub fn values(self) -> &'static [&'static str] {
        match self {
            Choices::Closed(v) | Choices::Open(v) => v,
        }
    }
}

/// The values of `attr` in a `<tag>` (English names, as the files are written); None: a free
/// text or a number (a title, an id, a margin).
pub fn choices(tag: &str, attr: &str) -> Option<Choices> {
    const YES_NO: &[&str] = &["yes", "no"];
    const ALIGN: &[&str] = &["start", "end", "top", "bottom", "center", "center-h", "center-v", "stretch", "stretch-h", "stretch-v"];
    Some(match attr {
        // Open: a binding goes there too (`enabled="@map"`, `checked="@modes=1"`).
        "enabled" | "checked" => Choices::Open(YES_NO),
        "bold" | "default" | "resizable" => Choices::Closed(YES_NO),
        "wrap" if tag == "flow" => Choices::Closed(YES_NO),
        "visible" => Choices::Open(&["yes", "invisible", "gone"]),
        "resize" => Choices::Closed(&["layout", "scale"]),
        "chain-h" | "chain-v" => Choices::Closed(&["spread", "spread-inside", "packed"]),
        "orientation" | "direction" => Choices::Closed(&["vertical", "horizontal"]),
        "side" => Choices::Closed(&["start", "end", "top", "bottom"]),
        "role" => Choices::Closed(&["app", "window"]),
        "look" => Choices::Closed(&["classic", "modern", "modern-dark"]),
        "action" => Choices::Closed(&["copy", "clear", "select", "type", "close", "screenshot"]),
        // The picture of `action="screenshot"` (a binding too: `what="@what"`).
        "what" => Choices::Open(&["area", "window", "screen"]),
        "delay" => Choices::Open(&["0", "5", "10"]),
        "open" => Choices::Open(YES_NO),
        "layout" if tag == "keyboard" => Choices::Closed(&["auto", "br", "us"]),
        "lines" | "seconds" | "numbers" => Choices::Closed(YES_NO),
        "copy" if tag == "charmap" => Choices::Closed(&["double", "no"]),
        "source" => Choices::Closed(&["fonts"]),
        // Two of them together are allowed too ("start top").
        "gravity" | "align" => Choices::Open(ALIGN),
        "width" | "height" if tag != "screen" && tag != "variant" => Choices::Open(&["wrap", "fill", "match", "50%"]),
        "color" => Choices::Open(&["theme.accent", "theme.text", "theme.text-dim", "theme.separator"]),
        _ => return None,
    })
}

/// Os atributos de disposição, que valem em todos os componentes (o motor `glove-layout`):
/// as âncoras num `<restricoes>`, os tamanhos, as margens e os recuos.
pub const LAYOUT: &[&str] = &[
    "top", "bottom", "start", "end", "left", "right", "baseline",
    "margin", "margin-h", "margin-v", "margin-top", "margin-bottom", "margin-start", "margin-end", "margin-left", "margin-right",
    "padding", "padding-h", "padding-v", "padding-top", "padding-bottom", "padding-start", "padding-end", "padding-left", "padding-right",
    "gone-margin-top", "gone-margin-bottom", "gone-margin-start", "gone-margin-end",
    "bias-h", "bias-v", "chain-h", "chain-v", "weight", "weight-h", "weight-v", "ratio",
    "min-width", "max-width", "min-height", "max-height", "align", "circle", "radius", "angle",
];

/// Um nó da tela: a tag, os atributos (na ordem do arquivo) e os filhos.
#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<usize>,
    /// Onde a tag começa no texto: linha e coluna (a partir de 1) e o byte.
    pub line: u32,
    pub col: u32,
    pub start: usize,
    /// O byte logo depois do fim do nó (o `/>` ou o `</tag>`): o nó inteiro é `start..end`.
    pub end: usize,
    /// Onde está, no texto, o valor de cada atributo (sem as aspas), na ordem de `attrs`.
    pub values: Vec<std::ops::Range<usize>>,
    /// Onde um atributo novo entra na tag de abertura (antes do `>` ou do `/>`).
    pub attr_at: usize,
    /// Onde um filho novo entra no fim de um contêiner (antes do `</tag>`); sem filhos e
    /// fechado com `/>`, o próprio `/>` (o desenhador o troca por `>…</tag>`).
    pub inner_end: usize,
    /// O contêiner do nó (a tela não tem).
    pub parent: Option<usize>,
}

impl Node {
    /// O valor de um atributo.
    /// The value of an attribute, by its English name (a Portuguese alias also works).
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.get(&glove_layout::vocab::attr(k))
    }
}

impl Node {
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn yes(&self, k: &str, default: bool) -> bool {
        match self.get(k) {
            Some(v) => matches!(v, "yes" | "true" | "1" | "sim"),
            None => default,
        }
    }
    fn num(&self, k: &str) -> Option<f32> {
        self.get(k).and_then(|v| v.trim().parse().ok())
    }
}

/// O estado de um componente com id (o que o usuário muda).
#[derive(Debug)]
enum State {
    Text(String),
    Out(Output),
    Buf(TextBuffer),
    Bool(bool),
    Num(f32),
    Index(usize),
    Pick(Option<usize>),
    Chars(CharMap),
    Keys(Keys),
}

/// What an `<output>` holds: its text, where it is scrolled, whether it follows the end, and
/// the length drawn last (a longer text draws the whole frame).
#[derive(Debug)]
struct Output {
    text: String,
    scroll: f32,
    follow: bool,
    drawn: usize,
}

thread_local! {
    /// The monospace font of the `<output>`s (none: the font of the interface).
    static MONO: Option<glove_paint::Fonts> = glove_paint::Fonts::load_mono();
}

/// O que aconteceu num componente neste quadro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Clicked,
    Changed,
}

/// Uma tela carregada de um `.gform`.
pub struct Form {
    nodes: Vec<Node>,
    ids: HashMap<String, usize>,
    state: HashMap<usize, State>,
    /// O tamanho que o conteúdo de um contêiner usou no quadro anterior (o painel desenha a
    /// moldura antes do conteúdo, e a rolagem precisa da altura dele).
    sizes: HashMap<usize, (f32, f32)>,
    scroll: HashMap<usize, f32>,
    events: Vec<(usize, EventKind)>,
    /// O modo do desenhador: guarda a área de cada nó desenhado no quadro (`rects`).
    design: bool,
    rects: Vec<(usize, Rect)>,
    /// A árvore do motor de disposição (o `<restricoes>` e as `<camadas>`), com os índices de
    /// `nodes`, e o que ele não entendeu no arquivo.
    engine: glove_layout::Layout,
    build_problems: Vec<glove_layout::build::BuildProblem>,
    /// Os avisos das regras do último quadro (ciclos, componentes sem âncora).
    layout_problems: Vec<glove_layout::Problem>,
    /// O tamanho que o motor deu ao nó sendo desenhado (o componente o usa em vez do dele), e o
    /// do próximo nó a desenhar.
    force: Option<(f32, f32)>,
    pending: Option<(f32, f32)>,
    /// O tamanho que cada filho de um `<restricoes>` usou no quadro anterior (a medida dos
    /// componentes que o motor não sabe medir sozinho).
    drawn: HashMap<usize, (f32, f32)>,
    /// O recuo de baixo da tela (o `altura="preencher"` vai até ele).
    bottom_pad: f32,
    /// A altura da área da tela (o desenhador, numa prévia menor que a janela) e onde ela começa.
    fill_h: Option<f32>,
    top_y: f32,
    /// The `<variant>` nodes (not among the children of the screen: they are not drawn) and
    /// the attributes of every node as the file has them (a variant changes a copy).
    variants: Vec<usize>,
    base: Vec<Vec<(String, String)>>,
    /// The variants that hold now (their indices in `variants`).
    active: Vec<usize>,
    /// The `<menubar>` (not among the children of the screen: it is not drawn in the window).
    menubar: Option<usize>,
    /// The rules of the `<style>`s (none: the look of glove-ui).
    sheet: crate::formcss::Sheet,
    /// Where the `src` of a `<style>` is looked for: the folder of the screen, and the files
    /// the program carries inside (`parse_with`), by the `src` as written.
    style_dir: Option<PathBuf>,
    style_built_in: Vec<(String, String)>,
    /// The style files read (the designer reads the screen again when one changes).
    style_files: Vec<PathBuf>,
    /// The first button with `default="yes"` drawn in this frame (Enter clicks it).
    default_drawn: Option<usize>,
    /// The pictures of the `<image>`s: the ones the program gives (`set_image`, by id) and
    /// the `src` files read (by path; none: it did not open).
    images: HashMap<String, std::rc::Rc<glove_paint::Pixmap>>,
    /// The sources of the lists and the fonts of the components that draw characters.
    live: live::Sources,
    image_files: HashMap<PathBuf, Option<std::rc::Rc<glove_paint::Pixmap>>>,
    /// Drawing inside the scale of `resize="scale"` (the screen at the size of its file).
    scaled: bool,
}

/// A janela como a `<tela>` a pede.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSpec {
    /// `largura` e `altura`.
    pub size: Option<(f32, f32)>,
    /// `min-largura` e `min-altura`.
    pub min: Option<(f32, f32)>,
    /// `redimensionavel` (sim, sem o atributo).
    pub resizable: bool,
}

/// Os nós da tela como o motor de disposição os lê.
struct Src<'a>(&'a [Node]);

impl glove_layout::build::Source for Src<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn tag(&self, i: usize) -> &str {
        &self.0[i].tag
    }
    fn attr(&self, i: usize, k: &str) -> Option<&str> {
        self.0[i].get(k)
    }
    fn children(&self, i: usize) -> &[usize] {
        &self.0[i].children
    }
}

/// A medida dos componentes para o motor, com as mesmas contas dos widgets do glove-ui.
struct FormMeasure<'a> {
    nodes: &'a [Node],
    sheet: &'a crate::formcss::Sheet,
    fonts: &'a glove_paint::Fonts,
    drawn: &'a HashMap<usize, (f32, f32)>,
}

impl glove_layout::Measure for FormMeasure<'_> {
    fn measure(&mut self, i: usize, max_w: f32) -> (f32, f32) {
        let n = &self.nodes[i];
        let text = n.get("text").unwrap_or("");
        let fixed_w = n.num("width");
        let label = |px: f32, bold: bool| (self.fonts.measure(text, px, bold).ceil(), (px * 1.35).ceil());
        let drawn_h = |d: f32| self.drawn.get(&i).map_or(d, |s| s.1);
        let st = node_style(self.sheet, n, crate::formcss::State::Normal);
        let st_px = st.get("font-size").and_then(|v| crate::formcss::px(v));
        let st_bold = st.get("font-weight").map(|v| v == "bold" || v.parse::<u32>().is_ok_and(|w| w >= 600));
        match n.tag.as_str() {
            "label" => label(st_px.or(n.num("size")).unwrap_or(13.0), st_bold.unwrap_or(n.yes("bold", false))),
            "button" if !st.is_empty() => {
                let px = st_px.unwrap_or(13.0);
                ((self.fonts.measure(text, px, st_bold.unwrap_or(false)) + 28.0).ceil(), (px * 1.9).max(22.0).ceil())
            }
            "title" => label(13.0, true),
            "small" => label(11.0, false),
            "paragraph" => {
                let max = if max_w.is_finite() && max_w > 0.0 { max_w } else { f32::INFINITY };
                let (mut lines, mut widest, mut line) = (0usize, 0.0f32, String::new());
                for word in text.split_whitespace() {
                    let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                    if self.fonts.measure(&test, 12.0, false) > max && !line.is_empty() {
                        widest = widest.max(self.fonts.measure(&line, 12.0, false));
                        lines += 1;
                        line = word.to_string();
                    } else {
                        line = test;
                    }
                }
                if !line.is_empty() {
                    widest = widest.max(self.fonts.measure(&line, 12.0, false));
                    lines += 1;
                }
                (widest.ceil(), lines as f32 * 17.0)
            }
            "button" => ((self.fonts.measure(text, 13.0, false) + 32.0).max(70.0).ceil(), 22.0),
            "field" | "password" | "search" | "dropdown" | "progress" | "slider" => (fixed_w.unwrap_or(match n.tag.as_str() {
                "field" | "password" | "progress" => 200.0,
                _ => 160.0,
            }), drawn_h(22.0)),
            "textarea" | "list" | "output" => (fixed_w.unwrap_or(max_w.min(400.0)), n.num("height").unwrap_or(if n.tag == "textarea" { 120.0 } else { 160.0 })),
            "separator" => (max_w.min(10000.0), 2.0),
            "icon" => {
                let s = n.num("size").unwrap_or(48.0);
                (fixed_w.unwrap_or(s), n.num("height").unwrap_or(s))
            }
            "image" => (fixed_w.unwrap_or(max_w.min(160.0)), n.num("height").unwrap_or(120.0)),
            "charmap" => (fixed_w.unwrap_or(max_w.min(360.0)), n.num("height").unwrap_or(200.0)),
            "glyph" => (fixed_w.unwrap_or(84.0), n.num("height").unwrap_or(84.0)),
            "keyboard" => (fixed_w.unwrap_or(max_w.min(560.0)), n.num("height").unwrap_or(220.0)),
            "clock" => (fixed_w.unwrap_or(216.0), n.num("height").unwrap_or(216.0)),
            "spacer" => {
                let t = n.num("size").unwrap_or(8.0);
                (t, t)
            }
            _ => self.drawn.get(&i).copied().unwrap_or((fixed_w.unwrap_or(max_w.min(200.0)), 22.0)),
        }
    }

    fn baseline(&mut self, i: usize, h: f32) -> f32 {
        let n = &self.nodes[i];
        let st = node_style(self.sheet, n, crate::formcss::State::Normal);
        match n.tag.as_str() {
            "label" => st.get("font-size").and_then(|v| crate::formcss::px(v)).or(n.num("size")).unwrap_or(13.0),
            "title" => 13.0,
            "small" => 11.0,
            "paragraph" => 12.0,
            // Os controles de 22: o texto deles fica em 15.
            _ => h / 2.0 + 4.0,
        }
    }
}

impl Form {
    /// Lê uma tela do texto de um `.gform`. A `<style src>` of it is looked for from the
    /// current folder: with the text of a file, `parse_in` (its folder) or `load`.
    pub fn parse(src: &str) -> Result<Form, FormError> {
        Form::parse_full(src, None, &[])
    }

    /// The screen of the text of a `.gform` that is in `dir` (its `<style src>` are from there).
    pub fn parse_in(src: &str, dir: Option<&Path>) -> Result<Form, FormError> {
        Form::parse_full(src, dir, &[])
    }

    /// The screen of a text the program carries inside, with its style files: `(src, css)`,
    /// the `src` as the `<style>` writes it.
    ///
    /// ```ignore
    /// Form::parse_with(include_str!("../screens/main.gform"), &[("../styles/main.css", include_str!("../styles/main.css"))])
    /// ```
    pub fn parse_with(src: &str, styles: &[(&str, &str)]) -> Result<Form, FormError> {
        Form::parse_full(src, None, styles)
    }

    /// The style files the screen read (`<style src>`), to watch them.
    pub fn style_files(&self) -> &[PathBuf] {
        &self.style_files
    }

    fn parse_full(src: &str, dir: Option<&Path>, built_in: &[(&str, &str)]) -> Result<Form, FormError> {
        let doc = roxmltree::Document::parse(src).map_err(|e| {
            let p = e.pos();
            FormError { line: p.row, col: p.col, msg: e.to_string() }
        })?;
        let mut form = Form {
            nodes: Vec::new(),
            ids: HashMap::new(),
            state: HashMap::new(),
            sizes: HashMap::new(),
            scroll: HashMap::new(),
            default_drawn: None,
            images: HashMap::new(),
            live: Default::default(),
            image_files: HashMap::new(),
            events: Vec::new(),
            design: false,
            rects: Vec::new(),
            engine: glove_layout::Layout::default(),
            build_problems: Vec::new(),
            layout_problems: Vec::new(),
            force: None,
            pending: None,
            drawn: HashMap::new(),
            bottom_pad: 20.0,
            fill_h: None,
            top_y: 0.0,
            variants: Vec::new(),
            base: Vec::new(),
            active: Vec::new(),
            menubar: None,
            sheet: crate::formcss::Sheet::default(),
            style_dir: dir.map(Path::to_path_buf),
            style_built_in: built_in.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            style_files: Vec::new(),
            scaled: false,
        };
        let root = doc.root_element();
        if glove_layout::vocab::tag(root.tag_name().name()) != "screen" {
            let p = doc.text_pos_at(root.range().start);
            return Err(FormError { line: p.row, col: p.col, msg: format!("a raiz é <tela>, não <{}>", root.tag_name().name()) });
        }
        form.read(&doc, root, None, src)?;
        form.base = form.nodes.iter().map(|n| n.attrs.clone()).collect();
        // The ids a <set> points to must exist.
        for &v in &form.variants {
            for &c in &form.nodes[v].children {
                let n = &form.nodes[c];
                if let Some(id) = n.get("id") {
                    if !form.ids.contains_key(id) {
                        return Err(FormError { line: n.line, col: n.col, msg: format!("<set> changes \"{id}\", which is not in the screen") });
                    }
                }
            }
        }
        form.rebuild();
        Ok(form)
    }

    /// Lê uma tela de um arquivo `.gform`.
    pub fn load(path: impl AsRef<Path>) -> Result<Form, FormError> {
        let src = std::fs::read_to_string(path.as_ref()).map_err(|e| FormError { line: 0, col: 0, msg: format!("{}: {e}", path.as_ref().display()) })?;
        Form::parse_in(&src, Some(path.as_ref().parent().unwrap_or(Path::new("."))))
    }

    fn read(&mut self, doc: &roxmltree::Document, n: roxmltree::Node, parent: Option<usize>, src: &str) -> Result<usize, FormError> {
        // The names are kept in English (the Portuguese ones of the first screens are aliases).
        // In the menus, `<menu>` is a menu (outside them, the old Portuguese name of a dropdown).
        let in_menus = parent.is_some_and(|p| matches!(self.nodes[p].tag.as_str(), "menubar" | "menu"));
        let raw = n.tag_name().name();
        let tag = if in_menus && matches!(raw, "menu" | "submenu") { "menu".to_string() } else { glove_layout::vocab::tag(raw).to_string() };
        let start = n.range().start;
        let p = doc.text_pos_at(start);
        let err = |msg: String| FormError { line: p.row, col: p.col, msg };
        let Some((_, own)) = TAGS.iter().find(|(t, _)| *t == tag) else {
            return Err(err(format!("tag desconhecida: <{tag}>")));
        };
        let mut attrs = Vec::new();
        let mut values = Vec::new();
        // O fim da tag de abertura: depois do último atributo (ou do nome), o `>`.
        let mut after = start + 1 + n.tag_name().name().len();
        for a in n.attributes() {
            // The old `margem` of <tela> and <painel> was their padding.
            let k = if matches!(a.name(), "margem" | "margem-h" | "margem-v") && matches!(tag.as_str(), "screen" | "panel") { std::borrow::Cow::Owned(a.name().replacen("margem", "padding", 1)) } else { glove_layout::vocab::attr(a.name()) };
            let k = k.as_ref();
            // A <set> takes the attributes of any component.
            let any = tag == "set" && TAGS.iter().any(|(_, a)| a.contains(&k));
            let menu_part = MENU_TAGS.contains(&tag.as_str()) || (tag == "separator" && in_menus);
            if menu_part && !own.contains(&k) && !MENU_COMMON.contains(&k) {
                return Err(err(format!("<{tag}> of a menu has no attribute \"{k}\" (the menus are in the menu bar of Glove, not in the window)")));
            }
            if !menu_part && !COMMON.contains(&k) && !own.contains(&k) && !LAYOUT.contains(&k) && !any {
                return Err(err(format!("<{tag}> não tem o atributo \"{k}\"")));
            }
            attrs.push((k.to_string(), glove_layout::vocab::value(k, a.value()).into_owned()));
            values.push(a.range_value());
            after = a.range().end;
        }
        let end = n.range().end;
        let gt = src[after..end].find('>').map_or(end, |k| after + k);
        let self_closing = gt > 0 && src.as_bytes()[gt - 1] == b'/';
        let attr_at = if self_closing { gt - 1 } else { gt };
        let attr_at = src[..attr_at].trim_end().len();
        let inner_end = if self_closing { attr_at } else { src[..end].rfind("</").unwrap_or(end) };
        // Where the parts of the menus go (a part out of place would never show, or show wrong).
        let ptag = parent.map(|p| self.nodes[p].tag.clone()).unwrap_or_default();
        match tag.as_str() {
            "menubar" if ptag != "screen" => return Err(err("<menubar> goes right inside <screen>".into())),
            "menubar" if self.menubar.is_some() => return Err(err("a screen has one <menubar>".into())),
            "menu" if !matches!(ptag.as_str(), "menubar" | "menu") => return Err(err("<menu> goes inside <menubar> (or inside another <menu>, as a submenu)".into())),
            "item" if ptag != "menu" => return Err(err("<item> goes inside a <menu> of the <menubar>".into())),
            "style" if ptag != "screen" => return Err(err("<style> goes right inside <screen>".into())),
            _ if ptag == "menubar" && tag != "menu" => return Err(err(format!("only <menu> goes in <menubar>, not <{tag}>"))),
            _ if ptag == "menu" && !matches!(tag.as_str(), "menu" | "item" | "separator") => return Err(err(format!("a <menu> takes <item>, <menu> and <separator/>, not <{tag}>"))),
            _ => {}
        }
        let idx = self.nodes.len();
        self.nodes.push(Node { tag: tag.clone(), attrs, children: Vec::new(), line: p.row, col: p.col, start, end, values, attr_at, inner_end, parent });
        if let Some(id) = self.nodes[idx].get("id").map(str::to_string).filter(|_| tag != "set") {
            if self.ids.insert(id.clone(), idx).is_some() {
                return Err(err(format!("o id \"{id}\" aparece duas vezes")));
            }
        }
        if tag == "style" {
            if n.children().any(|c| c.is_element()) {
                return Err(err("<style> takes the CSS as its text, not components".into()));
            }
            let text: String = n.children().filter(|c| c.is_text()).filter_map(|c| c.text()).collect();
            let sheet = match self.nodes[idx].get("src").map(str::to_string) {
                Some(file) => {
                    if !text.trim().is_empty() {
                        return Err(err("<style src> takes its CSS from the file: the tag stays empty".into()));
                    }
                    let css = if let Some((_, c)) = self.style_built_in.iter().find(|(k, _)| *k == file) {
                        c.clone()
                    } else {
                        let path = self.style_dir.clone().unwrap_or_default().join(&file);
                        let css = std::fs::read_to_string(&path).map_err(|e| err(format!("the style \"{file}\" ({}): {e}", path.display())))?;
                        self.style_files.push(path);
                        css
                    };
                    // An error of the file: its name and its line, at the <style> of the screen.
                    crate::formcss::Sheet::parse(&css).map_err(|e| err(format!("{file}:{}: {}", e.line, e.msg)))?
                }
                None => {
                    // The text is the CSS (the line of an error is the line of the screen).
                    let first = n.children().find(|c| c.is_text()).map_or(p.row, |c| doc.text_pos_at(c.range().start).row);
                    crate::formcss::Sheet::parse(&text).map_err(|e| FormError { line: first + e.line - 1, col: 1, msg: e.msg })?
                }
            };
            self.sheet.extend(sheet);
            return Ok(idx);
        }
        let container = CONTAINERS.contains(&tag.as_str());
        let mut kids = Vec::new();
        for c in n.children() {
            if c.is_element() {
                if !container {
                    return Err(err(format!("<{tag}> não leva componentes dentro")));
                }
                if tag == "segmented" && glove_layout::vocab::tag(c.tag_name().name()) != "segment" {
                    let q = doc.text_pos_at(c.range().start);
                    return Err(FormError { line: q.row, col: q.col, msg: "a <segmented> takes only <segment>s".into() });
                }
                if tag == "tabs" && glove_layout::vocab::tag(c.tag_name().name()) != "tab" {
                    let q = doc.text_pos_at(c.range().start);
                    return Err(FormError { line: q.row, col: q.col, msg: "dentro de <abas> só vai <aba>".into() });
                }
                let ctag = glove_layout::vocab::tag(c.tag_name().name());
                let q = doc.text_pos_at(c.range().start);
                if ctag == "variant" && tag != "screen" {
                    return Err(FormError { line: q.row, col: q.col, msg: "<variant> goes right inside <screen>".into() });
                }
                if (tag == "variant") != (ctag == "set") {
                    return Err(FormError { line: q.row, col: q.col, msg: "<set> goes inside <variant>, and only <set> goes there".into() });
                }
                let k = self.read(doc, c, Some(idx), src)?;
                if ctag == "variant" {
                    self.variants.push(k);
                } else if self.nodes[k].tag == "menubar" {
                    self.menubar = Some(k);
                } else if self.nodes[k].tag == "style" {
                } else {
                    kids.push(k);
                }
            } else if c.is_text() && c.text().is_some_and(|t| !t.trim().is_empty()) {
                return Err(err(format!("texto solto dentro de <{tag}>: use o atributo texto")));
            }
        }
        self.nodes[idx].children = kids;
        self.init_state(idx);
        Ok(idx)
    }

    fn init_state(&mut self, i: usize) {
        let n = &self.nodes[i];
        let s = match n.tag.as_str() {
            "field" | "password" | "search" => State::Text(n.get("value").unwrap_or("").to_string()),
            "textarea" => State::Buf(TextBuffer::new(n.get("value").unwrap_or(""))),
            "output" => State::Out(Output { text: n.get("value").unwrap_or("").to_string(), scroll: 0.0, follow: true, drawn: usize::MAX }),
            "checkbox" => State::Bool(n.yes("checked", false)),
            "item" if n.get("checked").is_some() => State::Bool(n.yes("checked", false)),
            "slider" => State::Num(n.num("value").unwrap_or(n.num("min").unwrap_or(0.0))),
            "radio" | "dropdown" => State::Index(n.num("selected").map(|v| v as usize).or_else(|| Self::item_of_value(n)).unwrap_or(0)),
            "tabs" | "segmented" => State::Index(n.num("selected").map_or(0, |v| v as usize)),
            "list" => State::Pick(n.num("selected").map(|v| v as usize).or_else(|| Self::item_of_value(n))),
            "charmap" => State::Chars(CharMap::default()),
            "keyboard" => State::Keys(Keys::default()),
            _ => return,
        };
        self.state.insert(i, s);
    }

    /// A node with its attributes as the file writes them (a binding as `@id`, not its value
    /// now; no variant applied): what the designer shows and edits.
    pub fn written(&self, i: usize) -> Node {
        let mut n = self.nodes[i].clone();
        if let Some(b) = self.base.get(i) {
            n.attrs.clone_from(b);
        }
        n
    }

    /// The item whose value (or label) is the `value` of a list (the first one there, of
    /// `value="A|B"`).
    fn item_of_value(n: &Node) -> Option<usize> {
        let items = live::items_of(n.get("items").unwrap_or(""));
        n.get("value")?.split('|').find_map(|w| items.iter().position(|(l, v)| v == w || l == w))
    }

    /// O título da tela (`<tela titulo="…">`), para a janela.
    pub fn title(&self) -> &str {
        self.nodes.first().and_then(|n| n.get("title")).unwrap_or("")
    }

    /// Os nós, na ordem do arquivo (o primeiro é a `<tela>`).
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// O nó de um id.
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.ids.get(id).map(|&i| &self.nodes[i])
    }

    // ---- A API por id -------------------------------------------------------------

    /// O componente foi clicado neste quadro (um botão).
    pub fn clicked(&self, id: &str) -> bool {
        self.ids.get(id).is_some_and(|i| self.events.contains(&(*i, EventKind::Clicked)))
    }

    /// O valor do componente mudou neste quadro (pelo usuário).
    pub fn changed(&self, id: &str) -> bool {
        self.ids.get(id).is_some_and(|i| self.events.contains(&(*i, EventKind::Changed)))
    }

    /// Os eventos deste quadro: o id e o que aconteceu (para um backend).
    pub fn events(&self) -> impl Iterator<Item = (&str, EventKind)> {
        self.events.iter().filter_map(|(i, k)| self.nodes[*i].get("id").map(|id| (id, *k)))
    }

    /// O texto de um campo (ou de um rótulo, de um botão).
    pub fn text(&self, id: &str) -> &str {
        let Some(&i) = self.ids.get(id) else { return "" };
        match self.state.get(&i) {
            Some(State::Text(t)) => t,
            Some(State::Buf(b)) => b.text(),
            Some(State::Out(o)) => &o.text,
            _ => self.nodes[i].get("text").unwrap_or(""),
        }
    }

    /// A caixa está marcada.
    pub fn checked(&self, id: &str) -> bool {
        self.ids.get(id).is_some_and(|i| matches!(self.state.get(i), Some(State::Bool(true))))
    }

    /// O valor de um deslizante.
    pub fn value(&self, id: &str) -> f32 {
        match self.ids.get(id).and_then(|i| self.state.get(i)) {
            Some(State::Num(v)) => *v,
            _ => 0.0,
        }
    }

    /// A escolha de uma lista, de um menu, das opções ou das abas.
    pub fn selected(&self, id: &str) -> Option<usize> {
        match self.ids.get(id).and_then(|i| self.state.get(i)) {
            Some(State::Index(v)) => Some(*v),
            Some(State::Pick(v)) => *v,
            _ => None,
        }
    }

    /// The text of an `<output>`, as it is now (the whole of it: the new lines at the end). It
    /// does not lay the screen out again, so it can change at every frame; the same text
    /// changes nothing. A text that does not start as the old one did (a new command) goes
    /// back to following the end. `false`: no `<output>` with this id.
    pub fn set_output(&mut self, id: &str, text: &str) -> bool {
        let Some(Some(State::Out(o))) = self.ids.get(id).map(|i| self.state.get_mut(i)) else { return false };
        if o.text != text {
            if !text.starts_with(o.text.as_str()) {
                o.follow = true;
                o.scroll = 0.0;
            }
            o.text.clear();
            o.text.push_str(text);
        }
        true
    }

    /// Gives an `<image>` its picture (PNG, JPEG…; it wins over the `src`). `false`: the id
    /// does not exist or the bytes are not a picture.
    pub fn set_image(&mut self, id: &str, bytes: &[u8]) -> bool {
        if !self.ids.contains_key(id) {
            return false;
        }
        match glove_paint::image::decode_bytes(bytes) {
            Ok(p) => {
                self.images.insert(id.to_string(), std::rc::Rc::new(p));
                true
            }
            Err(_) => false,
        }
    }

    /// The picture of an `<image>`: the one the program gave, or its `src` (read once; a
    /// relative path is next to the screen file).
    fn picture(&mut self, i: usize) -> Option<std::rc::Rc<glove_paint::Pixmap>> {
        let n = &self.nodes[i];
        if let Some(p) = n.get("id").and_then(|id| self.images.get(id)) {
            return Some(p.clone());
        }
        let src = n.get("src").filter(|s| !s.trim().is_empty())?;
        let path = PathBuf::from(src);
        let path = match (&self.style_dir, path.is_relative()) {
            (Some(d), true) => d.join(path),
            _ => path,
        };
        self.image_files.entry(path.clone()).or_insert_with(|| glove_paint::image::decode(&path).ok().map(std::rc::Rc::new)).clone()
    }

    /// Muda uma propriedade de um componente (`texto`, `itens`, `visivel`, `ativo`, `valor`,
    /// `marcado`, `selecionado`…). `false`: o id não existe.
    pub fn set(&mut self, id: &str, prop: &str, value: &str) -> bool {
        let Some(&i) = self.ids.get(id) else { return false };
        let prop = glove_layout::vocab::attr(prop);
        let prop = prop.as_ref();
        let value = glove_layout::vocab::value(prop, value);
        let value = value.as_ref();
        match (prop, self.state.get_mut(&i)) {
            ("value", Some(State::Text(t))) => *t = value.to_string(),
            ("value", Some(State::Buf(b))) => *b = TextBuffer::new(value),
            ("value", Some(State::Out(o))) => {
                o.text = value.to_string();
                o.follow = true;
            }
            ("value", Some(State::Num(v))) => *v = value.trim().parse().unwrap_or(*v),
            ("checked", Some(State::Bool(b))) => *b = matches!(value, "yes" | "true" | "1" | "sim"),
            ("selected", Some(State::Index(v))) => *v = value.trim().parse().unwrap_or(*v),
            ("selected", Some(State::Pick(v))) => *v = value.trim().parse().ok(),
            _ => {
                for attrs in [&mut self.nodes[i].attrs, &mut self.base[i]] {
                    match attrs.iter_mut().find(|(k, _)| k == prop) {
                        Some(a) => a.1 = value.to_string(),
                        None => attrs.push((prop.to_string(), value.to_string())),
                    }
                }
                self.rebuild();
            }
        }
        true
    }

    /// The variants that hold for a screen of `w` × `h`, in the order of the file.
    pub fn variants_for(&self, w: f32, h: f32) -> Vec<usize> {
        let fits = |v: usize| {
            let n = &self.nodes[v];
            n.num("min-width").is_none_or(|m| w >= m) && n.num("max-width").is_none_or(|m| w <= m) && n.num("min-height").is_none_or(|m| h >= m) && n.num("max-height").is_none_or(|m| h <= m)
        };
        (0..self.variants.len()).filter(|&k| fits(self.variants[k])).collect()
    }

    /// The `<variant>` nodes (indices in `nodes`), and the ones that hold in the last frame.
    pub fn variants(&self) -> (&[usize], Vec<usize>) {
        (&self.variants, self.active.iter().map(|&k| self.variants[k]).collect())
    }

    /// Gives the nodes the attributes of the variants that hold for this size.
    fn apply_variants(&mut self, w: f32, h: f32) {
        if self.variants.is_empty() {
            return;
        }
        let now = self.variants_for(w, h);
        if now == self.active {
            return;
        }
        for (n, b) in self.nodes.iter_mut().zip(&self.base) {
            n.attrs.clone_from(b);
        }
        for &k in &now {
            for c in self.nodes[self.variants[k]].children.clone() {
                let set = self.base[c].clone();
                let Some(&t) = set.iter().find(|(a, _)| a == "id").and_then(|(_, id)| self.ids.get(id)) else { continue };
                for (a, v) in set.into_iter().filter(|(a, _)| a != "id") {
                    let attrs = &mut self.nodes[t].attrs;
                    match attrs.iter_mut().find(|(k, _)| *k == a) {
                        Some(x) => x.1 = v,
                        None => attrs.push((a, v)),
                    }
                }
            }
        }
        self.active = now;
        self.rebuild();
    }

    /// Monta de novo a árvore do motor (o arquivo mudou, ou um atributo pelo código).
    fn rebuild(&mut self) {
        let b = glove_layout::build::build(&Src(&self.nodes), 0);
        self.engine = b.layout;
        self.build_problems = b.problems;
    }

    /// O que o motor de disposição não entendeu no arquivo (um id que não existe numa âncora,
    /// um valor errado), para o desenhador mostrar.
    pub fn build_problems(&self) -> &[glove_layout::build::BuildProblem] {
        &self.build_problems
    }

    /// Os avisos das regras no último quadro (um ciclo, um componente sem âncora).
    pub fn layout_problems(&self) -> &[glove_layout::Problem] {
        &self.layout_problems
    }

    /// A altura da área em que a tela é desenhada (sem ela, a da janela): o `altura="preencher"`
    /// vai até o fim dela. O desenhador dá a altura da prévia.
    pub fn set_fill_height(&mut self, h: Option<f32>) {
        self.fill_h = h;
    }

    /// A janela que a `<tela>` pede: o tamanho, os mínimos e se pode mudar de tamanho.
    pub fn window(&self) -> WindowSpec {
        let Some(n) = self.nodes.first() else { return WindowSpec { size: None, min: None, resizable: true } };
        let pair = |a: &str, b: &str| n.num(a).zip(n.num(b));
        WindowSpec { size: pair("width", "height"), min: pair("min-width", "min-height"), resizable: n.yes("resizable", true) }
    }

    /// Da direita para a esquerda (a prévia de um idioma assim): o começo e o fim trocam de lado.
    pub fn set_rtl(&mut self, on: bool) {
        self.engine.rtl = on;
    }

    /// Muda o texto de um componente (o valor de um campo; o texto de um rótulo ou botão).
    pub fn set_text(&mut self, id: &str, text: &str) -> bool {
        let field = self.ids.get(id).is_some_and(|i| matches!(self.state.get(i), Some(State::Text(_) | State::Buf(_))));
        self.set(id, if field { "value" } else { "text" }, text)
    }

    // ---- O desenho -------------------------------------------------------------------

    /// Desenha a tela no lugar do layout em que o `ui` está. Os eventos do quadro anterior
    /// são esquecidos.
    /// Liga o modo do desenhador: cada quadro guarda a área de cada nó desenhado.
    pub fn set_design(&mut self, on: bool) {
        self.design = on;
    }

    /// No modo do desenhador, a área de cada nó desenhado no último quadro (índice em `nodes`),
    /// dos de fora para os de dentro. A tela (índice 0) vem primeiro.
    pub fn rects(&self) -> &[(usize, Rect)] {
        &self.rects
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if !self.scaled && self.nodes.first().is_some_and(|n| n.get("resize").map(str::trim) == Some("scale")) {
            if let Some((sw, sh)) = self.window().size.filter(|s| s.0 > 0.0 && s.1 > 0.0) {
                self.show_scaled(ui, sw, sh);
                return;
            }
        }
        self.events.clear();
        self.rects.clear();
        self.default_drawn = None;
        if self.nodes.is_empty() {
            return;
        }
        if !self.design {
            self.menu_input(ui);
        }
        let h = self.fill_h.unwrap_or(f32::MAX);
        self.apply_variants(ui.available_width(), h);
        self.poll_sources(ui);
        self.apply_bindings();
        let pad = self.nodes[0].num("padding").unwrap_or(20.0);
        self.bottom_pad = pad;
        self.layout_problems.clear();
        let (x, y) = ui.cursor();
        self.top_y = y;
        let w = ui.available_width();
        let spacing = self.nodes[0].num("spacing");
        // The background of the screen, as its style says (scaled: painted once, outside, over
        // the whole window).
        if !self.scaled {
            let full_h = self.fill_h.unwrap_or(ui.c.h - y);
            self.paint_background(ui, x, y, w, full_h);
        }
        let r = Rect::new(x + pad, y + pad, (w - 2.0 * pad).max(0.0), 0.0);
        let (_, h) = ui.area_size(r, |ui| {
            if let Some(s) = spacing {
                ui.spacing(s);
            }
            for c in self.nodes[0].children.clone() {
                self.draw(ui, c);
            }
        });
        if self.design {
            self.rects.insert(0, (0, Rect::new(x, y, w, h + 2.0 * pad)));
        }
        let _ = ui.alloc(w, h + 2.0 * pad);
        self.enter_clicks_default(ui);
        self.run_actions(ui);
        // Houve um evento: o app quase sempre muda a tela em resposta (depois do `show`),
        // e isso aparece já no próximo passe, sem esperar outro movimento do mouse.
        if !self.events.is_empty() {
            ui.redraw = true;
        }
    }

    /// Enter (and the Enter of the keypad) clicks the default button drawn in this frame, as a
    /// dialog does: typed in a field, it runs what the field is for. Not when the key went to a
    /// long text (a new line), a list or a menu (it chose an item there), nor in the designer.
    fn enter_clicks_default(&mut self, ui: &Ui) {
        let Some(b) = self.default_drawn else { return };
        if self.design || !ui.keys().iter().any(|k| k.combo == "Return" || k.combo == "KP_Enter") {
            return;
        }
        let took = self.events.iter().any(|(i, k)| *k == EventKind::Changed && matches!(self.nodes[*i].tag.as_str(), "textarea" | "list" | "dropdown" | "radio"));
        if !took && !self.events.contains(&(b, EventKind::Clicked)) {
            self.events.push((b, EventKind::Clicked));
        }
    }

    /// The background of the screen (its `background` in the style), on `x, y, w, h`.
    fn paint_background(&self, ui: &mut Ui, x: f32, y: f32, w: f32, h: f32) {
        let Some(bg) = node_style(&self.sheet, &self.nodes[0], crate::formcss::State::Normal).get("background").cloned() else { return };
        let remap = std::mem::replace(&mut ui.c.dark_remap, false);
        if bg.trim() == "metal" {
            let (t, b) = (ui.theme.metal_top, ui.theme.metal_bottom);
            ui.c.brushed_metal(x, y, w, h, t, b);
        } else if let Some(c) = color_of(ui, &bg) {
            ui.c.fill_rect(x, y, w, h, &glove_paint::draw::solid(c));
        }
        ui.c.dark_remap = remap;
    }

    /// `resize="scale"`: the screen laid out at the size of its file and drawn larger or
    /// smaller with the window, all of it by the same factor (the keys, the letters, the
    /// margins), in the middle; the background of the screen fills the rest. The mouse is read
    /// in the points of the screen, so its rules and its code do not see the scale.
    fn show_scaled(&mut self, ui: &mut Ui, sw: f32, sh: f32) {
        let (x, y) = ui.cursor();
        let w = ui.available_width();
        let h = self.fill_h.unwrap_or(ui.c.h - y).max(1.0);
        let z = (w / sw).min(h / sh).max(0.05);
        self.paint_background(ui, x, y, w, h);
        let (ox, oy) = (x + (w - sw * z) / 2.0, y + (h - sh * z) / 2.0);
        let fill = self.fill_h.replace(sh);
        self.scaled = true;
        ui.zoomed(z, |ui| {
            ui.area_size(Rect::new(ox / z, oy / z, sw, sh), |ui| self.show(ui));
        });
        self.scaled = false;
        self.fill_h = fill;
        // The areas of the designer in the points outside (where they are seen).
        for (_, r) in &mut self.rects {
            *r = Rect::new(r.x * z, r.y * z, r.w * z, r.h * z);
        }
        if let Some(r) = self.rects.first_mut().filter(|(i, _)| *i == 0) {
            r.1 = Rect::new(x, y, w, h);
        }
        let _ = ui.alloc(w, h);
    }

    fn width(&self, ui: &Ui, n: &Node, default: f32) -> f32 {
        if let Some((w, _)) = self.force {
            return w;
        }
        match n.get("width").map(str::trim) {
            Some("*" | "fill") => ui.available_width(),
            Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(default, |p| ui.available_width() * p / 100.0),
            Some(v) => v.parse().unwrap_or(default),
            None => default,
        }
    }

    /// A altura dada pelo motor, ou a do atributo `altura`.
    fn height(&self, n: &Node, default: f32) -> f32 {
        match self.force {
            Some((_, h)) => h,
            None => n.num("height").unwrap_or(default),
        }
    }

    /// Onde termina o espaço do `altura="preencher"`: o fim da área da tela, sem o recuo dela.
    fn fill_bottom(&self, ui: &Ui) -> f32 {
        let end = match self.fill_h {
            Some(h) => self.top_y + h,
            None => ui.c.h,
        };
        (end - self.bottom_pad).max(self.top_y)
    }

    /// Um `<restricoes>` ou umas `<camadas>`: o motor põe cada filho, e cada um é desenhado no
    /// retângulo dele.
    fn engine_draw(&mut self, ui: &mut Ui, i: usize) {
        let (x, y) = ui.cursor();
        let n = &self.nodes[i];
        let avail = ui.available_width();
        let (fw, fh) = (self.force.map(|f| f.0), self.force.map(|f| f.1));
        let w = fw.unwrap_or_else(|| match n.get("width").map(str::trim) {
            Some("wrap") => f32::NAN,
            _ => self.width(ui, n, avail),
        });
        let mut m = FormMeasure { nodes: &self.nodes, sheet: &self.sheet, fonts: ui.fonts, drawn: &self.drawn };
        let w = if w.is_nan() { self.engine.measure(i, avail, &mut m).0.min(avail) } else { w };
        let h = match fh {
            Some(h) => h,
            None => match n.get("height").map(str::trim) {
                Some("fill" | "*") => (self.fill_bottom(ui) - y).max(0.0),
                Some(v) if v.parse::<f32>().is_ok() => v.parse().unwrap_or(0.0),
                Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(0.0, |p| (self.fill_bottom(ui) - y).max(0.0) * p / 100.0),
                _ => self.engine.measure(i, w, &mut m).1,
            },
        };
        let sol = self.engine.solve_from(i, glove_layout::Rect::new(x, y, w, h), &mut m);
        self.layout_problems.extend(sol.problems);
        let kids = self.nodes[i].children.clone();
        // The components of a hidden <group> are hidden too.
        let hidden: Vec<String> = kids
            .iter()
            .filter(|&&c| self.nodes[c].tag == "group" && Self::hidden(&self.nodes[c]))
            .flat_map(|&c| self.nodes[c].get("ids").unwrap_or("").split([',', ' ']).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>())
            .collect();
        for c in kids {
            let q = sol.rects[c];
            if Self::hidden(&self.nodes[c]) || self.nodes[c].get("id").is_some_and(|id| hidden.iter().any(|h| h == id)) {
                continue;
            }
            if matches!(self.nodes[c].tag.as_str(), "guide" | "barrier" | "group" | "flow") {
                if self.design {
                    self.rects.push((c, Rect::new(q.x, q.y, q.w, q.h)));
                }
                continue;
            }
            let r = Rect::new(q.x, q.y, q.w, q.h);
            self.pending = Some((r.w, r.h));
            let used = ui.area_size(r, |ui| self.draw(ui, c));
            // A altura que o componente usou de verdade: a medida do próximo quadro.
            if self.drawn.get(&c) != Some(&used) {
                self.drawn.insert(c, used);
                if (used.1 - r.h).abs() > 0.5 && matches!(self.nodes[c].get("height"), None | Some("wrap")) {
                    ui.redraw = true;
                }
            }
        }
        ui.alloc(w, h);
    }

    /// `visible="no"`, `invisible` or `gone`.
    fn hidden(n: &Node) -> bool {
        !n.yes("visible", true) || matches!(n.get("visible"), Some("gone" | "invisible"))
    }

    fn draw(&mut self, ui: &mut Ui, i: usize) {
        let force = self.pending.take();
        let n = &self.nodes[i];
        if !n.yes("visible", true) || matches!(n.get("visible"), Some("gone" | "invisible")) {
            return;
        }
        let saved = std::mem::replace(&mut self.force, force);
        let active = n.yes("enabled", true);
        if n.tag == "button" && active && n.yes("default", false) && self.default_drawn.is_none() {
            self.default_drawn = Some(i);
        }
        if !active {
            ui.set_active(false);
        }
        let tip = n.get("tooltip").map(str::to_string);
        let before = ui.cursor();
        let slot = self.rects.len();
        if self.design {
            ui.begin_bounds();
        }
        let event = self.draw_inner(ui, i);
        if self.design {
            // A área no lugar do nó, antes das dos filhos (que entraram durante o desenho).
            let r = ui.end_bounds().unwrap_or(Rect::new(before.0, before.1, 0.0, 0.0));
            self.rects.insert(slot, (i, r));
        }
        if let Some(k) = event {
            self.events.push((i, k));
        }
        if let Some(t) = tip {
            let after = ui.cursor();
            // A área do componente: do cursor de antes ao de depois (um deles avança).
            let r = Rect::new(before.0, before.1, (after.0 - before.0).max(ui.available_width().min(200.0)), (after.1 - before.1).max(22.0));
            ui.tooltip(r, &t);
        }
        if !active {
            ui.set_active(true);
        }
        self.force = saved;
    }

    fn children(&mut self, ui: &mut Ui, i: usize) {
        if let Some(s) = self.nodes[i].num("spacing") {
            ui.spacing(s);
        }
        // No desenhador, um contêiner vazio ocupa um lugar à vista, para receber componentes.
        if self.design && self.nodes[i].children.is_empty() {
            let r = ui.alloc(140.0, 30.0);
            let c = ui.theme.text_dim;
            ui.c.stroke(glove_paint::draw::rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 4.0), &glove_paint::draw::solid(c), 1.0);
            let t = format!("<{}> vazio", self.nodes[i].tag);
            let tw = ui.fonts.measure(&t, 11.0, false);
            ui.fonts.draw(ui.c, &t, r.x + (r.w - tw) / 2.0, r.y + 19.0, 11.0, false, c);
            return;
        }
        for c in self.nodes[i].children.clone() {
            self.draw(ui, c);
        }
    }

    fn draw_inner(&mut self, ui: &mut Ui, i: usize) -> Option<EventKind> {
        let n = &self.nodes[i];
        let text = n.get("text").unwrap_or("").to_string();
        match n.tag.as_str() {
            "constraints" | "stack" => self.engine_draw(ui, i),
            "column" => {
                let w = self.width(ui, n, ui.available_width());
                ui.column(w, |ui| self.children(ui, i));
            }
            "row" => ui.horizontal(|ui| self.children(ui, i)),
            "grid" => {
                let cols = n.num("columns").map_or(2, |v| (v as usize).max(1));
                let first = n.num("label-width");
                let kids = n.children.clone();
                let total = ui.available_width();
                // The gaps the engine measures with: `spacing` between the columns and the rows
                // (`spacing-v`: another one between the rows).
                let gap = n.num("spacing").unwrap_or(glove_layout::build::GAP);
                let gap_v = n.num("spacing-v").unwrap_or(gap);
                let rest = match first {
                    Some(f) if cols > 1 => ((total - f - gap * (cols - 1) as f32) / (cols - 1) as f32).max(0.0),
                    _ => ((total - gap * (cols - 1) as f32) / cols as f32).max(0.0),
                };
                ui.column(total, |ui| {
                    ui.spacing(gap_v);
                    for row in kids.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing(gap);
                            for (k, &c) in row.iter().enumerate() {
                                let w = if k == 0 { first.unwrap_or(rest) } else { rest };
                                ui.column(w, |ui| {
                                    // A primeira coluna com largura própria: os rótulos alinham à direita.
                                    if k == 0 && first.is_some() && self.nodes[c].tag == "label" {
                                        // At the height the engine measured, drawn by itself (the
                                        // designer sees it and selects it).
                                        let mw = glove_layout::Measure::measure(&mut FormMeasure { nodes: &self.nodes, sheet: &self.sheet, fonts: ui.fonts, drawn: &self.drawn }, c, w).0.min(w);
                                        ui.horizontal(|ui| {
                                            ui.spacing(0.0);
                                            ui.space(w - mw);
                                            self.draw(ui, c);
                                        });
                                    } else {
                                        self.draw(ui, c);
                                    }
                                });
                            }
                        });
                    }
                });
            }
            "panel" => {
                let title = n.get("title").map(str::to_string);
                let pad = n.num("padding").unwrap_or(12.0);
                let top0 = ui.cursor().1;
                if let Some(t) = &title {
                    ui.heading(t);
                }
                let (x, y) = ui.cursor();
                let w = self.width(ui, n, ui.available_width());
                let (_, last_h) = self.sizes.get(&i).copied().unwrap_or((0.0, 0.0));
                // The height the rules gave it (in a <constraints>, `match` or fixed), less the
                // title: the box fills it.
                let given = self.force.map(|f| f.1 - (y - top0)).filter(|h| *h > 2.0 * pad);
                let box_h = given.unwrap_or(last_h + 2.0 * pad).max(last_h + 2.0 * pad);
                ui.group_box(Rect::new(x, y, w, box_h));
                let (cw, ch) = ui.area_size(Rect::new(x + pad, y + pad, w - 2.0 * pad, 0.0), |ui| self.children(ui, i));
                if (ch - last_h).abs() > 0.5 {
                    ui.redraw = true;
                }
                self.sizes.insert(i, (cw, ch));
                ui.alloc(w, box_h);
            }
            "scroll" => {
                let (x, y) = ui.cursor();
                let w = self.width(ui, n, ui.available_width());
                let h = n.num("height").unwrap_or(200.0);
                let area = Rect::new(x, y, w, h);
                let content = self.sizes.get(&i).map_or(h, |s| s.1);
                let mut off = self.scroll.get(&i).copied().unwrap_or(0.0);
                let mut used = 0.0;
                ui.scroll_view(area, &mut off, content, |ui| {
                    let (x0, y0) = ui.cursor();
                    let (_, ch) = ui.area_size(Rect::new(x0, y0, w - crate::SCROLLBAR_W, 0.0), |ui| self.children(ui, i));
                    used = ch;
                });
                if (used - content).abs() > 0.5 {
                    ui.redraw = true;
                }
                self.sizes.insert(i, (w, used));
                self.scroll.insert(i, off);
                ui.alloc(w, h);
            }
            "tabs" => {
                let labels: Vec<String> = n.children.iter().map(|&c| self.nodes[c].get("title").unwrap_or("").to_string()).collect();
                let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                let mut sel = match self.state.get(&i) {
                    Some(State::Index(v)) => *v,
                    _ => 0,
                };
                let changed = ui.tabs(&mut sel, &refs);
                let sel = sel.min(n.children.len().saturating_sub(1));
                self.state.insert(i, State::Index(sel));
                if let Some(&c) = self.nodes[i].children.get(sel) {
                    ui.space(8.0);
                    self.children(ui, c);
                }
                return changed.then_some(EventKind::Changed);
            }
            "tab" => self.children(ui, i),
            "segmented" => {
                // Its <segment>s (each one with its id, text, enabled and tooltip), or the `items`.
                let kids: Vec<usize> = n.children.iter().copied().filter(|&c| !Self::hidden(&self.nodes[c])).collect();
                let items: Vec<String> = if kids.is_empty() {
                    labels_of(n.get("items").unwrap_or(""))
                } else {
                    kids.iter().map(|&c| self.nodes[c].get("text").unwrap_or("").to_string()).collect()
                };
                let enabled: Vec<bool> = kids.iter().map(|&c| self.nodes[c].yes("enabled", true)).collect();
                let refs: Vec<&str> = items.iter().map(String::as_str).collect();
                let avail = ui.available_width();
                let (x0, y0) = ui.cursor();
                let h = self.force.map_or(crate::ui::SEGMENT_H, |f| f.1).max(crate::ui::SEGMENT_H);
                ui.alloc(avail, h);
                let total = ui.segmented_text_width(&refs);
                let r = Rect::new((x0 + (avail - total) / 2.0).round(), (y0 + (h - crate::ui::SEGMENT_H) / 2.0).round(), total, crate::ui::SEGMENT_H);
                if self.design {
                    // Each segment is a component of its own: the designer selects it.
                    let mut x = r.x;
                    for (k, &c) in kids.iter().enumerate() {
                        let w = (ui.fonts.measure(&items[k], 12.0, false) + 24.0).round();
                        self.rects.push((c, Rect::new(x, r.y, w, r.h)));
                        x += w;
                    }
                }
                for (k, &c) in kids.iter().enumerate() {
                    if let Some(t) = self.nodes[c].get("tooltip") {
                        let x: f32 = r.x + items[..k].iter().map(|l| (ui.fonts.measure(l, 12.0, false) + 24.0).round()).sum::<f32>();
                        let w = (ui.fonts.measure(&items[k], 12.0, false) + 24.0).round();
                        ui.tooltip(Rect::new(x, r.y, w, r.h), t);
                    }
                }
                let Some(State::Index(v)) = self.state.get_mut(&i) else { return None };
                let picked = ui.segmented_text_at(r, &refs, Some(*v), &enabled);
                *v = (*v).min(items.len().saturating_sub(1));
                return match picked {
                    Some(k) if k != *v => {
                        *v = k;
                        // A segment with an id: clicked(id) says it too.
                        if let Some(&c) = kids.get(k) {
                            self.events.push((c, EventKind::Clicked));
                        }
                        Some(EventKind::Changed)
                    }
                    _ => None,
                };
            }
            "label" if !node_style(&self.sheet, n, crate::formcss::State::Normal).is_empty() => {
                let st = node_style(&self.sheet, n, crate::formcss::State::Normal);
                self.styled_label(ui, i, &text, &st);
            }
            "label" => {
                let color = n.get("color").and_then(|c| color_of(ui, c));
                let px = n.num("size");
                let bold = n.yes("bold", false);
                if color.is_none() && px.is_none() && !bold {
                    ui.label(&text);
                } else {
                    let c = color.unwrap_or(ui.theme.text);
                    ui.label_ex(&text, px.unwrap_or(13.0), bold, c);
                }
            }
            "title" => match n.get("color").and_then(|c| color_of(ui, c)) {
                Some(c) => ui.label_ex(&text, 13.0, true, c),
                None => ui.heading(&text),
            },
            "small" => match n.get("color").and_then(|c| color_of(ui, c)) {
                Some(c) => ui.label_ex(&text, 11.0, false, c),
                None => ui.small(&text),
            },
            "paragraph" => ui.paragraph(&text),
            "button" if !node_style(&self.sheet, n, crate::formcss::State::Normal).is_empty() => {
                return self.styled_button(ui, i, &text).then_some(EventKind::Clicked);
            }
            "button" => {
                let default = n.yes("default", false);
                let clicked = match self.force {
                    Some((w, _)) => ui.button_w(&text, default, w),
                    None if default => ui.default_button(&text),
                    None => ui.button(&text),
                };
                return clicked.then_some(EventKind::Clicked);
            }
            "field" | "password" | "search" => {
                let tag = n.tag.clone();
                let w = self.width(ui, n, 200.0);
                let empty = n.get("placeholder").unwrap_or("").to_string();
                let Some(State::Text(v)) = self.state.get_mut(&i) else { return None };
                let changed = match tag.as_str() {
                    "field" => ui.text_field(v, w),
                    "search" => ui.search_field(v, &empty, w),
                    _ => {
                        let r = ui.alloc(w, 22.0);
                        ui.password_field_in(r, v, false)
                    }
                };
                return changed.then_some(EventKind::Changed);
            }
            "textarea" => {
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 120.0);
                let r = ui.alloc(w, h);
                let Some(State::Buf(b)) = self.state.get_mut(&i) else { return None };
                return ui.text_area(b, r).then_some(EventKind::Changed);
            }
            "output" => {
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 160.0);
                let r = ui.alloc(w, h);
                let Some(State::Out(o)) = self.state.get_mut(&i) else { return None };
                let (bg, ink, edge) = (ui.theme.list_bg, ui.theme.text, ui.theme.separator);
                ui.c.fill_rect(r.x, r.y, r.w, r.h, &glove_paint::draw::solid(bg));
                ui.c.stroke(glove_paint::draw::rrect(r.x - 0.5, r.y - 0.5, r.w + 1.0, r.h + 1.0, 0.0), &glove_paint::draw::solid(edge), 1.0);
                // A line more (from a thread, with no event): the whole frame, not only the caret.
                if o.text.len() != o.drawn {
                    o.drawn = o.text.len();
                    ui.redraw = true;
                }
                let px = 11.5;
                let lh = px + 4.0;
                let lines = o.text.lines().count();
                let content = lines as f32 * lh + 12.0;
                if o.follow {
                    o.scroll = (content - r.h).max(0.0);
                }
                let before = o.scroll;
                let inner = ui.scroll_area(r, &mut o.scroll, content, lh * 3.0);
                if (o.scroll - before).abs() > 0.5 {
                    o.follow = o.scroll >= content - r.h - 2.0;
                }
                let (off, text) = (o.scroll, &o.text);
                // Only the lines in view are drawn.
                ui.clipped(0x6f75_7470_7574 ^ i as u64, inner, |c, fonts| {
                    c.clear(bg);
                    MONO.with(|m| {
                        let f = m.as_ref().unwrap_or(fonts);
                        let first = (off / lh) as usize;
                        for (k, l) in text.lines().enumerate().skip(first).take((inner.h / lh) as usize + 2) {
                            f.draw(c, l, 8.0, 6.0 + px + k as f32 * lh - off, px, false, ink);
                        }
                    });
                });
            }
            "checkbox" => {
                let Some(State::Bool(v)) = self.state.get_mut(&i) else { return None };
                return ui.checkbox(v, &text).then_some(EventKind::Changed);
            }
            "radio" | "dropdown" => {
                let items: Vec<String> = labels_of(n.get("items").unwrap_or(""));
                let popup = n.tag == "dropdown";
                let w = self.width(ui, n, 160.0);
                let Some(State::Index(v)) = self.state.get_mut(&i) else { return None };
                let changed = if popup {
                    ui.popup(v, &items, w)
                } else {
                    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
                    ui.radio_group(v, &refs)
                };
                return changed.then_some(EventKind::Changed);
            }
            "slider" => {
                let (min, max) = (n.num("min").unwrap_or(0.0), n.num("max").unwrap_or(1.0));
                let w = self.width(ui, n, 160.0);
                let Some(State::Num(v)) = self.state.get_mut(&i) else { return None };
                return ui.slider(v, min, max, w).then_some(EventKind::Changed);
            }
            "list" => {
                let items: Vec<String> = labels_of(n.get("items").unwrap_or(""));
                let w = self.width(ui, n, ui.available_width());
                let h = self.height(n, 160.0);
                let Some(State::Pick(v)) = self.state.get_mut(&i) else { return None };
                return ui.list(v, &items, w, h).then_some(EventKind::Changed);
            }
            "progress" => {
                let v = n.num("value");
                let w = self.width(ui, n, 200.0);
                ui.progress(v, w);
            }
            "separator" => ui.separator(),
            "spacer" => {
                // A place: its size, or the width and height it is given (fill, a number, the rules).
                let t = n.num("size").unwrap_or(8.0);
                let w = self.width(ui, n, t);
                let h = match n.get("height").map(str::trim) {
                    Some("fill" | "*") if self.force.is_none() => (self.fill_bottom(ui) - ui.cursor().1).max(0.0),
                    _ => self.height(n, t),
                };
                let r = ui.alloc(w.max(if self.design { 1.0 } else { 0.0 }), h);
                if self.design {
                    // Seen only in the designer: a dashed frame.
                    let edge = glove_paint::draw::with_alpha(ui.theme.accent, 0.5);
                    let mut x = r.x;
                    while x < r.x + r.w {
                        ui.c.fill_rect(x, r.y, 3.0f32.min(r.x + r.w - x), 1.0, &glove_paint::draw::solid(edge));
                        ui.c.fill_rect(x, r.y + r.h - 1.0, 3.0f32.min(r.x + r.w - x), 1.0, &glove_paint::draw::solid(edge));
                        x += 6.0;
                    }
                    let mut y = r.y;
                    while y < r.y + r.h {
                        ui.c.fill_rect(r.x, y, 1.0, 3.0f32.min(r.y + r.h - y), &glove_paint::draw::solid(edge));
                        ui.c.fill_rect(r.x + r.w - 1.0, y, 1.0, 3.0f32.min(r.y + r.h - y), &glove_paint::draw::solid(edge));
                        y += 6.0;
                    }
                }
            }
            "charmap" => return self.draw_charmap(ui, i),
            "glyph" => self.draw_glyph(ui, i),
            "keyboard" => return self.draw_keyboard(ui, i),
            "clock" => self.draw_clock(ui, i),
            "icon" => {
                let s = n.num("size").unwrap_or(48.0);
                let (w, h) = (self.width(ui, n, s), self.height(n, s));
                let r = ui.alloc(w, h);
                let side = s.min(r.w).min(r.h);
                let icon = crate::app_icon(n.get("name").unwrap_or(""));
                glove_paint::icons::draw(ui.c, ui.fonts, icon, (r.x + (r.w - side) / 2.0).round(), (r.y + (r.h - side) / 2.0).round(), side, None);
            }
            "image" => {
                let (w, h) = (self.width(ui, n, 160.0), self.height(n, 120.0));
                let r = ui.alloc(w, h);
                let img = self.picture(i);
                match img {
                    Some(img) => {
                        // Whole, in the middle of its area, as big as it fits.
                        let k = (r.w / img.width() as f32).min(r.h / img.height() as f32);
                        let (dw, dh) = (img.width() as f32 * k, img.height() as f32 * k);
                        let (x, y) = (r.x + (r.w - dw) / 2.0, r.y + (r.h - dh) / 2.0);
                        let s = ui.c.scale;
                        let paint = glove_paint::tiny_skia::PixmapPaint { quality: glove_paint::tiny_skia::FilterQuality::Bicubic, ..Default::default() };
                        let remap = std::mem::replace(&mut ui.c.dark_remap, false);
                        ui.c.draw_pixmap_t((*img).as_ref(), &paint, glove_paint::tiny_skia::Transform::from_row(k * s, 0.0, 0.0, k * s, (x * s).round(), (y * s).round()));
                        ui.c.dark_remap = remap;
                    }
                    // No picture (the designer, a src that did not open): its place.
                    None if self.design => {
                        let edge = ui.theme.separator;
                        ui.c.stroke(glove_paint::draw::rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 4.0), &glove_paint::draw::solid(edge), 1.0);
                    }
                    None => {}
                }
            }
            _ => {}
        }
        None
    }
}

/// The style of a node in a state (empty: no rule, the look of glove-ui).
fn node_style(sheet: &crate::formcss::Sheet, n: &Node, state: crate::formcss::State) -> crate::formcss::Style {
    if sheet.is_empty() {
        return Default::default();
    }
    let classes: Vec<&str> = n.get("class").unwrap_or("").split_whitespace().collect();
    sheet.style(&n.tag, n.get("id"), &classes, state)
}

impl Form {
    /// The size the engine gave the node, or its own (`w`, `h`), at the cursor.
    fn styled_rect(&self, ui: &mut Ui, w: f32, h: f32) -> Rect {
        let (w, h) = self.force.unwrap_or((w, h));
        ui.alloc(w, h)
    }

    /// A label as the style says: its background, the size and color of the letter, the side
    /// of the text, and the LCD of the classic calculators (`appearance: lcd`). A text wider
    /// than the label gets smaller until it fits.
    fn styled_label(&mut self, ui: &mut Ui, i: usize, text: &str, st: &crate::formcss::Style) {
        let n = &self.nodes[i];
        let px0 = st.get("font-size").and_then(|v| crate::formcss::px(v)).or(n.num("size")).unwrap_or(13.0);
        let bold = st.get("font-weight").map(|v| v == "bold" || v.parse::<u32>().is_ok_and(|w| w >= 600)).unwrap_or(n.yes("bold", false));
        let w0 = ui.fonts.measure(text, px0, bold).ceil();
        let r = self.styled_rect(ui, w0, (px0 * 1.35).ceil());
        let remap = std::mem::replace(&mut ui.c.dark_remap, false);
        let radius = radius_of(st, r);
        let lcd = st.get("appearance").is_some_and(|a| a == "lcd");
        if lcd {
            // The display of the classic calculators: sunk into the metal, a liquid crystal.
            use glove_paint::draw::{rgba, rrect, solid, vgrad};
            ui.c.fill(rrect(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0, 3.0), &vgrad(r.y, r.y + r.h, &[(0.0, rgba(110, 112, 104, 255)), (1.0, rgba(235, 235, 230, 255))]));
            let face = st.get("background").and_then(|b| color_of(ui, b)).unwrap_or(rgba(236, 242, 200, 255));
            ui.c.fill(rrect(r.x, r.y, r.w, r.h, 2.0), &solid(face));
            ui.c.fill(rrect(r.x, r.y, r.w, 4.0, 2.0), &vgrad(r.y, r.y + 4.0, &[(0.0, rgba(0, 0, 0, 45)), (1.0, rgba(0, 0, 0, 0))]));
        } else if let Some(bg) = st.get("background").and_then(|b| color_of(ui, b)) {
            ui.c.fill(glove_paint::draw::rrect(r.x, r.y, r.w, r.h, radius), &glove_paint::draw::solid(bg));
        }
        if let Some((bw, bc)) = border_of(ui, st) {
            ui.c.stroke(glove_paint::draw::rrect(r.x + bw / 2.0, r.y + bw / 2.0, r.w - bw, r.h - bw, (radius - bw / 2.0).max(0.0)), &glove_paint::draw::solid(bc), bw);
        }
        let pad = if lcd || st.contains_key("background") { 10.0 } else { 0.0 };
        let mut px = px0;
        while ui.fonts.measure(text, px, bold) > r.w - 2.0 * pad && px > px0 * 0.4 && px > 8.0 {
            px -= 1.0;
        }
        let tw = ui.fonts.measure(text, px, bold);
        let color = st.get("color").and_then(|c| color_of(ui, c)).unwrap_or(if lcd { glove_paint::draw::rgba(25, 30, 20, 255) } else { ui.theme.text });
        let x = match st.get("text-align").map(String::as_str) {
            Some("end" | "right") => r.x + r.w - pad - tw,
            Some("center") => r.x + (r.w - tw) / 2.0,
            _ => r.x + pad,
        };
        // In the middle of its height (the engine may give it more than the letter needs).
        let base = r.y + r.h / 2.0 + px * 0.36;
        ui.fonts.draw(ui.c, text, x, base, px, bold, color);
        ui.c.dark_remap = remap;
    }

    /// A button as the style says (`appearance: key`, the key of the classic calculators).
    fn styled_button(&mut self, ui: &mut Ui, i: usize, text: &str) -> bool {
        use crate::formcss::State;
        let n = &self.nodes[i];
        let normal = node_style(&self.sheet, n, State::Normal);
        let px = normal.get("font-size").and_then(|v| crate::formcss::px(v)).unwrap_or(13.0);
        let bold = normal.get("font-weight").is_some_and(|v| v == "bold" || v.parse::<u32>().is_ok_and(|w| w >= 600));
        let w0 = (ui.fonts.measure(text, px, bold) + 28.0).ceil();
        let r = self.styled_rect(ui, w0, (px * 1.9).max(22.0).ceil());
        let classes: Vec<&str> = n.get("class").unwrap_or("").split_whitespace().collect();
        if normal.get("appearance").is_some_and(|a| a == "key") {
            return ui.key_button(r, text, px, classes.contains(&"lit"));
        }
        let disabled = !n.yes("enabled", true);
        let look = |ui: &Ui, st: &crate::formcss::Style| crate::KeyLook {
            background: st.get("background").and_then(|b| color_of(ui, b)),
            color: st.get("color").and_then(|c| color_of(ui, c)).unwrap_or(ui.theme.text),
            radius: radius_of(st, r),
            border: border_of(ui, st),
            px: st.get("font-size").and_then(|v| crate::formcss::px(v)).unwrap_or(px),
            bold: st.get("font-weight").map(|v| v == "bold" || v.parse::<u32>().is_ok_and(|w| w >= 600)).unwrap_or(bold),
        };
        let looks = if disabled {
            let d = look(ui, &node_style(&self.sheet, n, State::Disabled));
            [d, d, d]
        } else {
            [look(ui, &normal), look(ui, &node_style(&self.sheet, n, State::Hover)), look(ui, &node_style(&self.sheet, n, State::Active))]
        };
        ui.styled_button(r, text, &looks)
    }
}

/// `border-radius`: points, or a percent of the smaller side (`50%`: a circle, a pill).
fn radius_of(st: &crate::formcss::Style, r: Rect) -> f32 {
    match st.get("border-radius").map(|v| v.trim()) {
        Some(v) if v.ends_with('%') => v[..v.len() - 1].trim().parse::<f32>().map_or(0.0, |p| r.w.min(r.h) * p / 100.0),
        Some(v) => crate::formcss::px(v).unwrap_or(0.0),
        None => 0.0,
    }
}

/// `border: 1 #cccccc` (the width, then the color), `border: none`.
fn border_of(ui: &Ui, st: &crate::formcss::Style) -> Option<(f32, Color)> {
    let v = st.get("border")?;
    if v.trim() == "none" {
        return None;
    }
    let mut w = 1.0;
    let mut c = None;
    for part in v.split_whitespace() {
        match crate::formcss::px(part) {
            Some(n) => w = n,
            None => c = color_of(ui, part),
        }
    }
    Some((w, c?))
}

/// Uma cor do `.gform`: uma variável do tema (`tema.acento`, `tema.texto`, `tema.texto-apagado`)
/// ou `#rrggbb`.
fn color_of(ui: &Ui, s: &str) -> Option<Color> {
    let t = &ui.theme;
    match s.trim() {
        "theme.accent" => Some(t.accent),
        "theme.text" => Some(t.text),
        "theme.text-dim" => Some(t.text_dim),
        "theme.separator" => Some(t.separator),
        "white" => Some(Color::WHITE),
        "black" => Some(Color::BLACK),
        "transparent" => Some(Color::TRANSPARENT),
        h => {
            let h = h.strip_prefix('#')?;
            let v = u32::from_str_radix(h, 16).ok()?;
            match h.len() {
                3 => Some(Color::from_rgba8(((v >> 8) & 15) as u8 * 17, ((v >> 4) & 15) as u8 * 17, (v & 15) as u8 * 17, 255)),
                6 => Some(Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)),
                8 => Some(Color::from_rgba8((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)),
                _ => None,
            }
        }
    }
}

// ---- The menus ---------------------------------------------------------------------------

/// A shortcut as the keys of Glove name it ("ctrl+shift+s" → "Ctrl+Shift+S", "Ctrl+=" →
/// "Ctrl+equal", "f5" → "F5"): the modifiers in the order Ctrl, Alt, Shift, Super, then the key.
/// `None`: not a shortcut (an unknown modifier or key). An empty text is no shortcut: `Some("")`.
pub fn normalize_shortcut(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return Some(String::new());
    }
    // `Ctrl++`: the key is the plus.
    let (mods, key) = match s.strip_suffix("++") {
        Some(m) => (m, "+"),
        None if s == "+" => ("", "+"),
        None => match s.rsplit_once('+') {
            Some((m, k)) => (m, k),
            None => ("", s),
        },
    };
    let (mut ctrl, mut alt, mut shift, mut sup) = (false, false, false, false);
    for m in mods.split('+').map(str::trim).filter(|m| !m.is_empty()) {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "ctl" | "strg" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            "super" | "meta" | "win" | "logo" | "cmd" | "command" => sup = true,
            _ => return None,
        }
    }
    let key = key.trim();
    let mut chars = key.chars();
    let name = match (chars.next(), chars.next()) {
        (Some(c), None) => match c {
            c if c.is_alphanumeric() => c.to_uppercase().to_string(),
            '=' => "equal".into(),
            '-' => "minus".into(),
            '+' => "plus".into(),
            ',' => "comma".into(),
            '.' => "period".into(),
            '/' => "slash".into(),
            ';' => "semicolon".into(),
            '[' => "bracketleft".into(),
            ']' => "bracketright".into(),
            '\\' => "backslash".into(),
            '\'' => "apostrophe".into(),
            '`' => "grave".into(),
            _ => return None,
        },
        (None, _) => return None,
        _ => {
            let l = key.to_ascii_lowercase();
            if let Some(n) = l.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
                format!("F{n}")
            } else {
                match l.as_str() {
                    "del" | "delete" => "Delete",
                    "esc" | "escape" => "Escape",
                    "enter" | "return" => "Return",
                    "tab" => "Tab",
                    "space" | "espaço" | "espaco" => "space",
                    "backspace" => "BackSpace",
                    "home" => "Home",
                    "end" => "End",
                    "pageup" | "page_up" | "prior" => "Page_Up",
                    "pagedown" | "page_down" | "next" => "Page_Down",
                    "insert" | "ins" => "Insert",
                    "left" => "Left",
                    "right" => "Right",
                    "up" => "Up",
                    "down" => "Down",
                    "equal" | "minus" | "plus" | "comma" | "period" | "slash" | "semicolon" | "bracketleft" | "bracketright" | "backslash" | "apostrophe" | "grave" => return Some(join(ctrl, alt, shift, sup, &l)),
                    _ => return None,
                }
                .to_string()
            }
        }
    };
    Some(join(ctrl, alt, shift, sup, &name))
}

fn join(ctrl: bool, alt: bool, shift: bool, sup: bool, key: &str) -> String {
    let mut parts = Vec::new();
    for (on, m) in [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift"), (sup, "Super")] {
        if on {
            parts.push(m);
        }
    }
    parts.push(key);
    parts.join("+")
}

/// What is wrong in the menus (the designer shows it; the app shows the menus anyway, without
/// the visual faults: no empty menu, no loose separator).
#[derive(Clone, Debug, PartialEq)]
pub enum MenuProblem {
    /// A menu without a title (and not the menu of the app or Window).
    NoTitle { node: usize },
    /// An item without a text.
    NoText { node: usize },
    /// An item without an id: the code cannot tell when it is chosen.
    NoId { node: usize },
    /// A menu or a submenu with nothing to choose.
    Empty { node: usize },
    /// A separator at the start or the end of a menu, or after another one.
    LooseSeparator { node: usize },
    /// A submenu inside a submenu: hard to reach with the mouse.
    TooDeep { node: usize },
    /// A title or a text too long for the bar or the menu.
    TooLong { node: usize, max: usize },
    /// Two menus of the bar, or two items of the same menu, with the same name.
    SameName { node: usize, name: String },
    /// The same shortcut in two items (`other` has it first).
    SameShortcut { node: usize, other: usize, shortcut: String },
    /// Not a shortcut ("Ctrl+Banana").
    BadShortcut { node: usize, shortcut: String },
    /// With Super: the keys of Glove itself.
    SystemShortcut { node: usize, shortcut: String },
    /// A key alone (or with Shift) that writes: it would be taken from the fields.
    BareKey { node: usize, shortcut: String },
    /// More menus than fit in the bar of a small screen.
    TooManyMenus { node: usize },
    /// A second menu of the app, or of Window.
    SameRole { node: usize },
    /// `role` in a submenu (it is for the menus of the bar).
    RoleInSubmenu { node: usize },
    /// A menu called Window without `role="window"`: Glove already has one.
    WindowByName { node: usize },
}

impl MenuProblem {
    pub fn node(&self) -> usize {
        match self {
            MenuProblem::NoTitle { node }
            | MenuProblem::NoText { node }
            | MenuProblem::NoId { node }
            | MenuProblem::Empty { node }
            | MenuProblem::LooseSeparator { node }
            | MenuProblem::TooDeep { node }
            | MenuProblem::TooLong { node, .. }
            | MenuProblem::SameName { node, .. }
            | MenuProblem::SameShortcut { node, .. }
            | MenuProblem::BadShortcut { node, .. }
            | MenuProblem::SystemShortcut { node, .. }
            | MenuProblem::BareKey { node, .. }
            | MenuProblem::TooManyMenus { node }
            | MenuProblem::SameRole { node }
            | MenuProblem::RoleInSubmenu { node }
            | MenuProblem::WindowByName { node } => *node,
        }
    }
}

/// The most menus of the bar that fit beside the name of the app on a small screen.
pub const MAX_MENUS: usize = 8;
/// The longest title of a menu of the bar, and text of an item.
pub const MAX_TITLE: usize = 20;
pub const MAX_TEXT: usize = 40;

impl Form {
    /// The `<menubar>` (its index in `nodes`), when the screen has one.
    pub fn menubar(&self) -> Option<usize> {
        self.menubar
    }

    /// The menus for the global menu bar of Glove, as the screen has them now (what the code
    /// changed with `set` included). The app gives them in `App::menus`:
    ///
    /// ```ignore
    /// fn menus(&self) -> Vec<Menu> { self.form.menus() }
    /// ```
    ///
    /// Hidden parts are left out, and so are the visual faults the file may have: a menu with
    /// nothing in it, a separator at an end or after another.
    pub fn menus(&self) -> Vec<crate::menu::Menu> {
        let Some(mb) = self.menubar else { return Vec::new() };
        let mut out = Vec::new();
        for &m in &self.nodes[mb].children {
            let n = &self.nodes[m];
            if !n.yes("visible", true) {
                continue;
            }
            let items = self.menu_items(m, n.yes("enabled", true));
            if items.is_empty() {
                continue;
            }
            let title = match n.get("role") {
                Some("app") => "@app",
                Some("window") => "@window",
                _ => n.get("title").unwrap_or("").trim(),
            };
            if !title.is_empty() {
                out.push(crate::menu::Menu::new(title, items));
            }
        }
        out
    }

    fn menu_items(&self, m: usize, on: bool) -> Vec<crate::menu::MenuItem> {
        use crate::menu::MenuItem;
        let mut v: Vec<MenuItem> = Vec::new();
        for &c in &self.nodes[m].children {
            let n = &self.nodes[c];
            if !n.yes("visible", true) {
                continue;
            }
            let enabled = on && n.yes("enabled", true);
            match n.tag.as_str() {
                "separator" => {
                    if !v.is_empty() && !matches!(v.last(), Some(MenuItem::Separator)) {
                        v.push(MenuItem::Separator);
                    }
                }
                "item" => {
                    let shortcut = n.get("shortcut").and_then(normalize_shortcut).filter(|s| !s.contains("Super")).unwrap_or_default();
                    let checked = matches!(self.state.get(&c), Some(State::Bool(true)));
                    // Without an id, the place in the file (the app still gets a pick).
                    let id = n.get("id").map(str::to_string).unwrap_or_else(|| format!("@{}", n.start));
                    v.push(MenuItem::Item { id, label: n.get("text").unwrap_or("").to_string(), shortcut, enabled, checked, swatch: None });
                }
                "menu" => {
                    let sub = self.menu_items(c, enabled);
                    if !sub.is_empty() {
                        v.push(MenuItem::Submenu { label: n.get("title").unwrap_or("").to_string(), items: sub, enabled });
                    }
                }
                _ => {}
            }
        }
        while matches!(v.last(), Some(MenuItem::Separator)) {
            v.pop();
        }
        v
    }

    /// The items of the menus, in the order of the file.
    pub fn menu_item_nodes(&self) -> Vec<usize> {
        let mut out = Vec::new();
        fn walk(f: &Form, i: usize, out: &mut Vec<usize>) {
            for &c in &f.nodes[i].children {
                if f.nodes[c].tag == "item" {
                    out.push(c);
                }
                walk(f, c, out);
            }
        }
        if let Some(mb) = self.menubar {
            walk(self, mb, &mut out);
        }
        out
    }

    /// The item (or menu) can be chosen now: it and its menus are visible and enabled.
    pub fn menu_live(&self, i: usize) -> bool {
        let mut k = Some(i);
        while let Some(j) = k {
            let n = &self.nodes[j];
            if n.tag == "menubar" {
                return true;
            }
            if !n.yes("visible", true) || !n.yes("enabled", true) {
                return false;
            }
            k = n.parent;
        }
        false
    }

    /// Chooses the item `id` of the menus, as the menu bar does: `clicked(id)` is true in this
    /// frame, and an item with `checked` changes its mark. False when it cannot be chosen.
    pub fn choose(&mut self, id: &str) -> bool {
        match self.ids.get(id).copied() {
            Some(i) => self.choose_node(i),
            None => false,
        }
    }

    pub(crate) fn choose_node(&mut self, i: usize) -> bool {
        if self.nodes.get(i).is_none_or(|n| n.tag != "item") || !self.menu_live(i) {
            return false;
        }
        if let Some(State::Bool(b)) = self.state.get_mut(&i) {
            *b = !*b;
        }
        self.events.push((i, EventKind::Clicked));
        true
    }

    /// The picks of the menu bar and the shortcuts typed in this frame.
    fn menu_input(&mut self, ui: &Ui) {
        if self.menubar.is_none() {
            return;
        }
        let items = self.menu_item_nodes();
        for a in ui.menu_actions().to_vec() {
            let hit = match a.strip_prefix('@').and_then(|s| s.parse::<usize>().ok()) {
                Some(start) => items.iter().copied().find(|&i| self.nodes[i].start == start && self.nodes[i].get("id").is_none()),
                None => self.ids.get(&a).copied().filter(|i| items.contains(i)),
            };
            if let Some(i) = hit {
                self.choose_node(i);
            }
        }
        for k in ui.keys().to_vec() {
            if k.combo.is_empty() {
                continue;
            }
            let hit = items.iter().copied().find(|&i| self.menu_live(i) && self.nodes[i].get("shortcut").and_then(normalize_shortcut).is_some_and(|s| s == k.combo));
            if let Some(i) = hit {
                self.choose_node(i);
            }
        }
    }

    /// The faults of the menus, with the node of each (in the order of the file).
    pub fn menu_problems(&self) -> Vec<MenuProblem> {
        let mut out = Vec::new();
        let Some(mb) = self.menubar else { return out };
        let mut shortcuts: Vec<(String, usize)> = Vec::new();
        let mut titles: Vec<String> = Vec::new();
        let (mut app, mut window, mut normal) = (false, false, 0);
        for &m in &self.nodes[mb].children {
            let n = &self.nodes[m];
            match n.get("role") {
                Some("app") | Some("window") => {
                    let seen = if n.get("role") == Some("app") { &mut app } else { &mut window };
                    if *seen {
                        out.push(MenuProblem::SameRole { node: m });
                    }
                    *seen = true;
                }
                _ => {
                    let t = n.get("title").unwrap_or("").trim().to_string();
                    if t.is_empty() {
                        out.push(MenuProblem::NoTitle { node: m });
                    } else {
                        let low = t.to_lowercase();
                        if matches!(low.as_str(), "janela" | "window") {
                            out.push(MenuProblem::WindowByName { node: m });
                        } else if titles.contains(&low) {
                            out.push(MenuProblem::SameName { node: m, name: t.clone() });
                        }
                        titles.push(low);
                        if t.chars().count() > MAX_TITLE {
                            out.push(MenuProblem::TooLong { node: m, max: MAX_TITLE });
                        }
                    }
                    if n.yes("visible", true) {
                        normal += 1;
                        if normal == MAX_MENUS + 1 {
                            out.push(MenuProblem::TooManyMenus { node: m });
                        }
                    }
                }
            }
            self.menu_check(m, 1, &mut shortcuts, &mut out);
        }
        out.sort_by_key(|p| self.nodes[p.node()].start);
        out
    }

    fn menu_check(&self, m: usize, depth: usize, shortcuts: &mut Vec<(String, usize)>, out: &mut Vec<MenuProblem>) {
        let n = &self.nodes[m];
        if depth >= 3 {
            out.push(MenuProblem::TooDeep { node: m });
        }
        if depth > 1 {
            if n.get("role").is_some() {
                out.push(MenuProblem::RoleInSubmenu { node: m });
            }
            if n.get("title").unwrap_or("").trim().is_empty() {
                out.push(MenuProblem::NoTitle { node: m });
            }
        }
        let kids = &n.children;
        if !kids.iter().any(|&c| self.nodes[c].tag != "separator") {
            out.push(MenuProblem::Empty { node: m });
        }
        let mut names: Vec<String> = Vec::new();
        for (k, &c) in kids.iter().enumerate() {
            let cn = &self.nodes[c];
            match cn.tag.as_str() {
                "separator" => {
                    let first = k == 0;
                    let last = k + 1 == kids.len();
                    let after_sep = k > 0 && self.nodes[kids[k - 1]].tag == "separator";
                    if first || last || after_sep {
                        out.push(MenuProblem::LooseSeparator { node: c });
                    }
                }
                "item" | "menu" => {
                    let name = if cn.tag == "item" { cn.get("text") } else { cn.get("title") }.unwrap_or("").trim().to_string();
                    if cn.tag == "item" {
                        if name.is_empty() {
                            out.push(MenuProblem::NoText { node: c });
                        }
                        if cn.get("id").is_none_or(|v| v.trim().is_empty()) {
                            out.push(MenuProblem::NoId { node: c });
                        }
                        if let Some(raw) = cn.get("shortcut").filter(|v| !v.trim().is_empty()) {
                            match normalize_shortcut(raw) {
                                None => out.push(MenuProblem::BadShortcut { node: c, shortcut: raw.to_string() }),
                                Some(sc) if sc.contains("Super") => out.push(MenuProblem::SystemShortcut { node: c, shortcut: sc }),
                                Some(sc) => {
                                    let key = sc.rsplit('+').next().unwrap_or("").to_string();
                                    let writes = key.chars().count() == 1 || matches!(key.as_str(), "space" | "Return" | "Tab" | "BackSpace" | "equal" | "minus" | "plus" | "comma" | "period" | "slash" | "semicolon" | "bracketleft" | "bracketright" | "backslash" | "apostrophe" | "grave");
                                    if writes && !sc.contains("Ctrl") && !sc.contains("Alt") {
                                        out.push(MenuProblem::BareKey { node: c, shortcut: sc.clone() });
                                    }
                                    match shortcuts.iter().find(|(s, _)| *s == sc) {
                                        Some((_, other)) => out.push(MenuProblem::SameShortcut { node: c, other: *other, shortcut: sc }),
                                        None => shortcuts.push((sc, c)),
                                    }
                                }
                            }
                        }
                    }
                    if !name.is_empty() {
                        if name.chars().count() > MAX_TEXT {
                            out.push(MenuProblem::TooLong { node: c, max: MAX_TEXT });
                        }
                        let low = name.to_lowercase();
                        if names.contains(&low) {
                            out.push(MenuProblem::SameName { node: c, name });
                        }
                        names.push(low);
                    }
                    if cn.tag == "menu" {
                        self.menu_check(c, depth + 1, shortcuts, out);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;
    use crate::menu::{Menu, MenuItem};

    const MENUS: &str = r#"<screen title="Notes">
  <menubar>
    <menu role="app">
      <item id="prefs" text="Preferences…" shortcut="ctrl+,"/>
    </menu>
    <menu title="File">
      <item id="new" text="New" shortcut="Ctrl+N"/>
      <separator/>
      <menu title="Open Recent">
        <item id="r1" text="a.txt"/>
      </menu>
      <separator/>
      <separator/>
      <item id="hidden" text="Hidden" visible="no"/>
    </menu>
    <menu title="View">
      <item id="bar" text="Show Toolbar" checked="yes"/>
    </menu>
    <menu title="Empty"/>
  </menubar>
  <button id="ok" text="OK"/>
</screen>"#;

    #[test]
    fn the_menus_go_to_the_bar_without_their_faults() {
        let f = Form::parse(MENUS).unwrap();
        // Not a child of the screen: not drawn in the window.
        assert_eq!(f.nodes()[0].children.len(), 1);
        let m = f.menus();
        assert_eq!(m.len(), 3, "{m:?}");
        assert_eq!(m[0], Menu::app(vec![MenuItem::new("prefs", "Preferences…", "Ctrl+comma")]));
        assert_eq!(m[1].title, "File");
        // The two separators in a row and the one at the end (before the hidden item) go.
        assert_eq!(m[1].items, vec![MenuItem::new("new", "New", "Ctrl+N"), MenuItem::Separator, MenuItem::submenu("Open Recent", vec![MenuItem::new("r1", "a.txt", "")])]);
        assert_eq!(m[2].items, vec![MenuItem::new("bar", "Show Toolbar", "").checked(true)]);
    }

    #[test]
    fn choosing_an_item_is_a_click_and_changes_its_mark() {
        let mut f = Form::parse(MENUS).unwrap();
        assert!(f.checked("bar"));
        assert!(f.choose("bar"));
        assert!(f.clicked("bar"));
        assert!(!f.checked("bar"));
        assert!(!f.choose("hidden"), "a hidden item cannot be chosen");
        assert!(!f.choose("ok"), "a button is not an item");
        f.set("new", "enabled", "no");
        assert!(!f.choose("new"));
        assert!(matches!(&f.menus()[1].items[0], MenuItem::Item { enabled: false, .. }));
    }

    #[test]
    fn the_parts_of_the_menus_go_in_their_places() {
        for (src, what) in [
            (r#"<screen><column><menubar/></column></screen>"#, "inside <screen>"),
            (r#"<screen><menubar/><menubar/></screen>"#, "one <menubar>"),
            (r#"<screen><menubar><item id="a" text="A"/></menubar></screen>"#, "inside a <menu>"),
            (r#"<screen><menubar><menu title="F"><button text="B"/></menu></menubar></screen>"#, "takes <item>"),
            (r#"<screen><menubar><menu title="F"><item id="a" text="A" width="20"/></menu></menubar></screen>"#, "no attribute"),
            (r#"<screen><item id="a" text="A"/></screen>"#, "inside a <menu>"),
        ] {
            let e = Form::parse(src).err().unwrap_or_else(|| panic!("{src} should fail"));
            assert!(e.msg.contains(what), "{src}: {}", e.msg);
        }
        // Outside the menus, `<menu>` is still the old dropdown.
        let f = Form::parse(r#"<tela><menu id="p" itens="A|B"/></tela>"#).unwrap();
        assert_eq!(f.nodes()[1].tag, "dropdown");
        // The Portuguese names.
        let f = Form::parse(r#"<tela><barra-de-menus><menu titulo="Arquivo"><item id="s" texto="Salvar" atalho="Ctrl+S"/></menu><menu papel="janela"><item id="z" texto="Z"/></menu></barra-de-menus></tela>"#).unwrap();
        assert_eq!(f.menus()[0].items, vec![MenuItem::new("s", "Salvar", "Ctrl+S")]);
        assert_eq!(f.menus()[1].title, "@window");
    }

    #[test]
    fn shortcuts_have_one_name() {
        for (a, b) in [("ctrl+shift+s", "Ctrl+Shift+S"), ("Shift+Ctrl+S", "Ctrl+Shift+S"), ("Ctrl+=", "Ctrl+equal"), ("Ctrl++", "Ctrl+plus"), ("f5", "F5"), ("Alt+Del", "Alt+Delete"), ("cmd+q", "Super+Q"), ("", "")] {
            assert_eq!(normalize_shortcut(a).as_deref(), Some(b), "{a}");
        }
        assert_eq!(normalize_shortcut("Ctrl+Banana"), None);
        assert_eq!(normalize_shortcut("Hyper+S"), None);
    }

    #[test]
    fn the_rules_of_the_menus() {
        let src = r#"<screen>
  <menubar>
    <menu title="File">
      <separator/>
      <item id="a" text="Save" shortcut="Ctrl+S"/>
      <item id="b" text="Save" shortcut="ctrl+s"/>
      <item text="No id" shortcut="S"/>
      <item id="c" text="" shortcut="Super+K"/>
      <item id="d" text="D" shortcut="Ctrl+Banana"/>
      <menu title="Sub"><menu title="Deeper"><item id="e" text="E"/></menu></menu>
    </menu>
    <menu title="Window"><item id="w" text="W"/></menu>
    <menu title=""/>
  </menubar>
</screen>"#;
        let f = Form::parse(src).unwrap();
        let p = f.menu_problems();
        let kinds: Vec<&str> = p
            .iter()
            .map(|p| match p {
                MenuProblem::LooseSeparator { .. } => "sep",
                MenuProblem::SameName { .. } => "name",
                MenuProblem::SameShortcut { .. } => "same-key",
                MenuProblem::NoId { .. } => "no-id",
                MenuProblem::BareKey { .. } => "bare",
                MenuProblem::NoText { .. } => "no-text",
                MenuProblem::SystemShortcut { .. } => "super",
                MenuProblem::BadShortcut { .. } => "bad",
                MenuProblem::TooDeep { .. } => "deep",
                MenuProblem::WindowByName { .. } => "window",
                MenuProblem::NoTitle { .. } => "no-title",
                MenuProblem::Empty { .. } => "empty",
                _ => "other",
            })
            .collect();
        for k in ["sep", "name", "same-key", "no-id", "bare", "no-text", "super", "bad", "deep", "window", "no-title", "empty"] {
            assert!(kinds.contains(&k), "{k} missing in {kinds:?}");
        }
        assert!(!kinds.contains(&"other"), "{kinds:?}");
        // A clean bar has none.
        assert!(Form::parse(MENUS).unwrap().menu_problems().iter().all(|p| matches!(p, MenuProblem::LooseSeparator { .. } | MenuProblem::Empty { .. })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_offered_is_one_the_kit_takes() {
        // Each value of each list, in a component that takes the attribute: no warning.
        let cases: &[(&str, &str, &str)] = &[
            ("button", "enabled", "<constraints width=\"fill\" height=\"fill\"><button id=\"x\" text=\"a\" top=\"parent.top\" start=\"parent.start\" {}/></constraints>"),
            ("button", "visible", "<constraints width=\"fill\" height=\"fill\"><button id=\"x\" text=\"a\" top=\"parent.top\" start=\"parent.start\" {}/></constraints>"),
            ("button", "width", "<constraints width=\"fill\" height=\"fill\"><button id=\"x\" text=\"a\" top=\"parent.top\" start=\"parent.start\" end=\"parent.end\" {}/></constraints>"),
            ("column", "gravity", "<column {}><label text=\"a\"/></column>"),
            ("button", "chain-h", "<constraints width=\"fill\" height=\"fill\"><button id=\"x\" text=\"a\" start=\"parent.start\" end=\"y.start\" top=\"parent.top\" {}/><button id=\"y\" text=\"b\" start=\"x.end\" end=\"parent.end\" top=\"parent.top\"/></constraints>"),
            ("guide", "orientation", "<constraints width=\"fill\" height=\"fill\"><guide id=\"g\" position=\"50%\" {}/></constraints>"),
            ("barrier", "side", "<constraints width=\"fill\" height=\"fill\"><button id=\"a\" text=\"a\" top=\"parent.top\" start=\"parent.start\"/><barrier id=\"b\" ids=\"a\" {}/></constraints>"),
            ("scroll", "direction", "<scroll {}><label text=\"a\"/></scroll>"),
        ];
        for (tag, attr, body) in cases {
            for v in choices(tag, attr).unwrap().values() {
                let src = format!("<screen>{}</screen>", body.replace("{}", &format!("{attr}=\"{v}\"")));
                let f = Form::parse(&src).unwrap_or_else(|e| panic!("{attr}={v}: {e}"));
                assert!(f.build_problems().is_empty(), "{attr}={v}: {:?}", f.build_problems());
            }
        }
        for v in choices("screen", "resize").unwrap().values() {
            assert!(Form::parse(&format!("<screen width=\"100\" height=\"100\" resize=\"{v}\"/>")).is_ok());
        }
        assert_eq!(choices("screen", "width"), None);
        assert_eq!(choices("label", "text"), None);
    }

    #[test]
    fn the_style_in_files_of_its_own() {
        let d = std::env::temp_dir().join(format!("gform-css-{}", std::process::id()));
        std::fs::create_dir_all(d.join("screens")).unwrap();
        std::fs::create_dir_all(d.join("styles")).unwrap();
        std::fs::write(d.join("styles/common.css"), ".op { background: #111; color: #fff; }").unwrap();
        std::fs::write(d.join("styles/dark.css"), ".op { background: #222; }").unwrap();
        let src = "<screen>\n  <style src=\"../styles/common.css\"/>\n  <style src=\"../styles/dark.css\"/>\n  <button id=\"a\" class=\"op\"/>\n</screen>";
        std::fs::write(d.join("screens/main.gform"), src).unwrap();
        let f = Form::load(d.join("screens/main.gform")).unwrap();
        let st = node_style(&f.sheet, &f.nodes[f.ids["a"]], crate::formcss::State::Normal);
        // The later file wins at the same weight; the rest of the first one stays.
        assert_eq!((st["background"].as_str(), st["color"].as_str()), ("#222", "#fff"));
        assert_eq!(f.style_files().len(), 2);
        // Built into the program: by the src as written, no file read.
        let f = Form::parse_with(src, &[("../styles/common.css", ".op { color: red; }"), ("../styles/dark.css", "")]).unwrap();
        assert_eq!(node_style(&f.sheet, &f.nodes[f.ids["a"]], crate::formcss::State::Normal)["color"], "red");
        assert!(f.style_files().is_empty());
        // An error of the file says the file and its line, at the line of its <style>.
        std::fs::write(d.join("styles/dark.css"), "\n.op { colour: red; }").unwrap();
        let e = Form::load(d.join("screens/main.gform")).err().unwrap();
        assert_eq!(e.line, 3);
        assert!(e.msg.starts_with("../styles/dark.css:2:"), "{}", e.msg);
        // A missing file, and a <style src> with CSS inside too.
        assert!(Form::parse_in("<screen><style src=\"no.css\"/></screen>", Some(&d)).is_err());
        std::fs::write(d.join("x.css"), "").unwrap();
        assert!(Form::parse_in("<screen><style src=\"x.css\">a{}</style></screen>", Some(&d)).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_style_of_a_screen() {
        let src = "<screen>\n  <style>\n    .op { background: #ff9f0a; border-radius: 50%; }\n    .op.lit { background: white; }\n  </style>\n  <button id=\"add\" text=\"+\" class=\"op\"/>\n</screen>";
        let mut f = Form::parse(src).unwrap();
        let n = &f.nodes[f.ids["add"]];
        assert_eq!(node_style(&f.sheet, n, crate::formcss::State::Normal)["background"], "#ff9f0a");
        f.set("add", "class", "op lit");
        let n = &f.nodes[f.ids["add"]];
        assert_eq!(node_style(&f.sheet, n, crate::formcss::State::Normal)["background"], "white");
        // The <style> is not a child of the screen (it is not drawn).
        assert!(f.nodes[0].children.iter().all(|&k| f.nodes[k].tag != "style"));
        // An error of the CSS is at its line of the file.
        let e = Form::parse("<screen>\n  <style>\n    .op {\n      colour: red;\n    }\n  </style>\n</screen>").err().unwrap();
        assert_eq!(e.line, 4, "{e}");
        assert!(Form::parse("<screen><column><style>a{}</style></column></screen>").is_err());
    }

    const CADASTRO: &str = r#"<tela titulo="Cadastro">
  <!-- os dados -->
  <grade colunas="2" largura-rotulo="90">
    <rotulo texto="Nome:"/> <campo id="nome" valor="Ana"/>
    <rotulo texto="Plano:"/> <menu id="plano" itens="Grátis|Pro" selecionado="1"/>
  </grade>
  <caixa id="avisos" texto="Receber avisos" marcado="yes"/>
  <linha><botao id="salvar" texto="Salvar" padrao="yes"/></linha>
</tela>"#;

    #[test]
    fn le_a_tela_com_ids_e_posicoes() {
        let f = Form::parse(CADASTRO).unwrap();
        assert_eq!(f.title(), "Cadastro");
        assert_eq!(f.text("nome"), "Ana");
        assert_eq!(f.selected("plano"), Some(1));
        assert!(f.checked("avisos"));
        let salvar = f.node("salvar").unwrap();
        assert_eq!((salvar.line, salvar.col), (8, 10));
        assert_eq!(&CADASTRO[salvar.start..salvar.start + 6], "<botao");
    }

    #[test]
    fn sabe_onde_cada_parte_esta_no_texto() {
        // O desenhador edita o texto nesses lugares, sem reescrever o arquivo.
        let src = "<tela titulo=\"T\">\n  <linha>\n    <botao id=\"ok\" texto=\"OK\"/>\n  </linha>\n  <separador />\n</tela>\n";
        let f = Form::parse(src).unwrap();
        let ok = f.node("ok").unwrap();
        assert_eq!(&src[ok.start..ok.end], "<botao id=\"ok\" texto=\"OK\"/>");
        assert_eq!(&src[ok.values[1].clone()], "OK");
        assert_eq!(&src[ok.attr_at..ok.attr_at + 2], "/>");
        let linha = &f.nodes()[ok.parent.unwrap()];
        assert_eq!(linha.tag, "row");
        assert_eq!(&src[linha.inner_end..linha.inner_end + 8], "</linha>");
        let sep = &f.nodes()[2 + 1];
        assert_eq!(sep.tag, "separator");
        assert_eq!(&src[sep.attr_at..sep.end], " />");
        let tela = &f.nodes()[0];
        assert_eq!(&src[tela.attr_at..tela.attr_at + 1], ">");
        assert_eq!(&src[tela.inner_end..tela.end], "</tela>");
    }

    #[test]
    fn os_erros_dizem_onde() {
        let e = Form::parse("<tela>\n  <botao txt=\"x\"/>\n</tela>").err().unwrap();
        assert_eq!((e.line, e.col), (2, 3));
        assert!(e.msg.contains("txt"), "{}", e.msg);
        let e = Form::parse("<tela>\n<janela/></tela>").err().unwrap();
        assert!(e.msg.contains("janela"));
        let e = Form::parse("<tela><campo id=\"a\"/><campo id=\"a\"/></tela>").err().unwrap();
        assert!(e.msg.contains("duas vezes"));
        let e = Form::parse("<coluna/>").err().unwrap();
        assert!(e.msg.contains("raiz"));
        let e = Form::parse("<tela><botao></tela>").err().unwrap();
        assert_eq!(e.line, 1);
    }

    #[test]
    fn muda_pelo_id() {
        let mut f = Form::parse(CADASTRO).unwrap();
        assert!(f.set_text("nome", "Bia"));
        assert_eq!(f.text("nome"), "Bia");
        assert!(f.set("avisos", "checked", "no"));
        assert!(!f.checked("avisos"));
        assert!(f.set_text("salvar", "Gravar"));
        assert_eq!(f.text("salvar"), "Gravar");
        assert!(!f.set("nada", "text", "x"));
    }

    #[test]
    fn le_cem_componentes_rapido() {
        let mut src = String::from("<tela><coluna>");
        for k in 0..100 {
            src.push_str(&format!("<campo id=\"c{k}\" valor=\"{k}\" largura=\"200\" dica=\"campo {k}\"/>\n"));
        }
        src.push_str("</coluna></tela>");
        let t = std::time::Instant::now();
        let n = 20;
        for _ in 0..n {
            Form::parse(&src).unwrap();
        }
        let each = t.elapsed() / n;
        // A meta é menos de 1 ms, no build otimizado (`cargo test --release`); sem otimização e com os
        // outros testes em paralelo, só um limite largo.
        assert!(each.as_micros() < if cfg!(debug_assertions) { 50_000 } else { 1000 }, "{each:?}");
    }

    #[test]
    fn a_variant_changes_the_screen_below_its_width() {
        let src = r#"<screen padding="0">
  <constraints width="fill" height="300">
    <list id="list" items="A|B" top="parent.top" start="parent.start" width="200"/>
    <panel id="detail" top="parent.top" start="list.end" end="parent.end" width="match"/>
  </constraints>
  <variant max-width="599">
    <set id="detail" visible="gone"/>
    <set id="list" end="parent.end" width="match"/>
  </variant>
</screen>"#;
        let mut f = Form::parse(src).unwrap();
        assert_eq!(f.nodes()[0].children.len(), 1, "the variant is not drawn");
        assert!(f.variants_for(800.0, 600.0).is_empty());
        assert_eq!(f.variants_for(400.0, 600.0), vec![0]);
        f.apply_variants(400.0, 600.0);
        assert_eq!(f.node("detail").unwrap().attr("visible"), Some("gone"));
        assert_eq!(f.node("list").unwrap().attr("width"), Some("match"));
        f.apply_variants(800.0, 600.0);
        assert_eq!(f.node("detail").unwrap().attr("visible"), None);
        assert_eq!(f.node("list").unwrap().attr("width"), Some("200"));
        assert!(f.build_problems().is_empty(), "{:?}", f.build_problems());
        // A <set> of an id that does not exist, or out of a <variant>, is an error.
        assert!(Form::parse("<screen><variant><set id=\"x\" visible=\"gone\"/></variant></screen>").is_err());
        assert!(Form::parse("<screen><set id=\"x\"/></screen>").is_err());
    }
}
