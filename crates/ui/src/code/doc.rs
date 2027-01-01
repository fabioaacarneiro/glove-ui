//! The document of the code editor ([`crate::Ui::code_view`]): the text in a rope (edits cost
//! O(log n), so a file of a million lines types as fast as a small one), several cursors, and
//! the undo history kept as edits (not as copies of the text).
//!
//! Positions are char indices into the rope. Columns are cells: a tab takes the cells up to
//! the next tab stop, every other char one (the editor draws with a monospaced font).
//!
//! Pure logic, tested without a window. The drawing and the keys are in `ui/code_view.rs`.

use ropey::Rope;
use std::time::{Duration, Instant};

/// One cursor with its selection: `head` is where the cursor is, `anchor` the other end
/// (equal = no selection). `goal` is the column the cursor wants when it moves up and down
/// through shorter lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sel {
    pub anchor: usize,
    pub head: usize,
    pub goal: Option<usize>,
}

impl Sel {
    pub fn cursor(at: usize) -> Self {
        Self { anchor: at, head: at, goal: None }
    }
    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head, goal: None }
    }
    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }
    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// One change of the text, as it was applied: at `start` (char index), `removed` gave way to
/// `inserted`. The language servers take these to follow the text without the whole file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub removed: String,
    pub inserted: String,
}

/// What kind of edit, to join in the history what is typed in a row (one undo takes back a
/// typed word, not each letter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Type,
    Delete,
    Other,
}

#[derive(Clone, Debug)]
struct Txn {
    /// Names the state of the text after this step (for "modified").
    id: u64,
    /// In the order they were applied (each in the text the one before left).
    changes: Vec<Change>,
    before: Vec<Sel>,
    after: Vec<Sel>,
}

/// Edits of the same kind closer than this join in one undo.
const JOIN: Duration = Duration::from_millis(1000);

/// The text of a file being edited, with its cursors and history.
pub struct CodeDoc {
    rope: Rope,
    /// Sorted by position, never overlapping; at least one.
    sels: Vec<Sel>,
    /// The cursor that the view follows (the last one added).
    pub primary: usize,
    undo: Vec<Txn>,
    redo: Vec<Txn>,
    last: Option<(EditKind, Instant)>,
    /// Goes up at every change of the text.
    pub version: u64,
    /// The step of the history at the last save (0: the text as it opened; None: lost,
    /// an edit after an undo dropped it).
    saved: Option<u64>,
    next_txn: u64,
    /// Cells of a tab, and whether Tab inserts spaces.
    pub tab_size: usize,
    pub soft_tabs: bool,
    /// Pasting lines moves them to the cursor's indent (`auto_indent_on_paste`).
    pub paste_reindent: bool,
    /// Regions that fold, from the language server (header line, last hidden line), and the
    /// version of the text they are of (an older one is not used).
    pub fold_ranges: Vec<(usize, usize)>,
    pub fold_ranges_version: u64,
    /// The changes not yet taken by [`CodeDoc::take_changes`] (for the language servers).
    pending: Vec<Change>,
    /// The text of the last copy without a selection (a whole line): pasting it back puts
    /// it above the cursor's line, as in VS Code.
    line_copy: Option<String>,
    /// Asks the view to scroll to the primary cursor.
    pub reveal: bool,
    /// The pairs that close by themselves as the user types the opening one (empty: none).
    pub pairs: Vec<(char, char)>,
    /// Tab right before a closing bracket or quote jumps over it (Tab Out).
    pub tab_out: bool,
    /// Enter in a statement not finished (no `;`, `{`, `}`) goes on two levels deeper, and
    /// after the `;` back to where the statement began, as the Eclipse does (the languages of
    /// braces and semicolons: Java, C, C#…).
    pub continuation: bool,
    /// The snippet being filled (Tab goes to its next field).
    pub snippet: Option<ops::SnippetSession>,
    /// Folded regions: (end of the header line, end of the last hidden line), following the edits.
    pub(crate) folds: Vec<(usize, usize)>,
    /// Bookmarks: the starts of their lines.
    pub(crate) marks: Vec<usize>,
    /// The growths of the selection (before, after), for shrinking back.
    grown: Vec<(Vec<Sel>, Vec<Sel>)>,
    /// The cursors before each move (Ctrl+U).
    cursor_history: Vec<Vec<Sel>>,
}

#[path = "ops.rs"]
mod ops;
pub use ops::{parse_snippet, ParsedSnippet, SnippetSession};

impl Default for CodeDoc {
    fn default() -> Self {
        Self::new("")
    }
}

/// The pairs of most languages.
pub const DEFAULT_PAIRS: [(char, char); 6] = [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\''), ('`', '`')];

/// What Tab Out jumps over.
const CLOSERS: [char; 8] = [')', ']', '}', '>', '"', '\'', '`', ';'];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Class of a char for word moves: word, punctuation, space.
fn class(c: char) -> u8 {
    if is_word(c) {
        0
    } else if c.is_whitespace() {
        2
    } else {
        1
    }
}

