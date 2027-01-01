//! The code editor view ([`Ui::code_view`]) over a [`CodeDoc`]: only the rows on screen are
//! drawn each frame, as rectangles and letters the GPU takes as they are; the font is
//! monospaced, so a column is a fixed width and nothing is measured per letter.
//!
//! The view shows the document as rows: a line is one row, or several when the soft wrap breaks
//! it, and the lines inside a fold have none. Over that: the indent guides, the bracket that pairs
//! with the one at the cursor, the headers of the blocks the top line is in (sticky scroll), the
//! fold arrows in the gutter and the minimap.

use super::*;
use crate::code::{CodeDoc, Sel};
use glove_paint::font::Fonts;

/// Colors of the editor.
#[derive(Clone, Copy, Debug)]
pub struct CodeColors {
    pub bg: Color,
    pub fg: Color,
    pub gutter_bg: Color,
    pub gutter_fg: Color,
    pub gutter_current: Color,
    pub current_line: Color,
    pub selection: Color,
    pub selection_inactive: Color,
    pub cursor: Color,
    pub whitespace: Color,
    /// The other places of the word under the cursor.
    pub match_bg: Color,
    /// The indent guides, and the one of the cursor's block.
    pub guide: Color,
    pub guide_active: Color,
    /// The box around the bracket that pairs with the one at the cursor.
    pub bracket: Color,
    /// The headers of the sticky scroll, and the minimap's slider.
    pub sticky_bg: Color,
    pub slider: Color,
    /// Ctrl over a name that goes to its definition: a soft background and the underline.
    pub link_bg: Color,
    pub link: Color,
}

impl CodeColors {
    pub fn light() -> Self {
        Self {
            bg: rgba(255, 255, 255, 255),
            fg: rgba(36, 41, 47, 255),
            gutter_bg: rgba(255, 255, 255, 255),
            gutter_fg: rgba(160, 164, 170, 255),
            gutter_current: rgba(36, 41, 47, 255),
            current_line: rgba(242, 245, 250, 255),
            selection: rgba(173, 214, 255, 255),
            selection_inactive: rgba(224, 228, 234, 255),
            cursor: rgba(30, 30, 30, 255),
            whitespace: rgba(200, 204, 210, 255),
            match_bg: rgba(225, 232, 240, 255),
            guide: rgba(228, 230, 234, 255),
            guide_active: rgba(170, 174, 182, 255),
            bracket: rgba(150, 156, 166, 255),
            sticky_bg: rgba(250, 250, 252, 255),
            slider: rgba(100, 110, 130, 40),
            link_bg: rgba(0, 110, 230, 46),
            link: rgba(0, 102, 214, 255),
        }
    }
    pub fn dark() -> Self {
        Self {
            bg: rgba(30, 31, 34, 255),
            fg: rgba(212, 214, 218, 255),
            gutter_bg: rgba(30, 31, 34, 255),
            gutter_fg: rgba(98, 102, 110, 255),
            gutter_current: rgba(206, 208, 214, 255),
            current_line: rgba(38, 40, 44, 255),
            selection: rgba(38, 79, 120, 255),
            selection_inactive: rgba(58, 61, 66, 255),
            cursor: rgba(230, 230, 230, 255),
            whitespace: rgba(70, 73, 80, 255),
            match_bg: rgba(52, 56, 62, 255),
            guide: rgba(48, 50, 55, 255),
            guide_active: rgba(96, 100, 108, 255),
            bracket: rgba(120, 126, 136, 255),
            sticky_bg: rgba(34, 35, 39, 255),
            slider: rgba(200, 210, 230, 34),
            link_bg: rgba(90, 160, 255, 60),
            link: rgba(110, 175, 255, 255),
        }
    }
}

/// How the editor looks.
pub struct CodeLook<'f> {
    /// A monospaced font.
    pub font: &'f Fonts,
    pub px: f32,
    /// Line height as a factor of `px`.
    pub line_height: f32,
    pub colors: CodeColors,
    pub line_numbers: bool,
    pub highlight_line: bool,
    pub show_whitespace: bool,
    /// The cursor is drawn (the app blinks it by turning this off and on).
    pub cursor_on: bool,
    /// Columns where a thin ruler is drawn.
    pub rulers: Vec<usize>,
    pub indent_guides: bool,
    /// Soft wrap: None off, Some(0) at the width of the view, Some(n) at the column n (or the
    /// width, when narrower).
    pub wrap: Option<usize>,
    pub minimap: bool,
    pub sticky_scroll: bool,
    /// The fold arrows in the gutter (the folds work by command without them).
    pub folding: bool,
    pub bracket_match: bool,
}

/// Underline style of a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Underline {
    Wavy,
    Straight,
    Dotted,
}

/// What the app adds to one line: colors, underlines, a background, the text at the end
/// of the line and a mark in the gutter. Ranges are char offsets inside the line.
#[derive(Clone, Debug, Default)]
pub struct LineStyle {
    pub colors: Vec<(usize, usize, Color)>,
    /// Bold ranges (keywords in some themes).
    pub bold: Vec<(usize, usize)>,
    pub backgrounds: Vec<(usize, usize, Color)>,
    pub underlines: Vec<(usize, usize, Color, Underline)>,
    /// A background for the whole line (a diff, a breakpoint…).
    pub line_bg: Option<Color>,
    /// Faint text after the end of the line (a diagnostic, the blame), right-aligned when
    /// `eol_right`.
    pub eol: Option<(String, Color)>,
    pub eol_right: bool,
    /// A colored bar at the edge of the gutter (Git changes, a bookmark).
    pub gutter_mark: Option<Color>,
}

/// Gives the style of each line drawn (only the lines on screen are asked for).
pub trait Decorate {
    fn style(&mut self, doc: &CodeDoc, line: usize) -> LineStyle;
}

/// No decoration.
pub struct Plain;
impl Decorate for Plain {
    fn style(&mut self, _: &CodeDoc, _: usize) -> LineStyle {
        LineStyle::default()
    }
}

/// One row on screen: a line, or the part `a..b` (chars) of it the wrap gave this row, with the
/// indent (cells) the wrapped rows of the line get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    line: usize,
    a: usize,
    b: usize,
    indent: usize,
    /// A phantom row (not of the text): the index of its line in `DisplayMap::phantom`.
    virt: u32,
}

const REAL: u32 = u32::MAX;

/// Lines shown in the view that are not of the text (the lines the agent or Git took out):
/// drawn before the line `before` (the last line's end when it is past it), with their own
/// colors; the cursor and the clicks go past them.
#[derive(Clone, Debug, PartialEq)]
pub struct Phantom {
    pub before: usize,
    pub lines: Vec<String>,
    pub bg: Color,
    pub fg: Color,
}

/// The rows of the document as last built (rebuilt when the text, the wrap or the folds change).
#[derive(Clone, Debug, Default)]
struct DisplayMap {
    key: (u64, usize, u64, usize, usize, u64),
    /// The phantom lines: (text, background, color).
    phantom: Vec<(String, Color, Color)>,
    /// Empty: one row per line (no wrap and no folds).
    rows: Vec<Row>,
    identity: bool,
    lines: usize,
}

