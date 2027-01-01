//! Widgets em modo imediato: o app descreve a tela a cada quadro e o kit
//! desenha e responde ao mouse/teclado. Só redesenha quando há evento.

use glove_config::tr;
use std::collections::HashMap;

use crate::menu::MenuItem;
use crate::text::TextBuffer;
use glove_paint::{
    draw::*,
    icons::{self, Glyph, Icon},
    Color, Fonts, Theme,
};

pub type Id = u64;

mod code_view;
pub use code_view::{CodeColors, CodeLook, CodeResponse, CodeViewState, Decorate, LineStyle, Phantom, Plain, Underline};

/// Tipo de alerta: o ícone grande à esquerda.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    /// Aviso comum: só o ícone do app.
    Note,
    /// Cuidado (ex.: perder alterações): triângulo amarelo com o ícone do app no canto.
    Caution,
    /// Problema grave: placa vermelha.
    Stop,
}

/// Height of each further line of a check box or radio label that wraps.
const TOGGLE_LINE: f32 = 16.0;

/// Quebra `text` em linhas que cabem em `max` (respeitando quebras de linha do texto).
fn wrap_lines(fonts: &Fonts, text: &str, px: f32, bold: bool, max: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if fonts.measure(&test, px, bold) > max && !line.is_empty() {
                out.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = test;
            }
        }
        out.push(line);
    }
    out
}

/// Marcas de um slider: quantas, rótulos (posição de 0 a 1, texto) e se o valor
/// pula de marca em marca.
pub struct Ticks<'a> {
    pub count: usize,
    pub labels: &'a [(f32, &'a str)],
    pub snap: bool,
}

/// Trilho fino e afundado dos sliders (no moderno, liso e claro, sem o brilho).
fn slider_track(c: &mut Canvas, t: Rect) {
    if glove_paint::theme::modern() {
        let dark = glove_paint::theme::dark();
        c.fill(rrect(t.x, t.y, t.w, t.h, t.h / 2.0), &solid(if dark { rgba(255, 255, 255, 40) } else { rgba(0, 0, 0, 36) }));
        return;
    }
    c.fill(rrect(t.x, t.y, t.w, t.h, t.h / 2.0), &vgrad(t.y, t.y + t.h, &[(0.0, rgba(120, 120, 126, 255)), (1.0, rgba(190, 190, 196, 255))]));
    c.hline(t.x + 2.0, t.y + t.h, t.w - 4.0, rgba(255, 255, 255, 200));
}


/// Conteúdo de uma parte do segmentado.
enum SegLabel<'a> {
    Glyph(Glyph),
    Text(&'a str),
}

/// Altura do cabeçalho das tabelas e recuo de cada nível da árvore.
pub const TABLE_HEADER_H: f32 = 17.0;
pub const TABLE_INDENT: f32 = 16.0;
/// Raio dos cantos das áreas fundas (listas no Moderno).
const WELL_R: f32 = 6.0;

/// Coluna de uma tabela. `width` é relativa (as larguras dividem a área na proporção).
/// `right` alinha à direita (números) e faz a primeira ordenação ser decrescente.
pub struct Column<'a> {
    pub title: &'a str,
    pub width: f32,
    pub right: bool,
    pub sortable: bool,
    /// Largura mínima em pontos ao arrastar as divisórias do cabeçalho.
    pub min: f32,
}

/// Largura mínima padrão de uma coluna ao arrastar (pontos).
pub const COLUMN_MIN_W: f32 = 48.0;

impl<'a> Column<'a> {
    pub fn new(title: &'a str, width: f32) -> Self {
        Self { title, width, right: false, sortable: true, min: COLUMN_MIN_W }
    }
    /// Largura mínima em pontos (arrastando as divisórias).
    pub fn min_w(mut self, w: f32) -> Self {
        self.min = w;
        self
    }
    /// Alinhada à direita (números).
    pub fn right(mut self) -> Self {
        self.right = true;
        self
    }
    pub fn fixed(mut self) -> Self {
        self.sortable = false;
        self
    }
}

/// A tile of a retained scrolling layer (`Ui::scroll_layer`): its canvas, the key of
/// what it shows and a number that changes each time it is painted again.
pub(crate) struct Layer {
    pub(crate) canvas: Canvas,
    key: u64,
    pub(crate) version: u64,
    /// Painted in GPU mode: the list of commands (the canvas has nothing).
    pub(crate) cmds: Option<Vec<glove_paint::gpu::GCmd>>,
}

/// A visible tile in this frame (GPU layers): which one, its painting, where it goes (logical,
/// in the window) and which pixel rows of it show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LayerPlace {
    pub tid: u64,
    pub version: u64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub src_y: i32,
    pub h_px: i32,
    /// Shown stretched (`scroll_layer_stretched`): the part of the tile that shows (x, y, w,
    /// h in its pixels) and the height it takes in the window (logical).
    pub stretch: Option<([f32; 4], f32)>,
}

/// Linha de uma tabela. `children`: `None` = folha, `Some(aberta)` = tem filhos
/// (mostra o triângulo). `depth` é o nível na árvore (recuo).
#[derive(Clone, Default)]
pub struct TableRow {
    pub cells: Vec<String>,
    pub icon: Option<Icon>,
    pub depth: u16,
    pub children: Option<bool>,
    /// Cor da linha (rótulo do Arquivos), por baixo da seleção.
    pub tint: Option<Color>,
}

/// Estado da tabela guardado pelo app: rolagem e ordenação (coluna, crescente).
#[derive(Clone, Debug, Default)]
pub struct TableState {
    pub scroll: f32,
    pub sort: Option<(usize, bool)>,
    /// Larguras escolhidas arrastando as divisórias (frações que somam 1). Vazio, ou com
    /// outro número de colunas, valem as larguras das `Column`. O app guarda e devolve.
    pub widths: Vec<f32>,
    view_h: f32,
    row_h: f32,
    /// Arraste de uma divisória: qual (entre a coluna j-1 e a j), onde começou e as
    /// frações de antes.
    drag: Option<(usize, f32, Vec<f32>)>,
}

/// As frações depois de arrastar a divisória `j` (entre as colunas j-1 e j) por `dx`
/// pontos numa tabela de `total` pontos: só as duas vizinhas mudam, nenhuma fica abaixo
/// do seu mínimo (`mins`, em pontos) e a soma continua 1.
pub fn drag_column_widths(start: &[f32], mins: &[f32], j: usize, dx: f32, total: f32) -> Vec<f32> {
    let mut w = start.to_vec();
    if j == 0 || j >= w.len() || total <= 0.0 {
        return w;
    }
    let (a, b) = (w[j - 1] * total, w[j] * total);
    let (ma, mb) = (mins.get(j - 1).copied().unwrap_or(0.0), mins.get(j).copied().unwrap_or(0.0));
    let lo = (ma - a).min(0.0);
    let hi = (b - mb).max(0.0);
    let d = dx.clamp(lo, hi);
    w[j - 1] = (a + d) / total;
    w[j] = (b - d) / total;
    w
}

impl TableState {
    pub fn sorted_by(col: usize, ascending: bool) -> Self {
        Self { sort: Some((col, ascending)), ..Self::default() }
    }
    /// Rola o mínimo para a linha `i` ficar visível (ex.: depois das setas).
    pub fn reveal(&mut self, i: usize) {
        if self.row_h <= 0.0 {
            return;
        }
        let y = i as f32 * self.row_h;
        if y < self.scroll {
            self.scroll = y;
        } else if y + self.row_h > self.scroll + self.view_h {
            self.scroll = y + self.row_h - self.view_h;
        }
    }
}

/// Aparência da tabela.
pub struct TableStyle {
    pub row_h: f32,
    pub px: f32,
    /// Linhas alternadas em azul-claro (Monitor); o Arquivos não usa.
    pub zebra: bool,
    /// Outras linhas escolhidas além da principal (Ctrl/Shift + clique no Arquivos).
    pub also: Vec<usize>,
}

impl Default for TableStyle {
    fn default() -> Self {
        Self { row_h: 18.0, px: 11.0, zebra: true, also: Vec::new() }
    }
}

/// O que aconteceu na tabela neste quadro.
#[derive(Clone, Copy, Debug, Default)]
pub struct TableResponse {
    /// Linha clicada (selecionar).
    pub pressed: Option<usize>,
    /// Clique duplo numa linha (abrir).
    pub double: Option<usize>,
    /// Triângulo clicado (abrir/fechar).
    pub toggled: Option<usize>,
    /// A ordenação mudou (o app reordena as linhas).
    pub sorted: bool,
    /// Terminou o arraste de uma divisória: `state.widths` tem as larguras novas (guardar).
    pub resized: bool,
}

/// Triângulo de abrir/fechar (▸ fechado, ▾ aberto), centrado em (cx, cy).
pub fn disclosure_triangle(c: &mut Canvas, cx: f32, cy: f32, open: bool, color: Color) {
    let mut pb = glove_paint::tiny_skia::PathBuilder::new();
    if open {
        pb.move_to(cx - 4.5, cy - 2.5);
        pb.line_to(cx + 4.5, cy - 2.5);
        pb.line_to(cx, cy + 3.5);
    } else {
        pb.move_to(cx - 2.5, cy - 4.5);
        pb.line_to(cx + 3.5, cy);
        pb.line_to(cx - 2.5, cy + 4.5);
    }
    pb.close();
    c.fill(pb.finish(), &solid(color));
}

/// Altura do campo de busca.
pub const SEARCH_H: f32 = 22.0;
/// Tamanho de cada parte do controle segmentado.
pub const SEGMENT_W: f32 = 28.0;
pub const SEGMENT_H: f32 = 22.0;

/// Altura da barra de progresso.
pub const PROGRESS_H: f32 = 12.0;

/// Fase de uma animação de `period_ms` (0 a 1), pelo relógio: todas andam juntas
/// e não precisam guardar estado.
fn anim_phase(period_ms: u64) -> f32 {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    (ms % period_ms) as f32 / period_ms as f32
}

/// Largura da barra de rolagem (15 pt, como na era).
pub const SCROLLBAR_W: f32 = 15.0;
const SCROLL_ARROW_H: f32 = 15.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, (px, py): (f32, f32)) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// Resultado de `Ui::hit`.
/// O que aconteceu na faixa de abas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAction {
    Select(usize),
    Close(usize),
    New,
}

/// Altura da faixa de abas.
pub const TAB_STRIP_H: f32 = 24.0;

/// The look of a button in one state, as the style of a screen says (`Ui::styled_button`).
#[derive(Clone, Copy, Debug)]
pub struct KeyLook {
    pub background: Option<Color>,
    pub color: Color,
    pub radius: f32,
    pub border: Option<(f32, Color)>,
    pub px: f32,
    pub bold: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Response {
    pub hover: bool,
    /// Botão pressionado sobre a área (segurando).
    pub down: bool,
    /// Acabou de pressionar neste quadro.
    pub pressed: bool,
    /// Soltou sobre a área (clique completo).
    pub clicked: bool,
    /// Segundo clique rápido (clique duplo), no momento de pressionar.
    pub double: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// Qualquer outra tecla (para capturar atalhos): nome do keysym.
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
}

/// Uma tecla com modificadores, já formatada como atalho ("Super+Shift+Q").
#[derive(Clone, Debug)]
pub struct KeyPress {
    pub key: Key,
    pub combo: String,
}

/// What happened to a key (the raw input: [`Ui::raw_keys`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawKeyState {
    Pressed,
    /// The repetition of a held key.
    Repeated,
    Released,
}

/// A key as the keyboard sent it, for whoever passes the input on to another program (the
/// page of a browser): the keyboard code (evdev, the `wl_keyboard.key`), the XKB keysym, the
/// text it produces (with the dead keys already composed) and the formatted shortcut (empty
/// for the released key and for the modifier keys).
#[derive(Clone, Debug)]
pub struct RawKey {
    pub state: RawKeyState,
    pub keycode: u32,
    pub keysym: u32,
    pub text: Option<String>,
    pub combo: String,
}

/// Estado de entrada acumulado entre dois quadros.
#[derive(Default)]
pub struct Input {
    /// A janela tem o foco do teclado (é a janela ativa).
    pub active: bool,
    /// The keys of this frame as the keyboard sent them (press, repeat, release).
    pub raw_keys: Vec<RawKey>,
    /// The scrolling of this frame came from a touchpad (`wl_pointer.axis_source` finger or
    /// continuous), and not from the wheel.
    pub scroll_touchpad: bool,
    pub pos: (f32, f32),
    pub inside: bool,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    /// O mouse se moveu neste quadro.
    pub moved: bool,
    pub scroll: f32,
    /// 1 = clique simples, 2 = duplo, 3 = triplo (no quadro do clique).
    pub clicks: u8,
    pub keys: Vec<KeyPress>,
    /// Itens de menu (sem atalho) escolhidos na barra de menu.
    pub menu_actions: Vec<String>,
    pub text: String,
    pub mods: Mods,
    /// Botão direito pressionado neste quadro (não conta como clique comum).
    pub right_pressed: bool,
    /// Right button released in this frame.
    pub right_released: bool,
    /// The scrolling gesture of the touchpad ended in this frame (`wl_pointer.axis_stop`).
    pub scroll_stop: bool,
    /// A janela está em zoom (maximizada pelo Glove).
    pub maximized: bool,
    /// The window is in fullscreen (the compositor confirmed it).
    pub fullscreen: bool,
    /// Botão do meio pressionado / solto neste quadro.
    pub middle_pressed: bool,
    pub middle_released: bool,
    /// Rolagem para os lados neste quadro (positivo = para a direita).
    pub scroll_x: f32,
    /// The wheel steps of this frame (vertical, horizontal; positive = down, right), from
    /// `wl_pointer.axis_value120` (a fraction of a step on a high-resolution wheel) or
    /// `axis_discrete`. Zero for a touchpad, and on GTK.
    pub wheel_steps: (f32, f32),
    /// O teclado está num widget do sistema dentro da janela (backend GTK: a página de
    /// um navegador), não nos do kit.
    pub native_focus: bool,
    /// The pinch of two fingers in this frame: the logarithm of the change of scale
    /// (positive = the fingers opened).
    pub pinch: f32,
}

impl Input {
    /// Houve clique ou tecla neste quadro?
    pub fn has_events(&self) -> bool {
        self.pressed || self.released || self.right_pressed || self.right_released || self.scroll_stop || self.middle_pressed || self.middle_released || self.scroll != 0.0 || self.scroll_x != 0.0 || !self.keys.is_empty() || !self.text.is_empty() || !self.menu_actions.is_empty() || self.pinch != 0.0
    }

    pub fn end_frame(&mut self) {
        self.pinch = 0.0;
        self.pressed = false;
        self.right_pressed = false;
        self.right_released = false;
        self.scroll_stop = false;
        self.middle_pressed = false;
        self.middle_released = false;
        self.scroll_x = 0.0;
        self.wheel_steps = (0.0, 0.0);
        self.released = false;
        self.scroll = 0.0;
        self.moved = false;
        self.clicks = 0;
        self.keys.clear();
        self.raw_keys.clear();
        self.scroll_touchpad = false;
        self.menu_actions.clear();
        self.text.clear();
    }
}

pub(crate) struct PopupState {
    /// Aberto neste quadro: ignora o clique que o abriu.
    fresh: bool,
    pub(crate) id: Id,
    /// Onde a lista aparece dentro da janela (o desenho de reserva).
    rect: Rect,
    pub(crate) items: Vec<String>,
    pub(crate) selected: usize,
    /// O botão da lista, em coordenadas da janela (a superfície própria se alinha a ele).
    pub(crate) anchor: Rect,
    /// Superfície própria (xdg_popup): `None` = ainda não tentada (a plataforma abre
    /// depois do quadro), `Some(true)` = aberta, `Some(false)` = não deu, a lista é
    /// desenhada dentro da janela, como antes.
    pub(crate) native: Option<bool>,
}

/// Altura de cada item da lista suspensa e a folga em cima e embaixo.
pub(crate) const POPUP_ITEM_H: f32 = 20.0;
pub(crate) const POPUP_PAD: f32 = 4.0;
/// Faixa das setas de rolagem da lista mais alta que a tela (como no Tiger).
pub(crate) const POPUP_ARROW_H: f32 = 18.0;

/// Desenha a lista suspensa aberta em `r`: sombra, fundo, itens (o atual com ✓ e o
/// que está sob o mouse aceso). `scroll` desloca os itens para cima; `arrows` diz se
/// há setas de rolagem em cima e embaixo (mais itens naquela direção). É o mesmo
/// desenho dentro da janela (reserva) e na superfície própria.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_popup_list(c: &mut Canvas, fonts: &Fonts, theme: &Theme, r: Rect, items: &[String], selected: usize, hover: Option<usize>, scroll: f32, arrows: (bool, bool)) {
    let item_h = POPUP_ITEM_H;
    if let Some(sh) = Canvas::shadow_gpu(-10.0, 0.0, r.w + 20.0, r.h + 12.0, r.w, r.h, &ShadowSpec { blur: 10.0, offset_y: 3.0, radius: 5.0, alpha: 0.35 }, c.scale) {
        c.draw_canvas(&sh, r.x - 10.0, r.y);
    }
    let bg = rgba(255, 255, 255, 245);
    c.fill(rrect(r.x, r.y, r.w, r.h, 5.0), &solid(bg));
    c.stroke(rrect(r.x, r.y, r.w, r.h, 5.0), &solid(rgba(0, 0, 0, 60)), 1.0 / c.scale);
    // Com rolagem, os itens ficam entre as faixas das setas (recortados).
    let (top, bottom) = (r.y + if arrows.0 { POPUP_ARROW_H } else { 0.0 }, r.y + r.h - if arrows.1 { POPUP_ARROW_H } else { 0.0 });
    let clipped = scroll > 0.0 || arrows.0 || arrows.1;
    if clipped {
        let s = c.scale;
        c.set_clip(Some([(r.x * s).floor() as i32, (top * s).floor() as i32, ((r.x + r.w) * s).ceil() as i32, (bottom * s).ceil() as i32]));
    }
    let first = ((scroll - POPUP_PAD) / item_h).floor().max(0.0) as usize;
    for (i, it) in items.iter().enumerate().skip(first) {
        let y = r.y + POPUP_PAD + i as f32 * item_h - scroll;
        if y >= bottom {
            break;
        }
        let hot = hover == Some(i);
        if hot {
            c.fill_rect(r.x, y, r.w, item_h, &vgrad(y, y + item_h, &[(0.0, lighten(theme.accent, 0.2)), (1.0, darken(theme.accent, 0.1))]));
        }
        let color = if hot { Color::WHITE } else { ink() };
        if i == selected {
            fonts.draw(c, "✓", r.x + 6.0, y + 15.0, 13.0, false, color);
        }
        fonts.draw(c, it, r.x + 22.0, y + 15.0, 13.0, false, color);
    }
    if clipped {
        c.set_clip(None);
    }
    // Setas de rolagem: um triângulo no meio da faixa.
    for (on, y0, up) in [(arrows.0, r.y, true), (arrows.1, r.y + r.h - POPUP_ARROW_H, false)] {
        if !on {
            continue;
        }
        let (cx, cy) = (r.x + r.w / 2.0, y0 + POPUP_ARROW_H / 2.0);
        let d = if up { -1.0 } else { 1.0 };
        let mut pb = glove_paint::tiny_skia::PathBuilder::new();
        pb.move_to(cx - 5.0, cy - 2.5 * d);
        pb.line_to(cx + 5.0, cy - 2.5 * d);
        pb.line_to(cx, cy + 2.5 * d);
        pb.close();
        // Um pouco transparente: o modo escuro não troca a cor (fica clara no fundo escuro).
        c.fill(pb.finish(), &solid(with_alpha(ink(), 0.85)));
    }
}

/// Alerta pedido pelo app neste quadro, para a janela própria dele.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AlertReq {
    pub key: u64,
    pub kind: AlertKind,
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
}

/// Formato do cursor do mouse sobre a janela (o Glove desenha cada um).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    /// Mãozinha: links e coisas clicáveis numa página.
    Hand,
    /// Barra de texto: campos e textos que se escolhem.
    Text,
    /// Drags a divider sideways (a list beside a view).
    ColResize,
    /// Drags a divider up and down (a list over a view).
    RowResize,
    /// Resizes sideways, up and down, or by a corner (⤡ top left / bottom right, ⤢ the
    /// others): edges and handles of something that changes size.
    ResizeEw,
    ResizeNs,
    ResizeNwse,
    ResizeNesw,
    /// Something that can be grabbed and moved, and while it is held.
    Grab,
    Grabbing,
    Move,
    Crosshair,
    NotAllowed,
    Copy,
    /// Working, but it can still be used.
    Progress,
}

impl Cursor {
    /// The name of the cursor-shape protocol and the CSS (`col-resize`…).
    pub fn css_name(self) -> &'static str {
        match self {
            Cursor::Arrow => "default",
            Cursor::Hand => "pointer",
            Cursor::Text => "text",
            Cursor::ColResize => "col-resize",
            Cursor::RowResize => "row-resize",
            Cursor::ResizeEw => "ew-resize",
            Cursor::ResizeNs => "ns-resize",
            Cursor::ResizeNwse => "nwse-resize",
            Cursor::ResizeNesw => "nesw-resize",
            Cursor::Grab => "grab",
            Cursor::Grabbing => "grabbing",
            Cursor::Move => "move",
            Cursor::Crosshair => "crosshair",
            Cursor::NotAllowed => "not-allowed",
            Cursor::Copy => "copy",
            Cursor::Progress => "progress",
        }
    }
}

/// The screen the window is on, as the compositor announces it (`wl_output`): for the app to
/// follow its pace (the Hz of the current mode) and its size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenInfo {
    /// The number of the `wl_output` in the registry of the compositor (the same while the
    /// screen exists).
    pub id: u32,
    /// The name the compositor gives it (`wl_output.name`, e.g. "glove-0"), if it gives one.
    pub name: Option<String>,
    /// Where the screen starts and its size, in points (the logical space of the compositor).
    pub position: (i32, i32),
    pub size: (i32, i32),
    /// The physical size in millimeters (0 when the compositor does not know, as in a window).
    pub physical_mm: (i32, i32),
    /// The integer scale of the screen.
    pub scale: i32,
    /// The refresh of the current mode in thousandths of a hertz (60000 = 60 Hz); 0 when the
    /// compositor does not say.
    pub refresh_mhz: i32,
}

/// What follows the mouse while files are dragged: a picture drawn at [`Ui::drag_scale`],
/// and the point of it (in points) that stays under the mouse.
pub struct DragImage {
    pub pixmap: glove_paint::Pixmap,
    pub scale: f32,
    pub hot: (f32, f32),
}

/// Memória que sobrevive entre quadros.
#[derive(Default)]
pub struct Memory {
    /// O cursor pedido neste quadro (`Ui::set_cursor`; volta à seta a cada quadro).
    pub(crate) mouse_cursor: Cursor,
    /// Alertas em janela própria (regra do Glove: confirmar algo nunca fica dentro da
    /// janela do app): o pedido deste quadro, as respostas que chegaram e se há um aberto.
    pub(crate) alert_native: bool,
    pub(crate) alert_req: Option<AlertReq>,
    pub(crate) alert_results: Vec<(u64, usize)>,
    /// Open and Save as a window of their own (`file_sheet`, in the Glove): on, the request
    /// of this frame, the browser for a new window and the choices that came back.
    pub(crate) file_native: bool,
    pub(crate) file_want: Option<u64>,
    pub(crate) file_new: Option<(u64, crate::filebrowser::FileBrowser)>,
    pub(crate) file_results: Vec<(u64, crate::filebrowser::Choice)>,
    pub(crate) alert_open: bool,
    active: Option<Id>,
    focus: Option<Id>,
    /// Os campos de texto na ordem em que foram desenhados neste quadro (a ordem do Tab).
    focus_order: Vec<Id>,
    /// Tab (1) ou Shift+Tab (-1) num campo: o cursor vai para o próximo no fim do quadro.
    tab_req: Option<i32>,
    /// O campo que acabou de receber o cursor pelo Tab: escolhe o texto todo (como no Mac).
    focus_enter: Option<Id>,
    pub(crate) popup: Option<PopupState>,
    /// Item escolhido no pop-up no quadro anterior: (id, índice).
    pub(crate) popup_choice: Option<(Id, usize)>,
    /// A plataforma abre a lista suspensa numa superfície própria (pode passar das
    /// bordas da janela). Sem isso, a lista é desenhada dentro da janela.
    pub(crate) native_popups: bool,
    scroll: HashMap<Id, f32>,
    cursor: HashMap<Id, usize>,
    slider_grab: Option<Id>,
    capture: Option<Id>,
    /// Áreas que reagem ao mouse passando por cima, no último quadro. Se o mouse
    /// se mexe sem entrar nem sair de nenhuma, o quadro seria igual: não redesenha.
    pub(crate) hover_rects: Vec<Rect>,
    /// O último quadro leu a posição do mouse direto (arrastar, seguir o ponteiro):
    /// todo movimento redesenha.
    pub(crate) pointer_sensitive: bool,
    /// O app garantiu que este quadro já saiu certo (ver `Ui::settled`).
    pub(crate) settled: bool,
    /// Texto copiado neste quadro (o kit publica na área de transferência).
    pub(crate) clip_out: Option<String>,
    /// Arquivos copiados neste quadro (e se é "recortar").
    pub(crate) clip_files: Option<(Vec<std::path::PathBuf>, bool)>,
    /// Colar pedindo arquivos (text/uri-list) antes de texto.
    pub(crate) paste_files: bool,
    /// Arrastar arquivos para fora (outra janela, outro app, a mesa).
    pub(crate) drag_out: Option<Vec<std::path::PathBuf>>,
    /// The picture that follows the mouse in that drag (see [`DragImage`]).
    pub(crate) drag_image: Option<DragImage>,
    /// Algo sendo arrastado por cima desta janela (de qualquer app).
    pub(crate) dnd_hover: bool,
    /// Arquivos soltos aqui são só lidos (ex.: o Terminal escreve o caminho): pede "copiar", nunca "mover".
    pub(crate) drop_copy: bool,
    /// Arquivos soltos nesta janela e onde.
    pub(crate) dropped: Option<(Vec<std::path::PathBuf>, (f32, f32))>,
    /// Os buffers de edição dos campos de texto de uma linha (`text_field`,
    /// `text_field_in`), pelo id, e os que apareceram neste quadro.
    pub(crate) linhas: HashMap<Id, TextBuffer>,
    pub(crate) linhas_usadas: Vec<Id>,
    /// O campo que abriu o menu do botão direito (as ações dele voltam para esse campo).
    pub(crate) campo_menu: Option<Id>,
    /// Widget que pediu para colar.
    pub(crate) paste_req: Option<Id>,
    /// The selection (bytes) the next autofocused field starts with (`text_field_in_selected`).
    pub(crate) field_select: Option<(usize, usize)>,
    /// Texto colado chegando para um widget.
    pub(crate) paste_in: Option<(Id, String)>,
    /// Novo título da janela.
    pub(crate) title: Option<String>,
    /// The background behind the window blurred by the compositor (`Ui::blur_behind`).
    pub(crate) blur: bool,
    /// Pedidos para a janela: redimensionar pelo puxador, minimizar.
    pub(crate) resize_req: bool,
    /// Comandos para o Glove (pelo canal dos menus).
    pub(crate) glove_cmds: Vec<String>,
    /// Último "documento editado" e "documento aberto" contados ao Glove.
    pub(crate) edited_sent: Option<bool>,
    pub(crate) doc_sent: Option<Option<std::path::PathBuf>>,
    pub(crate) minimize_req: bool,
    /// Pedido de zoom (ou de voltar do zoom): moldura própria.
    pub(crate) zoom_req: bool,
    /// Request for fullscreen (or to leave it).
    pub(crate) fullscreen_req: Option<bool>,
    /// Os botões da janela (moldura própria): o apertado.
    pub(crate) title_pressed: Option<glove_paint::chrome::TitleButton>,
    /// Novo tamanho da janela pedido pelo app: (largura, altura, animar).
    pub(crate) size_req: Option<(u32, u32, bool)>,
    /// Novo tamanho mínimo da janela pedido pelo app: (largura, altura, animar).
    pub(crate) min_req: Option<(u32, u32, bool)>,
    /// Pedido para redesenhar daqui a pouco (animações, repetição de setas).
    pub(crate) wake_after: Option<std::time::Duration>,
    /// Dica (nome inteiro sob o mouse): o texto, a área e desde quando o mouse está nela.
    tip: Option<(String, Rect, std::time::Instant)>,
    /// Alguma área de dica estava sob o mouse neste quadro.
    tip_seen: bool,
    /// Onde estão as animações que pediram o próximo quadro (redesenho parcial:
    /// se só elas mudam, só essa área é refeita).
    pub(crate) anim_rects: Vec<Rect>,
    /// Algum pedido de quadro sem área conhecida: o próximo quadro é inteiro.
    pub(crate) anim_full: bool,
    /// Ícone do app (alertas), descoberto pelo app_id.
    pub(crate) app_icon: Option<Icon>,
    /// Sombra do alerta já desfocada: (largura, altura, escala) → canvas.
    alert_shadow: Option<((u32, u32, u32), Canvas)>,
    /// Título do último alerta que já tocou o som (toca uma vez só).
    alert_sounded: Option<String>,
    /// Pedido de arrastar a janela (moldura própria).
    pub(crate) move_req: bool,
    /// Fonte nova para o texto dos documentos (família do fontconfig).
    pub(crate) doc_font_req: Option<String>,
    /// Número da janela desta memória (apps com várias janelas).
    pub(crate) window_id: u32,
    /// Janelas novas pedidas pelo app: (número, opções, diálogo preso a esta janela).
    pub(crate) open_windows: Vec<(u32, crate::platform::WindowOptions, bool)>,
    /// O app pediu para redesenhar as outras janelas também.
    pub(crate) redraw_all: bool,
    /// Descritores novos para observar (ex.: o shell de uma aba nova).
    pub(crate) watch_req: Vec<std::os::fd::RawFd>,
    /// Seta de rolagem apertada: (id, próxima repetição).
    scroll_repeat: Option<(Id, std::time::Instant)>,
    /// Wayland backend: the connection and the surface of this window (`Ui::wayland`).
    pub(crate) wayland: Option<crate::platform::WaylandWindow>,
    /// Wayland backend: the screen (`wl_output`) the window entered last (`Ui::screen`).
    pub(crate) screen: Option<ScreenInfo>,
    /// Backend GTK: onde o app põe os widgets do sistema (embaixo do desenho do kit).
    #[cfg(feature = "gtk")]
    pub(crate) native_host: Option<crate::gtk_platform::NativeHost>,
    /// Backend GTK fora do Glove: o menu de contexto pedido neste quadro (onde e os itens).
    #[cfg(feature = "gtk")]
    pub(crate) ctx_req: Option<((f32, f32), Vec<crate::menu::MenuItem>)>,
    /// Superfícies de rascunho reaproveitadas (recorte de áreas roláveis), and whether it is
    /// known to be clear (last painted in GPU mode: `take_gpu` leaves it so).
    scratch: HashMap<Id, (Canvas, bool)>,
    /// Quais foram usadas neste quadro (as outras são liberadas no fim).
    scratch_used: Vec<Id>,
    /// Retained scrolling layers (`scroll_layer`): the content painted once, taller than
    /// the view; scrolling inside it is a copy of a window of it, not a repaint.
    pub(crate) layers: HashMap<Id, Layer>,
    layers_used: Vec<Id>,
    /// The platform shows the tiles itself, as surfaces under the window that the GPU
    /// places (`wl_subsurface`): the window leaves a clear hole there and scrolling only
    /// moves them (nothing is repainted nor sent). Off (the GTK backend): the tiles are
    /// copied into the window.
    pub(crate) gpu_layers: bool,
    /// The tiles are painted by the GPU of the app too (PLANO, Fase 27.5): a tile is a list
    /// of commands that the platform draws with OpenGL ES (off without EGL).
    pub(crate) gpu_paint: bool,
    /// Where each visible tile goes in this frame (for the platform).
    pub(crate) layer_out: Vec<LayerPlace>,
    layer_gen: u64,
    /// The last time each scrolling layer was painted: the offset, the area and the tile
    /// height in pixels (what `scroll_layer_stretched` shows stretched).
    layer_last: HashMap<Id, (f32, Rect, i32)>,
    /// How much the content of each tab of a `tab_box` (the box and its labels) came out
    /// taller than the height asked for, last time it was shown: the box takes the most of
    /// its tabs, so it keeps one size from tab to tab.
    tab_content: HashMap<(Id, u64, usize), f32>,
    /// The colour of the text of the next line field, when not the usual ink (the glass
    /// fields of the login screen are white on the wallpaper).
    field_ink: Option<Color>,
    /// The next `popup` is drawn as a glass pill (`glass_popup`).
    glass_popup: bool,
}

