//! More of [`CodeDoc`]: snippets with fields (Tab goes from one to the next), folded regions and
//! bookmarks that follow the edits, line operations (join, sort, case, trailing spaces, block
//! comments), the matching bracket and growing the selection (Shift+Alt+→).

use super::*;

/// A snippet being filled: its fields in Tab order, each with its ranges (several when the same
/// number repeats in the snippet, or with several cursors), and which one is selected. The last
/// one is where the cursor ends (`$0`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnippetSession {
    pub stops: Vec<Vec<(usize, usize)>>,
    /// The choices of each field (`${1|a,b|}`), empty when it has none.
    pub choices: Vec<Vec<String>>,
    pub at: usize,
}

/// A snippet read: its text, and its fields as (number, start, end, choices) in chars of the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedSnippet {
    pub text: String,
    pub fields: Vec<(u32, usize, usize, Vec<String>)>,
}

/// Reads a snippet in the syntax of VS Code, Zed and LSP: `$1`, `${1:text}` (nested too),
/// `${1|a,b|}`, `$0`, the variables (`$TM_FILENAME`, `${CURRENT_YEAR}`, `${NAME:default}`) that
/// `var` knows, and `\$`, `\}`, `\\`. A number used again without text repeats the text of the
/// first one (`${1:i} … $1`).
pub fn parse_snippet(s: &str, var: &dyn Fn(&str) -> Option<String>) -> ParsedSnippet {
    let chars: Vec<char> = s.chars().collect();
    let mut defaults: HashMap<u32, String> = HashMap::new();
    // First pass: the text of each number; second: mirrors take it.
    let mut first = ParsedSnippet::default();
    let mut i = 0;
    parse_into(&chars, &mut i, &mut first, false, var, &HashMap::new());
    for (n, a, b, _) in &first.fields {
        let t: String = first.text.chars().skip(*a).take(b - a).collect();
        if !t.is_empty() {
            defaults.entry(*n).or_insert(t);
        }
    }
    let mut out = ParsedSnippet::default();
    let mut i = 0;
    parse_into(&chars, &mut i, &mut out, false, var, &defaults);
    out
}

fn parse_into(c: &[char], i: &mut usize, out: &mut ParsedSnippet, nested: bool, var: &dyn Fn(&str) -> Option<String>, defaults: &HashMap<u32, String>) {
    let len_of = |s: &str| s.chars().count();
    while *i < c.len() {
        let ch = c[*i];
        if ch == '\\' && *i + 1 < c.len() && matches!(c[*i + 1], '$' | '}' | '\\' | ',' | '|') {
            out.text.push(c[*i + 1]);
            *i += 2;
            continue;
        }
        if ch == '}' && nested {
            *i += 1;
            return;
        }
        if ch != '$' || *i + 1 >= c.len() {
            out.text.push(ch);
            *i += 1;
            continue;
        }
        let next = c[*i + 1];
        if next.is_ascii_digit() {
            // $1
            let mut j = *i + 1;
            while j < c.len() && c[j].is_ascii_digit() {
                j += 1;
            }
            let n: u32 = c[*i + 1..j].iter().collect::<String>().parse().unwrap_or(0);
            *i = j;
            let start = len_of(&out.text);
            if let Some(d) = defaults.get(&n) {
                out.text.push_str(d);
            }
            out.fields.push((n, start, len_of(&out.text), Vec::new()));
            continue;
        }
        if next == '{' {
            let mut j = *i + 2;
            if j < c.len() && c[j].is_ascii_digit() {
                while j < c.len() && c[j].is_ascii_digit() {
                    j += 1;
                }
                let n: u32 = c[*i + 2..j].iter().collect::<String>().parse().unwrap_or(0);
                let start = len_of(&out.text);
                match c.get(j) {
                    Some(':') => {
                        *i = j + 1;
                        let at = out.fields.len();
                        out.fields.push((n, start, start, Vec::new()));
                        parse_into(c, i, out, true, var, defaults);
                        out.fields[at].2 = len_of(&out.text);
                    }
                    Some('|') => {
                        // ${1|a,b|}
                        let mut k = j + 1;
                        let mut items = vec![String::new()];
                        while k < c.len() && !(c[k] == '|' && c.get(k + 1) == Some(&'}')) {
                            if c[k] == '\\' && k + 1 < c.len() {
                                items.last_mut().unwrap().push(c[k + 1]);
                                k += 2;
                                continue;
                            }
                            if c[k] == ',' {
                                items.push(String::new());
                            } else {
                                items.last_mut().unwrap().push(c[k]);
                            }
                            k += 1;
                        }
                        *i = (k + 2).min(c.len());
                        out.text.push_str(&items[0]);
                        out.fields.push((n, start, len_of(&out.text), items));
                    }
                    Some('/') => {
                        // A transform (${1/a/b/}): shown as the field's text, not edited.
                        let mut k = j;
                        let mut slashes = 0;
                        while k < c.len() && !(c[k] == '}' && slashes >= 3) {
                            if c[k] == '\\' {
                                k += 1;
                            } else if c[k] == '/' {
                                slashes += 1;
                            }
                            k += 1;
                        }
                        *i = (k + 1).min(c.len());
                        if let Some(d) = defaults.get(&n) {
                            out.text.push_str(d);
                        }
                    }
                    _ => {
                        *i = (j + 1).min(c.len());
                        if let Some(d) = defaults.get(&n) {
                            out.text.push_str(d);
                        }
                        out.fields.push((n, start, len_of(&out.text), Vec::new()));
                    }
                }
                continue;
            }
            // ${NAME} or ${NAME:default}
            while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_') {
                j += 1;
            }
            let name: String = c[*i + 2..j].iter().collect();
            if name.is_empty() {
                out.text.push('$');
                *i += 1;
                continue;
            }
            let value = var(&name);
            if c.get(j) == Some(&':') {
                *i = j + 1;
                let mark = out.text.len();
                let fields = out.fields.len();
                parse_into(c, i, out, true, var, defaults);
                if let Some(v) = value {
                    out.text.truncate(mark);
                    out.fields.truncate(fields);
                    out.text.push_str(&v);
                }
            } else {
                *i = c.iter().skip(j).position(|&x| x == '}').map_or(c.len(), |p| j + p + 1);
                out.text.push_str(&value.unwrap_or_default());
            }
            continue;
        }
        if next.is_ascii_alphabetic() || next == '_' {
            let mut j = *i + 1;
            while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_') {
                j += 1;
            }
            let name: String = c[*i + 1..j].iter().collect();
            match var(&name) {
                Some(v) => out.text.push_str(&v),
                // Not a variable: the text stays (as in VS Code).
                None => out.text.push_str(&format!("${name}")),
            }
            *i = j;
            continue;
        }
        out.text.push('$');
        *i += 1;
    }
}

