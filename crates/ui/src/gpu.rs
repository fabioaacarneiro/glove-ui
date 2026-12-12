//! The tiles of the scrolling layers painted by the GPU of the app (PLANO, Fase 27.5).
//!
//! A tile painted in GPU mode is a list of commands (`glove_paint::gpu::GCmd`): solid
//! rectangles and letters (from an atlas of letter bitmaps) are drawn by OpenGL ES 2, and
//! the rest (painted on the CPU) goes as small pictures. Each tile surface gets an EGL
//! window. EGL, GLES and wayland-egl are loaded when the app starts (no build dependency):
//! without them, or with `GLOVE_NO_GPU_PAINT=1`, the tiles stay painted on the CPU.

use glove_paint::gl::Painter;
use glove_paint::gpu::GCmd;
use libloading::Library;
use std::ffi::{c_char, c_void};

type EglDisplay = *mut c_void;
type EglConfig = *mut c_void;
type EglContext = *mut c_void;
type EglSurface = *mut c_void;

const EGL_NONE: i32 = 0x3038;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_ALPHA_SIZE: i32 = 0x3021;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_WINDOW_BIT: i32 = 0x0004;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
const EGL_OPENGL_ES_API: u32 = 0x30A0;
const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const EGL_PLATFORM_WAYLAND_KHR: u32 = 0x31D8;

const EGL_BUFFER_AGE_EXT: i32 = 0x313D;