impl DisplayMap {
    fn build(doc: &CodeDoc, wrap: usize, folds: &[(usize, usize)], phantoms: &[Phantom]) -> Self {
        let lines = doc.lines();
        if wrap == 0 && folds.is_empty() && phantoms.is_empty() {
            return Self { rows: Vec::new(), identity: true, lines, ..Default::default() };
        }
        let mut rows = Vec::with_capacity(lines);
        let mut phantom = Vec::new();
        let mut ph: Vec<&Phantom> = phantoms.iter().collect();
        ph.sort_by_key(|p| p.before);
        let mut pi = 0;
        let last = lines.saturating_sub(1);
        let put = |rows: &mut Vec<Row>, phantom: &mut Vec<(String, Color, Color)>, p: &Phantom, line: usize| {
            for t in &p.lines {
                rows.push(Row { line, a: 0, b: 0, indent: 0, virt: phantom.len() as u32 });
                phantom.push((t.clone(), p.bg, p.fg));
            }
        };
        let mut fi = 0;
        let mut l = 0;
        let tab = doc.tab_size.max(1);
        while l < lines {
            // The phantoms before this line (those of hidden lines are not shown).
            while pi < ph.len() && ph[pi].before < l {
                pi += 1;
            }
            while pi < ph.len() && ph[pi].before == l {
                put(&mut rows, &mut phantom, ph[pi], l);
                pi += 1;
            }
            if wrap == 0 {
                rows.push(Row { line: l, a: 0, b: usize::MAX, indent: 0, virt: REAL });
            } else {
                let chars: Vec<char> = doc.rope().slice(doc.line_start(l)..doc.line_end(l)).chars().collect();
                let cells = cells_of(&chars, tab);
                let total = *cells.last().unwrap_or(&0);
                if total <= wrap {
                    rows.push(Row { line: l, a: 0, b: chars.len(), indent: 0, virt: REAL });
                } else {
                    let lead = chars.iter().take_while(|c| **c == ' ' || **c == '\t').count();
                    let cont = if cells[lead] * 2 < wrap { cells[lead] } else { 0 };
                    let mut start = 0;
                    while start < chars.len() {
                        let width = if start == 0 { wrap } else { wrap - cont };
                        let mut end = start + 1;
                        while end < chars.len() && cells[end + 1] - cells[start] <= width {
                            end += 1;
                        }
                        if end < chars.len() {
                            // Break after the last space of the row, when there is one.
                            if let Some(k) = (start + 1..end).rev().find(|&k| chars[k - 1] == ' ' && chars[k] != ' ') {
                                end = k;
                            }
                        }
                        rows.push(Row { line: l, a: start, b: end, indent: if start == 0 { 0 } else { cont }, virt: REAL });
                        start = end;
                    }
                }
            }
            // The lines of a fold are skipped.
            while fi < folds.len() && folds[fi].0 < l {
                fi += 1;
            }
            if fi < folds.len() && folds[fi].0 == l {
                let mut end = folds[fi].1;
                // Folds inside this one end with it.
                while fi < folds.len() && folds[fi].0 <= end {
                    end = end.max(folds[fi].1);
                    fi += 1;
                }
                l = end + 1;
            } else {
                l += 1;
            }
        }
        // After the last line.
        for p in &ph[pi..] {
            if p.before >= lines {
                put(&mut rows, &mut phantom, p, last);
            }
        }
        Self { rows, identity: false, lines, phantom, ..Default::default() }
    }

    fn len(&self) -> usize {
        if self.identity {
            self.lines
        } else {
            self.rows.len().max(1)
        }
    }

    fn row(&self, i: usize) -> Row {
        if self.identity {
            Row { line: i.min(self.lines.saturating_sub(1)), a: 0, b: usize::MAX, indent: 0, virt: REAL }
        } else {
            self.rows.get(i).copied().unwrap_or(Row { line: 0, a: 0, b: usize::MAX, indent: 0, virt: REAL })
        }
    }

    /// The first row of a line (the header's, for a hidden line).
    fn first_row_of_line(&self, line: usize) -> usize {
        if self.identity {
            return line.min(self.lines.saturating_sub(1));
        }
        let mut i = self.rows.partition_point(|r| r.line < line);
        // The phantoms before the line are not it.
        while i < self.rows.len() && self.rows[i].line == line && self.rows[i].virt != REAL {
            i += 1;
        }
        if i < self.rows.len() && self.rows[i].line == line {
            i
        } else {
            // Hidden: the row before (the end of the fold's header).
            let mut j = i.saturating_sub(1);
            let l = self.rows.get(j).map_or(0, |r| r.line);
            while j > 0 && self.rows[j - 1].line == l {
                j -= 1;
            }
            j
        }
    }

    /// The row a position is drawn on.
    fn row_of(&self, doc: &CodeDoc, pos: usize) -> usize {
        let line = doc.line_of(pos);
        if self.identity {
            return line;
        }
        let first = self.first_row_of_line(line);
        if self.rows.get(first).is_none_or(|r| r.line != line) {
            return first;
        }
        let col = pos - doc.line_start(line);
        let mut i = first;
        while i + 1 < self.rows.len() && self.rows[i + 1].line == line && self.rows[i + 1].virt == REAL && self.rows[i + 1].a <= col {
            i += 1;
        }
        i
    }

    /// Whether the row is the last of its line.
    fn is_last(&self, i: usize) -> bool {
        self.identity || self.rows.get(i + 1).is_none_or(|r| r.line != self.rows[i].line || r.virt != REAL)
    }
}

/// The cell where each char starts, and one more for the end (tabs expanded).
fn cells_of(chars: &[char], tab: usize) -> Vec<usize> {
    let mut cells = Vec::with_capacity(chars.len() + 1);
    let mut col = 0usize;
    for &ch in chars {
        cells.push(col);
        col = if ch == '\t' { (col / tab + 1) * tab } else { col + 1 };
    }
    cells.push(col);
    cells
}

/// What each view of a document keeps between frames (two views of the same file scroll
/// apart).
#[derive(Clone, Debug, Default)]
pub struct CodeViewState {
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// The widest line seen so far (columns), for the horizontal scroll.
    pub max_cols: usize,
    drag: Option<Drag>,
    /// The scroll target of a smooth scroll (pixels).
    target_y: Option<f32>,
    /// Asks the view to take the keyboard (after a tab switch, a closed search box).
    pub take_focus: bool,
    /// Another part of the app has the keyboard (a terminal panel): the view is drawn and
    /// takes the mouse, but not the keys nor the typing.
    pub inactive: bool,
    /// Without the keyboard, the cursor is still drawn, dimmer and still (a view beside the
    /// focused one, in a split: where the typing would go when it is clicked).
    pub idle_caret: bool,
    map: DisplayMap,
    /// The lines that are not of the text, shown among its lines (`Phantom`); `phantom_key`
    /// says when they changed.
    pub phantoms: Vec<Phantom>,
    pub phantom_key: u64,
    /// A line to put in the middle of the view on the next frame.
    center: Option<usize>,
    /// A line to put at the top of the view on the next frame.
    top: Option<usize>,
    /// The name under Ctrl+mouse this frame (drawn as a link).
    link: Option<(usize, usize)>,
    /// A zoom asked for at this height of the view (`zoom_at`): the text under it stays there.
    zoom_y: Option<f32>,
    /// The height of a row in the last frame (where the zoom is measured from).
    last_lh: f32,
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    /// Extending the primary selection (by chars, words or lines).
    Text(u8),
    /// Shift+Alt+drag: a column selection from (line, col).
    Column(usize, usize),
    Gutter(usize),
    /// Dragging the minimap's slider: the grab offset in rows.
    Minimap(f32),
}

/// What happened in the view this frame.
#[derive(Clone, Debug, Default)]
pub struct CodeResponse {
    /// The text changed.
    pub changed: bool,
    /// The cursors or the selection moved.
    pub moved: bool,
    pub focused: bool,
    /// Ctrl+click on a position (go to the definition).
    pub ctrl_click: Option<usize>,
    /// The name under the mouse with Ctrl held (chars): the app may go to its definition.
    pub ctrl_hover: Option<(usize, usize)>,
    /// The position under the mouse (for the hover of a language server).
    pub hover: Option<usize>,
    /// Where the primary cursor is drawn: the top left of its cell, in window coordinates.
    pub cursor_xy: (f32, f32),
    pub line_h: f32,
    pub char_w: f32,
    /// The first and last line on screen.
    pub visible: (usize, usize),
    /// The y of each line on screen (of its first row), for what the app draws in the gutter.
    pub line_y: Vec<(usize, f32)>,
    /// The top of each block of phantom lines drawn (the line it is before, y).
    pub phantom_y: Vec<(usize, f32)>,
    /// Typed text this frame (for the completion to follow).
    pub typed: String,
    /// Where the text at the end of each line was drawn (window coordinates), for the app to
    /// take its clicks (a code lens).
    pub eol_rects: Vec<(usize, Rect)>,
    /// The text pasted this frame with one cursor (chars, from–to): for the app to format it.
    pub pasted: Option<(usize, usize)>,
}

impl CodeViewState {
    /// The size of the letter is about to change (Ctrl with the wheel): the line under `y`
    /// (from the top of the view) stays at that height on the screen, as in a zoom around the
    /// mouse pointer.
    pub fn zoom_at(&mut self, y: f32) {
        self.zoom_y = Some(y.max(0.0));
    }