impl Memory {
    /// Esquece os pedidos que uma passada repetida (só para pintar, sem eventos)
    /// deixou: a passada anterior, que valeu, já fez os mesmos.
    pub(crate) fn drop_requests(&mut self) {
        self.clip_out = None;
        self.clip_files = None;
        self.paste_files = false;
        self.drag_out = None;
        self.drag_image = None;
        self.paste_req = None;
        self.resize_req = false;
        self.glove_cmds.clear();
        self.minimize_req = false;
        self.zoom_req = false;
        self.fullscreen_req = None;
        self.size_req = None;
        self.min_req = None;
        self.wake_after = None;
        self.move_req = false;
        self.doc_font_req = None;
        // The windows to open stay: an app opens one when a state it keeps changes (a
        // server answered) and asks only once; asked in a repeated pass, it was lost (and the
        // window never opened). Asking twice for the same window opens it once.
        // The same for the descriptors to watch: the app connects once, in whatever pass.
        self.redraw_all = false;
        #[cfg(feature = "gtk")]
        {
            self.ctx_req = None;
        }
    }

    /// Algum campo do kit está com o cursor?
    #[cfg_attr(not(feature = "gtk"), allow(dead_code))]
    pub(crate) fn focused(&self) -> bool {
        self.focus.is_some()
    }

    /// O teclado foi para fora dos widgets do kit: nenhum campo fica com o cursor.
    #[cfg_attr(not(feature = "gtk"), allow(dead_code))]
    pub(crate) fn clear_focus(&mut self) {
        self.focus = None;
    }

    pub(crate) fn with_app_icon(icon: Icon) -> Self {
        Self { app_icon: Some(icon), ..Self::default() }
    }
}

struct Layout {
    horizontal: bool,
    x0: f32,
    y0: f32,
    cx: f32,
    cy: f32,
    width: f32,
    used_w: f32,
    used_h: f32,
    spacing: f32,
}

pub struct Ui<'a> {
    pub c: &'a mut Canvas,
    pub theme: &'a Theme,
    pub fonts: &'a Fonts,
    /// Fonte dos documentos (Editor etc.).
    pub doc_fonts: &'a Fonts,
    /// Janela redimensionável: desenha o puxador no canto inferior direito.
    pub(crate) resizable: bool,
    input: &'a Input,
    pub(crate) mem: &'a mut Memory,
    stack: Vec<Layout>,
    seed: u64,
    counter: u64,
    /// Clique engolido por um pop-up aberto.
    captured: bool,
    /// Widgets desligados por `set_enabled`/`set_active` (não apaga o bloqueio do pop-up).
    disabled: bool,
    /// Atrás de uma folha (`set_enabled(false)`): os cliques não chegam, e o
    /// `set_active` dos controles não desfaz isso.
    sheet_blocked: bool,
    /// Fora da área visível de uma `scroll_view`: o mesmo, só para o conteúdo dela.
    clip_blocked: bool,
    /// The text typed this frame was taken by the app (`drop_typed`).
    text_dropped: bool,
    /// O mouse está sobre uma área reservada por `reserve` (menu desenhado depois).
    reserved: bool,
    /// Controles desligados de propósito (`set_active(false)`): aparecem apagados.
    dimmed: bool,
    /// Pede outro quadro logo em seguida.
    pub redraw: bool,
    /// Pede para fechar a janela.
    pub close: bool,
    /// Áreas que reagiram ao mouse neste quadro e se a posição foi lida direto.
    hover_log: std::cell::RefCell<Vec<Rect>>,
    /// The scrolling of this frame was taken (Ctrl with the wheel zooms): nothing scrolls.
    scroll_taken: bool,
    ptr_used: std::cell::Cell<bool>,
    /// As medições abertas por `begin_bounds`: a área de tudo o que foi alocado desde então.
    bounds: Vec<Option<Rect>>,
    /// The magnification of `zoomed` (1: none): a point drawn here is `view` points of the
    /// window, at the same place.
    view: f32,
}

const TEXT: f32 = 13.0;
/// As ações do menu do botão direito dos campos de texto (voltam em `menu_actions`, como as
/// dos menus do app, que as ignoram).
const MENU_RECORTAR: &str = "glove-campo:recortar";
const MENU_COPIAR: &str = "glove-campo:copiar";
const MENU_COLAR: &str = "glove-campo:colar";
const MENU_TUDO: &str = "glove-campo:tudo";
const CONTROL_H: f32 = 22.0;

/// Barras de rolagem modernas: o trilho e o puxador (mais forte sob o mouse).
fn modern_scroll_colors(t: &Theme, hot: bool) -> (Color, Color) {
    if t.dark {
        (rgba(36, 36, 39, 255), rgba(255, 255, 255, if hot { 150 } else { 95 }))
    } else {
        (rgba(250, 250, 251, 255), rgba(0, 0, 0, if hot { 125 } else { 80 }))
    }
}

fn ink() -> Color {
    if glove_paint::theme::dark() { rgba(232, 232, 236, 255) } else { rgba(20, 20, 20, 255) }
}

/// One frame of an app drawn off screen on a GPU canvas, for the tests of the apps: `f`
/// draws with the kit, and what it drew comes back as the list of commands for the GPU
/// (a `GCmd::Image` in it is something painted on the CPU), in the look `variant`. `None`
/// without fonts.
pub fn headless_gpu_frame(variant: glove_paint::Variant, w: f32, h: f32, scale: f32, input: &Input, mem: &mut Memory, f: impl FnOnce(&mut Ui)) -> Option<Vec<glove_paint::gpu::GCmd>> {
    let fonts = Fonts::load_system()?;
    glove_paint::chrome::set_chrome_gpu(true);
    let Some(mut c) = glove_paint::chrome::gpu_canvas(w, h, scale) else {
        glove_paint::chrome::set_chrome_gpu(false);
        return None;
    };
    let theme = Theme::new(variant);
    glove_paint::theme::set_style(&theme);
    c.dark_remap = glove_paint::theme::dark();
    glove_paint::draw::set_grad_remap((c.dark_remap, glove_paint::theme::modern()));
    {
        let mut ui = Ui::new(&mut c, &theme, &fonts, &fonts, true, input, mem);
        f(&mut ui);
        let _ = ui.finish();
    }
    glove_paint::chrome::set_chrome_gpu(false);
    Some(c.take_gpu())
}

impl<'a> Ui<'a> {
    pub(crate) fn new(c: &'a mut Canvas, theme: &'a Theme, fonts: &'a Fonts, doc_fonts: &'a Fonts, resizable: bool, input: &'a Input, mem: &'a mut Memory) -> Self {
        let (w, h) = (c.w, c.h);
        let captured = match &mem.popup {
            // Lista na superfície própria: a janela fica parada enquanto ela está aberta
            // (um clique na janela só fecha a lista).
            Some(p) if p.native == Some(true) => true,
            Some(p) => p.rect.contains(input.pos) || input.pressed,
            None => false,
        };
        // O alerta da janela abre numa janela própria: enquanto ela está aberta, esta
        // fica parada (nada responde), como embaixo de uma folha.
        let captured = captured || mem.alert_open;
        mem.alert_req = None;
        mem.file_want = None;
        mem.layer_out.clear();
        mem.mouse_cursor = Cursor::Arrow;
        let mut ui = Self { c, theme, fonts, doc_fonts, resizable, input, mem, stack: Vec::new(), seed: 0, counter: 0, captured, disabled: false, sheet_blocked: false, clip_blocked: false, text_dropped: false, reserved: false, dimmed: false, redraw: false, close: false, hover_log: Default::default(), scroll_taken: false, ptr_used: Default::default(), bounds: Vec::new(), view: 1.0 };
        ui.stack.push(Layout { horizontal: false, x0: 0.0, y0: 0.0, cx: 0.0, cy: 0.0, width: w, used_w: 0.0, used_h: 0.0, spacing: 8.0 });
        let _ = h;
        ui
    }

    // -----------------------------------------------------------------------
    // Identificadores e layout
    // -----------------------------------------------------------------------

    fn next_id(&mut self) -> Id {
        self.counter += 1;
        let mut h = self.seed ^ 0x9e37_79b9_7f4a_7c15;
        h = h.wrapping_mul(31).wrapping_add(self.counter);
        h ^ (h >> 29)
    }