impl CodeDoc {
    pub fn new(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
            sels: vec![Sel::cursor(0)],
            primary: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            last: None,
            version: 0,
            saved: Some(0),
            next_txn: 1,
            tab_size: 4,
            soft_tabs: true,
            paste_reindent: true,
            fold_ranges: Vec::new(),
            fold_ranges_version: u64::MAX,
            pending: Vec::new(),
            line_copy: None,
            reveal: false,
            pairs: DEFAULT_PAIRS.to_vec(),
            tab_out: true,
            continuation: false,
            snippet: None,
            folds: Vec::new(),
            marks: Vec::new(),
            grown: Vec::new(),
            cursor_history: Vec::new(),
        }
    }

    // ------------------------------------------------------------------
    // Reading
    // ------------------------------------------------------------------

    pub fn rope(&self) -> &Rope {
        &self.rope
    }
    pub fn text(&self) -> String {
        self.rope.to_string()
    }
    pub fn len(&self) -> usize {
        self.rope.len_chars()
    }
    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }
    pub fn lines(&self) -> usize {
        self.rope.len_lines()
    }
    pub fn sels(&self) -> &[Sel] {
        &self.sels
    }
    pub fn primary_sel(&self) -> Sel {
        self.sels[self.primary.min(self.sels.len() - 1)]
    }
    fn state(&self) -> u64 {
        self.undo.last().map_or(0, |t| t.id)
    }
    /// Different from the last save (undoing back to it counts as not modified).
    pub fn modified(&self) -> bool {
        self.saved != Some(self.state())
    }
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.state());
        // The next typing is a step of its own (it must not change the saved one).
        self.last = None;
    }
    /// The changes since the last call, in order.
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.pending)
    }

    pub fn line_of(&self, pos: usize) -> usize {
        self.rope.char_to_line(pos.min(self.len()))
    }
    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_char(line.min(self.lines()))
    }
    /// The end of the line, before its line break.
    pub fn line_end(&self, line: usize) -> usize {
        if line + 1 >= self.lines() {
            return self.len();
        }
        let next = self.rope.line_to_char(line + 1);
        let mut end = next;
        if end > 0 && self.rope.char(end - 1) == '\n' {
            end -= 1;
            if end > self.line_start(line) && self.rope.char(end - 1) == '\r' {
                end -= 1;
            }
        }
        end
    }
    /// The text of the line, without the line break.
    pub fn line_text(&self, line: usize) -> String {
        self.rope.slice(self.line_start(line)..self.line_end(line)).to_string()
    }
    pub fn slice(&self, a: usize, b: usize) -> String {
        self.rope.slice(a.min(self.len())..b.min(self.len())).to_string()
    }
    pub fn char_at(&self, pos: usize) -> Option<char> {
        (pos < self.len()).then(|| self.rope.char(pos))
    }

    /// The column (cells) of a position.
    pub fn col_of(&self, pos: usize) -> usize {
        let line = self.line_of(pos);
        let mut col = 0;
        for c in self.rope.slice(self.line_start(line)..pos.min(self.len())).chars() {
            col = self.advance(col, c);
        }
        col
    }
    fn advance(&self, col: usize, c: char) -> usize {
        if c == '\t' {
            (col / self.tab_size.max(1) + 1) * self.tab_size.max(1)
        } else {
            col + 1
        }
    }
    /// The position on `line` nearest to the column `col` (cells).
    pub fn pos_at_col(&self, line: usize, col: usize) -> usize {
        let start = self.line_start(line);
        let end = self.line_end(line);
        let mut c0 = 0;
        for (i, c) in self.rope.slice(start..end).chars().enumerate() {
            let c1 = self.advance(c0, c);
            if col < c1 && col.saturating_sub(c0) * 2 < (c1 - c0) {
                return start + i;
            }
            if col < c1 {
                return start + i + 1;
            }
            c0 = c1;
        }
        end
    }

    // ------------------------------------------------------------------
    // Selections
    // ------------------------------------------------------------------

    /// Sorts and joins the cursors that met. The primary one keeps being followed.
    fn normalize(&mut self) {
        let len = self.len();
        let primary = self.sels.get(self.primary).copied();
        for s in &mut self.sels {
            s.anchor = s.anchor.min(len);
            s.head = s.head.min(len);
        }
        self.sels.sort_by_key(|s| (s.start(), s.end()));
        let mut out: Vec<Sel> = Vec::with_capacity(self.sels.len());
        for s in self.sels.drain(..) {
            if let Some(last) = out.last_mut() {
                let overlap = if s.is_empty() || last.is_empty() { s.start() <= last.end() && (s.start() < last.end() || s.start() == last.start() || last.is_empty() && s.start() == last.end()) } else { s.start() < last.end() };
                if overlap {
                    let (a, b) = (last.start().min(s.start()), last.end().max(s.end()));
                    let forward = last.head >= last.anchor;
                    *last = if forward { Sel::new(a, b) } else { Sel::new(b, a) };
                    continue;
                }
            }
            out.push(s);
        }
        if out.is_empty() {
            out.push(Sel::cursor(0));
        }
        self.sels = out;
        self.primary = primary.and_then(|p| self.sels.iter().position(|s| s.start() <= p.head && p.head <= s.end())).unwrap_or(self.sels.len() - 1);
        self.reveal = true;
    }

    pub fn set_sels(&mut self, sels: Vec<Sel>) {
        self.sels = sels;
        self.primary = self.sels.len().saturating_sub(1);
        self.normalize();
    }
    /// One cursor at `pos` (or extends the primary selection to it).
    pub fn set_cursor(&mut self, pos: usize, extend: bool) {
        let p = self.primary_sel();
        let s = if extend { Sel::new(p.anchor, pos) } else { Sel::cursor(pos) };
        self.sels = vec![s];
        self.primary = 0;
        self.normalize();
    }
    /// One more cursor at `pos` (Alt+click). A click on a cursor that is there removes it.
    pub fn toggle_cursor(&mut self, pos: usize) {
        if self.sels.len() > 1 {
            if let Some(i) = self.sels.iter().position(|s| s.is_empty() && s.head == pos) {
                self.sels.remove(i);
                self.primary = self.sels.len() - 1;
                return;
            }
        }
        self.sels.push(Sel::cursor(pos));
        self.primary = self.sels.len() - 1;
        let p = pos;
        self.normalize();
        self.primary = self.sels.iter().position(|s| s.start() <= p && p <= s.end()).unwrap_or(0);
    }
    /// A selection per line from `anchor` to `head`, as (line, column), the columns as the
    /// mouse gives them, past the end of short lines (Shift+Alt+drag).
    pub fn column_select(&mut self, anchor: (usize, usize), head: (usize, usize)) {
        let ((l0, c0), (l1, c1)) = (anchor, head);
        let (a, b) = (l0.min(l1), l0.max(l1).min(self.lines().saturating_sub(1)));
        let mut sels = Vec::new();
        for line in a..=b {
            sels.push(Sel::new(self.pos_at_col(line, c0), self.pos_at_col(line, c1)));
        }
        self.sels = sels;
        self.primary = if l1 >= l0 { self.sels.len() - 1 } else { 0 };
        self.normalize();
    }
    pub fn select_all(&mut self) {
        self.sels = vec![Sel::new(0, self.len())];
        self.primary = 0;
    }
    /// The word around `pos` (double click).
    pub fn word_at(&self, pos: usize) -> (usize, usize) {
        let line = self.line_of(pos);
        let (ls, le) = (self.line_start(line), self.line_end(line));
        let Some(c) = self.char_at(pos.min(le.saturating_sub(1)).max(ls)) else { return (pos, pos) };
        let k = class(if pos < le { self.rope.char(pos) } else { c });
        let mut a = pos;
        while a > ls && class(self.rope.char(a - 1)) == k {
            a -= 1;
        }
        let mut b = pos;
        while b < le && class(self.rope.char(b)) == k {
            b += 1;
        }
        (a, b)
    }
    pub fn select_word(&mut self, pos: usize) {
        let (a, b) = self.word_at(pos);
        self.sels = vec![Sel::new(a, b)];
        self.primary = 0;
    }
    /// The whole line (triple click, Ctrl+L), with its line break.
    pub fn select_line(&mut self, pos: usize) {
        let line = self.line_of(pos);
        let b = if line + 1 < self.lines() { self.line_start(line + 1) } else { self.len() };
        self.sels = vec![Sel::new(self.line_start(line), b)];
        self.primary = 0;
    }
    /// Collapses to the primary cursor (Escape).
    pub fn single_cursor(&mut self) -> bool {
        if self.sels.len() > 1 {
            let p = self.primary_sel();
            self.sels = vec![p];
            self.primary = 0;
            return true;
        }
        let p = self.sels[0];
        if !p.is_empty() {
            self.sels[0] = Sel::cursor(p.head);
            return true;
        }
        false
    }

    // ------------------------------------------------------------------
    // Moves
    // ------------------------------------------------------------------

    fn move_each(&mut self, extend: bool, f: impl Fn(&Self, &Sel) -> (usize, Option<usize>)) {
        let new: Vec<Sel> = self
            .sels
            .iter()
            .map(|s| {
                let (to, goal) = f(self, s);
                if extend {
                    Sel { anchor: s.anchor, head: to, goal }
                } else {
                    Sel { anchor: to, head: to, goal }
                }
            })
            .collect();
        self.sels = new;
        self.normalize();
    }
    pub fn left(&mut self, extend: bool, word: bool) {
        self.move_each(extend, |d, s| {
            if !extend && !s.is_empty() && !word {
                return (s.start(), None);
            }
            (if word { d.word_left(s.head) } else { s.head.saturating_sub(d.break_len_before(s.head)) }, None)
        });
    }
    pub fn right(&mut self, extend: bool, word: bool) {
        self.move_each(extend, |d, s| {
            if !extend && !s.is_empty() && !word {
                return (s.end(), None);
            }
            (if word { d.word_right(s.head) } else { (s.head + d.break_len_at(s.head)).min(d.len()) }, None)
        });
    }
    /// A `\r\n` is one step.
    fn break_len_before(&self, pos: usize) -> usize {
        if pos >= 2 && self.rope.char(pos - 1) == '\n' && self.rope.char(pos - 2) == '\r' {
            2
        } else {
            1
        }
    }
    fn break_len_at(&self, pos: usize) -> usize {
        if self.char_at(pos) == Some('\r') && self.char_at(pos + 1) == Some('\n') {
            2
        } else {
            1
        }
    }
    pub fn word_left(&self, pos: usize) -> usize {
        let mut p = pos;
        while p > 0 && class(self.rope.char(p - 1)) == 2 && self.rope.char(p - 1) != '\n' {
            p -= 1;
        }
        if p == pos && p > 0 && self.rope.char(p - 1) == '\n' {
            return p - self.break_len_before(p);
        }
        if p > 0 {
            let k = class(self.rope.char(p - 1));
            while p > 0 && class(self.rope.char(p - 1)) == k && self.rope.char(p - 1) != '\n' {
                p -= 1;
            }
        }
        p
    }
    pub fn word_right(&self, pos: usize) -> usize {
        let len = self.len();
        let mut p = pos;
        if p < len && (self.rope.char(p) == '\n' || self.rope.char(p) == '\r') {
            return p + self.break_len_at(p);
        }
        while p < len && class(self.rope.char(p)) == 2 && self.rope.char(p) != '\n' {
            p += 1;
        }
        if p < len {
            let k = class(self.rope.char(p));
            while p < len && class(self.rope.char(p)) == k && self.rope.char(p) != '\n' && self.rope.char(p) != '\r' {
                p += 1;
            }
        }
        p
    }
    pub fn vertical(&mut self, extend: bool, delta: isize) {
        self.move_each(extend, |d, s| {
            if !extend && !s.is_empty() && delta.abs() == 1 {
                let p = if delta < 0 { s.start() } else { s.end() };
                return (p, None);
            }
            let line = d.line_of(s.head) as isize;
            let goal = s.goal.unwrap_or_else(|| d.col_of(s.head));
            let target = line + delta;
            if target < 0 {
                return (0, Some(goal));
            }
            if target as usize >= d.lines() {
                return (d.len(), Some(goal));
            }
            (d.pos_at_col(target as usize, goal), Some(goal))
        });
    }
    /// Home: the first non-blank of the line, then the start (as in VS Code).
    pub fn home(&mut self, extend: bool, doc: bool) {
        self.move_each(extend, |d, s| {
            if doc {
                return (0, None);
            }
            let line = d.line_of(s.head);
            let ls = d.line_start(line);
            let mut first = ls;
            while first < d.line_end(line) && matches!(d.rope.char(first), ' ' | '\t') {
                first += 1;
            }
            (if s.head == first { ls } else { first }, None)
        });
    }
    pub fn end(&mut self, extend: bool, doc: bool) {
        self.move_each(extend, |d, s| (if doc { d.len() } else { d.line_end(d.line_of(s.head)) }, None));
    }
    /// One more cursor on the line above or below each (Ctrl+Alt+↑/↓).
    pub fn add_cursor_vertical(&mut self, delta: isize) {
        let p = self.primary_sel();
        let line = self.line_of(p.head) as isize + delta;
        if line < 0 || line as usize >= self.lines() {
            return;
        }
        let goal = p.goal.unwrap_or_else(|| self.col_of(p.head));
        let at = self.pos_at_col(line as usize, goal);
        self.sels.push(Sel { anchor: at, head: at, goal: Some(goal) });
        self.normalize();
        self.primary = self.sels.iter().position(|s| s.head == at).unwrap_or(0);
    }

    // ------------------------------------------------------------------
    // Edits
    // ------------------------------------------------------------------

    /// Replaces, for each cursor, the range that `f` gives with its text; the cursor goes to
    /// the end of what was inserted. Ranges are clamped and must not overlap (cursors never do).
    pub fn edit_each(&mut self, kind: EditKind, f: impl Fn(&Self, usize, &Sel) -> (usize, usize, String)) {
        let before = self.sels.clone();
        let mut plan: Vec<(usize, usize, String)> = self.sels.iter().enumerate().map(|(i, s)| f(self, i, s)).collect();
        // Clamp and keep them apart (a range that would reach into the next one stops there).
        let len = self.len();
        for i in 0..plan.len() {
            plan[i].0 = plan[i].0.min(len);
            plan[i].1 = plan[i].1.clamp(plan[i].0, len);
            if i > 0 && plan[i].0 < plan[i - 1].1 {
                plan[i].0 = plan[i - 1].1;
                plan[i].1 = plan[i].1.max(plan[i].0);
            }
        }
        if plan.iter().all(|(a, b, t)| a == b && t.is_empty()) {
            return;
        }
        // New cursors: each after its insertion, shifted by what changed before it.
        let mut delta: isize = 0;
        let mut after = Vec::with_capacity(plan.len());
        for (a, b, t) in &plan {
            let at = (*a as isize + delta) as usize + t.chars().count();
            after.push(Sel::cursor(at));
            delta += t.chars().count() as isize - (*b as isize - *a as isize);
        }
        // Apply from the last to the first: the earlier positions do not move.
        let mut changes = Vec::with_capacity(plan.len());
        for (a, b, t) in plan.iter().rev() {
            let removed = self.rope.slice(*a..*b).to_string();
            if a != b {
                self.rope.remove(*a..*b);
            }
            if !t.is_empty() {
                self.rope.insert(*a, t);
            }
            changes.push(Change { start: *a, removed, inserted: t.clone() });
        }
        self.pending.extend(changes.iter().cloned());
        self.track(&changes);
        self.sels = after.clone();
        self.primary = self.primary.min(self.sels.len() - 1);
        self.normalize();
        let after = self.sels.clone();
        self.version += 1;
        self.redo.clear();
        self.record(kind, Txn { id: 0, changes, before, after });
    }

    fn record(&mut self, kind: EditKind, mut txn: Txn) {
        txn.id = self.next_txn;
        self.next_txn += 1;
        let now = Instant::now();
        let typed_space = kind == EditKind::Type && txn.changes.iter().any(|c| c.inserted.chars().any(char::is_whitespace));
        let join = matches!(self.last, Some((k, t)) if k == kind && kind != EditKind::Other && now.duration_since(t) < JOIN)
            && self.undo.last().is_some_and(|l| l.after == txn.before);
        if join {
            let last = self.undo.last_mut().unwrap();
            // The joined step is another state of the text.
            last.id = txn.id;
            last.changes.extend(txn.changes);
            last.after = txn.after;
        } else {
            self.undo.push(txn);
        }
        self.last = Some((if typed_space { EditKind::Other } else { kind }, now));
    }

    /// Ends the joining of edits (a click, a move: the next typing is a new undo step).
    pub fn break_undo(&mut self) {
        self.last = None;
    }

    /// Types `text` at every cursor (replacing the selections).
    pub fn insert(&mut self, text: &str) {
        let kind = if text.chars().count() == 1 { EditKind::Type } else { EditKind::Other };
        self.edit_each(kind, |_, _, s| (s.start(), s.end(), text.to_string()));
    }
    /// Types one char, with the pairs: an opening one closes by itself (where the next char
    /// lets it), a selection is wrapped, a closing one already right after the cursor is typed
    /// over. Without pairs, it just goes in.
    pub fn type_char(&mut self, c: char) {
        if self.pairs.is_empty() {
            self.insert(&c.to_string());
            return;
        }
        let open = self.pairs.iter().find(|p| p.0 == c).copied();
        let closes = self.pairs.iter().any(|p| p.1 == c);
        // Wrap the selections (all of them must have text).
        if let Some((o, cl)) = open {
            if self.sels.iter().all(|s| !s.is_empty()) {
                let mut edits = Vec::new();
                let mut after = Vec::new();
                let mut delta = 0usize;
                for s in &self.sels {
                    let inner = self.slice(s.start(), s.end());
                    edits.push((s.start(), s.end(), format!("{o}{inner}{cl}")));
                    let n = inner.chars().count();
                    after.push(Sel::new(s.start() + delta + 1, s.start() + delta + 1 + n));
                    delta += 2;
                }
                self.apply_edits_then(edits, after);
                return;
            }
        }
        let pairs = self.pairs.clone();
        let paired = std::cell::RefCell::new(Vec::new());
        self.edit_each(EditKind::Type, |d, i, s| {
            let p = s.head;
            let next = d.char_at(s.end());
            let prev = if s.start() > 0 { d.char_at(s.start() - 1) } else { None };
            // Typing the closing one that is already there: over it.
            if s.is_empty() && closes && next == Some(c) {
                return (p, p + 1, c.to_string());
            }
            if let Some((o, cl)) = open.filter(|_| s.is_empty()) {
                let quote = o == cl;
                // Closes before a space, the end of the line or a closing char; a quote not
                // right after a word (it's an apostrophe) nor before one.
                let room = next.is_none_or(|n| n.is_whitespace() || pairs.iter().any(|q| q.1 == n && q.0 != q.1) || ",;:.".contains(n));
                let after_word = prev.is_some_and(|ch| is_word(ch) || ch == o);
                if room && !(quote && after_word) {
                    paired.borrow_mut().push(i);
                    return (p, p, format!("{o}{cl}"));
                }
            }
            (s.start(), s.end(), c.to_string())
        });
        // After an inserted pair the cursor goes between the two.
        let paired = paired.into_inner();
        if !paired.is_empty() {
            for i in paired {
                if let Some(s) = self.sels.get_mut(i) {
                    *s = Sel::cursor(s.head - 1);
                }
            }
            if let Some(t) = self.undo.last_mut() {
                t.after = self.sels.clone();
            }
        }
    }

    /// Tab Out: every cursor is right before a closing char; they jump over it. False (nothing
    /// done) otherwise.
    pub fn tab_out(&mut self) -> bool {
        if !self.tab_out || self.sels.iter().any(|s| !s.is_empty()) {
            return false;
        }
        if !self.sels.iter().all(|s| self.char_at(s.head).is_some_and(|c| CLOSERS.contains(&c))) {
            return false;
        }
        self.sels = self.sels.iter().map(|s| Sel::cursor(s.head + 1)).collect();
        self.normalize();
        self.break_undo();
        true
    }

    /// Enter: a line break with the indent of the line (and one more after an opening
    /// bracket or a colon).
    pub fn newline(&mut self) {
        let unit = self.indent_unit();
        let split = std::cell::RefCell::new(Vec::new());
        self.edit_each(EditKind::Other, |d, i, s| {
            let line = d.line_of(s.start());
            let ls = d.line_start(line);
            let mut indent = String::new();
            for c in d.rope.slice(ls..d.line_end(line)).chars() {
                if c == ' ' || c == '\t' {
                    indent.push(c);
                } else {
                    break;
                }
            }
            let before = d.rope.slice(ls..s.start()).to_string();
            let prev = before.chars().rev().find(|c| !c.is_whitespace());
            if d.continuation && !matches!(prev, Some('{' | '(' | '[' | ':')) {
                let head = d.statement_start(line);
                if !statement_done(&before) {
                    if head == line {
                        let t = before.trim_start();
                        // `if (…)`, `else`, `for (…)`: the body one level in; else the rest of
                        // the statement two.
                        let control = ["if ", "if(", "else", "for ", "for(", "while ", "while(", "do"].iter().any(|k| t.starts_with(k));
                        indent.push_str(&unit);
                        if !control {
                            indent.push_str(&unit);
                        }
                    }
                } else if head != line {
                    indent = d.indent_of(head);
                }
            }
            let base = indent.clone();
            if matches!(prev, Some('{' | '(' | '[' | ':')) {
                indent.push_str(&unit);
                // Between a pair (`{|}`): the closing one goes to its own line below.
                let next = d.char_at(s.end());
                let pair = matches!((prev, next), (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']')));
                if pair {
                    split.borrow_mut().push((i, base.chars().count() + 1));
                    return (s.start(), s.end(), format!("\n{indent}\n{base}"));
                }
            }
            (s.start(), s.end(), format!("\n{indent}"))
        });
        // The cursor stays on the middle line, not after the closing one.
        let split = split.into_inner();
        if !split.is_empty() {
            for (i, back) in split {
                if let Some(s) = self.sels.get_mut(i) {
                    *s = Sel::cursor(s.head - back);
                }
            }
            if let Some(t) = self.undo.last_mut() {
                t.after = self.sels.clone();
            }
        }
    }
    /// The leading blanks of a line.
    fn indent_of(&self, line: usize) -> String {
        self.rope.slice(self.line_start(line)..self.line_end(line)).chars().take_while(|c| *c == ' ' || *c == '\t').collect()
    }

    /// The first line of the statement `line` is in: back over the lines above that did not
    /// finish (a long chain of calls, arguments on several lines).
    fn statement_start(&self, line: usize) -> usize {
        let mut l = line;
        for _ in 0..200 {
            let Some(p) = (0..l).rev().take(50).find(|&p| !self.rope.slice(self.line_start(p)..self.line_end(p)).to_string().trim().is_empty()) else { break };
            let text = self.rope.slice(self.line_start(p)..self.line_end(p)).to_string();
            if statement_done(&text) {
                break;
            }
            l = p;
        }
        l
    }

    /// What one level of indent is in this document.
    pub fn indent_unit(&self) -> String {
        if self.soft_tabs {
            " ".repeat(self.tab_size.max(1))
        } else {
            "\t".into()
        }
    }
    /// Tab: Tab Out before a closing char, indents the selected lines, or inserts up to the
    /// next tab stop.
    pub fn tab(&mut self) {
        if self.snippet_next(false) || self.tab_out() {
            return;
        }
        if self.sels.iter().any(|s| self.line_of(s.start()) != self.line_of(s.end())) {
            self.indent_lines(true);
            return;
        }
        let soft = self.soft_tabs;
        let size = self.tab_size.max(1);
        self.edit_each(EditKind::Type, |d, _, s| {
            let t = if soft { " ".repeat(size - d.col_of(s.start()) % size) } else { "\t".into() };
            (s.start(), s.end(), t)
        });
    }
    /// Indents (or outdents) the lines that the selections touch, keeping the selections.
    pub fn indent_lines(&mut self, more: bool) {
        let mut lines: Vec<usize> = Vec::new();
        for s in &self.sels {
            let a = self.line_of(s.start());
            let mut b = self.line_of(s.end());
            if b > a && s.end() == self.line_start(b) {
                b -= 1;
            }
            for l in a..=b {
                if lines.last() != Some(&l) && !lines.contains(&l) {
                    lines.push(l);
                }
            }
        }
        lines.sort_unstable();
        let unit = self.indent_unit();
        let size = self.tab_size.max(1);
        let before = self.sels.clone();
        let mut changes = Vec::new();
        // Shift of each selection end, line by line (applied from the last line).
        let mut shifts: Vec<(usize, isize)> = Vec::new();
        for &l in lines.iter().rev() {
            let ls = self.line_start(l);
            if more {
                if self.line_end(l) == ls {
                    continue;
                }
                self.rope.insert(ls, &unit);
                changes.push(Change { start: ls, removed: String::new(), inserted: unit.clone() });
                shifts.push((ls, unit.chars().count() as isize));
            } else {
                let mut n = 0;
                while n < size && self.char_at(ls + n) == Some(' ') {
                    n += 1;
                }
                if n == 0 && self.char_at(ls) == Some('\t') {
                    n = 1;
                }
                if n == 0 {
                    continue;
                }
                let removed = self.slice(ls, ls + n);
                self.rope.remove(ls..ls + n);
                changes.push(Change { start: ls, removed, inserted: String::new() });
                shifts.push((ls, -(n as isize)));
            }
        }
        if changes.is_empty() {
            return;
        }
        let shift = |p: usize| -> usize {
            let mut q = p as isize;
            for &(at, d) in &shifts {
                if p > at {
                    q += if d > 0 { d } else { -((-d).min((p - at) as isize)) };
                }
            }
            q.max(0) as usize
        };
        self.sels = before.iter().map(|s| Sel::new(shift(s.anchor), shift(s.head))).collect();
        self.pending.extend(changes.iter().cloned());
        self.normalize();
        self.version += 1;
        self.redo.clear();
        let after = self.sels.clone();
        self.record(EditKind::Other, Txn { id: 0, changes, before, after });
    }
    pub fn backspace(&mut self, word: bool) {
        let size = self.tab_size.max(1);
        let soft = self.soft_tabs;
        self.edit_each(EditKind::Delete, |d, _, s| {
            if !s.is_empty() {
                return (s.start(), s.end(), String::new());
            }
            let p = s.head;
            if p == 0 {
                return (0, 0, String::new());
            }
            if word {
                return (d.word_left(p), p, String::new());
            }
            // Between an empty pair, both go.
            if let (Some(a), Some(b)) = (d.char_at(p - 1), d.char_at(p)) {
                if d.pairs.iter().any(|q| q.0 == a && q.1 == b) {
                    return (p - 1, p + 1, String::new());
                }
            }
            // In the leading spaces, a backspace takes back one indent level.
            let line = d.line_of(p);
            let ls = d.line_start(line);
            if soft && p > ls && d.rope.slice(ls..p).chars().all(|c| c == ' ') {
                let col = p - ls;
                let n = (col - 1) % size + 1;
                return (p - n, p, String::new());
            }
            (p - d.break_len_before(p), p, String::new())
        });
    }
    pub fn delete(&mut self, word: bool) {
        self.edit_each(EditKind::Delete, |d, _, s| {
            if !s.is_empty() {
                return (s.start(), s.end(), String::new());
            }
            let p = s.head;
            if word {
                return (p, d.word_right(p), String::new());
            }
            (p, (p + d.break_len_at(p)).min(d.len()), String::new())
        });
    }

    // ------------------------------------------------------------------
    // Clipboard
    // ------------------------------------------------------------------

    /// The text to copy: the selections joined by line breaks; without any selection, the
    /// lines of the cursors (and the next paste of it goes above the line, as in VS Code).
    pub fn copy(&mut self) -> String {
        if self.sels.iter().all(|s| s.is_empty()) {
            let mut out = String::new();
            let mut last = usize::MAX;
            for s in &self.sels {
                let l = self.line_of(s.head);
                if l == last {
                    continue;
                }
                last = l;
                out.push_str(&self.line_text(l));
                out.push('\n');
            }
            self.line_copy = Some(out.clone());
            return out;
        }
        self.line_copy = None;
        self.sels.iter().filter(|s| !s.is_empty()).map(|s| self.slice(s.start(), s.end())).collect::<Vec<_>>().join("\n")
    }
    pub fn cut(&mut self) -> String {
        let text = self.copy();
        if self.line_copy.is_some() {
            // Cut of a whole line: removes the lines.
            self.edit_each(EditKind::Other, |d, _, s| {
                let l = d.line_of(s.head);
                let b = if l + 1 < d.lines() { d.line_start(l + 1) } else { d.len() };
                let a = if l + 1 >= d.lines() && l > 0 { d.line_end(l - 1) } else { d.line_start(l) };
                (a, b, String::new())
            });
        } else {
            self.edit_each(EditKind::Other, |_, _, s| (s.start(), s.end(), String::new()));
        }
        text
    }
    /// The lines pasted, moved to the indent of the cursor's line: the block keeps its shape,
    /// its least indented line goes where the cursor is (as the VS Code and the Zed do).
    fn reindent_paste(&self, parts: &[&str]) -> String {
        let tab = self.tab_size.max(1);
        let cols = |l: &str| {
            let mut c = 0;
            for ch in l.chars() {
                match ch {
                    ' ' => c += 1,
                    '\t' => c += tab - c % tab,
                    _ => break,
                }
            }
            c
        };
        let lead = |l: &str| l.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        let start = self.primary_sel().start();
        let ls = self.line_start(self.line_of(start));
        let before: String = self.rope.slice(ls..start).to_string();
        let blank_before = before.chars().all(|c| c == ' ' || c == '\t');
        let line_text: String = self.line_text(self.line_of(start)).to_string();
        let base = if blank_before { cols(&before) } else { cols(&line_text) };
        // The first line counts when it came whole (with its indent) and lands on a blank start,
        // or lands at the very start of a blank line (a block whose first line has no indent,
        // a class copied from a page: its body keeps its indent).
        let first_whole = blank_before && (lead(parts[0]) > 0 || base == 0);
        let counted = parts.iter().enumerate().filter(|(i, l)| (*i > 0 || first_whole) && !l.trim().is_empty());
        let Some(common) = counted.map(|(_, l)| cols(l)).min() else { return parts.join("\n") };
        let make = |n: usize| if self.soft_tabs { " ".repeat(n) } else { "\t".repeat(n / tab) + &" ".repeat(n % tab) };
        let mut out = String::new();
        for (i, l) in parts.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let rest = &l[l.char_indices().nth(lead(l)).map_or(l.len(), |(b, _)| b)..];
            if i == 0 {
                // Where the cursor is: only its own text.
                out.push_str(if blank_before { rest } else { l });
                continue;
            }
            if l.trim().is_empty() {
                continue;
            }
            out.push_str(&make(base + cols(l).saturating_sub(common)));
            out.push_str(rest);
        }
        out
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n");
        if self.line_copy.as_deref() == Some(text.as_str()) && self.sels.iter().all(|s| s.is_empty()) {
            let lines: Vec<String> = text.lines().map(|l| format!("{l}\n")).collect();
            let per = lines.len() == self.sels.len() && self.sels.len() > 1;
            // Each cursor keeps its place in its line, which moves down.
            let offsets: Vec<usize> = self.sels.iter().map(|s| s.head - self.line_start(self.line_of(s.head))).collect();
            self.edit_each(EditKind::Other, |d, i, s| {
                let ls = d.line_start(d.line_of(s.head));
                (ls, ls, if per { lines[i].clone() } else { text.clone() })
            });
            self.sels = self.sels.iter().zip(&offsets).map(|(s, o)| Sel::cursor(s.head + o)).collect();
            self.normalize();
            return;
        }
        let parts: Vec<&str> = text.split('\n').collect();
        if self.paste_reindent && self.sels.len() == 1 && parts.len() > 1 {
            let text = self.reindent_paste(&parts);
            self.edit_each(EditKind::Other, |_, _, s| (s.start(), s.end(), text.clone()));
            return;
        }
        if self.sels.len() > 1 && parts.len() == self.sels.len() {
            let parts: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
            self.edit_each(EditKind::Other, |_, i, s| (s.start(), s.end(), parts[i].clone()));
        } else {
            self.edit_each(EditKind::Other, |_, _, s| (s.start(), s.end(), text.clone()));
        }
    }
    // ------------------------------------------------------------------
    // History
    // ------------------------------------------------------------------

    pub fn undo(&mut self) -> bool {
        let Some(txn) = self.undo.pop() else { return false };
        self.snippet = None;
        let mark = self.pending.len();
        for c in txn.changes.iter().rev() {
            let n = c.inserted.chars().count();
            if n > 0 {
                self.rope.remove(c.start..c.start + n);
            }
            if !c.removed.is_empty() {
                self.rope.insert(c.start, &c.removed);
            }
            self.pending.push(Change { start: c.start, removed: c.inserted.clone(), inserted: c.removed.clone() });
        }
        let done: Vec<Change> = self.pending[mark..].to_vec();
        self.track(&done);
        self.sels = txn.before.clone();
        self.primary = self.sels.len() - 1;
        self.normalize();
        self.version += 1;
        self.last = None;
        self.redo.push(txn);
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(txn) = self.redo.pop() else { return false };
        self.snippet = None;
        let mark = self.pending.len();
        for c in &txn.changes {
            let n = c.removed.chars().count();
            if n > 0 {
                self.rope.remove(c.start..c.start + n);
            }
            if !c.inserted.is_empty() {
                self.rope.insert(c.start, &c.inserted);
            }
            self.pending.push(c.clone());
        }
        let done: Vec<Change> = self.pending[mark..].to_vec();
        self.track(&done);
        self.sels = txn.after.clone();
        self.primary = self.sels.len() - 1;
        self.normalize();
        self.version += 1;
        self.last = None;
        self.undo.push(txn);
        true
    }

    /// Replaces the whole text (a reload from disk), as one undo step.
    pub fn replace_all(&mut self, text: &str) {
        let keep = self.primary_sel().head;
        let len = self.len();
        self.sels = vec![Sel::new(0, len)];
        self.edit_each(EditKind::Other, |_, _, _| (0, len, text.to_string()));
        self.set_cursor(keep.min(self.len()), false);
    }

    /// Applies edits given as (start, end, text) in char positions of the current text, in
    /// one undo step, keeping the cursors where they were as far as possible (a format, a
    /// rename, the edits of a language server). The edits must not overlap.
    pub fn apply_edits(&mut self, mut edits: Vec<(usize, usize, String)>) {
        if edits.is_empty() {
            return;
        }
        edits.sort_by_key(|e| (e.0, e.1));
        let before = self.sels.clone();
        let map = |p: usize, edits: &[(usize, usize, String)]| -> usize {
            let mut q = p as isize;
            for (a, b, t) in edits {
                if *b <= p {
                    q += t.chars().count() as isize - (*b as isize - *a as isize);
                } else if *a < p {
                    q = *a as isize + t.chars().count() as isize + (q - p as isize);
                }
            }
            q.max(0) as usize
        };
        let after: Vec<Sel> = before.iter().map(|s| Sel::new(map(s.anchor, &edits), map(s.head, &edits))).collect();
        let mut changes = Vec::new();
        for (a, b, t) in edits.iter().rev() {
            let (a, b) = ((*a).min(self.len()), (*b).min(self.len()));
            let removed = self.slice(a, b);
            if a != b {
                self.rope.remove(a..b);
            }
            if !t.is_empty() {
                self.rope.insert(a, t);
            }
            changes.push(Change { start: a, removed, inserted: t.clone() });
        }
        self.pending.extend(changes.iter().cloned());
        self.track(&changes);
        self.sels = after;
        self.normalize();
        self.version += 1;
        self.redo.clear();
        let after = self.sels.clone();
        self.record(EditKind::Other, Txn { id: 0, changes, before, after });
    }
}

