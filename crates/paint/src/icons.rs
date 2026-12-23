//! Ícones vetoriais originais, desenhados em qualquer tamanho.

use crate::draw::*;
use crate::font::Fonts;
use tiny_skia::{Color, PathBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Terminal,
    /// The Glove Code (the code editor and IDE).
    Code,
    Folder,
    /// O app Arquivos: pasta de gel azul com um rosto sorrindo.
    Files,
    Globe,
    /// A Jangada, o navegador do Glove.
    Jangada,
    TextEditor,
    Calculator,
    Settings,
    Window,
    Generic,
    /// Relógio mostrando (hora, minuto).
    Clock(u8, u8),
    Trash,
    /// Lixeira com papéis (há itens nela).
    TrashFull(u8),
    /// Símbolo de ejetar (o Lixo do Dock enquanto se arrasta um disco).
    Eject,
    /// Chaveiro com duas chaves douradas (Acesso às Chaves).
    Keychain,
    Disk,
    /// Arquivo de texto.
    Document,
    /// Arquivo de imagem.
    Picture,
    /// Arquivo de tipo desconhecido.
    File,
    Notes,
    Search,
    Chars,
    Camera,
    Monitor,
    Chess,
    /// Disco brilhante com uma nota musical (Música).
    Music,
    /// Caderno de couro marrom com um @ dourado (Contatos).
    Contacts,
    /// Folha de calendário com o dia de hoje (Agenda).
    Calendar,
    /// Tela escura com o triângulo de tocar e furos de filme (Vídeo).
    Video,
    /// Folha de registro com linhas coloridas (Registros).
    Logs,
    /// Chip prateado com um "i" (Informações do Sistema).
    Info,
    /// Bola azul brilhante com um "?" (Ajuda).
    Help,
    /// Livro escuro com "Aa" dourado (Dicionário).
    Dictionary,
    /// Livro claro com um "F" grande e uma fita (Livro de Fontes).
    FontBook,
    /// Clipe de papel (anexo).
    Clip,
    /// Selo picotado com uma andorinha e o carimbo (Correio).
    Mail,
    /// Tela plana (preferência de Monitor).
    Display,
    Mouse,
    Trackpad,
    /// Pasta especial: a pasta azul com um desenho em relevo na frente.
    SpecialFolder(FolderKind),
    AudioFile,
    VideoFile,
    ArchiveFile,
    PdfFile,
    CodeFile,
    /// Painéis das Preferências.
    Pref(PrefKind),
    /// Utilitário de Rede: globo em grade com a tela de radar.
    NetUtility,
    /// Visualizador: fotos com a lupa.
    Viewer,
    /// Casa (a pasta de início na barra lateral do Arquivos).
    House,
    /// Compasso de desenho em forma de "A" (Aplicativos na barra lateral).
    AppsPlace,
    /// Utilitário de Disco: o HD com o estetoscópio.
    DiskUtility,
    /// Utilitário de Arquivo: caixa de papelão com zíper.
    Archiver,
    /// Pendrive (disco removível).
    Removable,
    /// CD ou DVD.
    Optical,
    /// Servidor conectado (compartilhamento de rede).
    Server,
    /// Fase 10: Cópias de Segurança, Central de Apps, Fotos, Gravador, Mensagens.
    Backup,
    AppCenter,
    Photos,
    Recorder,
    Messages,
    /// Todos os Apps (a grade de apps): disco de metal com o foguete.
    AppsGrid,
    /// Ícone de um tema do sistema, pelo nome (ex.: "firefox"); número da tabela de nomes.
    System(u32),
}

/// Ícones dos painéis das Preferências (desenhos próprios).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrefKind {
    /// Grade de painéis ("Mostrar Todos").
    ShowAll,
    /// Paleta com as cores de destaque.
    Appearance,
    /// Prateleira de vidro com ícones.
    Dock,
    Keyboard,
    /// Teclado com a tecla de atalho acesa.
    Shortcuts,
    /// Quadro com a mesa (papel de parede).
    Desktop,
    /// Alto-falante com ondas.
    Sound,
    /// Lâmpada acesa.
    Energy,
    /// Esfera azul com as ondas do Wi-Fi.
    Network,
    /// Folha de calendário com um relógio na frente.
    DateTime,
    /// Lista de apps com a seta verde de "abrir".
    LoginItems,
    /// Figura de braços abertos num círculo azul (símbolo de acessibilidade).
    Access,
    /// Duas silhuetas (contas de usuário).
    Accounts,
    /// Balão de fala com letras de vários alfabetos.
    International,
    /// Pendrive na frente de um disco.
    Removable,
    /// Fone sem fio com ondas.
    Wireless,
    /// Pasta azul com uma placa de "compartilhada".
    Sharing,
    /// Três ícones de app com um selo de "padrão".
    DefaultApps,
    /// Impressora com uma folha saindo.
    Printer,
    /// Caixa com as setas circulares de atualizar.
    Update,
    /// Disco rígido com o símbolo de ligar.
    StartupDisk,
    /// Rosto de perfil com ondas de som saindo da boca.
    Speech,
    /// Cadeado (Segurança).
    Security,
    /// Janelas espalhadas (Exposé e Painel).
    Expose,
    /// Tela com o painel de login (Telas do Sistema).
    LoginScreen,
}

/// Pastas especiais (Mesa, Documentos…), cada uma com seu desenho.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FolderKind {
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Applications,
    Home,
    Public,
    Templates,
    /// Pasta inteligente (busca salva): pasta roxa com engrenagem.
    Smart,
}

impl Icon {
    /// Já redesenhado na linguagem do Tiger (Fase 9.11): traz a própria sombra.
    pub fn tiger_style(self) -> bool {
        // Todos, menos os dos temas do sistema.
        !matches!(self, Icon::System(_))
    }

    pub fn from_name(s: &str) -> Self {
        match s {
            "terminal" => Icon::Terminal,
            "code" | "gcode" => Icon::Code,
            "folder" => Icon::Folder,
            "files" => Icon::Files,
            "globe" | "browser" => Icon::Globe,
            "jangada" => Icon::Jangada,
            "editor" | "text" => Icon::TextEditor,
            "calculator" => Icon::Calculator,
            "settings" => Icon::Settings,
            "window" => Icon::Window,
            "clock" => Icon::Clock(10, 10),
            "trash" => Icon::Trash,
            "trash-full" => Icon::TrashFull(crate::tiger::TRASH_FULL_AT),
            "disk" => Icon::Disk,
            "removable" | "pendrive" => Icon::Removable,
            "optical" | "cd" | "dvd" => Icon::Optical,
            "server" => Icon::Server,
            "netutil" => Icon::NetUtility,
            "viewer" => Icon::Viewer,
            "diskutil" => Icon::DiskUtility,
            "archiver" => Icon::Archiver,
            "house" => Icon::House,
            "apps-place" => Icon::AppsPlace,
            "apps-grid" => Icon::AppsGrid,
            "backup" => Icon::Backup,
            "appcenter" => Icon::AppCenter,
            "photos" => Icon::Photos,
            "recorder" => Icon::Recorder,
            "messages" => Icon::Messages,
            "document" => Icon::Document,
            "picture" | "image" => Icon::Picture,
            "file" => Icon::File,
            "notes" => Icon::Notes,
            "search" => Icon::Search,
            "chars" => Icon::Chars,
            "camera" => Icon::Camera,
            "monitor" => Icon::Monitor,
            "display" => Icon::Display,
            "mouse" => Icon::Mouse,
            "trackpad" => Icon::Trackpad,
            "chess" => Icon::Chess,
            "music" => Icon::Music,
            "contacts" => Icon::Contacts,
            "calendar" => Icon::Calendar,
            "video" => Icon::Video,
            "logs" => Icon::Logs,
            "info" => Icon::Info,
            "help" => Icon::Help,
            "dictionary" => Icon::Dictionary,
            "keychain" => Icon::Keychain,
            "fontbook" => Icon::FontBook,
            "mail" => Icon::Mail,
            "" | "generic" => Icon::Generic,
            // Qualquer outro nome: o ícone do tema do sistema (apps de fora).
            other => Icon::System(intern(other)),
        }
    }