macro_rules! api {
    ($name:ident { $($f:ident : fn($($a:ty),*) $(-> $r:ty)?;)* }) => {
        #[allow(non_snake_case)]
        struct $name { $($f: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl $name {
            /// # Safety
            /// The library has to be the one with these functions.
            unsafe fn load(lib: &Library, extra: impl Fn(&str) -> *const c_void) -> Option<Self> {
                Some(Self { $($f: {
                    let name = concat!(stringify!($f), "\0");
                    let p = unsafe { lib.get::<*const c_void>(name.as_bytes()).map(|s| *s).unwrap_or(std::ptr::null()) };
                    let p = if p.is_null() { extra(stringify!($f)) } else { p };
                    if p.is_null() { return None; }
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(p) }
                },)* })
            }
        }
    };
}

api!(Egl {
    eglGetProcAddress: fn(*const c_char) -> *const c_void;
    eglGetDisplay: fn(*mut c_void) -> EglDisplay;
    eglInitialize: fn(EglDisplay, *mut i32, *mut i32) -> u32;
    eglBindAPI: fn(u32) -> u32;
    eglChooseConfig: fn(EglDisplay, *const i32, *mut EglConfig, i32, *mut i32) -> u32;
    eglCreateContext: fn(EglDisplay, EglConfig, EglContext, *const i32) -> EglContext;
    eglCreateWindowSurface: fn(EglDisplay, EglConfig, *mut c_void, *const isize) -> EglSurface;
    eglDestroySurface: fn(EglDisplay, EglSurface) -> u32;
    eglMakeCurrent: fn(EglDisplay, EglSurface, EglSurface, EglContext) -> u32;
    eglSwapBuffers: fn(EglDisplay, EglSurface) -> u32;
    eglSwapInterval: fn(EglDisplay, i32) -> u32;
    eglCreatePbufferSurface: fn(EglDisplay, EglConfig, *const i32) -> EglSurface;
    eglQuerySurface: fn(EglDisplay, EglSurface, i32, *mut i32) -> u32;
});

api!(WlEgl {
    wl_egl_window_create: fn(*mut c_void, i32, i32) -> *mut c_void;
    wl_egl_window_destroy: fn(*mut c_void);
    wl_egl_window_resize: fn(*mut c_void, i32, i32, i32, i32);
});

/// The EGL window of one tile surface.
pub struct EglTile {
    win: *mut c_void,
    surf: EglSurface,
    size: (i32, i32),
}

pub struct Gpu {
    _libs: (Library, Library),
    egl: Egl,
    wl: WlEgl,
    dpy: EglDisplay,
    cfg: EglConfig,
    ctx: EglContext,
    painter: Painter,
    /// Could not paint (no program, or the GPU is emulated): every window paints on the CPU.
    broken: bool,
    /// `eglSwapBuffersWithDamage` (only the areas that changed go to the compositor).
    swap_damage: Option<unsafe extern "C" fn(EglDisplay, EglSurface, *const i32, i32) -> u32>,
}

thread_local! {
    static GPU: std::cell::RefCell<Option<Option<Gpu>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with the GPU of this app (opened the first time; `None` when there is none).
pub(crate) fn with<R>(display: *mut c_void, f: impl FnOnce(Option<&mut Gpu>) -> R) -> R {
    GPU.with(|g| {
        let mut g = g.borrow_mut();
        if g.is_none() {
            // Preferências ▸ Aparência ▸ "Desenhar sem a placa de vídeo": vale para os apps abertos
            // depois de ligada (decidido uma vez, ao abrir a placa).
            let off = std::env::var_os("GLOVE_NO_GPU_PAINT").is_some() || glove_config::Config::load().appearance.cpu_drawing;
            let opened = if off || display.is_null() { None } else { unsafe { Gpu::open(display) } };
            if opened.is_none() {
                eprintln!("glove-ui: tiles painted on the CPU (no EGL/GLES)");
            }
            *g = Some(opened);
        }
        f(g.as_mut().unwrap().as_mut().filter(|g| !g.broken))
    })
}

/// Lets go of the EGL window of a tile (even when the GPU stopped being used).
pub(crate) fn drop_tile(t: EglTile) {
    GPU.with(|g| {
        if let Some(Some(g)) = g.borrow_mut().as_mut() {
            g.drop_tile(t);
        }
    })
}

/// Is there a GPU to paint with (without opening it)?
pub(crate) fn available(display: *mut c_void) -> bool {
    with(display, |g| g.is_some())
}

impl Gpu {
    unsafe fn open(display: *mut c_void) -> Option<Self> {
        unsafe { Self::open_on(EGL_PLATFORM_WAYLAND_KHR, display, EGL_WINDOW_BIT) }
    }

    unsafe fn open_on(platform: u32, display: *mut c_void, surface_bit: i32) -> Option<Self> {
        unsafe {
            let le = Library::new("libEGL.so.1").ok()?;
            let lw = Library::new("libwayland-egl.so.1").ok()?;
            let egl = Egl::load(&le, |_| std::ptr::null())?;
            let gpa = egl.eglGetProcAddress;
            let mut painter = Painter::load(|n| {
                let c = std::ffi::CString::new(n).unwrap();
                gpa(c.as_ptr())
            })?;
            painter.reject_software = true;
            let wl = WlEgl::load(&lw, |_| std::ptr::null())?;
            // The Wayland platform by name when EGL knows it (EGL 1.5), else the default.
            let dpy = {
                type GetPlatform = unsafe extern "C" fn(u32, *mut c_void, *const isize) -> EglDisplay;
                let p = gpa(c"eglGetPlatformDisplay".as_ptr());
                let p = if p.is_null() { gpa(c"eglGetPlatformDisplayEXT".as_ptr()) } else { p };
                if p.is_null() {
                    (egl.eglGetDisplay)(display)
                } else {
                    let f: GetPlatform = std::mem::transmute(p);
                    f(platform, display, std::ptr::null())
                }
            };
            if dpy.is_null() || (egl.eglInitialize)(dpy, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                return None;
            }
            if (egl.eglBindAPI)(EGL_OPENGL_ES_API) == 0 {
                return None;
            }
            let attrs = [EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8, EGL_SURFACE_TYPE, surface_bit, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_NONE];
            let mut cfg: EglConfig = std::ptr::null_mut();
            let mut n = 0;
            if (egl.eglChooseConfig)(dpy, attrs.as_ptr(), &mut cfg, 1, &mut n) == 0 || n < 1 {
                return None;
            }
            let swap_damage = [c"eglSwapBuffersWithDamageKHR", c"eglSwapBuffersWithDamageEXT"].iter().map(|n| gpa(n.as_ptr())).find(|p| !p.is_null()).map(|p| std::mem::transmute::<*const c_void, unsafe extern "C" fn(EglDisplay, EglSurface, *const i32, i32) -> u32>(p));
            let ver = std::env::var("GLOVE_GLES_VERSION").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
            let cattrs = [EGL_CONTEXT_CLIENT_VERSION, ver, EGL_NONE];
            let ctx = (egl.eglCreateContext)(dpy, cfg, std::ptr::null_mut(), cattrs.as_ptr());
            if ctx.is_null() {
                return None;
            }
            Some(Self { _libs: (le, lw), egl, wl, dpy, cfg, ctx, painter, broken: false, swap_damage })
        }
    }

    /// The EGL window of a tile surface (`surface`: the `wl_surface` pointer).
    pub(crate) fn new_tile(&mut self, surface: *mut c_void, w: i32, h: i32) -> Option<EglTile> {
        unsafe {
            let win = (self.wl.wl_egl_window_create)(surface, w.max(1), h.max(1));
            if win.is_null() {
                return None;
            }
            let surf = (self.egl.eglCreateWindowSurface)(self.dpy, self.cfg, win, std::ptr::null());
            if surf.is_null() {
                (self.wl.wl_egl_window_destroy)(win);
                return None;
            }
            // Never wait for the compositor: the window commits the tiles with it.
            if (self.egl.eglMakeCurrent)(self.dpy, surf, surf, self.ctx) != 0 {
                (self.egl.eglSwapInterval)(self.dpy, 0);
            }
            Some(EglTile { win, surf, size: (w, h) })
        }
    }

    pub(crate) fn drop_tile(&mut self, t: EglTile) {
        unsafe {
            (self.egl.eglMakeCurrent)(self.dpy, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            (self.egl.eglDestroySurface)(self.dpy, t.surf);
            (self.wl.wl_egl_window_destroy)(t.win);
        }
    }

    /// Paints a tile (`w`×`h` pixels) from its list and sends it (the surface commits;
    /// with synchronized subsurfaces it shows when the window commits). `false`: failed.
    pub(crate) fn paint(&mut self, t: &mut EglTile, w: i32, h: i32, cmds: &[GCmd]) -> bool {
        unsafe {
            if t.size != (w, h) {
                (self.wl.wl_egl_window_resize)(t.win, w, h, 0, 0);
                t.size = (w, h);
            }
            self.paint_on(t.surf, w, h, cmds, true, None)
        }
    }

    /// The window: how many frames old the buffer it paints next is (0 = unknown, paint all).
    /// The EGL window follows the size first.
    pub(crate) fn window_age(&mut self, t: &mut EglTile, w: i32, h: i32) -> Option<i32> {
        unsafe {
            if t.size != (w, h) {
                (self.wl.wl_egl_window_resize)(t.win, w, h, 0, 0);
                t.size = (w, h);
            }
            if (self.egl.eglMakeCurrent)(self.dpy, t.surf, t.surf, self.ctx) == 0 {
                return None;
            }
            let mut age = 0;
            if (self.egl.eglQuerySurface)(self.dpy, t.surf, EGL_BUFFER_AGE_EXT, &mut age) == 0 {
                age = 0;
            }
            Some(age)
        }
    }

    /// Paints the areas of the window that changed (`damage`, pixels; the list covers them
    /// all) over what the buffer had, and sends them.
    pub(crate) fn paint_window(&mut self, t: &mut EglTile, w: i32, h: i32, cmds: &[GCmd], damage: &[[i32; 4]]) -> bool {
        unsafe { self.paint_on(t.surf, w, h, cmds, false, Some(damage)) }
    }

    unsafe fn paint_on(&mut self, surf: EglSurface, w: i32, h: i32, cmds: &[GCmd], clear: bool, damage: Option<&[[i32; 4]]>) -> bool {
        unsafe {
            if (self.egl.eglMakeCurrent)(self.dpy, surf, surf, self.ctx) == 0 {
                return false;
            }
            if !self.painter.draw(w, h, cmds, clear, false) {
                self.broken = true;
                return false;
            }
            match (damage, self.swap_damage) {
                (Some(d), Some(swap)) if !d.is_empty() => {
                    // EGL counts the rows from the bottom.
                    let rects: Vec<i32> = d.iter().flat_map(|r| [r[0], h - r[3], r[2] - r[0], r[3] - r[1]]).collect();
                    swap(self.dpy, surf, rects.as_ptr(), d.len() as i32) != 0
                }
                _ => (self.egl.eglSwapBuffers)(self.dpy, surf) != 0,
            }
        }
    }
}

/// Measures painting a list on the real GPU, off screen (no window, nothing shown): the
/// time the CPU spends sending it and the time until the GPU finished. For the audit
/// (`examples/gpu_bench.rs`).
#[doc(hidden)]
pub fn bench(w: i32, h: i32, cmds: &[GCmd], rounds: u32) -> Option<(std::time::Duration, std::time::Duration, i32)> {
    const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
    const EGL_PBUFFER_BIT: i32 = 0x0001;
    const EGL_WIDTH: i32 = 0x3057;
    const EGL_HEIGHT: i32 = 0x3056;
    unsafe {
        let mut g = Gpu::open_on(EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), EGL_PBUFFER_BIT)?;
        let attrs = [EGL_WIDTH, w, EGL_HEIGHT, h, EGL_NONE];
        let surf = (g.egl.eglCreatePbufferSurface)(g.dpy, g.cfg, attrs.as_ptr());
        if surf.is_null() {
            return None;
        }
        g.paint_on(surf, w, h, cmds, true, None);
        g.painter.finish();
        let (mut send, mut total) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        for _ in 0..rounds {
            let t = std::time::Instant::now();
            g.paint_on(surf, w, h, cmds, true, None);
            send += t.elapsed();
            g.painter.finish();
            total += t.elapsed();
        }
        // What the GPU drew against the same list played on the CPU (the rows of GL go
        // bottom up).
        let px = g.painter.read(w, h);
        let mut cpu = glove_paint::Pixmap::new(w as u32, h as u32)?;
        glove_paint::gpu::replay(cmds, &mut cpu);
        let stride = (w * 4) as usize;
        let mut worst = 0;
        for y in 0..h as usize {
            let a = &px[(h as usize - 1 - y) * stride..][..stride];
            let b = &cpu.data()[y * stride..][..stride];
            worst = a.iter().zip(b).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0).max(worst);
        }
        Some((send / rounds, total / rounds, worst))
    }
}

/// `cmds` drawn once by the GPU (off screen) against the same list played on the CPU: the
/// worst difference of a channel and how many pixels differ by more than 24. With
/// `GLOVE_SHAPE_DUMP=dir`, both pictures are saved there (`gpu.png`, `cpu.png`, the last).
#[doc(hidden)]
pub fn bench_diff(w: i32, h: i32, cmds: &[GCmd]) -> Option<(i32, usize)> {
    unsafe {
        let mut g = Gpu::open_on(0x31DD, std::ptr::null_mut(), 0x0001)?;
        let attrs = [0x3057, w, 0x3056, h, EGL_NONE];
        let surf = (g.egl.eglCreatePbufferSurface)(g.dpy, g.cfg, attrs.as_ptr());
        if surf.is_null() {
            return None;
        }
        g.paint_on(surf, w, h, cmds, true, None);
        g.painter.finish();
        let px = g.painter.read(w, h);
        let mut cpu = glove_paint::Pixmap::new(w as u32, h as u32)?;
        glove_paint::gpu::replay(cmds, &mut cpu);
        let stride = (w * 4) as usize;
        let mut gpu = glove_paint::Pixmap::new(w as u32, h as u32)?;
        for y in 0..h as usize {
            gpu.data_mut()[y * stride..][..stride].copy_from_slice(&px[(h as usize - 1 - y) * stride..][..stride]);
        }
        let (mut worst, mut many) = (0, 0);
        for (a, b) in gpu.data().chunks(4).zip(cpu.data().chunks(4)) {
            let d = a.iter().zip(b).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
            worst = worst.max(d);
            many += (d > 24) as usize;
        }
        if let Some(dir) = std::env::var_os("GLOVE_SHAPE_DUMP") {
            let dir = std::path::PathBuf::from(dir);
            let _ = gpu.save_png(dir.join("gpu.png"));
            let _ = cpu.save_png(dir.join("cpu.png"));
        }
        Some((worst, many))
    }
}

/// The name of the GPU (off screen), for the audit.
#[doc(hidden)]
pub fn renderer() -> String {
    unsafe {
        let Some(g) = Gpu::open_on(0x31DD, std::ptr::null_mut(), 0x0001) else { return String::new() };
        let attrs = [0x3057, 16, 0x3056, 16, EGL_NONE];
        let surf = (g.egl.eglCreatePbufferSurface)(g.dpy, g.cfg, attrs.as_ptr());
        if surf.is_null() || (g.egl.eglMakeCurrent)(g.dpy, surf, surf, g.ctx) == 0 {
            return String::new();
        }
        g.painter.renderer_name()
    }
}
