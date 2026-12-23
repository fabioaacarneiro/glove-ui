//! The code editor view ([`Ui::code_view`]) over a [`CodeDoc`]: only the lines on screen are
//! drawn each frame, as rectangles and letters the GPU takes as they are; the font is
//! monospaced, so a column is a fixed width and nothing is measured per letter.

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
    /// The other places of the word under the cursor, and the matching bracket.
    pub match_bg: Color,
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
    /// A colored bar at the edge of the gutter (Git changes).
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
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    /// Extending the primary selection (by chars, words or lines).
    Text(u8),
    /// Shift+Alt+drag: a column selection from (line, col).
    Column(usize, usize),
    Gutter(usize),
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
    /// The position under the mouse (for the hover of a language server).
    pub hover: Option<usize>,
    /// Where the primary cursor is drawn: the top left of its cell, in window coordinates.
    pub cursor_xy: (f32, f32),
    pub line_h: f32,
    pub char_w: f32,
    /// The first and last line on screen.
    pub visible: (usize, usize),
    /// Typed text this frame (for the completion to follow).
    pub typed: String,
}

impl CodeViewState {
    /// The scroll that keeps `line` in view, with a few lines of margin.
    pub fn reveal_line(&mut self, line: usize, lh: f32, view_h: f32) {
        let y = line as f32 * lh;
        let margin = (3.0 * lh).min(view_h / 3.0);
        if y < self.scroll_y + margin {
            self.scroll_y = (y - margin).max(0.0);
        } else if y + lh > self.scroll_y + view_h - margin {
            self.scroll_y = y + lh - view_h + margin;
        }
    }
    /// Puts `line` in the middle of the view (go to line, go to definition).
    pub fn center_line(&mut self, line: usize, lh: f32, view_h: f32) {
        self.scroll_y = (line as f32 * lh - view_h / 2.0 + lh).max(0.0);
    }
}