    /// O desenho próprio do tema do Mide (mide-icons) para os apps do Glove que têm um
    /// equivalente lá: o tema traz os do Mide com estes nomes, além dos freedesktop.
    fn mide_name(self) -> Option<&'static str> {
        Some(match self {
            Icon::Files => "mide-files",
            Icon::Terminal => "mide-terminal",
            Icon::TextEditor => "mide-text-editor",
            Icon::Settings => "mide-settings",
            Icon::Calculator => "mide-calculator",
            Icon::Camera => "mide-screenshot",
            Icon::Viewer => "mide-image-viewer",
            Icon::Photos => "mide-photos",
            Icon::Monitor => "mide-system-monitor",
            Icon::DiskUtility => "mide-disks",
            Icon::Backup => "mide-backup",
            Icon::AppCenter => "mide-software-store",
            Icon::Recorder => "mide-recorder",
            Icon::Messages => "mide-chat",
            Icon::Music => "mide-music",
            Icon::Video => "mide-video-player",
            Icon::Contacts => "mide-contacts",
            Icon::Dictionary => "mide-dictionary",
            Icon::FontBook => "mide-fonts",
            Icon::Mail => "mide-mail",
            Icon::Help => "mide-help",
            Icon::Globe => "mide-web-browser",
            Icon::Mouse => "mide-mouse",
            Icon::Info => "mide-about",
            _ => return None,
        })
    }

    /// O ícone de cada painel das Preferências nos temas do sistema (os nomes
    /// freedesktop de "preferências"), para os painéis acompanharem o tema escolhido
    /// como os apps. Só vale para um tema de fora: no do próprio Glove fica o desenho dele.
    fn pref_name(self) -> Option<&'static str> {
        let Icon::Pref(k) = self else { return None };
        Some(match k {
            PrefKind::ShowAll => "view-app-grid",
            PrefKind::Appearance => "preferences-desktop-theme",
            PrefKind::Dock => "dock",
            PrefKind::Keyboard => "preferences-desktop-keyboard",
            PrefKind::Shortcuts => "preferences-desktop-keyboard-shortcuts",
            PrefKind::Desktop => "preferences-desktop-wallpaper",
            PrefKind::Sound => "preferences-desktop-sound",
            PrefKind::Energy => "preferences-system-power",
            PrefKind::Network => "preferences-system-network",
            PrefKind::DateTime => "preferences-system-time",
            PrefKind::LoginItems => "preferences-system-startup",
            PrefKind::Access => "preferences-desktop-accessibility",
            PrefKind::Accounts => "preferences-system-users",
            PrefKind::International => "preferences-desktop-locale",
            PrefKind::Removable => "drive-removable-media",
            PrefKind::Wireless => "preferences-system-bluetooth",
            PrefKind::Sharing => "preferences-system-sharing",
            PrefKind::DefaultApps => "preferences-desktop-default-applications",
            PrefKind::Printer => "preferences-devices-printer",
            PrefKind::Update => "system-software-update",
            PrefKind::StartupDisk => "drive-harddisk",
            PrefKind::Speech => "preferences-desktop-text-to-speech",
            PrefKind::Security => "preferences-system-privacy",
            PrefKind::Expose => "preferences-system-windows",
            PrefKind::LoginScreen => "preferences-system-login",
        })
    }

    /// Nome do ícone equivalente nos temas do sistema (freedesktop), para usar o
    /// tema escolhido nas Preferências também nos apps e pastas do Glove.
    fn freedesktop_name(self) -> Option<&'static str> {
        Some(match self {
            Icon::Terminal => "utilities-terminal",
            Icon::Folder => "folder",
            Icon::Files => "system-file-manager",
            Icon::Globe => "web-browser",
            // Fica com o desenho dela em qualquer tema (nenhum tema de fora tem a Jangada).
            Icon::Jangada => "jangada",
            Icon::TextEditor => "accessories-text-editor",
            Icon::Calculator => "accessories-calculator",
            Icon::Settings => "preferences-system",
            Icon::Trash => "user-trash",
            Icon::TrashFull(_) => "user-trash-full",
            Icon::Eject => "media-eject",
            Icon::Disk => "drive-harddisk",
            Icon::Removable => "drive-removable-media-usb",
            Icon::Optical => "media-optical",
            Icon::Server => "network-server",
            Icon::NetUtility => "network-workgroup",
            Icon::Viewer => "image-viewer",
            Icon::DiskUtility => "gnome-disks",
            Icon::Backup => "deja-dup",
            Icon::AppCenter => "system-software-install",
            Icon::Photos => "shotwell",
            Icon::Recorder => "audio-input-microphone",
            Icon::Messages => "internet-chat",
            Icon::Archiver => "file-roller",
            Icon::House => "user-home",
            Icon::AppsPlace => "folder-applications",
            Icon::Document => "text-x-generic",
            Icon::Picture => "image-x-generic",
            Icon::File => "text-x-generic",
            Icon::Notes => "accessories-notes",
            Icon::Search => "system-search",
            Icon::Chars => "accessories-character-map",
            Icon::Camera => "applets-screenshooter",
            Icon::Monitor => "utilities-system-monitor",
            Icon::Chess => "gnome-chess",
            Icon::Music => "multimedia-audio-player",
            Icon::Contacts => "x-office-address-book",
            Icon::Video => "multimedia-video-player",
            Icon::Logs => "logviewer",
            Icon::Info => "dialog-information",
            Icon::Help => "help-browser",
            Icon::Dictionary => "accessories-dictionary",
            Icon::Keychain => "dialog-password",
            Icon::FontBook => "font-x-generic",
            Icon::Mail => "mail-client",
            Icon::Display => "video-display",
            Icon::Mouse => "input-mouse",
            Icon::Trackpad => "input-touchpad",
            Icon::AudioFile => "audio-x-generic",
            Icon::VideoFile => "video-x-generic",
            Icon::ArchiveFile => "package-x-generic",
            Icon::PdfFile => "application-pdf",
            Icon::CodeFile => "text-x-script",
            Icon::SpecialFolder(k) => match k {
                FolderKind::Desktop => "user-desktop",
                FolderKind::Documents => "folder-documents",
                FolderKind::Downloads => "folder-download",
                FolderKind::Pictures => "folder-pictures",
                FolderKind::Music => "folder-music",
                FolderKind::Videos => "folder-videos",
                FolderKind::Applications => "folder",
                FolderKind::Home => "user-home",
                FolderKind::Public => "folder-publicshare",
                FolderKind::Templates => "folder-templates",
                FolderKind::Smart => "folder-saved-search",
            },
            _ => return None,
        })
    }
}

/// Nomes dos ícones do sistema já vistos (o `Icon` guarda só o número).
fn names() -> &'static std::sync::Mutex<Vec<String>> {
    static N: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> = std::sync::OnceLock::new();
    N.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

fn intern(name: &str) -> u32 {
    let mut v = names().lock().unwrap();
    match v.iter().position(|n| n == name) {
        Some(i) => i as u32,
        None => {
            v.push(name.to_string());
            (v.len() - 1) as u32
        }
    }
}

/// Tema de ícones escolhido nas Preferências ("" = os desenhados pelo Glove).
static THEME: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Troca o tema de ícones (chamado ao ler a configuração).
/// O tema de ícones padrão: o "Glove" em arquivos PNG (gerado pelo `glove-art` a
/// partir destes mesmos desenhos e instalado com o Glove). É mais leve que desenhar
/// cada ícone na hora; os desenhos ficam só para o que o tema não tem e para os
/// ícones vivos (Agenda com o dia, Relógio, os níveis do Lixo).
pub const DEFAULT_THEME: &str = "Glove";

/// Data fixa para os calendários (mês × 100 + dia; 0 = hoje).
static FIXED_DATE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Fixa a data dos ícones de calendário (o `glove-art` gera o tema de ícones com
/// uma data só, para o tema não mudar conforme o dia em que foi gerado).
pub fn fix_calendar_date(month: u32, day: u32) {
    FIXED_DATE.store(month * 100 + day, std::sync::atomic::Ordering::Relaxed);
}

/// (mês, dia) dos calendários: o de hoje no horário local, ou o fixado.
pub(crate) fn calendar_date() -> (u32, u32) {
    let f = FIXED_DATE.load(std::sync::atomic::Ordering::Relaxed);
    if f > 0 {
        return (f / 100, f % 100);
    }
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_mon as u32 + 1, tm.tm_mday as u32)
    }
}

/// Escolhe o tema (vazio = o padrão; sem o tema instalado, os desenhos).
pub fn set_theme(name: &str) {
    let name = if name.is_empty() && crate::sysicons::has_theme(DEFAULT_THEME) { DEFAULT_THEME } else { name };
    if let Ok(mut t) = THEME.lock() {
        if *t != name {
            *t = name.to_string();
        }
    }
}

/// O tema de ícones em uso agora (para quem guarda desenhos feitos com ele).
pub fn theme_name() -> String {
    THEME.lock().map(|t| t.clone()).unwrap_or_default()
}

/// Tema do sistema para os apps de fora quando o Glove usa os próprios ícones:
/// o do GTK (o que o resto do sistema mostra), senão o Adwaita.
fn system_theme() -> String {
    static T: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        for f in [home.join(".config/gtk-3.0/settings.ini"), home.join(".config/gtk-4.0/settings.ini"), "/etc/gtk-3.0/settings.ini".into()] {
            if let Ok(t) = std::fs::read_to_string(f) {
                if let Some(v) = t.lines().find_map(|l| l.trim().strip_prefix("gtk-icon-theme-name")).and_then(|v| v.split('=').nth(1)) {
                    return v.trim().trim_matches('"').to_string();
                }
            }
        }
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "icon-theme"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Adwaita".into())
    })
    .clone()
}

/// Desenha a imagem de um tema do sistema; falso se o tema não tem o ícone.
/// Nos temas do Mide, o desenho colorido mesmo pequeno (as listas do Arquivos): os
/// de contorno ficam para a barra lateral (`draw_sidebar`).
fn draw_themed(pm: &mut Canvas, theme: &str, name: &str, x: f32, y: f32, s: f32) -> bool {
    let k = pm.scale;
    let px = (s * k).round() as u32;
    let img = crate::sysicons::image_keyed(theme, name, px, theme.starts_with("mide"));
    // With pictures left for the next painting (the time limit of this one is over),
    // nothing is drawn now: not the drawing that stands for an icon the theme does not
    // have, which would show for one frame in the place of the real one.
    let Some((img, id)) = img else { return crate::budget::left() };
    // Placed whole on the pixel: on the GPU only a reference (the GPU keeps the picture).
    let (w, h) = (img.width(), img.height());
    pm.draw_frozen(id, &crate::gpu::Pic::Pixmap(img), w, h, (x * k).round() / k, (y * k).round() / k);
    true
}

/// Desenha o ícone ocupando o quadrado (x, y, s, s).
pub fn draw(pm: &mut Canvas, fonts: &Fonts, icon: Icon, x: f32, y: f32, s: f32, letter: Option<char>) {
    // Os ícones ficam com as cores deles também no modo escuro.
    let remap = std::mem::replace(&mut pm.dark_remap, false);
    let grad = crate::draw::set_grad_remap((false, false));
    draw_icon(pm, fonts, icon, x, y, s, letter);
    crate::draw::set_grad_remap(grad);
    pm.dark_remap = remap;
}

fn draw_icon(pm: &mut Canvas, fonts: &Fonts, icon: Icon, x: f32, y: f32, s: f32, letter: Option<char>) {
    // Os ícones novos (estilo Tiger) já têm a sombra no formato do objeto.
    if icon.tiger_style() {
        draw_bare(pm, fonts, icon, x, y, s, letter);
        return;
    }
    // Sombra de contato suave sob o ícone (mesa, Arquivos).
    pm.fill(oval(x + s * 0.12, y + s * 0.86, s * 0.76, s * 0.12),
        &radial(x + s * 0.5, y + s * 0.92, s * 0.4, &[(0.0, rgba(0, 0, 0, 90)), (1.0, rgba(0, 0, 0, 0))]),
    );
    draw_bare(pm, fonts, icon, x, y, s, letter);
}

/// Ícone de barra lateral (Arquivos, Abrir/Salvar). Na aparência Moderno, o de
/// contorno (simbólico) do tema pintado de `tint`, como nas barras laterais de hoje;
/// no clássico (ou se nenhum tema tiver o simbólico), o ícone desenhado normal.
pub fn draw_sidebar(pm: &mut Canvas, fonts: &Fonts, icon: Icon, x: f32, y: f32, s: f32, tint: Color) {
    if crate::theme::modern() {
        let name = match icon {
            Icon::Pref(PrefKind::Network) | Icon::NetUtility => Some("network-workgroup"),
            Icon::AppsPlace | Icon::SpecialFolder(FolderKind::Applications) => Some("view-app-grid"),
            Icon::Removable => Some("drive-removable-media"),
            _ => icon.freedesktop_name(),
        };
        if let Some(name) = name {
            let chosen = THEME.lock().map(|t| t.clone()).unwrap_or_default();
            let sym = format!("{name}-symbolic");
            // Um pouco menor que o colorido: o contorno ocupa o quadrado todo.
            let side = (s * 0.75).round();
            let px = (side * pm.scale).round() as u32;
            for theme in [chosen.as_str(), "Adwaita"] {
                if theme.is_empty() || theme == DEFAULT_THEME {
                    continue;
                }
                if let Some(img) = crate::sysicons::image_tinted(theme, &sym, px, tint) {
                    let k = pm.scale;
                    let off = (s - side) / 2.0;
                    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
                    pm.draw_pixmap_t(img.as_ref().as_ref(), &paint, tiny_skia::Transform::from_translate(((x + off) * k).round(), ((y + off) * k).round()));
                    return;
                }
            }
        }
    }
    draw_bare(pm, fonts, icon, x, y, s, None);
}

