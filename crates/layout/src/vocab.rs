//! The words of the `.gform` format. English is the base: the tags, the attributes and the
//! values are English. The first screens were written in Portuguese, so the Portuguese names
//! are read as aliases (`<botao texto="…">` is `<button text="…">`), and old files keep loading.
//! Whoever reads a `.gform` passes the names through here and only sees the English ones.

use std::borrow::Cow;

/// The tags: (Portuguese alias, English).
pub const TAG_ALIASES: &[(&str, &str)] = &[
    ("tela", "screen"),
    ("coluna", "column"),
    ("linha", "row"),
    ("grade", "grid"),
    ("painel", "panel"),
    ("rolagem", "scroll"),
    ("abas", "tabs"),
    ("aba", "tab"),
    ("restricoes", "constraints"),
    ("camadas", "stack"),
    ("guia", "guide"),
    ("barreira", "barrier"),
    ("grupo", "group"),
    ("fluxo", "flow"),
    ("rotulo", "label"),
    ("titulo", "title"),
    ("pequeno", "small"),
    ("paragrafo", "paragraph"),
    ("botao", "button"),
    ("campo", "field"),
    ("senha", "password"),
    ("busca", "search"),
    ("texto", "textarea"),
    ("saida", "output"),
    ("segmentos", "segmented"),
    ("caixa", "checkbox"),
    ("opcoes", "radio"),
    ("menu", "dropdown"),
    ("deslizante", "slider"),
    ("lista", "list"),
    ("progresso", "progress"),
    ("icone", "icon"),
    ("segmento", "segment"),
    ("mapa-de-caracteres", "charmap"),
    ("caractere", "glyph"),
    ("teclado", "keyboard"),
    ("relogio", "clock"),
    ("separador", "separator"),
    ("espaco", "spacer"),
    ("imagem", "image"),
    ("barra-de-menus", "menubar"),
    ("barra-menus", "menubar"),
];

/// The attributes: (Portuguese alias, English).
pub const ATTR_ALIASES: &[(&str, &str)] = &[
    ("titulo", "title"),
    ("atalho", "shortcut"),
    ("papel", "role"),
    ("margem", "margin"),
    ("espaco", "spacing"),
    ("espaco-v", "spacing-v"),
    ("largura", "width"),
    ("altura", "height"),
    ("min-largura", "min-width"),
    ("max-largura", "max-width"),
    ("min-altura", "min-height"),
    ("max-altura", "max-height"),
    ("redimensionavel", "resizable"),
    ("colunas", "columns"),
    ("largura-rotulo", "label-width"),
    ("selecionada", "selected"),
    ("selecionado", "selected"),
    ("texto", "text"),
    ("cor", "color"),
    ("negrito", "bold"),
    ("tamanho", "size"),
    ("nome", "name"),
    ("acao", "action"),
    ("alvo", "target"),
    ("intervalo", "range"),
    ("linhas", "lines"),
    ("segundos", "seconds"),
    ("numeros", "numbers"),
    ("origem", "source"),
    ("celula", "cell"),
    ("padrao", "default"),
    ("valor", "value"),
    ("dica-vazia", "placeholder"),
    ("marcado", "checked"),
    ("itens", "items"),
    ("visivel", "visible"),
    ("ativo", "enabled"),
    ("dica", "tooltip"),
    ("recuo", "padding"),
    ("orientacao", "orientation"),
    ("pos", "position"),
    ("lado", "side"),
    ("quebra", "wrap"),
    ("gravidade", "gravity"),
    ("alinhar", "align"),
    ("direcao", "direction"),
    ("fonte", "src"),
    ("topo", "top"),
    ("baixo", "bottom"),
    ("inicio", "start"),
    ("fim", "end"),
    ("esquerda", "left"),
    ("direita", "right"),
    ("base", "baseline"),
    ("vies-h", "bias-h"),
    ("vies-v", "bias-v"),
    ("cadeia-h", "chain-h"),
    ("cadeia-v", "chain-v"),
    ("peso", "weight"),
    ("peso-h", "weight-h"),
    ("peso-v", "weight-v"),
    ("proporcao", "ratio"),
    ("circulo", "circle"),
    ("raio", "radius"),
    ("angulo", "angle"),
];

/// The Portuguese pieces of the compound attributes (`margem-topo` is `margin-top`).
const PIECES: &[(&str, &str)] = &[("margem-se-sumir", "gone-margin"), ("margem", "margin"), ("recuo", "padding"), ("topo", "top"), ("baixo", "bottom"), ("inicio", "start"), ("fim", "end"), ("esquerda", "left"), ("direita", "right")];