    /// The scroll that keeps `line` in view, with a few lines of margin.
    pub fn reveal_line(&mut self, line: usize, lh: f32, view_h: f32) {
        let row = self.map.first_row_of_line(line);
        self.reveal_row(row, lh, view_h);
    }
    fn reveal_row(&mut self, row: usize, lh: f32, view_h: f32) {
        let y = row as f32 * lh;
        let margin = (3.0 * lh).min(view_h / 3.0);
        if y < self.scroll_y + margin {
            self.scroll_y = (y - margin).max(0.0);
        } else if y + lh > self.scroll_y + view_h - margin {
            self.scroll_y = y + lh - view_h + margin;
        }
    }
    /// Puts `line` in the middle of the view (go to line, go to definition).
    pub fn center_line(&mut self, line: usize, lh: f32, view_h: f32) {
        self.scroll_y = (self.map.first_row_of_line(line) as f32 * lh - view_h / 2.0 + lh).max(0.0);
        self.center = Some(line);
    }
    /// Puts `line` at the top of the view.
    pub fn top_line(&mut self, line: usize) {
        self.top = Some(line);
    }
}

const GUTTER_PAD: f32 = 10.0;
const TEXT_PAD: f32 = 6.0;
const FOLD_W: f32 = 14.0;
const MINIMAP_W: f32 = 84.0;
/// Height of a row in the minimap.
const MM_ROW: f32 = 2.0;
const STICKY_MAX: usize = 5;

