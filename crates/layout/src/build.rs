//! A árvore do motor a partir das tags e dos atributos do `.gform`.
//!
//! O índice de cada nó é o mesmo da fonte: quem lê o arquivo (a glove-ui, o desenhador) acha o
//! retângulo de um componente pelo índice dele.
//!
//! The names are the English ones (`vocab` turns the Portuguese aliases into them).
//!
//! The anchors are in the attribute of the side: `top="logo.bottom"` is "my top at the bottom
//! of the logo". The target is `parent` or the id of a sibling, and the side after the dot may be
//! left out (the same side as the attribute: `top="logo"` is `logo.top`).

use crate::*;
use std::collections::HashMap;

/// A árvore como o arquivo a tem.
pub trait Source {
    fn len(&self) -> usize;
    fn tag(&self, i: usize) -> &str;
    fn attr(&self, i: usize, k: &str) -> Option<&str>;
    fn children(&self, i: usize) -> &[usize];
}

/// Um valor do arquivo que o motor não entende.
#[derive(Clone, Debug, PartialEq)]
pub enum BuildProblem {
    /// Um id que não existe entre os irmãos (numa âncora, numa barreira, num grupo, num fluxo).
    UnknownId { node: usize, attr: String, id: String },
    /// Dois nós com o mesmo id.
    DuplicateId { node: usize, id: String },
    BadValue { node: usize, attr: String, value: String },
    /// A âncora aponta para um lado de outro eixo (`topo="x.inicio"`).
    WrongAxis { node: usize, attr: String },
}

pub struct Built {
    pub layout: Layout,
    pub problems: Vec<BuildProblem>,
}

/// O espaço entre os componentes quando o contêiner não diz (`espaco`).
pub const GAP: f32 = 8.0;
/// O recuo da `<tela>` quando ela não diz (`recuo`, ou o `margem` antigo).
pub const SCREEN_PADDING: f32 = 20.0;

const ANCHORS: [(&str, usize); 6] = [("start", START), ("left", START), ("top", TOP), ("end", END), ("right", END), ("bottom", BOTTOM)];
const SIDES: [(&str, usize); 6] = [("start", START), ("left", START), ("top", TOP), ("end", END), ("right", END), ("bottom", BOTTOM)];

/// Monta a árvore do motor a partir de `root`.
pub fn build(src: &impl Source, root: usize) -> Built {
    let n = src.len();
    let mut b = Builder { src, problems: Vec::new(), parent: vec![usize::MAX; n], ids: HashMap::new() };
    for i in 0..n {
        for &c in src.children(i) {
            if c < n {
                b.parent[c] = i;
            }
        }
        // A <set> of a <variant> names the component it changes: not an id of its own.
        if let Some(id) = src.attr(i, "id").filter(|_| !matches!(src.tag(i), "set" | "variant")) {
            if b.ids.insert(id.to_string(), i).is_some() {
                b.problems.push(BuildProblem::DuplicateId { node: i, id: id.to_string() });
            }
        }
    }
    let nodes = (0..n).map(|i| b.node(i)).collect();
    Built { layout: Layout { nodes, root, rtl: false }, problems: b.problems }
}

struct Builder<'a, S: Source> {
    src: &'a S,
    problems: Vec<BuildProblem>,
    parent: Vec<usize>,
    ids: HashMap<String, usize>,
}