impl CodeDoc {
    /// The line blocks the selections touch: (first, last) lines, merged and sorted. A
    /// selection ending at the start of a line does not take that line.
    pub fn line_blocks(&self) -> Vec<(usize, usize)> {
        let mut blocks: Vec<(usize, usize)> = Vec::new();
        for s in &self.sels {
            let a = self.line_of(s.start());
            let mut b = self.line_of(s.end());
            if b > a && s.end() == self.line_start(b) {
                b -= 1;
            }
            match blocks.last_mut() {
                Some(last) if a <= last.1 + 1 && a >= last.0 => last.1 = last.1.max(b),
                _ => blocks.push((a, b)),
            }
        }
        blocks
    }

    /// The start of the line after `line` (or the end of the text).
    fn next_line_start(&self, line: usize) -> usize {
        if line + 1 < self.lines() {
            self.line_start(line + 1)
        } else {
            self.len()
        }
    }

    /// Applies the edits and puts the cursors at `after` (in the new text), in one step.
    pub fn apply_edits_then(&mut self, edits: Vec<(usize, usize, String)>, after: Vec<Sel>) {
        if edits.is_empty() {
            return;
        }
        self.apply_edits(edits);
        self.sels = after;
        self.normalize();
        if let Some(t) = self.undo.last_mut() {
            t.after = self.sels.clone();
        }
    }