/// The drawing of Glove in the shape of the Mide icons: the rounded square filled to the
/// edge, with the light on top. The Finder face is cut to the shape; the rocket and the
/// Jangada (drawn in a round badge) are enlarged until the inside of the badge (the rays,
/// the sky and the sea) fills the square.
fn mide_tile(pm: &mut Canvas, fonts: &Fonts, icon: Icon, x: f32, y: f32, s: f32) {
    let k = pm.scale;
    let px = (s * k).round().max(1.0) as u32;
    // The tile of the Mide icons: 3% from the edge, corners of 23% of the side.
    let (m, r) = (s * 0.031, s * 0.227);
    let zoom = match icon {
        Icon::Files => 1.2,
        Icon::AppsGrid => 1.12,
        _ => 1.0,
    };
    let (Some(mut inner), Some(mut mask), Some(mut cut)) = (Canvas::new(s, s, k), tiny_skia::Mask::new(px, px), tiny_skia::Pixmap::new(px, px)) else {
        draw_raw(pm, fonts, icon, x, y, s, None);
        return;
    };
    let big = s * zoom;
    let o = (s - big) / 2.0;
    match icon {
        Icon::AppsGrid => crate::icons10::apps_grid_on(&mut inner, o, o, big, true),
        Icon::Jangada => crate::tiger_real::jangada_on(&mut inner, o, o, big, true),
        // The magnifier of Glove on a light tile.
        Icon::Search => {
            inner.fill_rect(0.0, 0.0, s, s, &vgrad(0.0, s, &[(0.0, rgba(252, 252, 254, 255)), (1.0, rgba(214, 218, 226, 255))]));
            let d = s * 0.74;
            draw_raw(&mut inner, fonts, icon, (s - d) / 2.0, (s - d) / 2.0, d, None);
        }
        // The clock face of Glove on a dark tile.
        Icon::Clock(..) => {
            inner.fill_rect(0.0, 0.0, s, s, &vgrad(0.0, s, &[(0.0, rgba(78, 82, 94, 255)), (1.0, rgba(28, 30, 36, 255))]));
            let d = s * 0.84;
            draw_raw(&mut inner, fonts, icon, (s - d) / 2.0, (s - d) / 2.0, d, None);
        }
        Icon::Files => draw_raw(&mut inner, fonts, icon, o, o, big, None),
        // The page of the calendar on a white tile.
        Icon::Calendar => {
            inner.fill_rect(0.0, 0.0, s, s, &solid(rgba(255, 255, 255, 255)));
            let d = s * 0.86;
            draw_raw(&mut inner, fonts, icon, (s - d) / 2.0, (s - d) / 2.0, d, None);
        }
        // Any other app: its drawing on a light tile.
        _ => {
            inner.fill_rect(0.0, 0.0, s, s, &vgrad(0.0, s, &[(0.0, rgba(250, 250, 252, 255)), (1.0, rgba(218, 222, 230, 255))]));
            let d = s * 0.78;
            draw_raw(&mut inner, fonts, icon, (s - d) / 2.0, (s - d) / 2.0, d, None);
        }
    }
    if let Some(shape) = rrect(m, m, s - 2.0 * m, s - 2.0 * m, r) {
        mask.fill_path(&shape, tiny_skia::FillRule::Winding, true, tiny_skia::Transform::from_scale(k, k));
    }
    cut.draw_pixmap(0, 0, inner.pm.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), Some(&mask));
    // A soft shadow under the tile, the tile, the light on top and a fine edge.
    pm.fill(rrect(x + m, y + m + s * 0.018, s - 2.0 * m, s - 2.0 * m, r), &solid(rgba(0, 0, 0, 46)));
    pm.draw_pixmap_t(cut.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::from_translate((x * k).round(), (y * k).round()));
    pm.fill(rrect(x + m, y + m, s - 2.0 * m, s - 2.0 * m, r), &vgrad(y + m, y + s * 0.6, &[(0.0, rgba(255, 255, 255, 40)), (1.0, rgba(255, 255, 255, 0))]));
    pm.stroke(rrect(x + m + 0.25, y + m + 0.25, s - 2.0 * m - 0.5, s - 2.0 * m - 0.5, r), &solid(rgba(0, 0, 0, 34)), 0.5);
}

/// O ícone sem a sombra de contato (no Dock os ícones ficam direto no vidro).
pub fn draw_bare(pm: &mut Canvas, fonts: &Fonts, icon: Icon, x: f32, y: f32, s: f32, letter: Option<char>) {
    let chosen = THEME.lock().map(|t| t.clone()).unwrap_or_default();
    // Apps de fora: o ícone deles no tema (o escolhido ou o do sistema).
    if let Icon::System(i) = icon {
        let name = names().lock().ok().and_then(|v| v.get(i as usize).cloned()).unwrap_or_default();
        let theme = if chosen.is_empty() { system_theme() } else { chosen };
        if !draw_themed(pm, &theme, &name, x, y, s) {
            window(pm, fonts, x, y, s, letter);
        }
        return;
    }
    // Tema escolhido: os do Glove também (se o tema tiver o equivalente). No tema do
    // próprio Glove, o Lixo cheio fica desenhado (o tema guarda só um nível dele).
    let live = chosen == DEFAULT_THEME && matches!(icon, Icon::TrashFull(_));
    if !chosen.is_empty() && !live {
        // No tema do Mide, o desenho próprio dele primeiro. O Arquivos (o Finder), o
        // Todos os Apps (o foguete) e a Jangada ficam com o desenho do Glove, no formato
        // dos ícones do Mide.
        if chosen.starts_with("mide") {
            if matches!(icon, Icon::Files | Icon::AppsGrid | Icon::Jangada | Icon::Search | Icon::Clock(..)) && s >= 8.0 {
                mide_tile(pm, fonts, icon, x, y, s);
                return;
            }
            if let Some(name) = icon.mide_name() {
                if draw_themed(pm, &chosen, name, x, y, s) {
                    return;
                }
            }
        }
        if let Some(name) = icon.freedesktop_name() {
            if draw_themed(pm, &chosen, name, x, y, s) {
                return;
            }
        }
        // Os painéis das Preferências, num tema de fora.
        if chosen != DEFAULT_THEME {
            if let Some(name) = icon.pref_name() {
                if draw_themed(pm, &chosen, name, x, y, s) {
                    return;
                }
            }
        }
        // In the Mide theme, an app of Glove the theme has no picture for: the drawing of
        // Glove in the shape of the Mide icons (not left as the only different one).
        if chosen.starts_with("mide") && s >= 8.0 && is_app_icon(icon) {
            mide_tile(pm, fonts, icon, x, y, s);
            return;
        }
    }
    // Os ícones novos são detalhados: desenhados uma vez por tamanho e reaproveitados.
    if icon.tiger_style() && s >= 12.0 {
        if let Some((img, pad, side)) = cached(fonts, icon, letter, s, pm.scale) {
            // Centrado: o tamanho guardado pode diferir 1 pixel do pedido. Na GPU, só a
            // referência: a placa guarda a imagem e a reaproveita.
            let off = (s - side) / 2.0 - pad;
            pm.draw_frozen(img.1, &img.0, img.2, img.3, x + off, y + off);
            return;
        }
    }
    draw_raw(pm, fonts, icon, x, y, s, letter);
}

thread_local! {
    /// Ícones já desenhados: (ícone e o dia, para a Agenda; lado em pixels; escala) → imagem.
    static CACHE: std::cell::RefCell<Vec<((String, u32, u32), Frozen)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Bytes guardados no cache de ícones desenhados (para medir a memória).
pub fn cache_bytes() -> usize {
    CACHE.with(|m| m.borrow().iter().map(|(_, c)| c.0.len()).sum())
}

/// O ícone pronto no tamanho `s` (em pixels inteiros), com uma margem para a sombra.
/// A picture drawn once and kept: its pixels (shared), the id the GPU keeps it by, and
/// its size in pixels.
type Frozen = (crate::gpu::Pic, u64, u32, u32);

fn cached(fonts: &Fonts, icon: Icon, letter: Option<char>, s: f32, scale: f32) -> Option<(Frozen, f32, f32)> {
    // Grandes (ampliação do Dock): de 2 em 2 pixels, metade dos desenhos.
    let raw = (s * scale).max(1.0);
    let px = if raw > 64.0 { ((raw / 2.0).round() * 2.0) as u32 } else { raw.round() as u32 };
    let side = px as f32 / scale;
    let pad = (side * 0.1).ceil();
    // A Agenda mostra o dia de hoje: muda de imagem à meia-noite.
    let day = if matches!(icon, Icon::Calendar) {
        unsafe {
            let t = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&t, &mut tm);
            tm.tm_yday as u32
        }
    } else {
        0
    };
    let key = (format!("{icon:?}{letter:?}{day}"), px, scale.to_bits());
    if let Some(c) = CACHE.with(|m| m.borrow().iter().find(|(k, _)| *k == key).map(|(_, c)| c.clone())) {
        return Some((c, pad, side));
    }
    let mut c = Canvas::new(side + 2.0 * pad, side + 2.0 * pad, scale)?;
    draw_raw(&mut c, fonts, icon, pad, pad, side, letter);
    let (pw, ph) = (c.px_width(), c.px_height());
    let c: Frozen = (crate::gpu::Pic::Pixmap(std::rc::Rc::new(c.pm)), crate::gpu::new_picture_id(), pw, ph);
    CACHE.with(|m| {
        let mut m = m.borrow_mut();
        m.push((key, c.clone()));
        // No máximo uns 12 MB por processo: os mais antigos saem primeiro.
        let mut total: usize = m.iter().map(|(_, c)| c.0.len()).sum();
        while m.len() > 1 && total > 12 << 20 {
            total -= m[0].1 .0.len();
            m.remove(0);
        }
    });
    Some((c, pad, side))
}

