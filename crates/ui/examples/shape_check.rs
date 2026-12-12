//! The pieces full of shapes (rounded rectangles, circles, gradients) drawn by the GPU
//! (`GCmd::Shape`) against the same list played on the CPU: the worst difference of a
//! channel and how many pixels differ by more than 24. Run with a GPU emulated on the CPU
//! to test without the real one: `LIBGL_ALWAYS_SOFTWARE=1 GLOVE_GPU_PAINT_SOFTWARE=1`.
use glove_ui::paint::chrome::{self, set_chrome_gpu, MenuItem};
use glove_ui::paint::draw::Canvas;
use glove_ui::paint::gpu::GCmd;
use glove_ui::paint::{widgets, Fonts};

fn main() {
    let f = Fonts::load_system().expect("fonts");
    for variant in ["light", "modern", "modern-dark", "graphite"] {
        let theme = glove_ui::paint::Theme::new(glove_ui::paint::theme::Variant::from_config(variant));
        for scale in [1.0f32, 1.25, 2.0] {
            let items = vec![MenuItem::item("Abrir"), MenuItem::item("Duplicar"), MenuItem::item("Mover para o Lixo")];
            let pieces: Vec<(&str, Box<dyn Fn() -> Option<Canvas>>)> = vec![
                ("menu", Box::new(|| chrome::menu(&f, &theme, &items, Some(1), scale))),
                ("force_quit", Box::new(|| chrome::force_quit_panel(&f, &theme, &[], None, None, None, false, scale))),
                ("calculator", Box::new(|| widgets::calculator(&f, "1234", Some("7"), true, scale))),
                ("calendar", Box::new(|| widgets::calendar(&f, (2026, 12, 11), (2026, 12), scale))),
                ("clock_face", Box::new(|| widgets::clock_face(&f, "Sao Paulo", scale))),
                ("osd", Box::new(|| chrome::osd(chrome::OsdKind::Volume, 0.6, false, 1.0, scale))),
                ("dock_label", Box::new(|| chrome::dock_label(&f, "Arquivos", scale))),
                ("wall_waves", Box::new(|| glove_ui::paint::wallpaper::render_part_gpu(&theme, "waves", 400.0, 250.0, scale))),
                ("wall_aurora", Box::new(|| glove_ui::paint::wallpaper::render_part_gpu(&theme, "aurora", 400.0, 250.0, scale))),
                ("saver_waves", Box::new(|| {
                    let mut c = chrome::gpu_canvas(400.0, 250.0, scale)?;
                    glove_ui::paint::saver::draw(&mut c, &f, "waves", 400.0, 250.0, 7.5, ("10:42", "sexta"));
                    Some(c)
                })),
            ];
            let only = std::env::var("GLOVE_SHAPE_ONLY").ok();
            for (name, make) in &pieces {
                if only.as_deref().is_some_and(|o| o != format!("{variant}/{scale}/{name}")) {
                    continue;
                }
                set_chrome_gpu(true);
                let Some(mut c) = make() else { continue };
                set_chrome_gpu(false);
                let cmds = c.take_gpu();
                let shapes = cmds.iter().filter(|c| matches!(c, GCmd::Shape(_))).count();
                let (w, h) = (c.px_width() as i32, c.px_height() as i32);
                match glove_ui::gpu::bench_diff(w, h, &cmds) {
                    Some((worst, many)) => println!("{variant:12} ×{scale:<4} {name:12} shapes {shapes:3}  worst {worst:3}  pixels >24: {many}"),
                    None => println!("{variant:12} ×{scale:<4} {name:12}: no GPU"),
                }
            }
        }
    }
}
