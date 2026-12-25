//! glove-ui: a biblioteca dos apps do Glove.
//!
//! Interface em modo imediato, desenhada por software com o visual do Glove,
//! nítida em qualquer escala e sem gastar CPU quando nada acontece.
//!
//! Um app implementa [`App`] (no mínimo `ui`, que desenha a janela a cada
//! quadro) e chama [`run`]. Veja `docs/GUIA.md` e os exemplos em `examples/`.

pub mod admin;
pub mod code;
pub mod clipfiles;
pub mod filebrowser;
pub mod image;
pub mod links;
pub mod menu;
pub mod print;
pub mod transition;
mod panels;
#[cfg_attr(feature = "gtk", allow(dead_code))]
#[doc(hidden)]
pub mod gpu;
#[cfg_attr(feature = "gtk", allow(dead_code))]
mod platform;
#[cfg(feature = "gtk")]
mod gtk_platform;
mod text;
pub mod ui;
pub use panels::{hsv_to_rgb, installed_families, ColorPanel, FontPanel};
pub use text::{Align, TextBuffer};

pub use glove_paint as paint;
/// Configurações do Glove (tema, escala, teclado…) que todo app segue.
pub use glove_config as config;
/// Traduções (a macro `tr!`), o idioma em uso e o separador decimal.
pub use glove_config::{idioma, tr, tr_dyn, virgula};
pub use ui::ScreenInfo;
pub use platform::{app_icon, local_time, theme_from_config, use_own_frame, use_own_frame_main, App, WaylandWindow, WindowOptions};
/// The `wayland-client` of the kit (the types of [`WaylandWindow`]), for the app to use the same version.
pub use smithay_client_toolkit::reexports::client as wayland_client;
#[cfg(not(feature = "gtk"))]
pub use platform::run;
/// Backend GTK 4 (feature `gtk`): as janelas do kit são janelas do GTK, com lugar para
/// widgets do sistema embaixo do desenho (`Ui::native_host`).
#[cfg(feature = "gtk")]
pub use gtk_platform::{redraw_soon, run, NativeHost};
#[cfg(feature = "gtk")]
pub use gtk4 as gtk;
pub use menu::{Menu, MenuItem};
pub use transition::Transition;
pub use filebrowser::{Choice, FileBrowser};
pub use ui::{CodeColors, CodeLook, CodeResponse, CodeViewState, Decorate, LineStyle, Phantom, Plain, Underline};
pub use ui::{disclosure_triangle, AlertKind, Column, Rect, TableResponse, TableRow, TableState, TableStyle, Ticks, Ui, SCROLLBAR_W, SEARCH_H, SEGMENT_H, SEGMENT_W, TABLE_HEADER_H, TabAction, TAB_STRIP_H};
pub use glove_paint::icons::Glyph;
/// Visual do app: seguir as Preferências, sempre clássico ou sempre moderno (`set_visual(Visual::Modern)` antes do `run`).
pub use glove_paint::theme::{set_visual, Visual};
pub use ui::Cursor;
pub use ui::DragImage;
