//! The live part of the screens, so that a screen does what it is for with no code:
//!
//! - **bindings**: an attribute that starts with `@` takes the value of another component
//!   (`range="@blocks"`, `text="@map.code"`, `visible="@modes=1"`), and `{@…}` inside a text
//!   puts it there (`text="{@fonts}: {@fontmap.count} caracteres"`);
//! - **actions** of buttons and menu items: `action="copy|clear|select|type|close"` on a
//!   `target` (ids, the first shown one counts for `copy`) with a `value`;
//! - **sources** of lists: `source="fonts"` fills a list with the font families installed;
//! - the components that draw characters: `<charmap>` (a grid of characters to choose),
//!   `<glyph>` (one character, big, with the lines of the font) and `<keyboard>` (the keyboard
//!   on the screen, in the layout in use, typing into a field).

use super::*;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

/// What a `<charmap>` holds: the character chosen, the scroll, the characters shown (and what
/// they were made from), and whether the chosen one was copied.
#[derive(Debug, Default)]
pub(super) struct CharMap {
    pub selected: Option<char>,
    pub scroll: f32,
    pub key: Option<String>,
    pub chars: Vec<char>,
    pub copied: bool,
}

/// What a `<keyboard>` holds: Shift, the key lit (typed on the real keyboard) until when, and
/// the layout read from the configuration (with its date: read again only when it changes).
#[derive(Debug, Default)]
pub(super) struct Keys {
    pub shift: bool,
    pub lit: Option<(char, std::time::Instant)>,
    pub layout: Option<(Option<std::time::SystemTime>, String)>,
}

/// The lists filled by a source (`source="fonts"`): the thread reading it, and the item to
/// choose when it comes (`value`, or the one the code asked with `refresh`).
#[derive(Default)]
pub(super) struct Sources {
    pub reading: HashMap<usize, Receiver<Vec<String>>>,
    pub done: std::collections::HashSet<usize>,
    pub want: HashMap<usize, String>,
    pub fonts: HashMap<String, Option<Rc<glove_paint::Fonts>>>,
}

/// The items of a list: `label` or `label=value`.
pub(crate) fn items_of(s: &str) -> Vec<(String, String)> {
    s.split('|')
        .filter(|x| !x.is_empty())
        .map(|it| match it.split_once('=') {
            Some((l, v)) => (l.to_string(), v.to_string()),
            None => (it.to_string(), it.to_string()),
        })
        .collect()
}

/// The labels of the items (what the list shows).
pub(crate) fn labels_of(s: &str) -> Vec<String> {
    items_of(s).into_iter().map(|(l, _)| l).collect()
}

/// The characters of a `range`: `U+0021-U+007E`, `0x21-0x7E`, `A-Z`, one of them, or several
/// separated by commas. Empty (or `font`): all the ones the font has (no font: basic Latin).
pub(crate) fn chars_of(range: &str, font: Option<&glove_paint::Fonts>) -> Vec<char> {
    let range = range.trim();
    if range.is_empty() || range == "font" {
        return match font {
            Some(f) => f.chars().into_iter().filter(|c| !c.is_control() && !c.is_whitespace()).collect(),
            None => (0x21..=0x7E).filter_map(char::from_u32).collect(),
        };
    }
    let code = |s: &str| -> Option<u32> {
        let s = s.trim();
        if let Some(h) = s.strip_prefix("U+").or_else(|| s.strip_prefix("u+")).or_else(|| s.strip_prefix("0x")) {
            return u32::from_str_radix(h, 16).ok();
        }
        let mut cs = s.chars();
        match (cs.next(), cs.next()) {
            (Some(c), None) => Some(c as u32),
            _ => None,
        }
    };
    let mut out = Vec::new();
    for part in range.split(',') {
        let (a, b) = match part.trim().split_once('-').filter(|(a, _)| !a.is_empty()) {
            Some((a, b)) => (code(a), code(b)),
            None => (code(part), code(part)),
        };
        if let (Some(a), Some(b)) = (a, b) {
            out.extend((a.min(b)..=a.max(b).min(a.min(b) + 0x10000)).filter_map(char::from_u32).filter(|c| !c.is_control()));
        }
    }
    out
}