    /// Comments or uncomments the lines (Ctrl+/): if every line with text already starts
    /// with `prefix`, takes it out; otherwise puts it in, at the smallest indent.
    pub fn toggle_comment(&mut self, prefix: &str) {
        if prefix.is_empty() {
            return;
        }
        let blocks = self.line_blocks();
        let mut lines = Vec::new();
        for (a, b) in &blocks {
            lines.extend(*a..=*b);
        }
        let texts: Vec<(usize, String)> = lines.iter().map(|&l| (l, self.line_text(l))).collect();
        let with_text: Vec<&(usize, String)> = texts.iter().filter(|(_, t)| !t.trim().is_empty()).collect();
        if with_text.is_empty() {
            return;
        }
        let commented = with_text.iter().all(|(_, t)| t.trim_start().starts_with(prefix));
        let indent = with_text.iter().map(|(_, t)| t.chars().take_while(|c| *c == ' ' || *c == '\t').count()).min().unwrap_or(0);
        let mut edits = Vec::new();
        for (l, t) in &with_text {
            let ls = self.line_start(*l);
            if commented {
                let lead = t.chars().take_while(|c| *c == ' ' || *c == '\t').count();
                let mut n = prefix.chars().count();
                if t.chars().nth(lead + n) == Some(' ') {
                    n += 1;
                }
                edits.push((ls + lead, ls + lead + n, String::new()));
            } else {
                edits.push((ls + indent, ls + indent, format!("{prefix} ")));
            }
        }
        self.apply_edits(edits);
    }