/// Where a position goes after a change (in the text before it): `right` says whether an
/// insertion exactly there goes before it (the position moves) or after it.
fn map_pos(p: usize, c: &Change, right: bool) -> usize {
    let rem = c.removed.chars().count();
    let ins = c.inserted.chars().count();
    if p < c.start {
        p
    } else if p > c.start + rem || (p == c.start + rem && rem > 0) {
        p + ins - rem
    } else if p == c.start && rem == 0 {
        if right {
            p + ins
        } else {
            p
        }
    } else if right {
        c.start + ins
    } else {
        c.start
    }
}

/// The chars that open and close brackets.
const OPEN: [char; 3] = ['(', '[', '{'];
const CLOSE: [char; 3] = [')', ']', '}'];
/// How far the bracket search goes (chars).
const BRACKET_REACH: usize = 200_000;

impl CodeDoc {
    // ------------------------------------------------------------------
    // Tracking: snippet fields, folds and bookmarks follow the changes.
    // ------------------------------------------------------------------

    /// Moves the tracked positions with the changes (in the order they were applied).
    pub(super) fn track(&mut self, changes: &[Change]) {
        if let Some(sn) = &mut self.snippet {
            for c in changes {
                for (k, stop) in sn.stops.iter_mut().enumerate() {
                    let active = k == sn.at;
                    for r in stop.iter_mut() {
                        let a = map_pos(r.0, c, !active);
                        let b = map_pos(r.1, c, active).max(a);
                        *r = (a, b);
                    }
                }
            }
        }
        if !self.folds.is_empty() {
            for c in changes {
                let rem = c.removed.chars().count();
                // A change that crosses the edge of a fold opens it.
                self.folds.retain(|&(a, b)| {
                    let inside = c.start > a && c.start + rem <= b;
                    let outside = c.start + rem <= a || c.start > b;
                    inside || outside
                });
                for f in self.folds.iter_mut() {
                    *f = (map_pos(f.0, c, false), map_pos(f.1, c, false));
                }
            }
        }
        if !self.marks.is_empty() {
            for c in changes {
                for m in self.marks.iter_mut() {
                    *m = map_pos(*m, c, false);
                }
            }
            // A mark stays at the start of its line.
            let mut marks: Vec<usize> = self.marks.iter().map(|&m| self.line_start(self.line_of(m))).collect();
            marks.sort_unstable();
            marks.dedup();
            self.marks = marks;
        }
    }

    // ------------------------------------------------------------------
    // Snippets
    // ------------------------------------------------------------------