impl Ui<'_> {
    /// The code editor over `doc` in `r`. `skip` says which keys the app already took this
    /// frame (its shortcuts, the completion list): the view leaves them alone.
    pub fn code_view(&mut self, doc: &mut CodeDoc, st: &mut CodeViewState, look: &CodeLook, deco: &mut dyn Decorate, skip: &dyn Fn(&KeyPress) -> bool, r: Rect) -> CodeResponse {
        let id = self.next_id();
        let mut resp = CodeResponse::default();
        let font = look.font;
        let px = look.px;
        let (cw, ascent) = font.mono_metrics(px);
        let cw = cw.max(1.0);
        let lh = (px * look.line_height).round().max(px + 2.0);
        resp.line_h = lh;
        resp.char_w = cw;
        let digits = doc.lines().to_string().len().max(3) as f32;
        let numbers_w = if look.line_numbers { (digits * cw + 2.0 * GUTTER_PAD).round() } else { GUTTER_PAD };
        let fold_w = if look.folding { FOLD_W } else { 0.0 };
        let gutter_w = numbers_w + fold_w;
        let sb = SCROLLBAR_W;
        let mm_w = if look.minimap && r.w > 420.0 { MINIMAP_W } else { 0.0 };
        let text_r = Rect::new(r.x + gutter_w, r.y, (r.w - gutter_w - sb - mm_w).max(10.0), r.h);
        let mm_r = Rect::new(text_r.x + text_r.w, r.y, mm_w, r.h);
        let tab = doc.tab_size.max(1);

        // The rows: rebuilt when the text, the wrap width or the folds change.
        doc.unfold_cursors();
        let wrap_cols = match look.wrap {
            None => 0,
            Some(n) => {
                let fit = (((text_r.w - 2.0 * TEXT_PAD) / cw).floor() as usize).saturating_sub(1).max(20);
                if n == 0 {
                    fit
                } else {
                    n.min(fit)
                }
            }
        };
        let wrap_cols = if doc.len() > 4_000_000 { 0 } else { wrap_cols };
        // The zoom around the pointer: the line under it and how far down in it, measured
        // with the rows as they were (before the new size wraps them again).
        let zoom_anchor = st.zoom_y.take().filter(|_| st.last_lh > 0.0 && st.map.len() > 0).map(|dy| {
            let rf = (dy + st.scroll_y) / st.last_lh;
            let ri = (rf.floor().max(0.0) as usize).min(st.map.len() - 1);
            let line = st.map.row(ri).line;
            (line, rf - st.map.first_row_of_line(line) as f32, dy)
        });
        let folds = doc.fold_lines();
        let fold_key = folds.iter().fold(folds.len() as u64, |h, &(a, b)| h.wrapping_mul(1_000_003).wrapping_add((a as u64) << 20 ^ b as u64));
        let key = (doc.version, wrap_cols, fold_key, tab, doc.lines(), if st.phantoms.is_empty() { 0 } else { st.phantom_key.max(1) });
        if st.map.key != key || (st.map.identity && st.map.lines != doc.lines()) {
            st.map = DisplayMap::build(doc, wrap_cols, &folds, &st.phantoms);
            st.map.key = key;
        }
        if wrap_cols > 0 {
            st.scroll_x = 0.0;
        }
        if let Some(l) = st.center.take() {
            st.scroll_y = (st.map.first_row_of_line(l) as f32 * lh - r.h / 2.0 + lh).max(0.0);
        }
        if let Some(l) = st.top.take() {
            st.scroll_y = st.map.first_row_of_line(l) as f32 * lh;
        }
        if let Some((line, within, dy)) = zoom_anchor {
            st.scroll_y = ((st.map.first_row_of_line(line) as f32 + within) * lh - dy).max(0.0);
            st.target_y = None;
        }
        st.last_lh = lh;
        let rows = st.map.len();
        let content_h = rows as f32 * lh + r.h - 2.0 * lh;
        let max_scroll_y = (content_h - r.h).max(0.0);

        if (self.mem.focus.is_none() || st.take_focus) && !self.blocked() && !st.inactive {
            self.mem.focus = Some(id);
            st.take_focus = false;
        }
        let before_version = doc.version;
        let before_sels: Vec<Sel> = doc.sels().to_vec();

        // A position on screen → (row, line, column in cells, char position).
        let hit = |st: &CodeViewState, doc: &CodeDoc, x: f32, y: f32| -> (usize, usize, usize, usize) {
            let ri = (((y - r.y + st.scroll_y) / lh).floor().max(0.0) as usize).min(st.map.len().saturating_sub(1));
            let row = st.map.row(ri);
            let line = row.line;
            let ls = doc.line_start(line);
            let le = doc.line_end(line);
            if row.virt != REAL {
                // A phantom: the start of the line it is before (the end of the last one).
                let p = if ri + 1 >= st.map.len() || st.map.row(ri + 1).line != line { le } else { ls };
                return (ri, line, 0, p);
            }
            let a = ls + row.a.min(le - ls);
            let seg_col = doc.col_of(a);
            let x_cells = ((x - text_r.x - TEXT_PAD + st.scroll_x) / cw).round().max(0.0) as usize;
            let col = seg_col + x_cells.saturating_sub(row.indent);
            let mut p = doc.pos_at_col(line, col);
            if !st.map.identity && row.b != usize::MAX {
                let b = ls + row.b.min(le - ls);
                let last = st.map.is_last(ri);
                let hi = if last || b <= a { b } else { b - 1 };
                p = p.clamp(a, hi.max(a));
            }
            (ri, line, col, p)
        };

        // The headers the top line is in (sticky scroll), with the scroll of this frame.
        let first_row = (st.scroll_y / lh).floor() as usize;
        let sticky: Vec<usize> = if look.sticky_scroll && st.scroll_y > 0.0 { sticky_headers(doc, &st.map, first_row) } else { Vec::new() };
        let sticky_h = sticky.len() as f32 * lh;

        // ---------------- Mouse ----------------
        let in_text = self.hovered(text_r);
        let gutter_r = Rect::new(r.x, r.y, gutter_w, r.h);
        let in_gutter = self.hovered(gutter_r);
        let in_mm = mm_w > 0.0 && self.hovered(mm_r);
        let in_sticky = !sticky.is_empty() && self.hovered(Rect::new(r.x, r.y, gutter_w + text_r.w, sticky_h));
        if in_text || in_gutter {
            self.set_cursor(if in_text && !in_sticky { Cursor::Text } else { Cursor::Arrow });
        }
        let mods = self.input.mods.clone();
        // The minimap: a click puts that place in the middle, dragging moves the slider.
        let view_rows = (r.h / lh).max(1.0);
        let mm_rows = (r.h / MM_ROW).floor().max(1.0);
        let mm_scroll = |st: &CodeViewState| -> f32 {
            let total = st.map.len() as f32;
            if total <= mm_rows {
                0.0
            } else {
                let first = st.scroll_y / lh;
                let max_first = (total - view_rows).max(1.0);
                (first / max_first).clamp(0.0, 1.0) * (total - mm_rows)
            }
        };
        if in_mm && self.input.pressed {
            self.mem.active = Some(id);
            let y = self.pos().1;
            let at = mm_scroll(st) + (y - r.y) / MM_ROW;
            let first = st.scroll_y / lh;
            if at >= first && at <= first + view_rows {
                st.drag = Some(Drag::Minimap(at - first));
            } else {
                st.scroll_y = ((at - view_rows / 2.0) * lh).clamp(0.0, max_scroll_y);
                st.drag = Some(Drag::Minimap(view_rows / 2.0));
            }
        } else if in_sticky && self.input.pressed {
            let k = (((self.pos().1 - r.y) / lh) as usize).min(sticky.len() - 1);
            let l = sticky[k];
            st.scroll_y = (st.map.first_row_of_line(l) as f32 * lh).clamp(0.0, max_scroll_y);
            let t = doc.line_text(l);
            let p = doc.line_start(l) + t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            doc.set_cursor(p, false);
            self.mem.focus = Some(id);
            st.drag = None;
            self.redraw = true;
        } else if (in_text || in_gutter) && self.input.pressed {
            self.mem.focus = Some(id);
            self.mem.active = Some(id);
            doc.break_undo();
            let (x, y) = self.pos();
            let (ri, line, col, p) = hit(st, doc, x, y);
            let row = st.map.row(ri);
            let in_fold_col = look.folding && in_gutter && x >= r.x + numbers_w;
            // A click on the "⋯" of a folded line opens it.
            let on_dots = in_text && doc.is_folded(line) && st.map.is_last(ri) && {
                let chars = doc.line_end(line) - doc.line_start(line);
                let cells = doc.col_of(doc.line_start(line) + chars);
                let seg = doc.col_of(doc.line_start(line) + row.a.min(chars));
                let dx = text_r.x + TEXT_PAD - st.scroll_x + ((cells - seg + row.indent) as f32 + 1.0) * cw;
                x >= dx && x <= dx + 3.0 * cw
            };
            if on_dots || (in_fold_col && row.a == 0 && (doc.is_folded(line) || doc.foldable(line))) {
                doc.toggle_fold(line);
                st.drag = None;
            } else if in_gutter {
                doc.select_line(p);
                st.drag = Some(Drag::Gutter(line));
            } else if mods.ctrl && !mods.alt && !mods.shift {
                resp.ctrl_click = Some(p);
                doc.set_cursor(p, false);
                st.drag = None;
            } else if mods.alt && mods.shift {
                doc.column_select((doc.line_of(doc.primary_sel().head), doc.col_of(doc.primary_sel().head)), (line, col));
                st.drag = Some(Drag::Column(doc.line_of(doc.primary_sel().anchor), doc.col_of(doc.primary_sel().anchor)));
            } else if self.input.clicks >= 3 {
                doc.select_line(p);
                st.drag = Some(Drag::Text(3));
            } else if self.input.clicks == 2 {
                doc.select_word(p);
                st.drag = Some(Drag::Text(2));
            } else if mods.alt {
                doc.toggle_cursor(p);
                st.drag = None;
            } else {
                doc.set_cursor(p, mods.shift);
                st.drag = Some(Drag::Text(1));
            }
        } else if self.mem.active == Some(id) && self.input.down && self.input.moved {
            let (x, y) = self.pos();
            if let Some(Drag::Minimap(off)) = st.drag {
                let at = mm_scroll(st) + (y - r.y) / MM_ROW;
                st.scroll_y = ((at - off) * lh).clamp(0.0, max_scroll_y);
                self.redraw = true;
            } else {
                // Dragging past the edges scrolls.
                if y < r.y {
                    st.scroll_y = (st.scroll_y - lh).max(0.0);
                    self.redraw = true;
                } else if y > r.y + r.h {
                    st.scroll_y = (st.scroll_y + lh).min(max_scroll_y);
                    self.redraw = true;
                }
                let (_, line, col, p) = hit(st, doc, x, y);
                let lines = doc.lines();
                match st.drag {
                    Some(Drag::Text(1)) => {
                        if doc.primary_sel().head != p {
                            doc.set_cursor(p, true);
                        }
                    }
                    Some(Drag::Text(2)) => {
                        let a = doc.primary_sel();
                        let (wa, wb) = doc.word_at(p);
                        let (s, e) = (a.start().min(wa), a.end().max(wb));
                        let (anchor, head) = if p < a.start() { (e, s) } else { (a.start(), e.max(wb)) };
                        doc.set_sels(vec![Sel::new(anchor, head)]);
                    }
                    Some(Drag::Text(_)) | Some(Drag::Gutter(_)) => {
                        let first = match st.drag {
                            Some(Drag::Gutter(l)) => l,
                            _ => doc.line_of(doc.primary_sel().start()),
                        };
                        let (a, b) = (first.min(line), first.max(line));
                        let end = if b + 1 < lines { doc.line_start(b + 1) } else { doc.len() };
                        let sel = if line < first { Sel::new(if first + 1 < lines { doc.line_start(first + 1) } else { doc.len() }, doc.line_start(a)) } else { Sel::new(doc.line_start(a), end) };
                        doc.set_sels(vec![sel]);
                    }
                    Some(Drag::Column(l0, c0)) => doc.column_select((l0, c0), (line, col)),
                    Some(Drag::Minimap(_)) | None => {}
                }
            }
        }
        if self.input.released && self.mem.active == Some(id) {
            st.drag = None;
        }
        if in_text && !in_sticky && !self.input.down {
            let (x, y) = self.pos();
            let (_, line, col, p) = hit(st, doc, x, y);
            if col <= doc.col_of(doc.line_end(line)) {
                resp.hover = Some(p);
                // Ctrl over a name: it is a link to its definition (the hand, a soft background).
                if mods.ctrl && !mods.alt && !mods.shift {
                    let name = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
                    if doc.char_at(p).is_some_and(name) {
                        let (a, b) = doc.word_at(p);
                        if a < b && doc.slice(a, b).chars().all(name) {
                            resp.ctrl_hover = Some((a, b));
                            self.set_cursor(Cursor::Hand);
                        }
                    }
                }
            }
        }
        st.link = resp.ctrl_hover;
        // Wheel and touchpad.
        if self.hovered(r) && !self.scroll_taken {
            if self.input.scroll != 0.0 {
                if mods.shift && wrap_cols == 0 {
                    st.scroll_x = (st.scroll_x + self.input.scroll).max(0.0);
                } else {
                    st.scroll_y = (st.scroll_y + self.input.scroll).clamp(0.0, max_scroll_y);
                    st.target_y = None;
                }
            }
            if self.input.scroll_x != 0.0 && wrap_cols == 0 {
                st.scroll_x = (st.scroll_x + self.input.scroll_x).max(0.0);
            }
        }

        // ---------------- Keyboard ----------------
        let focused = self.mem.focus == Some(id) && !self.keys_blocked() && !st.inactive;
        resp.focused = focused;
        let page = ((r.h / lh) as isize - 2).max(1);
        if focused {
            if let Some((pid, text)) = self.mem.paste_in.take() {
                if pid == id {
                    let one = doc.sels().len() == 1;
                    let from = doc.primary_sel().start();
                    doc.paste(&text);
                    if one {
                        resp.pasted = Some((from, doc.primary_sel().head));
                    }
                } else {
                    self.mem.paste_in = Some((pid, text));
                }
            }
            if !mods.alt || mods.ctrl {
                let typed: String = self.typed().chars().filter(|c| !c.is_control()).collect();
                if !typed.is_empty() {
                    for ch in typed.chars() {
                        doc.type_char(ch);
                    }
                    resp.typed = typed;
                }
            }
            let keys: Vec<KeyPress> = self.input.keys.clone();
            let by_rows = !st.map.identity;
            for k in &keys {
                if skip(k) {
                    continue;
                }
                let shift = k.combo.contains("Shift+");
                let ctrl = k.combo.starts_with("Ctrl+");
                let alt = k.combo.contains("Alt+");
                match k.combo.as_str() {
                    "Ctrl+A" => doc.select_all(),
                    "Ctrl+C" => {
                        self.mem.clip_out = Some(doc.copy());
                    }
                    "Ctrl+X" => {
                        self.mem.clip_out = Some(doc.cut());
                    }
                    "Ctrl+V" | "Shift+Insert" => self.mem.paste_req = Some(id),
                    "Ctrl+Z" => {
                        doc.undo();
                    }
                    "Ctrl+Shift+Z" | "Ctrl+Y" => {
                        doc.redo();
                    }
                    "Ctrl+L" => {
                        let p = doc.primary_sel();
                        let line = doc.line_of(p.end());
                        let end = if line + 1 < doc.lines() { doc.line_start(line + 1) } else { doc.len() };
                        let start = if p.is_empty() { doc.line_start(line) } else { p.start() };
                        let end = if !p.is_empty() && p.end() == doc.line_start(line) && line + 1 < doc.lines() { doc.line_start(line + 1) } else { end };
                        doc.set_sels(vec![Sel::new(start, end)]);
                    }
                    "Ctrl+Alt+Up" => doc.add_cursor_vertical(-1),
                    "Ctrl+Alt+Down" => doc.add_cursor_vertical(1),
                    "Ctrl+Up" => st.scroll_y = (st.scroll_y - lh).max(0.0),
                    "Ctrl+Down" => st.scroll_y = (st.scroll_y + lh).min(max_scroll_y),
                    "Escape" => {
                        if !doc.end_snippet() {
                            doc.single_cursor();
                        }
                    }
                    "Shift+Tab" | "Shift+ISO_Left_Tab" => {
                        if !doc.snippet_next(true) {
                            doc.indent_lines(false);
                        }
                    }
                    _ => match k.key {
                        Key::Backspace if !alt => doc.backspace(ctrl),
                        Key::Delete if !alt => doc.delete(ctrl),
                        Key::Enter if !ctrl && !alt => doc.newline(),
                        Key::Tab if !ctrl && !alt => {
                            if shift {
                                if !doc.snippet_next(true) {
                                    doc.indent_lines(false)
                                }
                            } else {
                                doc.tab()
                            }
                        }
                        Key::Left if !alt => doc.left(shift, ctrl),
                        Key::Right if !alt => doc.right(shift, ctrl),
                        Key::Up if !alt && !ctrl => move_rows(doc, &st.map, by_rows, shift, -1),
                        Key::Down if !alt && !ctrl => move_rows(doc, &st.map, by_rows, shift, 1),
                        Key::PageUp if !alt => {
                            move_rows(doc, &st.map, by_rows, shift, -page);
                            st.scroll_y = (st.scroll_y - page as f32 * lh).max(0.0);
                        }
                        Key::PageDown if !alt => {
                            move_rows(doc, &st.map, by_rows, shift, page);
                            st.scroll_y = (st.scroll_y + page as f32 * lh).min(max_scroll_y);
                        }
                        Key::Home if !alt => doc.home(shift, ctrl),
                        Key::End if !alt => doc.end(shift, ctrl),
                        _ => {}
                    },
                }
            }
        }
        resp.changed = doc.version != before_version;
        resp.moved = resp.changed || doc.sels() != before_sels.as_slice();
        if resp.moved {
            doc.reveal = true;
            doc.snippet_check();
            // The cursors before a move, for Ctrl+U (not each step of a drag).
            let dragging = self.input.down && !self.input.pressed;
            if !resp.changed && !dragging {
                doc.remember_cursors(before_sels.clone());
            }
        }
        // The text changed: the rows again before drawing.
        doc.unfold_cursors();
        let folds = doc.fold_lines();
        let fold_key = folds.iter().fold(folds.len() as u64, |h, &(a, b)| h.wrapping_mul(1_000_003).wrapping_add((a as u64) << 20 ^ b as u64));
        let key = (doc.version, wrap_cols, fold_key, tab, doc.lines(), if st.phantoms.is_empty() { 0 } else { st.phantom_key.max(1) });
        if st.map.key != key {
            st.map = DisplayMap::build(doc, wrap_cols, &folds, &st.phantoms);
            st.map.key = key;
        }
        if doc.reveal {
            doc.reveal = false;
            let p = doc.primary_sel().head;
            let row = st.map.row_of(doc, p);
            st.reveal_row(row, lh, r.h);
            if wrap_cols == 0 {
                let cx = doc.col_of(p) as f32 * cw;
                let vis = text_r.w - 2.0 * TEXT_PAD - 2.0 * cw;
                if cx < st.scroll_x {
                    st.scroll_x = (cx - 4.0 * cw).max(0.0);
                } else if cx > st.scroll_x + vis {
                    st.scroll_x = cx - vis + 4.0 * cw;
                }
            }
        }
        let rows = st.map.len();
        let content_h = rows as f32 * lh + r.h - 2.0 * lh;
        let max_scroll_y = (content_h - r.h).max(0.0);
        st.scroll_y = st.scroll_y.clamp(0.0, max_scroll_y);

        // Scroll bars.
        let content_w = (st.max_cols as f32 + 4.0) * cw + 2.0 * TEXT_PAD;
        self.vscrollbar(id ^ 0x5c, Rect::new(r.x + r.w - sb, r.y, sb, r.h), &mut st.scroll_y, content_h.max(r.h), r.h, lh);
        let max_x = (content_w - text_r.w).max(0.0);
        st.scroll_x = st.scroll_x.clamp(0.0, max_x.max(st.scroll_x.min(max_x)));

        // ---------------- Drawing ----------------
        let c = &look.colors;
        let old_clip = self.clip_to(r);
        self.c.fill_rect(r.x, r.y, r.w - sb, r.h, &solid(c.bg));
        if c.gutter_bg != c.bg {
            self.c.fill_rect(r.x, r.y, gutter_w, r.h, &solid(c.gutter_bg));
        }
        // The rows stop where the text does: a long line went on under the minimap and the
        // scrollbar (which has no background of its own), up to the edge of the editor.
        let rows_clip = self.clip_to(Rect::new(r.x, r.y, gutter_w + text_r.w, r.h));
        let first = (st.scroll_y / lh).floor() as usize;
        let count = (r.h / lh).ceil() as usize + 1;
        let last = (first + count).min(rows);
        let primary = doc.primary_sel();
        let cur_line = doc.line_of(primary.head);
        let cur_row = st.map.row_of(doc, primary.head);
        let sel_color = if focused { c.selection } else { c.selection_inactive };
        let x0 = text_r.x + TEXT_PAD - st.scroll_x;
        let first_col = (st.scroll_x / cw).floor() as usize;
        let cols_on_screen = (text_r.w / cw).ceil() as usize + 2;
        let gutter_hover = in_gutter || in_text && self.pos().0 < text_r.x + 2.0 * cw;
        // The word under the cursor (its other places get a faint background).
        let word = if primary.is_empty() && doc.lines() < 200_000 {
            let (a, b) = doc.word_at(primary.head);
            let w = doc.slice(a, b);
            (w.chars().count() >= 2 && w.chars().all(|ch| ch.is_alphanumeric() || ch == '_')).then_some(w)
        } else if !primary.is_empty() && doc.line_of(primary.start()) == doc.line_of(primary.end()) {
            let w = doc.slice(primary.start(), primary.end());
            (w.trim().chars().count() >= 2).then_some(w)
        } else {
            None
        };
        // The bracket that pairs with the one at the cursor.
        let brackets = if look.bracket_match && primary.is_empty() && doc.sels().len() == 1 { doc.matching_bracket(primary.head) } else { None };
        // The block of the cursor, for its guide: (first line, last line, guide column).
        let active_guide = if look.indent_guides { cursor_block(doc, cur_line) } else { None };
        // (row top, text, color, where the text of the line ends).
        let mut eol_right: Vec<(f32, String, Color, f32)> = Vec::new();
        let mut loaded: Option<LoadedLine> = None;
        for ri in first..last {
            let row = st.map.row(ri);
            let line = row.line;
            let y = r.y + ri as f32 * lh - st.scroll_y;
            if row.virt != REAL {
                // A phantom line: its background over the text, its text, no number.
                let (t, bg, fg) = &st.map.phantom[row.virt as usize];
                self.c.fill_rect(r.x, y, r.w - sb - mm_w, lh, &solid(*bg));
                let base = y + ((lh - px * 1.17) / 2.0).max(0.0) + ascent;
                let t: String = t.replace('\t', &" ".repeat(tab.max(1)));
                font.draw(self.c, &t, x0, base, px, false, *fg);
                font.draw(self.c, "−", r.x + numbers_w - 2.0 * cw, base, px, false, *fg);
                if ri == 0 || st.map.row(ri - 1).virt == REAL {
                    resp.phantom_y.push((line, y));
                }
                continue;
            }
            if loaded.as_ref().is_none_or(|l| l.line != line) {
                loaded = Some(LoadedLine::load(doc, line, deco, look, tab));
                st.max_cols = st.max_cols.max(*loaded.as_ref().unwrap().cells.last().unwrap_or(&0));
                if row.a == 0 {
                    resp.line_y.push((line, y));
                }
            }
            let ll = loaded.as_ref().unwrap();
            let (chars, cells, style) = (&ll.chars, &ll.cells, &ll.style);
            let n = chars.len();
            let (ra, rb) = (row.a.min(n), row.b.min(n));
            let last_seg = st.map.is_last(ri);
            let ls = doc.line_start(line);
            let le = ls + n;
            let seg_c0 = cells[ra];
            let xoff = row.indent as f32 * cw;
            let cx = |i: usize| x0 + xoff + (cells[i.clamp(ra, n)] - seg_c0) as f32 * cw;
            if let Some(bg) = style.line_bg {
                self.c.fill_rect(text_r.x, y, text_r.w, lh, &solid(bg));
            } else if look.highlight_line && line == cur_line && doc.sels().len() == 1 && primary.is_empty() {
                self.c.fill_rect(r.x, y, r.w - sb - mm_w, lh, &solid(c.current_line));
            }
            for (a, b, col) in &style.backgrounds {
                let (a, b) = ((*a).max(ra), (*b).min(rb));
                if a < b {
                    self.c.fill_rect(cx(a), y, cx(b) - cx(a), lh, &solid(*col));
                }
            }
            // Other places of the word.
            if let Some(w) = &word {
                let wl: Vec<char> = w.chars().collect();
                if !wl.is_empty() && rb - ra >= wl.len() {
                    let mut i = ra;
                    while i + wl.len() <= rb {
                        if chars[i..i + wl.len()] == wl[..] {
                            let before_ok = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
                            let after_ok = i + wl.len() == n || !(chars[i + wl.len()].is_alphanumeric() || chars[i + wl.len()] == '_');
                            if before_ok && after_ok {
                                self.c.fill_rect(cx(i), y, cx(i + wl.len()) - cx(i), lh, &solid(c.match_bg));
                                i += wl.len();
                                continue;
                            }
                        }
                        i += 1;
                    }
                }
            }
            // The name under Ctrl+mouse (over the marks of the other places, which would hide it).
            if let Some((la, lb)) = st.link {
                let (a, b) = (la.max(ls + ra).saturating_sub(ls), lb.min(ls + rb).saturating_sub(ls));
                if la >= ls && lb <= le && a < b {
                    let (xa, xb) = (cx(a), cx(b));
                    self.c.fill(rrect(xa - 1.0, y + 1.0, xb - xa + 2.0, lh - 2.0, 3.0), &solid(c.link_bg));
                    self.c.fill_rect(xa, (y + lh - 3.0).round(), xb - xa, 1.0, &solid(c.link));
                }
            }
            // The pair of brackets.
            if let Some((p, q)) = brackets {
                for b in [p, q] {
                    if b >= ls + ra && b < ls + rb.max(ra + 1) && b < le {
                        let (xa, xb) = (cx(b - ls), cx(b - ls + 1));
                        let paint = solid(c.bracket);
                        self.c.fill_rect(xa, y + 1.0, xb - xa, 1.0, &paint);
                        self.c.fill_rect(xa, y + lh - 2.0, xb - xa, 1.0, &paint);
                        self.c.fill_rect(xa, y + 1.0, 1.0, lh - 3.0, &paint);
                        self.c.fill_rect(xb - 1.0, y + 1.0, 1.0, lh - 3.0, &paint);
                    }
                }
            }
            // Selections on this row.
            for s in doc.sels() {
                if s.is_empty() || s.end() < ls + ra || s.start() > le + 1 {
                    continue;
                }
                let a = s.start().max(ls + ra) - ls;
                let b = s.end().min(ls + rb) - ls;
                if s.start() > ls + rb && !(last_seg && s.start() <= le) {
                    continue;
                }
                let mut xb = cx(b);
                if s.end() > le && last_seg {
                    xb += cw * 0.6;
                }
                let xa = cx(a);
                if xb > xa {
                    self.c.fill_rect(xa, y, xb - xa, lh, &solid(sel_color));
                }
            }
            // Indent guides: at each level of indent before the text.
            if look.indent_guides {
                let unit = tab;
                let levels = ll.indent / unit;
                for k in 0..levels {
                    let gx = (x0 + (k * unit) as f32 * cw).round();
                    if gx < text_r.x || gx > text_r.x + text_r.w {
                        continue;
                    }
                    if ra > 0 && (k * unit) as f32 * cw >= xoff {
                        continue;
                    }
                    let active = active_guide.is_some_and(|(a, b, col)| col == k * unit && line >= a && line <= b);
                    self.c.fill_rect(gx, y, 1.0, lh, &solid(if active { c.guide_active } else { c.guide }));
                }
            }
            // Rulers.
            for &rc in &look.rulers {
                let rx = x0 + rc as f32 * cw;
                if rx > text_r.x && rx < text_r.x + text_r.w {
                    self.c.fill_rect(rx.round(), y, 1.0, lh, &solid(c.whitespace));
                }
            }
            // Letters: runs of the same color, only the part on screen.
            let base = y + ((lh - px * 1.17) / 2.0).max(0.0) + ascent;
            let (lo_col, hi_col) = if wrap_cols > 0 { (0, usize::MAX) } else { (first_col, first_col + cols_on_screen) };
            draw_runs(self.c, font, px, look, c, chars, cells, &ll.color_at, &ll.bold_at, ra, rb, lo_col, hi_col, &cx, y, lh, base);
            // Underlines.
            for (a, b, col, kind) in &style.underlines {
                let (ua, ub) = (*a, (*b).max(*a + 1));
                let hi = if last_seg { usize::MAX } else { rb };
                if ub <= ra || ua >= hi {
                    continue;
                }
                let (ca, cb) = (ua.max(ra), ub.min(hi));
                let (xa, xb) = (cx(ca), cx(cb).max(cx(ca) + cw));
                underline(self.c, *kind, xa, xb, y + lh - 3.0, *col);
            }
            if last_seg {
                // The "⋯" of a folded line.
                if doc.is_folded(line) {
                    let dx = cx(n) + cw;
                    let rr = rrect(dx, y + 2.0, 3.0 * cw, lh - 4.0, 3.0);
                    self.c.fill(rr, &solid(c.match_bg));
                    font.draw(self.c, "⋯", dx + 0.6 * cw, base, px, false, c.gutter_fg);
                }
                // Text at the end of the line.
                if let Some((t, col)) = &style.eol {
                    if style.eol_right {
                        let extra = if doc.is_folded(line) { 4.5 * cw } else { 0.0 };
                        eol_right.push((y, t.clone(), *col, cx(n) + extra));
                    } else {
                        let extra = if doc.is_folded(line) { 4.5 * cw } else { 0.0 };
                        let ex = cx(n) + 3.0 * cw + extra;
                        font.draw(self.c, t, ex, base, px * 0.92, false, *col);
                        resp.eol_rects.push((line, Rect::new(ex, y, font.measure(t, px * 0.92, false), lh)));
                    }
                }
            }
            // Cursors.
            let idle = !focused && st.idle_caret;
            if (focused && look.cursor_on) || idle {
                for s in doc.sels() {
                    let on = s.head >= ls + ra && (s.head < ls + rb || (s.head == ls + rb && (last_seg || rb == ra)));
                    if on && s.head <= le {
                        let x = cx(s.head - ls).round();
                        // The color of the theme as it is: the dark mode's remap turned the
                        // light cursor of a dark theme into graphite (barely seen).
                        let remap = std::mem::replace(&mut self.c.dark_remap, false);
                        let col = if idle { glove_paint::draw::with_alpha(c.cursor, 0.45) } else { c.cursor };
                        self.c.fill_rect(x, y + 1.0, 2.0, lh - 2.0, &solid(col));
                        self.c.dark_remap = remap;
                    }
                }
            }
            if ri == cur_row {
                resp.cursor_xy = (cx(primary.head.saturating_sub(ls).min(n)), y);
            }
            // The gutter.
            if row.a == 0 {
                if look.line_numbers {
                    let num = (line + 1).to_string();
                    let nx = r.x + numbers_w - GUTTER_PAD - num.len() as f32 * cw;
                    let col = if line == cur_line { c.gutter_current } else { c.gutter_fg };
                    font.draw(self.c, &num, nx, base, px, false, col);
                }
                if look.folding {
                    let folded = doc.is_folded(line);
                    if folded || (gutter_hover && doc.foldable(line)) {
                        chevron(self.c, r.x + numbers_w + 2.0, y, lh, folded, c.gutter_fg);
                    }
                }
            }
            if let Some(m) = style.gutter_mark {
                self.c.fill_rect(r.x + numbers_w - 4.0, y, 3.0, lh, &solid(m));
            }
        }
        // Right-aligned line ends (diagnostics), after the text of the line, never over it:
        // cut with "…" when the line leaves little room, left out when it leaves none.
        for (y, t, col, end) in eol_right {
            let right = text_r.x + text_r.w - 2.0 * TEXT_PAD;
            let from = end.max(text_r.x) + 4.0 * cw;
            let room = right - from;
            if room < 8.0 * cw {
                continue;
            }
            let t = font.ellipsize(&t, px * 0.92, false, room);
            let w = font.measure(&t, px * 0.92, false);
            font.draw(self.c, &t, right - w, y + ((lh - px * 1.17) / 2.0).max(0.0) + ascent, px * 0.92, false, col);
        }
        if cur_row < first || cur_row >= last {
            resp.cursor_xy = (-1000.0, -1000.0);
        }
        // Sticky scroll: the headers of the blocks the top line is in.
        if !sticky.is_empty() {
            for (k, &l) in sticky.iter().enumerate() {
                let y = r.y + k as f32 * lh;
                self.c.fill_rect(r.x, y, gutter_w + text_r.w, lh, &solid(c.sticky_bg));
                let ll = LoadedLine::load(doc, l, deco, look, tab);
                let n = ll.chars.len();
                let base = y + ((lh - px * 1.17) / 2.0).max(0.0) + ascent;
                let cx = |i: usize| x0 + ll.cells[i.min(n)] as f32 * cw;
                let hi = if wrap_cols > 0 { wrap_cols } else { first_col + cols_on_screen };
                let lo = if wrap_cols > 0 { 0 } else { first_col };
                draw_runs(self.c, font, px, look, c, &ll.chars, &ll.cells, &ll.color_at, &ll.bold_at, 0, n, lo, hi, &cx, y, lh, base);
                if look.line_numbers {
                    let num = (l + 1).to_string();
                    let nx = r.x + numbers_w - GUTTER_PAD - num.len() as f32 * cw;
                    font.draw(self.c, &num, nx, base, px, false, c.gutter_fg);
                }
            }
            self.c.fill_rect(r.x, r.y + sticky_h, gutter_w + text_r.w, 1.0, &solid(c.guide_active));
        }
        self.c.set_clip(rows_clip);
        // The minimap: each char a pixel wide, each row two pixels high, in the colors of the text.
        if mm_w > 0.0 {
            self.c.fill_rect(mm_r.x, mm_r.y, mm_r.w, mm_r.h, &solid(c.bg));
            self.c.fill_rect(mm_r.x, mm_r.y, 1.0, mm_r.h, &solid(c.guide));
            let top = mm_scroll(st);
            let first_mm = top.floor() as usize;
            let n_mm = (mm_rows as usize + 1).min(rows.saturating_sub(first_mm));
            let mut loaded: Option<LoadedLine> = None;
            let scale = 1.0_f32;
            for k in 0..n_mm {
                let ri = first_mm + k;
                let row = st.map.row(ri);
                if row.virt != REAL {
                    let y = mm_r.y + (ri as f32 - top) * MM_ROW;
                    self.c.fill_rect(mm_r.x + 2.0, y, mm_r.w - 4.0, MM_ROW, &solid(st.map.phantom[row.virt as usize].1));
                    continue;
                }
                if loaded.as_ref().is_none_or(|l| l.line != row.line) {
                    loaded = Some(LoadedLine::load(doc, row.line, deco, look, tab));
                }
                let ll = loaded.as_ref().unwrap();
                let n = ll.chars.len();
                let (ra, rb) = (row.a.min(n), row.b.min(n));
                let y = mm_r.y + (ri as f32 - top) * MM_ROW;
                let c0 = ll.cells[ra];
                let mut i = ra;
                while i < rb {
                    if ll.chars[i].is_whitespace() {
                        i += 1;
                        continue;
                    }
                    let col = ll.color_at[i];
                    let s = i;
                    while i < rb && !ll.chars[i].is_whitespace() && ll.color_at[i] == col {
                        i += 1;
                    }
                    let xa = mm_r.x + 4.0 + (ll.cells[s] - c0 + row.indent) as f32 * scale;
                    if xa > mm_r.x + mm_r.w - 2.0 {
                        break;
                    }
                    let w = (((ll.cells[i] - ll.cells[s]) as f32) * scale).min(mm_r.x + mm_r.w - 2.0 - xa);
                    let faded = Color::from_rgba(col.red(), col.green(), col.blue(), 0.6).unwrap_or(col);
                    self.c.fill_rect(xa, y, w, MM_ROW * 0.7, &solid(faded));
                }
            }
            let sy = mm_r.y + (st.scroll_y / lh - top) * MM_ROW;
            let slider = if in_mm || matches!(st.drag, Some(Drag::Minimap(_))) { Color::from_rgba(c.slider.red(), c.slider.green(), c.slider.blue(), (c.slider.alpha() * 1.8).min(1.0)).unwrap_or(c.slider) } else { c.slider };
            self.c.fill_rect(mm_r.x + 1.0, sy, mm_r.w - 1.0, view_rows * MM_ROW, &solid(slider));
        }
        self.c.set_clip(old_clip);
        let (a, b) = (st.map.row(first).line, st.map.row(last.saturating_sub(1).max(first)).line);
        resp.visible = (a, b);
        resp
    }
}