    /// Dá a um trecho da interface uma identidade estável (ex.: linhas de uma lista).
    pub fn push_id(&mut self, key: impl std::hash::Hash, f: impl FnOnce(&mut Self)) {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hs);
        self.seed.hash(&mut hs);
        let (old_seed, old_counter) = (self.seed, self.counter);
        self.seed = hs.finish();
        self.counter = 0;
        f(self);
        self.seed = old_seed;
        self.counter = old_counter;
    }

    fn top(&mut self) -> &mut Layout {
        self.stack.last_mut().unwrap()
    }

    pub fn available_width(&self) -> f32 {
        let l = self.stack.last().unwrap();
        if l.horizontal { l.width - (l.cx - l.x0) } else { l.width }
    }

    pub fn cursor(&self) -> (f32, f32) {
        let l = self.stack.last().unwrap();
        (l.cx, l.cy)
    }

    /// Reserva um espaço e devolve onde desenhar.
    /// Começa a medir a área do que for alocado a partir daqui (aninhável): o desenhador do
    /// Glove Forms sabe assim onde cada componente da tela ficou.
    pub fn begin_bounds(&mut self) {
        self.bounds.push(None);
    }

    /// Termina a medição aberta por último: a área de tudo o que foi alocado desde ela.
    pub fn end_bounds(&mut self) -> Option<Rect> {
        self.bounds.pop().flatten()
    }

    pub fn alloc(&mut self, w: f32, h: f32) -> Rect {
        let l = self.top();
        let r = Rect::new(l.cx, l.cy, w, h);
        if !self.bounds.is_empty() {
            for b in self.bounds.iter_mut() {
                *b = Some(match *b {
                    Some(o) => {
                        let (x0, y0) = (o.x.min(r.x), o.y.min(r.y));
                        Rect::new(x0, y0, (o.x + o.w).max(r.x + r.w) - x0, (o.y + o.h).max(r.y + r.h) - y0)
                    }
                    None => r,
                });
            }
        }
        let l = self.top();
        if l.horizontal {
            l.cx += w + l.spacing;
            l.used_w = l.cx - l.x0 - l.spacing;
            l.used_h = l.used_h.max(h);
        } else {
            l.cy += h + l.spacing;
            l.used_h = l.cy - l.y0 - l.spacing;
            l.used_w = l.used_w.max(w);
        }
        r
    }

    pub fn space(&mut self, s: f32) {
        let l = self.top();
        if l.horizontal { l.cx += s } else { l.cy += s }
    }

    pub fn spacing(&mut self, s: f32) {
        self.top().spacing = s;
    }

    fn child(&mut self, horizontal: bool, x: f32, y: f32, width: f32, f: impl FnOnce(&mut Self)) -> (f32, f32) {
        let spacing = self.top().spacing;
        self.stack.push(Layout { horizontal, x0: x, y0: y, cx: x, cy: y, width, used_w: 0.0, used_h: 0.0, spacing });
        f(self);
        let l = self.stack.pop().unwrap();
        (l.used_w.max(0.0), l.used_h.max(0.0))
    }

    /// Coloca os widgets lado a lado.
    pub fn horizontal(&mut self, f: impl FnOnce(&mut Self)) {
        let (x, y) = self.cursor();
        let width = self.available_width();
        let (w, h) = self.child(true, x, y, width, f);
        self.alloc(w, h);
    }

    /// Bloco com recuo à esquerda.
    pub fn indent(&mut self, by: f32, f: impl FnOnce(&mut Self)) {
        let (x, y) = self.cursor();
        let width = self.available_width() - by;
        let (w, h) = self.child(false, x + by, y, width, f);
        self.alloc(w + by, h);
    }

    /// Área com posição e largura fixas (não ocupa espaço no layout atual).
    pub fn area(&mut self, r: Rect, f: impl FnOnce(&mut Self)) {
        self.child(false, r.x, r.y, r.w, f);
    }

    /// Como `area`, mas devolve o tamanho usado pelo conteúdo (para a janela se
    /// ajustar a ele com `set_window_size`).
    pub fn area_size(&mut self, r: Rect, f: impl FnOnce(&mut Self)) -> (f32, f32) {
        self.child(false, r.x, r.y, r.w, f)
    }

    /// Coluna com largura fixa (para formulários "rótulo: controle").
    pub fn column(&mut self, width: f32, f: impl FnOnce(&mut Self)) {
        let (x, y) = self.cursor();
        let (_, h) = self.child(false, x, y, width, f);
        self.alloc(width, h);
    }

    /// Asks the compositor to blur what is behind the window (`ext-background-effect-v1`):
    /// for a window that paints its background translucent (the Terminal). Kept until it is
    /// asked off; follows the size of the window.
    pub fn blur_behind(&mut self, on: bool) {
        self.mem.blur = on;
    }

    /// Whether the compositor can blur behind windows (when not, a translucent background
    /// shows what is behind it sharp: better a little less translucent).
    pub fn can_blur_behind(&self) -> bool {
        crate::platform::CAN_BLUR.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Muda o título da janela.
    pub fn set_title(&mut self, t: &str) {
        self.mem.title = Some(t.to_string());
    }

    /// Desliga (ou religa) a interação com os widgets seguintes (ex.: atrás de uma folha).
    pub fn set_enabled(&mut self, on: bool) {
        self.sheet_blocked = !on;
    }

    /// Reserva `r` para um menu que o app desenha por cima no fim do quadro: os
    /// widgets desenhados antes não recebem o mouse ali (o clique não atravessa).
    /// Desenhe o menu dentro de `unreserved`.
    pub fn reserve(&mut self, r: Rect) {
        self.hover_log.borrow_mut().push(self.out(r));
        if r.contains(self.ipos()) {
            self.reserved = true;
        }
    }

    /// Roda `f` com o mouse valendo de novo dentro das áreas reservadas.
    pub fn unreserved<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = std::mem::replace(&mut self.reserved, false);
        let r = f(self);
        self.reserved = old;
        r
    }

    /// Esconde o puxador de redimensionar neste quadro (ex.: lembrete recolhido).
    pub fn hide_resize_grip(&mut self) {
        self.resizable = false;
    }

    /// Os widgets agora não recebem o mouse (pop-up aberto, folha por cima, menu reservado).
    fn blocked(&self) -> bool {
        self.captured || self.disabled || self.reserved || self.sheet_blocked || self.clip_blocked
    }

    /// The keyboard does not reach the widgets (a popup, a sheet over them, disabled). An area
    /// reserved for a menu only stops the mouse: the mouse resting on the completion list
    /// still lets the editor under it take the keys.
    pub(crate) fn keys_blocked(&self) -> bool {
        self.captured || self.disabled || self.sheet_blocked
    }

    /// Liga ou desliga os controles seguintes; desligados, aparecem apagados
    /// (diferente de `set_enabled`, que só ignora os cliques, como atrás de uma folha).
    pub fn set_active(&mut self, on: bool) {
        self.disabled = !on;
        self.dimmed = !on;
    }

    pub fn mods(&self) -> &Mods {
        &self.input.mods
    }

    /// Itens de menu (sem atalho) escolhidos neste quadro.
    pub fn menu_actions(&self) -> &[String] {
        &self.input.menu_actions
    }

    /// Muda o tamanho da janela (em pontos). Com `animate`, ela cresce ou encolhe
    /// suave, com o topo parado, como as Preferências da era ao trocar de painel.
    /// Pode ser chamado a cada quadro: só age quando o tamanho pedido muda.
    pub fn set_window_size(&mut self, w: f32, h: f32, animate: bool) {
        self.mem.size_req = Some((w.round().max(1.0) as u32, h.round().max(1.0) as u32, animate));
    }

    /// Tamanho mínimo de uma janela redimensionável, que pode mudar a cada quadro
    /// (nas Preferências, cada painel tem o seu). A janela acompanha o mínimo enquanto
    /// o usuário não a aumentar e nunca fica menor que ele; o que o usuário aumentou
    /// continua valendo quando o mínimo muda. Substitui `set_window_size`.
    pub fn set_window_min_size(&mut self, w: f32, h: f32, animate: bool) {
        self.mem.min_req = Some((w.round().max(1.0) as u32, h.round().max(1.0) as u32, animate));
    }

    /// A moldura de uma folha (o painel que desce da barra, por cima do conteúdo): uma
    /// sombra suave que some aos poucos em volta, o corpo e a borda, com os cantos de
    /// baixo arredondados. `r` é a área da folha.
    pub fn sheet_panel(&mut self, r: Rect) {
        // Camadas cada vez mais largas e fracas (uma moldura cinza de uma cor só parecia
        // um defeito, não uma sombra).
        for i in (1..=7).rev() {
            let g = i as f32 * 2.0;
            self.c.fill(rrect4(r.x - g, r.y, r.w + 2.0 * g, r.h + g, [0.0, 0.0, 6.0 + g, 6.0 + g]), &solid(rgba(0, 0, 0, 9)));
        }
        let shape = || rrect4(r.x, r.y, r.w, r.h, [0.0, 0.0, 6.0, 6.0]);
        self.c.fill(shape(), &vgrad(r.y, r.y + r.h, &[(0.0, rgba(236, 236, 238, 255)), (1.0, rgba(246, 246, 248, 255))]));
        self.c.stroke(rrect4(r.x + 0.5, r.y - 0.5, r.w - 1.0, r.h, [0.0, 0.0, 6.0, 6.0]), &solid(rgba(0, 0, 0, 70)), 1.0);
    }

    pub fn minimize(&mut self) {
        self.mem.minimize_req = true;
    }

    /// Zoom (ou volta do zoom), como o botão verde da barra de título.
    pub fn toggle_zoom(&mut self) {
        self.mem.zoom_req = true;
    }

    /// Asks for fullscreen for the window (`false`: leave it). The real state comes later, in
    /// [`Ui::is_fullscreen`], when the compositor confirms it.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.mem.fullscreen_req = Some(on);
    }

    /// The window is in fullscreen.
    pub fn is_fullscreen(&self) -> bool {
        self.input.fullscreen
    }

    /// The keys of this frame as the keyboard sent them (Wayland backend; empty on GTK).
    pub fn raw_keys(&self) -> &[RawKey] {
        &self.input.raw_keys
    }

    /// The scrolling of this frame came from a touchpad.
    pub fn scroll_from_touchpad(&self) -> bool {
        self.input.scroll_touchpad
    }

    /// The scrolling gesture of the touchpad ended in this frame (the fingers left): whoever
    /// passes the scrolling on to another program tells it the end (the inertia and the
    /// `scroll-snap` depend on it).
    pub fn scroll_stopped(&self) -> bool {
        self.input.scroll_stop
    }

    /// The right button was released in this frame (anywhere in the window).
    pub fn right_released(&self) -> bool {
        self.input.right_released
    }

    /// The middle button was released in this frame (anywhere in the window).
    pub fn middle_released(&self) -> bool {
        self.input.middle_released
    }

    /// A janela está em zoom?
    pub fn maximized(&self) -> bool {
        self.input.maximized
    }

    /// Os três botões da janela (fechar, minimizar, zoom) desenhados pelo app, no
    /// estilo da barra de título do tema, com o primeiro centrado em (x + 14, cy).
    /// Para janelas com moldura própria (`use_own_frame_main`): minimizar e zoom já
    /// valem; devolve verdadeiro quando o fechar é clicado (o app decide e põe
    /// `ui.close = true`). Ocupa 68 pontos de largura.
    pub fn window_buttons(&mut self, x: f32, cy: f32) -> bool {
        use glove_paint::chrome::{self, TitleBarState, TitleButton};
        let group = Rect::new(x + 4.0, cy - 10.0, 62.0, 20.0);
        let (px, py) = self.ipos();
        let over = self.input.inside && group.contains((px, py));
        let at = if over { chrome::title_button_at(px - x, py - cy + glove_paint::theme::TITLE_H as f32 / 2.0) } else { None };
        // Os botões não deixam a área ser "da barra" (arrastar) neste quadro.
        if over {
            self.hit(group);
        }
        if self.input.pressed && at.is_some() {
            self.mem.title_pressed = at;
        }
        let pressed = self.mem.title_pressed.filter(|b| Some(*b) == at && self.input.down);
        let mut close = false;
        if self.input.released {
            if let Some(b) = self.mem.title_pressed.take().filter(|b| Some(*b) == at) {
                match b {
                    TitleButton::Close => close = true,
                    TitleButton::Minimize => self.mem.minimize_req = true,
                    TitleButton::Zoom => self.mem.zoom_req = self.resizable,
                }
            }
        }
        let st = TitleBarState { active: self.input.active, hover: over, pressed, zoom_enabled: self.resizable, edited: self.mem.edited_sent == Some(true), pill: false };
        chrome::title_buttons(self.c, self.theme, x, cy, &st);
        if over || self.mem.title_pressed.is_some() {
            self.redraw = true;
        }
        close
    }

    /// Arrastar pela área livre da barra de ferramentas (moldura própria): apertar e
    /// mover arrasta a janela; dois cliques dão o zoom. Chame depois dos controles da
    /// barra (o que um controle já pegou não arrasta).
    pub fn toolbar_drag(&mut self, r: Rect) {
        // Um controle da barra já pegou o clique.
        if self.input.pressed && self.mem.active.is_some() {
            return;
        }
        let h = self.hit(r);
        if h.pressed {
            if h.double {
                self.mem.zoom_req = self.resizable;
            } else {
                self.mem.move_req = true;
            }
        }
    }

    /// Menu de contexto solto: o Glove o desenha no ponto `at` da janela (em pontos), por
    /// cima de tudo e sem ficar preso à janela; os submenus abrem ao lado do item, com a
    /// primeira opção na altura dele, e só sobem se faltar espaço no monitor. O item
    /// escolhido chega em `menu_actions()` (o id dele). Devolve falso fora do Glove (sem
    /// a barra de menu dele): aí o app desenha o menu dentro da janela, como antes.
    pub fn context_menu(&mut self, at: (f32, f32), items: &[crate::menu::MenuItem]) -> bool {
        if items.is_empty() {
            return false;
        }
        // In the points of the window (out of a `zoomed`).
        let at = (at.0 * self.view, at.1 * self.view);
        // Backend GTK fora do Glove: um menu do GTK no lugar.
        #[cfg(feature = "gtk")]
        if !native_menus() {
            self.mem.ctx_req = Some((at, items.to_vec()));
            return true;
        }
        if !native_menus() {
            return false;
        }
        let mut text = format!("CTX\t{}\t{}\n", at.0, at.1);
        crate::menu::serialize_items(items, &mut text);
        text.push_str("CTXEND");
        self.mem.glove_cmds.push(text);
        true
    }

    /// Pede ao Glove uma captura da tela inteira daqui a `delay_ms`.
    pub fn request_screenshot(&mut self, delay_ms: u64, open: bool) {
        self.mem.glove_cmds.push(format!("SHOT\t{delay_ms}\t{}", open as u8));
    }

    /// Pede ao Glove para o usuário escolher uma área da tela e capturá-la.
    pub fn request_screenshot_area(&mut self, open: bool) {
        self.request_screenshot_area_in(300, open);
    }

    /// O mesmo, começando a escolher daqui a `delay_ms` (a tela congela nessa hora).
    pub fn request_screenshot_area_in(&mut self, delay_ms: u64, open: bool) {
        self.mem.glove_cmds.push(format!("SHOT\t{}\t{}\t1", delay_ms.max(300), open as u8));
    }

    /// Captura de uma janela: o Glove destaca a janela sob o mouse e o clique a fotografa.
    pub fn request_screenshot_window(&mut self, open: bool) {
        self.request_screenshot_window_in(300, open);
    }

    /// O mesmo, começando daqui a `delay_ms`.
    pub fn request_screenshot_window_in(&mut self, delay_ms: u64, open: bool) {
        self.mem.glove_cmds.push(format!("SHOT\t{}\t{}\t2", delay_ms.max(300), open as u8));
    }

    /// Pede ao Glove a gravação de tela: `modo` 0 = tela inteira, 1 = uma área, 2 = uma
    /// janela (como na captura), com o áudio do sistema e/ou do microfone.
    pub fn request_recording(&mut self, modo: usize, audio_sistema: bool, microfone: bool) {
        self.mem.glove_cmds.push(format!("GRAVAR\t{modo}\t{}\t{}", audio_sistema as u8, microfone as u8));
    }

    /// Põe um arquivo na área de transferência de um jeito que continua valendo
    /// depois que o app fecha: no Glove, quem guarda é o compositor (uma imagem
    /// PNG vai também como imagem, para colar num chat); fora dele, o próprio app.
    pub fn copy_file_kept(&mut self, path: &std::path::Path) {
        if native_menus() {
            self.mem.glove_cmds.push(format!("COPIAR\t{}", path.display()));
        } else {
            self.copy_files(&[path.to_path_buf()], false);
        }
    }

    /// O documento tem alterações não salvas: o Glove põe o ponto no botão de
    /// fechar (como no Mac). Só manda quando muda.
    pub fn set_edited(&mut self, on: bool) {
        if self.mem.edited_sent != Some(on) {
            self.mem.edited_sent = Some(on);
            self.mem.glove_cmds.push(format!("EDITADO\t{}", on as u8));
        }
    }

    /// O arquivo aberto na janela: o Glove mostra o ícone dele no título
    /// (arrastável; Ctrl+clique mostra as pastas do caminho). Só manda quando muda.
    pub fn set_document(&mut self, path: Option<&std::path::Path>) {
        let v = path.map(std::path::Path::to_path_buf);
        if self.mem.doc_sent.as_ref() != Some(&v) {
            self.mem.glove_cmds.push(format!("DOC\t{}", v.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()));
            self.mem.doc_sent = Some(v);
        }
    }

    /// Asks Glove to end the session: "logout", "quit" (leave a nested Glove), "restart" or "shutdown".
    pub fn request_end_session(&mut self, kind: &str) {
        self.mem.glove_cmds.push(format!("SAIR\t{kind}"));
    }

    /// Troca a fonte do texto dos documentos (text_area) desta janela e das
    /// outras do app. Vale a partir do próximo quadro.
    pub fn set_doc_font(&mut self, family: &str) {
        self.mem.doc_font_req = Some(family.to_string());
    }

    /// Começa a arrastar a janela (chame num clique da moldura própria).
    pub fn start_move(&mut self) {
        self.mem.move_req = true;
    }

    /// A janela tem o foco do teclado?
    pub fn window_active(&self) -> bool {
        self.input.active
    }

    /// Número da janela que está sendo desenhada (0 = a primeira).
    pub fn window_id(&self) -> u32 {
        self.mem.window_id
    }

    /// Observa mais um descritor: quando tiver dados, o kit chama
    /// `App::fd_ready_on(fd)` e redesenha. O app garante que ele vive enquanto observado
    /// (devolva `false` em `fd_ready_on` para parar).
    pub fn watch_fd(&mut self, fd: std::os::fd::RawFd) {
        if !self.mem.watch_req.contains(&fd) {
            self.mem.watch_req.push(fd);
        }
    }

    /// Faixa de abas (como a dos navegadores da época), na largura de `r`: cada
    /// aba com o título e o × de fechar, mais o "+" de abrir outra no fim.
    pub fn tab_strip(&mut self, r: Rect, titles: &[String], active: usize) -> Option<TabAction> {
        self.tab_strip_with_icons(r, titles, &[], active)
    }

    /// Como `tab_strip`, com um ícone pequeno antes de cada título (ex.: o ícone do site
    /// no navegador). `icons[i]` = None: só o título.
    pub fn tab_strip_with_icons(&mut self, r: Rect, titles: &[String], icons: &[Option<&Canvas>], active: usize) -> Option<TabAction> {
        // Ids num escopo próprio: a faixa não muda os dos controles da janela (o foco fica).
        let mut out = None;
        self.push_id("glove-faixa-de-abas", |ui| out = ui.tab_strip_inner(r, titles, icons, active));
        out
    }

    fn tab_strip_inner(&mut self, r: Rect, titles: &[String], icons: &[Option<&Canvas>], active: usize) -> Option<TabAction> {
        let mut out = None;
        self.c.fill_rect(r.x, r.y, r.w, r.h, &vgrad(r.y, r.y + r.h, &[(0.0, rgba(176, 176, 180, 255)), (1.0, rgba(196, 196, 200, 255))]));
        self.c.hline(r.x, r.y, r.w, rgba(120, 120, 126, 255));
        self.c.hline(r.x, r.y + r.h - 1.0, r.w, rgba(120, 120, 126, 255));
        let plus_w = 26.0;
        let n = titles.len().max(1) as f32;
        let tw = ((r.w - plus_w - 8.0) / n).min(220.0);
        for (i, t) in titles.iter().enumerate() {
            let x = r.x + 4.0 + i as f32 * tw;
            let tab = Rect::new(x, r.y + 3.0, tw - 2.0, r.h - 3.0);
            let id = self.next_id();
            let (hover, _, clicked) = self.interact(id, tab);
            let on = i == active;
            let (a, b) = if on { (rgba(246, 246, 248, 255), rgba(226, 226, 230, 255)) } else if hover { (rgba(214, 214, 218, 255), rgba(200, 200, 204, 255)) } else { (rgba(200, 200, 204, 255), rgba(186, 186, 190, 255)) };
            self.c.fill(rrect4(tab.x, tab.y, tab.w, tab.h, [5.0, 5.0, 0.0, 0.0]), &vgrad(tab.y, tab.y + tab.h, &[(0.0, a), (1.0, b)]));
            self.c.stroke(rrect4(tab.x + 0.5, tab.y + 0.5, tab.w - 1.0, tab.h, [5.0, 5.0, 0.0, 0.0]), &solid(rgba(120, 120, 126, 255)), 1.0);
            if on {
                self.c.fill_rect(tab.x + 1.0, r.y + r.h - 1.0, tab.w - 2.0, 1.0, &solid(b));
            }
            // × de fechar, à esquerda (só aparece com mais de uma aba).
            let close = Rect::new(tab.x + 6.0, tab.y + (tab.h - 12.0) / 2.0, 12.0, 12.0);
            let mut on_close = false;
            if titles.len() > 1 {
                let cid = self.next_id();
                let (ch, _, cc) = self.interact(cid, close);
                on_close = cc;
                if ch {
                    self.c.fill(circle(close.x + 6.0, close.y + 6.0, 6.0), &solid(rgba(0, 0, 0, 40)));
                }
                let ink = solid(rgba(90, 90, 96, 255));
                for (x0, y0, x1, y1) in [(3.5f32, 3.5f32, 8.5f32, 8.5f32), (8.5, 3.5, 3.5, 8.5)] {
                    let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                    pb.move_to(close.x + x0, close.y + y0);
                    pb.line_to(close.x + x1, close.y + y1);
                    self.c.stroke(pb.finish(), &ink, 1.2);
                }
            }
            let icon = icons.get(i).copied().flatten();
            let iw = if icon.is_some() { 20.0 } else { 0.0 };
            let label = self.fonts.ellipsize(t, 11.5, on, tab.w - 44.0 - iw);
            let lw = self.fonts.measure(&label, 11.5, on);
            let lx = tab.x + (tab.w - lw - iw) / 2.0 + iw;
            if let Some(ic) = icon {
                // O ícone (16 pontos) logo antes do título.
                self.c.draw_canvas(ic, lx - iw, tab.y + (tab.h - ic.h) / 2.0);
            }
            self.fonts.draw(self.c, &label, lx, tab.y + tab.h / 2.0 + 4.0, 11.5, on, ink());
            if on_close {
                out = Some(TabAction::Close(i));
            } else if clicked && out.is_none() {
                out = Some(TabAction::Select(i));
            }
        }
        let px = r.x + 4.0 + titles.len() as f32 * tw + 4.0;
        let plus = Rect::new(px, r.y + 4.0, plus_w - 6.0, r.h - 7.0);
        let id = self.next_id();
        let (hover, _, clicked) = self.interact(id, plus);
        if hover {
            self.c.fill(rrect(plus.x, plus.y, plus.w, plus.h, 4.0), &solid(rgba(0, 0, 0, 30)));
        }
        let (cx, cy) = (plus.x + plus.w / 2.0, plus.y + plus.h / 2.0);
        self.c.fill_rect(cx - 5.0, cy - 0.75, 10.0, 1.5, &solid(rgba(70, 70, 76, 255)));
        self.c.fill_rect(cx - 0.75, cy - 5.0, 1.5, 10.0, &solid(rgba(70, 70, 76, 255)));
        if clicked {
            out = Some(TabAction::New);
        }
        if out.is_some() {
            self.redraw = true;
        }
        out
    }

    /// Redesenha também as outras janelas do app depois deste quadro (quando o que
    /// elas mostram depende do que mudou nesta, ex.: uma prévia que segue a seleção).
    pub fn redraw_all_windows(&mut self) {
        self.mem.redraw_all = true;
    }

    /// Abre outra janela do mesmo app, com o número `id` (escolhido pelo app;
    /// se já existir, nada acontece). O `App::ui` desenha cada uma pelo `window_id`.
    pub fn open_window(&mut self, id: u32, opts: crate::platform::WindowOptions) {
        self.mem.open_windows.push((id, opts, false));
    }

    /// Como `open_window`, mas a janela nova é um diálogo desta (formulário de
    /// confirmação, de opções): presa a ela, o Glove a põe no centro e por cima. Regra do
    /// Glove: confirmar algo nunca fica dentro da janela do app. Enquanto o diálogo está
    /// aberto, o app desliga a janela de baixo (`set_enabled(false)`).
    pub fn open_dialog_window(&mut self, id: u32, opts: crate::platform::WindowOptions) {
        self.mem.open_windows.push((id, opts, true));
    }

    /// Brings the app to the front (its windows go up and the top one takes the keyboard): for
    /// a request that came from another program (`gcode pasta` going to the open window).
    pub fn bring_to_front(&mut self) {
        self.mem.glove_cmds.push("FRENTE".to_string());
    }

    /// Pede ao Glove para mostrar um protetor de tela agora (botão Testar).
    pub fn request_screensaver(&mut self, kind: &str) {
        self.mem.glove_cmds.push(format!("PROTETOR\t{kind}"));
    }

    /// Põe `text` na área de transferência.
    pub fn copy(&mut self, text: &str) {
        self.mem.clip_out = Some(text.to_string());
    }

    /// Pede o conteúdo da área de transferência; chega depois em `take_paste`.
    pub fn request_paste(&mut self) {
        self.mem.paste_req = Some(0);
    }

    /// Como `request_paste`, mas prefere arquivos: chega a lista `file://`, uma por linha.
    pub fn request_paste_files(&mut self) {
        self.mem.paste_req = Some(0);
        self.mem.paste_files = true;
    }

    /// Copia arquivos de verdade (não só o caminho): os outros apps recebem a lista
    /// de arquivos (text/uri-list), o formato dos gerenciadores de arquivos e, para
    /// uma imagem só, a própria imagem em PNG. `cut` = recortar.
    pub fn copy_files(&mut self, paths: &[std::path::PathBuf], cut: bool) {
        self.mem.clip_files = Some((paths.to_vec(), cut));
        crate::clipfiles::set_ours(true);
    }

    /// Começa a arrastar arquivos para fora da janela (chame com o botão apertado).
    pub fn start_drag_files(&mut self, paths: &[std::path::PathBuf]) {
        self.mem.drag_out = Some(paths.to_vec());
    }

    /// Like [`Ui::start_drag_files`], with the items themselves following the mouse (as
    /// they were drawn in the window), held at the point where they were grabbed.
    pub fn start_drag_files_with(&mut self, paths: &[std::path::PathBuf], image: DragImage) {
        self.mem.drag_out = Some(paths.to_vec());
        self.mem.drag_image = Some(image);
    }

    /// The pixel scale to draw a [`DragImage`] at (whole: the picture is a surface of its own).
    pub fn drag_scale(&self) -> f32 {
        self.c.scale.ceil().max(1.0)
    }

    /// Arquivos soltos nesta janela só são lidos (o app não os move): o arrastar vira "copiar".
    pub fn drop_as_copy(&mut self) {
        self.mem.drop_copy = true;
    }

    /// Algo (arquivos de outro app ou desta janela) está sendo arrastado por cima.
    /// The pinch of two fingers on the touchpad over `r` in this frame, as the factor of zoom
    /// (1 = none; more than 1 = the fingers opened: zoom in).
    pub fn pinch_in(&self, r: Rect) -> f32 {
        if self.input.pinch != 0.0 && r.contains(self.ipos()) { self.input.pinch.exp() } else { 1.0 }
    }

    pub fn drag_hovering(&self) -> bool {
        self.mem.dnd_hover
    }

    /// Arquivos soltos nesta janela e o ponto onde caíram.
    pub fn take_drop(&mut self) -> Option<(Vec<std::path::PathBuf>, (f32, f32))> {
        self.mem.dropped.take()
    }

    /// Texto colado que chegou (pedido com `request_paste`).
    pub fn take_paste(&mut self) -> Option<String> {
        match self.mem.paste_in.take() {
            Some((0, t)) => Some(t),
            other => {
                self.mem.paste_in = other;
                None
            }
        }
    }

    // -----------------------------------------------------------------------
    // Interação básica
    // -----------------------------------------------------------------------

    fn hovered(&self, r: Rect) -> bool {
        self.hover_log.borrow_mut().push(self.out(r));
        !self.blocked() && self.input.inside && r.contains(self.ipos())
    }

    /// A posição do mouse lida direto (marca o quadro como dependente do ponteiro).
    fn pos(&self) -> (f32, f32) {
        self.ptr_used.set(true);
        self.ipos()
    }

    /// The pointer in the points of this place (divided by the magnification of `zoomed`).
    fn ipos(&self) -> (f32, f32) {
        (self.input.pos.0 / self.view, self.input.pos.1 / self.view)
    }

    /// A rectangle of this place in the points of the window (what is kept for later: the
    /// lists, the tips, the areas the mouse wakes).
    fn out(&self, r: Rect) -> Rect {
        let k = self.view;
        Rect::new(r.x * k, r.y * k, r.w * k, r.h * k)
    }

    /// Runs `f` magnified by `z`: a rectangle `r` drawn in it lands on `r × z` of the window,
    /// the lines and letters sharp (painted at the larger scale), and the mouse is read in
    /// the same points. The zoom of a designer.
    pub fn zoomed<R>(&mut self, z: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let (scale, w, h, view) = (self.c.scale, self.c.w, self.c.h, self.view);
        self.c.scale = scale * z;
        self.c.w = w / z;
        self.c.h = h / z;
        self.view = view * z;
        let r = f(self);
        (self.c.scale, self.c.w, self.c.h, self.view) = (scale, w, h, view);
        r
    }

    /// The magnification of the `zoomed` this runs in (1 outside).
    pub fn view_zoom(&self) -> f32 {
        self.view
    }

    /// Lógica de clique comum: devolve (hover, pressionado agora, clicado).
    fn interact(&mut self, id: Id, r: Rect) -> (bool, bool, bool) {
        let hover = self.hovered(r);
        self.interact_if(id, hover)
    }

    /// The same, for an area that is not a rectangle: `hover` says whether the mouse is in it.
    fn interact_if(&mut self, id: Id, hover: bool) -> (bool, bool, bool) {

        if hover && self.input.pressed {
            self.mem.active = Some(id);
            if self.mem.focus != Some(id) {
                self.mem.focus = None;
            }
        }
        let active = self.mem.active == Some(id);
        let mut clicked = false;
        if active && self.input.released {
            clicked = hover;
            self.mem.active = None;
        }
        (hover, active && self.input.down || (active && self.input.pressed), clicked)
    }

    // -----------------------------------------------------------------------
    // Áreas livres (para apps que desenham a própria interface)
    // -----------------------------------------------------------------------

    /// Interação com um retângulo qualquer.
    pub fn hit(&mut self, r: Rect) -> Response {
        let id = self.next_id();
        let (hover, down, clicked) = self.interact(id, r);
        let pressed = hover && self.input.pressed;
        Response { hover, down, pressed, clicked, double: pressed && self.input.clicks >= 2 }
    }

    /// Interaction with a rectangle turned around a point (`r` is the one before the turn).
    pub fn hit_turned(&mut self, r: Rect, turn: glove_paint::draw::Turn) -> Response {
        if turn.is_none() {
            return self.hit(r);
        }
        let id = self.next_id();
        let (x, y, w, h) = turn.bounds(r.x, r.y, r.w, r.h);
        // Inside the box around it, the edge of the turned one is crossed without leaving a
        // rectangle: the frame depends on where the mouse is.
        let near = self.hovered(Rect::new(x, y, w, h));
        let hover = near && r.contains(turn.undo(self.pos()));
        let (hover, down, clicked) = self.interact_if(id, hover);
        let pressed = hover && self.input.pressed;
        Response { hover, down, pressed, clicked, double: pressed && self.input.clicks >= 2 }
    }

    /// Rolagem do mouse sobre `r` neste quadro (positivo = para baixo).
    pub fn scroll_in(&self, r: Rect) -> f32 {
        if self.hovered(r) && !self.scroll_taken { self.input.scroll } else { 0.0 }
    }

    /// Ctrl with the wheel (or two fingers) over `r`: (the scrolling in points, the wheel
    /// steps; positive = down), taken from this frame so nothing below scrolls with it
    /// (zoom). `None` without Ctrl or without scrolling.
    pub fn take_ctrl_scroll_in(&mut self, r: Rect) -> Option<(f32, f32)> {
        if self.scroll_taken || !self.input.mods.ctrl || self.input.scroll == 0.0 || !self.hovered(r) {
            return None;
        }
        self.scroll_taken = true;
        Some((self.input.scroll, self.input.wheel_steps.0))
    }

    pub fn pointer(&self) -> (f32, f32) {
        self.pos()
    }

    /// O botão do mouse foi pressionado neste quadro (em qualquer lugar da janela).
    pub fn mouse_pressed(&self) -> bool {
        self.input.pressed
    }

    /// Botão do meio pressionado (`true`) ou solto (`false`) dentro de `r` neste quadro.
    pub fn middle_button(&self, r: Rect) -> Option<bool> {
        if self.blocked() || !r.contains(self.pos()) {
            return None;
        }
        if self.input.middle_pressed {
            Some(true)
        } else if self.input.middle_released {
            Some(false)
        } else {
            None
        }
    }

    /// Rolagem para os lados sobre `r` neste quadro (positivo = para a direita).
    pub fn scroll_x_in(&self, r: Rect) -> f32 {
        if self.hovered(r) { self.input.scroll_x } else { 0.0 }
    }

    /// The wheel steps over `r` in this frame (horizontal, vertical; positive = right,
    /// down), as the mouse wheel clicked them: `(0, 0)` for a touchpad, or with no step
    /// information (an old compositor, the GTK backend). Whoever passes the scrolling on to
    /// a web engine sends these instead of the pixels: the engine animates a step (smooth
    /// scrolling), while the pixels of a wheel jump at once.
    pub fn wheel_steps_in(&self, r: Rect) -> (f32, f32) {
        if self.hovered(r) { (self.input.wheel_steps.1, self.input.wheel_steps.0) } else { (0.0, 0.0) }
    }

    /// Botão direito pressionado dentro de `r` neste quadro (menus de contexto).
    pub fn right_clicked(&self, r: Rect) -> bool {
        self.input.right_pressed && !self.blocked() && r.contains(self.pos())
    }

    /// Algum botão do mouse foi pressionado ou solto neste quadro.
    pub fn mouse_buttons_changed(&self) -> bool {
        self.input.pressed || self.input.released || self.input.right_pressed
    }

    /// O cursor do mouse neste quadro (mãozinha, barra de texto); sem pedir, a seta.
    pub fn set_cursor(&mut self, c: Cursor) {
        self.mem.mouse_cursor = c;
    }

    /// 1 = clique simples, 2 = duplo, 3 = triplo (no quadro do clique; 0 sem clique).
    pub fn click_count(&self) -> u8 {
        self.input.clicks
    }

    /// O mouse está sobre a janela.
    pub fn pointer_inside(&self) -> bool {
        self.input.inside
    }

    /// O botão do mouse foi solto neste quadro.
    pub fn mouse_released(&self) -> bool {
        self.input.released
    }

    /// O botão do mouse está pressionado.
    pub fn mouse_down(&self) -> bool {
        self.input.down
    }

    /// Diz ao kit que nada do que foi desenhado neste quadro ficou para trás: o
    /// teclado ou o clique só mudaram o que foi desenhado depois. Sem isso, um
    /// quadro com eventos é desenhado duas vezes (a segunda mostra o resultado em
    /// controles desenhados antes da mudança). Vale só para este quadro.
    pub fn settled(&mut self) {
        self.mem.settled = true;
    }

    /// O mouse se moveu neste quadro.
    pub fn moved(&self) -> bool {
        self.ptr_used.set(true);
        self.input.moved
    }

    /// Desenha dentro de `r` com recorte: a função recebe um canvas local
    /// (0,0 = canto de `r`). O canvas é reaproveitado entre quadros.
    pub fn clipped(&mut self, key: u64, r: Rect, f: impl FnOnce(&mut Canvas, &Fonts)) {
        let scale = self.c.scale;
        let id = key ^ 0xc1_1b_ed;
        if !self.visible(r) {
            // Fora da área redesenhada: guarda o rascunho para o próximo quadro.
            if self.mem.scratch.contains_key(&id) {
                self.mem.scratch_used.push(id);
            }
            return;
        }
        // A new canvas is clear too (and so needs no clearing in GPU mode: at 4K, 32 MB
        // written every frame for nothing).
        let (mut sc, clean) = match self.mem.scratch.remove(&id) {
            Some((c, clean)) if c.w == r.w && c.h == r.h && c.scale == scale => (c, clean),
            _ => match Canvas::new(r.w, r.h, scale) {
                Some(c) => (c, true),
                None => return,
            },
        };
        sc.dark_remap = self.c.dark_remap;
        if self.c.gpu_on() {
            // Painted by the GPU: what it draws goes into the window's list (moved and
            // cropped), not painted on the CPU and sent as a picture of all of `r` every
            // frame (the Icons view of Files: 7 million pixels a frame at 4K).
            if clean {
                sc.set_clip(None);
                sc.set_region(None);
                sc.start_gpu_clean();
            } else {
                sc.start_gpu();
            }
            f(&mut sc, self.fonts);
            let cmds = sc.take_gpu();
            self.c.embed_gpu(cmds, r.x, r.y, r.w, r.h);
            self.mem.scratch.insert(id, (sc, true));
            self.mem.scratch_used.push(id);
            return;
        }
        // Only noting (the first pass of a frame): nothing is painted on it, so a clear one
        // stays clear (else the GPU pass after it cleared all of it again, every frame).
        let dry = self.c.is_dry();
        self.c.begin_sub(&mut sc, r.x, r.y);
        sc.clear(Color::TRANSPARENT);
        f(&mut sc, self.fonts);
        self.c.end_sub(&mut sc, r.x, r.y);
        self.mem.scratch.insert(id, (sc, dry && clean));
        self.mem.scratch_used.push(id);
    }

    /// A retained scrolling layer (PLANO, Fase 27): the content of `r`, scrolled by
    /// `offset` in a content `content_h` tall, kept in tiles `tile_px` pixels tall (the visible
    /// ones and one more above and below). A tile is painted only when it first shows or
    /// when `content_key(top, h)` (everything that decides the pixels of the content from
    /// `top`, `h` tall) changes; a frame only copies the visible part of the tiles. While
    /// scrolling, only the tile coming in is painted. `draw(canvas, fonts, top, h)` paints
    /// the content from `top` on (content coordinates: y = row_y - top), opaque. The tiles
    /// are also what the GPU will scroll by itself in a next step.
    pub fn scroll_layer(&mut self, key: u64, r: Rect, offset: f32, content_h: f32, tile_px: i32, content_key: impl Fn(f32, f32) -> u64, mut draw: impl FnMut(&mut Canvas, &Fonts, f32, f32)) {
        use std::hash::{Hash, Hasher};
        #[allow(non_snake_case)]
        let TILE_PX = tile_px.max(32);
        let scale = self.c.scale;
        let id = key ^ 0x5c70_11a7;
        let dark = self.c.dark_remap;
        let content_h = content_h.max(r.h).max(1.0);
        // In pixels: the tiles join exactly (each one starts on a whole pixel of the content).
        let tile_h = TILE_PX as f32 / scale;
        let off_px = (offset * scale).round() as i32;
        let view_px = (r.h * scale).round() as i32;
        let total_px = (content_h * scale).round() as i32;
        let last = ((total_px - 1).max(0) / TILE_PX) as i64;
        let first_needed = ((off_px / TILE_PX) as i64 - 1).max(0);
        let last_needed = (((off_px + view_px) / TILE_PX) as i64 + 1).min(last);
        let (x0, y0) = ((r.x * scale).round() as i32, (r.y * scale).round() as i32);
        let gpu = self.mem.gpu_layers;
        if gpu {
            // The tiles go under the window: here, a clear hole (the same every frame, so
            // scrolling changes nothing in the window itself).
            self.c.clear_rect(r.x, r.y, r.w, r.h);
        }
        for t in first_needed..=last_needed {
            let tid = id ^ (t as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            self.mem.layers_used.push(tid);
            let top = t as f32 * tile_h;
            let h = tile_h.min(content_h - top).max(1.0 / scale);
            let tkey = {
                let mut k = std::collections::hash_map::DefaultHasher::new();
                (content_key(top, h), r.w.to_bits(), h.to_bits(), scale.to_bits(), dark).hash(&mut k);
                k.finish()
            };
            let old = self.mem.layers.remove(&tid);
            let tile = match old {
                Some(l) if l.key == tkey && l.canvas.w == r.w && l.canvas.h == h && l.canvas.scale == scale => l,
                old => {
                    // Clear: new, or last painted in GPU mode (`take_gpu` leaves it so).
                    let reuse = old.map(|l| (l.cmds.is_some(), l.canvas)).filter(|(_, c)| c.w == r.w && c.h == h && c.scale == scale);
                    let (clean, mut canvas) = match reuse {
                        Some(v) => v,
                        None => match Canvas::new(r.w, h, scale) {
                            Some(c) => (true, c),
                            None => continue,
                        },
                    };
                    canvas.dark_remap = dark;
                    canvas.set_clip(None);
                    canvas.set_region(None);
                    let cmds = if gpu && self.mem.gpu_paint {
                        if clean {
                            canvas.start_gpu_clean();
                        } else {
                            canvas.start_gpu();
                        }
                        draw(&mut canvas, self.fonts, top, h);
                        Some(canvas.take_gpu())
                    } else {
                        draw(&mut canvas, self.fonts, top, h);
                        None
                    };
                    self.mem.layer_gen += 1;
                    Layer { canvas, key: tkey, version: self.mem.layer_gen, cmds }
                }
            };
            // The visible part of this tile.
            let tile_top_px = t as i32 * TILE_PX;
            let a = off_px.max(tile_top_px);
            let b = (off_px + view_px).min(tile_top_px + tile.canvas.px_height() as i32);
            if b > a {
                let dst_y = (y0 + (a - off_px)) as f32 / scale;
                if gpu {
                    self.mem.layer_out.push(LayerPlace { tid, version: tile.version, x: x0 as f32 / scale, y: dst_y, w: r.w, src_y: a - tile_top_px, h_px: b - a, stretch: None });
                } else {
                    self.c.draw_layer_window(&tile.canvas, a - tile_top_px, b - a, x0 as f32 / scale, dst_y, tile.key);
                }
            }
            self.mem.layers.insert(tid, tile);
        }
        self.mem.layer_last.insert(id, (offset, r, TILE_PX));
    }

    /// The tiles of the scrolling layer `key` as they were last painted, stretched by `k` and
    /// moved by `shift` (logical): what was at `p` (relative to `r`) shows at `r + shift + k·p`.
    /// Nothing is painted: the GPU of the compositor scales the tiles, so a zoom follows the
    /// mouse wheel at once, and the app paints them sharp at the new size when the wheel
    /// stops. Where no painted tile reaches shows `bg`. False when it cannot be done (no
    /// GPU layers, the layer never painted, the area changed size): paint it as usual.
    pub fn scroll_layer_stretched(&mut self, key: u64, r: Rect, k: f32, shift: (f32, f32), bg: Color) -> bool {
        let id = key ^ 0x5c70_11a7;
        if !self.mem.gpu_layers || !(k.is_finite() && k > 0.0) {
            return false;
        }
        let Some(&(offset, r0, tile_px)) = self.mem.layer_last.get(&id) else { return false };
        if r0 != r {
            return false;
        }
        let scale = self.c.scale;
        let tile_h = tile_px as f32 / scale;
        // Edges on whole logical pixels, each tile ending where the next starts.
        let edge_y = |c: f32| (r.y + shift.1 + k * (c - offset)).round();
        let (x0, x1) = ((r.x + shift.0).round(), (r.x + shift.0 + k * r.w).round());
        let (vx0, vx1) = (x0.max(r.x.round()), x1.min((r.x + r.w).round()));
        if vx1 <= vx0 || x1 <= x0 {
            self.c.fill_rect(r.x, r.y, r.w, r.h, &solid(bg));
            return true;
        }
        // The rows the tiles cover (top, bottom): the hole for them, and the background only
        // around it (the window repaints only what changed, not the whole area every step).
        let mut rows: Vec<(f32, f32)> = Vec::new();
        let first = ((offset - shift.1 / k) / tile_h).floor().max(0.0) as i64;
        let last = ((offset + (r.h - shift.1) / k) / tile_h).floor() as i64;
        for t in first..=last {
            let tid = id ^ (t as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let Some(tile) = self.mem.layers.get(&tid) else { continue };
            self.mem.layers_used.push(tid);
            let top = t as f32 * tile_h;
            let (y0, y1) = (edge_y(top), edge_y(top + tile.canvas.h));
            let (vy0, vy1) = (y0.max(r.y.round()), y1.min((r.y + r.h).round()));
            if vy1 <= vy0 || y1 <= y0 {
                continue;
            }
            let (pw, ph) = (tile.canvas.px_width() as f32, tile.canvas.px_height() as f32);
            let sx = ((vx0 - x0) / (x1 - x0) * pw).clamp(0.0, pw - 1.0);
            let sy = ((vy0 - y0) / (y1 - y0) * ph).clamp(0.0, ph - 1.0);
            let sw = ((vx1 - vx0) / (x1 - x0) * pw).min(pw - sx).max(1.0);
            let sh = ((vy1 - vy0) / (y1 - y0) * ph).min(ph - sy).max(1.0);
            // Tiles next to each other make one row: one hole, the same while the zoom goes on.
            match rows.last_mut() {
                Some(last) if (last.1 - vy0).abs() < 0.01 => last.1 = vy1,
                _ => rows.push((vy0, vy1)),
            }
            self.mem.layer_out.push(LayerPlace { tid, version: tile.version, x: vx0, y: vy0, w: vx1 - vx0, src_y: sy as i32, h_px: sh as i32, stretch: Some(([sx, sy, sw, sh], vy1 - vy0)) });
        }
        let bgp = solid(bg);
        let c = &mut *self.c;
        let mut fill = |x: f32, y: f32, w: f32, h: f32| {
            if w > 0.0 && h > 0.0 {
                c.fill_rect(x, y, w, h, &bgp);
            }
        };
        let mut y = r.y;
        for &(a, b) in &rows {
            fill(r.x, y, r.w, a - y);
            fill(r.x, a, vx0 - r.x, b - a);
            fill(vx1, a, r.x + r.w - vx1, b - a);
            y = y.max(b);
        }
        fill(r.x, y, r.w, r.y + r.h - y);
        for (a, b) in rows {
            // Covering the whole area: the very hole of `scroll_layer` (nothing to repaint).
            if vx0 <= r.x.round() && vx1 >= (r.x + r.w).round() && a <= r.y.round() && b >= (r.y + r.h).round() {
                self.c.clear_rect(r.x, r.y, r.w, r.h);
            } else {
                self.c.clear_rect(vx0, a, vx1 - vx0, b - a);
            }
        }
        true
    }

    // -----------------------------------------------------------------------
    // Texto
    // -----------------------------------------------------------------------

    pub fn text_width(&self, t: &str, px: f32, bold: bool) -> f32 {
        self.fonts.measure(t, px, bold)
    }

    pub fn label_ex(&mut self, t: &str, px: f32, bold: bool, color: Color) {
        let w = self.fonts.measure(t, px, bold).ceil();
        let h = (px * 1.35).ceil();
        let r = self.alloc(w, h);
        self.fonts.draw(self.c, t, r.x, r.y + px, px, bold, color);
    }

    pub fn label(&mut self, t: &str) {
        self.label_ex(t, TEXT, false, ink());
    }

    pub fn heading(&mut self, t: &str) {
        self.label_ex(t, TEXT, true, ink());
    }

    pub fn small(&mut self, t: &str) {
        self.label_ex(t, 11.0, false, rgba(90, 90, 90, 255));
    }

    /// Small text in several lines, broken at the available width (an explanation under a
    /// check box that would go past the edge of the window).
    pub fn small_wrapped(&mut self, t: &str) {
        let max = self.available_width();
        let mut line = String::new();
        for word in t.split_whitespace() {
            let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if self.fonts.measure(&test, 11.0, false) > max && !line.is_empty() {
                self.small(&line);
                line = word.to_string();
            } else {
                line = test;
            }
        }
        if !line.is_empty() {
            self.small(&line);
        }
    }

    /// Rótulo alinhado à direita numa largura fixa (formulários).
    pub fn label_right(&mut self, t: &str, width: f32) {
        // Maior que a coluna: termina em "…" (nunca passa da borda da área).
        let t = self.fonts.ellipsize(t, TEXT, false, width);
        let w = self.fonts.measure(&t, TEXT, false);
        let r = self.alloc(width, CONTROL_H);
        self.fonts.draw(self.c, &t, r.x + width - w, r.y + 15.0, TEXT, false, ink());
    }

    /// Largura de um texto no tamanho dos rótulos (para medir colunas de formulário).
    pub fn label_width(&self, t: &str) -> f32 {
        self.fonts.measure(t, TEXT, false)
    }

    /// Texto em várias linhas, quebrado na largura disponível.
    pub fn paragraph(&mut self, t: &str) {
        let max = self.available_width();
        let mut line = String::new();
        for word in t.split_whitespace() {
            let test = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if self.fonts.measure(&test, 12.0, false) > max && !line.is_empty() {
                self.label_ex(&line, 12.0, false, rgba(50, 50, 50, 255));
                line = word.to_string();
            } else {
                line = test;
            }
        }
        if !line.is_empty() {
            self.label_ex(&line, 12.0, false, rgba(50, 50, 50, 255));
        }
    }

    pub fn separator(&mut self) {
        let w = self.available_width();
        let r = self.alloc(w, 2.0);
        self.c.hline(r.x, r.y, w, rgba(0, 0, 0, 50));
        self.c.hline(r.x, r.y + 1.0, w, rgba(255, 255, 255, 200));
    }

    // -----------------------------------------------------------------------
    // Botões
    // -----------------------------------------------------------------------

    fn push_button(&mut self, t: &str, default: bool, min_w: f32) -> bool {
        let id = self.next_id();
        let w = (self.fonts.measure(t, TEXT, false) + 32.0).max(min_w).ceil();
        let r = self.alloc(w, CONTROL_H);
        let (_, down, clicked) = self.interact(id, r);
        let base = if (down || default) && !self.dimmed { self.theme.accent } else { rgba(238, 238, 240, 255) };
        let base = if down { darken(base, 0.2) } else { base };
        gel_rect(self.c, r.x, r.y, r.w, r.h, r.h / 2.0, base);
        let tw = self.fonts.measure(t, TEXT, false);
        // No moderno, o botão principal (azul liso) tem o texto branco.
        let col = if self.dimmed { rgba(150, 150, 154, 255) } else if self.theme.modern && (down || default) { Color::WHITE } else { ink() };
        self.fonts.draw(self.c, t, r.x + (r.w - tw) / 2.0, r.y + 15.5, TEXT, false, col);
        clicked
    }

    pub fn button(&mut self, t: &str) -> bool {
        self.push_button(t, false, 70.0)
    }

    /// Um botão com a largura dada (nunca menor que o texto): o Glove Forms, quando a regra
    /// estica o botão de uma âncora à outra.
    pub fn button_w(&mut self, t: &str, default: bool, w: f32) -> bool {
        self.push_button(t, default, w)
    }

    /// Botão principal (azul).
    pub fn default_button(&mut self, t: &str) -> bool {
        self.push_button(t, true, 70.0)
    }

    /// A main button that may be off: gray, and it does not take the click.
    pub fn default_button_on(&mut self, t: &str, on: bool) -> bool {
        let was = (self.sheet_blocked, self.dimmed);
        if !on {
            (self.sheet_blocked, self.dimmed) = (true, true);
        }
        let clicked = self.push_button(t, on, 70.0);
        (self.sheet_blocked, self.dimmed) = was;
        clicked && on
    }

    pub fn small_button(&mut self, t: &str) -> bool {
        self.push_button(t, false, 0.0)
    }

    /// Botão de gel numa posição livre (grades, teclados). `lit` = aceso (ex.: operação ativa).
    /// Tecla neutra (calculadora, teclados): gel claro, texto normal, escurece ao apertar.
    pub fn key_button(&mut self, r: Rect, t: &str, px: f32, lit: bool) -> bool {
        let id = self.next_id();
        let (_, down, clicked) = self.interact(id, r);
        let base = rgba(242, 242, 244, 255);
        let b = if down { darken(base, 0.22) } else if lit { darken(base, 0.12) } else { base };
        gel_rect(self.c, r.x, r.y, r.w, r.h, 5.0, b);
        self.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 5.0), &solid(rgba(120, 120, 126, 255)), 1.0);
        let tw = self.fonts.measure(t, px, false);
        self.fonts.draw(self.c, t, r.x + (r.w - tw) / 2.0, r.y + r.h / 2.0 + px * 0.36, px, false, rgba(25, 25, 25, 255));
        clicked
    }

    /// A button as the style of a screen draws it (`.gform` `<style>`): the look of each state
    /// (`[normal, hover, active]`). The colors are drawn as they are (the dark mode does not
    /// change them: the style already says the colors of each theme).
    pub fn styled_button(&mut self, r: Rect, t: &str, looks: &[KeyLook; 3]) -> bool {
        let id = self.next_id();
        let (hover, down, clicked) = self.interact(id, r);
        let l = if down { &looks[2] } else if hover { &looks[1] } else { &looks[0] };
        let remap = std::mem::replace(&mut self.c.dark_remap, false);
        let rad = l.radius.min(r.w.min(r.h) / 2.0);
        if let Some(bg) = l.background {
            self.c.fill(rrect(r.x, r.y, r.w, r.h, rad), &solid(bg));
        }
        if let Some((w, c)) = l.border {
            self.c.stroke(rrect(r.x + w / 2.0, r.y + w / 2.0, r.w - w, r.h - w, (rad - w / 2.0).max(0.0)), &solid(c), w);
        }
        let mut px = l.px;
        while self.fonts.measure(t, px, l.bold) > r.w - 8.0 && px > 8.0 {
            px -= 1.0;
        }
        let tw = self.fonts.measure(t, px, l.bold);
        self.fonts.draw(self.c, t, r.x + (r.w - tw) / 2.0, r.y + r.h / 2.0 + px * 0.36, px, l.bold, l.color);
        self.c.dark_remap = remap;
        clicked && !self.dimmed
    }

    pub fn gel_button(&mut self, r: Rect, t: &str, base: Color, px: f32, lit: bool) -> bool {
        let id = self.next_id();
        let (_, down, clicked) = self.interact(id, r);
        let b = if down { darken(base, 0.25) } else if lit { lighten(base, 0.35) } else { base };
        gel_rect(self.c, r.x, r.y, r.w, r.h, (r.h / 2.0).min(10.0), b);
        let tw = self.fonts.measure(t, px, true);
        let ink = if base.red() + base.green() + base.blue() < 1.6 { Color::WHITE } else { rgba(25, 25, 25, 255) };
        self.fonts.draw(self.c, t, r.x + (r.w - tw) / 2.0, r.y + r.h / 2.0 + px * 0.36, px, true, ink);
        clicked
    }

    /// Texto digitado neste quadro.
    pub fn typed(&self) -> &str {
        if self.text_dropped {
            ""
        } else {
            &self.input.text
        }
    }

    /// Teclas especiais pressionadas neste quadro.
    pub fn keys(&self) -> &[KeyPress] {
        &self.input.keys
    }

    /// Drops the text typed this frame (a key the app used for a command, as the second key
    /// of a chord, does not go into the field).
    pub fn drop_typed(&mut self) {
        self.text_dropped = true;
    }

    // -----------------------------------------------------------------------
    // Caixas de seleção e rádio
    // -----------------------------------------------------------------------

    /// The lines and the area of a check box or radio label: one line, or — in a column,
    /// when the text would go past the edge of its area — as many as it takes.
    fn toggle_label(&mut self, t: &str) -> (Vec<String>, Rect) {
        let max = self.available_width() - 20.0;
        let tw = self.fonts.measure(t, TEXT, false);
        let column = !self.stack.last().unwrap().horizontal;
        let lines = if column && tw > max && max >= 60.0 { wrap_lines(self.fonts, t, TEXT, false, max) } else { vec![t.to_string()] };
        let w = lines.iter().map(|l| self.fonts.measure(l, TEXT, false)).fold(0.0, f32::max);
        let r = self.alloc(20.0 + w, 18.0 + TOGGLE_LINE * (lines.len() - 1) as f32);
        (lines, r)
    }

    fn draw_toggle_label(&mut self, lines: &[String], r: Rect, col: Color) {
        for (i, l) in lines.iter().enumerate() {
            self.fonts.draw(self.c, l, r.x + 20.0, r.y + 14.0 + TOGGLE_LINE * i as f32, TEXT, false, col);
        }
    }

    pub fn checkbox(&mut self, value: &mut bool, t: &str) -> bool {
        let id = self.next_id();
        let (lines, r) = self.toggle_label(t);
        let (_, down, clicked) = self.interact(id, r);
        if clicked {
            *value = !*value;
        }
        let (bx, by, s) = (r.x + 1.0, r.y + 2.0, 14.0);
        let base = if *value && self.dimmed { rgba(178, 178, 184, 255) } else if *value { self.theme.accent } else { rgba(240, 240, 242, 255) };
        gel_rect(self.c, bx, by, s, s, 3.5, if down { darken(base, 0.2) } else { base });
        if *value {
            let mut pb = glove_paint::tiny_skia::PathBuilder::new();
            pb.move_to(bx + 3.5, by + 7.5);
            pb.line_to(bx + 6.3, by + 10.5);
            pb.line_to(bx + 11.0, by + 3.5);
            let check = if self.theme.modern { Color::WHITE } else { rgba(20, 30, 60, 240) };
            self.c.stroke(pb.finish(), &solid(check), 2.0);
        }
        let col = if self.dimmed { rgba(150, 150, 154, 255) } else { ink() };
        self.draw_toggle_label(&lines, r, col);
        clicked
    }

    pub fn radio(&mut self, selected: bool, t: &str) -> bool {
        let id = self.next_id();
        let (lines, r) = self.toggle_label(t);
        let (_, down, clicked) = self.interact(id, r);
        let (cx, cy) = (r.x + 8.0, r.y + 9.0);
        // Desligado (`set_active(false)`): cinza, a escolha ainda à vista.
        let base = if selected && self.dimmed { rgba(178, 178, 184, 255) } else if selected { self.theme.accent } else { rgba(240, 240, 242, 255) };
        gel_circle(self.c, cx, cy, 7.0, if down { darken(base, 0.2) } else { base });
        if selected {
            let dot = if self.theme.modern { Color::WHITE } else { rgba(20, 30, 60, 230) };
            self.c.fill(circle(cx, cy + if self.theme.modern { 0.0 } else { 0.5 }, 2.8), &solid(dot));
        }
        let col = if self.dimmed { rgba(150, 150, 154, 255) } else { ink() };
        self.draw_toggle_label(&lines, r, col);
        clicked && !selected
    }

    /// Grupo de rádios; devolve verdadeiro se mudou.
    pub fn radio_group(&mut self, value: &mut usize, options: &[&str]) -> bool {
        let mut changed = false;
        for (i, o) in options.iter().enumerate() {
            if self.radio(*value == i, o) {
                *value = i;
                changed = true;
            }
        }
        changed
    }

    // -----------------------------------------------------------------------
    // Slider
    // -----------------------------------------------------------------------

    /// Slider horizontal. Devolve verdadeiro enquanto o valor muda.
    pub fn slider(&mut self, value: &mut f32, min: f32, max: f32, width: f32) -> bool {
        let id = self.next_id();
        let r = self.alloc(width, 20.0);
        let track = Rect::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, 5.0);
        let hover = self.hovered(r);
        if hover && self.input.pressed {
            self.mem.slider_grab = Some(id);
        }
        let mut changed = false;
        if self.mem.slider_grab == Some(id) {
            if self.input.down || self.input.pressed {
                let t = ((self.pos().0 - track.x) / track.w).clamp(0.0, 1.0);
                let v = min + t * (max - min);
                if (v - *value).abs() > f32::EPSILON {
                    *value = v;
                    changed = true;
                }
            }
            if self.input.released {
                self.mem.slider_grab = None;
            }
        }
        // Trilho fino afundado, sem preenchimento (10.4) e polegar redondo em gel.
        slider_track(self.c, track);
        let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
        let kx = track.x + track.w * t;
        let grabbed = self.mem.slider_grab == Some(id);
        let a = self.theme.accent;
        gel_circle(self.c, kx, r.y + 10.5, 7.5, if grabbed { lighten(a, 0.2) } else { lighten(a, 0.5) });
        changed
    }

    /// Slider com marcas de graduação e rótulos embaixo (10.3/10.4): polegar azul em
    /// forma de escudo apontando para as marcas. `labels` são (posição de 0 a 1, texto).
    /// Com `snap`, o valor pula de marca em marca. Apagado (`enabled` falso) não responde.
    pub fn slider_ticks(&mut self, value: &mut f32, min: f32, max: f32, width: f32, ticks: &Ticks, enabled: bool) -> bool {
        let id = self.next_id();
        // O trilho fica na altura do texto do rótulo do formulário.
        let h = if ticks.labels.is_empty() { 29.0 } else { 41.0 };
        let r = self.alloc(width, h);
        let track = Rect::new(r.x + 8.0, r.y + 9.0, r.w - 16.0, 4.0);
        let mut changed = false;
        if enabled {
            if self.hovered(Rect::new(r.x, r.y, r.w, 25.0)) && self.input.pressed {
                self.mem.slider_grab = Some(id);
            }
            if self.mem.slider_grab == Some(id) {
                if self.input.down || self.input.pressed {
                    let mut t = ((self.pos().0 - track.x) / track.w).clamp(0.0, 1.0);
                    if ticks.snap && ticks.count > 1 {
                        let n = (ticks.count - 1) as f32;
                        t = (t * n).round() / n;
                    }
                    let v = min + t * (max - min);
                    if (v - *value).abs() > f32::EPSILON {
                        *value = v;
                        changed = true;
                    }
                }
                if self.input.released {
                    self.mem.slider_grab = None;
                }
            }
        }
        slider_track(self.c, track);
        // Marcas
        let mark = if enabled { rgba(110, 110, 116, 255) } else { rgba(170, 170, 176, 255) };
        if ticks.count > 1 {
            for i in 0..ticks.count {
                let x = (track.x + track.w * i as f32 / (ticks.count - 1) as f32).round() + 0.5;
                self.c.fill_rect(x - 0.5, r.y + 22.0, 1.0, 4.0, &solid(mark));
            }
        }
        // Rótulos (presos dentro da largura do controle)
        let ink_l = if enabled { rgba(40, 40, 44, 255) } else { rgba(150, 150, 156, 255) };
        for (pos, label) in ticks.labels {
            let tw = self.fonts.measure(label, 10.0, false);
            let x = (track.x + track.w * pos - tw / 2.0).clamp(r.x, r.x + r.w - tw);
            self.fonts.draw(self.c, label, x, r.y + 37.0, 10.0, false, ink_l);
        }
        // Polegar redondo, igual ao dos sliders sem marcas (um só padrão).
        let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
        let kx = (track.x + track.w * t).round();
        let grabbed = self.mem.slider_grab == Some(id);
        let a = self.theme.accent;
        let base = if !enabled { rgba(238, 238, 240, 255) } else if grabbed { lighten(a, 0.2) } else { lighten(a, 0.5) };
        gel_circle(self.c, kx, track.y + track.h / 2.0, 7.5, base);
        changed
    }

    // -----------------------------------------------------------------------
    // Pop-up (lista suspensa)
    // -----------------------------------------------------------------------

    /// A `popup` drawn as a glass pill with white text (the login screen of the Modern look).
    pub fn glass_popup(&mut self, value: &mut usize, options: &[String], width: f32) -> bool {
        self.mem.glass_popup = true;
        let changed = self.popup(value, options, width);
        self.mem.glass_popup = false;
        changed
    }

    pub fn popup(&mut self, value: &mut usize, options: &[String], width: f32) -> bool {
        let id = self.next_id();
        let r = self.alloc(width, CONTROL_H);
        let mut changed = false;
        if let Some((pid, idx)) = self.mem.popup_choice {
            if pid == id {
                self.mem.popup_choice = None;
                // The choice of a list in a surface of its own comes without an event of this
                // window: another pass, or the noted frame would have the new value and the
                // painted one what the app had before.
                self.redraw = true;
                if idx != *value && idx < options.len() {
                    *value = idx;
                    changed = true;
                }
            }
        }
        let open = self.mem.popup.as_ref().is_some_and(|p| p.id == id);
        let (_, _, clicked) = self.interact(id, r);
        if clicked && !open {
            let item_h = 20.0;
            let h = options.len() as f32 * item_h + 8.0;
            // Kept in the points of the window: the list is drawn at the end, unmagnified.
            let o = self.out(r);
            let y = (o.y - (*value as f32) * item_h - 4.0).clamp(2.0, (self.c.h * self.view - h - 2.0).max(2.0));
            self.mem.popup = Some(PopupState { fresh: true, id, rect: Rect::new(o.x, y, o.w, h), items: options.to_vec(), selected: *value, anchor: o, native: None });
            self.redraw = true;
        }

        let cap = 20.0;
        let ax = r.x + r.w - cap / 2.0;
        if std::mem::take(&mut self.mem.glass_popup) {
            // Glass pill: the name in the middle, white chevrons at the right end.
            self.glass_pill(r, open);
            let cx = r.x + r.w - r.h / 2.0 - 2.0;
            let chevron = |c: &mut Canvas, y: f32, d: f32| {
                let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                pb.move_to(cx - 3.0, y);
                pb.line_to(cx, y + 3.0 * d);
                pb.line_to(cx + 3.0, y);
                c.stroke(pb.finish(), &solid(rgba(255, 255, 255, 220)), 1.4);
            };
            chevron(self.c, r.y + r.h / 2.0 - 1.5, -1.0);
            chevron(self.c, r.y + r.h / 2.0 + 1.5, 1.0);
            let label = options.get(*value).map(|s| s.as_str()).unwrap_or("");
            let t = self.fonts.ellipsize(label, TEXT, false, r.w - r.h - 16.0);
            let tw = self.fonts.measure(&t, TEXT, false);
            let remap = std::mem::replace(&mut self.c.dark_remap, false);
            self.fonts.draw(self.c, &t, r.x + (r.w - tw) / 2.0, r.y + r.h / 2.0 + TEXT * 0.36, TEXT, false, Color::WHITE);
            self.c.dark_remap = remap;
            return changed;
        }
        if self.theme.modern {
            // Moderno: o corpo liso e, no lugar da ponta de gel, um quadradinho liso na
            // cor de destaque com as duas setas em traço branco.
            gel_rect(self.c, r.x, r.y, r.w, r.h, 5.0, rgba(244, 244, 246, 255));
            let (bx, by, bs) = (r.x + r.w - cap + 1.0, r.y + 3.0, r.h - 6.0);
            self.c.fill(rrect(bx, by, bs, bs, 4.0), &solid(if self.dimmed { rgba(170, 170, 176, 255) } else { self.theme.accent }));
            let cx = bx + bs / 2.0;
            let chevron = |c: &mut Canvas, y: f32, d: f32| {
                let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                pb.move_to(cx - 3.0, y);
                pb.line_to(cx, y + 3.0 * d);
                pb.line_to(cx + 3.0, y);
                c.stroke(pb.finish(), &solid(Color::WHITE), 1.4);
            };
            chevron(self.c, r.y + r.h / 2.0 - 1.5, -1.0);
            chevron(self.c, r.y + r.h / 2.0 + 1.5, 1.0);
        } else {
            // Corpo branco + ponta azul com setas
            gel_rect(self.c, r.x, r.y, r.w, r.h, 5.0, rgba(244, 244, 246, 255));
            self.c.fill(rrect4(r.x + r.w - cap, r.y + 1.0, cap - 1.0, r.h - 2.0, [0.0, 4.0, 4.0, 0.0]), &vgrad(r.y, r.y + r.h, &[(0.0, darken(self.theme.accent, 0.05)), (0.5, self.theme.accent), (1.0, lighten(self.theme.accent, 0.5))]));
            self.c.fill(rrect4(r.x + r.w - cap + 1.0, r.y + 2.0, cap - 3.0, r.h * 0.45, [0.0, 3.0, 1.0, 0.0]), &solid(rgba(255, 255, 255, 110)));
            let arrow = |c: &mut Canvas, y: f32, up: bool| {
                let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                let d = if up { -1.0 } else { 1.0 };
                pb.move_to(ax - 3.5, y);
                pb.line_to(ax + 3.5, y);
                pb.line_to(ax, y + 3.5 * d);
                pb.close();
                c.fill(pb.finish(), &solid(rgba(20, 30, 60, 230)));
            };
            arrow(self.c, r.y + 9.5, true);
            arrow(self.c, r.y + 12.5, false);
        }
        let label = options.get(*value).map(|s| s.as_str()).unwrap_or("");
        let t = self.fonts.ellipsize(label, TEXT, false, r.w - cap - 16.0);
        self.fonts.draw(self.c, &t, r.x + 10.0, r.y + 15.5, TEXT, false, ink());
        changed
    }

    // -----------------------------------------------------------------------
    // Campo de texto
    // -----------------------------------------------------------------------

    /// Edição de uma linha de texto em `r` (foco pelo clique, digitação, setas).
    /// Devolve (mudou, Enter pressionado).
    fn edit_line(&mut self, id: Id, r: Rect, value: &mut String) -> (bool, bool) {
        let hover = self.hovered(r);
        if hover {
            self.mem.mouse_cursor = Cursor::Text;
        }
        if hover && self.input.pressed {
            self.mem.focus = Some(id);
            self.mem.cursor.insert(id, value.chars().count());
        } else if self.input.pressed && !hover && self.mem.focus == Some(id) {
            self.mem.focus = None;
        }
        let focused = self.mem.focus == Some(id);
        let mut changed = false;
        let mut enter = false;
        if focused {
            let mut cur = (*self.mem.cursor.get(&id).unwrap_or(&value.chars().count())).min(value.chars().count());
            let byte = |s: &String, ci: usize| s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len());
            // O texto colado (pedido com Ctrl+V) entra no cursor, numa linha só.
            if let Some((pid, text)) = self.mem.paste_in.take() {
                if pid == id {
                    for ch in text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).filter(|c| !c.is_control()) {
                        let b = byte(value, cur);
                        value.insert(b, ch);
                        cur += 1;
                        changed = true;
                    }
                } else {
                    self.mem.paste_in = Some((pid, text));
                }
            }
            if self.input.keys.iter().any(|k| k.combo == "Ctrl+V") {
                self.mem.paste_req = Some(id);
            }
            for ch in self.typed().chars().filter(|c| !c.is_control()) {
                let b = byte(value, cur);
                value.insert(b, ch);
                cur += 1;
                changed = true;
            }
            for k in &self.input.keys {
                match k.key {
                    Key::Backspace if cur > 0 => {
                        let b = byte(value, cur - 1);
                        value.remove(b);
                        cur -= 1;
                        changed = true;
                    }
                    Key::Delete if cur < value.chars().count() => {
                        let b = byte(value, cur);
                        value.remove(b);
                        changed = true;
                    }
                    Key::Left => cur = cur.saturating_sub(1),
                    Key::Right => cur = (cur + 1).min(value.chars().count()),
                    Key::Home => cur = 0,
                    Key::End => cur = value.chars().count(),
                    Key::Enter => {
                        enter = true;
                        self.mem.focus = None;
                    }
                    Key::Escape => self.mem.focus = None,
                    _ => {}
                }
            }
            self.mem.cursor.insert(id, cur);
        }
        (changed, enter)
    }

    /// Campo de uma linha com seleção (como a barra de endereço de um navegador): clicar
    /// põe o cursor no lugar, arrastar escolhe, dois cliques escolhem a palavra e três a
    /// linha; Shift com as setas, Ctrl com as setas anda por palavra; Ctrl+A, Ctrl+C,
    /// Ctrl+X, Ctrl+V e Ctrl+Z; o botão direito abre Recortar, Copiar, Colar e Selecionar
    /// Tudo. O texto longo rola para os lados. `autofocus` põe o cursor nele com tudo
    /// escolhido (digitar troca tudo). Devolve (mudou, Enter).
    pub fn line_edit(&mut self, r: Rect, buf: &mut TextBuffer, autofocus: bool) -> (bool, bool) {
        let id = self.next_id();
        let px = (r.h * 0.56).min(TEXT);
        let (changed, enter, focused) = self.editar_linha(id, r, buf, autofocus.then_some(true), true, px);
        // O campo.
        if self.theme.modern {
            self.field_well(r, focused);
        } else {
            self.c.fill(rrect(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 9.0), &solid(with_alpha(self.theme.accent, if focused { 0.5 } else { 0.25 })));
            self.c.fill(rrect(r.x, r.y, r.w, r.h, 7.0), &solid(Color::WHITE));
        }
        self.texto_da_linha(id, r, buf, focused, px);
        (changed, enter)
    }

    /// O motor dos campos de uma linha (`line_edit`, `text_field`, `text_field_in`): o
    /// mouse, o teclado, a área de transferência e o menu do botão direito. `autofocus`:
    /// `Some(true)` põe o cursor com tudo escolhido, `Some(false)` põe o cursor no fim.
    /// `clique_escolhe_tudo`: o primeiro clique escolhe o texto inteiro (a barra de
    /// endereço); sem ele, o clique põe o cursor no lugar. Devolve (mudou, Enter, em foco).
    fn editar_linha(&mut self, id: Id, r: Rect, buf: &mut TextBuffer, autofocus: Option<bool>, clique_escolhe_tudo: bool, px: f32) -> (bool, bool, bool) {
        const PAD: f32 = 6.0;
        let fonts = self.fonts;
        let width = |s: &str| fonts.measure(s, px, false);
        self.mem.focus_order.push(id);
        if self.mem.focus_enter == Some(id) {
            self.mem.focus_enter = None;
            buf.select_all();
            buf.reveal = true;
        }
        match autofocus {
            Some(true) => {
                self.mem.focus = Some(id);
                buf.select_all();
                buf.reveal = true;
            }
            Some(false) => {
                self.mem.focus = Some(id);
                let fim = buf.len();
                buf.set_cursor(fim, false);
                buf.reveal = true;
            }
            None => {}
        }
        // Posição x (no conteúdo) → byte no texto.
        let hit = |buf: &TextBuffer, x: f32| -> usize { fonts.index_at(buf.text(), px, false, x) };
        let hover = self.hovered(r);
        if hover {
            self.mem.mouse_cursor = Cursor::Text;
        }
        let local_x = |ui: &Self, buf: &TextBuffer| ui.pos().0 - r.x - PAD + buf.scroll_x;
        if hover && self.input.pressed {
            let ja = self.mem.focus == Some(id);
            self.mem.focus = Some(id);
            self.mem.active = Some(id);
            let p = hit(buf, local_x(self, buf));
            if self.input.clicks >= 3 {
                buf.select_all();
            } else if self.input.clicks == 2 {
                buf.select_word(p);
            } else if !ja && clique_escolhe_tudo && autofocus.is_none() {
                // O primeiro clique escolhe tudo (digitar troca o endereço inteiro); com o
                // campo já em foco, o clique põe o cursor no lugar.
                buf.select_all();
            } else {
                buf.set_cursor(p, self.input.mods.shift);
            }
            buf.reveal = true;
        } else if self.mem.active == Some(id) && self.input.down && self.input.moved && !self.input.pressed && self.mem.focus == Some(id) {
            let p = hit(buf, local_x(self, buf));
            if p != buf.cursor {
                buf.set_cursor(p, true);
                buf.reveal = true;
            }
        } else if self.input.pressed && !hover && self.mem.focus == Some(id) {
            self.mem.focus = None;
        }
        // O botão direito: o menu do campo (o cursor vai para ele; a seleção fica).
        if hover && self.input.right_pressed && !self.blocked() {
            self.mem.focus = Some(id);
            self.mem.campo_menu = Some(id);
            let sel = buf.has_selection();
            let itens = [
                MenuItem::new(MENU_RECORTAR, tr!("Recortar"), "Ctrl+X").enabled(sel),
                MenuItem::new(MENU_COPIAR, tr!("Copiar"), "Ctrl+C").enabled(sel),
                MenuItem::new(MENU_COLAR, tr!("Colar"), "Ctrl+V"),
                MenuItem::Separator,
                MenuItem::new(MENU_TUDO, tr!("Selecionar Tudo"), "Ctrl+A"),
            ];
            let at = self.pos();
            self.context_menu(at, &itens);
        }
        // O que foi escolhido no menu do campo (chega como as ações dos menus do app).
        let escolha_do_menu = if self.mem.campo_menu == Some(id) { self.input.menu_actions.iter().find_map(|a| [MENU_RECORTAR, MENU_COPIAR, MENU_COLAR, MENU_TUDO].into_iter().find(|m| a == m)) } else { None };
        if escolha_do_menu.is_some() {
            self.mem.campo_menu = None;
            self.mem.focus = Some(id);
        }
        let focused = self.mem.focus == Some(id) && !self.blocked();
        let antes = buf.text().to_string();
        let mut enter = false;
        if focused {
            if let Some((pid, text)) = self.mem.paste_in.take() {
                if pid == id {
                    buf.insert(&text.replace(['\n', '\r'], " "));
                    buf.reveal = true;
                } else {
                    self.mem.paste_in = Some((pid, text));
                }
            }
            match escolha_do_menu {
                Some(MENU_RECORTAR | MENU_COPIAR) if buf.has_selection() => {
                    self.mem.clip_out = Some(buf.selected_text().to_string());
                    if escolha_do_menu == Some(MENU_RECORTAR) {
                        buf.delete();
                        buf.reveal = true;
                    }
                }
                Some(MENU_COLAR) => self.mem.paste_req = Some(id),
                Some(MENU_TUDO) => buf.select_all(),
                _ => {}
            }
            for ch in self.typed().chars().filter(|c| !c.is_control()) {
                buf.insert(&ch.to_string());
                buf.reveal = true;
            }
            let shift = self.input.mods.shift;
            let word = self.input.mods.ctrl || self.input.mods.alt;
            for k in &self.input.keys {
                match k.combo.as_str() {
                    "Ctrl+A" => {
                        buf.select_all();
                        continue;
                    }
                    "Ctrl+C" | "Ctrl+X" => {
                        if buf.has_selection() {
                            self.mem.clip_out = Some(buf.selected_text().to_string());
                            if k.combo == "Ctrl+X" {
                                buf.delete();
                            }
                        }
                        continue;
                    }
                    "Ctrl+V" => {
                        self.mem.paste_req = Some(id);
                        continue;
                    }
                    "Ctrl+Z" => {
                        buf.undo();
                        continue;
                    }
                    "Ctrl+Shift+Z" | "Ctrl+Y" => {
                        buf.redo();
                        continue;
                    }
                    _ => {}
                }
                match k.key {
                    // Ctrl (or Alt) with Backspace or Delete: the whole word before or after.
                    Key::Backspace => {
                        if word && !buf.has_selection() {
                            buf.left(true, true);
                        }
                        buf.backspace()
                    }
                    Key::Delete => {
                        if word && !buf.has_selection() {
                            buf.right(true, true);
                        }
                        buf.delete()
                    }
                    Key::Left => buf.left(shift, word),
                    Key::Right => buf.right(shift, word),
                    Key::Home => buf.home(shift, true),
                    Key::End => buf.end(shift, true),
                    Key::Enter => {
                        enter = true;
                        self.mem.focus = None;
                    }
                    Key::Escape => self.mem.focus = None,
                    // Tab / Shift+Tab: para o próximo campo (ou o anterior), no fim do quadro.
                    Key::Tab => {
                        self.mem.tab_req = Some(if shift { -1 } else { 1 });
                        continue;
                    }
                    _ => continue,
                }
                buf.reveal = true;
            }
        }
        let changed = buf.text() != antes;
        // O cursor à vista (o texto rola para os lados).
        let vis = (r.w - 2.0 * PAD).max(1.0);
        let total = width(buf.text());
        if buf.reveal {
            buf.reveal = false;
            let cx = width(&buf.text()[..buf.cursor]);
            if cx < buf.scroll_x {
                buf.scroll_x = (cx - 24.0).max(0.0);
            } else if cx > buf.scroll_x + vis {
                buf.scroll_x = cx - vis + 24.0;
            }
        }
        buf.scroll_x = buf.scroll_x.clamp(0.0, (total - vis + 2.0).max(0.0));
        (changed, enter, focused)
    }

    /// O texto de um campo de uma linha, numa superfície de rascunho: corta o que passa do
    /// campo e mostra a seleção e o cursor.
    fn texto_da_linha(&mut self, id: Id, r: Rect, buf: &TextBuffer, focused: bool, px: f32) {
        const PAD: f32 = 6.0;
        let fonts = self.fonts;
        let width = |s: &str| fonts.measure(s, px, false);
        let tr = Rect::new(r.x + 2.0, r.y + 1.0, r.w - 4.0, r.h - 2.0);
        let _ = id;
        // Drawn straight on the window, cut to the field: letters and rectangles the GPU
        // takes as they are (no surface painted on the CPU and copied).
        let old = self.clip_to(tr);
        let x0 = tr.x + PAD - 2.0 - buf.scroll_x;
        let base = tr.y + tr.h / 2.0 + px * 0.36;
        let (sa, sb) = buf.selection();
        if focused && sa != sb {
            let xa = width(&buf.text()[..sa]);
            let xb = width(&buf.text()[..sb]);
            self.c.fill_rect(x0 + xa, tr.y + (tr.h - px * 1.35) / 2.0, xb - xa, px * 1.35, &solid(with_alpha(self.theme.highlight, 0.45)));
        }
        let color = self.mem.field_ink.unwrap_or_else(ink);
        fonts.draw(self.c, buf.text(), x0, base, px, false, color);
        if focused && sa == sb {
            let cx = (x0 + width(&buf.text()[..buf.cursor])).round();
            self.c.fill_rect(cx, tr.y + (tr.h - px * 1.3) / 2.0, 1.0, px * 1.3, &solid(color));
        }
        self.c.set_clip(old);
    }

    /// Narrows the clip of the window to `r` (inside the clip there is); gives back the
    /// clip there was, to put back with `set_clip`.
    fn clip_to(&mut self, r: Rect) -> Option<[i32; 4]> {
        let s = self.c.scale;
        let old = self.c.clip();
        let mut clip = [(r.x * s).round() as i32, (r.y * s).round() as i32, ((r.x + r.w) * s).round() as i32, ((r.y + r.h) * s).round() as i32];
        if let Some(o) = old {
            clip = [clip[0].max(o[0]), clip[1].max(o[1]), clip[2].min(o[2]).max(clip[0].max(o[0])), clip[3].min(o[3]).max(clip[1].max(o[1]))];
        }
        self.c.set_clip(Some(clip));
        old
    }

    /// Um campo de uma linha sobre um texto do app (`String`): o buffer de edição (cursor,
    /// seleção, desfazer, rolagem) fica guardado aqui pelo id e acompanha o texto quando o
    /// app o troca. `moldura` desenha o campo (depois da edição, antes do texto). Devolve
    /// (mudou, Enter).
    fn campo_de_texto(&mut self, id: Id, r: Rect, value: &mut String, autofocus: bool, px: f32, moldura: impl FnOnce(&mut Self, bool)) -> (bool, bool) {
        let mut buf = match self.mem.linhas.remove(&id) {
            Some(b) if b.text() == value.as_str() => b,
            _ => {
                // Novo, ou o app trocou o texto: o cursor vai para o fim.
                let mut b = TextBuffer::new(value.replace(['\n', '\r'], " "));
                let fim = b.len();
                b.set_cursor(fim, false);
                b
            }
        };
        let (changed, enter, focused) = self.editar_linha(id, r, &mut buf, autofocus.then_some(false), false, px);
        if changed {
            *value = buf.text().to_string();
        }
        if let Some((a, b)) = self.mem.field_select.take().filter(|_| autofocus) {
            let n = buf.len();
            let (a, b) = (a.min(n), b.min(n));
            if buf.text().is_char_boundary(a) && buf.text().is_char_boundary(b) {
                buf.anchor = a;
                buf.cursor = b;
            }
        }
        moldura(self, focused);
        self.texto_da_linha(id, r, &buf, focused, px);
        self.mem.linhas.insert(id, buf);
        self.mem.linhas_usadas.push(id);
        (changed, enter)
    }

    /// Como `text_field_in`, mas ao ganhar o cursor (`autofocus`) já vem com `sel`
    /// selecionado (de verdade: copiar, recortar e digitar agem sobre ele), como o nome
    /// sem a extensão ao renomear um arquivo.
    pub fn text_field_in_selected(&mut self, r: Rect, value: &mut String, autofocus: bool, sel: std::ops::Range<usize>) -> (bool, bool) {
        if autofocus {
            self.mem.field_select = Some((sel.start, sel.end));
        }
        let res = self.text_field_in(r, value, autofocus);
        self.mem.field_select = None;
        res
    }

    /// Campo de texto num retângulo livre (ex.: renomear no lugar). `autofocus` põe
    /// o cursor nele (no fim). Devolve (mudou, Enter).
    pub fn text_field_in(&mut self, r: Rect, value: &mut String, autofocus: bool) -> (bool, bool) {
        let id = self.next_id();
        let px = (r.h * 0.62).min(TEXT);
        self.campo_de_texto(id, r, value, autofocus, px, |ui, focused| {
            if ui.theme.modern {
                ui.field_well(r, focused);
            } else {
                ui.c.fill(rrect(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 3.0), &solid(with_alpha(ui.theme.accent, if focused { 0.5 } else { 0.25 })));
                ui.c.fill_rect(r.x, r.y, r.w, r.h, &solid(Color::WHITE));
            }
        })
    }

    /// Takes the cursor out of the field that has it, so the next field drawn that takes
    /// the cursor when nobody has it (a text area just opened) gets it.
    pub fn drop_focus(&mut self) {
        self.mem.focus = None;
    }

    /// Algum campo de texto está com o cursor?
    pub fn has_focus(&self) -> bool {
        self.mem.focus.is_some()
    }

    /// Who has the keyboard, as an opaque token: compare it before and after drawing a field
    /// to know whether that field had it (an Escape in it lets the keyboard go).
    pub fn focus_token(&self) -> Option<u64> {
        self.mem.focus
    }

    /// O teclado está num widget do sistema dentro da janela (backend GTK), não no kit.
    pub fn native_focus(&self) -> bool {
        self.input.native_focus
    }

    /// Wayland backend: the connection of the kit and the surface of this window, for the
    /// app to put things of its own in it (e.g. a `wl_subsurface` with DMA-BUF buffers over an
    /// area). `None` on the GTK backend.
    pub fn wayland(&self) -> Option<crate::platform::WaylandWindow> {
        self.mem.wayland.clone()
    }

    /// Wayland backend: the screen the window is on (the last one it entered), with the Hz
    /// and the size the compositor announces. `None` before the window enters a screen and on
    /// the GTK backend.
    pub fn screen(&self) -> Option<ScreenInfo> {
        self.mem.screen.clone()
    }

    /// Backend GTK: o lugar dos widgets do sistema desta janela (embaixo do desenho do
    /// kit; aparecem onde o app apaga o desenho com `Canvas::clear_rect`).
    #[cfg(feature = "gtk")]
    pub fn native_host(&self) -> Option<crate::gtk_platform::NativeHost> {
        self.mem.native_host.clone()
    }

    /// Campo de texto de uma linha (formulários): cursor no lugar do clique, seleção com o
    /// mouse e com Shift, Ctrl+A/C/X/V/Z, o menu do botão direito, e o texto longo rola
    /// dentro do campo. Devolve verdadeiro quando o texto muda.
    pub fn text_field(&mut self, value: &mut String, width: f32) -> bool {
        let id = self.next_id();
        let r = self.alloc(width, CONTROL_H);
        let (changed, _) = self.campo_de_texto(id, r, value, false, TEXT, |ui, focused| {
            // Moldura afundada + anel azul quando em foco (no moderno: liso e arredondado,
            // com o anel em volta).
            if ui.theme.modern {
                ui.field_well(r, focused);
            } else {
                if focused {
                    ui.c.fill(rrect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, 5.0), &solid(with_alpha(ui.theme.accent, 0.45)));
                }
                ui.c.fill_rect(r.x, r.y, r.w, r.h, &solid(rgba(130, 130, 135, 255)));
                ui.c.fill_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, &solid(Color::WHITE));
                ui.c.fill_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, 3.0, &vgrad(r.y + 1.0, r.y + 4.0, &[(0.0, rgba(0, 0, 0, 40)), (1.0, rgba(0, 0, 0, 0))]));
            }
        });
        changed
    }

    /// Campo de senha: bolinhas no lugar das letras (nada de copiar o texto).
    /// `autofocus` põe o cursor nele. Devolve verdadeiro quando o Enter é pressionado.
    pub fn password_field_in(&mut self, r: Rect, value: &mut String, autofocus: bool) -> bool {
        let id = self.next_id();
        if autofocus {
            self.mem.focus = Some(id);
        }
        let (_, enter) = self.edit_line(id, r, value);
        let focused = self.mem.focus == Some(id);
        if self.theme.modern {
            self.field_well(r, focused);
        } else {
            if focused {
                self.c.fill(rrect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, 5.0), &solid(with_alpha(self.theme.accent, 0.45)));
            }
            self.c.fill_rect(r.x, r.y, r.w, r.h, &solid(rgba(130, 130, 135, 255)));
            self.c.fill_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, &solid(Color::WHITE));
            self.c.fill_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, 3.0, &vgrad(r.y + 1.0, r.y + 4.0, &[(0.0, rgba(0, 0, 0, 40)), (1.0, rgba(0, 0, 0, 0))]));
        }
        let n = value.chars().count();
        let cur = (*self.mem.cursor.get(&id).unwrap_or(&n)).min(n);
        let step = 8.0;
        let max = ((r.w - 16.0) / step) as usize;
        let first = n.saturating_sub(max);
        let cy = r.y + r.h / 2.0;
        // As bolinhas e o cursor já vêm na cor certa para o tema: sem isso, no modo
        // escuro o claro de `ink()` virava grafite e as bolinhas sumiam no campo.
        let remap = std::mem::replace(&mut self.c.dark_remap, false);
        for i in first..n {
            self.c.fill(circle(r.x + 9.0 + (i - first) as f32 * step, cy, 3.0), &solid(ink()));
        }
        if focused {
            let cx = r.x + 5.5 + (cur.saturating_sub(first)) as f32 * step;
            self.c.fill_rect(cx, r.y + 4.0, 1.0, r.h - 8.0, &solid(ink()));
        }
        self.c.dark_remap = remap;
        enter
    }

    /// The pill of a glass field (login and lock screens of the Modern look): see-through
    /// white over the wallpaper, a brighter rim when it has the cursor.
    fn glass_pill(&mut self, r: Rect, focused: bool) {
        let rad = r.h / 2.0;
        self.c.fill(rrect(r.x, r.y, r.w, r.h, rad), &solid(rgba(255, 255, 255, if focused { 72 } else { 64 })));
        self.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, rad - 0.5), &solid(rgba(255, 255, 255, if focused { 110 } else { 70 })), 1.0);
    }

    /// A text field as a glass pill with white text (the login screen of the Modern look,
    /// as the lock screen). `placeholder` shows in the middle while it is empty. Returns
    /// (changed, Enter).
    pub fn glass_text_field_in(&mut self, r: Rect, value: &mut String, placeholder: &str, autofocus: bool) -> (bool, bool) {
        let id = self.next_id();
        let px = (r.h * 0.5).min(14.0);
        // The text starts after the round end of the pill.
        let inner = Rect::new(r.x + r.h / 2.0 - 4.0, r.y, r.w - r.h + 8.0, r.h);
        let empty = value.is_empty();
        self.glass_pill(r, false);
        self.mem.field_ink = Some(Color::WHITE);
        let remap = std::mem::replace(&mut self.c.dark_remap, false);
        let res = self.campo_de_texto(id, inner, value, autofocus, px, |ui, focused| {
            if focused {
                ui.glass_pill(r, true);
            }
        });
        if empty && value.is_empty() {
            let tw = self.fonts.measure(placeholder, px, false);
            self.fonts.draw(self.c, placeholder, r.x + (r.w - tw) / 2.0, r.y + r.h / 2.0 + px * 0.36, px, false, rgba(255, 255, 255, 150));
        }
        self.c.dark_remap = remap;
        self.mem.field_ink = None;
        res
    }

    /// A password field as a glass pill: white dots in the middle, as on the lock screen
    /// of the Modern look. Returns true on Enter.
    pub fn glass_password_field_in(&mut self, r: Rect, value: &mut String, placeholder: &str, autofocus: bool) -> bool {
        let id = self.next_id();
        if autofocus {
            self.mem.focus = Some(id);
        }
        let (_, enter) = self.edit_line(id, r, value);
        let focused = self.mem.focus == Some(id);
        self.glass_pill(r, focused);
        let remap = std::mem::replace(&mut self.c.dark_remap, false);
        let cx = r.x + r.w / 2.0;
        let caret = |ui: &mut Self, x: f32| ui.c.fill_rect(x.round(), r.y + 8.0, 1.0, r.h - 16.0, &solid(rgba(255, 255, 255, 230)));
        let n = value.chars().count();
        if n == 0 {
            let px = 13.0;
            let tw = self.fonts.measure(placeholder, px, false);
            self.fonts.draw(self.c, placeholder, cx - tw / 2.0, r.y + r.h / 2.0 + px * 0.36, px, false, rgba(255, 255, 255, 150));
            if focused {
                caret(self, cx - tw / 2.0 - 4.0);
            }
        } else {
            let step = 9.0;
            let shown = n.min(((r.w - r.h) / step) as usize).max(1);
            let mut dx = cx - shown as f32 * step / 2.0;
            for _ in 0..shown {
                self.c.fill(circle(dx + 4.0, r.y + r.h / 2.0, 3.4), &solid(rgba(255, 255, 255, 240)));
                dx += step;
            }
            if focused {
                caret(self, dx + 2.0);
            }
        }
        self.c.dark_remap = remap;
        enter
    }

    // -----------------------------------------------------------------------
    // Busca, segmentado e itens de barra de ferramentas
    // -----------------------------------------------------------------------

    /// Campo de busca em cápsula com lupa (como no 10.3/10.4). Mostra `placeholder`
    /// em cinza quando vazio; o "x" à direita e o Esc limpam. Devolve verdadeiro
    /// quando o Enter é pressionado.
    pub fn search_field(&mut self, value: &mut String, placeholder: &str, width: f32) -> bool {
        let r = self.alloc(width, SEARCH_H);
        self.search_field_in(r, value, placeholder)
    }

    /// Campo de busca num retângulo livre (altura recomendada: `SEARCH_H`).
    pub fn search_field_in(&mut self, r: Rect, value: &mut String, placeholder: &str) -> bool {
        self.search_field_focus(r, value, placeholder, false)
    }

    /// Campo de busca; `autofocus` põe o cursor nele (ex.: ao abrir o app).
    pub fn search_field_focus(&mut self, r: Rect, value: &mut String, placeholder: &str, autofocus: bool) -> bool {
        let id = self.next_id();
        let clear_id = self.next_id();
        let clear = Rect::new(r.x + r.w - 19.0, r.y + (r.h - 14.0) / 2.0, 14.0, 14.0);
        // O "x" vem antes do campo, para o clique nele não mover o cursor.
        let mut cleared = false;
        if !value.is_empty() {
            let (_, _, clicked) = self.interact(clear_id, clear);
            if clicked || (self.hovered(clear) && self.input.pressed) {
                cleared = true;
            }
        }
        // The editing of the other fields (selection with the mouse and Shift, Ctrl+A/C/X/V/Z,
        // Ctrl+Backspace for a word, the right click menu), kept here by the id.
        let mut buf = match self.mem.linhas.remove(&id) {
            Some(b) if b.text() == value.as_str() => b,
            _ => {
                let mut b = TextBuffer::new(value.replace(['\n', '\r'], " "));
                let fim = b.len();
                b.set_cursor(fim, false);
                b
            }
        };
        let px = 12.0;
        // The text starts after the magnifier and ends before the "x".
        let tr = Rect::new(r.x + 16.0, r.y, r.w - 16.0 - if value.is_empty() { 4.0 } else { 22.0 }, r.h);
        let had_focus = self.mem.focus == Some(id);
        let escape = had_focus && self.input.keys.iter().any(|k| k.key == Key::Escape);
        let (enter, mut focused) = if cleared {
            (false, had_focus)
        } else {
            let (changed, enter, focused) = self.editar_linha(id, tr, &mut buf, autofocus.then_some(false), false, px);
            if changed {
                *value = buf.text().to_string();
            }
            (enter, focused)
        };
        if cleared || escape {
            value.clear();
            buf = TextBuffer::new(String::new());
            self.mem.focus = Some(id);
            focused = true;
        }

        let rad = r.h / 2.0;
        if focused {
            self.c.fill(rrect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, rad + 3.0), &solid(with_alpha(self.theme.accent, 0.45)));
        }
        self.c.fill(rrect(r.x, r.y, r.w, r.h, rad), &solid(rgba(118, 118, 124, 255)));
        let inner = || rrect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, rad - 1.0);
        self.c.fill(inner(), &solid(Color::WHITE));
        self.c.fill_clipped(rrect(r.x, r.y, r.w, 4.0, 0.0), &vgrad(r.y + 1.0, r.y + 4.0, &[(0.0, rgba(0, 0, 0, 55)), (1.0, rgba(0, 0, 0, 0))]), inner());
        icons::magnifier(self.c, r.x + 12.0, r.y + r.h / 2.0, 12.0, rgba(70, 70, 74, 255));

        if value.is_empty() && !focused {
            let avail = r.w - 30.0;
            let base = r.y + r.h / 2.0 + 4.5;
            let t = self.fonts.ellipsize(placeholder, px, false, avail);
            self.fonts.draw(self.c, &t, r.x + 22.0, base, px, false, rgba(150, 150, 154, 255));
        } else {
            self.texto_da_linha(id, tr, &buf, focused, px);
        }
        if !value.is_empty() {
            // Botão de limpar: bolinha cinza com "x" branco.
            let (cx, cy) = (clear.x + 7.0, clear.y + 7.0);
            self.c.fill(circle(cx, cy, 6.5), &solid(rgba(150, 150, 156, 255)));
            let mut pb = glove_paint::tiny_skia::PathBuilder::new();
            pb.move_to(cx - 2.5, cy - 2.5);
            pb.line_to(cx + 2.5, cy + 2.5);
            pb.move_to(cx + 2.5, cy - 2.5);
            pb.line_to(cx - 2.5, cy + 2.5);
            self.c.stroke(pb.finish(), &solid(Color::WHITE), 1.4);
        }
        self.mem.linhas.insert(id, buf);
        self.mem.linhas_usadas.push(id);
        enter
    }

    /// Controle segmentado com glifos (10.3/10.4): cápsula clara com divisórias e o
    /// segmento escolhido em azul claro. `selected` = None para botões momentâneos
    /// (ex.: Voltar/Avançar); `enabled` vazio = todos ativos. Devolve o segmento clicado.
    pub fn segmented(&mut self, glyphs: &[Glyph], selected: Option<usize>, enabled: &[bool]) -> Option<usize> {
        let r = self.alloc(glyphs.len() as f32 * SEGMENT_W, SEGMENT_H);
        self.segmented_in(r, glyphs, selected, enabled)
    }

    /// Segmentado num retângulo livre (as partes dividem a largura igualmente).
    pub fn segmented_in(&mut self, r: Rect, glyphs: &[Glyph], selected: Option<usize>, enabled: &[bool]) -> Option<usize> {
        let n = glyphs.len().max(1);
        let widths = vec![r.w / n as f32; n];
        let labels: Vec<SegLabel> = glyphs.iter().map(|g| SegLabel::Glyph(*g)).collect();
        self.segments(r, &labels, &widths, selected, enabled)
    }

    /// A text button in the same look as the toolbar segments, at `r` (one segment per
    /// label, as wide as its text). `r.w` is ignored: the width comes from the labels.
    pub fn segmented_text_in(&mut self, r: Rect, labels: &[&str], enabled: &[bool]) -> Option<usize> {
        let widths: Vec<f32> = labels.iter().map(|l| (self.fonts.measure(l, 12.0, false) + 24.0).round()).collect();
        let total: f32 = widths.iter().sum();
        let segs: Vec<SegLabel> = labels.iter().map(|l| SegLabel::Text(l)).collect();
        self.segments(Rect::new(r.x, r.y, total, r.h), &segs, &widths, None, enabled)
    }

    /// Segmented with texts in `r` (its width is the one of the labels), one of them chosen,
    /// some maybe off: the segment clicked.
    pub fn segmented_text_at(&mut self, r: Rect, labels: &[&str], selected: Option<usize>, enabled: &[bool]) -> Option<usize> {
        let widths: Vec<f32> = labels.iter().map(|l| (self.fonts.measure(l, 12.0, false) + 24.0).round()).collect();
        let total: f32 = widths.iter().sum();
        let segs: Vec<SegLabel> = labels.iter().map(|l| SegLabel::Text(l)).collect();
        self.segments(Rect::new(r.x, r.y, total, r.h), &segs, &widths, selected, enabled)
    }

    /// How wide `segmented_text_in` comes out for these labels.
    pub fn segmented_text_width(&self, labels: &[&str]) -> f32 {
        labels.iter().map(|l| (self.fonts.measure(l, 12.0, false) + 24.0).round()).sum()
    }

    /// Segmentado com textos (abas do 10.3/10.4), centrado na largura disponível.
    pub fn segmented_text(&mut self, labels: &[&str], selected: Option<usize>) -> Option<usize> {
        let avail = self.available_width();
        let (x0, y0) = self.cursor();
        self.alloc(avail, SEGMENT_H);
        let widths: Vec<f32> = labels.iter().map(|l| (self.fonts.measure(l, 12.0, false) + 24.0).round()).collect();
        let total: f32 = widths.iter().sum();
        let r = Rect::new((x0 + (avail - total) / 2.0).round(), y0, total, SEGMENT_H);
        let segs: Vec<SegLabel> = labels.iter().map(|l| SegLabel::Text(l)).collect();
        self.segments(r, &segs, &widths, selected, &[])
    }

    fn segments(&mut self, r: Rect, labels: &[SegLabel], widths: &[f32], selected: Option<usize>, enabled: &[bool]) -> Option<usize> {
        let rad = if self.theme.modern { 6.0 } else { 4.0 };
        let modern = self.theme.modern;
        let outline = if modern { self.theme.control_border } else { rgba(132, 132, 138, 255) };
        self.c.fill(rrect(r.x, r.y, r.w, r.h, rad), &solid(outline));
        let inner = || rrect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, rad - 1.0);
        let mut out = None;
        let a = self.theme.accent;
        let mut x = r.x;
        for (i, label) in labels.iter().enumerate() {
            let id = self.next_id();
            let seg = Rect::new(x.round(), r.y, (x + widths[i]).round() - x.round(), r.h);
            x += widths[i];
            let on = enabled.get(i).copied().unwrap_or(true);
            let (_, down, clicked) = if on { self.interact(id, seg) } else { (false, false, false) };
            if clicked {
                out = Some(i);
            }
            let sel = selected == Some(i);
            let stops: [(f32, Color); 4] = if sel {
                [(0.0, lighten(a, 0.72)), (0.48, lighten(a, 0.52)), (0.52, lighten(a, 0.4)), (1.0, lighten(a, 0.64))]
            } else {
                [(0.0, rgba(253, 253, 253, 255)), (0.48, rgba(242, 242, 242, 255)), (0.52, rgba(232, 232, 232, 255)), (1.0, rgba(246, 246, 246, 255))]
            };
            let stops = stops.map(|(t, c)| (t, if down { darken(c, 0.15) } else { c }));
            if modern {
                // Moderno: liso; o escolhido em cinza mais forte.
                let bg = match (self.theme.dark, sel || down) {
                    (true, true) => rgba(118, 118, 124, 255),
                    (true, false) => rgba(78, 78, 82, 255),
                    (false, true) => rgba(212, 212, 216, 255),
                    (false, false) => rgba(255, 255, 255, 255),
                };
                self.c.fill_clipped(rrect(seg.x, r.y, seg.w, r.h, 0.0), &solid(bg), inner());
            } else {
                self.c.fill_clipped(rrect(seg.x, r.y, seg.w, r.h, 0.0), &vgrad(r.y, r.y + r.h, &stops), inner());
            }
            if i > 0 {
                self.c.vline(seg.x, r.y + 1.0, r.h - 2.0, if modern { self.theme.control_border } else { rgba(150, 150, 156, 255) });
            }
            let color = if !on {
                if self.theme.dark { rgba(110, 110, 116, 255) } else { rgba(165, 165, 170, 255) }
            } else if modern {
                self.theme.text
            } else {
                rgba(30, 30, 34, 255)
            };
            match label {
                SegLabel::Glyph(g) => icons::glyph(self.c, *g, (seg.x + seg.w / 2.0).round(), (r.y + r.h / 2.0).round(), 12.0, color),
                SegLabel::Text(t) => {
                    let tw = self.fonts.measure(t, 12.0, false);
                    self.fonts.draw(self.c, t, seg.x + (seg.w - tw) / 2.0, r.y + 15.5, 12.0, false, color);
                }
            }
        }
        out
    }

    // -----------------------------------------------------------------------
    // Formulário e caixa com abas
    // -----------------------------------------------------------------------

    /// Linha de formulário da era: rótulo alinhado à direita numa coluna de `label_w`
    /// (termina em ":" se tiver texto) e os controles à esquerda numa coluna comum.
    pub fn form_row(&mut self, label: &str, label_w: f32, f: impl FnOnce(&mut Self)) {
        self.horizontal(|ui| {
            let t = if label.is_empty() || label.ends_with(':') { label.to_string() } else { format!("{label}:") };
            ui.label_right(&t, label_w);
            ui.column(ui.available_width(), f);
        });
    }

    /// Nota pequena embaixo de um controle de formulário, alinhada com a coluna dos controles.
    pub fn form_note(&mut self, label_w: f32, text: &str) {
        let sp = self.stack.last().map(|l| l.spacing).unwrap_or(8.0);
        self.indent(label_w + sp, |ui| ui.small(text));
    }

    /// The embossed box of the panels (the one under the tabs of [`Ui::tab_box`], without
    /// tabs) at `r`: the frame of a group of controls the app places itself, as the steps of
    /// a window of steps. Draw it before the content.
    pub fn group_box(&mut self, r: Rect) {
        self.c.fill(rrect(r.x, r.y, r.w, r.h, 6.0), &solid(rgba(0, 0, 0, 12)));
        self.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 6.0), &solid(rgba(0, 0, 0, 55)), 1.0);
        self.c.fill_clipped(rrect(r.x, r.y, r.w, 5.0, 0.0), &vgrad(r.y + 1.0, r.y + 5.0, &[(0.0, rgba(0, 0, 0, 22)), (1.0, rgba(0, 0, 0, 0))]), rrect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, 5.0));
    }

    /// Caixa em relevo com abas (segmentado de texto) centradas na borda de cima.
    /// Devolve verdadeiro quando a aba muda.
    ///
    /// `height` is the least: the box grows when the content needs more room, and it
    /// keeps the height of its tallest tab seen, so changing tabs moves nothing (the
    /// window around it does not shrink and grow back on each click). What is kept is how
    /// much each tab passed `height`, so content that grows with `height` (a list taking
    /// the room a bigger window gives) keeps no room once the window is smaller again.
    pub fn tab_box(&mut self, value: &mut usize, labels: &[&str], height: f32, f: impl FnOnce(&mut Self)) -> bool {
        self.tab_box_grow(value, labels, height, 0.0, f).0
    }

    /// The same, in a window that was made taller than the pane: `height` is the box's own
    /// height and `grow` the room to spare it may take. A content taller than `height` is
    /// measured against `height` (not against the room taken, which changes with the
    /// window: measured so, the box and the window corrected each other without end, the
    /// Keyboard pane shook). Returns also how much of `grow` the box took beyond what its
    /// content needs (what the window may give back).
    pub fn tab_box_grow(&mut self, value: &mut usize, labels: &[&str], height: f32, grow: f32, f: impl FnOnce(&mut Self)) -> (bool, f32) {
        let id = self.next_id();
        let set = {
            use std::hash::{Hash, Hasher};
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            labels.hash(&mut hs);
            hs.finish()
        };
        let shown = *value;
        let fit = |h: f32| SEGMENT_H + 28.0 + h;
        let more = self.mem.tab_content.iter().filter(|((i, l, _), _)| *i == id && *l == set).fold(0.0_f32, |m, (_, &e)| m.max(e));
        let asked = height;
        let height = asked + more.max(grow.max(0.0));
        let taken = (height - asked - more).max(0.0);
        let w = self.available_width();
        let (x0, y0) = self.cursor();
        let r = self.alloc(w, height);
        let b = Rect::new(r.x, r.y + SEGMENT_H / 2.0, r.w, r.h - SEGMENT_H / 2.0);
        self.group_box(b);
        let mut changed = false;
        self.area(Rect::new(x0, y0, w, SEGMENT_H), |ui| {
            if let Some(i) = ui.segmented_text(labels, Some(*value)) {
                if i != *value {
                    *value = i;
                    changed = true;
                }
            }
        });
        let (_, used) = self.area_size(Rect::new(b.x + 18.0, b.y + SEGMENT_H / 2.0 + 14.0, b.w - 36.0, b.h - SEGMENT_H / 2.0 - 24.0), f);
        let excess = fit(used) - asked;
        if self.mem.tab_content.insert((id, set, shown), excess).is_none_or(|e| (e - excess).abs() > 0.5) && fit(used) > height + 0.5 {
            // It did not fit: the frame again, with the box tall enough, before it is shown
            // (a frame later, the window was seen too short and then grew: it shook as it
            // opened, the Keyboard pane in Preferences).
            self.redraw = true;
        }
        (changed, taken)
    }

    /// Item de barra de ferramentas: ícone com o nome embaixo (Arquivos, Preferências).
    /// Realce ao passar o mouse e ao apertar; `selected` deixa marcado.
    pub fn toolbar_item_in(&mut self, r: Rect, icon: Icon, label: &str, selected: bool) -> bool {
        let id = self.next_id();
        let (hover, down, clicked) = self.interact(id, r);
        if selected || down {
            self.c.fill(rrect(r.x, r.y, r.w, r.h, 6.0), &solid(rgba(0, 0, 0, if down { 45 } else { 30 })));
        } else if hover {
            self.c.fill(rrect(r.x, r.y, r.w, r.h, 6.0), &solid(rgba(255, 255, 255, 60)));
        }
        let size = (r.h - 22.0).clamp(16.0, 34.0);
        icons::draw(self.c, self.fonts, icon, r.x + (r.w - size) / 2.0, r.y + 3.0, size, label.chars().next());
        let t = self.fonts.ellipsize(label, 11.0, false, r.w - 4.0);
        let tw = self.fonts.measure(&t, 11.0, false);
        self.fonts.draw(self.c, &t, r.x + (r.w - tw) / 2.0, r.y + r.h - 6.0, 11.0, false, ink());
        clicked
    }

    // -----------------------------------------------------------------------
    // Captura de atalho
    // -----------------------------------------------------------------------

    /// Campo que grava a próxima combinação de teclas.
    pub fn shortcut_field(&mut self, value: &mut String, width: f32) -> bool {
        let id = self.next_id();
        let r = self.alloc(width, CONTROL_H);
        let (_, _, clicked) = self.interact(id, r);
        if clicked {
            self.mem.capture = Some(id);
        }
        let capturing = self.mem.capture == Some(id);
        let mut changed = false;
        if capturing {
            if let Some(k) = self.input.keys.iter().find(|k| !k.combo.is_empty()) {
                if k.key == Key::Escape {
                    self.mem.capture = None;
                } else {
                    *value = k.combo.clone();
                    self.mem.capture = None;
                    changed = true;
                }
            }
        }
        let base = if capturing { lighten(self.theme.accent, 0.6) } else { rgba(244, 244, 246, 255) };
        gel_rect(self.c, r.x, r.y, r.w, r.h, 5.0, base);
        let shown = if capturing { tr!("Pressione as teclas…").to_string() } else { pretty_combo(value) };
        let tw = self.fonts.measure(&shown, 12.0, false);
        self.fonts.draw(self.c, &shown, r.x + (r.w - tw) / 2.0, r.y + 15.0, 12.0, false, ink());
        changed
    }

    // -----------------------------------------------------------------------
    // Abas (segmentadas) e caixa de grupo
    // -----------------------------------------------------------------------

    /// Abas soltas (segmentado de texto centrado). Para abas sobre uma caixa, use `tab_box`.
    pub fn tabs(&mut self, value: &mut usize, labels: &[&str]) -> bool {
        match self.segmented_text(labels, Some(*value)) {
            Some(i) if i != *value => {
                *value = i;
                true
            }
            _ => false,
        }
    }

    /// Seção que abre e fecha (10.2–10.4): triângulo e título em negrito; clicar em
    /// qualquer um dos dois alterna. Devolve verdadeiro quando muda. O app desenha o
    /// conteúdo logo depois, se `open`.
    pub fn disclosure(&mut self, open: &mut bool, title: &str) -> bool {
        let id = self.next_id();
        let tw = self.fonts.measure(title, 12.0, true);
        let r = self.alloc(18.0 + tw, 18.0);
        let (hover, down, clicked) = self.interact(id, r);
        let _ = hover;
        if clicked {
            *open = !*open;
            self.redraw = true;
        }
        let color = if down { rgba(30, 30, 34, 255) } else { rgba(90, 90, 96, 255) };
        disclosure_triangle(self.c, r.x + 6.0, r.y + 9.0, *open, color);
        self.fonts.draw(self.c, title, r.x + 16.0, r.y + 13.5, 12.0, true, ink());
        clicked
    }

    /// Caixa clara com borda suave, de altura fixa, para agrupar controles.
    pub fn group(&mut self, height: f32, f: impl FnOnce(&mut Self)) {
        let w = self.available_width();
        let r = self.alloc(w, height);
        self.c.fill(rrect(r.x, r.y, r.w, r.h, 6.0), &solid(rgba(0, 0, 0, 22)));
        self.c.fill(rrect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, 5.0), &solid(rgba(255, 255, 255, 70)));
        self.area(Rect::new(r.x + 16.0, r.y + 14.0, r.w - 32.0, r.h - 28.0), f);
    }

    /// Pede um novo quadro daqui a `d` (sem eventos), para animações.
    /// O quadro pedido assim é refeito por inteiro; se só uma área muda, use
    /// [`Ui::wake_after_in`].
    /// Dica: parado sobre `r` por meio segundo, aparece um balão com `text` (o nome
    /// inteiro de um arquivo cortado na lista, por exemplo). Some ao sair ou clicar.
    pub fn tooltip(&mut self, r: Rect, text: &str) {
        if text.is_empty() || !self.hovered(r) {
            return;
        }
        self.mem.tip_seen = true;
        let r = self.out(r);
        let same = self.mem.tip.as_ref().is_some_and(|(t, rr, _)| t == text && *rr == r);
        if !same || self.input.pressed {
            self.mem.tip = Some((text.to_string(), r, std::time::Instant::now()));
        }
    }

    /// Dica só se o texto não coube em `max_w` (com a fonte `px`): o caso comum.
    pub fn tooltip_if_cut(&mut self, r: Rect, text: &str, px: f32, bold: bool, max_w: f32) {
        if self.fonts.measure(text, px, bold) > max_w {
            self.tooltip(r, text);
        }
    }

    pub fn wake_after(&mut self, d: std::time::Duration) {
        self.mem.wake_after = Some(self.mem.wake_after.map_or(d, |w| w.min(d)));
        self.mem.anim_full = true;
    }

    /// Pede um novo quadro daqui a `d` em que só `r` muda: o kit redesenha e
    /// manda para a tela só essa área (pulso do botão, listras do progresso…).
    pub fn wake_after_in(&mut self, d: std::time::Duration, r: Rect) {
        self.mem.wake_after = Some(self.mem.wake_after.map_or(d, |w| w.min(d)));
        self.mem.anim_rects.push(self.out(r));
    }

    /// O retângulo cai na área que está sendo redesenhada? (Fora dela, o
    /// desenho é descartado; pular o trabalho caro é opcional.)
    pub fn visible(&self, r: Rect) -> bool {
        self.c.visible(r.x, r.y, r.w, r.h)
    }

    // -----------------------------------------------------------------------
    // Alerta
    // -----------------------------------------------------------------------

    /// Alerta da era como folha que desce do topo da janela (o resto escurece e fica
    /// bloqueado: o app deve chamar `set_enabled(false)` antes de desenhar o resto
    /// enquanto o alerta estiver aberto). `buttons` vão da esquerda para a direita: o
    /// último é o padrão (Enter, azul pulsante), "Cancelar" responde ao Esc e, com três
    /// botões, o primeiro fica afastado à esquerda (ex.: "Não salvar").
    /// Devolve o índice do botão escolhido.
    pub fn alert(&mut self, kind: AlertKind, title: &str, text: &str, buttons: &[&str]) -> Option<usize> {
        // No Glove, o alerta é uma janela própria, presa a esta (a resposta volta aqui,
        // num quadro seguinte). Fora dele, a folha dentro da janela, como antes.
        if self.mem.alert_native {
            use std::hash::{Hash, Hasher};
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            (kind as u8, title, text, buttons).hash(&mut hs);
            let key = hs.finish();
            if let Some(p) = self.mem.alert_results.iter().position(|r| r.0 == key) {
                let (_, i) = self.mem.alert_results.remove(p);
                self.mem.alert_open = false;
                return Some(i);
            }
            self.mem.alert_req = Some(AlertReq { key, kind, title: title.into(), text: text.into(), buttons: buttons.iter().map(|b| b.to_string()).collect() });
            self.set_enabled(false);
            return None;
        }
        self.alert_impl(kind, title, text, buttons, true, None)
    }

    /// Alerta que ocupa a janela inteira (janela própria de alerta, como a de
    /// Desligar): sem folha nem fundo escurecido, e a janela toma a altura do texto.
    pub fn alert_window(&mut self, kind: AlertKind, title: &str, text: &str, buttons: &[&str]) -> Option<usize> {
        self.alert_impl(kind, title, text, buttons, false, None)
    }

    /// The same, with a check box under the text ("Sempre confiar neste aplicativo").
    pub fn alert_window_check(&mut self, kind: AlertKind, title: &str, text: &str, check: &str, value: &mut bool, buttons: &[&str]) -> Option<usize> {
        self.alert_impl(kind, title, text, buttons, false, Some((check, value)))
    }

    fn alert_impl(&mut self, kind: AlertKind, title: &str, text: &str, buttons: &[&str], sheet: bool, check: Option<(&str, &mut bool)>) -> Option<usize> {
        // Avisos e erros tocam o alerta do painel Som uma vez ao aparecer.
        if matches!(kind, AlertKind::Caution | AlertKind::Stop) && self.mem.alert_sounded.as_deref() != Some(title) {
            self.mem.alert_sounded = Some(title.to_string());
            glove_config::sons::alert();
        }
        use std::time::Duration;
        self.set_enabled(true);
        let (w, h) = (self.c.w, self.c.h);
        let (sx, sw) = if sheet {
            let sw = (w - 24.0).min(440.0).max(200.0);
            (((w - sw) / 2.0).round(), sw)
        } else {
            (0.0, w)
        };
        const ICON: f32 = 64.0;
        let tx = sx + 20.0 + ICON + 16.0;
        let tw = sx + sw - 20.0 - tx;
        let title_lines = wrap_lines(self.fonts, title, 13.0, true, tw);
        let text_lines = if text.is_empty() { Vec::new() } else { wrap_lines(self.fonts, text, 11.0, false, tw) };
        let text_h = title_lines.len() as f32 * 17.0 + if text_lines.is_empty() { 0.0 } else { 6.0 + text_lines.len() as f32 * 15.0 };
        const CHECK_H: f32 = 26.0;
        let check_h = if check.is_some() { CHECK_H } else { 0.0 };
        let natural = (16.0 + text_h.max(ICON - 4.0) + check_h + 20.0 + CONTROL_H + 16.0).round();
        if !sheet {
            self.set_window_size(w, natural, false);
            self.c.fill_rect(0.0, 0.0, w, h, &solid(self.theme.body_b));
            self.c.pinstripes(0.0, 0.0, w, h, self.theme.body_a, self.theme.body_b);
        }
        let sh = natural.min(h);
        if sheet {
            // Fundo escurecido, sombra e a folha listrada encostada no topo.
            self.c.fill_rect(0.0, 0.0, w, h, &solid(rgba(0, 0, 0, 40)));
            // O desfoque da sombra é caro: só é refeito quando o tamanho muda (o pulso redesenha).
            let key = (sw as u32, sh as u32, self.c.scale.to_bits());
            if self.mem.alert_shadow.as_ref().map(|(k, _)| *k) != Some(key) {
                self.mem.alert_shadow = Canvas::shadow_gpu(-14.0, 0.0, sw + 28.0, sh + 18.0, sw, sh, &ShadowSpec { blur: 14.0, offset_y: 4.0, radius: 6.0, alpha: 0.45 }, self.c.scale).map(|c| (key, c));
            }
            if let Some((_, shadow)) = &self.mem.alert_shadow {
                self.c.draw_canvas(shadow, sx - 14.0, 0.0);
            }
            let shape = || rrect4(sx, 0.0, sw, sh, [0.0, 0.0, 6.0, 6.0]);
            self.c.fill(shape(), &solid(self.theme.body_b));
            self.c.pinstripes(sx, 0.0, sw, sh - 6.0, self.theme.body_a, self.theme.body_b);
            self.c.stroke(shape(), &solid(rgba(0, 0, 0, 80)), 1.0 / self.c.scale);
        }

        // Ícone
        let (ix, iy) = (sx + 20.0, 14.0);
        let app = self.mem.app_icon.unwrap_or(Icon::Window);
        match kind {
            AlertKind::Note => icons::draw(self.c, self.fonts, app, ix, iy, ICON, None),
            AlertKind::Caution => {
                icons::alert_caution(self.c, ix, iy, ICON);
                icons::draw(self.c, self.fonts, app, ix + ICON - 30.0, iy + ICON - 30.0, 32.0, None);
            }
            AlertKind::Stop => icons::alert_stop(self.c, ix, iy, ICON),
        }

        // Textos
        let mut y = 16.0 + 13.0;
        for l in &title_lines {
            self.fonts.draw(self.c, l, tx, y, 13.0, true, ink());
            y += 17.0;
        }
        y += 6.0 - 17.0 + 11.0 + 4.0;
        for l in &text_lines {
            self.fonts.draw(self.c, l, tx, y, 11.0, false, rgba(30, 30, 30, 255));
            y += 15.0;
        }

        // Botões (o padrão pulsa: ~1,6 s por ciclo a 5 quadros/s, só com o alerta aberto)
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        // Só a janela ativa pulsa (como no original); nas outras o botão fica parado
        // e o app não gasta nada.
        let pulse = if self.input.active && !glove_config::reduce_effects() {
            0.5 + 0.5 * ((ms % 1600) as f32 / 1600.0 * std::f32::consts::TAU).sin()
        } else {
            0.5
        };
        let by = sh - 16.0 - CONTROL_H;
        if let Some((label, value)) = check {
            let cy = (16.0 + text_h.max(ICON - 4.0) + 8.0).min(by - CHECK_H);
            self.area(Rect::new(tx, cy, tw, CHECK_H), |ui| {
                ui.checkbox(value, label);
            });
        }
        let widths: Vec<f32> = buttons.iter().map(|b| (self.fonts.measure(b, TEXT, false) + 32.0).max(80.0).ceil()).collect();
        let mut x = sx + sw - 20.0;
        let mut rects = vec![Rect::new(0.0, 0.0, 0.0, 0.0); buttons.len()];
        for i in (0..buttons.len()).rev() {
            if buttons.len() == 3 && i == 0 {
                // À esquerda, alinhado ao texto; sem espaço (botões compridos), encosta
                // mais à esquerda para não ficar por baixo dos outros.
                let x0 = tx.min(x - widths[0]).max(sx + 16.0);
                rects[0] = Rect::new(x0, by, widths[0], CONTROL_H);
                break;
            }
            x -= widths[i];
            rects[i] = Rect::new(x, by, widths[i], CONTROL_H);
            x -= 12.0;
        }
        let mut chosen = None;
        let last = buttons.len().saturating_sub(1);
        if self.input.active && !buttons.is_empty() && !glove_config::reduce_effects() {
            // Só o botão padrão muda a cada quadro do pulso.
            self.wake_after_in(Duration::from_millis(200), rects[last]);
        }
        for (i, b) in buttons.iter().enumerate() {
            let id = self.next_id();
            let r = rects[i];
            let (_, down, clicked) = self.interact(id, r);
            let base = if i == last {
                let a = self.theme.accent;
                if down { darken(a, 0.2) } else { mix(darken(a, 0.08), lighten(a, 0.3), pulse) }
            } else if down {
                darken(rgba(238, 238, 240, 255), 0.2)
            } else {
                rgba(238, 238, 240, 255)
            };
            gel_rect(self.c, r.x, r.y, r.w, r.h, r.h / 2.0, base);
            let bw = self.fonts.measure(b, TEXT, false);
            // Moderno: o botão principal (azul) tem o texto branco, no claro e no escuro.
            let col = if i == last && self.theme.modern { Color::WHITE } else { ink() };
            self.fonts.draw(self.c, b, r.x + (r.w - bw) / 2.0, r.y + 15.5, TEXT, false, col);
            if clicked {
                chosen = Some(i);
            }
        }
        let keys = &self.input.keys;
        if keys.iter().any(|k| k.key == Key::Enter) && !buttons.is_empty() {
            chosen = Some(last);
        }
        if keys.iter().any(|k| k.key == Key::Escape) {
            if let Some(i) = buttons.iter().position(|b| b.eq_ignore_ascii_case("Cancelar") || b.eq_ignore_ascii_case(tr!("Cancelar"))) {
                chosen = Some(i);
            } else if buttons.len() == 1 {
                chosen = Some(0);
            }
        }
        // Nada embaixo responde enquanto o alerta está aberto.
        self.set_enabled(false);
        chosen
    }

    // -----------------------------------------------------------------------
    // Progresso e espera
    // -----------------------------------------------------------------------

    /// Barra de progresso (12 pt de altura). `value` de 0 a 1; `None` = indeterminada,
    /// com listras que andam (só pede novos quadros enquanto aparece).
    /// A panel in red, with the warning sign, for what can do harm: the title and, below, what
    /// `f` draws.
    pub fn danger_panel(&mut self, r: Rect, title: &str, f: impl FnOnce(&mut Self)) {
        let red = rgba(208, 32, 30, 255);
        let back = mix(self.theme.body_a, red, 0.13);
        let text = self.theme.text;
        glove_paint::draw::true_colors(self.c, |c| {
            c.fill(rrect(r.x, r.y, r.w, r.h, 8.0), &solid(back));
            c.stroke(rrect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, 7.0), &solid(red), 2.0);
            let (x, y) = (r.x + 16.0, r.y + 13.0);
            let mut p = glove_paint::tiny_skia::PathBuilder::new();
            p.move_to(x + 13.0, y);
            p.line_to(x + 26.0, y + 23.0);
            p.line_to(x, y + 23.0);
            p.close();
            c.fill(p.finish(), &solid(red));
        });
        let fonts = self.fonts;
        glove_paint::draw::true_colors(self.c, |c| {
            fonts.draw(c, "!", r.x + 26.5, r.y + 33.0, 16.0, true, Color::WHITE);
            fonts.draw(c, title, r.x + 52.0, r.y + 31.0, 15.0, true, text);
        });
        self.area(Rect::new(r.x + 18.0, r.y + 48.0, r.w - 36.0, r.h - 56.0), f);
    }

    pub fn progress(&mut self, value: Option<f32>, width: f32) {
        let r = self.alloc(width, PROGRESS_H);
        self.progress_in(r, value);
    }

    /// Barra de progresso num retângulo livre.
    pub fn progress_in(&mut self, r: Rect, value: Option<f32>) {
        let phase = if value.is_none() {
            // Reduzir efeitos: as listras andam devagar (5 quadros/s em vez de 20).
            self.wake_after_in(std::time::Duration::from_millis(if glove_config::reduce_effects() { 200 } else { 50 }), r);
            anim_phase(900)
        } else {
            0.0
        };
        progress_bar(self.c, r.x, r.y, r.w, r.h, value, phase, self.theme.accent);
    }

    /// Giratório de espera de `size` pt (12 raios, uma volta por segundo).
    pub fn spinner(&mut self, size: f32) {
        let r = self.alloc(size, size);
        self.spinner_at(r.x + size / 2.0, r.y + size / 2.0, size);
    }

    /// Giratório centrado em (cx, cy).
    pub fn spinner_at(&mut self, cx: f32, cy: f32, size: f32) {
        let h = size / 2.0 + 1.0;
        let ms = if glove_config::reduce_effects() { 250 } else { 1000 / 12 };
        self.wake_after_in(std::time::Duration::from_millis(ms), Rect::new(cx - h, cy - h, h * 2.0, h * 2.0));
        // Light spokes on a dark theme (the colour is not remapped here).
        let ink = if self.theme.dark { rgba(215, 215, 220, 255) } else { rgba(60, 60, 64, 255) };
        spinner(self.c, cx, cy, size / 2.0, anim_phase(1000), ink);
    }

    // -----------------------------------------------------------------------
    // Rolagem
    // -----------------------------------------------------------------------

    /// Área rolável na vertical com a barra de rolagem em gel à direita, sempre visível
    /// como na era (sem polegar quando tudo cabe). Aplica a roda do mouse, as setas, o
    /// clique no trilho e o arrasto do polegar a `offset` e devolve a área do conteúdo.
    /// Área com rolagem vertical para um formulário: o conteúdo é desenhado deslocado,
    /// recortado na área, e só recebe o mouse dentro dela. `content` é a altura do
    /// conteúdo (a do quadro anterior); devolve a deste quadro. A barra só aparece
    /// quando o conteúdo não cabe.
    pub fn scroll_view(&mut self, area: Rect, offset: &mut f32, content: f32, f: impl FnOnce(&mut Self)) -> f32 {
        let inner = if content > area.h + 0.5 { self.scroll_area(area, offset, content, 30.0) } else { area };
        *offset = offset.clamp(0.0, (content - inner.h).max(0.0));
        let s = self.c.scale;
        let old_clip = self.c.clip();
        self.c.set_clip(Some([(inner.x * s).floor() as i32, (inner.y * s).floor() as i32, ((inner.x + inner.w) * s).ceil() as i32, ((inner.y + inner.h) * s).ceil() as i32]));
        let was = self.clip_blocked;
        self.hover_log.borrow_mut().push(self.out(inner));
        if !inner.contains(self.ipos()) {
            self.clip_blocked = true;
        }
        let (_, h) = self.child(false, inner.x, inner.y - *offset, inner.w, f);
        self.clip_blocked = was;
        self.c.set_clip(old_clip);
        h
    }

    pub fn scroll_area(&mut self, area: Rect, offset: &mut f32, content: f32, line: f32) -> Rect {
        let id = self.next_id();
        if self.hovered(area) && self.input.scroll != 0.0 && !self.scroll_taken {
            *offset += self.input.scroll;
        }
        // A barra para acima do puxador de redimensionar.
        let at_corner = self.resizable && area.x + area.w >= self.c.w - 0.5 && area.y + area.h >= self.c.h - 0.5;
        let sb = Rect::new(area.x + area.w - SCROLLBAR_W, area.y, SCROLLBAR_W, if at_corner { area.h - SCROLLBAR_W } else { area.h });
        self.vscrollbar(id, sb, offset, content, area.h, line);
        Rect::new(area.x, area.y, area.w - SCROLLBAR_W, area.h)
    }

    /// Barra de rolagem vertical avulsa em `sb` (para quem cuida da própria rolagem, como
    /// uma imagem com zoom). `offset` vai de 0 a `content - view`.
    pub fn vscrollbar_in(&mut self, sb: Rect, offset: &mut f32, content: f32, view: f32, line: f32) {
        let id = self.next_id();
        self.vscrollbar(id, sb, offset, content, view, line);
    }

    /// Barra de rolagem horizontal em `sb` (as duas setas juntas à direita, como a vertical).
    /// `offset` vai de 0 a `content - view`.
    pub fn hscrollbar(&mut self, sb: Rect, offset: &mut f32, content: f32, view: f32, line: f32) {
        let id = self.next_id();
        let max = (content - view).max(0.0);
        let aw = SCROLL_ARROW_H;
        let arrows = sb.w >= 2.0 * aw + 30.0 && !self.theme.modern;
        let track = Rect::new(sb.x, sb.y, sb.w - if arrows { 2.0 * aw } else { 0.0 }, sb.h);
        let left = Rect::new(track.x + track.w, sb.y, aw, sb.h);
        let right = Rect::new(left.x + aw, sb.y, aw, sb.h);
        let thumb_w = if content > 0.0 { (track.w * view / content).clamp(24.0_f32.min(track.w), track.w) } else { track.w };
        let thumb_x = |o: f32| track.x + if max > 0.0 { o / max * (track.w - thumb_w) } else { 0.0 };
        let grab = id ^ 0x5d5d;
        if max > 0.0 && self.input.pressed {
            let mx = self.pos().0;
            if self.hovered(track) {
                let tx = thumb_x(*offset);
                if mx >= tx && mx < tx + thumb_w {
                    self.mem.slider_grab = Some(grab);
                    self.mem.scroll.insert(grab, mx - tx);
                } else {
                    let page = (view - line).max(line);
                    *offset += if mx < tx { -page } else { page };
                }
            } else if arrows && self.hovered(left) {
                *offset -= line;
            } else if arrows && self.hovered(right) {
                *offset += line;
            }
        }
        if self.mem.slider_grab == Some(grab) {
            if self.input.down {
                let off = *self.mem.scroll.get(&grab).unwrap_or(&0.0);
                let t = ((self.pos().0 - off - track.x) / (track.w - thumb_w).max(1.0)).clamp(0.0, 1.0);
                *offset = t * max;
            }
            if self.input.released {
                self.mem.slider_grab = None;
            }
        }
        *offset = offset.clamp(0.0, max);
        let (accent, grabbed) = (self.theme.accent, self.mem.slider_grab == Some(grab));
        if self.theme.modern {
            // Moderno: trilho liso e o puxador fino e arredondado, sem setas.
            let (track_bg, thumb) = modern_scroll_colors(self.theme, grabbed || self.hovered(sb));
            let c = &mut *self.c;
            c.fill_rect(sb.x, sb.y, sb.w, sb.h, &solid(track_bg));
            c.hline(sb.x, sb.y, sb.w, self.theme.separator);
            if max > 0.0 {
                let tx = thumb_x(*offset);
                let th = 7.0;
                c.fill(rrect(tx + 2.0, sb.y + (sb.h - th) / 2.0, (thumb_w - 4.0).max(th), th, th / 2.0), &solid(thumb));
            }
            return;
        }
        let c = &mut *self.c;
        c.fill_rect(sb.x, sb.y, sb.w, sb.h, &vgrad(sb.y, sb.y + sb.h, &[(0.0, rgba(200, 200, 204, 255)), (0.35, rgba(238, 238, 240, 255)), (1.0, rgba(226, 226, 230, 255))]));
        c.hline(sb.x, sb.y, sb.w, rgba(150, 150, 156, 255));
        if max > 0.0 {
            let tx = thumb_x(*offset);
            let base = if grabbed { darken(accent, 0.15) } else { accent };
            gel_rect(c, tx + 1.0, sb.y + 2.0, thumb_w - 2.0, sb.h - 3.0, (sb.h - 3.0) / 2.0, base);
        }
        if arrows {
            for (r, is_left) in [(left, true), (right, false)] {
                c.fill_rect(r.x, r.y + 1.0, r.w, r.h - 1.0, &vgrad(r.y, r.y + r.h, &[(0.0, rgba(222, 222, 226, 255)), (0.5, rgba(252, 252, 252, 255)), (1.0, rgba(236, 236, 240, 255))]));
                c.vline(r.x, r.y, r.h, rgba(150, 150, 156, 255));
                let ink = if max > 0.0 { rgba(70, 70, 74, 255) } else { rgba(170, 170, 174, 255) };
                let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + 0.5);
                let d = if is_left { -1.0 } else { 1.0 };
                let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                pb.move_to(cx - 2.0 * d, cy - 3.5);
                pb.line_to(cx - 2.0 * d, cy + 3.5);
                pb.line_to(cx + 2.5 * d, cy);
                pb.close();
                c.fill(pb.finish(), &solid(ink));
            }
        }
    }

    /// Barra de rolagem vertical: trilho em relevo, polegar em cápsula de gel e as duas
    /// setas juntas embaixo (padrão da era).
    fn vscrollbar(&mut self, id: Id, sb: Rect, offset: &mut f32, content: f32, view: f32, line: f32) {
        use std::time::{Duration, Instant};
        let max = (content - view).max(0.0);
        let arrows = sb.h >= 2.0 * SCROLL_ARROW_H + 30.0 && !self.theme.modern;
        let track = Rect::new(sb.x, sb.y, sb.w, sb.h - if arrows { 2.0 * SCROLL_ARROW_H } else { 0.0 });
        let up = Rect::new(sb.x, track.y + track.h, sb.w, SCROLL_ARROW_H);
        let down = Rect::new(sb.x, up.y + SCROLL_ARROW_H, sb.w, SCROLL_ARROW_H);
        let thumb_h = if content > 0.0 { (track.h * view / content).clamp(24.0_f32.min(track.h), track.h) } else { track.h };
        let thumb_y = |o: f32| track.y + if max > 0.0 { o / max * (track.h - thumb_h) } else { 0.0 };
        let (grab, up_id, down_id) = (id ^ 0x5c5c, id ^ 0x5c01, id ^ 0x5c02);

        if max > 0.0 && self.input.pressed {
            let my = self.pos().1;
            if self.hovered(track) {
                let ty = thumb_y(*offset);
                if my >= ty && my < ty + thumb_h {
                    self.mem.slider_grab = Some(grab);
                    self.mem.scroll.insert(grab, my - ty);
                } else if crate::platform::SCROLL_JUMP.load(std::sync::atomic::Ordering::Relaxed) {
                    // "Rolar até aqui": o meio do puxador vai para o clique e já pode arrastar.
                    let room = (track.h - thumb_h).max(1.0);
                    *offset = ((my - track.y - thumb_h / 2.0) / room * max).clamp(0.0, max);
                    self.mem.slider_grab = Some(grab);
                    self.mem.scroll.insert(grab, thumb_h / 2.0);
                } else {
                    let page = (view - line).max(line);
                    *offset += if my < ty { -page } else { page };
                }
            } else if arrows && (self.hovered(up) || self.hovered(down)) {
                let (aid, d) = if self.hovered(up) { (up_id, -line) } else { (down_id, line) };
                *offset += d;
                self.mem.active = Some(aid);
                // Segurar a seta repete, depois de uma pausa.
                self.mem.scroll_repeat = Some((aid, Instant::now() + Duration::from_millis(350)));
                self.wake_after(Duration::from_millis(350));
            }
        }
        if self.mem.slider_grab == Some(grab) {
            if self.input.down {
                let off = *self.mem.scroll.get(&grab).unwrap_or(&0.0);
                let t = ((self.pos().1 - off - track.y) / (track.h - thumb_h).max(1.0)).clamp(0.0, 1.0);
                *offset = t * max;
            }
            if self.input.released {
                self.mem.slider_grab = None;
            }
        }
        let held = match self.mem.scroll_repeat {
            Some((aid, _)) if aid == up_id || aid == down_id => Some(aid),
            _ => None,
        };
        if let Some(aid) = held {
            if !self.input.down || self.input.released {
                self.mem.scroll_repeat = None;
                if self.mem.active == Some(aid) {
                    self.mem.active = None;
                }
            } else {
                let r = if aid == up_id { up } else { down };
                let now = Instant::now();
                if let Some((_, at)) = self.mem.scroll_repeat.filter(|(_, at)| now >= *at) {
                    let _ = at;
                    if self.hovered(r) {
                        *offset += if aid == up_id { -line } else { line };
                    }
                    self.mem.scroll_repeat = Some((aid, now + Duration::from_millis(50)));
                }
                self.wake_after(Duration::from_millis(50));
            }
        }
        *offset = offset.clamp(0.0, max);

        // Seta apertada (fica azul enquanto o mouse está sobre ela).
        let lit_up = self.input.down && held == Some(up_id) && self.hovered(up);
        let lit_down = self.input.down && held == Some(down_id) && self.hovered(down);
        let (accent, grabbed) = (self.theme.accent, self.mem.slider_grab == Some(grab));

        if self.theme.modern {
            let (track_bg, thumb) = modern_scroll_colors(self.theme, grabbed || self.hovered(sb));
            let c = &mut *self.c;
            c.fill_rect(sb.x, sb.y, sb.w, sb.h, &solid(track_bg));
            c.vline(sb.x, sb.y, sb.h, self.theme.separator);
            if max > 0.0 {
                let ty = thumb_y(*offset);
                let tw = 7.0;
                c.fill(rrect(sb.x + (sb.w - tw) / 2.0, ty + 2.0, tw, (thumb_h - 4.0).max(tw), tw / 2.0), &solid(thumb));
            }
            let _ = (lit_up, lit_down, accent);
            return;
        }
        // Trilho em relevo com listras leves
        let c = &mut *self.c;
        c.fill_rect(sb.x, sb.y, sb.w, sb.h, &linear(sb.x, 0.0, sb.x + sb.w, 0.0, &[(0.0, rgba(200, 200, 204, 255)), (0.35, rgba(238, 238, 240, 255)), (1.0, rgba(226, 226, 230, 255))]));
        c.pinstripes(sb.x + 1.0, track.y, sb.w - 1.0, track.h, rgba(255, 255, 255, 0), rgba(255, 255, 255, 60));
        c.vline(sb.x, sb.y, sb.h, rgba(150, 150, 156, 255));
        if max > 0.0 {
            let ty = thumb_y(*offset);
            let base = if grabbed { darken(accent, 0.15) } else { accent };
            gel_rect(c, sb.x + 2.0, ty + 1.0, sb.w - 3.0, thumb_h - 2.0, (sb.w - 3.0) / 2.0, base);
        }
        if arrows {
            for (r, is_up, lit) in [(up, true, lit_up), (down, false, lit_down)] {
                let fill = if lit {
                    linear(r.x, 0.0, r.x + r.w, 0.0, &[(0.0, darken(accent, 0.1)), (0.5, lighten(accent, 0.25)), (1.0, accent)])
                } else {
                    linear(r.x, 0.0, r.x + r.w, 0.0, &[(0.0, rgba(222, 222, 226, 255)), (0.5, rgba(252, 252, 252, 255)), (1.0, rgba(236, 236, 240, 255))])
                };
                c.fill_rect(r.x + 1.0, r.y, r.w - 1.0, r.h, &fill);
                c.hline(r.x, r.y, r.w, rgba(150, 150, 156, 255));
                let ink = if lit { Color::WHITE } else if max > 0.0 { rgba(70, 70, 74, 255) } else { rgba(170, 170, 174, 255) };
                let (cx, cy) = (r.x + r.w / 2.0 + 0.5, r.y + r.h / 2.0);
                let d = if is_up { -1.0 } else { 1.0 };
                let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                pb.move_to(cx - 3.5, cy - 2.0 * d);
                pb.line_to(cx + 3.5, cy - 2.0 * d);
                pb.line_to(cx, cy + 2.5 * d);
                pb.close();
                c.fill(pb.finish(), &solid(ink));
            }
        }
    }

    // -----------------------------------------------------------------------
    // Lista
    // -----------------------------------------------------------------------

    pub fn list(&mut self, selected: &mut Option<usize>, rows: &[String], width: f32, height: f32) -> bool {
        self.list_tagged(selected, rows, &[], width, height)
    }

    /// `list` with a tag before the text of some rows, in bold and in its colour (white on
    /// the selected row): `tags[i]` goes with `rows[i]`. The texts start together, after
    /// the widest tag.
    pub fn list_tagged(&mut self, selected: &mut Option<usize>, rows: &[String], tags: &[Option<(String, Color)>], width: f32, height: f32) -> bool {
        self.list_rows(selected, rows, tags, &[], width, height)
    }

    /// `list` with headings among the rows (a source list): `headings[i]` makes `rows[i]`
    /// the name of a group, in bold grey, which cannot be chosen; the rows under it are
    /// indented. The Help topics by subject, for instance.
    pub fn list_grouped(&mut self, selected: &mut Option<usize>, rows: &[String], headings: &[bool], width: f32, height: f32) -> bool {
        self.list_rows(selected, rows, &[], headings, width, height)
    }

    fn list_rows(&mut self, selected: &mut Option<usize>, rows: &[String], tags: &[Option<(String, Color)>], headings: &[bool], width: f32, height: f32) -> bool {
        let heading = |i: usize| headings.get(i).copied().unwrap_or(false);
        let grouped = headings.iter().any(|h| *h);
        let tag_w = tags.iter().flatten().map(|(t, _)| self.fonts.measure(t, 12.0, true)).fold(0.0f32, f32::max);
        let text_x = if tag_w > 0.0 { 8.0 + tag_w.ceil() + 8.0 } else { 8.0 };
        let id = self.next_id();
        let r = self.alloc(width, height);
        let row_h = 19.0;
        let content = rows.len() as f32 * row_h;
        let mut off = *self.mem.scroll.get(&id).unwrap_or(&0.0);
        // Moderno: uma área funda, de cantos redondos e borda suave; clássico: a moldura cinza.
        let frame = r;
        let modern = self.theme.modern;
        if modern {
            // The sunken area goes under the scroll bar: painted after it, it covered the bar
            // (the lists of the Modern look had none).
            self.well_fill(frame);
        } else {
            self.c.fill_rect(r.x, r.y, r.w, r.h, &solid(rgba(130, 130, 135, 255)));
        }
        let inner = self.scroll_area(Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0), &mut off, content, row_h);
        self.mem.scroll.insert(id, off);
        let r = Rect::new(r.x, r.y, inner.w + 2.0, r.h);

        let mut changed = false;
        let hover = self.hovered(r);
        if hover && self.input.pressed {
            let idx = ((self.pos().1 - r.y - 1.0 + off) / row_h).floor() as isize;
            if idx >= 0 && (idx as usize) < rows.len() && !heading(idx as usize) && *selected != Some(idx as usize) {
                *selected = Some(idx as usize);
                changed = true;
            }
        }

        if !modern {
            self.c.fill_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, &solid(Color::WHITE));
        }
        let first = (off / row_h).floor() as usize;
        let visible = (height / row_h).ceil() as usize + 1;
        for i in first..(first + visible).min(rows.len()) {
            let y = r.y + 1.0 + i as f32 * row_h - off;
            let (top, bot) = (y.max(r.y + 1.0), (y + row_h).min(r.y + r.h - 1.0));
            if bot <= top {
                continue;
            }
            if heading(i) {
                if y >= r.y && y + row_h <= r.y + r.h + 4.0 {
                    let t = self.fonts.ellipsize(&rows[i], 11.0, true, r.w - 16.0);
                    self.fonts.draw(self.c, &t, r.x + 8.0, y + 14.0, 11.0, true, rgba(120, 122, 130, 255));
                }
                continue;
            }
            let sel = *selected == Some(i);
            if sel {
                self.c.fill_rect(r.x + 1.0, top, r.w - 2.0, bot - top, &vgrad(y, y + row_h, &[(0.0, lighten(self.theme.accent, 0.15)), (1.0, darken(self.theme.accent, 0.1))]));
            } else if i % 2 == 1 && !grouped {
                self.c.fill_rect(r.x + 1.0, top, r.w - 2.0, bot - top, &solid(rgba(237, 243, 254, 255)));
            }
            if y >= r.y && y + row_h <= r.y + r.h + 4.0 {
                if let Some(Some((tag, color))) = tags.get(i) {
                    self.fonts.draw(self.c, tag, r.x + 8.0, y + 14.0, 12.0, true, if sel { Color::WHITE } else { *color });
                }
                let text_x = if grouped { text_x + 8.0 } else { text_x };
                let t = self.fonts.ellipsize(&rows[i], 12.0, false, r.w - text_x - 8.0);
                self.fonts.draw(self.c, &t, r.x + text_x, y + 14.0, 12.0, false, if sel { Color::WHITE } else { ink() });
            }
        }
        if modern {
            self.well_edge(frame);
        }
        changed
    }

    /// A sunken area like the lists' (for a panel the app fills itself, as the page of the
    /// Help): the background now, before the content. Modern: the rounded well; classic:
    /// the grey frame with white inside. Call [`Ui::sunken_edge`] after the content.
    pub fn sunken(&mut self, r: Rect) {
        if self.theme.modern {
            self.well_fill(r);
        } else {
            self.c.fill_rect(r.x, r.y, r.w, r.h, &solid(rgba(130, 130, 135, 255)));
            self.c.fill_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, &solid(Color::WHITE));
        }
    }

    /// The edge of a [`Ui::sunken`] area, after its content (the soft shade and rim of the
    /// Modern look; nothing more in the classic one).
    pub fn sunken_edge(&mut self, r: Rect) {
        if self.theme.modern {
            self.well_edge(r);
        }
    }

    /// O fundo de uma área funda (Moderno): um pouco mais escuro que a janela no escuro,
    /// branco no claro, com os cantos redondos.
    /// A text field of the Modern look: the same sunken area as the lists (round corners,
    /// a soft shade inside at the top, a thin rim), with the accent ring around it while it
    /// has the cursor.
    fn field_well(&mut self, r: Rect, focused: bool) {
        if focused {
            let remap = std::mem::replace(&mut self.c.dark_remap, false);
            self.c.fill(rrect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, WELL_R + 3.0), &solid(with_alpha(self.theme.accent, 0.45)));
            self.c.dark_remap = remap;
        }
        self.well_fill(r);
        self.well_edge(r);
    }

    fn well_fill(&mut self, r: Rect) {
        let remap = std::mem::replace(&mut self.c.dark_remap, false);
        let bg = if self.theme.dark { rgba(24, 24, 26, 255) } else { Color::WHITE };
        self.c.fill(rrect(r.x, r.y, r.w, r.h, WELL_R), &solid(bg));
        self.c.dark_remap = remap;
    }

    /// A borda de uma área funda (Moderno): uma sombra leve por dentro, no alto (como se
    /// a área estivesse mais para dentro da janela), e um contorno fino e translúcido.
    fn well_edge(&mut self, r: Rect) {
        let remap = std::mem::replace(&mut self.c.dark_remap, false);
        let dark = self.theme.dark;
        let shade = if dark { 90 } else { 26 };
        self.c.fill(rrect(r.x, r.y, r.w, 7.0, WELL_R), &vgrad(r.y, r.y + 7.0, &[(0.0, rgba(0, 0, 0, shade)), (1.0, rgba(0, 0, 0, 0))]));
        let line = if dark { rgba(0, 0, 0, 120) } else { rgba(0, 0, 0, 34) };
        self.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, WELL_R), &solid(line), 1.0);
        if dark {
            // Um brilho fino embaixo, por fora: a borda de baixo da "cavidade".
            self.c.hline(r.x + WELL_R, r.y + r.h + 0.5, r.w - 2.0 * WELL_R, rgba(255, 255, 255, 18));
        }
        self.c.dark_remap = remap;
    }

    // -----------------------------------------------------------------------
    // Tabela
    // -----------------------------------------------------------------------

    /// Tabela da era (10.4): cabeçalho em gel claro com divisórias, a coluna ordenada
    /// em azul com ▲/▼, linhas alternadas opcionais, seleção chapada (cinza quando a
    /// janela não está ativa), recuo e triângulos de expansão para árvores e barra de
    /// rolagem em gel. O app guarda as linhas já ordenadas: o kit só troca
    /// `state.sort` quando um cabeçalho é clicado e avisa em `sorted`.
    pub fn table(&mut self, area: Rect, cols: &[Column], rows: &[TableRow], selected: Option<usize>, state: &mut TableState, style: &TableStyle) -> TableResponse {
        let id = self.next_id();
        let mut resp = TableResponse::default();
        let hh = TABLE_HEADER_H;
        let rh = style.row_h;

        // Corpo com a barra de rolagem
        let content = rows.len() as f32 * rh;
        let body = self.scroll_area(Rect::new(area.x, area.y + hh, area.w, area.h - hh), &mut state.scroll, content, rh);
        state.view_h = body.h;
        state.row_h = rh;
        let fracs: Vec<f32> = if state.widths.len() == cols.len() && state.widths.iter().all(|w| *w > 0.0) {
            let t: f32 = state.widths.iter().sum::<f32>().max(1e-6);
            state.widths.iter().map(|w| w / t).collect()
        } else {
            let t: f32 = cols.iter().map(|c| c.width).sum::<f32>().max(1e-6);
            cols.iter().map(|c| c.width / t).collect()
        };
        let xs: Vec<f32> = fracs.iter().scan(0.0, |acc, f| {
            let x = *acc;
            *acc += f * body.w;
            Some(x.round())
        }).collect();
        let col_end = |j: usize| xs.get(j + 1).copied().unwrap_or(body.w);
        let tree = rows.iter().any(|r| r.children.is_some() || r.depth > 0);

        // Cabeçalho: clique ordena (de novo na mesma coluna inverte).
        for (j, col) in cols.iter().enumerate() {
            let cid = self.next_id();
            let r = Rect::new(area.x + xs[j], area.y, col_end(j) - xs[j], hh);
            let (_, _, clicked) = if col.sortable { self.interact(cid, r) } else { (false, false, false) };
            if clicked {
                state.sort = Some(match state.sort {
                    Some((c, asc)) if c == j => (j, !asc),
                    _ => (j, !col.right),
                });
                resp.sorted = true;
                state.scroll = 0.0;
            }
        }

        // Divisórias do cabeçalho: arrastadas, mudam a largura das duas colunas vizinhas
        // (registradas depois dos títulos, ganham o clique e não ordenam).
        let mins: Vec<f32> = cols.iter().map(|c| c.min).collect();
        for j in 1..cols.len() {
            let x = area.x + xs[j];
            let r = self.hit(Rect::new(x - 4.0, area.y, 8.0, hh));
            if r.hover || r.down {
                self.set_cursor(Cursor::ColResize);
            }
            if r.pressed {
                state.drag = Some((j, self.pos().0, fracs.clone()));
            }
            if r.down {
                if let Some((dj, x0, start)) = state.drag.clone().filter(|d| d.0 == j) {
                    let w = drag_column_widths(&start, &mins, dj, self.pos().0 - x0, body.w);
                    if w != state.widths {
                        state.widths = w;
                        self.redraw = true;
                    }
                }
            } else if state.drag.as_ref().is_some_and(|d| d.0 == j) {
                state.drag = None;
                resp.resized = true;
            }
        }

        // Linhas: clique seleciona, duplo ativa, triângulo abre/fecha.
        let first = (state.scroll / rh).floor().max(0.0) as usize;
        let count = (body.h / rh).ceil() as usize + 1;
        if self.hovered(body) && self.input.pressed {
            let i = ((self.pos().1 - body.y + state.scroll) / rh).floor();
            if i >= 0.0 && (i as usize) < rows.len() {
                let i = i as usize;
                let row = &rows[i];
                let tx = body.x + xs.first().copied().unwrap_or(0.0) + 4.0 + row.depth as f32 * TABLE_INDENT;
                if tree && row.children.is_some() && self.pos().0 >= tx - 2.0 && self.pos().0 < tx + TABLE_INDENT {
                    resp.toggled = Some(i);
                } else {
                    resp.pressed = Some(i);
                    if self.input.clicks >= 2 {
                        resp.double = Some(i);
                    }
                }
                self.redraw = true;
            }
        }

        // Dica com o texto inteiro da primeira coluna (o nome) quando ele foi cortado.
        for (i, row) in rows.iter().enumerate().skip(first).take(count) {
            let Some(cell) = row.cells.first() else { continue };
            let mut x0 = xs.first().copied().unwrap_or(0.0) + 6.0;
            if tree {
                x0 += row.depth as f32 * TABLE_INDENT + TABLE_INDENT;
            }
            if row.icon.is_some() {
                x0 += (rh - 2.0).min(16.0) + 4.0;
            }
            let avail = col_end(0) - 6.0 - x0;
            let y = body.y + i as f32 * rh - state.scroll;
            let (top, bot) = (y.max(body.y), (y + rh).min(body.y + body.h));
            if bot > top && self.fonts.measure(cell, style.px, false) > avail {
                self.tooltip(Rect::new(body.x, top, col_end(0), bot - top), cell);
            }
        }

        // Desenho do cabeçalho (inclui o canto sobre a barra de rolagem).
        let a = self.theme.accent;
        let normal = [(0.0, rgba(255, 255, 255, 255)), (0.4, rgba(245, 245, 245, 255)), (0.5, rgba(236, 236, 236, 255)), (0.56, rgba(243, 243, 243, 255)), (1.0, rgba(255, 255, 255, 255))];
        let lit = [(0.0, lighten(a, 0.82)), (0.4, lighten(a, 0.58)), (0.5, lighten(a, 0.42)), (0.56, lighten(a, 0.5)), (1.0, lighten(a, 0.8))];
        let (hy, hb) = (area.y, area.y + hh);
        // Moderno: cabeçalho liso, sem a coluna azul; a ordenada fica em negrito.
        let modern = self.theme.modern;
        if modern {
            self.c.fill_rect(area.x, hy, area.w, hh, &solid(Color::WHITE));
        } else {
            self.c.fill_rect(area.x, hy, area.w, hh, &vgrad(hy, hb, &normal));
        }
        let sorted_col = state.sort.map(|(c, _)| c);
        let sep = if modern { rgba(222, 222, 226, 255) } else { rgba(196, 196, 200, 255) };
        for (j, col) in cols.iter().enumerate() {
            let (x0, x1) = (area.x + xs[j], area.x + col_end(j));
            let on = sorted_col == Some(j);
            if on && !modern {
                self.c.fill_rect(x0, hy, x1 - x0, hh, &vgrad(hy, hb, &lit));
            }
            if j > 0 {
                self.c.vline(x0, hy + 3.0, hh - 6.0, sep);
            }
            let ink = if modern && !on { rgba(90, 90, 96, 255) } else { rgba(25, 25, 28, 255) };
            let bold = modern && on;
            let tw = self.fonts.measure(col.title, 11.0, bold);
            let arrow_w = if on { 13.0 } else { 0.0 };
            let avail = x1 - x0 - 12.0 - arrow_w;
            let t = self.fonts.ellipsize(col.title, 11.0, bold, avail);
            let tw = tw.min(avail);
            let base = hy + 12.5;
            // Seta de ordenação do lado oposto ao texto.
            let (tx, ax) = if col.right { (x1 - 6.0 - tw, x0 + 9.0) } else { (x0 + 6.0, x1 - 9.0) };
            self.fonts.draw(self.c, &t, tx, base, 11.0, bold, ink);
            if on {
                let asc = state.sort.is_some_and(|(_, asc)| asc);
                let cy = hy + hh / 2.0;
                let d = if asc { -1.0 } else { 1.0 };
                let mut pb = glove_paint::tiny_skia::PathBuilder::new();
                if modern {
                    // Divisa fina (chevron) em cinza.
                    pb.move_to(ax - 3.5, cy - 1.5 * d);
                    pb.line_to(ax, cy + 1.5 * d);
                    pb.line_to(ax + 3.5, cy - 1.5 * d);
                    self.c.stroke_round(pb.finish(), &solid(rgba(110, 110, 116, 255)), 1.3);
                } else {
                    pb.move_to(ax - 3.5, cy - 2.0 * d);
                    pb.line_to(ax + 3.5, cy - 2.0 * d);
                    pb.line_to(ax, cy + 2.5 * d);
                    pb.close();
                    self.c.fill(pb.finish(), &solid(darken(a, 0.35)));
                }
            }
        }
        if modern {
            self.c.hline(area.x, hb - 1.0, area.w, sep);
        } else {
            if let Some(j) = sorted_col.filter(|&j| j < cols.len()) {
                self.c.hline(area.x + xs[j], hy, col_end(j) - xs[j], darken(a, 0.2));
            }
            self.c.hline(area.x, hb - 1.0, area.w, rgba(160, 160, 166, 255));
            if let Some(j) = sorted_col.filter(|&j| j < cols.len()) {
                self.c.hline(area.x + xs[j], hb - 1.0, col_end(j) - xs[j], darken(a, 0.05));
            }
        }
        self.c.vline(body.x + body.w, hy + 1.0, hh - 2.0, sep);

        // Corpo: numa camada retida (rolar dentro dela só copia o pedaço que aparece).
        let active = self.input.active;
        let off = state.scroll;
        let px = style.px;
        let zebra = style.zebra;
        let also = &style.also;
        let rows_in = |top: f32, h: f32| ((top / rh).floor().max(0.0) as usize, ((top + h) / rh).ceil() as usize + 1);
        let content_key = |top: f32, h: f32| {
            use std::hash::{Hash, Hasher};
            let mut k = std::collections::hash_map::DefaultHasher::new();
            (rh.to_bits(), px.to_bits(), zebra, modern, active, tree, selected, also, body.w.to_bits()).hash(&mut k);
            let ac = a.to_color_u8();
            (ac.red(), ac.green(), ac.blue()).hash(&mut k);
            for x in &xs {
                x.to_bits().hash(&mut k);
            }
            for c in cols {
                c.right.hash(&mut k);
            }
            let (r0, r1) = rows_in(top, h);
            (r0, rows.len()).hash(&mut k);
            for row in rows.iter().skip(r0).take(r1.saturating_sub(r0)) {
                (&row.cells, format!("{:?}", row.icon), row.depth, row.children, row.tint.map(|t| { let c = t.to_color_u8(); (c.red(), c.green(), c.blue(), c.alpha()) })).hash(&mut k);
            }
            k.finish()
        };
        self.scroll_layer(id, body, off, content.max(body.h), 256, content_key, |c: &mut Canvas, fonts: &Fonts, top: f32, layer_h: f32| {
            let off = top;
            let (first, last) = rows_in(top, layer_h);
            let count = last - first;
            let body = Rect::new(body.x, body.y, body.w, layer_h);
            c.clear(Color::WHITE);
            if zebra {
                // Listras também abaixo da última linha, como na era.
                let n = (off / rh).floor() as usize;
                let mut i = n;
                loop {
                    let y = i as f32 * rh - off;
                    if y >= body.h {
                        break;
                    }
                    if i % 2 == 1 {
                        // Moderno: o cinza bem leve das listas de hoje, não o azul.
                        let z = if modern { rgba(244, 245, 247, 255) } else { rgba(241, 246, 254, 255) };
                        c.fill_rect(0.0, y, body.w, rh, &solid(z));
                    }
                    i += 1;
                }
            }
            for (i, row) in rows.iter().enumerate().skip(first).take(count) {
                let y = i as f32 * rh - off;
                let sel = selected == Some(i) || also.contains(&i);
                if let (Some(t), false) = (row.tint, sel) {
                    c.fill_rect(0.0, y, body.w, rh, &vgrad(y, y + rh, &[(0.0, lighten(t, 0.45)), (1.0, lighten(t, 0.2))]));
                }
                if sel {
                    c.fill_rect(0.0, y, body.w, rh, &solid(if active { a } else { rgba(212, 212, 216, 255) }));
                }
                let ink = if sel && active { Color::WHITE } else { rgba(20, 20, 20, 255) };
                let base = y + (rh + px) / 2.0 - 1.5;
                for (j, col) in cols.iter().enumerate() {
                    let Some(cell) = row.cells.get(j) else { continue };
                    let (mut x0, x1) = (xs[j] + 6.0, col_end(j) - 6.0);
                    if j == 0 {
                        if tree {
                            x0 += row.depth as f32 * TABLE_INDENT;
                            if let Some(open) = row.children {
                                let tc = if sel && active { Color::WHITE } else { rgba(100, 100, 106, 255) };
                                disclosure_triangle(c, x0 + 4.0, y + rh / 2.0, open, tc);
                            }
                            x0 += TABLE_INDENT;
                        }
                        if let Some(icon) = row.icon {
                            let s = (rh - 2.0).min(16.0);
                            icons::draw(c, fonts, icon, x0, y + (rh - s) / 2.0, s, None);
                            x0 += s + 4.0;
                        }
                    }
                    if x1 <= x0 {
                        continue;
                    }
                    let t = fonts.ellipsize(cell, px, false, x1 - x0);
                    let x = if col.right { x1 - fonts.measure(&t, px, false) } else { x0 };
                    fonts.draw(c, &t, x, base, px, false, ink);
                }
            }
        });
        resp
    }

    // -----------------------------------------------------------------------
    // Ícones
    // -----------------------------------------------------------------------

    pub fn icon(&mut self, icon: Icon, size: f32) {
        let r = self.alloc(size, size);
        icons::draw(self.c, self.fonts, icon, r.x, r.y, size, None);
    }

    /// Ícone grande com nome embaixo (barra de painéis das Preferências).
    pub fn icon_tile(&mut self, icon: Icon, t: &str, selected: bool) -> bool {
        let w = (self.fonts.measure(t, 11.0, false) + 12.0).max(64.0);
        let r = self.alloc(w, 58.0);
        self.toolbar_item_in(r, icon, t, selected)
    }

    // -----------------------------------------------------------------------
    // Área de texto (várias linhas)
    // -----------------------------------------------------------------------

    /// Editor de texto com seleção, rolagem e área de transferência.
    /// Devolve verdadeiro se o texto mudou neste quadro.
    pub fn text_area(&mut self, buf: &mut TextBuffer, r: Rect) -> bool {
        let px_doc = if buf.font_px > 0.0 { buf.font_px } else { 13.0 };
        let px_size: f32 = px_doc;
        let lh: f32 = (px_doc * 1.3).round();
        const PAD: f32 = 4.0;
        const SB: f32 = 15.0;
        let id = self.next_id();
        let tr = Rect::new(r.x, r.y, r.w - SB, r.h);
        // A barra de rolagem para acima do puxador de redimensionar.
        let at_corner = self.resizable && r.x + r.w >= self.c.w - 0.5 && r.y + r.h >= self.c.h - 0.5;
        let sb = Rect::new(r.x + r.w - SB, r.y, SB, if at_corner { r.h - SB } else { r.h });
        let fonts = self.doc_fonts;
        let expand = |s: &str| s.replace('\t', "    ");
        let width = |s: &str| fonts.measure(&expand(s), px_size, false);

        if self.mem.focus.is_none() && !self.blocked() {
            self.mem.focus = Some(id);
        }
        let before_len = buf.len();
        let before_text_changed = buf.modified;
        let mut changed = false;

        // Recuo da linha pelo alinhamento (linhas mais largas que a área ficam à esquerda).
        let avail = tr.w - 2.0 * PAD - 2.0;
        let align = buf.align;
        let off = move |buf: &TextBuffer, start: usize| -> f32 {
            if align == crate::text::Align::Left {
                return 0.0;
            }
            let lw = width(&buf.text()[start..buf.line_end(start)]);
            match align {
                crate::text::Align::Center => ((avail - lw) / 2.0).max(0.0),
                _ => (avail - lw).max(0.0),
            }
        };
        // Posição (relativa ao conteúdo) → byte no texto.
        let hit = |buf: &TextBuffer, starts: &[usize], x: f32, y: f32| -> usize {
            let line = ((y / lh).floor().max(0.0) as usize).min(starts.len() - 1);
            let start = starts[line];
            let end = buf.line_end(start);
            let x = x - off(buf, start);
            let s = &buf.text()[start..end];
            let mut best = start;
            let mut prev_w = 0.0;
            for (i, ch) in s.char_indices() {
                let w = width(&s[..i + ch.len_utf8()]);
                if x < (prev_w + w) / 2.0 {
                    return start + i;
                }
                prev_w = w;
                best = start + i + ch.len_utf8();
            }
            best
        };

        let mut starts = buf.line_starts();
        let content_h = starts.len() as f32 * lh + 2.0 * PAD;
        let max_scroll = (content_h - r.h).max(0.0);

        // Mouse no texto
        let hover = self.hovered(tr);
        let local = |ui: &Self, buf: &TextBuffer| (ui.pos().0 - tr.x - PAD + buf.scroll_x, ui.pos().1 - tr.y - PAD + buf.scroll_y);
        if hover && self.input.pressed {
            self.mem.focus = Some(id);
            self.mem.active = Some(id);
            let (x, y) = local(self, buf);
            let p = hit(buf, &starts, x, y);
            if self.input.clicks >= 3 {
                let (_, ls) = buf.line_of(p);
                let le = buf.line_end(ls);
                buf.anchor = ls;
                buf.cursor = le;
            } else if self.input.clicks == 2 {
                buf.select_word(p);
            } else {
                buf.set_cursor(p, self.input.mods.shift);
            }
            buf.want_x = None;
        } else if self.mem.active == Some(id) && self.input.down && self.input.moved && !self.input.pressed {
            let (x, y) = local(self, buf);
            let p = hit(buf, &starts, x, y);
            if p != buf.cursor {
                buf.set_cursor(p, true);
            }
        }
        if self.hovered(r) && self.input.scroll != 0.0 && !self.scroll_taken {
            buf.scroll_y = (buf.scroll_y + self.input.scroll).clamp(0.0, max_scroll);
        }

        // Barra de rolagem (desenhada aqui; o texto fica à esquerda dela)
        self.vscrollbar(id, sb, &mut buf.scroll_y, content_h, r.h, lh);

        // Teclado
        let focused = self.mem.focus == Some(id) && !self.blocked();
        if focused {
            if let Some((pid, text)) = self.mem.paste_in.take() {
                if pid == id {
                    buf.insert(&text);
                } else {
                    self.mem.paste_in = Some((pid, text));
                }
            }
            for ch in self.typed().chars().filter(|c| !c.is_control()) {
                buf.insert(&ch.to_string());
            }
            let shift = self.input.mods.shift;
            let word = self.input.mods.ctrl || self.input.mods.alt;
            let page_lines = ((r.h / lh) as isize - 1).max(1);
            for k in &self.input.keys {
                match k.combo.as_str() {
                    "Ctrl+A" => {
                        buf.select_all();
                        continue;
                    }
                    "Ctrl+C" | "Ctrl+X" => {
                        if buf.has_selection() {
                            self.mem.clip_out = Some(buf.selected_text().to_string());
                            if k.combo == "Ctrl+X" {
                                buf.delete();
                            }
                        }
                        continue;
                    }
                    "Ctrl+V" => {
                        self.mem.paste_req = Some(id);
                        continue;
                    }
                    "Ctrl+Z" => {
                        buf.undo();
                        continue;
                    }
                    "Ctrl+Shift+Z" | "Ctrl+Y" => {
                        buf.redo();
                        continue;
                    }
                    _ => {}
                }
                let vertical = |buf: &mut TextBuffer, starts: &[usize], delta: isize| {
                    let (line, start) = buf.line_of(buf.cursor);
                    let x = buf.want_x.unwrap_or_else(|| off(buf, start) + width(&buf.text()[start..buf.cursor]));
                    let target = (line as isize + delta).clamp(0, starts.len() as isize - 1) as usize;
                    let p = if delta < 0 && line == 0 {
                        0
                    } else if delta > 0 && line + 1 == starts.len() {
                        buf.len()
                    } else {
                        hit(buf, starts, x, target as f32 * lh + lh / 2.0)
                    };
                    buf.set_cursor(p, shift);
                    buf.want_x = Some(x);
                };
                match k.key {
                    Key::Backspace => buf.backspace(),
                    Key::Delete => buf.delete(),
                    Key::Enter => buf.insert("\n"),
                    Key::Tab => buf.insert("\t"),
                    Key::Left => buf.left(shift, word),
                    Key::Right => buf.right(shift, word),
                    Key::Up => vertical(buf, &starts, -1),
                    Key::Down => vertical(buf, &starts, 1),
                    Key::PageUp => vertical(buf, &starts, -page_lines),
                    Key::PageDown => vertical(buf, &starts, page_lines),
                    Key::Home => buf.home(shift, self.input.mods.ctrl),
                    Key::End => buf.end(shift, self.input.mods.ctrl),
                    _ => {}
                }
                starts = buf.line_starts();
            }
        }
        if buf.len() != before_len || (buf.modified && !before_text_changed) {
            changed = true;
            starts = buf.line_starts();
        }

        // Mantém o cursor visível
        let content_h = starts.len() as f32 * lh + 2.0 * PAD;
        let max_scroll = (content_h - r.h).max(0.0);
        if buf.reveal {
            buf.reveal = false;
            let (line, start) = buf.line_of(buf.cursor);
            let cy = line as f32 * lh;
            if cy < buf.scroll_y {
                buf.scroll_y = cy;
            } else if cy + lh + 2.0 * PAD > buf.scroll_y + r.h {
                buf.scroll_y = cy + lh + 2.0 * PAD - r.h;
            }
            let cx = off(buf, start) + width(&buf.text()[start..buf.cursor]);
            let vis = tr.w - 2.0 * PAD - 8.0;
            if cx < buf.scroll_x {
                buf.scroll_x = (cx - 40.0).max(0.0);
            } else if cx > buf.scroll_x + vis {
                buf.scroll_x = cx - vis + 40.0;
            }
        }
        buf.scroll_y = buf.scroll_y.clamp(0.0, max_scroll);

        // Drawn straight on the window, cut to the area: the paper, the selection, the
        // letters and the cursor are rectangles and letters the GPU takes as they are.
        let old_clip = self.clip_to(tr);
        let paper = buf.paper.map(|(r, g, b)| rgba(r, g, b, 255)).unwrap_or(Color::WHITE);
        self.c.fill_rect(tr.x, tr.y, tr.w, tr.h, &solid(paper));
        let (sel_a, sel_b) = buf.selection();
        let sel_color = if focused { self.theme.highlight } else { rgba(212, 212, 216, 255) };
        let first = (buf.scroll_y / lh).floor() as usize;
        let count = (r.h / lh).ceil() as usize + 2;
        for line in first..(first + count).min(starts.len()) {
            let start = starts[line];
            let end = buf.line_end(start);
            let y = tr.y + PAD + line as f32 * lh - buf.scroll_y;
            let x0 = tr.x + PAD - buf.scroll_x + off(buf, start);
            if sel_a != sel_b && sel_a <= end && sel_b >= start {
                let a = sel_a.max(start);
                let b = sel_b.min(end);
                let xa = width(&buf.text()[start..a]);
                let mut xb = width(&buf.text()[start..b]);
                if sel_b > end {
                    xb += 6.0;
                }
                self.c.fill_rect(x0 + xa, y, (xb - xa).max(0.0), lh, &solid(sel_color));
            }
            let s = expand(&buf.text()[start..end]);
            fonts.draw(self.c, &s, x0, y + px_size, px_size, false, ink());
            if focused && sel_a == sel_b && buf.cursor >= start && buf.cursor <= end {
                let cx = x0 + width(&buf.text()[start..buf.cursor]);
                self.c.fill_rect(cx.round(), y + 1.0, 1.0, lh - 2.0, &solid(ink()));
            }
        }
        self.c.set_clip(old_clip);

        // Moldura
        self.c.hline(r.x, r.y, r.w, rgba(120, 120, 126, 255));
        self.c.fill_rect(r.x, r.y, r.w, 3.0, &vgrad(r.y, r.y + 3.0, &[(0.0, rgba(0, 0, 0, 35)), (1.0, rgba(0, 0, 0, 0))]));

        changed
    }

    // -----------------------------------------------------------------------
    // Fim do quadro: desenha o pop-up aberto por cima de tudo
    // -----------------------------------------------------------------------

    /// As ranhuras do puxador, com o canto inferior direito em `(x, y)`.
    pub(crate) fn grip_marks(&mut self, x: f32, y: f32) {
        let (cx, cy) = (x.floor(), y.floor());
        // Modern windows show no marks: the corner (and every edge) still resizes.
        if glove_paint::theme::modern() {
            return;
        }
        for len in [13.0f32, 10.0, 7.0, 4.0] {
            let n = len as i32;
            for t in 0..n {
                let (x, y) = (cx - len + t as f32, cy - t as f32);
                self.c.fill_cell(x, y, 1.0, 1.0, rgba(70, 70, 74, 230));
                self.c.fill_cell(x + 1.0, y, 1.0, 1.0, rgba(255, 255, 255, 220));
            }
        }
    }

    /// Puxador no canto inferior direito (redimensionar arrastando).
    fn resize_grip(&mut self) {
        let (w, h) = (self.c.w, self.c.h);
        let r = Rect::new(w - 15.0, h - 15.0, 15.0, 15.0);
        // Como no Tiger: quatro ranhuras diagonais direto sobre a janela (sem caixa),
        // pixel a pixel (nítidas): um traço escuro com um claro colado, como cavadas.
        self.grip_marks(w - 2.0, h - 2.0);
        // Vale também com uma folha aberta (controles desligados): a janela Abrir/Salvar
        // é uma folha que ocupa a janela toda, e a folha de um app cresce com a janela dele.
        if !self.captured && !self.reserved && r.contains(self.ipos()) {
            self.set_cursor(Cursor::ResizeNwse);
            if self.input.pressed {
                self.mem.resize_req = true;
            }
        }
    }

    /// O Tab entre os campos de texto: com um campo em foco, vai para o próximo (Shift+Tab,
    /// o anterior), dando a volta; sem nenhum em foco, o Tab vai para o primeiro. Um campo
    /// de várias linhas (que usa o Tab para inserir tabulação) fica de fora.
    fn tab_focus(&mut self) {
        let order = std::mem::take(&mut self.mem.focus_order);
        let dir = match self.mem.tab_req.take() {
            Some(d) => d,
            None if self.mem.focus.is_none() && self.input.active && !self.blocked() => match self.input.keys.iter().find(|k| k.key == Key::Tab && (k.combo == "Tab" || k.combo == "Shift+Tab")) {
                Some(k) => if k.combo == "Shift+Tab" { -1 } else { 1 },
                None => return,
            },
            None => return,
        };
        if order.is_empty() {
            return;
        }
        let n = order.len() as i32;
        let next = match self.mem.focus.and_then(|f| order.iter().position(|x| *x == f)) {
            Some(i) => order[(i as i32 + dir).rem_euclid(n) as usize],
            None if dir > 0 => order[0],
            None => order[order.len() - 1],
        };
        self.mem.focus = Some(next);
        self.mem.focus_enter = Some(next);
        self.mem.wake_after = Some(std::time::Duration::ZERO);
    }

    pub(crate) fn finish(mut self) -> (bool, bool) {
        self.tab_focus();
        // Pop-up aberto: os itens acendem pela posição do mouse.
        let sensitive = self.ptr_used.get() || self.mem.popup.as_ref().is_some_and(|p| p.native != Some(true)) || self.mem.capture.is_some();
        self.mem.pointer_sensitive = sensitive;
        self.mem.hover_rects = std::mem::take(&mut *self.hover_log.borrow_mut());
        if self.resizable {
            self.resize_grip();
        }
        // A dica: depois de meio segundo parado na área, um balão embaixo dela.
        if !std::mem::take(&mut self.mem.tip_seen) || self.mem.popup.is_some() {
            self.mem.tip = None;
        } else if let Some((text, r, since)) = self.mem.tip.clone() {
            let wait = std::time::Duration::from_millis(550);
            let el = since.elapsed();
            if el < wait {
                self.mem.wake_after = Some(self.mem.wake_after.map_or(wait - el, |w| w.min(wait - el)));
                self.mem.anim_full = true;
            } else {
                let px = 11.5;
                let tw = self.fonts.measure(&text, px, false).min(self.c.w - 16.0);
                let (bw, bh) = (tw + 14.0, 20.0);
                let x = r.x.clamp(4.0, (self.c.w - bw - 4.0).max(4.0));
                let y = if r.y + r.h + 4.0 + bh <= self.c.h - 2.0 { r.y + r.h + 4.0 } else { (r.y - bh - 4.0).max(2.0) };
                // Its own colors in each theme: the dark mode's swap lightened the text but
                // not the pale yellow, and the name came out white on yellow.
                let (fundo, borda, tinta) = if self.theme.dark { (rgba(58, 58, 62, 250), rgba(255, 255, 255, 60), rgba(236, 236, 238, 255)) } else { (rgba(255, 255, 220, 250), rgba(0, 0, 0, 90), rgba(20, 20, 20, 255)) };
                let remap = std::mem::replace(&mut self.c.dark_remap, false);
                self.c.fill(rrect(x + 1.0, y + 2.0, bw, bh, 4.0), &solid(rgba(0, 0, 0, 40)));
                self.c.fill(rrect(x, y, bw, bh, 4.0), &solid(fundo));
                self.c.stroke(rrect(x + 0.5, y + 0.5, bw - 1.0, bh - 1.0, 4.0), &solid(borda), 1.0);
                let t = self.fonts.ellipsize(&text, px, false, self.c.w - 16.0);
                self.fonts.draw(self.c, &t, x + 7.0, y + 14.5, px, false, tinta);
                self.c.dark_remap = remap;
            }
        }
        if let Some(mut p) = self.mem.popup.take() {
            match p.native {
                // A plataforma abre a superfície própria logo depois deste quadro.
                None if self.mem.native_popups => {
                    p.fresh = false;
                    self.mem.popup = Some(p);
                }
                // Aberta na superfície própria: um clique na janela (fora dela) fecha
                // sem mudar nada; a plataforma some com a superfície.
                Some(true) => {
                    if self.input.pressed || self.input.right_pressed {
                        self.redraw = true;
                    } else {
                        self.mem.popup = Some(p);
                    }
                }
                _ => self.popup_in_window(p),
            }
        }
        if self.input.released {
            self.mem.active = None;
        }
        // Libera superfícies de recorte que não apareceram neste quadro.
        let used = std::mem::take(&mut self.mem.scratch_used);
        self.mem.scratch.retain(|k, _| used.contains(k));
        let used = std::mem::take(&mut self.mem.layers_used);
        self.mem.layers.retain(|k, _| used.contains(k));
        let usadas = std::mem::take(&mut self.mem.linhas_usadas);
        self.mem.linhas.retain(|k, _| usadas.contains(k));
        (self.redraw, self.close)
    }

    /// A lista suspensa desenhada dentro da janela (reserva: sem superfície própria).
    fn popup_in_window(&mut self, mut p: PopupState) {
        let r = p.rect;
        let fresh = std::mem::replace(&mut p.fresh, false);
        let item_h = 20.0;
        let hover = if r.contains(self.ipos()) { Some(((self.ipos().1 - r.y - 4.0) / item_h).floor() as isize) } else { None };
        let mut keep = true;
        if !fresh && (self.input.released || self.input.pressed) {
            if let Some(h) = hover {
                if self.input.released {
                    // Na margem (fora dos itens) só fecha, sem mudar o valor.
                    if h >= 0 && (h as usize) < p.items.len() {
                        self.mem.popup_choice = Some((p.id, h as usize));
                    }
                    keep = false;
                    self.redraw = true;
                }
            } else if self.input.pressed {
                keep = false;
                self.redraw = true;
            }
        }
        if keep {
            let hot = hover.filter(|h| *h >= 0).map(|h| h as usize);
            draw_popup_list(self.c, self.fonts, self.theme, r, &p.items, p.selected, hot, 0.0, (false, false));
            self.mem.popup = Some(p);
        }
    }
}