    /// Puts a snippet at every cursor (replacing the selections): its lines get the indent of the
    /// cursor's line, a tab in it is one indent level, and the first field is selected (Tab goes
    /// to the next one, Shift+Tab back, Esc or a click away ends it).
    pub fn insert_snippet(&mut self, body: &str, var: &dyn Fn(&str) -> Option<String>) {
        let p = parse_snippet(body, var);
        let unit = self.indent_unit();
        let mut edits = Vec::new();
        // Per cursor: the text to insert and where each field went.
        let mut placed: Vec<(usize, Vec<(u32, usize, usize, Vec<String>)>)> = Vec::new();
        let mut delta: isize = 0;
        let sels = self.sels.clone();
        for s in &sels {
            let line = self.line_of(s.start());
            let indent: String = self.line_text(line).chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            // The text with its indent, and where each old offset went.
            let mut text = String::new();
            let mut map = Vec::with_capacity(p.text.chars().count() + 1);
            let mut n = 0usize;
            for ch in p.text.chars() {
                map.push(n);
                match ch {
                    '\n' => {
                        text.push('\n');
                        text.push_str(&indent);
                        n += 1 + indent.chars().count();
                    }
                    '\t' => {
                        text.push_str(&unit);
                        n += unit.chars().count();
                    }
                    c => {
                        text.push(c);
                        n += 1;
                    }
                }
            }
            map.push(n);
            let base = (s.start() as isize + delta) as usize;
            let fields = p.fields.iter().map(|(num, a, b, ch)| (*num, base + map[*a], base + map[*b], ch.clone())).collect();
            placed.push((base + n, fields));
            delta += n as isize - (s.end() - s.start()) as isize;
            edits.push((s.start(), s.end(), text));
        }
        // The fields in Tab order: 1, 2, … then 0 (or the end of the text).
        let mut numbers: Vec<u32> = p.fields.iter().map(|f| f.0).filter(|n| *n > 0).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let mut stops: Vec<Vec<(usize, usize)>> = Vec::new();
        let mut choices: Vec<Vec<String>> = Vec::new();
        for n in &numbers {
            let mut ranges = Vec::new();
            let mut ch = Vec::new();
            for (_, fields) in &placed {
                for (num, a, b, c) in fields {
                    if num == n {
                        ranges.push((*a, *b));
                        if ch.is_empty() {
                            ch = c.clone();
                        }
                    }
                }
            }
            stops.push(ranges);
            choices.push(ch);
        }
        let end: Vec<(usize, usize)> = placed
            .iter()
            .map(|(end, fields)| fields.iter().find(|f| f.0 == 0).map(|f| (f.1, f.2)).unwrap_or((*end, *end)))
            .collect();
        let first = stops.first().cloned().unwrap_or_else(|| end.clone());
        let after: Vec<Sel> = first.iter().map(|&(a, b)| Sel::new(a, b)).collect();
        self.snippet = None;
        self.apply_edits_then(edits, after);
        self.break_undo();
        if !stops.is_empty() {
            stops.push(end);
            choices.push(Vec::new());
            self.snippet = Some(SnippetSession { stops, choices, at: 0 });
        }
    }

    pub fn snippet_active(&self) -> bool {
        self.snippet.is_some()
    }

    /// The choices of the selected field, if it has any.
    pub fn snippet_choices(&self) -> &[String] {
        match &self.snippet {
            Some(s) => s.choices.get(s.at).map(|c| c.as_slice()).unwrap_or(&[]),
            None => &[],
        }
    }

    /// Goes to the next field (or the one before); past the last, the snippet ends with the
    /// cursor at its end. False when there is no snippet.
    pub fn snippet_next(&mut self, back: bool) -> bool {
        let Some(sn) = &mut self.snippet else { return false };
        if back {
            if sn.at == 0 {
                return true;
            }
            sn.at -= 1;
        } else {
            sn.at += 1;
        }
        let at = sn.at;
        let ranges = sn.stops.get(at).cloned().unwrap_or_default();
        let last = at + 1 >= sn.stops.len();
        if !ranges.is_empty() {
            self.sels = ranges.iter().map(|&(a, b)| Sel::new(a, b)).collect();
            self.primary = self.sels.len() - 1;
            self.normalize();
        }
        if last {
            self.snippet = None;
        }
        self.break_undo();
        true
    }

    /// Ends the snippet when the cursor left the selected field (a click, a move away).
    pub fn snippet_check(&mut self) {
        let Some(sn) = &self.snippet else { return };
        let Some(ranges) = sn.stops.get(sn.at) else {
            self.snippet = None;
            return;
        };
        let h = self.primary_sel().head;
        if !ranges.iter().any(|&(a, b)| a <= h && h <= b) {
            self.snippet = None;
        }
    }

    pub fn end_snippet(&mut self) -> bool {
        self.snippet.take().is_some()
    }

    // ------------------------------------------------------------------
    // Folds
    // ------------------------------------------------------------------

    /// The lines a fold at `line` would hide, by the indent (the lines after it with more
    /// indent, without the blank ones at the end); None when there are none.
    pub fn fold_range_at(&self, line: usize) -> Option<(usize, usize)> {
        if let Some(r) = self.server_fold(line) {
            return Some(r);
        }
        let n = self.lines();
        let indent_of = |l: usize| -> Option<usize> {
            let t = self.line_text(l);
            if t.trim().is_empty() {
                return None;
            }
            Some(self.col_of(self.line_start(l) + t.chars().take_while(|c| *c == ' ' || *c == '\t').count()))
        };
        let base = indent_of(line)?;
        let mut last = line;
        let mut l = line + 1;
        while l < n {
            match indent_of(l) {
                Some(i) if i <= base => break,
                Some(_) => last = l,
                None => {}
            }
            l += 1;
        }
        (last > line).then_some((line, last))
    }

    /// Whether the line can be folded (the next line with text has more indent).
    pub fn foldable(&self, line: usize) -> bool {
        if self.server_fold(line).is_some() {
            return true;
        }
        let t = self.line_text(line);
        if t.trim().is_empty() {
            return false;
        }
        let base = self.col_of(self.line_start(line) + t.chars().take_while(|c| *c == ' ' || *c == '\t').count());
        let mut l = line + 1;
        let n = self.lines().min(line + 200);
        while l < n {
            let u = self.line_text(l);
            if !u.trim().is_empty() {
                return self.col_of(self.line_start(l) + u.chars().take_while(|c| *c == ' ' || *c == '\t').count()) > base;
            }
            l += 1;
        }
        false
    }

    /// The region of the language server that starts at `line` (the longest), while the text
    /// is the one they came for.
    fn server_fold(&self, line: usize) -> Option<(usize, usize)> {
        if self.fold_ranges_version != self.version {
            return None;
        }
        let n = self.lines();
        self.fold_ranges.iter().filter(|r| r.0 == line && r.1 > line && r.1 < n).max_by_key(|r| r.1).copied()
    }