/// O desenho em si (sem tema e sem guardar).
fn draw_raw(pm: &mut Canvas, fonts: &Fonts, icon: Icon, x: f32, y: f32, s: f32, letter: Option<char>) {
    match icon {
        Icon::Terminal => crate::tiger_real::terminal(pm, x, y, s),
        Icon::Code => crate::tiger_real::code_app(pm, x, y, s),
        Icon::Folder => folder(pm, x, y, s),
        Icon::Files => crate::tiger_real::files_app(pm, x, y, s),
        Icon::Globe => crate::tiger_real::compass(pm, fonts, x, y, s),
        Icon::Jangada => crate::tiger_real::jangada(pm, x, y, s),
        Icon::TextEditor => crate::tiger_real::editor(pm, x, y, s),
        Icon::Calculator => crate::tiger::calculator(pm, fonts, x, y, s),
        Icon::Settings => crate::tiger_real::settings(pm, x, y, s),
        Icon::Window => crate::tiger_prefs::window(pm, fonts, x, y, s, letter),
        Icon::System(_) => window(pm, fonts, x, y, s, letter),
        Icon::Generic => crate::tiger_prefs::generic(pm, fonts, x, y, s, letter),
        Icon::Clock(h, m) => crate::tiger::clock(pm, fonts, x, y, s, h, m),
        Icon::Trash => crate::tiger_real::trash(pm, x, y, s, 0),
        Icon::TrashFull(n) => crate::tiger_real::trash(pm, x, y, s, n),
        Icon::Eject => crate::tiger::eject(pm, x, y, s),
        Icon::Removable => crate::tiger::removable(pm, x, y, s),
        Icon::Optical => crate::tiger::optical(pm, x, y, s),
        Icon::Server => crate::tiger::server(pm, x, y, s),
        Icon::NetUtility => crate::tiger_prefs::net_utility(pm, x, y, s),
        Icon::Viewer => crate::tiger_real::viewer(pm, x, y, s),
        Icon::DiskUtility => crate::tiger_real::disk_utility(pm, x, y, s),
        Icon::Backup => crate::icons10::backup(pm, x, y, s),
        Icon::AppCenter => crate::icons10::app_center(pm, x, y, s),
        Icon::Photos => crate::icons10::photos(pm, x, y, s),
        Icon::Recorder => crate::icons10::recorder(pm, x, y, s),
        Icon::Messages => crate::icons10::messages(pm, x, y, s),
        Icon::AppsGrid => crate::icons10::apps_grid(pm, x, y, s),
        Icon::Archiver => crate::tiger_prefs::archiver(pm, x, y, s),
        Icon::House => crate::tiger_real::house(pm, x, y, s),
        Icon::AppsPlace => crate::tiger_real::apps_place(pm, x, y, s),
        Icon::Disk => crate::tiger_real::disk(pm, x, y, s),
        Icon::Document => crate::tiger::document(pm, x, y, s, true),
        Icon::File => crate::tiger::document(pm, x, y, s, false),
        Icon::Picture => crate::tiger::picture(pm, x, y, s),
        Icon::Notes => crate::tiger::notes(pm, x, y, s),
        Icon::Search => crate::tiger::search(pm, x, y, s),
        Icon::Chars => crate::tiger::chars(pm, fonts, x, y, s),
        Icon::Camera => crate::tiger_real::capture(pm, x, y, s),
        Icon::Monitor => crate::tiger_real::activity(pm, x, y, s),
        Icon::Chess => crate::tiger_real::chess(pm, x, y, s),
        Icon::Music => crate::tiger_real::music(pm, x, y, s),
        Icon::Contacts => crate::tiger_real::contacts(pm, fonts, x, y, s),
        Icon::Calendar => {
            let (m, d) = calendar_date();
            crate::tiger::calendar(pm, fonts, x, y, s, m, d)
        }
        Icon::Video => crate::tiger::video(pm, x, y, s),
        Icon::Logs => crate::tiger::logs(pm, x, y, s),
        Icon::Info => crate::tiger::info(pm, fonts, x, y, s),
        Icon::Help => crate::tiger::help(pm, fonts, x, y, s),
        Icon::Dictionary => crate::tiger::dictionary(pm, fonts, x, y, s),
        Icon::Keychain => crate::tiger_prefs::keychain(pm, x, y, s),
        Icon::FontBook => crate::tiger_real::font_book(pm, fonts, x, y, s),
        Icon::Clip => crate::tiger_prefs::clip(pm, x, y, s),
        Icon::Mail => crate::tiger_real::mail(pm, fonts, x, y, s),
        Icon::Display => crate::tiger::display_pref(pm, x, y, s),
        Icon::Mouse => crate::tiger_prefs::mouse(pm, x, y, s),
        Icon::Trackpad => crate::tiger_prefs::trackpad(pm, x, y, s),
        Icon::SpecialFolder(FolderKind::Smart) => {
            crate::tiger::folder(pm, x, y, s, rgba(150, 100, 210, 255));
            folder_emblem(pm, FolderKind::Smart, x + s * 0.5, y + s * 0.585, s * 0.34);
        }
        Icon::SpecialFolder(k) => {
            folder(pm, x, y, s);
            folder_emblem(pm, k, x + s * 0.5, y + s * 0.585, s * 0.34);
        }
        Icon::Pref(k) => pref_icon(pm, fonts, k, x, y, s),
        Icon::AudioFile => crate::tiger::typed_document(pm, fonts, x, y, s, 1),
        Icon::VideoFile => crate::tiger::typed_document(pm, fonts, x, y, s, 2),
        Icon::ArchiveFile => crate::tiger::typed_document(pm, fonts, x, y, s, 3),
        Icon::PdfFile => crate::tiger::typed_document(pm, fonts, x, y, s, 4),
        Icon::CodeFile => crate::tiger::typed_document(pm, fonts, x, y, s, 5),
    }
}

/// Desenho em relevo na frente da pasta: azul escuro com um brilho embaixo.
fn folder_emblem(pm: &mut Canvas, k: FolderKind, cx: f32, cy: f32, s: f32) {
    // Pequenas (listas e barra lateral): desenho maior, sem o brilho e bem escuro,
    // senão o relevo some na pasta de 16 a 24 pixels.
    if s < 9.0 {
        emblem(pm, k, cx, cy, s * 1.2, rgba(22, 62, 140, 255));
        return;
    }
    let dark = rgba(38, 88, 162, 215);
    let light = rgba(235, 245, 255, 200);
    for (dy, col) in [(s * 0.04, light), (0.0, dark)] {
        emblem(pm, k, cx, cy + dy, s, col);
    }
}

fn emblem(pm: &mut Canvas, k: FolderKind, cx: f32, cy: f32, s: f32, col: Color) {
    let w = (s * 0.12).max(1.0);
    let ink = solid(col);
    let h = s / 2.0;
    let mut pb = PathBuilder::new();
    match k {
        FolderKind::Desktop => {
            pm.stroke(rrect(cx - h, cy - h * 0.75, s, h * 1.3, s * 0.06), &ink, w);
            pm.fill_rect(cx - s * 0.08, cy + h * 0.55, s * 0.16, s * 0.14, &ink);
            pm.fill_rect(cx - s * 0.25, cy + h * 0.82, s * 0.5, w, &ink);
        }
        FolderKind::Documents | FolderKind::Templates => {
            pm.stroke(rrect(cx - h * 0.7, cy - h, s * 0.7, s, s * 0.04), &ink, w);
            for i in 0..3 {
                let y = cy - h * 0.45 + i as f32 * s * 0.22;
                pm.fill_rect(cx - h * 0.45, y, s * 0.45, w * 0.8, &ink);
            }
        }
        FolderKind::Downloads => {
            pb.move_to(cx, cy - h);
            pb.line_to(cx, cy + h * 0.35);
            pb.move_to(cx - h * 0.55, cy - h * 0.15);
            pb.line_to(cx, cy + h * 0.4);
            pb.line_to(cx + h * 0.55, cy - h * 0.15);
            pb.move_to(cx - h, cy + h * 0.5);
            pb.line_to(cx - h, cy + h);
            pb.line_to(cx + h, cy + h);
            pb.line_to(cx + h, cy + h * 0.5);
            pm.stroke_round(pb.finish(), &ink, w);
        }
        FolderKind::Pictures => {
            pm.stroke(rrect(cx - h, cy - h * 0.75, s, h * 1.5, s * 0.06), &ink, w);
            pb.move_to(cx - h * 0.8, cy + h * 0.6);
            pb.line_to(cx - h * 0.2, cy - h * 0.1);
            pb.line_to(cx + h * 0.2, cy + h * 0.3);
            pb.line_to(cx + h * 0.45, cy + h * 0.05);
            pb.line_to(cx + h * 0.8, cy + h * 0.6);
            pb.close();
            pm.fill(pb.finish(), &ink);
            pm.fill(circle(cx + h * 0.45, cy - h * 0.35, s * 0.08), &ink);
        }
        FolderKind::Music => {
            pm.fill(oval(cx - h * 0.75, cy + h * 0.35, s * 0.36, s * 0.26), &ink);
            pm.fill_rect(cx - h * 0.05, cy - h, w, h * 1.55, &ink);
            pb.move_to(cx - h * 0.05 + w, cy - h);
            pb.quad_to(cx + h * 0.4, cy - h * 0.7, cx + h * 0.6, cy - h * 0.2);
            pm.stroke_round(pb.finish(), &ink, w);
        }
        FolderKind::Videos => {
            pm.stroke(rrect(cx - h, cy - h * 0.7, s, h * 1.4, s * 0.04), &ink, w);
            for i in 0..4 {
                let x = cx - h * 0.8 + i as f32 * s * 0.24;
                pm.fill_rect(x, cy - h * 0.55, s * 0.1, s * 0.08, &ink);
                pm.fill_rect(x, cy + h * 0.39, s * 0.1, s * 0.08, &ink);
            }
        }
        FolderKind::Applications => {
            // Um "A" de régua e lápis, sem letra.
            pb.move_to(cx - h * 0.8, cy + h);
            pb.line_to(cx, cy - h);
            pb.line_to(cx + h * 0.8, cy + h);
            pb.move_to(cx - h * 0.45, cy + h * 0.2);
            pb.line_to(cx + h * 0.45, cy + h * 0.2);
            pm.stroke_round(pb.finish(), &ink, w * 1.2);
        }
        FolderKind::Home => {
            pb.move_to(cx - h, cy);
            pb.line_to(cx, cy - h);
            pb.line_to(cx + h, cy);
            pb.move_to(cx - h * 0.7, cy - h * 0.2);
            pb.line_to(cx - h * 0.7, cy + h);
            pb.line_to(cx + h * 0.7, cy + h);
            pb.line_to(cx + h * 0.7, cy - h * 0.2);
            pm.stroke_round(pb.finish(), &ink, w);
            pm.fill_rect(cx - s * 0.08, cy + h * 0.3, s * 0.16, h * 0.7, &ink);
        }
        FolderKind::Smart => {
            // Engrenagem: dentes em volta de um aro.
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let (c, sn) = (a.cos(), a.sin());
                pm.fill(circle(cx + c * h * 0.78, cy + sn * h * 0.78, s * 0.11), &ink);
            }
            pm.fill(circle(cx, cy, h * 0.72), &ink);
            pm.fill(circle(cx, cy, h * 0.3), &solid(rgba(150, 100, 210, 255)));
        }
        FolderKind::Public => {
            pm.fill(circle(cx, cy - h * 0.45, s * 0.17), &ink);
            pm.fill(rrect4(cx - h * 0.65, cy + h * 0.05, s * 0.65, h * 0.95, [s * 0.3, s * 0.3, 0.0, 0.0]), &ink);
        }
    }
}

/// Marca de atalho: setinha curva num quadradinho branco, no canto de baixo à esquerda.
pub fn alias_badge(pm: &mut Canvas, x: f32, y: f32, s: f32) {
    // A white badge with a black arrow also in the dark theme (the dark remap made it a
    // dark grey square, hard to see on the icon).
    crate::draw::true_colors(pm, |pm| alias_badge_colors(pm, x, y, s));
}