    /// Copies the lines of the selections below them (`down`) or above (Shift+Alt+↓/↑).
    pub fn duplicate_lines(&mut self, down: bool) {
        let blocks = self.line_blocks();
        let mut edits = Vec::new();
        let mut after = Vec::new();
        let mut shift = 0isize;
        for (a, b) in blocks {
            let start = self.line_start(a);
            let end = self.next_line_start(b);
            let mut block = self.slice(start, end);
            let at_end = end == self.len() && !block.ends_with('\n');
            if at_end {
                block.insert(0, '\n');
            }
            let n = block.chars().count() as isize;
            edits.push((end, end, block));
            for s in self.sels.iter().filter(|s| self.line_of(s.start()) >= a && self.line_of(s.start()) <= b) {
                let d = if down { shift + n } else { shift };
                after.push(Sel::new((s.anchor as isize + d) as usize, (s.head as isize + d) as usize));
            }
            shift += n;
        }
        self.apply_edits_then(edits, after);
    }

    /// Moves the lines of the selections one line up or down (Alt+↑/↓).
    pub fn move_lines(&mut self, up: bool) {
        let blocks = self.line_blocks();
        if blocks.is_empty() || (up && blocks[0].0 == 0) || (!up && blocks.last().unwrap().1 + 1 >= self.lines()) {
            return;
        }
        let mut edits = Vec::new();
        let mut after = Vec::new();
        for (a, b) in blocks {
            let (block_start, block_end) = (self.line_start(a), self.line_end(b));
            let block = self.slice(block_start, block_end);
            if up {
                let prev_start = self.line_start(a - 1);
                let prev = self.line_text(a - 1);
                let d = -((prev.chars().count() + 1) as isize);
                edits.push((prev_start, block_end, format!("{block}\n{prev}")));
                for s in self.sels.iter().filter(|s| self.line_of(s.start()) >= a && self.line_of(s.start()) <= b) {
                    after.push(Sel::new((s.anchor as isize + d) as usize, (s.head as isize + d) as usize));
                }
            } else {
                let next = self.line_text(b + 1);
                let next_end = self.line_end(b + 1);
                let d = (next.chars().count() + 1) as isize;
                edits.push((block_start, next_end, format!("{next}\n{block}")));
                for s in self.sels.iter().filter(|s| self.line_of(s.start()) >= a && self.line_of(s.start()) <= b) {
                    after.push(Sel::new((s.anchor as isize + d) as usize, (s.head as isize + d) as usize));
                }
            }
        }
        self.apply_edits_then(edits, after);
    }