/// "Super+Return" → "Super + Enter" (mais legível).
pub fn pretty_combo(s: &str) -> String {
    s.split('+')
        .map(|p| match p {
            "Return" => "Enter",
            "BackSpace" => "Backspace",
            "Comma" | "comma" => ",",
            "Up" => "↑",
            "Down" => "↓",
            "Left" => "←",
            "Right" => "→",
            "Print" => "Print Screen",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// O app fala com o Glove (barra de menu global): os menus de contexto podem ser soltos.
pub fn native_menus() -> bool {
    glove_menu_socket().is_some()
}

/// The socket of the menus of the Glove (the global menu bar, the context menus, the
/// clipboard that outlives the app). The Glove passes `GLOVE_MENU_SOCKET` to the apps it
/// opens; an app opened from another terminal, with only the `WAYLAND_DISPLAY` of the Glove,
/// finds the socket by the name the Glove gives it next to its Wayland socket
/// (`$XDG_RUNTIME_DIR/glove-menus-<WAYLAND_DISPLAY>`). Without either, `None`.
pub fn glove_menu_socket() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("GLOVE_MENU_SOCKET").filter(|p| !p.is_empty()) {
        return Some(p.into());
    }
    let path = menu_socket_beside(std::env::var_os("XDG_RUNTIME_DIR")?.as_ref(), &std::env::var_os("WAYLAND_DISPLAY")?)?;
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata(&path).ok().filter(|m| m.file_type().is_socket()).map(|_| path)
}

/// `$XDG_RUNTIME_DIR/glove-menus-<name of the Wayland socket>` (the `WAYLAND_DISPLAY` can be a
/// name or a whole path).
fn menu_socket_beside(runtime: &std::path::Path, wayland: &std::ffi::OsStr) -> Option<std::path::PathBuf> {
    let name = std::path::Path::new(wayland).file_name()?.to_string_lossy().into_owned();
    if name.is_empty() {
        return None;
    }
    Some(runtime.join(format!("glove-menus-{name}")))
}

#[cfg(test)]
mod wheel_tests {
    use super::{Input, Rect};

    /// The wheel steps reach whoever is under the pointer, once per frame.
    #[test]
    fn wheel_steps_over_a_rect() {
        let mut input = Input { inside: true, pos: (50.0, 50.0), wheel_steps: (2.0, -0.5), scroll: 30.0, ..Default::default() };
        let r = Rect::new(0.0, 0.0, 100.0, 100.0);
        if let (Some(fonts), Some(mut canvas)) = (glove_paint::Fonts::load_system(), glove_paint::draw::Canvas::new(100.0, 100.0, 1.0)) {
            let theme = crate::platform::theme_from_config();
            let mut mem = super::Memory::default();
            let ui = super::Ui::new(&mut canvas, &theme, &fonts, &fonts, false, &input, &mut mem);
            assert_eq!(ui.wheel_steps_in(r), (-0.5, 2.0));
            assert_eq!(ui.wheel_steps_in(Rect::new(200.0, 0.0, 10.0, 10.0)), (0.0, 0.0));
        }
        input.end_frame();
        assert_eq!(input.wheel_steps, (0.0, 0.0));
    }
}

#[cfg(test)]
mod toggle_label_tests {
    use super::Input;

    /// The choice of a list comes once: the pass that takes it asks for another, which shows
    /// what the app has now (the noted frame and the painted one were different).
    #[test]
    fn a_choice_of_a_list_asks_for_another_pass() {
        let input = Input::default();
        let (Some(fonts), Some(mut canvas)) = (glove_paint::Fonts::load_system(), glove_paint::draw::Canvas::new(400.0, 300.0, 1.0)) else { return };
        let theme = crate::platform::theme_from_config();
        let mut mem = super::Memory::default();
        let names = ["A".to_string(), "B".to_string()];
        let mut pass = |chosen: Option<usize>| {
            let mut ui = super::Ui::new(&mut canvas, &theme, &fonts, &fonts, false, &input, &mut mem);
            if let Some(i) = chosen {
                let id = ui.next_id();
                ui.counter -= 1;
                ui.mem.popup_choice = Some((id, i));
            }
            let mut k = 0;
            let changed = ui.popup(&mut k, &names, 150.0);
            (changed, k, ui.redraw)
        };
        assert_eq!(pass(Some(1)), (true, 1, true));
        assert_eq!(pass(None), (false, 0, false));
    }

    /// A tab box keeps the height of its tallest tab: changing tabs moves nothing (the
    /// Quick Search panel shook, its window shrinking and growing back on each click). And
    /// content that grows with the room given keeps no room once the window is smaller.
    #[test]
    fn a_tab_box_keeps_one_height() {
        let input = Input::default();
        let (Some(fonts), Some(mut canvas)) = (glove_paint::Fonts::load_system(), glove_paint::draw::Canvas::new(400.0, 900.0, 1.0)) else { return };
        let theme = crate::platform::theme_from_config();
        let mut mem = super::Memory::default();
        // One frame: the box with tab `tab` showing content `content` tall, asked `asked`.
        let mut frame = |tab: usize, content: f32, asked: f32| {
            let mut ui = super::Ui::new(&mut canvas, &theme, &fonts, &fonts, false, &input, &mut mem);
            let mut t = tab;
            let y0 = ui.cursor().1;
            ui.tab_box(&mut t, &["A", "B"], asked, |ui| {
                ui.alloc(10.0, content);
            });
            ui.cursor().1 - y0
        };
        let tall = (0..3).map(|_| frame(0, 400.0, 200.0)).last().unwrap();
        assert!(tall > 400.0, "the tall tab fits: {tall}");
        assert_eq!(frame(1, 50.0, 200.0), tall, "the short tab keeps the height");
        assert_eq!(frame(0, 400.0, 200.0), tall);
        // The content grows with the room (a list in a bigger window), then the room goes.
        for _ in 0..3 {
            frame(0, 400.0 + 150.0, 200.0 + 150.0);
        }
        assert_eq!(frame(1, 50.0, 200.0), tall, "no room kept from the bigger window");
    }

    /// A check box whose text is wider than its area breaks into lines instead of going
    /// past the edge (Preferences ▸ Keyboard, 0.15.118).
    #[test]
    fn a_long_check_box_label_wraps() {
        let input = Input::default();
        if let (Some(fonts), Some(mut canvas)) = (glove_paint::Fonts::load_system(), glove_paint::draw::Canvas::new(300.0, 200.0, 1.0)) {
            let theme = crate::platform::theme_from_config();
            let mut mem = super::Memory::default();
            let mut ui = super::Ui::new(&mut canvas, &theme, &fonts, &fonts, false, &input, &mut mem);
            let max = ui.available_width();
            let (mut on, y0) = (false, ui.cursor().1);
            ui.checkbox(&mut on, "Short");
            let one = ui.cursor().1 - y0;
            let y1 = ui.cursor().1;
            ui.checkbox(&mut on, "A very long label that tells at length what this check box turns on or off in the system");
            assert!(ui.cursor().1 - y1 >= one + super::TOGGLE_LINE, "the long label takes more than one line");
            let (lines, r) = ui.toggle_label("A very long label that tells at length what this radio button chooses in the system");
            assert!(lines.len() > 1 && r.w <= max, "{} lines, {} wide in {max}", lines.len(), r.w);
        }
    }
}

#[cfg(test)]
mod menu_socket_tests {
    use super::menu_socket_beside;
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};

    #[test]
    fn the_menu_socket_beside_the_wayland_one() {
        let run = Path::new("/run/user/1000");
        assert_eq!(menu_socket_beside(run, OsStr::new("wayland-1")), Some(PathBuf::from("/run/user/1000/glove-menus-wayland-1")));
        // A whole path in WAYLAND_DISPLAY: the name of the socket counts.
        assert_eq!(menu_socket_beside(run, OsStr::new("/run/user/1000/wayland-2")), Some(PathBuf::from("/run/user/1000/glove-menus-wayland-2")));
        assert_eq!(menu_socket_beside(run, OsStr::new("")), None);
    }
}

#[cfg(test)]
mod column_drag_tests {
    use super::drag_column_widths;

    fn sum(w: &[f32]) -> f32 {
        w.iter().sum()
    }

    #[test]
    fn moves_only_the_two_neighbours() {
        let w = drag_column_widths(&[0.45, 0.25, 0.12, 0.18], &[120.0, 48.0, 48.0, 48.0], 1, 50.0, 1000.0);
        assert!((w[0] - 0.50).abs() < 1e-5 && (w[1] - 0.20).abs() < 1e-5);
        assert_eq!((w[2], w[3]), (0.12, 0.18));
        assert!((sum(&w) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn respects_the_minimums() {
        let mins = [120.0, 48.0, 48.0, 48.0];
        // Encolher o nome além de 120 pontos para em 120.
        let w = drag_column_widths(&[0.45, 0.25, 0.12, 0.18], &mins, 1, -900.0, 1000.0);
        assert!((w[0] * 1000.0 - 120.0).abs() < 1e-3);
        // Crescer até a vizinha ficar com 48.
        let w = drag_column_widths(&[0.45, 0.25, 0.12, 0.18], &mins, 2, 900.0, 1000.0);
        assert!((w[2] * 1000.0 - 48.0).abs() < 1e-3);
        assert!((sum(&w) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn bad_divider_changes_nothing() {
        let s = [0.5, 0.5];
        assert_eq!(drag_column_widths(&s, &[48.0, 48.0], 0, 10.0, 500.0), s.to_vec());
        assert_eq!(drag_column_widths(&s, &[48.0, 48.0], 2, 10.0, 500.0), s.to_vec());
    }
}

#[cfg(test)]
mod turned_tests {
    use super::*;
    use glove_paint::draw::Turn;

    #[test]
    fn clicks_on_a_turned_rectangle() {
        // 100 × 20 around (50, 10), turned a quarter: 20 × 100.
        let r = Rect::new(0.0, 0.0, 100.0, 20.0);
        for (deg, pos, want) in [
            (0.0, (95.0, 10.0), true),
            (90.0, (95.0, 10.0), false),
            (90.0, (50.0, 55.0), true),
            // A corner of the box around it, outside the turned one.
            (45.0, (20.0, 40.0), false),
            (45.0, (80.0, 40.0), true),
        ] {
            let mut mem = Memory::default();
            let mut got = (false, false);
            for (pressed, released) in [(true, false), (false, true)] {
                let input = Input { inside: true, pos, pressed, released, down: pressed, ..Default::default() };
                let drawn = headless_gpu_frame(glove_paint::Variant::Moderno, 200.0, 200.0, 1.0, &input, &mut mem, |ui| {
                    let a = ui.hit_turned(r, Turn::new(deg, 50.0, 10.0));
                    got = (a.hover, a.clicked);
                });
                if drawn.is_none() {
                    return;
                }
            }
            assert_eq!(got, (want, want), "{deg}° at {pos:?}");
        }
    }
}