/// A value that counts as "yes" (a character, a text, `yes`); not: empty, `no`, `0`, `false`.
fn truthy(v: &str) -> bool {
    !matches!(v.trim(), "" | "no" | "0" | "false" | "gone" | "invisible")
}

/// The installed font families, by fontconfig (in a thread: there can be hundreds).
fn families() -> Vec<String> {
    let out = std::process::Command::new("fc-list").args([":", "family"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut v: Vec<String> = out.lines().filter_map(|l| l.split(',').next()).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    v.sort_by_key(|f| f.to_lowercase());
    v.dedup();
    v
}

/// The keyboard on the screen, row by row (without and with Shift).
const KEYS_BR: [(&str, &str); 4] = [("'1234567890-=", "\"!@#$%¨&*()_+"), ("qwertyuiop´[", "QWERTYUIOP`{"), ("asdfghjklç~]", "ASDFGHJKLÇ^}"), ("\\zxcvbnm,.;/", "|ZXCVBNM<>:?")];
const KEYS_US: [(&str, &str); 4] = [("`1234567890-=", "~!@#$%^&*()_+"), ("qwertyuiop[]\\", "QWERTYUIOP{}|"), ("asdfghjkl;'", "ASDFGHJKL:\""), ("zxcvbnm,./", "ZXCVBNM<>?")];

impl Form {
    // ---- Bindings ----------------------------------------------------------------------

    /// The value of a component, for a binding or an action: the item chosen of a list (its
    /// value, after `=`), the text of a field, the character of a `<charmap>`, `yes`/`no` of a
    /// checkbox. After a dot: `.index`, `.text` (the label of the item), `.count`, `.code`
    /// (`U+0041`), `.copied`.
    pub fn value_of(&self, expr: &str) -> String {
        let (id, m) = expr.split_once('.').unwrap_or((expr, ""));
        let Some(&i) = self.ids.get(id) else { return String::new() };
        let n = &self.nodes[i];
        if n.tag == "clock" {
            return super::clock::value(m);
        }
        let st = self.state.get(&i);
        let idx = match st {
            Some(State::Index(v)) => Some(*v),
            Some(State::Pick(v)) => *v,
            _ => None,
        };
        let listy = matches!(n.tag.as_str(), "list" | "dropdown" | "radio" | "segmented");
        let items: Vec<(String, String)> = match n.tag.as_str() {
            "segmented" if !n.children.is_empty() => n
                .children
                .iter()
                .map(|&c| {
                    let t = self.nodes[c].get("text").unwrap_or("").to_string();
                    let v = self.nodes[c].get("value").map_or_else(|| t.clone(), str::to_string);
                    (t, v)
                })
                .collect(),
            _ if listy => items_of(n.get("items").unwrap_or("")),
            _ => Vec::new(),
        };
        let val = match st {
            Some(State::Chars(c)) => c.selected.map(String::from).unwrap_or_default(),
            Some(State::Bool(b)) => (if *b { "yes" } else { "no" }).to_string(),
            Some(State::Num(v)) => v.to_string(),
            _ if listy => idx.and_then(|k| items.get(k)).map(|x| x.1.clone()).unwrap_or_default(),
            _ => self.text(id).to_string(),
        };
        match m {
            "index" => idx.map(|k| k.to_string()).unwrap_or_default(),
            "text" => idx.and_then(|k| items.get(k)).map_or(val, |x| x.0.clone()),
            "count" => match st {
                Some(State::Chars(c)) => c.chars.len().to_string(),
                _ => items.len().to_string(),
            },
            "code" => val.chars().next().map(|c| format!("U+{:04X}", c as u32)).unwrap_or_default(),
            "copied" => (if matches!(st, Some(State::Chars(c)) if c.copied) { "yes" } else { "no" }).to_string(),
            _ => val,
        }
    }

    /// `id`, `id.index`…, `id=value` or `id!=value` (the value, or the index of the item).
    fn eval(&self, e: &str) -> String {
        let is = |a: &str, b: &str| {
            let a = a.trim();
            let b = b.trim();
            self.value_of(a) == b || (!a.contains('.') && self.value_of(&format!("{a}.index")) == b)
        };
        if let Some((a, b)) = e.split_once("!=") {
            return (if is(a, b) { "no" } else { "yes" }).into();
        }
        if let Some((a, b)) = e.split_once('=') {
            return (if is(a, b) { "yes" } else { "no" }).into();
        }
        self.value_of(e.trim())
    }

    /// An attribute as written, with its bindings resolved; None: it has none.
    fn resolve(&self, raw: &str) -> Option<String> {
        if let Some(e) = raw.strip_prefix('@') {
            return Some(self.eval(e));
        }
        if !raw.contains("{@") {
            return None;
        }
        let mut out = String::new();
        let mut rest = raw;
        while let Some(a) = rest.find("{@") {
            out.push_str(&rest[..a]);
            let after = &rest[a + 2..];
            match after.find('}') {
                Some(b) => {
                    out.push_str(&self.eval(&after[..b]));
                    rest = &after[b + 1..];
                }
                None => {
                    out.push_str(&rest[a..]);
                    rest = "";
                }
            }
        }
        out.push_str(rest);
        Some(out)
    }

    /// Puts the values of the bindings into the attributes (each frame, before drawing); a
    /// change lays the screen out again.
    pub(super) fn apply_bindings(&mut self) {
        let mut changed = false;
        for i in 0..self.nodes.len().min(self.base.len()) {
            if !self.base[i].iter().any(|(_, v)| v.contains('@')) {
                continue;
            }
            for (k, raw) in self.base[i].clone() {
                let Some(v) = self.resolve(&raw) else { continue };
                let v = match k.as_str() {
                    "visible" => (if truthy(&v) { "yes" } else { "gone" }).to_string(),
                    "enabled" | "checked" | "bold" | "default" => (if truthy(&v) { "yes" } else { "no" }).to_string(),
                    _ => v,
                };
                if self.nodes[i].get(&k) == Some(v.as_str()) {
                    continue;
                }
                if k == "checked" {
                    if let Some(State::Bool(b)) = self.state.get_mut(&i) {
                        *b = v == "yes";
                    }
                }
                let attrs = &mut self.nodes[i].attrs;
                match attrs.iter_mut().find(|(a, _)| *a == k) {
                    Some(a) => a.1 = v,
                    None => attrs.push((k, v)),
                }
                changed = true;
            }
        }
        if changed {
            self.rebuild();
        }
    }

    // ---- Actions ----------------------------------------------------------------------

    /// Shown: not hidden, nor inside a hidden component or a hidden `<group>`.
    fn shown(&self, id: &str) -> bool {
        let Some(&i) = self.ids.get(id) else { return false };
        let mut k = Some(i);
        while let Some(j) = k {
            if Self::hidden(&self.nodes[j]) {
                return false;
            }
            k = self.nodes[j].parent;
        }
        !self.nodes.iter().any(|g| g.tag == "group" && Self::hidden(g) && g.get("ids").unwrap_or("").split([',', ' ']).any(|x| x == id))
    }

    /// What the buttons and menu items clicked in this frame do by their `action`.
    pub(super) fn run_actions(&mut self, ui: &mut Ui) {
        if self.design {
            return;
        }
        let clicked: Vec<usize> = self.events.iter().filter(|(_, k)| *k == EventKind::Clicked).map(|(i, _)| *i).collect();
        for i in clicked {
            let n = &self.nodes[i];
            let Some(action) = n.get("action").map(str::to_string) else { continue };
            let targets: Vec<String> = n.get("target").unwrap_or("").split([' ', ',']).filter(|s| !s.is_empty()).map(str::to_string).collect();
            let value = n.get("value").unwrap_or("").to_string();
            match action.as_str() {
                "close" => ui.close = true,
                "screenshot" => {
                    // `what`: area (drag), window (click) or screen; `delay`: seconds; `open`: in
                    // the Viewer to draw on it (yes when not said). Each one a binding too.
                    let attr = |k: &str| n.get(k).map(|r| self.resolve(r).unwrap_or_else(|| r.to_string()));
                    let what = attr("what").unwrap_or_default();
                    let ms = (attr("delay").and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(0.0).max(0.0) * 1000.0) as u64;
                    let open = attr("open").is_none_or(|o| truthy(&o));
                    match what.trim() {
                        "window" => ui.request_screenshot_window_in(ms, open),
                        // The window closes first: it is not in the picture.
                        "screen" => ui.request_screenshot(ms.max(400), open),
                        _ => ui.request_screenshot_area_in(ms, open),
                    }
                    ui.close = true;
                }
                "copy" => {
                    if let Some(t) = targets.iter().find(|t| self.shown(t) && !self.value_of(t).is_empty()) {
                        ui.copy(&self.value_of(t));
                        if let Some(State::Chars(c)) = self.ids.get(t.as_str()).and_then(|k| self.state.get_mut(k)) {
                            c.copied = true;
                        }
                    }
                }
                "clear" => {
                    for t in &targets {
                        match self.ids.get(t.as_str()).and_then(|k| self.state.get_mut(k)) {
                            Some(State::Text(s)) => s.clear(),
                            Some(State::Buf(b)) => *b = TextBuffer::new(""),
                            Some(State::Chars(c)) => c.selected = None,
                            Some(State::Pick(p)) => *p = None,
                            _ => {}
                        }
                    }
                }
                "select" => {
                    for t in &targets {
                        self.select_value(t, &value);
                    }
                }
                "type" => {
                    for t in &targets {
                        self.type_into(t, &value);
                    }
                }
                _ => {}
            }
        }
    }

    /// Chooses the item of a list (or segment) whose value, label or index is `v`.
    pub fn select_value(&mut self, id: &str, v: &str) -> bool {
        let Some(&i) = self.ids.get(id) else { return false };
        let n = &self.nodes[i];
        let items: Vec<(String, String)> = if n.tag == "segmented" && !n.children.is_empty() {
            n.children.iter().map(|&c| (self.nodes[c].get("text").unwrap_or("").to_string(), self.nodes[c].get("value").or(self.nodes[c].get("text")).unwrap_or("").to_string())).collect()
        } else {
            items_of(n.get("items").unwrap_or(""))
        };
        let k = items.iter().position(|(l, val)| val == v || l == v).or_else(|| v.trim().parse::<usize>().ok().filter(|k| *k < items.len()));
        match (k, self.state.get_mut(&i)) {
            (Some(k), Some(State::Index(x))) => *x = k,
            (Some(k), Some(State::Pick(x))) => *x = Some(k),
            _ => return false,
        }
        true
    }

    /// Types `t` at the end of a field (`\u{8}`: erases the last character).
    fn type_into(&mut self, id: &str, t: &str) {
        let Some(&i) = self.ids.get(id) else { return };
        match self.state.get_mut(&i) {
            Some(State::Text(s)) => {
                for c in t.chars() {
                    if c == '\u{8}' {
                        s.pop();
                    } else {
                        s.push(c);
                    }
                }
            }
            Some(State::Buf(b)) => {
                let mut s = b.text().to_string();
                for c in t.chars() {
                    if c == '\u{8}' {
                        s.pop();
                    } else {
                        s.push(c);
                    }
                }
                *b = TextBuffer::new(&s);
            }
            _ => {}
        }
    }

    // ---- Sources ----------------------------------------------------------------------

    /// Reads again the source of a list (a font was installed), and chooses `select` when it
    /// comes.
    pub fn refresh(&mut self, id: &str, select: Option<&str>) {
        let Some(&i) = self.ids.get(id) else { return };
        self.live.done.remove(&i);
        self.live.reading.remove(&i);
        if let Some(s) = select {
            self.live.want.insert(i, s.to_string());
        }
    }

    /// Starts the sources not read yet, and puts in the lists the ones that came.
    pub(super) fn poll_sources(&mut self, ui: &mut Ui) {
        for i in 0..self.nodes.len() {
            if self.nodes[i].get("source") != Some("fonts") || self.live.done.contains(&i) || self.live.reading.contains_key(&i) {
                continue;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(families());
            });
            self.live.reading.insert(i, rx);
        }
        let mut came = Vec::new();
        for (&i, rx) in &self.live.reading {
            match rx.try_recv() {
                Ok(v) => came.push((i, v)),
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.wake_after(std::time::Duration::from_millis(60)),
                Err(_) => came.push((i, Vec::new())),
            }
        }
        for (i, list) in came {
            self.live.reading.remove(&i);
            self.live.done.insert(i);
            let items = list.iter().map(|f| f.replace('|', " ")).collect::<Vec<_>>().join("|");
            // The one to choose: asked by the code, or the `value` (the first of them that is
            // installed: `value="DejaVu Sans|Noto Sans"`).
            let now = self.value_of_node(i);
            let want = self.live.want.remove(&i).or(if now.is_empty() { self.nodes[i].get("value").map(str::to_string) } else { Some(now) });
            for attrs in [&mut self.nodes[i].attrs, &mut self.base[i]] {
                match attrs.iter_mut().find(|(k, _)| k == "items") {
                    Some(a) => a.1 = items.clone(),
                    None => attrs.push(("items".into(), items.clone())),
                }
            }
            let pick = want.and_then(|w| w.split('|').find_map(|w| list.iter().position(|f| f == w))).or(if list.is_empty() { None } else { Some(0) });
            match self.state.get_mut(&i) {
                Some(State::Pick(p)) => *p = pick,
                Some(State::Index(x)) => *x = pick.unwrap_or(0),
                _ => {}
            }
            self.rebuild();
            ui.redraw = true;
        }
    }

    fn value_of_node(&self, i: usize) -> String {
        match self.nodes[i].get("id") {
            Some(id) => self.value_of(id),
            None => String::new(),
        }
    }

    /// A font family, read once (None: the font of the interface).
    fn family(&mut self, name: &str) -> Option<Rc<glove_paint::Fonts>> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        self.live.fonts.entry(name.to_string()).or_insert_with(|| glove_paint::Fonts::load_family(name).map(Rc::new)).clone()
    }

    // ---- The components ---------------------------------------------------------------

    /// `<charmap>`: the characters of `range` (or of the `font`), in cells; a click chooses, a
    /// double click copies (`copy="no"`: it does not).
    pub(super) fn draw_charmap(&mut self, ui: &mut Ui, i: usize) -> Option<EventKind> {
        use glove_paint::draw::{lighten, rrect, solid, vgrad};
        let n = &self.nodes[i];
        let cell = n.num("cell").unwrap_or(34.0).max(12.0);
        let px = n.num("size").unwrap_or((cell * 0.53).round());
        let font = n.get("font").unwrap_or("").to_string();
        let range = n.get("range").unwrap_or("").to_string();
        let copy_double = n.get("copy") != Some("no");
        let w = self.width(ui, n, ui.available_width().min(360.0));
        let h = self.height(n, 200.0);
        let full = ui.alloc(w, h);
        let fonts = self.family(&font);
        let key = format!("{range}\u{1}{font}");
        let Some(State::Chars(cm)) = self.state.get_mut(&i) else { return None };
        if cm.key.as_deref() != Some(key.as_str()) {
            cm.key = Some(key);
            cm.chars = chars_of(&range, fonts.as_deref());
            cm.scroll = 0.0;
            if cm.selected.is_some_and(|c| !cm.chars.contains(&c)) {
                cm.selected = None;
            }
            cm.copied = false;
        }
        let per_row = ((full.w - crate::SCROLLBAR_W) / cell).floor().max(1.0) as usize;
        // The cells take the whole width (no empty strip at the end of the rows).
        let cw = ((full.w - crate::SCROLLBAR_W) / per_row as f32).max(cell);
        let rows = cm.chars.len().div_ceil(per_row);
        let grid = ui.scroll_area(full, &mut cm.scroll, rows as f32 * cell, cell);
        let first = (cm.scroll / cell).floor() as usize;
        let visible = (grid.h / cell).ceil() as usize + 1;
        let mut event = None;
        for (k, ch) in cm.chars.iter().enumerate().skip(first * per_row).take(visible * per_row) {
            let (col, row) = (k % per_row, k / per_row);
            let y = grid.y + row as f32 * cell - cm.scroll;
            let (top, bot) = (y.max(grid.y), (y + cell).min(grid.y + grid.h));
            if bot > top {
                let r = ui.hit(Rect::new(grid.x + col as f32 * cw, top, cw, bot - top));
                if r.pressed && !self.design {
                    if cm.selected != Some(*ch) {
                        cm.selected = Some(*ch);
                        cm.copied = false;
                        event = Some(EventKind::Changed);
                    }
                    if r.double {
                        if copy_double {
                            ui.copy(&ch.to_string());
                            cm.copied = true;
                        }
                        event = Some(EventKind::Clicked);
                    }
                }
            }
        }
        let (sel, off, accent) = (cm.selected, cm.scroll, ui.theme.accent);
        let (bg, ink, line, edge) = (ui.theme.list_bg, ui.theme.text, ui.theme.separator, ui.theme.control_border);
        let chars = &cm.chars;
        ui.clipped(0x6368_6172 ^ i as u64, grid, |c, ui_fonts| {
            c.clear(bg);
            let f = fonts.as_deref().unwrap_or(ui_fonts);
            for (k, ch) in chars.iter().enumerate().skip(first * per_row).take(visible * per_row) {
                let (col, row) = (k % per_row, k / per_row);
                let (x, y) = ((col as f32 * cw).round(), row as f32 * cell - off);
                let w = ((col + 1) as f32 * cw).round() - x;
                let on = sel == Some(*ch);
                if on {
                    c.fill_rect(x, y, w, cell, &vgrad(y, y + cell, &[(0.0, lighten(accent, 0.2)), (1.0, accent)]));
                }
                let s = ch.to_string();
                let tw = f.measure(&s, px, false);
                f.draw(c, &s, x + (w - tw) / 2.0, y + (cell + px * 0.7) / 2.0, px, false, if on { Color::WHITE } else { ink });
                c.hline(x, y + cell - 1.0, w, line);
                c.vline(x + w - 1.0, y, cell, line);
            }
        });
        ui.c.stroke(rrect(full.x - 0.5, full.y - 0.5, full.w + 1.0, full.h + 1.0, 0.0), &solid(edge), 1.0);
        event
    }

    /// `<glyph>`: its `text` (one character) big, in its `font`; `lines="yes"`: with the lines
    /// of the font (ascent, capitals, x height, baseline, descent).
    pub(super) fn draw_glyph(&mut self, ui: &mut Ui, i: usize) {
        use glove_paint::draw::{rgba, rrect, solid};
        let n = &self.nodes[i];
        let text: String = n.get("text").unwrap_or("").chars().take(2).collect();
        let font = n.get("font").unwrap_or("").to_string();
        let lines = n.yes("lines", false);
        let size = n.num("size");
        let w = self.width(ui, n, 84.0);
        let h = self.height(n, 84.0);
        let r = ui.alloc(w, h);
        let fonts = self.family(&font);
        let (bg, ink, edge) = (ui.theme.list_bg, ui.theme.text, ui.theme.control_border);
        ui.c.fill(rrect(r.x, r.y, r.w, r.h, 6.0), &solid(bg));
        ui.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 6.0), &solid(edge), 1.0);
        if text.is_empty() {
            return;
        }
        let px = size.unwrap_or(if lines { (r.h * 0.5).min(r.w * 0.6) } else { (r.h * 0.62).min(r.w * 0.7) });
        let f: &glove_paint::Fonts = fonts.as_deref().unwrap_or(ui.fonts);
        let (asc, desc, xh, caps) = f.v_metrics(px);
        let tw = f.measure(&text, px, false);
        if lines {
            // The baseline so that the ascent and the descent fit in the box.
            let base = (r.y + (r.h - (asc + desc)) / 2.0 + asc).round();
            let mut line = |y: f32, label: &str, color: Color| {
                ui.c.hline(r.x + 6.0, y.round(), r.w - 12.0, color);
                ui.fonts.draw(ui.c, label, r.x + 8.0, y.round() - 2.0, 9.0, false, color);
            };
            line(base - asc, crate::tr!("subida"), rgba(170, 170, 200, 255));
            if caps > 0.0 {
                line(base - caps, crate::tr!("maiúsculas"), rgba(120, 160, 220, 255));
            }
            if xh > 0.0 {
                line(base - xh, crate::tr!("altura do x"), rgba(90, 170, 120, 255));
            }
            line(base, crate::tr!("linha de base"), rgba(210, 90, 80, 255));
            line(base + desc, crate::tr!("descida"), rgba(170, 170, 200, 255));
            // A little right of the middle: the names of the lines are on the left.
            let f: &glove_paint::Fonts = fonts.as_deref().unwrap_or(ui.fonts);
            f.draw(ui.c, &text, (r.x + (r.w - tw) / 2.0 + 14.0).min(r.x + r.w - tw - 6.0), base, px, false, ink);
        } else {
            let base = r.y + (r.h + asc - desc) / 2.0;
            f.draw(ui.c, &text, r.x + (r.w - tw) / 2.0, base.round(), px, false, ink);
        }
    }

    /// `<keyboard>`: the keyboard on the screen in the `layout` (`auto`: the one of Glove), with
    /// Shift, space and erase; a key clicked types into the `target` field, and a key typed on
    /// the real keyboard lights.
    pub(super) fn draw_keyboard(&mut self, ui: &mut Ui, i: usize) -> Option<EventKind> {
        use glove_paint::draw::{rgba, rrect, solid, vgrad};
        let n = &self.nodes[i];
        let layout = n.get("layout").unwrap_or("auto").to_string();
        let target = n.get("target").unwrap_or("").to_string();
        let w = self.width(ui, n, ui.available_width().min(560.0));
        let h = self.height(n, 220.0);
        let r = ui.alloc(w, h);
        let Some(State::Keys(k)) = self.state.get_mut(&i) else { return None };
        let layout = if layout == "auto" {
            let path = glove_config::path();
            let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            if k.layout.as_ref().is_none_or(|(s, _)| *s != stamp) {
                k.layout = Some((stamp, glove_config::Config::load().keyboard.layout));
            }
            k.layout.as_ref().map_or(String::new(), |(_, l)| l.clone())
        } else {
            layout
        };
        let rows = if layout == "br" { KEYS_BR } else { KEYS_US };
        if let Some(ch) = ui.typed().chars().last() {
            k.lit = Some((ch, std::time::Instant::now() + std::time::Duration::from_millis(350)));
        }
        let lit = k.lit.filter(|(_, t)| std::time::Instant::now() < *t).map(|(c, _)| c);
        if lit.is_some() {
            ui.wake_after(std::time::Duration::from_millis(120));
        }
        ui.c.fill(rrect(r.x, r.y, r.w, r.h, 8.0), &vgrad(r.y, r.y + r.h, &[(0.0, rgba(214, 216, 222, 255)), (1.0, rgba(180, 184, 192, 255))]));
        ui.c.stroke(rrect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, 8.0), &solid(rgba(110, 112, 120, 255)), 1.0);
        let key = ((r.w - 24.0) / 14.0).floor();
        let kh = key.min((r.h - 24.0) / 5.0);
        // The keys in the middle of the height (a tall area: the room shared above and below).
        let r = Rect::new(r.x, r.y + ((r.h - 20.0 - 5.0 * kh) / 2.0 - 2.0).max(0.0), r.w, r.h);
        let mut typed: Option<String> = None;
        for (ri, (normal, shifted)) in rows.iter().enumerate() {
            let keys: Vec<char> = if k.shift { shifted.chars().collect() } else { normal.chars().collect() };
            let indent = [0.0, 0.5, 0.75, 1.25][ri] * key;
            for (ki, ch) in keys.iter().enumerate() {
                let kr = Rect::new(r.x + 12.0 + indent + ki as f32 * key, r.y + 12.0 + ri as f32 * kh, key - 4.0, kh - 4.0);
                let on = lit == Some(*ch) || lit.is_some_and(|l| l.to_lowercase().eq(ch.to_lowercase()));
                if ui.key_button(kr, &ch.to_string(), 14.0, on) {
                    typed = Some(ch.to_string());
                }
            }
        }
        let y5 = r.y + 12.0 + 4.0 * kh;
        if ui.key_button(Rect::new(r.x + 12.0, y5, key * 2.5 - 4.0, kh - 4.0), "Shift", 12.0, k.shift) {
            k.shift = !k.shift;
        }
        if ui.key_button(Rect::new(r.x + 12.0 + key * 3.0, y5, key * 7.0 - 4.0, kh - 4.0), crate::tr!("espaço"), 12.0, lit == Some(' ')) {
            typed = Some(" ".into());
        }
        if ui.key_button(Rect::new(r.x + 12.0 + key * 10.5, y5, key * 2.5 - 4.0, kh - 4.0), "⌫", 14.0, false) {
            typed = Some("\u{8}".into());
        }
        let t = typed?;
        if t != "\u{8}" {
            // Shift holds for one key, as on the real keyboard.
            k.shift = false;
        }
        if !self.design {
            self.type_into(&target, &t);
        }
        Some(EventKind::Changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ranges() {
        assert_eq!(chars_of("A-C", None), vec!['A', 'B', 'C']);
        assert_eq!(chars_of("U+0041-U+0042, 0x61", None), vec!['A', 'B', 'a']);
        assert_eq!(chars_of("", None).len(), 0x7E - 0x21 + 1);
        assert_eq!(items_of("Grego=U+0391-U+03C9|Setas"), vec![("Grego".into(), "U+0391-U+03C9".into()), ("Setas".into(), "Setas".into())]);
    }

    #[test]
    fn the_bindings_and_actions() {
        let src = r#"<screen><column>
            <list id="blocks" items="Latim=A-C|Grego=U+0391-U+0393" selected="1"/>
            <segmented id="modes"><segment text="Map"/><segment text="Keys" value="kbd"/></segmented>
            <charmap id="map" range="@blocks"/>
            <label id="code" text="{@map.code} · {@map.count}"/>
            <label id="kbd" text="k" visible="@modes=1"/>
            <field id="typed"/>
            <button id="clear" text="x" action="clear" target="typed"/>
        </column></screen>"#;
        let mut f = Form::parse(src).unwrap();
        f.apply_bindings();
        assert_eq!(f.node("map").unwrap().attr("range"), Some("U+0391-U+0393"));
        assert_eq!(f.node("kbd").unwrap().attr("visible"), Some("gone"));
        assert!(f.select_value("modes", "kbd"));
        f.apply_bindings();
        assert_eq!(f.node("kbd").unwrap().attr("visible"), Some("yes"));
        if let Some(State::Chars(c)) = f.ids.get("map").and_then(|i| f.state.get_mut(i)) {
            c.selected = Some('Β');
            c.chars = chars_of("U+0391-U+0393", None);
        }
        f.apply_bindings();
        assert_eq!(f.node("code").unwrap().attr("text"), Some("U+0392 · 3"));
        f.type_into("typed", "ab\u{8}c");
        assert_eq!(f.text("typed"), "ac");
    }
}