    /// The folded regions, as (header line, last hidden line).
    pub fn fold_lines(&self) -> Vec<(usize, usize)> {
        self.folds.iter().map(|&(a, b)| (self.line_of(a), self.line_of(b))).filter(|(a, b)| b > a).collect()
    }

    /// Whether `line` is the header of a fold.
    pub fn is_folded(&self, line: usize) -> bool {
        self.folds.iter().any(|&(a, _)| self.line_of(a) == line)
    }

    /// Folds the lines `first+1..=last` under the header `first`.
    pub fn fold_lines_range(&mut self, first: usize, last: usize) {
        if last <= first || last >= self.lines() {
            return;
        }
        let a = self.line_end(first);
        let b = self.line_end(last);
        self.folds.retain(|&(x, y)| !(x >= a && y <= b) || (x, y) == (a, b));
        if !self.folds.contains(&(a, b)) {
            self.folds.push((a, b));
        }
        self.folds.sort_unstable();
        // The cursors inside go to the header.
        let sels: Vec<Sel> = self.sels.iter().map(|s| if s.head > a && s.head <= b { Sel::cursor(a) } else { *s }).collect();
        self.sels = sels;
        self.normalize();
    }

    /// Folds the region at the line (or the one that holds it). False when there is none.
    pub fn fold_at(&mut self, line: usize) -> bool {
        let mut l = line;
        loop {
            if let Some((a, b)) = self.fold_range_at(l) {
                if b >= line && !self.is_folded(l) {
                    self.fold_lines_range(a, b);
                    return true;
                }
            }
            if l == 0 {
                return false;
            }
            // The line that holds this one: the first above with less indent.
            let t = self.line_text(l);
            let ind = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            let mut k = l;
            let mut found = None;
            while k > 0 {
                k -= 1;
                let u = self.line_text(k);
                if !u.trim().is_empty() && u.chars().take_while(|c| *c == ' ' || *c == '\t').count() < ind.max(1) {
                    found = Some(k);
                    break;
                }
            }
            match found {
                Some(k) => l = k,
                None => return false,
            }
            if t.trim().is_empty() && l == line {
                return false;
            }
        }
    }

    /// Opens the folds at the line (its header, or the one that hides it).
    pub fn unfold_at(&mut self, line: usize) -> bool {
        let n = self.folds.len();
        let folds: Vec<(usize, usize)> = self.folds.clone();
        self.folds = folds
            .into_iter()
            .filter(|&(a, b)| {
                let (la, lb) = (self.line_of(a), self.line_of(b));
                !(la <= line && line <= lb)
            })
            .collect();
        self.folds.len() != n
    }

    pub fn toggle_fold(&mut self, line: usize) {
        if !self.unfold_at(line) {
            self.fold_at(line);
        }
    }

    /// Folds every region (`level` 0) or only the regions at that depth of indent (1: the
    /// outermost).
    pub fn fold_all(&mut self, level: usize) {
        let n = self.lines();
        let unit = self.tab_size.max(1);
        let mut l = 0;
        let mut ranges = Vec::new();
        while l < n {
            if let Some((a, b)) = self.fold_range_at(l) {
                let t = self.line_text(l);
                let depth = self.col_of(self.line_start(l) + t.chars().take_while(|c| *c == ' ' || *c == '\t').count()) / unit + 1;
                if level == 0 || depth == level {
                    ranges.push((a, b));
                    if level != 0 {
                        l = b + 1;
                        continue;
                    }
                }
            }
            l += 1;
        }
        for (a, b) in ranges {
            let (x, y) = (self.line_end(a), self.line_end(b));
            if !self.folds.contains(&(x, y)) {
                self.folds.push((x, y));
            }
        }
        self.folds.sort_unstable();
        let folds = self.folds.clone();
        let sels: Vec<Sel> = self.sels.iter().map(|s| folds.iter().find(|&&(a, b)| s.head > a && s.head <= b).map_or(*s, |&(a, _)| Sel::cursor(a))).collect();
        self.sels = sels;
        self.normalize();
    }

    pub fn unfold_all(&mut self) {
        self.folds.clear();
    }

    /// Opens the folds that hide a cursor (after a search, a go to line).
    pub fn unfold_cursors(&mut self) {
        if self.folds.is_empty() {
            return;
        }
        let heads: Vec<usize> = self.sels.iter().map(|s| s.head).collect();
        self.folds.retain(|&(a, b)| !heads.iter().any(|&h| h > a && h <= b));
    }

    // ------------------------------------------------------------------
    // Bookmarks
    // ------------------------------------------------------------------

    /// The lines with a bookmark.
    pub fn mark_lines(&self) -> Vec<usize> {
        self.marks.iter().map(|&m| self.line_of(m)).collect()
    }

    /// Puts or takes a bookmark on the cursor's line.
    pub fn toggle_mark(&mut self) {
        let line = self.line_of(self.primary_sel().head);
        let at = self.line_start(line);
        if let Some(i) = self.marks.iter().position(|&m| m == at) {
            self.marks.remove(i);
        } else {
            self.marks.push(at);
            self.marks.sort_unstable();
        }
    }

    /// Goes to the next (or the previous) bookmark, around the end. False with none.
    pub fn goto_mark(&mut self, back: bool) -> bool {
        if self.marks.is_empty() {
            return false;
        }
        let line = self.line_of(self.primary_sel().head);
        let lines = self.mark_lines();
        let to = if back { lines.iter().rev().find(|&&l| l < line).or(lines.last()) } else { lines.iter().find(|&&l| l > line).or(lines.first()) };
        if let Some(&l) = to {
            let p = self.line_start(l);
            self.set_cursor(p, false);
            self.unfold_cursors();
        }
        true
    }