const GUTTER_PAD: f32 = 10.0;
const TEXT_PAD: f32 = 6.0;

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
        let lines = doc.lines();
        let digits = lines.to_string().len().max(3) as f32;
        let gutter_w = if look.line_numbers { (digits * cw + 2.0 * GUTTER_PAD).round() } else { GUTTER_PAD };
        let sb = SCROLLBAR_W;
        let text_r = Rect::new(r.x + gutter_w, r.y, (r.w - gutter_w - sb).max(10.0), r.h);
        let content_h = lines as f32 * lh + r.h - 2.0 * lh;
        let max_scroll_y = (content_h - r.h).max(0.0);

        if (self.mem.focus.is_none() || st.take_focus) && !self.blocked() && !st.inactive {
            self.mem.focus = Some(id);
            st.take_focus = false;
        }
        let before_version = doc.version;
        let before_sels: Vec<Sel> = doc.sels().to_vec();

        // Position in the text area → (line, column) and char position.
        let to_lc = |st: &CodeViewState, x: f32, y: f32| -> (usize, usize) {
            let line = (((y - r.y + st.scroll_y) / lh).floor().max(0.0) as usize).min(lines.saturating_sub(1));
            let col = ((x - text_r.x - TEXT_PAD + st.scroll_x) / cw).round().max(0.0) as usize;
            (line, col)
        };

        // ---------------- Mouse ----------------
        let in_text = self.hovered(text_r);
        let in_gutter = self.hovered(Rect::new(r.x, r.y, gutter_w, r.h));
        if in_text || in_gutter {
            self.set_cursor(if in_text { Cursor::Text } else { Cursor::Arrow });
        }
        let mods = self.input.mods.clone();
        if (in_text || in_gutter) && self.input.pressed {
            self.mem.focus = Some(id);
            self.mem.active = Some(id);
            doc.break_undo();
            let (x, y) = self.pos();
            let (line, col) = to_lc(st, x, y);
            let p = doc.pos_at_col(line, col);
            if in_gutter {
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
            // Dragging past the edges scrolls.
            if y < r.y {
                st.scroll_y = (st.scroll_y - lh).max(0.0);
                self.redraw = true;
            } else if y > r.y + r.h {
                st.scroll_y = (st.scroll_y + lh).min(max_scroll_y);
                self.redraw = true;
            }
            let (line, col) = to_lc(st, x, y);
            let p = doc.pos_at_col(line, col);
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
                None => {}
            }
        }
        if self.input.released && self.mem.active == Some(id) {
            st.drag = None;
        }
        if in_text && !self.input.down {
            let (x, y) = self.pos();
            let (line, col) = to_lc(st, x, y);
            if col <= doc.col_of(doc.line_end(line)) {
                resp.hover = Some(doc.pos_at_col(line, col));
            }
        }
        // Wheel and touchpad.
        if self.hovered(r) && !self.scroll_taken {
            if self.input.scroll != 0.0 {
                if mods.shift {
                    st.scroll_x = (st.scroll_x + self.input.scroll).max(0.0);
                } else {
                    st.scroll_y = (st.scroll_y + self.input.scroll).clamp(0.0, max_scroll_y);
                    st.target_y = None;
                }
            }
            if self.input.scroll_x != 0.0 {
                st.scroll_x = (st.scroll_x + self.input.scroll_x).max(0.0);
            }
        }

        // ---------------- Keyboard ----------------
        let focused = self.mem.focus == Some(id) && !self.blocked() && !st.inactive;
        resp.focused = focused;
        let page = ((r.h / lh) as isize - 2).max(1);
        if focused {
            if let Some((pid, text)) = self.mem.paste_in.take() {
                if pid == id {
                    doc.paste(&text);
                } else {
                    self.mem.paste_in = Some((pid, text));
                }
            }
            if !mods.alt || mods.ctrl {
                let typed: String = self.input.text.chars().filter(|c| !c.is_control()).collect();
                if !typed.is_empty() {
                    for ch in typed.chars() {
                        doc.insert(&ch.to_string());
                    }
                    resp.typed = typed;
                }
            }
            let keys: Vec<KeyPress> = self.input.keys.clone();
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
                        doc.single_cursor();
                    }
                    _ => match k.key {
                        Key::Backspace if !alt => doc.backspace(ctrl),
                        Key::Delete if !alt => doc.delete(ctrl),
                        Key::Enter if !ctrl && !alt => doc.newline(),
                        Key::Tab if !ctrl && !alt => {
                            if shift {
                                doc.indent_lines(false)
                            } else {
                                doc.tab()
                            }
                        }
                        Key::Left if !alt => doc.left(shift, ctrl),
                        Key::Right if !alt => doc.right(shift, ctrl),
                        Key::Up if !alt && !ctrl => doc.vertical(shift, -1),
                        Key::Down if !alt && !ctrl => doc.vertical(shift, 1),
                        Key::PageUp if !alt => {
                            doc.vertical(shift, -page);
                            st.scroll_y = (st.scroll_y - page as f32 * lh).max(0.0);
                        }
                        Key::PageDown if !alt => {
                            doc.vertical(shift, page);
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
        }
        if doc.reveal {
            doc.reveal = false;
            let p = doc.primary_sel().head;
            let line = doc.line_of(p);
            st.reveal_line(line, lh, r.h);
            let cx = doc.col_of(p) as f32 * cw;
            let vis = text_r.w - 2.0 * TEXT_PAD - 2.0 * cw;
            if cx < st.scroll_x {
                st.scroll_x = (cx - 4.0 * cw).max(0.0);
            } else if cx > st.scroll_x + vis {
                st.scroll_x = cx - vis + 4.0 * cw;
            }
        }
        let lines = doc.lines();
        let content_h = lines as f32 * lh + r.h - 2.0 * lh;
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
        let first = (st.scroll_y / lh).floor() as usize;
        let count = (r.h / lh).ceil() as usize + 1;
        let last = (first + count).min(lines);
        resp.visible = (first, last.saturating_sub(1));
        let primary = doc.primary_sel();
        let cur_line = doc.line_of(primary.head);
        let sel_color = if focused { c.selection } else { c.selection_inactive };
        let x0 = text_r.x + TEXT_PAD - st.scroll_x;
        let first_col = (st.scroll_x / cw).floor() as usize;
        let cols_on_screen = (text_r.w / cw).ceil() as usize + 2;
        // The word under the cursor (its other places get a faint background).
        let word = if primary.is_empty() && lines < 200_000 {
            let (a, b) = doc.word_at(primary.head);
            let w = doc.slice(a, b);
            (w.chars().count() >= 2 && w.chars().all(|ch| ch.is_alphanumeric() || ch == '_')).then_some(w)
        } else if !primary.is_empty() && doc.line_of(primary.start()) == doc.line_of(primary.end()) {
            let w = doc.slice(primary.start(), primary.end());
            (w.trim().chars().count() >= 2).then_some(w)
        } else {
            None
        };
        let mut eol_right: Vec<(f32, String, Color)> = Vec::new();
        for line in first..last {
            let y = r.y + line as f32 * lh - st.scroll_y;
            let ls = doc.line_start(line);
            let le = doc.line_end(line);
            let text: String = doc.rope().slice(ls..le).to_string();
            let chars: Vec<char> = text.chars().collect();
            // Cells of each char start (tabs expanded).
            let mut cells = Vec::with_capacity(chars.len() + 1);
            let mut col = 0usize;
            for &ch in &chars {
                cells.push(col);
                col = if ch == '\t' { (col / doc.tab_size.max(1) + 1) * doc.tab_size.max(1) } else { col + 1 };
            }
            cells.push(col);
            st.max_cols = st.max_cols.max(col);
            let style = deco.style(doc, line);
            if let Some(bg) = style.line_bg {
                self.c.fill_rect(text_r.x, y, text_r.w, lh, &solid(bg));
            } else if look.highlight_line && line == cur_line && doc.sels().len() == 1 && primary.is_empty() {
                self.c.fill_rect(r.x, y, r.w - sb, lh, &solid(c.current_line));
            }
            let cx = |i: usize| x0 + cells[i.min(chars.len())] as f32 * cw;
            for (a, b, col) in &style.backgrounds {
                self.c.fill_rect(cx(*a), y, cx(*b) - cx(*a), lh, &solid(*col));
            }
            // Other places of the word.
            if let Some(w) = &word {
                let wl: Vec<char> = w.chars().collect();
                if !wl.is_empty() && chars.len() >= wl.len() {
                    let mut i = 0;
                    while i + wl.len() <= chars.len() {
                        if chars[i..i + wl.len()] == wl[..] {
                            let before_ok = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
                            let after_ok = i + wl.len() == chars.len() || !(chars[i + wl.len()].is_alphanumeric() || chars[i + wl.len()] == '_');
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
            // Selections on this line.
            for s in doc.sels() {
                if s.is_empty() || s.end() < ls || s.start() > le + 1 {
                    continue;
                }
                let a = s.start().max(ls) - ls;
                let b = s.end().min(le) - ls;
                let mut xb = cx(b);
                if s.end() > le {
                    xb += cw * 0.6;
                }
                let xa = cx(a);
                if xb > xa {
                    self.c.fill_rect(xa, y, xb - xa, lh, &solid(sel_color));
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
            let mut color_at = vec![c.fg; chars.len()];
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
            let mut i = 0;
            while i < chars.len() {
                if cells[i + 1] < first_col {
                    i += 1;
                    continue;
                }
                if cells[i] > first_col + cols_on_screen {
                    break;
                }
                let (col, bold) = (color_at[i], bold_at[i]);
                let start = i;
                let mut run = String::new();
                while i < chars.len() && color_at[i] == col && bold_at[i] == bold && cells[i] <= first_col + cols_on_screen {
                    let ch = chars[i];
                    if ch == '\t' {
                        break;
                    }
                    if ch == ' ' && look.show_whitespace {
                        break;
                    }
                    run.push(ch);
                    i += 1;
                }
                if !run.trim().is_empty() {
                    font.draw(self.c, &run, cx(start), base, px, bold, col);
                }
                if i < chars.len() && (chars[i] == '\t' || (chars[i] == ' ' && look.show_whitespace)) && i == start {
                    if look.show_whitespace {
                        let mid = y + lh / 2.0;
                        if chars[i] == '\t' {
                            self.c.fill_rect(cx(i) + 2.0, mid.round(), (cx(i + 1) - cx(i) - 4.0).max(1.0), 1.0, &solid(c.whitespace));
                        } else {
                            self.c.fill_rect((cx(i) + cw / 2.0 - 1.0).round(), (mid - 1.0).round(), 2.0, 2.0, &solid(c.whitespace));
                        }
                    }
                    i += 1;
                }
            }
            // Underlines.
            for (a, b, col, kind) in &style.underlines {
                let (xa, xb) = (cx(*a), cx((*b).max(*a + 1)).max(cx(*a) + cw));
                let uy = y + lh - 3.0;
                match kind {
                    Underline::Straight => self.c.fill_rect(xa, uy + 1.0, xb - xa, 1.0, &solid(*col)),
                    Underline::Dotted => {
                        let mut x = xa;
                        while x < xb {
                            self.c.fill_rect(x.round(), uy + 1.0, 1.0, 1.0, &solid(*col));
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
                        self.c.stroke(pb.finish(), &solid(*col), 1.0);
                    }
                }
            }
            // Text at the end of the line.
            if let Some((t, col)) = &style.eol {
                if style.eol_right {
                    eol_right.push((y, t.clone(), *col));
                } else {
                    font.draw(self.c, t, cx(chars.len()) + 3.0 * cw, base, px * 0.92, false, *col);
                }
            }
            // Cursors.
            if focused && look.cursor_on {
                for s in doc.sels() {
                    if s.head >= ls && s.head <= le {
                        let x = cx(s.head - ls).round();
                        self.c.fill_rect(x, y + 1.0, 2.0, lh - 2.0, &solid(c.cursor));
                    }
                }
            }
            if line == cur_line {
                resp.cursor_xy = (cx(primary.head.saturating_sub(ls).min(chars.len())), y);
            }
            // The gutter.
            if look.line_numbers {
                let n = (line + 1).to_string();
                let nx = r.x + gutter_w - GUTTER_PAD - n.len() as f32 * cw;
                let col = if line == cur_line { c.gutter_current } else { c.gutter_fg };
                font.draw(self.c, &n, nx, base, px, false, col);
            }
            if let Some(m) = style.gutter_mark {
                self.c.fill_rect(r.x + gutter_w - 4.0, y, 3.0, lh, &solid(m));
            }
        }
        // Right-aligned line ends (diagnostics), over the text, with a backing.
        for (y, t, col) in eol_right {
            let w = font.measure(&t, px * 0.92, false);
            let x = (text_r.x + text_r.w - w - 2.0 * TEXT_PAD).max(text_r.x + text_r.w * 0.4);
            self.c.fill_rect(x - TEXT_PAD, y, w + 2.0 * TEXT_PAD, lh, &solid(c.bg));
            font.draw(self.c, &t, x, y + ((lh - px * 1.17) / 2.0).max(0.0) + ascent, px * 0.92, false, col);
        }
        if cur_line < first || cur_line >= last {
            resp.cursor_xy = (-1000.0, -1000.0);
        }
        self.c.set_clip(old_clip);
        resp
    }
}