    /// Deletes the lines of the selections (Ctrl+Shift+K).
    pub fn delete_lines(&mut self) {
        let blocks = self.line_blocks();
        let mut edits = Vec::new();
        for (a, b) in blocks {
            let mut start = self.line_start(a);
            let end = self.next_line_start(b);
            if end == self.len() && a > 0 && !self.slice(start, end).ends_with('\n') {
                start = self.line_end(a - 1);
            }
            edits.push((start, end, String::new()));
        }
        let cols: Vec<usize> = vec![self.col_of(self.primary_sel().head)];
        self.apply_edits(edits);
        let line = self.line_of(self.primary_sel().head);
        let p = self.pos_at_col(line, cols[0]);
        self.set_cursor(p, false);
        if let Some(t) = self.undo.last_mut() {
            t.after = self.sels.clone();
        }
    }

    /// A line below (or above) the cursor's, with its indent, without breaking the line
    /// (Ctrl+Enter, Ctrl+Shift+Enter).
    pub fn open_line(&mut self, above: bool) {
        self.edit_each(EditKind::Other, |d, _, s| {
            let line = d.line_of(s.head);
            let indent: String = d.line_text(line).chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            if above {
                let ls = d.line_start(line);
                (ls, ls, format!("{indent}\n"))
            } else {
                let le = d.line_end(line);
                (le, le, format!("\n{indent}"))
            }
        });
        if above {
            let sels: Vec<Sel> = self.sels.iter().map(|s| Sel::cursor(s.head.saturating_sub(1))).collect();
            self.sels = sels;
            self.normalize();
        }
    }
}