    pub fn clear_marks(&mut self) {
        self.marks.clear();
    }

    // ------------------------------------------------------------------
    // Lines
    // ------------------------------------------------------------------

    /// Joins each line with the next one (or the selected lines with each other), with one space.
    pub fn join_lines(&mut self) {
        let mut edits = Vec::new();
        for (a, b) in self.line_blocks() {
            let b = if b == a { a + 1 } else { b };
            if b >= self.lines() {
                continue;
            }
            for l in a..b {
                let end = self.line_end(l);
                let next = self.line_start(l + 1);
                let t = self.line_text(l + 1);
                let lead = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
                let rest = t.trim_start();
                let this = self.line_text(l);
                let trail = this.chars().rev().take_while(|c| *c == ' ' || *c == '\t').count();
                let sep = if rest.is_empty() || this.trim_end().is_empty() || rest.starts_with([')', ']', '}', ',', ';', '.']) { "" } else { " " };
                edits.push((end - trail, next + lead, sep.to_string()));
            }
        }
        let cursor = edits.first().map(|e| e.0);
        self.apply_edits(edits);
        if let Some(c) = cursor {
            if self.sels.len() == 1 && self.primary_sel().is_empty() {
                self.set_cursor(c, false);
            }
        }
    }

    /// Sorts the selected lines (all of them without a selection), case-insensitive as VS Code;
    /// `unique` drops the repeated ones.
    pub fn sort_lines(&mut self, desc: bool, unique: bool) {
        let mut blocks = self.line_blocks();
        if blocks.len() == 1 && blocks[0].0 == blocks[0].1 {
            blocks = vec![(0, self.lines().saturating_sub(1))];
        }
        let mut edits = Vec::new();
        for (a, b) in blocks {
            let mut lines: Vec<String> = (a..=b).map(|l| self.line_text(l)).collect();
            if a == 0 && b + 1 == self.lines() && lines.last().is_some_and(|l| l.is_empty()) && lines.len() > 1 {
                lines.pop();
            }
            let n = lines.len();
            lines.sort_by(|x, y| x.to_lowercase().cmp(&y.to_lowercase()).then(x.cmp(y)));
            if desc {
                lines.reverse();
            }
            if unique {
                lines.dedup();
            }
            let end = self.line_end(a + n - 1);
            edits.push((self.line_start(a), end, lines.join("\n")));
        }
        self.apply_edits(edits);
    }

    /// Upper case (0), lower case (1) or Title Case (2) of the selections (the word at an empty cursor).
    pub fn transform_case(&mut self, how: u8) {
        let mut edits = Vec::new();
        for s in &self.sels {
            let (a, b) = if s.is_empty() { self.word_at(s.head) } else { (s.start(), s.end()) };
            let t = self.slice(a, b);
            let out = match how {
                0 => t.to_uppercase(),
                1 => t.to_lowercase(),
                _ => {
                    let mut o = String::new();
                    let mut start = true;
                    for c in t.chars() {
                        if start && c.is_alphabetic() {
                            o.extend(c.to_uppercase());
                            start = false;
                        } else {
                            o.extend(c.to_lowercase());
                        }
                        if !c.is_alphanumeric() {
                            start = true;
                        }
                    }
                    o
                }
            };
            if out.chars().count() != t.chars().count() {
                // ß → SS: the selection follows the new length.
                continue;
            }
            edits.push((a, b, out));
        }
        let keep = self.sels.clone();
        self.apply_edits(edits);
        self.sels = keep;
        self.normalize();
    }

    /// Takes out the spaces at the end of every line.
    pub fn trim_trailing_whitespace(&mut self) {
        let mut edits = Vec::new();
        for l in 0..self.lines() {
            let t = self.line_text(l);
            let n = t.chars().rev().take_while(|c| *c == ' ' || *c == '\t').count();
            if n > 0 {
                let e = self.line_end(l);
                // Not under a cursor that is typing there.
                if self.sels.iter().any(|s| s.head > e - n && s.head <= e) {
                    continue;
                }
                edits.push((e - n, e, String::new()));
            }
        }
        self.apply_edits(edits);
    }

    /// Ensures the text ends with one line break (the last line is not left without one).
    pub fn ensure_final_newline(&mut self) {
        let len = self.len();
        if len > 0 && self.rope.char(len - 1) != '\n' {
            self.apply_edits(vec![(len, len, "\n".into())]);
        }
    }