fn alias_badge_colors(pm: &mut Canvas, x: f32, y: f32, s: f32) {
    let b = s * 0.32;
    let (bx, by) = (x + s * 0.08, y + s - b - s * 0.06);
    pm.fill(rrect(bx, by, b, b, b * 0.18), &solid(Color::WHITE));
    pm.stroke(rrect(bx, by, b, b, b * 0.18), &solid(rgba(60, 60, 66, 255)), (s / 64.0).max(0.8));
    let mut pb = PathBuilder::new();
    pb.move_to(bx + b * 0.25, by + b * 0.8);
    pb.quad_to(bx + b * 0.25, by + b * 0.35, bx + b * 0.68, by + b * 0.35);
    pm.stroke_round(pb.finish(), &solid(rgba(20, 20, 24, 255)), (b * 0.12).max(1.0));
    let mut t = PathBuilder::new();
    t.move_to(bx + b * 0.6, by + b * 0.16);
    t.line_to(bx + b * 0.85, by + b * 0.35);
    t.line_to(bx + b * 0.6, by + b * 0.54);
    t.close();
    pm.fill(t.finish(), &solid(rgba(20, 20, 24, 255)));
}

fn folder(pm: &mut Canvas, x: f32, y: f32, s: f32) {
    crate::tiger::folder(pm, x, y, s, rgba(88, 150, 226, 255));
}



fn window(pm: &mut Canvas, fonts: &Fonts, x: f32, y: f32, s: f32, letter: Option<char>) {
    let (wx, wy, ww, wh) = (x + s * 0.1, y + s * 0.16, s * 0.8, s * 0.66);
    pm.fill(rrect(wx, wy, ww, wh, s * 0.06), &solid(rgba(250, 250, 250, 255)));
    pm.pinstripes(wx, wy + s * 0.14, ww, wh - s * 0.14, rgba(232, 232, 232, 255), rgba(246, 246, 246, 255));
    pm.fill(rrect4(wx, wy, ww, s * 0.14, [s * 0.06, s * 0.06, 0.0, 0.0]), &vgrad(wy, wy + s * 0.14, &[(0.0, rgba(240, 240, 240, 255)), (1.0, rgba(195, 195, 200, 255))]));
    pm.stroke(rrect(wx, wy, ww, wh, s * 0.06), &solid(rgba(110, 110, 120, 255)), 1.0);
    for (i, c) in [rgba(230, 70, 60, 255), rgba(240, 180, 40, 255), rgba(80, 190, 70, 255)].into_iter().enumerate() {
        pm.fill(circle(wx + s * 0.08 + i as f32 * s * 0.08, wy + s * 0.07, s * 0.03), &solid(c));
    }
    if let Some(l) = letter {
        let t = l.to_uppercase().to_string();
        let px = s * 0.34;
        let tw = fonts.measure(&t, px, true);
        fonts.draw(pm, &t, wx + (ww - tw) / 2.0, wy + wh * 0.78, px, true, rgba(60, 70, 90, 255));
    }
}

/// Marca do menu principal: uma gota de gel azul.
///
/// A logo do Glove OS: a luva de gel azul mordida (imagem de 256 px, reduzida pela
/// metade quantas vezes for preciso, para ficar nítida também na barra de menu).
pub fn logo(pm: &mut Canvas, x: f32, y: f32, s: f32, _accent: tiny_skia::Color) {
    let px = s * pm.scale;
    let mips = logo_mips();
    let Some(img) = mips.iter().rev().find(|m| m.width() as f32 >= px).or(mips.first()) else { return };
    let k = px / img.width() as f32;
    let t = tiny_skia::Transform::from_row(k, 0.0, 0.0, k, (x * pm.scale).round(), (y * pm.scale).round());
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    pm.draw_pixmap_t(img.as_ref(), &paint, t);
}

/// A logo chapada numa cor só, opaca: preta no Moderno Claro e branca no Moderno
/// Escuro, como as marcas monocromáticas das barras de hoje. Um desenho vetorial próprio
/// (não a silhueta da luva de gel, que virava um borrão): a palma, os quatro dedos com
/// os vãos, o polegar, o punho destacado e a mordida do lado, levemente inclinada como
/// a luva de gel. Em coordenadas de 0 a 100, girada 12° em volta do centro.
pub fn logo_solid(pm: &mut Canvas, x: f32, y: f32, s: f32, color: tiny_skia::Color) {
    let px = (s * pm.scale).round().max(1.0) as u32;
    let Some(mut m) = tiny_skia::Pixmap::new(px, px) else { return };
    let k = px as f32 / 100.0;
    let t = tiny_skia::Transform::from_rotate_at(12.0, 50.0, 50.0).post_scale(k, k);
    let mut tinta = tiny_skia::Paint::default();
    tinta.set_color(color);
    tinta.anti_alias = true;
    let mut apaga = tiny_skia::Paint::default();
    apaga.blend_mode = tiny_skia::BlendMode::Clear;
    apaga.anti_alias = true;
    let rr = |x: f32, y: f32, w: f32, h: f32, r: f32| crate::draw::rrect(x, y, w, h, r);
    let encher = |m: &mut tiny_skia::Pixmap, p: Option<tiny_skia::Path>, paint: &tiny_skia::Paint| {
        if let Some(p) = p {
            m.fill_path(&p, paint, tiny_skia::FillRule::Winding, t, None);
        }
    };
    // Traço grosso de pontas redondas (dedos e polegar).
    let capsula = |m: &mut tiny_skia::Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, paint: &tiny_skia::Paint| {
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        if let Some(p) = pb.finish() {
            let st = tiny_skia::Stroke { width: w, line_cap: tiny_skia::LineCap::Round, ..Default::default() };
            m.stroke_path(&p, paint, &st, t, None);
        }
    };
    // A palma (redonda em cima, quase reta embaixo, onde encontra o punho).
    encher(&mut m, rr(23.0, 38.0, 54.0, 22.0, 14.0), &tinta);
    encher(&mut m, rr(23.0, 50.0, 54.0, 31.0, 6.0), &tinta);
    // Os dedos: (centro, topo, largura), do indicador ao mínimo.
    let dedos = [(30.5, 18.0, 12.5), (43.5, 10.0, 13.0), (56.5, 12.0, 13.0), (69.0, 22.0, 12.0)];
    for (cx, topo, w) in dedos {
        capsula(&mut m, cx, topo + w / 2.0, cx, 50.0, w, &tinta);
    }
    // O polegar, para cima e para fora.
    capsula(&mut m, 30.0, 66.0, 13.0, 47.0, 13.5, &tinta);
    // O punho, da largura da palma.
    encher(&mut m, rr(21.0, 83.0, 58.0, 11.0, 4.0), &tinta);
    // Os vãos entre os dedos (até onde a palma começa).
    for par in dedos.windows(2) {
        let xm = (par[0].0 + par[1].0) / 2.0;
        capsula(&mut m, xm, -5.0, xm, 40.0, 2.0, &apaga);
    }
    // O vão entre a mão e o punho, e a mordida.
    encher(&mut m, tiny_skia::Rect::from_xywh(15.0, 81.0, 70.0, 2.0).map(tiny_skia::PathBuilder::from_rect), &apaga);
    encher(&mut m, tiny_skia::PathBuilder::from_circle(80.0, 54.0, 10.0), &apaga);
    let paint = tiny_skia::PixmapPaint::default();
    pm.draw_pixmap_t(m.as_ref(), &paint, tiny_skia::Transform::from_translate((x * pm.scale).round(), (y * pm.scale).round()));
}

/// A logo no tema: gel nos clássicos, chapada (preta ou branca) nos modernos.
pub fn logo_for(pm: &mut Canvas, theme: &crate::theme::Theme, x: f32, y: f32, s: f32) {
    if theme.modern {
        let c = if theme.dark { tiny_skia::Color::WHITE } else { tiny_skia::Color::BLACK };
        logo_solid(pm, x, y, s, c);
    } else {
        logo(pm, x, y, s, theme.accent);
    }
}

/// A imagem da logo e as reduções dela (256, 128, 64… até 8 px).
fn logo_mips() -> &'static [tiny_skia::Pixmap] {
    static MIPS: std::sync::OnceLock<Vec<tiny_skia::Pixmap>> = std::sync::OnceLock::new();
    MIPS.get_or_init(|| {
        let Ok(first) = tiny_skia::Pixmap::decode_png(include_bytes!("../art/glove-os-256.png")) else { return Vec::new() };
        let mut v = vec![first];
        while let Some(half) = v.last().filter(|m| m.width() > 8).and_then(halve) {
            v.push(half);
        }
        v
    })
}