/// The line finishes its statement (or is not code: a comment, an annotation, a label).
fn statement_done(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with('#') || t.ends_with("*/") {
        return true;
    }
    // `@Test`, `@RequestMapping("/x")`: an annotation stands alone.
    if t.starts_with('@') && !t.contains(" = ") {
        return true;
    }
    // A comment at the end does not count.
    let code = t.split(" //").next().unwrap_or(t).trim_end();
    matches!(code.chars().last(), Some(';' | '{' | '}' | ',' | ':'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str, at: usize, keys: &str) -> (String, usize) {
        let mut d = CodeDoc::new(text);
        d.set_cursor(at, false);
        for c in keys.chars() {
            match c {
                '\t' => d.tab(),
                '\u{8}' => d.backspace(false),
                c => d.type_char(c),
            }
        }
        (d.text(), d.primary_sel().head)
    }

    #[test]
    fn pairs_close_and_tab_out() {
        // foo( → foo(|)
        assert_eq!(typed("foo", 3, "("), ("foo()".into(), 4));
        // in|) + Tab → in)|
        assert_eq!(typed("f(in)", 4, "\t"), ("f(in)".into(), 5));
        // Typing the closing one over it.
        assert_eq!(typed("", 0, "(a)"), ("(a)".into(), 3));
        // A quote after a word is an apostrophe.
        assert_eq!(typed("don", 3, "'"), ("don'".into(), 4));
        // Not before a word.
        assert_eq!(typed("x", 0, "("), ("(x".into(), 1));
        // Backspace in an empty pair takes both.
        assert_eq!(typed("", 0, "[\u{8}"), ("".into(), 0));
        // Tab with nothing to jump: indents.
        assert_eq!(typed("a", 0, "\t"), ("    a".into(), 4));
        // Nested: ((|)) Tab Tab → (())|.
        assert_eq!(typed("", 0, "((\t\t"), ("(())".into(), 4));
    }

    #[test]
    fn pairs_wrap_the_selection() {
        let mut d = CodeDoc::new("nome");
        d.set_sels(vec![Sel::new(0, 4)]);
        d.type_char('"');
        assert_eq!(d.text(), "\"nome\"");
        assert_eq!((d.primary_sel().start(), d.primary_sel().end()), (1, 5));
    }

    /// A document from a text with `|` marking the cursors.
    fn doc(marked: &str) -> CodeDoc {
        let mut text = String::new();
        let mut cursors = Vec::new();
        for c in marked.chars() {
            if c == '|' {
                cursors.push(text.chars().count());
            } else {
                text.push(c);
            }
        }
        let mut d = CodeDoc::new(&text);
        d.set_sels(cursors.into_iter().map(Sel::cursor).collect());
        d
    }
    /// The text with `|` at the cursors.
    fn shown(d: &CodeDoc) -> String {
        let mut out = String::new();
        let heads: Vec<usize> = d.sels().iter().map(|s| s.head).collect();
        for (i, c) in d.text().chars().enumerate() {
            if heads.contains(&i) {
                out.push('|');
            }
            out.push(c);
        }
        if heads.contains(&d.len()) {
            out.push('|');
        }
        out
    }

    #[test]
    fn types_at_every_cursor_and_undoes_in_one_step() {
        let mut d = doc("a|\nb|\nc|");
        d.insert("x");
        d.insert("y");
        assert_eq!(shown(&d), "axy|\nbxy|\ncxy|");
        d.undo();
        assert_eq!(shown(&d), "a|\nb|\nc|");
        d.redo();
        assert_eq!(shown(&d), "axy|\nbxy|\ncxy|");
    }

    #[test]
    fn a_space_starts_a_new_undo_step() {
        let mut d = doc("|");
        for c in "ab cd".chars() {
            d.insert(&c.to_string());
        }
        d.undo();
        assert_eq!(d.text(), "ab ");
        d.undo();
        assert_eq!(d.text(), "");
    }

    #[test]
    fn undoing_back_to_the_save_is_not_modified() {
        let mut d = doc("x|");
        assert!(!d.modified());
        d.insert("a");
        assert!(d.modified());
        d.undo();
        assert!(!d.modified());
        d.redo();
        d.mark_saved();
        d.insert("b");
        assert!(d.modified());
        d.undo();
        assert!(!d.modified());
        d.undo();
        assert!(d.modified());
        // An edit after the undo: the saved text can only come back by typing it.
        d.insert("c");
        assert!(d.modified());
    }

    #[test]
    fn backspace_removes_one_indent_level() {
        let mut d = doc("        |x");
        d.backspace(false);
        assert_eq!(shown(&d), "    |x");
        let mut d = doc("  a|");
        d.backspace(false);
        assert_eq!(shown(&d), "  |");
    }

    #[test]
    fn cursors_that_meet_join() {
        let mut d = doc("a|b|c");
        d.left(false, false);
        d.left(false, false);
        assert_eq!(d.sels().len(), 1);
        assert_eq!(shown(&d), "|abc");
    }

    #[test]
    fn up_and_down_keep_the_column() {
        let mut d = doc("abcdef|\nab\nabcdefgh");
        d.vertical(false, 1);
        assert_eq!(d.col_of(d.sels()[0].head), 2);
        d.vertical(false, 1);
        assert_eq!(d.col_of(d.sels()[0].head), 6);
    }

    #[test]
    fn tabs_count_as_cells() {
        let mut d = CodeDoc::new("\tx");
        d.tab_size = 4;
        assert_eq!(d.col_of(1), 4);
        assert_eq!(d.pos_at_col(0, 4), 1);
        assert_eq!(d.pos_at_col(0, 1), 0);
        assert_eq!(d.pos_at_col(0, 3), 1);
    }

    #[test]
    fn newline_keeps_and_adds_indent() {
        let mut d = doc("    if x {|");
        d.newline();
        assert_eq!(shown(&d), "    if x {\n        |");
    }

    #[test]
    fn enter_in_a_statement_not_finished_goes_deeper_as_the_eclipse() {
        // The first break of the statement: two levels in.
        let mut d = doc("    mvc.perform(post(\"/x\"))|");
        d.continuation = true;
        d.newline();
        assert_eq!(shown(&d), "    mvc.perform(post(\"/x\"))\n            |");
        // The next lines of it keep that place.
        let mut d = doc("    mvc.perform(post(\"/x\"))\n            .contentType(JSON)|");
        d.continuation = true;
        d.newline();
        assert_eq!(shown(&d), "    mvc.perform(post(\"/x\"))\n            .contentType(JSON)\n            |");
        // After the `;`, back to where it began.
        let mut d = doc("    mvc.perform(post(\"/x\"))\n            .andExpect(ok());|");
        d.continuation = true;
        d.newline();
        assert_eq!(shown(&d), "    mvc.perform(post(\"/x\"))\n            .andExpect(ok());\n    |");
        // A finished line, an annotation and an `if`: as before, and one level for the body.
        let mut d = doc("    @Test\n    int a = 1;|");
        d.continuation = true;
        d.newline();
        assert_eq!(shown(&d), "    @Test\n    int a = 1;\n    |");
        let mut d = doc("    @Test|");
        d.continuation = true;
        d.newline();
        assert_eq!(shown(&d), "    @Test\n    |");
        let mut d = doc("    if (x)|");
        d.continuation = true;
        d.newline();
        assert_eq!(shown(&d), "    if (x)\n        |");
        // Off (the other languages): the indent of the line.
        let mut d = doc("    x = foo|");
        d.newline();
        assert_eq!(shown(&d), "    x = foo\n    |");
    }

    #[test]
    fn tab_inserts_to_the_next_stop_and_indents_selected_lines() {
        let mut d = doc("ab|");
        d.tab();
        assert_eq!(shown(&d), "ab  |");
        let mut d = CodeDoc::new("a\nb\nc");
        d.set_sels(vec![Sel::new(0, 3)]);
        d.tab();
        assert_eq!(d.text(), "    a\n    b\nc");
        d.indent_lines(false);
        assert_eq!(d.text(), "a\nb\nc");
    }

    #[test]
    fn copy_without_selection_takes_the_line_and_pastes_above() {
        let mut d = doc("one|\ntwo");
        let t = d.copy();
        assert_eq!(t, "one\n");
        d.vertical(false, 1);
        d.paste(&t);
        assert_eq!(d.text(), "one\none\ntwo");
        assert_eq!(d.line_of(d.sels()[0].head), 2);
    }

    #[test]
    fn paste_moves_the_block_to_the_cursor_indent() {
        let mut d = CodeDoc::new("fn a() {\n    \n}\n");
        d.set_cursor(13, false);
        d.paste("if x {\n        foo();\n    }");
        assert_eq!(d.text(), "fn a() {\n    if x {\n        foo();\n    }\n}\n");
        // Whole lines with their indent, at the start of a blank line.
        let mut d = CodeDoc::new("x\n\n");
        d.set_cursor(2, false);
        d.paste("        a\n            b\n");
        assert_eq!(d.text(), "x\na\n    b\n\n");
        // A block whose first line has no indent, at the start of a blank line: as it came.
        let mut d = CodeDoc::new("x\n\n");
        d.set_cursor(2, false);
        d.paste("class A {\n    int x;\n}");
        assert_eq!(d.text(), "x\nclass A {\n    int x;\n}\n");
    }

    #[test]
    fn paste_splits_over_the_cursors() {
        let mut d = doc("|\n|\n|");
        d.paste("a\nb\nc");
        assert_eq!(shown(&d), "a|\nb|\nc|");
    }

    #[test]
    fn column_selection_one_per_line() {
        let mut d = CodeDoc::new("abcd\nabcd\nab");
        d.column_select((0, 1), (2, 3));
        assert_eq!(d.sels().len(), 3);
        d.insert("X");
        assert_eq!(d.text(), "aXd\naXd\naX");
    }

    #[test]
    fn word_moves() {
        let d = CodeDoc::new("foo.bar  baz");
        assert_eq!(d.word_right(0), 3);
        assert_eq!(d.word_right(3), 4);
        assert_eq!(d.word_right(7), 12);
        assert_eq!(d.word_left(12), 9);
        assert_eq!(d.word_at(5), (4, 7));
    }

    #[test]
    fn changes_are_reported_for_the_language_servers() {
        let mut d = doc("ab|");
        d.insert("c");
        d.undo();
        let ch = d.take_changes();
        assert_eq!(ch[0], Change { start: 2, removed: String::new(), inserted: "c".into() });
        assert_eq!(ch[1], Change { start: 2, removed: "c".into(), inserted: String::new() });
    }

    #[test]
    fn apply_edits_keeps_the_cursor() {
        let mut d = doc("let a = 1;|");
        d.apply_edits(vec![(4, 5, "value".into())]);
        assert_eq!(shown(&d), "let value = 1;|");
        d.undo();
        assert_eq!(d.text(), "let a = 1;");
    }

    #[test]
    fn crlf_is_one_step() {
        let mut d = doc("a|\r\nb");
        d.right(false, false);
        assert_eq!(d.sels()[0].head, 3);
        d.backspace(false);
        assert_eq!(d.text(), "ab");
    }

    #[test]
    fn big_text_edits_stay_fast() {
        let line = "    let x = something(a, b, c); // comment\n";
        let text = line.repeat(1_000_000);
        let mut d = CodeDoc::new(&text);
        let t = Instant::now();
        d.set_cursor(d.line_start(500_000), false);
        for _ in 0..1000 {
            d.insert("x");
        }
        assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
    }

    #[test]
    fn comment_and_uncomment_lines() {
        let mut d = CodeDoc::new("  a\n\n    b");
        d.set_sels(vec![Sel::new(0, d.len())]);
        d.toggle_comment("//");
        assert_eq!(d.text(), "  // a\n\n  //   b");
        d.set_sels(vec![Sel::new(0, d.len())]);
        d.toggle_comment("//");
        assert_eq!(d.text(), "  a\n\n    b");
    }

    #[test]
    fn move_and_duplicate_lines() {
        let mut d = doc("um\ndo|is\ntrês");
        d.move_lines(true);
        assert_eq!(shown(&d), "do|is\num\ntrês");
        d.move_lines(false);
        d.move_lines(false);
        assert_eq!(shown(&d), "um\ntrês\ndo|is");
        d.duplicate_lines(true);
        assert_eq!(shown(&d), "um\ntrês\ndois\ndo|is");
        d.undo();
        assert_eq!(d.text(), "um\ntrês\ndois");
        d.delete_lines();
        assert_eq!(d.text(), "um\ntrês");
    }

    #[test]
    fn open_line_below_and_above() {
        let mut d = doc("    a|b");
        d.open_line(false);
        assert_eq!(shown(&d), "    ab\n    |");
        let mut d = doc("    a|b");
        d.open_line(true);
        assert_eq!(shown(&d), "    |\n    ab");
    }
}