impl<S: Source> Builder<'_, S> {
    fn bad(&mut self, i: usize, k: &str, v: &str) {
        // A binding (`@id`, `{@id}`): its value comes while the screen runs, not a fault.
        if v.trim_start().starts_with('@') || v.contains("{@") {
            return;
        }
        self.problems.push(BuildProblem::BadValue { node: i, attr: k.into(), value: v.into() });
    }

    fn num(&mut self, i: usize, k: &str) -> Option<f32> {
        let v = self.src.attr(i, k)?;
        match v.trim().parse::<f32>() {
            Ok(x) if x.is_finite() => Some(x),
            _ => {
                self.bad(i, k, v);
                None
            }
        }
    }

    /// Um irmão pelo id (no mesmo contêiner).
    fn sibling(&mut self, i: usize, k: &str, id: &str) -> Option<usize> {
        match self.ids.get(id) {
            Some(&j) if self.parent[j] == self.parent[i] && j != i => Some(j),
            _ => {
                self.problems.push(BuildProblem::UnknownId { node: i, attr: k.into(), id: id.into() });
                None
            }
        }
    }

    fn id_list(&mut self, i: usize, k: &str) -> Vec<usize> {
        let Some(v) = self.src.attr(i, k) else { return Vec::new() };
        let v = v.to_string();
        v.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).filter_map(|id| self.sibling(i, k, id)).collect()
    }

    fn size(&mut self, i: usize, k: &str) -> Option<Size> {
        let v = self.src.attr(i, k)?.trim().to_string();
        Some(match v.as_str() {
            "wrap" => Size::Wrap,
            "fill" | "*" => Size::Fill,
            "match" => Size::Match,
            _ => {
                if let Some(p) = v.strip_suffix('%') {
                    match p.trim().parse::<f32>() {
                        Ok(p) => Size::Percent(p / 100.0),
                        Err(_) => {
                            self.bad(i, k, &v);
                            return None;
                        }
                    }
                } else {
                    match v.parse::<f32>() {
                        Ok(x) if x >= 0.0 => Size::Fixed(x),
                        _ => {
                            self.bad(i, k, &v);
                            return None;
                        }
                    }
                }
            }
        })
    }

    fn anchor(&mut self, i: usize, k: &str, slot: Option<usize>) -> Option<Anchor> {
        let v = self.src.attr(i, k)?.trim().to_string();
        let (who, side) = match v.split_once('.') {
            Some((w, s)) => (w.trim(), Some(s.trim())),
            None => (v.as_str(), None),
        };
        let side = match side {
            None => match slot {
                Some(s) => side_of(s),
                None => Side::Baseline,
            },
            Some("baseline") => Side::Baseline,
            Some(s) => match SIDES.iter().find(|(n, _)| *n == s) {
                Some(&(_, idx)) => side_of(idx),
                None => {
                    self.bad(i, k, &v);
                    return None;
                }
            },
        };
        let axis = slot.map(|s| s % 2).unwrap_or(1);
        if side.axis() != axis {
            self.problems.push(BuildProblem::WrongAxis { node: i, attr: k.into() });
            return None;
        }
        if side == Side::Baseline && slot.is_some() {
            self.problems.push(BuildProblem::WrongAxis { node: i, attr: k.into() });
            return None;
        }
        let target = if who == "parent" { Target::Parent } else { Target::Node(self.sibling(i, k, who)?) };
        Some(Anchor { target, side })
    }

    fn sides(&mut self, i: usize, base: &str, out: &mut [f32; 4]) {
        if let Some(v) = self.num(i, base) {
            *out = [v; 4];
        }
        if let Some(v) = self.num(i, &format!("{base}-h")) {
            out[START] = v;
            out[END] = v;
        }
        if let Some(v) = self.num(i, &format!("{base}-v")) {
            out[TOP] = v;
            out[BOTTOM] = v;
        }
        for (name, slot) in SIDES {
            if let Some(v) = self.num(i, &format!("{base}-{name}")) {
                out[slot] = v;
            }
        }
    }

    fn aligns(&mut self, i: usize, k: &str) -> [Option<Align>; 2] {
        let Some(v) = self.src.attr(i, k) else { return [None; 2] };
        let v = v.to_string();
        let mut out = [None; 2];
        for t in v.split(['|', ' ', ',']).map(str::trim).filter(|s| !s.is_empty()) {
            match t {
                "start" | "left" => out[0] = Some(Align::Start),
                "end" | "right" => out[0] = Some(Align::End),
                "top" => out[1] = Some(Align::Start),
                "bottom" => out[1] = Some(Align::End),
                "center" => out = [Some(Align::Center); 2],
                "center-h" => out[0] = Some(Align::Center),
                "center-v" => out[1] = Some(Align::Center),
                "stretch" => out = [Some(Align::Stretch); 2],
                "stretch-h" => out[0] = Some(Align::Stretch),
                "stretch-v" => out[1] = Some(Align::Stretch),
                _ => self.bad(i, k, t),
            }
        }
        out
    }

    fn node(&mut self, i: usize) -> Node {
        let src = self.src;
        let tag = src.tag(i);
        let mut nd = Node { children: src.children(i).to_vec(), ..Node::default() };
        let gap = self.num(i, "spacing");
        nd.kind = match tag {
            "constraints" => Kind::Constraint,
            "screen" | "column" | "panel" | "tab" => Kind::Linear { vertical: true },
            "row" => Kind::Linear { vertical: false },
            "grid" => {
                let cols = self.num(i, "columns").map(|c| c.max(1.0) as usize).unwrap_or(2);
                Kind::Grid { cols, first: self.num(i, "label-width") }
            }
            "stack" | "tabs" => Kind::Stack,
            "scroll" => Kind::Scroll { horizontal: src.attr(i, "direction") == Some("horizontal") },
            "guide" => {
                let vertical = src.attr(i, "orientation") != Some("horizontal");
                let v = src.attr(i, "position").unwrap_or("0").trim().to_string();
                let pos = if let Some(p) = v.strip_suffix('%') {
                    GuidePos::Percent(p.trim().parse::<f32>().unwrap_or_else(|_| {
                        self.bad(i, "position", &v);
                        0.0
                    }) / 100.0)
                } else {
                    match v.parse::<f32>() {
                        Ok(x) if x < 0.0 || v.starts_with('-') => GuidePos::End(-x),
                        Ok(x) => GuidePos::Begin(x),
                        Err(_) => {
                            self.bad(i, "position", &v);
                            GuidePos::Begin(0.0)
                        }
                    }
                };
                Kind::Guide { vertical, pos }
            }
            "barrier" => {
                let side = match src.attr(i, "side").unwrap_or("end") {
                    "start" | "left" => Side::Start,
                    "top" => Side::Top,
                    "bottom" => Side::Bottom,
                    "end" | "right" => Side::End,
                    v => {
                        let v = v.to_string();
                        self.bad(i, "side", &v);
                        Side::End
                    }
                };
                Kind::Barrier { side, ids: self.id_list(i, "ids") }
            }
            "group" => Kind::Group { ids: self.id_list(i, "ids") },
            "flow" => Kind::Flow { ids: self.id_list(i, "ids"), wrap: src.attr(i, "wrap") == Some("yes") },
            _ => Kind::Leaf,
        };
        let container = !matches!(nd.kind, Kind::Leaf | Kind::Guide { .. } | Kind::Barrier { .. } | Kind::Group { .. });
        if container {
            let g = gap.unwrap_or(if matches!(nd.kind, Kind::Constraint | Kind::Stack) { 0.0 } else { GAP });
            nd.gap = [g, self.num(i, "spacing-v").unwrap_or(g)];
        }
        // Os tamanhos.
        if let Some(s) = self.size(i, "width") {
            nd.size[0] = s;
        }
        if let Some(s) = self.size(i, "height") {
            nd.size[1] = s;
        }
        if tag != "screen" {
            if let Some(v) = self.num(i, "min-width") {
                nd.min[0] = v;
            }
            if let Some(v) = self.num(i, "min-height") {
                nd.min[1] = v;
            }
        }
        if let Some(v) = self.num(i, "max-width") {
            nd.max[0] = v;
        }
        if let Some(v) = self.num(i, "max-height") {
            nd.max[1] = v;
        }
        // The margins and the paddings (the old `margem` of `<tela>` and `<painel>`, which was
        // their padding, is read as `padding` by the loader).
        if tag == "screen" {
            nd.padding = [SCREEN_PADDING; 4];
        }
        self.sides(i, "margin", &mut nd.margin);
        self.sides(i, "padding", &mut nd.padding);
        for (name, slot) in SIDES {
            if let Some(v) = self.num(i, &format!("gone-margin-{name}")) {
                nd.gone_margin[slot] = Some(v);
            }
        }
        // As âncoras.
        for (name, slot) in ANCHORS {
            if src.attr(i, name).is_some() {
                nd.anchors[slot] = self.anchor(i, name, Some(slot));
            }
        }
        if src.attr(i, "baseline").is_some() {
            nd.baseline = self.anchor(i, "baseline", None);
        }
        if let Some(v) = self.num(i, "bias-h") {
            nd.bias[0] = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.num(i, "bias-v") {
            nd.bias[1] = v.clamp(0.0, 1.0);
        }
        for (a, k) in ["chain-h", "chain-v"].into_iter().enumerate() {
            if let Some(v) = src.attr(i, k) {
                nd.chain[a] = match v {
                    "spread" => Some(Chain::Spread),
                    "spread-inside" => Some(Chain::SpreadInside),
                    "packed" => Some(Chain::Packed),
                    _ => {
                        let v = v.to_string();
                        self.bad(i, k, &v);
                        None
                    }
                };
            }
        }
        if let Some(v) = self.num(i, "weight") {
            nd.weight = [v; 2];
        }
        if let Some(v) = self.num(i, "weight-h") {
            nd.weight[0] = v;
        }
        if let Some(v) = self.num(i, "weight-v") {
            nd.weight[1] = v;
        }
        if let Some(v) = src.attr(i, "ratio") {
            let v = v.trim().to_string();
            let r = match v.split_once(':') {
                Some((a, b)) => a.trim().parse::<f32>().ok().zip(b.trim().parse::<f32>().ok()).filter(|(_, b)| *b > 0.0).map(|(a, b)| a / b),
                None => v.parse::<f32>().ok(),
            };
            match r {
                Some(r) if r > 0.0 => nd.ratio = Some(r),
                _ => self.bad(i, "ratio", &v),
            }
        }
        if let Some(id) = src.attr(i, "circle") {
            let id = id.trim().to_string();
            if let Some(t) = self.sibling(i, "circle", &id) {
                nd.circle = Some((t, self.num(i, "radius").unwrap_or(0.0), self.num(i, "angle").unwrap_or(0.0)));
            }
        }
        nd.visibility = match src.attr(i, "visible") {
            None | Some("yes" | "true" | "1") => Visibility::Visible,
            Some("invisible") => Visibility::Invisible,
            Some("gone" | "no" | "false" | "0") => Visibility::Gone,
            Some(v) => {
                let v = v.to_string();
                self.bad(i, "visible", &v);
                Visibility::Visible
            }
        };
        let g = self.aligns(i, "gravity");
        nd.gravity = [g[0].unwrap_or(Align::Start), g[1].unwrap_or(Align::Start)];
        nd.align = self.aligns(i, "align");
        nd
    }
}

fn side_of(slot: usize) -> Side {
    match slot {
        START => Side::Start,
        TOP => Side::Top,
        END => Side::End,
        _ => Side::Bottom,
    }
}
