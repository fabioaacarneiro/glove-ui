//! The edits of the designer on the text of a `.gform`. The file is never written again from a
//! tree: each change touches only its place (a value, a tag put in, a tag taken out). So the
//! comments, the order of the attributes and the way the person writes stay as they were, and
//! changing a property changes one line.

use crate::form::{Form, Node, CONTAINERS};

/// Where a component goes: inside the container `parent`, at the position `index` among its
/// children (`index == children.len()`: at the end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drop {
    pub parent: usize,
    pub index: usize,
}

/// A text changed and where the component of the change starts in it (to keep it selected).
pub struct Edited {
    pub text: String,
    pub start: usize,
}

pub fn is_container(tag: &str) -> bool {
    CONTAINERS.contains(&tag)
}

/// The tag of a new component, with what makes it visible at once.
pub fn snippet(tag: &str) -> String {
    match tag {
        "button" => r#"<button text="Botão"/>"#.into(),
        "label" => r#"<label text="Rótulo"/>"#.into(),
        "title" => r#"<title text="Título"/>"#.into(),
        "small" => r#"<small text="Texto pequeno"/>"#.into(),
        "paragraph" => r#"<paragraph text="Um parágrafo de texto, que quebra a linha sozinho."/>"#.into(),
        "field" | "password" => format!(r#"<{tag} width="200"/>"#),
        "search" => r#"<search width="200" placeholder="Buscar"/>"#.into(),
        "textarea" => r#"<textarea width="*" height="80"/>"#.into(),
        "output" => r#"<output width="*" height="120" value="PING exemplo.org: 56 bytes"/>"#.into(),
        "checkbox" => r#"<checkbox text="Opção"/>"#.into(),
        "radio" => r#"<radio items="Primeira|Segunda"/>"#.into(),
        "dropdown" => r#"<dropdown items="Primeira|Segunda" width="160"/>"#.into(),
        "segmented" => "<segmented selected=\"0\">\n<segment text=\"Primeira\"/>\n<segment text=\"Segunda\"/>\n<segment text=\"Terceira\"/>\n</segmented>".into(),
        "segment" => r#"<segment text="Segmento"/>"#.into(),
        "slider" => r#"<slider min="0" max="100" value="50" width="200"/>"#.into(),
        "list" => r#"<list items="Um|Dois|Três" width="200" height="90"/>"#.into(),
        "progress" => r#"<progress value="0.5" width="200"/>"#.into(),
        "image" => r#"<image src="" width="160" height="120"/>"#.into(),
        "icon" => r#"<icon name="glove.Files" size="48"/>"#.into(),
        "charmap" => r#"<charmap range="U+0021-U+007E" width="300" height="200"/>"#.into(),
        "glyph" => r#"<glyph text="A" width="84" height="84"/>"#.into(),
        "keyboard" => r#"<keyboard layout="auto" width="560" height="220"/>"#.into(),
        "clock" => r#"<clock width="216" height="216"/>"#.into(),
        "grid" => r#"<grid columns="2"/>"#.into(),
        "panel" => r#"<panel title="Painel"/>"#.into(),
        "tab" => r#"<tab title="Aba"/>"#.into(),
        "tabs" => "<tabs>\n<tab title=\"Aba 1\"/>\n</tabs>".into(),
        "spacer" => r#"<spacer size="10"/>"#.into(),
        "constraints" => r#"<constraints width="fill" height="fill"/>"#.into(),
        "stack" => r#"<stack width="fill" height="200"/>"#.into(),
        "guide-v" => r#"<guide orientation="vertical" position="50%"/>"#.into(),
        "guide-h" => r#"<guide orientation="horizontal" position="50%"/>"#.into(),
        "barrier" => r#"<barrier side="end" ids=""/>"#.into(),
        "flow" => r#"<flow ids="" wrap="yes" spacing="8"/>"#.into(),
        _ => format!("<{tag}/>"),
    }
}

/// The spaces at the start of the line where `at` is (only if nothing else comes before it).
fn indent_at(src: &str, at: usize) -> String {
    let ls = src[..at].rfind('\n').map_or(0, |k| k + 1);
    src[ls..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

/// True when only spaces come before `at` on its line.
fn starts_line(src: &str, at: usize) -> bool {
    let ls = src[..at].rfind('\n').map_or(0, |k| k + 1);
    src[ls..at].chars().all(|c| c == ' ' || c == '\t')
}

/// The unit of indentation of the file (two spaces when nothing tells).
fn unit(src: &str) -> String {
    for l in src.lines() {
        let w: String = l.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        if !w.is_empty() && l.trim_start().starts_with('<') {
            return if w.starts_with('\t') { "\t".into() } else { " ".repeat(w.len().clamp(1, 4)) };
        }
    }
    "  ".into()
}

/// A snippet of several lines with each line after the first moved to `indent`.
fn indented(snippet: &str, indent: &str, unit: &str) -> String {
    let mut out = String::new();
    let lines: Vec<&str> = snippet.lines().collect();
    for (k, l) in lines.iter().enumerate() {
        if k > 0 {
            out.push('\n');
            out.push_str(indent);
            // The lines in the middle of a container of the snippet go one level in.
            if k + 1 < lines.len() {
                out.push_str(unit);
            }
        }
        out.push_str(l.trim_start());
    }
    out
}

/// Where the text of a new component goes for `drop`: (byte, text to put, the offset of the
/// tag inside that text). Replaces `replace` bytes from the byte (a `/>` that becomes `>…</tag>`).
fn plan_insert(src: &str, form: &Form, drop: Drop, snippet: &str) -> (usize, usize, String, usize) {
    let nodes = form.nodes();
    let p = &nodes[drop.parent];
    let kids = &p.children;
    let u = unit(src);
    if drop.index < kids.len() {
        // Before a child: on its own line if the child has one, else beside it.
        let c = &nodes[kids[drop.index]];
        if starts_line(src, c.start) {
            let ind = indent_at(src, c.start);
            let t = format!("{}\n{ind}", indented(snippet, &ind, &u));
            (c.start, 0, t, 0)
        } else {
            let t = format!("{} ", indented(snippet, &indent_at(src, c.start), &u));
            (c.start, 0, t, 0)
        }
    } else if let Some(&last) = kids.last() {
        // After the last child, on a line of its own.
        let c = &nodes[last];
        let ind = indent_at(src, c.start);
        let body = indented(snippet, &ind, &u);
        (c.end, 0, format!("\n{ind}{body}"), ind.len() + 1)
    } else {
        // An empty container: the first child, one level in.
        let ind = indent_at(src, p.start);
        let inner = format!("{ind}{u}");
        let body = indented(snippet, &inner, &u);
        if p.inner_end == p.attr_at {
            // `<linha/>` becomes `<linha>…</linha>`.
            let t = format!(">\n{inner}{body}\n{ind}</{}>", p.tag);
            (p.attr_at, p.end - p.attr_at, t, 2 + inner.len())
        } else {
            let t = format!("\n{inner}{body}\n{ind}");
            // Without the blanks that were between `>` and `</tag>`.
            let gt = src[..p.inner_end].rfind('>').map_or(p.inner_end, |k| k + 1);
            (gt, p.inner_end - gt, t, 1 + inner.len())
        }
    }
}

/// Puts the component `snippet` in its place.
pub fn insert(src: &str, form: &Form, drop: Drop, snippet: &str) -> Edited {
    let (at, replace, t, off) = plan_insert(src, form, drop, snippet);
    let mut text = String::with_capacity(src.len() + t.len());
    text.push_str(&src[..at]);
    text.push_str(&t);
    text.push_str(&src[at + replace..]);
    Edited { text, start: at + off }
}

/// What taking a node out removes: the node, and its line when nothing else is on it.
fn removal(src: &str, n: &Node) -> (usize, usize) {
    let ls = src[..n.start].rfind('\n').map_or(0, |k| k + 1);
    let le = src[n.end..].find('\n').map_or(src.len(), |k| n.end + k);
    let alone_before = src[ls..n.start].trim().is_empty();
    let alone_after = src[n.end..le].trim().is_empty();
    if alone_before && alone_after && ls > 0 {
        // The whole line, with its line break.
        (ls - 1, le)
    } else {
        // Only the node and one blank after it (or before it, at the end of a line).
        let mut e = n.end;
        if src[e..].starts_with(' ') {
            e += 1;
            (n.start, e)
        } else if n.start > 0 && src[..n.start].ends_with(' ') {
            (n.start - 1, e)
        } else {
            (n.start, e)
        }
    }
}

/// Takes the node `i` out (not the screen).
pub fn remove(src: &str, form: &Form, i: usize) -> Option<String> {
    if i == 0 {
        return None;
    }
    let n = &form.nodes()[i];
    let (a, b) = removal(src, n);
    Some(format!("{}{}", &src[..a], &src[b..]))
}

/// True when `inner` is `outer` or inside it.
pub fn within(form: &Form, inner: usize, outer: usize) -> bool {
    let mut k = Some(inner);
    while let Some(i) = k {
        if i == outer {
            return true;
        }
        k = form.nodes()[i].parent;
    }
    false
}

/// Moves the node `i` to `drop` (not into itself).
pub fn move_node(src: &str, form: &Form, i: usize, drop: Drop) -> Option<Edited> {
    if i == 0 || within(form, drop.parent, i) {
        return None;
    }
    let n = &form.nodes()[i];
    // The same place: before itself or just after itself.
    if n.parent == Some(drop.parent) {
        let pos = form.nodes()[drop.parent].children.iter().position(|c| *c == i)?;
        if drop.index == pos || drop.index == pos + 1 {
            return None;
        }
    }
    let snippet = src[n.start..n.end].to_string();
    let (at, replace, t, off) = plan_insert(src, form, drop, &snippet);
    let (a, b) = removal(src, n);
    // Both edits on the text as it is: the later one first.
    let mut text = src.to_string();
    if at >= b {
        text.replace_range(at..at + replace, &t);
        text.replace_range(a..b, "");
        Some(Edited { text, start: at + off - (b - a) })
    } else if at + replace <= a {
        text.replace_range(a..b, "");
        text.replace_range(at..at + replace, &t);
        Some(Edited { text, start: at + off })
    } else {
        None
    }
}

/// Where the name of the attribute whose value starts at `value` starts (the name in the file,
/// which may be a Portuguese alias of the English one).
fn name_start(src: &str, value: usize) -> usize {
    let eq = src[..value].rfind('=').unwrap_or(value);
    let before = src[..eq].trim_end();
    before.rfind(|c: char| c.is_whitespace()).map_or(eq, |k| k + 1)
}

/// XML of a value of an attribute.
fn escape(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

/// Sets an attribute of the node `i` (an empty value takes it out). Only its place changes.
pub fn set_attr(src: &str, form: &Form, i: usize, key: &str, value: &str) -> String {
    let n = &form.nodes()[i];
    let mut text = src.to_string();
    // Only the attributes in the text (a variant can add others to the preview).
    match n.attrs.iter().take(n.values.len()).position(|(k, _)| k == key) {
        Some(k) => {
            let v = n.values[k].clone();
            if value.is_empty() {
                // ` key="…"`: from the blank before the name to the closing quote.
                let name = name_start(src, v.start);
                let a = src[..name].trim_end().len();
                text.replace_range(a..v.end + 1, "");
            } else {
                text.replace_range(v, &escape(value));
            }
        }
        None if !value.is_empty() => text.insert_str(n.attr_at, &format!(" {key}=\"{}\"", escape(value))),
        None => {}
    }
    text
}

/// Several attributes of several nodes at once (one step of undo): each change touches only its
/// place. A later change of the same attribute of the same node wins.
pub fn set_many(src: &str, form: &Form, changes: &[(usize, &str, String)]) -> String {
    // The last value of each (node, attribute).
    let mut last: Vec<(usize, &str, &str)> = Vec::new();
    for (i, k, v) in changes {
        match last.iter_mut().find(|(j, kk, _)| j == i && kk == k) {
            Some(e) => e.2 = v,
            None => last.push((*i, k, v)),
        }
    }
    // The pieces to replace, from the end of the text to the start (the places stay valid).
    let mut pieces: Vec<(usize, usize, String)> = Vec::new();
    let mut inserts: std::collections::BTreeMap<usize, String> = std::collections::BTreeMap::new();
    for (i, key, value) in last {
        let n = &form.nodes()[i];
        // Only the attributes in the text (a variant can add others to the preview).
    match n.attrs.iter().take(n.values.len()).position(|(k, _)| k == key) {
            Some(k) => {
                let v = n.values[k].clone();
                if value.is_empty() {
                    let name = name_start(src, v.start);
                    let a = src[..name].trim_end().len();
                    pieces.push((a, v.end + 1, String::new()));
                } else {
                    pieces.push((v.start, v.end, escape(value)));
                }
            }
            None if !value.is_empty() => inserts.entry(n.attr_at).or_default().push_str(&format!(" {key}=\"{}\"", escape(value))),
            None => {}
        }
    }
    for (at, t) in inserts {
        pieces.push((at, at, t));
    }
    pieces.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut text = src.to_string();
    for (a, b, t) in pieces {
        text.replace_range(a..b, &t);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "<screen title=\"T\">\n  <!-- o topo -->\n  <title text=\"Olá\"/>\n  <row spacing=\"8\">\n    <button id=\"a\" text=\"A\"/>\n    <button id=\"b\" text=\"B\"/>\n  </row>\n  <column/>\n</screen>\n";

    fn f(s: &str) -> Form {
        Form::parse(s).unwrap()
    }

    fn idx(form: &Form, id: &str) -> usize {
        form.nodes().iter().position(|n| n.attr("id") == Some(id)).unwrap()
    }

    #[test]
    fn mudar_um_atributo_muda_uma_linha_so() {
        let form = f(SRC);
        let a = idx(&form, "a");
        let t = set_attr(SRC, &form, a, "text", "Salvar & sair");
        let diff: Vec<_> = SRC.lines().zip(t.lines()).filter(|(x, y)| x != y).collect();
        assert_eq!(diff.len(), 1);
        assert!(t.contains(r#"<button id="a" text="Salvar &amp; sair"/>"#));
        assert!(t.contains("<!-- o topo -->"));
        // Novo, e tirado.
        let t = set_attr(SRC, &form, a, "width", "120");
        assert!(t.contains(r#"<button id="a" text="A" width="120"/>"#));
        let form2 = f(&t);
        let t2 = set_attr(&t, &form2, idx(&form2, "a"), "width", "");
        assert_eq!(t2, SRC);
    }

    #[test]
    fn por_no_fim_no_meio_e_num_conteiner_vazio() {
        let form = f(SRC);
        let linha = form.nodes().iter().position(|n| n.tag == "row").unwrap();
        // No fim da linha.
        let e = insert(SRC, &form, Drop { parent: linha, index: 2 }, r#"<button id="c" text="C"/>"#);
        assert!(e.text.contains("    <button id=\"b\" text=\"B\"/>\n    <button id=\"c\" text=\"C\"/>\n  </row>"));
        assert!(e.text[e.start..].starts_with("<button id=\"c\""));
        f(&e.text);
        // No meio.
        let e = insert(SRC, &form, Drop { parent: linha, index: 1 }, r#"<button id="c"/>"#);
        assert!(e.text.contains("    <button id=\"a\" text=\"A\"/>\n    <button id=\"c\"/>\n    <button id=\"b\""));
        assert!(e.text[e.start..].starts_with("<button id=\"c\""));
        // Na coluna vazia (`<column/>` vira `<column>…</column>`).
        let col = form.nodes().iter().position(|n| n.tag == "column").unwrap();
        let e = insert(SRC, &form, Drop { parent: col, index: 0 }, "<label text=\"R\"/>");
        assert!(e.text.contains("  <column>\n    <label text=\"R\"/>\n  </column>\n</screen>"), "{}", e.text);
        assert!(e.text[e.start..].starts_with("<label"));
        f(&e.text);
    }

    #[test]
    fn tirar_e_mover() {
        let form = f(SRC);
        let a = idx(&form, "a");
        let t = remove(SRC, &form, a).unwrap();
        assert!(!t.contains("id=\"a\""));
        assert!(t.contains("  <row spacing=\"8\">\n    <button id=\"b\""));
        f(&t);
        // O "a" para o fim da tela, e o "b" para antes do título.
        let e = move_node(SRC, &form, a, Drop { parent: 0, index: 3 }).unwrap();
        assert!(e.text.contains("  <column/>\n  <button id=\"a\" text=\"A\"/>\n</screen>"), "{}", e.text);
        assert!(e.text[e.start..].starts_with("<button id=\"a\""));
        let form2 = f(&e.text);
        assert_eq!(form2.nodes().iter().filter(|n| n.attr("id") == Some("a")).count(), 1);
        let b = idx(&form, "b");
        let e = move_node(SRC, &form, b, Drop { parent: 0, index: 0 }).unwrap();
        assert!(e.text.contains("<!-- o topo -->\n  <button id=\"b\" text=\"B\"/>\n  <title"), "{}", e.text);
        assert!(e.text[e.start..].starts_with("<button id=\"b\""));
        // Para dentro de si mesmo, não.
        let linha = form.nodes().iter().position(|n| n.tag == "row").unwrap();
        assert!(move_node(SRC, &form, linha, Drop { parent: linha, index: 0 }).is_none());
    }

    #[test]
    fn varias_mudancas_de_uma_vez() {
        let f = f(SRC);
        let a = idx(&f, "a");
        let b = idx(&f, "b");
        let t = set_many(SRC, &f, &[(a, "top", "parent.top".into()), (a, "text", "X".into()), (b, "id", "".into()), (b, "margin", "4".into())]);
        assert!(t.contains(r#"<button id="a" text="X" top="parent.top"/>"#), "{t}");
        assert!(t.contains(r#"<button text="B" margin="4"/>"#), "{t}");
        assert!(t.contains("<!-- o topo -->"));
    }

    #[test]
    fn cada_componente_novo_e_valido() {
        for (tag, _) in crate::form::TAGS.iter().filter(|(t, _)| !matches!(*t, "screen" | "tab" | "segment" | "variant" | "set" | "menubar" | "menu" | "item" | "style")) {
            let form = f(SRC);
            let e = insert(SRC, &form, Drop { parent: 0, index: 0 }, &snippet(tag));
            assert!(Form::parse(&e.text).is_ok(), "{tag}: {}", e.text);
        }
    }

    #[test]
    fn a_portuguese_file_is_edited_in_place() {
        // An old screen: the Portuguese names are aliases; a change keeps the name in the file.
        let src = "<tela><restricoes><botao id=\"a\" texto=\"A\" margem-topo=\"8\" topo=\"pai.topo\"/></restricoes></tela>";
        let f = Form::parse(src).unwrap();
        let a = idx(&f, "a");
        assert_eq!(f.nodes()[a].tag, "button");
        assert_eq!(f.nodes()[a].attr("top"), Some("parent.top"));
        let t = set_many(src, &f, &[(a, "margin-top", "16".into()), (a, "top", "".into())]);
        assert_eq!(t, "<tela><restricoes><botao id=\"a\" texto=\"A\" margem-topo=\"16\"/></restricoes></tela>");
    }
}