/// A line read for drawing: its chars, cells, style and the color and weight of each char.
struct LoadedLine {
    line: usize,
    chars: Vec<char>,
    cells: Vec<usize>,
    style: LineStyle,
    color_at: Vec<Color>,
    bold_at: Vec<bool>,
    /// The indent for the guides (cells): of the line, or of the lines around a blank one.
    indent: usize,
}

impl LoadedLine {
    fn load(doc: &CodeDoc, line: usize, deco: &mut dyn Decorate, look: &CodeLook, tab: usize) -> Self {
        let ls = doc.line_start(line);
        let le = doc.line_end(line);
        let chars: Vec<char> = doc.rope().slice(ls..le).chars().collect();
        let cells = cells_of(&chars, tab);
        let style = deco.style(doc, line);
        let mut color_at = vec![look.colors.fg; chars.len()];
        for (a, b, col) in &style.colors {
            for slot in color_at.iter_mut().take((*b).min(chars.len())).skip(*a) {
                *slot = *col;
            }
        }
        let mut bold_at = vec![false; chars.len()];
        for (a, b) in &style.bold {
            for slot in bold_at.iter_mut().take((*b).min(chars.len())).skip(*a) {
                *slot = true;
            }
        }
        let indent = if look.indent_guides { guide_indent(doc, line, &chars, &cells) } else { 0 };
        Self { line, chars, cells, style, color_at, bold_at, indent }
    }
}

