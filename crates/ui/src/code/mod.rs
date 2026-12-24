//! The code editor of the kit: the document ([`CodeDoc`]) and what the view draws over it
//! ([`CodeLook`], [`Decor`]). The view itself is [`crate::Ui::code_view`].

mod doc;
pub use doc::{parse_snippet, Change, CodeDoc, EditKind, ParsedSnippet, Sel, SnippetSession, DEFAULT_PAIRS};