/// Metade do tamanho, cada pixel a média de quatro (os pixels já são pré-multiplicados).
fn halve(src: &tiny_skia::Pixmap) -> Option<tiny_skia::Pixmap> {
    let (w, h) = (src.width() / 2, src.height() / 2);
    let mut out = tiny_skia::Pixmap::new(w, h)?;
    let (sw, d) = (src.width() as usize, src.data());
    let o = out.data_mut();
    for y in 0..h as usize {
        for x in 0..w as usize {
            for c in 0..4 {
                let at = |xx: usize, yy: usize| d[(yy * sw + xx) * 4 + c] as u32;
                let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                o[(y * w as usize + x) * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    Some(out)
}


// ---------------------------------------------------------------------------
// Ícones de alerta (arte própria: placa vermelha de oito lados e triângulo amarelo)
// ---------------------------------------------------------------------------

/// Ponto de exclamação vetorial centrado em `cx`, ocupando de `top` até `top + h`.
fn exclamation(pm: &mut Canvas, cx: f32, top: f32, h: f32, color: Color) {
    let w = h * 0.2;
    let bar = h * 0.66;
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(cx - w / 2.0, top + w / 2.0);
    pb.quad_to(cx, top - w * 0.15, cx + w / 2.0, top + w / 2.0);
    pb.line_to(cx + w * 0.28, top + bar);
    pb.line_to(cx - w * 0.28, top + bar);
    pb.close();
    pm.fill(pb.finish(), &solid(color));
    pm.fill(circle(cx, top + h - w * 0.55, w * 0.55), &solid(color));
}

/// Alerta grave: placa vermelha de oito lados em gel, com "!" branco.
pub fn alert_stop(pm: &mut Canvas, x: f32, y: f32, s: f32) {
    let (cx, cy) = (x + s / 2.0, y + s / 2.0);
    let oct = |r: f32| {
        let mut pb = tiny_skia::PathBuilder::new();
        for i in 0..8 {
            let a = (i as f32 + 0.5) / 8.0 * std::f32::consts::TAU;
            let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
            if i == 0 { pb.move_to(px, py) } else { pb.line_to(px, py) }
        }
        pb.close();
        pb.finish()
    };
    let r = s * 0.46;
    pm.fill(oval(x + s * 0.18, y + s * 0.88, s * 0.64, s * 0.1), &radial(cx, y + s * 0.93, s * 0.32, &[(0.0, rgba(0, 0, 0, 70)), (1.0, rgba(0, 0, 0, 0))]));
    pm.fill(oct(r), &solid(rgba(255, 255, 255, 255)));
    pm.fill(oct(r - s * 0.035), &solid(rgba(150, 10, 10, 255)));
    pm.fill(oct(r - s * 0.05), &radial(cx, cy + r * 0.5, r * 1.3, &[(0.0, rgba(255, 70, 60, 255)), (0.6, rgba(220, 20, 20, 255)), (1.0, rgba(170, 0, 0, 255))]));
    // Brilho do gel na metade de cima.
    pm.fill(oval(cx - r * 0.7, cy - r * 0.92, r * 1.4, r * 0.8), &vgrad(cy - r, cy - r * 0.15, &[(0.0, rgba(255, 255, 255, 170)), (1.0, rgba(255, 255, 255, 10))]));
    exclamation(pm, cx, cy - r * 0.62, r * 1.22, rgba(255, 255, 255, 255));
}

/// Cuidado: triângulo amarelo de cantos arredondados em gel, com "!" escuro.
pub fn alert_caution(pm: &mut Canvas, x: f32, y: f32, s: f32) {
    let tri = |inset: f32| {
        let (l, r, t, b) = (x + s * 0.04 + inset, x + s * 0.96 - inset, y + s * 0.08 + inset * 1.4, y + s * 0.9 - inset * 0.6);
        let mx = x + s / 2.0;
        let k = s * 0.07;
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(mx - k * 0.6, t + k);
        pb.quad_to(mx, t - k * 0.2, mx + k * 0.6, t + k);
        pb.line_to(r - k * 0.2, b - k);
        pb.quad_to(r + k * 0.3, b, r - k, b);
        pb.line_to(l + k, b);
        pb.quad_to(l - k * 0.3, b, l + k * 0.2, b - k);
        pb.close();
        pb.finish()
    };
    pm.fill(oval(x + s * 0.12, y + s * 0.86, s * 0.76, s * 0.1), &radial(x + s / 2.0, y + s * 0.91, s * 0.38, &[(0.0, rgba(0, 0, 0, 60)), (1.0, rgba(0, 0, 0, 0))]));
    pm.fill(tri(0.0), &solid(rgba(150, 105, 0, 255)));
    pm.fill(tri(s * 0.025), &vgrad(y + s * 0.1, y + s * 0.9, &[(0.0, rgba(255, 236, 120, 255)), (0.55, rgba(252, 204, 30, 255)), (1.0, rgba(236, 160, 10, 255))]));
    pm.fill(tri(s * 0.09), &vgrad(y + s * 0.15, y + s * 0.6, &[(0.0, rgba(255, 255, 255, 120)), (1.0, rgba(255, 255, 255, 0))]));
    exclamation(pm, x + s / 2.0, y + s * 0.3, s * 0.48, rgba(30, 25, 10, 255));
}

// ---------------------------------------------------------------------------
// Glifos pequenos (controles segmentados e botões de barra de ferramentas)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// Visualizar como ícones: grade de 2×2.
    ViewIcons,
    /// Visualizar como lista: linhas.
    ViewList,
    /// Visualizar em colunas: três colunas.
    ViewColumns,
    Back,
    Forward,
    /// Menu de ação: engrenagem com setinha para baixo.
    Action,
    Plus,
    Minus,
    /// Parar (×): interromper o carregamento.
    Stop,
    /// Casinha: ir ao início.
    Home,
    /// Linhas de comprimentos diferentes, encostadas à esquerda/no meio/à direita.
    AlignLeft,
    AlignCenter,
    AlignRight,
    /// Linhas todas da mesma largura (a última mais curta).
    AlignJustify,
    /// Seta curva girando para a esquerda / direita.
    RotateLeft,
    RotateRight,
    /// Gaveta lateral (miniaturas).
    Sidebar,
    /// Lápis inclinado (desenhar por cima).
    Pencil,
    /// Formas de desenho: traço livre (rabisco), linha, linha tracejada, seta,
    /// retângulo e elipse.
    ShapeFree,
    ShapeLine,
    ShapeDashed,
    ShapeArrow,
    ShapeRect,
    ShapeEllipse,
}

/// Desenha o glifo centrado em (cx, cy), num quadrado de `s` pontos.
pub fn glyph(pm: &mut Canvas, g: Glyph, cx: f32, cy: f32, s: f32, color: Color) {
    // A light ink is already the dark mode's (the toolbar arrows in Modern Dark): the dark
    // remap would turn it into a dark grey, as it does with light backgrounds.
    let light = color.red() >= 0.78 && color.green() >= 0.78 && color.blue() >= 0.78;
    let remap = if light { std::mem::replace(&mut pm.dark_remap, false) } else { pm.dark_remap };
    glyph_ink(pm, g, cx, cy, s, color);
    pm.dark_remap = remap;
}

fn glyph_ink(pm: &mut Canvas, g: Glyph, cx: f32, cy: f32, s: f32, color: Color) {
    let ink = solid(color);
    let h = s / 2.0;
    match g {
        Glyph::ViewIcons => {
            let q = s * 0.36;
            let gap = s * 0.14;
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let x = cx - q - gap / 2.0 + dx * (q + gap);
                let y = cy - q - gap / 2.0 + dy * (q + gap);
                pm.stroke(rrect(x + 0.5, y + 0.5, q - 1.0, q - 1.0, 0.5), &ink, 1.0);
            }
        }
        Glyph::RotateLeft | Glyph::RotateRight => {
            let left = g == Glyph::RotateLeft;
            let r = s * 0.36;
            let mut pb = PathBuilder::new();
            let (a0, a1) = (-2.6f32, 1.2f32);
            for i in 0..=14 {
                let a = a0 + (a1 - a0) * i as f32 / 14.0;
                let (x, y) = (cx + if left { -1.0 } else { 1.0 } * r * a.cos(), cy + r * a.sin());
                if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
            }
            pm.stroke(pb.finish(), &ink, 1.4);
            // Ponta da seta no começo do arco.
            let (tx, ty) = (cx + if left { -1.0 } else { 1.0 } * r * a0.cos(), cy + r * a0.sin());
            let d = if left { 1.0 } else { -1.0 };
            let mut pb = PathBuilder::new();
            pb.move_to(tx - d * s * 0.2, ty - s * 0.02);
            pb.line_to(tx + d * s * 0.06, ty - s * 0.2);
            pb.line_to(tx + d * s * 0.08, ty + s * 0.1);
            pb.close();
            pm.fill(pb.finish(), &ink);
        }
        Glyph::Pencil => {
            // Corpo inclinado, ponta embaixo à esquerda.
            let (ax, ay) = (cx - h * 0.78, cy + h * 0.78);
            let (bx, by) = (cx + h * 0.62, cy - h * 0.62);
            let t = s * 0.16;
            let mut pb = PathBuilder::new();
            pb.move_to(ax + t * 1.9, ay - t * 0.5);
            pb.line_to(bx + t * 0.7, by + t * 0.7);
            pb.line_to(bx - t * 0.7, by - t * 0.7);
            pb.line_to(ax + t * 0.5, ay - t * 1.9);
            pb.close();
            pm.stroke(pb.finish(), &ink, 1.0);
            let mut tip = PathBuilder::new();
            tip.move_to(ax, ay);
            tip.line_to(ax + t * 1.9, ay - t * 0.5);
            tip.line_to(ax + t * 0.5, ay - t * 1.9);
            tip.close();
            pm.fill(tip.finish(), &ink);
        }
        Glyph::ShapeFree => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - h * 0.85, cy + h * 0.35);
            pb.cubic_to(cx - h * 0.5, cy - h * 0.9, cx - h * 0.05, cy - h * 0.1, cx + h * 0.05, cy + h * 0.2);
            pb.cubic_to(cx + h * 0.2, cy + h * 0.7, cx + h * 0.6, cy - h * 0.2, cx + h * 0.85, cy - h * 0.55);
            pm.stroke_round(pb.finish(), &ink, 1.5);
        }
        Glyph::ShapeLine | Glyph::ShapeDashed | Glyph::ShapeArrow => {
            let (ax, ay, bx, by) = (cx - h * 0.8, cy + h * 0.8, cx + h * 0.8, cy - h * 0.8);
            let mut pb = PathBuilder::new();
            if g == Glyph::ShapeDashed {
                for i in 0..4 {
                    let (t0, t1) = (i as f32 / 3.6, (i as f32 + 0.55) / 3.6);
                    pb.move_to(ax + (bx - ax) * t0, ay + (by - ay) * t0);
                    pb.line_to(ax + (bx - ax) * t1.min(1.0), ay + (by - ay) * t1.min(1.0));
                }
            } else {
                pb.move_to(ax, ay);
                pb.line_to(bx, by);
            }
            if g == Glyph::ShapeArrow {
                pb.move_to(bx - h * 0.62, by);
                pb.line_to(bx, by);
                pb.line_to(bx, by + h * 0.62);
            }
            pm.stroke_round(pb.finish(), &ink, 1.5);
        }
        Glyph::ShapeRect => {
            pm.stroke(rrect(cx - h * 0.85 + 0.5, cy - h * 0.62 + 0.5, s * 0.85 - 1.0, s * 0.62 - 1.0, 0.5), &ink, 1.5);
        }
        Glyph::ShapeEllipse => {
            pm.stroke(oval(cx - h * 0.88, cy - h * 0.66, s * 0.88, s * 0.66), &ink, 1.5);
        }
        Glyph::Sidebar => {
            // A window lying down (as wide as the glyph, 3/4 of it tall), the side column
            // with three thumbnails.
            let (top, th) = ((cy - h * 0.75).round(), (s * 0.75).round());
            let left = (cx - h).round();
            pm.stroke(rrect(left + 0.5, top + 0.5, s.round() - 1.0, th - 1.0, 1.0), &ink, 1.0);
            pm.fill_rect((left + s * 0.32).round(), top, 1.0, th, &ink);
            let cell = th / 3.0;
            for i in 0..3 {
                let y = (top + cell * i as f32 + cell * 0.3).round();
                pm.fill_rect((left + s * 0.09).round(), y, (s * 0.16).round().max(1.0), (cell * 0.4).round().max(1.0), &ink);
            }
        }
        Glyph::AlignJustify => {
            for i in 0..4 {
                let y = (cy - h * 0.75 + i as f32 * h * 0.5).round() + 0.5;
                let lw = if i == 3 { (s * 0.55).round() } else { s.round() };
                pm.fill_rect((cx - h).round(), y - 0.5, lw, 1.0, &ink);
            }
        }
        Glyph::AlignLeft | Glyph::AlignCenter | Glyph::AlignRight => {
            let lens = [1.0, 0.6, 0.85, 0.5];
            for (i, l) in lens.iter().enumerate() {
                let y = (cy - h * 0.75 + i as f32 * h * 0.5).round() + 0.5;
                let lw = (s * l).round();
                let x = match g {
                    Glyph::AlignLeft => cx - h,
                    Glyph::AlignCenter => cx - lw / 2.0,
                    _ => cx + h - lw,
                };
                pm.fill_rect(x.round(), y - 0.5, lw, 1.0, &ink);
            }
        }
        Glyph::ViewList => {
            for i in 0..4 {
                let y = (cy - h * 0.75 + i as f32 * h * 0.5).round() + 0.5;
                pm.fill_rect(cx - h, y - 0.5, s, 1.0, &ink);
            }
        }
        Glyph::ViewColumns => {
            pm.stroke(rrect(cx - h + 0.5, cy - h * 0.75 + 0.5, s - 1.0, s * 0.75 - 1.0, 0.0), &ink, 1.0);
            for k in [1.0, 2.0] {
                let x = (cx - h + s * k / 3.0).round() + 0.5;
                pm.fill_rect(x - 0.5, cy - h * 0.75, 1.0, s * 0.75, &ink);
            }
        }
        Glyph::Back | Glyph::Forward => {
            let d = if g == Glyph::Back { -1.0 } else { 1.0 };
            let mut pb = PathBuilder::new();
            pb.move_to(cx + d * h * 0.55, cy);
            pb.line_to(cx - d * h * 0.45, cy - h * 0.6);
            pb.line_to(cx - d * h * 0.45, cy + h * 0.6);
            pb.close();
            pm.fill(pb.finish(), &ink);
        }
        Glyph::Action => {
            // Engrenagem à esquerda e setinha à direita.
            let (gx, r) = (cx - s * 0.18, s * 0.36);
            let mut pb = PathBuilder::new();
            let teeth = 8;
            for i in 0..teeth * 2 {
                let a = i as f32 / (teeth * 2) as f32 * std::f32::consts::TAU;
                let a2 = (i as f32 + 1.0) / (teeth * 2) as f32 * std::f32::consts::TAU;
                let rr = if i % 2 == 0 { r } else { r * 0.72 };
                let (p1, p2) = ((gx + rr * a.cos(), cy + rr * a.sin()), (gx + rr * a2.cos(), cy + rr * a2.sin()));
                if i == 0 { pb.move_to(p1.0, p1.1) } else { pb.line_to(p1.0, p1.1) }
                pb.line_to(p2.0, p2.1);
            }
            pb.close();
            pb.push_circle(gx, cy, r * 0.32);
            if let Some(p) = pb.finish() {
                pm.fill_rule(Some(p), &ink, tiny_skia::FillRule::EvenOdd);
            }
            let ax = cx + s * 0.38;
            let mut pb = PathBuilder::new();
            pb.move_to(ax - s * 0.13, cy - s * 0.04);
            pb.line_to(ax + s * 0.13, cy - s * 0.04);
            pb.line_to(ax, cy + s * 0.12);
            pb.close();
            pm.fill(pb.finish(), &ink);
        }
        Glyph::Plus | Glyph::Minus => {
            let t = (s * 0.14).max(1.5);
            pm.fill_rect(cx - h * 0.7, cy - t / 2.0, s * 0.7, t, &ink);
            if g == Glyph::Plus {
                pm.fill_rect(cx - t / 2.0, cy - h * 0.7, t, s * 0.7, &ink);
            }
        }
        Glyph::Stop => {
            let d = s * 0.3;
            let mut pb = PathBuilder::new();
            pb.move_to(cx - d, cy - d);
            pb.line_to(cx + d, cy + d);
            pb.move_to(cx + d, cy - d);
            pb.line_to(cx - d, cy + d);
            pm.stroke_round(pb.finish(), &ink, (s * 0.13).max(1.4));
        }
        Glyph::Home => {
            // Telhado e a casa, só no contorno, com a porta.
            let w = s * 0.34;
            let mut pb = PathBuilder::new();
            pb.move_to(cx - w * 1.25, cy - s * 0.02);
            pb.line_to(cx, cy - s * 0.4);
            pb.line_to(cx + w * 1.25, cy - s * 0.02);
            pb.move_to(cx - w, cy - s * 0.12);
            pb.line_to(cx - w, cy + s * 0.38);
            pb.line_to(cx + w, cy + s * 0.38);
            pb.line_to(cx + w, cy - s * 0.12);
            pm.stroke_round(pb.finish(), &ink, (s * 0.11).max(1.3));
            pm.fill_rect(cx - s * 0.08, cy + s * 0.12, s * 0.16, s * 0.26, &ink);
        }
    }
}