/// The indent of a line for its guides; a blank line takes the smaller one of the lines with
/// text around it.
fn guide_indent(doc: &CodeDoc, line: usize, chars: &[char], cells: &[usize]) -> usize {
    let lead = chars.iter().take_while(|c| **c == ' ' || **c == '\t').count();
    if lead < chars.len() {
        return cells[lead];
    }
    let indent_of = |l: usize| -> Option<usize> {
        let t = doc.line_text(l);
        if t.trim().is_empty() {
            return None;
        }
        let k = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        Some(doc.col_of(doc.line_start(l) + k))
    };
    let up = (1..50).filter_map(|d| line.checked_sub(d)).find_map(indent_of);
    let down = (line + 1..(line + 50).min(doc.lines())).find_map(indent_of);
    match (up, down) {
        (Some(a), Some(b)) => a.min(b),
        _ => 0,
    }
}

/// The block of the cursor's line for the active guide: the lines around it with at least its
/// indent, and the column of the guide (one level less).
fn cursor_block(doc: &CodeDoc, line: usize) -> Option<(usize, usize, usize)> {
    let indent_of = |l: usize| -> Option<usize> {
        let t = doc.line_text(l);
        if t.trim().is_empty() {
            return None;
        }
        let k = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        Some(doc.col_of(doc.line_start(l) + k))
    };
    let tab = doc.tab_size.max(1);
    // On a header, the block below it.
    let mut ind = indent_of(line)?;
    let mut at = line;
    if doc.foldable(line) {
        let next = (line + 1..(line + 200).min(doc.lines())).find(|&l| indent_of(l).is_some())?;
        ind = indent_of(next)?;
        at = next;
    }
    if ind < tab {
        return None;
    }
    let mut a = at;
    while a > 0 && a + 2000 > at && indent_of(a - 1).is_none_or(|i| i >= ind) {
        a -= 1;
    }
    let mut b = at;
    while b + 1 < doc.lines() && b < at + 2000 && indent_of(b + 1).is_none_or(|i| i >= ind) {
        b += 1;
    }
    Some((a, b, (ind / tab - 1) * tab))
}