    /// A block comment around each selection (Shift+Alt+A), or out of it when it already has one.
    pub fn toggle_block_comment(&mut self, open: &str, close: &str) {
        if open.is_empty() {
            return;
        }
        let (no, nc) = (open.chars().count(), close.chars().count());
        let mut edits = Vec::new();
        let mut after = Vec::new();
        let mut delta: isize = 0;
        for s in self.sels.clone() {
            let (a, b) = if s.is_empty() {
                let l = self.line_of(s.head);
                let t = self.line_text(l);
                let lead = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
                let ls = self.line_start(l);
                if t.trim().is_empty() {
                    (s.head, s.head)
                } else {
                    (ls + lead, ls + t.trim_end().chars().count())
                }
            } else {
                (s.start(), s.end())
            };
            let t = self.slice(a, b);
            let trimmed = t.trim();
            if trimmed.starts_with(open) && trimmed.ends_with(close) && trimmed.chars().count() >= no + nc {
                let lead = t.chars().take_while(|c| c.is_whitespace()).count();
                let trail = t.chars().rev().take_while(|c| c.is_whitespace()).count();
                let inner: String = trimmed.chars().skip(no).take(trimmed.chars().count() - no - nc).collect();
                let inner = inner.strip_prefix(' ').unwrap_or(&inner);
                let inner = inner.strip_suffix(' ').unwrap_or(inner).to_string();
                let new = inner;
                let n = new.chars().count();
                let start = (a as isize + delta) as usize + lead;
                edits.push((a + lead, b - trail, new));
                after.push(Sel::new(start, start + n));
                delta += n as isize - (b - trail - a - lead) as isize;
            } else if a == b {
                let new = format!("{open}  {close}");
                let at = (a as isize + delta) as usize + no + 1;
                edits.push((a, b, new));
                after.push(Sel::cursor(at));
                delta += (no + nc + 2) as isize;
            } else {
                let new = format!("{open} {t} {close}");
                let start = (a as isize + delta) as usize;
                let n = new.chars().count();
                edits.push((a, b, new));
                after.push(if s.is_empty() { Sel::cursor((s.head as isize + delta) as usize + no + 1) } else { Sel::new(start, start + n) });
                delta += (no + nc + 2) as isize;
            }
        }
        self.apply_edits_then(edits, after);
    }

    // ------------------------------------------------------------------
    // Brackets and growing the selection
    // ------------------------------------------------------------------

    /// The bracket that pairs with the one at `pos` (or right before it): (this one, the other).
    pub fn matching_bracket(&self, pos: usize) -> Option<(usize, usize)> {
        let at = |p: usize| self.char_at(p);
        for p in [pos, pos.wrapping_sub(1)] {
            let Some(c) = at(p) else { continue };
            if let Some(k) = OPEN.iter().position(|&o| o == c) {
                return self.scan_close(p + 1, OPEN[k], CLOSE[k]).map(|q| (p, q));
            }
            if let Some(k) = CLOSE.iter().position(|&o| o == c) {
                return self.scan_open(p, OPEN[k], CLOSE[k]).map(|q| (p, q));
            }
        }
        None
    }

    /// The closing bracket for an opening one before `from`.
    fn scan_close(&self, from: usize, o: char, c: char) -> Option<usize> {
        let mut depth = 0usize;
        let end = (from + BRACKET_REACH).min(self.len());
        if from >= end {
            return None;
        }
        for (i, ch) in self.rope.slice(from..end).chars().enumerate() {
            if ch == o {
                depth += 1;
            } else if ch == c {
                if depth == 0 {
                    return Some(from + i);
                }
                depth -= 1;
            }
        }
        None
    }

    /// The opening bracket for a closing one at `before` (searching back).
    fn scan_open(&self, before: usize, o: char, c: char) -> Option<usize> {
        let mut depth = 0usize;
        let start = before.saturating_sub(BRACKET_REACH);
        let mut p = before;
        let mut chars = self.rope.chars_at(before);
        while p > start {
            let ch = chars.prev()?;
            p -= 1;
            if ch == c {
                depth += 1;
            } else if ch == o {
                if depth == 0 {
                    return Some(p);
                }
                depth -= 1;
            }
        }
        None
    }

    /// The innermost brackets around `a..b`: (open, close) positions.
    pub fn enclosing_brackets(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        let start = a.saturating_sub(BRACKET_REACH);
        let mut depth = [0usize; 3];
        let mut p = a;
        let mut chars = self.rope.chars_at(a);
        while p > start {
            let ch = chars.prev()?;
            p -= 1;
            if let Some(k) = CLOSE.iter().position(|&x| x == ch) {
                depth[k] += 1;
            } else if let Some(k) = OPEN.iter().position(|&x| x == ch) {
                if depth[k] == 0 {
                    let q = self.scan_close(p + 1, OPEN[k], CLOSE[k])?;
                    if q >= b {
                        return Some((p, q));
                    }
                } else {
                    depth[k] -= 1;
                }
            }
        }
        None
    }

    /// The cursor goes to the bracket that pairs with the one next to it (Ctrl+Shift+\); away
    /// from brackets, to the closing one around it.
    pub fn goto_bracket(&mut self) {
        let sels: Vec<Sel> = self
            .sels
            .iter()
            .map(|s| {
                if let Some((p, q)) = self.matching_bracket(s.head) {
                    let _ = p;
                    return Sel::cursor(q);
                }
                match self.enclosing_brackets(s.head, s.head) {
                    Some((_, q)) => Sel::cursor(q),
                    None => *s,
                }
            })
            .collect();
        self.sels = sels;
        self.normalize();
    }