/// Lupa (campo de busca).
pub fn magnifier(pm: &mut Canvas, cx: f32, cy: f32, s: f32, color: Color) {
    let r = s * 0.3;
    let (ox, oy) = (cx - s * 0.1, cy - s * 0.1);
    pm.stroke(circle(ox, oy, r), &solid(color), (s * 0.13).max(1.3));
    let mut pb = PathBuilder::new();
    pb.move_to(ox + r * 0.75, oy + r * 0.75);
    pb.line_to(cx + s * 0.42, cy + s * 0.42);
    pm.stroke_round(pb.finish(), &solid(color), (s * 0.18).max(1.8));
}

// ---------------------------------------------------------------------------
// Painéis das Preferências
// ---------------------------------------------------------------------------

fn pref_icon(pm: &mut Canvas, fonts: &Fonts, k: PrefKind, x: f32, y: f32, s: f32) {
    use crate::tiger_prefs as p;
    match k {
        PrefKind::ShowAll => p::show_all(pm, x, y, s),
        PrefKind::Appearance => p::appearance(pm, x, y, s),
        PrefKind::Dock => p::dock(pm, x, y, s),
        PrefKind::Keyboard => p::keyboard(pm, x, y, s, false),
        PrefKind::Shortcuts => p::keyboard(pm, x, y, s, true),
        PrefKind::Desktop => p::desktop(pm, x, y, s),
        PrefKind::Sound => p::sound(pm, x, y, s),
        PrefKind::Energy => p::energy(pm, x, y, s),
        PrefKind::Network => p::network(pm, x, y, s),
        PrefKind::DateTime => p::date_time(pm, fonts, x, y, s),
        PrefKind::LoginItems => p::login_items(pm, x, y, s),
        PrefKind::Access => p::access(pm, x, y, s),
        PrefKind::Accounts => p::accounts(pm, x, y, s),
        PrefKind::International => p::international(pm, fonts, x, y, s),
        PrefKind::Removable => p::cds(pm, x, y, s),
        PrefKind::Wireless => p::wireless(pm, x, y, s),
        PrefKind::Sharing => p::sharing(pm, x, y, s),
        PrefKind::DefaultApps => p::default_apps(pm, x, y, s),
        PrefKind::Printer => p::printer(pm, x, y, s),
        PrefKind::Update => p::update(pm, x, y, s),
        PrefKind::StartupDisk => p::startup_disk(pm, x, y, s),
        PrefKind::Speech => p::speech(pm, x, y, s),
        PrefKind::Security => p::security(pm, x, y, s),
        PrefKind::Expose => p::expose(pm, x, y, s),
        PrefKind::LoginScreen => p::login_screen(pm, x, y, s),
    }
}

/// Ícone de um arquivo pela extensão (o mesmo critério do Arquivos); pastas = `Folder`.
pub fn file_icon(path: &std::path::Path, is_dir: bool) -> Icon {
    if is_dir {
        return Icon::Folder;
    }
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" | "log" | "conf" | "ini" | "csv" | "rtf" => Icon::Document,
        "rs" | "toml" | "json" | "c" | "h" | "cpp" | "hpp" | "py" | "sh" | "xml" | "html" | "css" | "js" | "ts" | "yaml" | "yml" | "go" | "java" | "rb" | "lua" => Icon::CodeFile,
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "tif" | "tiff" => Icon::Picture,
        "mp3" | "ogg" | "oga" | "flac" | "wav" | "m4a" | "opus" | "aac" => Icon::AudioFile,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "ogv" => Icon::VideoFile,
        "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "7z" | "rar" | "zst" | "deb" | "rpm" => Icon::ArchiveFile,
        "pdf" => Icon::PdfFile,
        _ => Icon::File,
    }
}

/// Ícone de um disco montado: servidor (gvfs), CD/DVD, pendrive ou disco externo.
pub fn mount_icon(dev: &str, path: &std::path::Path) -> Icon {
    if dev.starts_with("gvfs:") || path.to_string_lossy().contains("/gvfs/") {
        return Icon::Server;
    }
    let name = dev.trim_start_matches("/dev/");
    if name.starts_with("sr") || name.starts_with("cdrom") {
        return Icon::Optical;
    }
    // "sdb1" -> "sdb"; o kernel diz se o aparelho é removível.
    let base: String = name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    let base = base.strip_suffix('p').filter(|b| b.starts_with("nvme") || b.starts_with("mmcblk")).map(str::to_string).unwrap_or(base);
    match std::fs::read_to_string(format!("/sys/block/{base}/removable")) {
        Ok(v) if v.trim() == "1" => Icon::Removable,
        _ if name.starts_with("mmcblk") => Icon::Removable,
        _ => Icon::Disk,
    }
}

/// An icon of an app of Glove (the "apps" of the theme), not a place or a file.
fn is_app_icon(icon: Icon) -> bool {
    let icon = match icon {
        Icon::Clock(..) => Icon::Clock(10, 9),
        i => i,
    };
    icon != Icon::Window && theme_entries().iter().any(|(i, ctx, _)| *ctx == "apps" && *i == icon)
}