/// The headers of the blocks the line at the top row is in (by the indent), from the outermost.
fn sticky_headers(doc: &CodeDoc, map: &DisplayMap, first_row: usize) -> Vec<usize> {
    let indent_of = |l: usize| -> Option<usize> {
        let t = doc.line_text(l);
        if t.trim().is_empty() {
            return None;
        }
        let k = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        Some(doc.col_of(doc.line_start(l) + k))
    };
    let headers_for = |target: usize| -> Vec<usize> {
        let mut cur = match (target..(target + 50).min(doc.lines())).find_map(indent_of) {
            Some(i) => i,
            None => return Vec::new(),
        };
        let mut out = Vec::new();
        let mut l = target;
        while l > 0 && out.len() < STICKY_MAX && target - l < 3000 {
            l -= 1;
            if let Some(i) = indent_of(l) {
                if i < cur {
                    out.push(l);
                    cur = i;
                    if i == 0 {
                        break;
                    }
                }
            }
        }
        out.reverse();
        out
    };
    // The headers cover rows: the line under them is the one that counts. The most headers
    // whose blocks still hold the line right under them.
    let mut h = Vec::new();
    for n in (1..=STICKY_MAX).rev() {
        let row = (first_row + n).min(map.len().saturating_sub(1));
        let hs = headers_for(map.row(row).line);
        if hs.len() >= n {
            h = hs[..n].to_vec();
            break;
        }
    }
    // A header on screen anyway is not repeated.
    let top_line = map.row(first_row).line;
    h.retain(|&l| l < top_line);
    h
}