    /// The ranges that hold `a..b`, from the smallest: the word, the inside of the quotes and
    /// of the brackets, with them, the text of the line, the whole lines, everything.
    fn grow_candidates(&self, a: usize, b: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        // The word: of the cursor, or the one right before it (the cursor at its end).
        let word = |p: usize| self.char_at(p).is_some_and(super::is_word);
        let at = if a == b && !word(a) && a > 0 && word(a - 1) { a - 1 } else { a };
        if word(at) {
            let (wa, wb) = self.word_at(at);
            if wa <= a && wb >= b {
                out.push((wa, wb));
            }
        }
        // Quotes on the line.
        let l = self.line_of(a);
        if self.line_of(b) == l {
            let ls = self.line_start(l);
            let t: Vec<char> = self.line_text(l).chars().collect();
            for q in ['"', '\'', '`'] {
                let mut open: Option<usize> = None;
                for (i, &c) in t.iter().enumerate() {
                    if c == q && (i == 0 || t[i - 1] != '\\') {
                        match open {
                            None => open = Some(i),
                            Some(o) => {
                                let (x, y) = (ls + o, ls + i);
                                if x < a && y >= b {
                                    out.push((x + 1, y));
                                    out.push((x, y + 1));
                                }
                                open = None;
                            }
                        }
                    }
                }
            }
        }
        // Brackets, outwards.
        let (mut x, mut y) = (a, b);
        for _ in 0..8 {
            let Some((o, c)) = self.enclosing_brackets(x, y) else { break };
            out.push((o + 1, c));
            out.push((o, c + 1));
            x = o;
            y = c + 1;
        }
        // The line's text, the lines.
        let (la, lb) = (self.line_of(a), self.line_of(b));
        let ta = self.line_text(la);
        let first = self.line_start(la) + ta.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        let last = self.line_start(lb) + self.line_text(lb).trim_end().chars().count();
        out.push((first.min(a), last.max(b)));
        out.push((self.line_start(la), self.next_line_start_pub(lb)));
        out.push((0, self.len()));
        out
    }

    fn next_line_start_pub(&self, line: usize) -> usize {
        if line + 1 < self.lines() {
            self.line_start(line + 1)
        } else {
            self.len()
        }
    }

    /// Grows each selection to the next range that holds it (Shift+Alt+→).
    pub fn grow_selection(&mut self) {
        let before = self.sels.clone();
        let sels: Vec<Sel> = self
            .sels
            .iter()
            .map(|s| {
                let (a, b) = (s.start(), s.end());
                let best = self.grow_candidates(a, b).into_iter().filter(|&(x, y)| x <= a && y >= b && (x, y) != (a, b)).min_by_key(|&(x, y)| y - x);
                best.map_or(*s, |(x, y)| Sel::new(x, y))
            })
            .collect();
        if sels != before {
            self.sels = sels;
            self.normalize();
            self.grown.push((before, self.sels.clone()));
        }
    }

    /// Back to the selection before the last growth (Shift+Alt+←).
    pub fn shrink_selection(&mut self) {
        while let Some((before, after)) = self.grown.pop() {
            if after == self.sels {
                self.sels = before;
                self.normalize();
                return;
            }
        }
    }

    // ------------------------------------------------------------------
    // Cursor history (Ctrl+U)
    // ------------------------------------------------------------------

    /// Replaces the selections keeping the primary one (by its index), for moves of the view.
    pub fn set_sels_keep_primary(&mut self, sels: Vec<Sel>) {
        if sels.is_empty() {
            return;
        }
        self.primary = self.primary.min(sels.len() - 1);
        self.sels = sels;
        self.normalize();
    }

    /// Remembers the cursors before a move (the view calls this when they moved without an edit).
    pub fn remember_cursors(&mut self, before: Vec<Sel>) {
        if self.cursor_history.last() == Some(&before) {
            return;
        }
        self.cursor_history.push(before);
        if self.cursor_history.len() > 64 {
            self.cursor_history.remove(0);
        }
    }

    /// Back to the cursors before the last move (Ctrl+U).
    pub fn cursor_undo(&mut self) -> bool {
        let Some(s) = self.cursor_history.pop() else { return false };
        let len = self.len();
        if s.iter().any(|x| x.anchor > len || x.head > len) {
            return false;
        }
        self.sels = s;
        self.primary = self.sels.len() - 1;
        self.normalize();
        true
    }
}