/// The words of the values: (Portuguese alias, English).
const WORDS: &[(&str, &str)] = &[
    ("pai", "parent"),
    ("topo", "top"),
    ("baixo", "bottom"),
    ("inicio", "start"),
    ("fim", "end"),
    ("esquerda", "left"),
    ("direita", "right"),
    ("base", "baseline"),
    ("conteudo", "wrap"),
    ("preencher", "fill"),
    ("restricao", "match"),
    ("sim", "yes"),
    ("nao", "no"),
    ("invisivel", "invisible"),
    ("some", "gone"),
    ("espalhada", "spread"),
    ("dentro", "spread-inside"),
    ("agrupada", "packed"),
    ("centro", "center"),
    ("centro-h", "center-h"),
    ("centro-v", "center-v"),
    ("esticar", "stretch"),
    ("esticar-h", "stretch-h"),
    ("esticar-v", "stretch-v"),
];

/// The English name of a tag (an unknown one stays as it is).
pub fn tag(name: &str) -> &str {
    TAG_ALIASES.iter().find(|(pt, _)| *pt == name).map_or(name, |(_, en)| en)
}

/// The English name of an attribute (an unknown one stays as it is).
pub fn attr(name: &str) -> Cow<'_, str> {
    if let Some((_, en)) = ATTR_ALIASES.iter().find(|(pt, _)| *pt == name) {
        return Cow::Borrowed(en);
    }
    // `margem-topo`, `recuo-h`, `margem-se-sumir-inicio`…
    for (pt, en) in PIECES.iter().take(3) {
        if let Some(rest) = name.strip_prefix(pt).and_then(|r| r.strip_prefix('-')) {
            let side = PIECES.iter().skip(3).find(|(p, _)| *p == rest).map_or(rest, |(_, e)| e);
            return Cow::Owned(format!("{en}-{side}"));
        }
    }
    Cow::Borrowed(name)
}

fn word(w: &str) -> &str {
    WORDS.iter().find(|(pt, _)| *pt == w).map_or(w, |(_, en)| en)
}

/// The English form of a value of the attribute `attr` (already English). Only the values that
/// are words of the format change: a text, an id or a number stays as it is.
pub fn value<'a>(attr: &str, v: &'a str) -> Cow<'a, str> {
    match attr {
        // An anchor: `pai.topo` is `parent.top`; the id before the dot stays.
        "top" | "bottom" | "start" | "end" | "left" | "right" | "baseline" => {
            let t = v.trim();
            let (who, side) = match t.split_once('.') {
                Some((w, s)) => (w.trim(), Some(s.trim())),
                None => (t, None),
            };
            let who = if who == "pai" { "parent" } else { who };
            Cow::Owned(match side {
                Some(s) => format!("{who}.{}", word(s)),
                None => who.to_string(),
            })
        }
        "width" | "height" | "visible" | "enabled" | "bold" | "default" | "checked" | "resizable" | "wrap" | "chain-h" | "chain-v" | "side" => {
            let w = word(v.trim());
            if w == v { Cow::Borrowed(v) } else { Cow::Owned(w.to_string()) }
        }
        "role" => match v.trim() {
            "janela" => Cow::Borrowed("window"),
            "aplicativo" => Cow::Borrowed("app"),
            _ => Cow::Borrowed(v),
        },
        "gravity" | "align" => Cow::Owned(v.split(['|', ' ', ',']).filter(|s| !s.is_empty()).map(word).collect::<Vec<_>>().join(" ")),
        "color" => match v.trim().strip_prefix("tema.") {
            Some(rest) => Cow::Owned(format!(
                "theme.{}",
                match rest {
                    "acento" => "accent",
                    "texto" => "text",
                    "texto-apagado" => "text-dim",
                    "separador" => "separator",
                    o => o,
                }
            )),
            None => Cow::Borrowed(v),
        },
        _ => Cow::Borrowed(v),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portuguese_names_are_aliases() {
        assert_eq!(tag("botao"), "button");
        assert_eq!(tag("button"), "button");
        assert_eq!(attr("margem-topo"), "margin-top");
        assert_eq!(attr("margem-se-sumir-inicio"), "gone-margin-start");
        assert_eq!(attr("recuo-h"), "padding-h");
        assert_eq!(attr("texto"), "text");
        assert_eq!(attr("margin-top"), "margin-top");
        assert_eq!(value("top", "logo.baixo"), "logo.bottom");
        assert_eq!(value("start", "pai.inicio"), "parent.start");
        assert_eq!(value("width", "restricao"), "match");
        assert_eq!(value("visible", "some"), "gone");
        assert_eq!(value("align", "fim baixo"), "end bottom");
        assert_eq!(value("text", "sim"), "sim");
        assert_eq!(value("color", "tema.acento"), "theme.accent");
    }
}