/// Moves the cursors by rows (wrap and folds) or, with one row per line, by lines.
fn move_rows(doc: &mut CodeDoc, map: &DisplayMap, by_rows: bool, extend: bool, delta: isize) {
    if !by_rows {
        doc.vertical(extend, delta);
        return;
    }
    let n = map.len();
    let sels: Vec<Sel> = doc
        .sels()
        .iter()
        .map(|s| {
            if !extend && !s.is_empty() && delta.abs() == 1 {
                let p = if delta < 0 { s.start() } else { s.end() };
                return Sel::cursor(p);
            }
            let ri = map.row_of(doc, s.head);
            let row = map.row(ri);
            let line = doc.line_of(s.head);
            let ls = doc.line_start(line);
            let a = ls + row.a.min(doc.line_end(line) - ls);
            let goal = s.goal.unwrap_or_else(|| doc.col_of(s.head) - doc.col_of(a) + row.indent);
            let mut t = ri as isize + delta;
            // The phantom rows are passed over.
            let step = delta.signum();
            while t >= 0 && (t as usize) < n && map.row(t as usize).virt != REAL {
                t += step;
            }
            let to = if t < 0 {
                0
            } else if t as usize >= n {
                doc.len()
            } else {
                let t = t as usize;
                let tr = map.row(t);
                let tls = doc.line_start(tr.line);
                let tle = doc.line_end(tr.line);
                let ta = tls + tr.a.min(tle - tls);
                let tb = if tr.b == usize::MAX { tle } else { tls + tr.b.min(tle - tls) };
                let col = doc.col_of(ta) + goal.saturating_sub(tr.indent);
                let p = doc.pos_at_col(tr.line, col);
                let hi = if map.is_last(t) || tb <= ta { tb } else { tb - 1 };
                p.clamp(ta, hi.max(ta))
            };
            if extend {
                Sel { anchor: s.anchor, head: to, goal: Some(goal) }
            } else {
                Sel { anchor: to, head: to, goal: Some(goal) }
            }
        })
        .collect();
    doc.set_sels_keep_primary(sels);
}

/// The letters of `ra..rb` of a line, in runs of one color and weight; the spaces and tabs as
/// marks when they are shown.
#[allow(clippy::too_many_arguments)]
fn draw_runs(
    canvas: &mut glove_paint::draw::Canvas,
    font: &Fonts,
    px: f32,
    look: &CodeLook,
    c: &CodeColors,
    chars: &[char],
    cells: &[usize],
    color_at: &[Color],
    bold_at: &[bool],
    ra: usize,
    rb: usize,
    lo_col: usize,
    hi_col: usize,
    cx: &dyn Fn(usize) -> f32,
    y: f32,
    lh: f32,
    base: f32,
) {
    let mut i = ra;
    while i < rb {
        if cells[i + 1] < lo_col {
            i += 1;
            continue;
        }
        if cells[i] > hi_col {
            break;
        }
        let (col, bold) = (color_at[i], bold_at[i]);
        let start = i;
        let mut run = String::new();
        while i < rb && color_at[i] == col && bold_at[i] == bold && cells[i] <= hi_col {
            let ch = chars[i];
            if ch == '\t' || (ch == ' ' && look.show_whitespace) {
                break;
            }
            run.push(ch);
            i += 1;
        }
        if !run.trim().is_empty() {
            font.draw(canvas, &run, cx(start), base, px, bold, col);
        }
        if i < rb && (chars[i] == '\t' || (chars[i] == ' ' && look.show_whitespace)) && i == start {
            if look.show_whitespace {
                let mid = y + lh / 2.0;
                if chars[i] == '\t' {
                    canvas.fill_rect(cx(i) + 2.0, mid.round(), (cx(i + 1) - cx(i) - 4.0).max(1.0), 1.0, &solid(c.whitespace));
                } else {
                    let cw = cx(i + 1) - cx(i);
                    canvas.fill_rect((cx(i) + cw / 2.0 - 1.0).round(), (mid - 1.0).round(), 2.0, 2.0, &solid(c.whitespace));
                }
            }
            i += 1;
        }
    }
}

fn underline(canvas: &mut glove_paint::draw::Canvas, kind: Underline, xa: f32, xb: f32, uy: f32, col: Color) {
    match kind {
        Underline::Straight => canvas.fill_rect(xa, uy + 1.0, xb - xa, 1.0, &solid(col)),
        Underline::Dotted => {
            let mut x = xa;
            while x < xb {
                canvas.fill_rect(x.round(), uy + 1.0, 1.0, 1.0, &solid(col));
                x += 2.0;
            }
        }
        Underline::Wavy => {
            let mut pb = glove_paint::tiny_skia::PathBuilder::new();
            pb.move_to(xa, uy + 1.0);
            let mut x = xa;
            let mut up = true;
            while x < xb {
                let nx = (x + 2.0).min(xb);
                pb.line_to(nx, if up { uy - 0.5 } else { uy + 1.5 });
                up = !up;
                x = nx;
            }
            canvas.stroke(pb.finish(), &solid(col), 1.0);
        }
    }
}

/// The fold arrow of the gutter: down (open, can fold) or right (folded).
fn chevron(canvas: &mut glove_paint::draw::Canvas, x: f32, y: f32, lh: f32, folded: bool, col: Color) {
    let (cx, cy) = (x + FOLD_W / 2.0 - 1.0, y + lh / 2.0);
    let s = 3.5;
    let mut pb = glove_paint::tiny_skia::PathBuilder::new();
    if folded {
        pb.move_to(cx - s / 2.0, cy - s);
        pb.line_to(cx + s / 2.0, cy);
        pb.line_to(cx - s / 2.0, cy + s);
    } else {
        pb.move_to(cx - s, cy - s / 2.0);
        pb.line_to(cx, cy + s / 2.0);
        pb.line_to(cx + s, cy - s / 2.0);
    }
    canvas.stroke(pb.finish(), &solid(col), 1.4);
}

#[cfg(test)]
mod phantom_tests {
    use super::*;

    #[test]
    fn phantom_rows_sit_between_the_lines_and_the_cursor_skips_them() {
        let doc = CodeDoc::new("a\nb\nc");
        let red = glove_paint::draw::rgba(255, 0, 0, 255);
        let ph = vec![Phantom { before: 1, lines: vec!["x".into(), "y".into()], bg: red, fg: red }, Phantom { before: 3, lines: vec!["z".into()], bg: red, fg: red }];
        let m = DisplayMap::build(&doc, 0, &[], &ph);
        // a, x, y, b, c, z
        assert_eq!(m.len(), 6);
        assert_eq!(m.row(1).virt, 0);
        assert_eq!(m.first_row_of_line(1), 3);
        assert_eq!(m.row_of(&doc, doc.line_start(1)), 3);
        assert_eq!(m.row_of(&doc, doc.len()), 4);
        assert!(m.is_last(4));
        assert_eq!(m.phantom[2].0, "z");
        // Down from a goes to b, up from b to a.
        let mut d = CodeDoc::new("a\nb\nc");
        move_rows(&mut d, &m, true, false, 1);
        assert_eq!(d.line_of(d.primary_sel().head), 1);
        move_rows(&mut d, &m, true, false, -1);
        assert_eq!(d.line_of(d.primary_sel().head), 0);
    }
}