use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(n: &str) -> Option<String> {
        (n == "TM_FILENAME").then(|| "a.rs".to_string())
    }

    #[test]
    fn snippets_parse() {
        let p = parse_snippet("fn ${1:nome}($2) {\n\t$0\n}", &vars);
        assert_eq!(p.text, "fn nome() {\n\t\n}");
        assert_eq!(p.fields[0], (1, 3, 7, vec![]));
        assert_eq!(p.fields[1], (2, 8, 8, vec![]));
        let p = parse_snippet("for ${1:i} in $1 ${2|a,b|} $TM_FILENAME ${X:d} \\$", &vars);
        assert_eq!(p.text, "for i in i a a.rs d $");
        assert_eq!(p.fields[2].3, vec!["a".to_string(), "b".to_string()]);
        // Nested.
        let p = parse_snippet("${1:f(${2:x})}", &vars);
        assert_eq!(p.text, "f(x)");
        assert_eq!(p.fields[0], (1, 0, 4, vec![]));
        assert_eq!(p.fields[1], (2, 2, 3, vec![]));
    }

    #[test]
    fn snippet_fields_follow_the_typing() {
        let mut d = CodeDoc::new("    x");
        d.set_cursor(5, false);
        d.insert_snippet("if (${1:cond}) {\n\t$0\n}", &vars);
        assert_eq!(d.text(), "    xif (cond) {\n        \n    }");
        assert_eq!((d.primary_sel().start(), d.primary_sel().end()), (9, 13));
        d.insert("ok");
        assert_eq!(d.text(), "    xif (ok) {\n        \n    }");
        assert!(d.snippet_active());
        // Tab goes to $0, and the snippet ends.
        d.tab();
        assert!(!d.snippet_active());
        assert_eq!(d.primary_sel().head, d.line_end(1));
    }

    #[test]
    fn the_foreach_of_java_goes_field_by_field() {
        let mut d = CodeDoc::new("");
        d.insert_snippet("for (${1:iterable_type} ${2:iterable_element} : ${3:iterable}) {\n\t$TM_SELECTED_TEXT${0}\n}", &vars);
        d.insert("var");
        d.tab();
        assert_eq!({ let s = d.primary_sel(); d.slice(s.start(), s.end()) }, "iterable_element");
        d.insert("campo");
        d.tab();
        assert_eq!({ let s = d.primary_sel(); d.slice(s.start(), s.end()) }, "iterable");
        d.insert("campos.keySet()");
        assert_eq!(d.text().lines().next(), Some("for (var campo : campos.keySet()) {"));
    }

    #[test]
    fn mirrors_are_typed_together() {
        let mut d = CodeDoc::new("");
        d.insert_snippet("for ${1:i} = 0; $1 < n; $1++", &vars);
        assert_eq!(d.sels().len(), 3);
        d.insert("k");
        assert_eq!(d.text(), "for k = 0; k < n; k++");
        d.insert("j");
        assert_eq!(d.text(), "for kj = 0; kj < n; kj++");
    }

    #[test]
    fn folds_follow_the_edits() {
        let mut d = CodeDoc::new("a {\n  b\n  c\n}\nz");
        assert!(d.foldable(0));
        assert_eq!(d.fold_range_at(0), Some((0, 2)));
        d.fold_at(1);
        assert_eq!(d.fold_lines(), vec![(0, 2)]);
        d.set_cursor(0, false);
        d.insert("x\n");
        assert_eq!(d.fold_lines(), vec![(1, 3)]);
        d.unfold_at(2);
        assert!(d.fold_lines().is_empty());
    }

    #[test]
    fn folds_of_the_server_while_the_text_is_theirs() {
        // Two imports at the same indent: no fold by the indent, one from the server.
        let mut d = CodeDoc::new("import a;\nimport b;\nimport c;\nclass X {}");
        assert!(!d.foldable(0));
        d.fold_ranges = vec![(0, 2)];
        d.fold_ranges_version = d.version;
        assert!(d.foldable(0));
        assert_eq!(d.fold_range_at(0), Some((0, 2)));
        // After an edit the regions are old: back to the indent.
        d.set_cursor(0, false);
        d.insert("// x\n");
        assert!(!d.foldable(1));
        assert_eq!(d.fold_range_at(1), None);
    }

    #[test]
    fn lines_and_case() {
        let mut d = CodeDoc::new("b\nA\nc");
        d.sort_lines(false, false);
        assert_eq!(d.text(), "A\nb\nc");
        let mut d = CodeDoc::new("a(\n    x,\n)");
        d.set_cursor(0, false);
        d.join_lines();
        assert_eq!(d.text(), "a( x,\n)");
        d.join_lines();
        assert_eq!(d.text(), "a( x,)");
        let mut d = CodeDoc::new("olá mundo");
        d.set_sels(vec![Sel::new(0, 9)]);
        d.transform_case(2);
        assert_eq!(d.text(), "Olá Mundo");
        let mut d = CodeDoc::new("a  \nb\t\n");
        d.set_cursor(0, false);
        d.trim_trailing_whitespace();
        assert_eq!(d.text(), "a\nb\n");
    }

    #[test]
    fn block_comments() {
        let mut d = CodeDoc::new("x = 1;");
        d.set_sels(vec![Sel::new(4, 5)]);
        d.toggle_block_comment("/*", "*/");
        assert_eq!(d.text(), "x = /* 1 */;");
        d.toggle_block_comment("/*", "*/");
        assert_eq!(d.text(), "x = 1;");
    }

    #[test]
    fn brackets_and_growing() {
        let d = CodeDoc::new("f(a, [b, c])");
        assert_eq!(d.matching_bracket(1), Some((1, 11)));
        assert_eq!(d.matching_bracket(12), Some((11, 1)));
        assert_eq!(d.enclosing_brackets(6, 6), Some((5, 10)));
        let mut d = CodeDoc::new("f(\"um texto\", x)");
        d.set_cursor(7, false);
        d.grow_selection();
        assert_eq!(d.slice(d.primary_sel().start(), d.primary_sel().end()), "texto");
        d.grow_selection();
        assert_eq!(d.slice(d.primary_sel().start(), d.primary_sel().end()), "um texto");
        d.grow_selection();
        assert_eq!(d.slice(d.primary_sel().start(), d.primary_sel().end()), "\"um texto\"");
        d.grow_selection();
        assert_eq!(d.slice(d.primary_sel().start(), d.primary_sel().end()), "\"um texto\", x");
        d.shrink_selection();
        assert_eq!(d.slice(d.primary_sel().start(), d.primary_sel().end()), "\"um texto\"");
    }

    #[test]
    fn bookmarks() {
        let mut d = CodeDoc::new("a\nb\nc\nd");
        d.set_cursor(2, false);
        d.toggle_mark();
        d.set_cursor(6, false);
        d.toggle_mark();
        assert_eq!(d.mark_lines(), vec![1, 3]);
        d.set_cursor(0, false);
        d.insert("z\n");
        assert_eq!(d.mark_lines(), vec![2, 4]);
        d.goto_mark(false);
        assert_eq!(d.line_of(d.primary_sel().head), 2);
    }
}