/// Ícones do tema "Glove" (freedesktop): (ícone, contexto, nomes). O primeiro
/// nome é o arquivo; os outros viram atalhos para ele (nomes comuns dos apps
/// e dos temas GNOME, para os apps de fora também usarem os desenhos).
pub fn theme_entries() -> Vec<(Icon, &'static str, &'static [&'static str])> {
    use FolderKind as F;
    use PrefKind as P;
    vec![
        // Apps
        (Icon::Files, "apps", &["system-file-manager", "org.gnome.Nautilus", "nautilus", "glove-files"]),
        (Icon::Code, "apps", &["glove-code", "gcode"]),
        (Icon::Terminal, "apps", &["utilities-terminal", "org.gnome.Terminal", "org.gnome.Ptyxis", "org.gnome.Console", "glove-term"]),
        // The Browser (the Firefox, by the glove-browser) is the compass; the Jangada, being
        // developed apart, has only its own name.
        (Icon::Globe, "apps", &["web-browser", "internet-web-browser", "glove-browser"]),
        (Icon::Jangada, "apps", &["jangada"]),
        (Icon::TextEditor, "apps", &["accessories-text-editor", "org.gnome.TextEditor", "gedit", "glove-edit"]),
        (Icon::Calculator, "apps", &["accessories-calculator", "org.gnome.Calculator", "glove-calc"]),
        (Icon::Settings, "apps", &["preferences-system", "preferences-desktop", "org.gnome.Settings", "gnome-control-center", "glove-prefs"]),
        (Icon::Clock(10, 9), "apps", &["preferences-system-time", "org.gnome.clocks", "glove-clock"]),
        (Icon::Mail, "apps", &["mail-client", "internet-mail", "org.gnome.Evolution", "thunderbird", "glove-mail"]),
        (Icon::Notes, "apps", &["accessories-notes", "org.gnome.Notes", "glove-notes"]),
        (Icon::Contacts, "apps", &["x-office-address-book", "org.gnome.Contacts", "glove-contacts"]),
        (Icon::Calendar, "apps", &["x-office-calendar", "org.gnome.Calendar", "glove-calendar"]),
        (Icon::Search, "apps", &["system-search", "glove-find"]),
        (Icon::Chars, "apps", &["accessories-character-map", "org.gnome.Characters", "glove-chars"]),
        (Icon::Camera, "apps", &["applets-screenshooter", "org.gnome.Screenshot", "glove-shot"]),
        (Icon::Monitor, "apps", &["utilities-system-monitor", "org.gnome.SystemMonitor", "gnome-system-monitor", "glove-monitor"]),
        (Icon::Chess, "apps", &["gnome-chess", "org.gnome.Chess", "glove-chess"]),
        (Icon::Music, "apps", &["multimedia-audio-player", "org.gnome.Music", "rhythmbox", "glove-music"]),
        (Icon::Video, "apps", &["multimedia-video-player", "org.gnome.Totem", "totem", "glove-video"]),
        (Icon::Logs, "apps", &["logviewer", "org.gnome.Logs", "glove-console"]),
        (Icon::Info, "apps", &["dialog-information", "glove-info"]),
        (Icon::Help, "apps", &["help-browser", "help-contents", "org.gnome.Yelp", "glove-help"]),
        (Icon::Dictionary, "apps", &["accessories-dictionary", "org.gnome.Dictionary", "glove-dictionary"]),
        (Icon::FontBook, "apps", &["preferences-desktop-font", "org.gnome.font-viewer", "glove-fonts"]),
        (Icon::Keychain, "apps", &["dialog-password", "seahorse", "org.gnome.seahorse.Application", "glove-keychain"]),
        (Icon::NetUtility, "apps", &["network-workgroup", "glove-netutil"]),
        (Icon::Viewer, "apps", &["image-viewer", "org.gnome.eog", "org.gnome.Loupe", "eog", "glove-view"]),
        (Icon::DiskUtility, "apps", &["gnome-disks", "org.gnome.DiskUtility", "glove-disks"]),
        (Icon::Archiver, "apps", &["file-roller", "org.gnome.FileRoller", "glove-archive"]),
        (Icon::Backup, "apps", &["deja-dup", "org.gnome.DejaDup", "glove-backup"]),
        (Icon::AppCenter, "apps", &["system-software-install", "org.gnome.Software", "gnome-software", "glove-appcenter"]),
        (Icon::Photos, "apps", &["shotwell", "org.gnome.Shotwell", "gnome-photos", "org.gnome.Photos", "glove-photos"]),
        (Icon::Recorder, "apps", &["audio-input-microphone", "org.gnome.SoundRecorder", "glove-voicerec"]),
        (Icon::Messages, "apps", &["internet-chat", "org.gnome.Polari", "hexchat", "glove-messages"]),
        (Icon::Window, "apps", &["application-default-icon", "application-x-executable"]),
        // Lugares
        (Icon::Folder, "places", &["folder", "inode-directory", "folder-remote"]),
        (Icon::SpecialFolder(F::Desktop), "places", &["user-desktop", "folder-desktop"]),
        (Icon::SpecialFolder(F::Documents), "places", &["folder-documents"]),
        (Icon::SpecialFolder(F::Downloads), "places", &["folder-download", "folder-downloads"]),
        (Icon::SpecialFolder(F::Pictures), "places", &["folder-pictures", "folder-images"]),
        (Icon::SpecialFolder(F::Music), "places", &["folder-music"]),
        (Icon::SpecialFolder(F::Videos), "places", &["folder-videos"]),
        (Icon::SpecialFolder(F::Applications), "places", &["folder-applications"]),
        (Icon::SpecialFolder(F::Home), "places", &["user-home", "folder-home"]),
        (Icon::SpecialFolder(F::Public), "places", &["folder-publicshare"]),
        (Icon::SpecialFolder(F::Templates), "places", &["folder-templates"]),
        (Icon::SpecialFolder(F::Smart), "places", &["folder-saved-search"]),
        (Icon::Trash, "places", &["user-trash"]),
        (Icon::TrashFull(crate::tiger::TRASH_FULL_AT), "status", &["user-trash-full"]),
        (Icon::Server, "places", &["network-server"]),
        // Aparelhos
        (Icon::Disk, "devices", &["drive-harddisk", "drive-harddisk-system", "drive-harddisk-usb"]),
        (Icon::Removable, "devices", &["drive-removable-media-usb", "drive-removable-media", "media-flash"]),
        (Icon::Optical, "devices", &["media-optical", "drive-optical", "media-optical-cd", "media-optical-dvd"]),
        (Icon::Display, "devices", &["video-display", "preferences-desktop-display"]),
        (Icon::Mouse, "devices", &["input-mouse", "preferences-desktop-peripherals"]),
        (Icon::Trackpad, "devices", &["input-touchpad"]),
        (Icon::Pref(P::Keyboard), "devices", &["input-keyboard", "preferences-desktop-keyboard"]),
        (Icon::Pref(P::Printer), "devices", &["printer", "printer-network", "preferences-desktop-printer"]),
        (Icon::Pref(P::Speech), "devices", &["audio-input-microphone"]),
        (Icon::Pref(P::Sound), "devices", &["audio-speakers", "preferences-desktop-sound", "multimedia-volume-control"]),
        (Icon::Pref(P::Wireless), "devices", &["bluetooth", "preferences-system-bluetooth", "audio-headphones"]),
        // Tipos de arquivo
        (Icon::Document, "mimetypes", &["text-x-generic", "text-plain", "x-office-document"]),
        (Icon::File, "mimetypes", &["application-octet-stream", "unknown", "empty"]),
        (Icon::Picture, "mimetypes", &["image-x-generic"]),
        (Icon::AudioFile, "mimetypes", &["audio-x-generic"]),
        (Icon::VideoFile, "mimetypes", &["video-x-generic"]),
        (Icon::ArchiveFile, "mimetypes", &["package-x-generic", "application-zip", "application-x-compressed-tar", "application-x-tar"]),
        (Icon::PdfFile, "mimetypes", &["application-pdf"]),
        (Icon::CodeFile, "mimetypes", &["text-x-script", "text-x-csrc", "text-x-python", "text-x-rust", "application-x-shellscript"]),
        // Preferências
        (Icon::Pref(P::ShowAll), "categories", &["preferences-other"]),
        (Icon::Pref(P::Appearance), "categories", &["preferences-desktop-theme", "preferences-desktop-appearance"]),
        (Icon::Pref(P::Dock), "categories", &["preferences-desktop-dock"]),
        (Icon::Pref(P::Shortcuts), "categories", &["preferences-desktop-keyboard-shortcuts"]),
        (Icon::Pref(P::Desktop), "categories", &["preferences-desktop-wallpaper", "preferences-desktop-screensaver"]),
        (Icon::Pref(P::Energy), "categories", &["preferences-system-power", "gnome-power-manager"]),
        (Icon::Pref(P::Network), "categories", &["preferences-system-network", "network-wired"]),
        (Icon::Pref(P::DateTime), "categories", &["preferences-system-date-time"]),
        (Icon::Pref(P::LoginItems), "categories", &["preferences-desktop-startup", "session-properties"]),
        (Icon::Pref(P::Access), "categories", &["preferences-desktop-accessibility", "accessibility"]),
        (Icon::Pref(P::Accounts), "categories", &["system-users", "preferences-system-users"]),
        (Icon::Pref(P::International), "categories", &["preferences-desktop-locale", "preferences-desktop-language"]),
        (Icon::Pref(P::Removable), "categories", &["preferences-desktop-removable-media"]),
        (Icon::Pref(P::Sharing), "categories", &["preferences-system-sharing"]),
        (Icon::Pref(P::DefaultApps), "categories", &["preferences-desktop-default-applications"]),
        (Icon::Pref(P::Update), "categories", &["system-software-update", "software-update-available"]),
        (Icon::Pref(P::StartupDisk), "categories", &["preferences-system-startup-disk"]),
        (Icon::Pref(P::Security), "categories", &["preferences-system-privacy", "system-lock-screen", "security-high"]),
        (Icon::Pref(P::Expose), "categories", &["preferences-system-windows"]),
        // Estados e ações
        (Icon::Eject, "actions", &["media-eject"]),
        (Icon::Clip, "status", &["mail-attachment"]),
    ]
}

#[cfg(test)]
mod mide_probe {
    use super::*;

    /// `GLOVE_TEST_PNG=dir cargo test -p glove-paint -- --ignored mide_lado_a_lado`
    #[test]
    #[ignore]
    fn mide_lado_a_lado() {
        let Some(fonts) = Fonts::load_system() else { return };
        let mut c = Canvas::new(12.0 * 136.0, 150.0, 1.0).unwrap();
        c.fill_rect(0.0, 0.0, 12.0 * 136.0, 150.0, &solid(rgba(200, 200, 210, 255)));
        for (i, n) in ["mide-files", "mide-terminal", "mide-web-browser", "view-app-grid", "mide-calculator"].iter().enumerate() {
            if let Some(img) = crate::sysicons::image_full("mide", n, 128) {
                c.draw_pixmap_t(img.as_ref().as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::from_translate(10.0 + i as f32 * 136.0, 10.0));
            }
        }
        for (i, ic) in [Icon::Files, Icon::AppsGrid, Icon::Jangada, Icon::Search, Icon::Clock(10, 9), Icon::Calendar, Icon::Chess].iter().enumerate() {
            mide_tile(&mut c, &fonts, *ic, 10.0 + (5 + i) as f32 * 136.0, 10.0, 128.0);
        }
        if let Ok(dir) = std::env::var("GLOVE_TEST_PNG") {
            c.pm.save_png(std::path::Path::new(&dir).join("mide.png")).unwrap();
        }
    }
}

#[cfg(test)]
mod glyph_bounds {
    /// The sidebar glyph stays inside its square (it was 1.5 times as tall, over the button).
    #[test]
    fn the_sidebar_glyph_fits_its_square() {
        let mut c = super::Canvas::new(40.0, 40.0, 1.0).unwrap();
        super::glyph(&mut c, super::Glyph::Sidebar, 20.0, 20.0, 16.0, tiny_skia::Color::BLACK);
        let w = c.pm.width() as usize;
        for (k, px) in c.pm.pixels().iter().enumerate() {
            if px.alpha() > 0 {
                let (x, y) = ((k % w) as f32, (k / w) as f32);
                assert!((11.0..=29.0).contains(&x) && (13.0..=27.0).contains(&y), "ink at {x},{y}");
            }
        }
    }
}
