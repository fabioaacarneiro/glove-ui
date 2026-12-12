//! Drawing a list of commands (`crate::gpu::GCmd`) with OpenGL ES 2 into the framebuffer that
//! is bound (PLANO, Fase 27): solid rectangles and letters (from an atlas of letter bitmaps)
//! and pictures (the parts painted on the CPU), in order, in one draw call when it can. The
//! apps use it on their EGL surfaces (glove-ui) and the compositor on its textures. GLES is
//! loaded when it is first needed (no build dependency).

use crate::gpu::{GCmd, GlyphKey};
use libloading::Library;
use std::collections::HashMap;
use std::ffi::{c_char, c_void};

const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_BLEND: u32 = 0x0BE2;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_ZERO: u32 = 0;
const GL_SRC_ALPHA: u32 = 0x0302;
const GL_ONE: u32 = 1;
const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
const GL_TRIANGLES: u32 = 4;
const GL_FLOAT: u32 = 0x1406;
const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_ELEMENT_ARRAY_BUFFER: u32 = 0x8893;
const GL_STATIC_DRAW: u32 = 0x88E4;
const GL_UNSIGNED_SHORT: u32 = 0x1403;
const GL_MAX_TEXTURE_SIZE: u32 = 0x0D33;
const GL_STREAM_DRAW: u32 = 0x88E0;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_NEAREST: i32 = 0x2600;
const GL_LINEAR: i32 = 0x2601;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;
const GL_ALPHA: u32 = 0x1906;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_UNPACK_ALIGNMENT: u32 = 0x0CF5;
const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;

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

api!(Gles {
    glViewport: fn(i32, i32, i32, i32);
    glClearColor: fn(f32, f32, f32, f32);
    glClear: fn(u32);
    glEnable: fn(u32);
    glBlendFunc: fn(u32, u32);
    glDisable: fn(u32);
    glScissor: fn(i32, i32, i32, i32);
    glCreateShader: fn(u32) -> u32;
    glShaderSource: fn(u32, i32, *const *const c_char, *const i32);
    glCompileShader: fn(u32);
    glGetShaderiv: fn(u32, u32, *mut i32);
    glCreateProgram: fn() -> u32;
    glAttachShader: fn(u32, u32);
    glBindAttribLocation: fn(u32, u32, *const c_char);
    glLinkProgram: fn(u32);
    glGetProgramiv: fn(u32, u32, *mut i32);
    glDeleteProgram: fn(u32);
    glDeleteShader: fn(u32);
    glUseProgram: fn(u32);
    glGetUniformLocation: fn(u32, *const c_char) -> i32;
    glUniform1i: fn(i32, i32);
    glUniform1f: fn(i32, f32);
    glUniform2f: fn(i32, f32, f32);
    glUniform4f: fn(i32, f32, f32, f32, f32);
    glUniform1fv: fn(i32, i32, *const f32);
    glUniform4fv: fn(i32, i32, *const f32);
    glGenTextures: fn(i32, *mut u32);
    glBindTexture: fn(u32, u32);
    glTexParameteri: fn(u32, u32, i32);
    glTexImage2D: fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    glTexSubImage2D: fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    glPixelStorei: fn(u32, i32);
    glActiveTexture: fn(u32);
    glGenBuffers: fn(i32, *mut u32);
    glBindBuffer: fn(u32, u32);
    glBufferData: fn(u32, isize, *const c_void, u32);
    glEnableVertexAttribArray: fn(u32);
    glVertexAttribPointer: fn(u32, i32, u32, u8, i32, *const c_void);
    glDrawElements: fn(u32, i32, u32, *const c_void);
    glGetIntegerv: fn(u32, *mut i32);
    glFinish: fn();
    glGetString: fn(u32) -> *const c_char;
    glReadPixels: fn(i32, i32, i32, i32, u32, u32, *mut c_void);
    glDisableVertexAttribArray: fn(u32);
    glDeleteTextures: fn(i32, *const u32);
    glGetError: fn() -> u32;
});

// One program for everything: letters and rectangles take the coverage of the atlas (one
// byte per pixel) times their color; pictures (mode 1) take their own pixels. The
// coordinates of the textures go in pixels and are divided here.
const VS: &str = "attribute vec2 a_pos; attribute vec2 a_uv; attribute vec4 a_color; attribute float a_mode;
uniform vec2 u_size; uniform vec2 u_atlas; uniform vec2 u_isize; uniform float u_flip;
varying highp vec2 v_uv; varying vec4 v_color; varying float v_mode;
void main() { v_mode = a_mode; v_color = a_color;
  v_uv = a_mode > 0.5 ? a_uv / u_isize : a_uv / u_atlas;
  gl_Position = vec4(a_pos.x / u_size.x * 2.0 - 1.0, (1.0 - a_pos.y / u_size.y * 2.0) * u_flip, 0.0, 1.0); }\0";
const FS: &str = "#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_uv; varying vec4 v_color; varying float v_mode;
uniform sampler2D u_tex; uniform sampler2D u_img;
void main() { gl_FragColor = v_mode > 0.5 ? texture2D(u_img, v_uv) : v_color * texture2D(u_tex, v_uv).a; }\0";

// Shapes (rounded rectangles and ovals, `GCmd::Shape`): each pixel takes the distance to
// the edge (smooth over one pixel) and its color, solid or from a linear or radial gradient
// (stops mixed unpremultiplied, as tiny-skia does). The positions go in pixels.
const SHAPE_VS: &str = "attribute vec2 a_pos; attribute vec2 a_uv;
uniform vec2 u_size; uniform float u_flip;
varying highp vec2 v_p; varying highp vec2 v_e;
void main() { v_p = a_pos; v_e = a_uv;
  gl_Position = vec4(a_pos.x / u_size.x * 2.0 - 1.0, (1.0 - a_pos.y / u_size.y * 2.0) * u_flip, 0.0, 1.0); }\0";
const SHAPE_FS: &str = "#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_p; varying highp vec2 v_e;
uniform float u_mesh;
uniform vec4 u_rect; uniform vec4 u_rad; uniform float u_oval; uniform float u_stroke;
uniform float u_kind; uniform vec4 u_color; uniform vec4 u_geom; uniform float u_n;
uniform float u_pos[8]; uniform vec4 u_col[8];
float sd_rrect(vec2 q, vec2 b, vec4 r) {
  float rr = q.x < 0.0 ? (q.y < 0.0 ? r.x : r.w) : (q.y < 0.0 ? r.y : r.z);
  vec2 d = abs(q) - b + rr;
  return min(max(d.x, d.y), 0.0) + length(max(d, 0.0)) - rr;
}
float sd_oval(vec2 q, vec2 ab) {
  float k0 = length(q / ab);
  float k1 = length(q / (ab * ab));
  return k0 * (k0 - 1.0) / max(k1, 1e-6);
}
vec4 grad(float t) {
  if (t <= u_pos[0]) return u_col[0];
  vec4 r = u_col[0];
  for (int i = 0; i < 7; i++) {
    if (float(i + 1) >= u_n) break;
    float p0 = u_pos[i];
    float p1 = u_pos[i + 1];
    if (t <= p1) {
      float k = p1 > p0 ? (t - p0) / (p1 - p0) : 1.0;
      return mix(u_col[i], u_col[i + 1], k);
    }
    r = u_col[i + 1];
  }
  return r;
}
void main() {
  vec2 c = (u_rect.xy + u_rect.zw) * 0.5;
  vec2 b = (u_rect.zw - u_rect.xy) * 0.5;
  vec2 q = v_p - c;
  float d = u_oval > 0.5 ? sd_oval(q, b) : sd_rrect(q, b, u_rad);
  if (u_stroke > 0.0) d = abs(d) - u_stroke * 0.5;
  float cov = clamp(0.5 - d, 0.0, 1.0);
  // A mesh (a band between two lines): the distances below its top and above its bottom.
  if (u_mesh > 0.5) cov = clamp(v_e.x + 0.5, 0.0, 1.0) * clamp(v_e.y + 0.5, 0.0, 1.0);
  vec4 col = u_color;
  if (u_kind > 0.5) {
    float t;
    if (u_kind < 1.5) {
      vec2 e = u_geom.zw - u_geom.xy;
      t = dot(v_p - u_geom.xy, e) / max(dot(e, e), 1e-6);
    } else {
      t = length(v_p - u_geom.xy) / max(u_geom.z, 1e-6);
    }
    vec4 u = grad(t);
    col = vec4(u.rgb * u.a, u.a);
  }
  gl_FragColor = col * cov;
}\0";

// Blur (the lock and login backgrounds, the Launchpad's): a full quad (positions in -1..1)
// reading a texture. Mode 0 halves it (four smoothed reads, a 4×4 box); 1 and 2 are the
// gaussian across and down (`u_sigma` in pixels), the second one darkened by `u_dim`.
const BLUR_VS: &str = "attribute vec2 a_pos;
varying highp vec2 v_uv;
void main() { v_uv = a_pos * 0.5 + 0.5; gl_Position = vec4(a_pos, 0.0, 1.0); }\0";
const BLUR_FS: &str = "#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 v_uv;
uniform sampler2D u_img; uniform vec2 u_texel; uniform float u_mode; uniform float u_sigma; uniform float u_dim;
void main() {
  vec4 c;
  if (u_mode < 0.5) {
    vec2 o = u_texel;
    c = (texture2D(u_img, v_uv + vec2(-o.x, -o.y)) + texture2D(u_img, v_uv + vec2(o.x, -o.y))
       + texture2D(u_img, v_uv + vec2(-o.x, o.y)) + texture2D(u_img, v_uv + vec2(o.x, o.y))) * 0.25;
  } else {
    vec2 d = u_mode < 1.5 ? vec2(u_texel.x, 0.0) : vec2(0.0, u_texel.y);
    float s2 = 2.0 * u_sigma * u_sigma;
    vec4 sum = vec4(0.0);
    float tw = 0.0;
    for (int i = -24; i <= 24; i++) {
      float f = float(i);
      float w = exp(-f * f / s2);
      sum += texture2D(u_img, v_uv + d * f) * w;
      tw += w;
    }
    c = sum / tw;
    if (u_mode > 1.5) c.rgb *= 1.0 - u_dim;
  }
  gl_FragColor = c;
}\0";

/// One step of a blur made by the GPU (`Painter::blur_pass`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BlurStep {
    /// Half the size (or less): four smoothed reads.
    Down,
    /// The gaussian across, `sigma` pixels.
    Across(f32),
    /// The gaussian down, `sigma` pixels, darkened by `dim` (0 to 1).
    Down2(f32, f32),
}

/// One corner of a quad: position and texture (pixels), color (premultiplied) and mode.
#[repr(C)]
#[derive(Clone, Copy)]
struct Vert {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    color: [u8; 4],
    mode: [u8; 4],
}

/// Quads per draw call (indices are 16 bits).
const QUADS: usize = 16384;

/// Size of the atlas of letters (one byte per pixel).
const ATLAS: i32 = 1024;

/// The atlas of letters: shelves filled left to right; full, it starts over.
struct Atlas {
    tex: u32,
    slots: HashMap<GlyphKey, (i32, i32), crate::gpu::FxBuild>,
    x: i32,
    y: i32,
    row_h: i32,
}

/// The painter: the GL functions and what it keeps on the GPU (program, atlas of letters,
/// page of pictures). Its GL objects belong to the context that was current at the first
/// `draw`.
/// How many bytes of pictures are kept as textures: every item of a big Files view in
/// motion fits (icon and name each), so none is sent again in the middle of a transition.
/// A count limit (it was 160) let a folder with many items evict and upload its pictures
/// on every frame.
const CACHE_BYTES: usize = 160 << 20;
/// Frames after which a picture not drawn again is dropped from the GPU.
const STALE_FRAMES: u64 = 600;

pub struct Painter {
    _lib: Library,
    gl: Gles,
    /// Program, its uniforms (size, size of the picture page) and the buffers (vertices,
    /// indices), made with the first draw.
    prog: Option<(u32, i32, i32, u32, u32)>,
    /// The program of shapes and its uniforms (see `SHAPE_UNIFORMS`); `Some(None)`: it did
    /// not compile (shapes are then painted on the CPU, as pictures).
    shape: Option<Option<(u32, [i32; 13])>>,
    /// The program of blurs and its uniforms (texel, mode, sigma, dim, picture).
    blur: Option<Option<(u32, [i32; 5])>>,
    u_flip: i32,
    atlas: Option<Atlas>,
    image_tex: u32,
    max_tex: i32,
    verts: Vec<Vert>,
    /// The pictures of the list being drawn, side by side in one texture (shelves).
    page: Vec<u8>,
    page_w: i32,
    page_h: i32,
    shelf: (i32, i32, i32),
    /// Refuse a GPU emulated on the CPU (the apps: painting on the CPU costs less then).
    pub reject_software: bool,
    /// `glBindSampler` (GLES 3): a sampler left on a unit would change how the textures are
    /// read.
    bind_sampler: Option<unsafe extern "C" fn(u32, u32)>,
    /// `glVertexAttribDivisor` (GLES 3): the compositor (smithay) draws instanced and leaves
    /// a divisor on an attribute; with it every corner would read the same coordinates.
    divisor: Option<unsafe extern "C" fn(u32, u32)>,
    /// The pictures that do not change (`GCmd::Cached`, `GCmd::Sprite`), kept as textures: id → (texture,
    /// last use).
    cached: HashMap<u64, (u32, u64, usize)>,
    /// The bytes of the textures in `cached`.
    cached_bytes: usize,
    tick: u64,
    /// `glGetProgramBinary` and `glProgramBinary`: the program kept compiled on disk.
    binary: Option<(GetBinary, LoadBinary)>,
}

type GetBinary = unsafe extern "C" fn(u32, i32, *mut i32, *mut u32, *mut c_void);
type LoadBinary = unsafe extern "C" fn(u32, u32, *const c_void, i32);

/// Where the compiled program is kept for this GPU and driver (and these shaders): compiling
/// it leaves ~9 MB in each process (the compiler of GLSL stays loaded), loading it does not
/// (PLANO, Fase 27.9).
fn binary_path(renderer: &str, version: &str) -> Option<std::path::PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (renderer, version, VS, FS).hash(&mut h);
    let base = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".cache")))?;
    Some(base.join("glove").join(format!("gpu-program-{:016x}.bin", h.finish())))
}

impl Painter {
    /// Loads GLES (`None`: not installed). `extra`: where to look for a function the library
    /// does not export (`eglGetProcAddress`).
    pub fn load(extra: impl Fn(&str) -> *const c_void) -> Option<Self> {
        unsafe {
            let lib = Library::new("libGLESv2.so.2").ok()?;
            let bind_sampler = lib.get::<*const c_void>(b"glBindSampler\0").ok().map(|s| *s).filter(|p| !p.is_null()).map(|p| std::mem::transmute::<*const c_void, unsafe extern "C" fn(u32, u32)>(p));
            let divisor = [&b"glVertexAttribDivisor\0"[..], b"glVertexAttribDivisorEXT\0", b"glVertexAttribDivisorANGLE\0"]
                .iter()
                .find_map(|n| lib.get::<*const c_void>(n).ok().map(|s| *s).filter(|p| !p.is_null()))
                .map(|p| std::mem::transmute::<*const c_void, unsafe extern "C" fn(u32, u32)>(p));
            let get_binary = lib.get::<*const c_void>(b"glGetProgramBinary\0").ok().map(|s| *s).filter(|p| !p.is_null());
            let load_binary = lib.get::<*const c_void>(b"glProgramBinary\0").ok().map(|s| *s).filter(|p| !p.is_null());
            let binary = get_binary.zip(load_binary).map(|(g, l)| (std::mem::transmute::<*const c_void, GetBinary>(g), std::mem::transmute::<*const c_void, LoadBinary>(l)));
            let gl = Gles::load(&lib, extra)?;
            Some(Self { _lib: lib, gl, bind_sampler, divisor, binary, prog: None, shape: None, blur: None, u_flip: -1, atlas: None, image_tex: 0, max_tex: 2048, verts: Vec::new(), page: Vec::new(), page_w: 0, page_h: 0, shelf: (0, 0, 0), reject_software: false, cached: HashMap::new(), cached_bytes: 0, tick: 0 })
        }
    }

    /// Makes the program and the textures (with a context current). `false`: it cannot draw.
    ///
    /// # Safety
    /// A GL context has to be current, the same one each time.
    pub unsafe fn setup(&mut self) -> bool {
        if self.prog.is_some() {
            return true;
        }
        unsafe {
            let gl = &self.gl;
            let string = |n: u32| {
                let p = (gl.glGetString)(n);
                if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
            };
            let (renderer, version) = (string(0x1F01), string(0x1F02));
            // A GPU emulated on the CPU (llvmpipe, in a virtual machine or without a driver)
            // costs more than painting on the CPU: then the tiles go back to the CPU.
            // GLOVE_GPU_PAINT_SOFTWARE=1 keeps it (to test the path without a GPU).
            let name = renderer.to_lowercase();
            if self.reject_software && ["llvmpipe", "softpipe", "swiftshader", "software"].iter().any(|s| name.contains(s)) && std::env::var_os("GLOVE_GPU_PAINT_SOFTWARE").is_none() {
                eprintln!("glove: the GPU is emulated ({name}); painting on the CPU");
                return false;
            }
            // GL_NUM_PROGRAM_BINARY_FORMATS: without one the driver keeps no binaries.
            let mut formats = 0;
            if self.binary.is_some() {
                (gl.glGetIntegerv)(0x87FE, &mut formats);
            }
            let binary = self.binary.filter(|_| formats > 0 && std::env::var_os("GLOVE_GPU_NO_BINARY").is_none());
            let path = binary.and_then(|_| binary_path(&renderer, &version));
            let linked = |prog: u32| {
                let mut ok = 0;
                (gl.glGetProgramiv)(prog, GL_LINK_STATUS, &mut ok);
                ok != 0
            };
            // The program kept from an earlier time (the attribute places go with it).
            let kept = match (binary, &path) {
                (Some((_, load)), Some(path)) => std::fs::read(path).ok().filter(|d| d.len() > 8 && &d[..4] == b"GLVP").and_then(|d| {
                    let fmt = u32::from_le_bytes([d[4], d[5], d[6], d[7]]);
                    let prog = (gl.glCreateProgram)();
                    load(prog, fmt, d[8..].as_ptr() as *const c_void, (d.len() - 8) as i32);
                    while (gl.glGetError)() != 0 {}
                    if linked(prog) {
                        Some(prog)
                    } else {
                        (gl.glDeleteProgram)(prog);
                        None
                    }
                }),
                _ => None,
            };
            let prog = match kept {
                Some(prog) => prog,
                None => {
                    let shader = |kind: u32, src: &str| {
                        let s = (gl.glCreateShader)(kind);
                        let p = src.as_ptr() as *const c_char;
                        (gl.glShaderSource)(s, 1, &p, std::ptr::null());
                        (gl.glCompileShader)(s);
                        let mut ok = 0;
                        (gl.glGetShaderiv)(s, GL_COMPILE_STATUS, &mut ok);
                        (ok != 0).then_some(s)
                    };
                    let (Some(vs), Some(fs)) = (shader(GL_VERTEX_SHADER, VS), shader(GL_FRAGMENT_SHADER, FS)) else { return false };
                    let prog = (gl.glCreateProgram)();
                    (gl.glAttachShader)(prog, vs);
                    (gl.glAttachShader)(prog, fs);
                    (gl.glBindAttribLocation)(prog, 0, c"a_pos".as_ptr());
                    (gl.glBindAttribLocation)(prog, 1, c"a_uv".as_ptr());
                    (gl.glBindAttribLocation)(prog, 2, c"a_color".as_ptr());
                    (gl.glBindAttribLocation)(prog, 3, c"a_mode".as_ptr());
                    (gl.glLinkProgram)(prog);
                    // The shaders go with the program (deleted now, they go when it goes).
                    (gl.glDeleteShader)(vs);
                    (gl.glDeleteShader)(fs);
                    if !linked(prog) {
                        return false;
                    }
                    // Kept for the next apps (written whole, then renamed: never read half).
                    if let (Some((get, _)), Some(path)) = (binary, &path) {
                        let mut len = 0;
                        (gl.glGetProgramiv)(prog, 0x8741, &mut len);
                        if len > 0 {
                            let mut d = vec![0u8; 8 + len as usize];
                            let (mut got, mut fmt) = (0, 0u32);
                            get(prog, len, &mut got, &mut fmt, d[8..].as_mut_ptr() as *mut c_void);
                            while (gl.glGetError)() != 0 {}
                            if got > 0 && got <= len {
                                d.truncate(8 + got as usize);
                                d[..4].copy_from_slice(b"GLVP");
                                d[4..8].copy_from_slice(&fmt.to_le_bytes());
                                if let Some(dir) = path.parent() {
                                    let _ = std::fs::create_dir_all(dir);
                                }
                                let tmp = path.with_extension(format!("tmp{}", std::process::id()));
                                if std::fs::write(&tmp, &d).is_ok() && std::fs::rename(&tmp, path).is_err() {
                                    let _ = std::fs::remove_file(&tmp);
                                }
                            }
                        }
                    }
                    prog
                }
            };
            let u_size = (gl.glGetUniformLocation)(prog, c"u_size".as_ptr());
            let u_isize = (gl.glGetUniformLocation)(prog, c"u_isize".as_ptr());
            self.u_flip = (gl.glGetUniformLocation)(prog, c"u_flip".as_ptr());
            (gl.glUseProgram)(prog);
            (gl.glUniform1i)((gl.glGetUniformLocation)(prog, c"u_tex".as_ptr()), 0);
            (gl.glUniform1i)((gl.glGetUniformLocation)(prog, c"u_img".as_ptr()), 1);
            (gl.glUniform2f)((gl.glGetUniformLocation)(prog, c"u_atlas".as_ptr()), ATLAS as f32, ATLAS as f32);
            let mut bufs = [0u32; 2];
            (gl.glGenBuffers)(2, bufs.as_mut_ptr());
            // The indices of every quad (two triangles over four corners), once.
            let idx: Vec<u16> = (0..QUADS as u16).flat_map(|q| {
                let b = q * 4;
                [b, b + 1, b + 2, b + 1, b + 3, b + 2]
            }).collect();
            (gl.glBindBuffer)(GL_ELEMENT_ARRAY_BUFFER, bufs[1]);
            (gl.glBufferData)(GL_ELEMENT_ARRAY_BUFFER, (idx.len() * 2) as isize, idx.as_ptr() as *const c_void, GL_STATIC_DRAW);
            let mut tex = [0u32; 2];
            (gl.glGenTextures)(2, tex.as_mut_ptr());
            (gl.glPixelStorei)(GL_UNPACK_ALIGNMENT, 1);
            for (i, t) in tex.into_iter().enumerate() {
                (gl.glActiveTexture)(GL_TEXTURE0 + i as u32);
                (gl.glBindTexture)(GL_TEXTURE_2D, t);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                (gl.glTexParameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            }
            (gl.glActiveTexture)(GL_TEXTURE0);
            let mut max = 0;
            (gl.glGetIntegerv)(GL_MAX_TEXTURE_SIZE, &mut max);
            self.max_tex = max.max(2048);
            self.image_tex = tex[1];
            self.prog = Some((prog, u_size, u_isize, bufs[0], bufs[1]));
            self.atlas = Some(Atlas { tex: tex[0], slots: HashMap::default(), x: 0, y: 0, row_h: 0 });
            self.reset_atlas();
            true
        }
    }

    /// Clears the atlas; its first pixels are full (the rectangles use them).
    fn reset_atlas(&mut self) {
        let Some(a) = &mut self.atlas else { return };
        unsafe {
            let gl = &self.gl;
            (gl.glActiveTexture)(GL_TEXTURE0);
            (gl.glBindTexture)(GL_TEXTURE_2D, a.tex);
            let mut zero = vec![0u8; (ATLAS * ATLAS) as usize];
            zero[..4].fill(255);
            zero[ATLAS as usize..ATLAS as usize + 4].fill(255);
            (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_ALPHA as i32, ATLAS, ATLAS, 0, GL_ALPHA, GL_UNSIGNED_BYTE, zero.as_ptr() as *const c_void);
        }
        a.slots.clear();
        a.x = 4;
        a.y = 0;
        a.row_h = 4;
    }

    /// Where a letter is in the atlas (put in now if it is not); `None` = the atlas is full.
    fn glyph_slot(&mut self, key: GlyphKey, bits: &crate::gpu::GlyphBits) -> Option<(i32, i32)> {
        let a = self.atlas.as_mut()?;
        if let Some(p) = a.slots.get(&key) {
            return Some(*p);
        }
        let (w, h) = (bits.w as i32, bits.h as i32);
        if w + 1 > ATLAS || h + 1 > ATLAS {
            return None;
        }
        if a.x + w + 1 > ATLAS {
            a.x = 0;
            a.y += a.row_h;
            a.row_h = 0;
        }
        if a.y + h + 1 > ATLAS {
            return None;
        }
        let p = (a.x, a.y);
        a.x += w + 1;
        a.row_h = a.row_h.max(h + 1);
        a.slots.insert(key, p);
        unsafe {
            (self.gl.glBindTexture)(GL_TEXTURE_2D, a.tex);
            (self.gl.glTexSubImage2D)(GL_TEXTURE_2D, 0, p.0, p.1, w, h, GL_ALPHA, GL_UNSIGNED_BYTE, bits.cov.as_ptr() as *const c_void);
        }
        Some(p)
    }

    fn quad(v: &mut Vec<Vert>, r: [f32; 4], uv: [f32; 4], c: [f32; 4], mode: u8) {
        let [x0, y0, x1, y1] = r;
        let [u0, v0, u1, v1] = uv;
        let color = c.map(|k| (k * 255.0 + 0.5).clamp(0.0, 255.0) as u8);
        let mode = [mode, 0, 0, 0];
        for (x, y, u, v_) in [(x0, y0, u0, v0), (x1, y0, u1, v0), (x0, y1, u0, v1), (x1, y1, u1, v1)] {
            v.push(Vert { x, y, u, v: v_, color, mode });
        }
    }

    /// Where a picture goes in the page of pictures (`None`: the page is full).
    fn page_slot(&mut self, w: i32, h: i32) -> Option<(i32, i32)> {
        let (x, y, row) = self.shelf;
        let (x, y, row) = if x + w > self.page_w { (0, y + row, 0) } else { (x, y, row) };
        if w > self.page_w || y + h > self.max_tex.min(4096) {
            return None;
        }
        self.shelf = (x + w, y, row.max(h));
        self.page_h = self.page_h.max(y + h);
        Some((x, y))
    }

    /// Draws what is queued (letters, rectangles and pictures, in order), in one call.
    /// Pixel-exact reading (no smoothing, no mipmaps) for the texture bound on the unit.
    unsafe fn nearest(gl: &Gles) {
        unsafe {
            for (k, v) in [(GL_TEXTURE_MIN_FILTER, GL_NEAREST), (GL_TEXTURE_MAG_FILTER, GL_NEAREST), (GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE), (GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE)] {
                (gl.glTexParameteri)(GL_TEXTURE_2D, k, v);
            }
        }
    }

    /// The texture of a picture that does not change (sent the first time; the oldest ones
    /// go when there are many).
    unsafe fn cached_tex(&mut self, id: u64, w: i32, h: i32, data: &[u8], smooth: bool) -> u32 {
        let tick = self.tick;
        if let Some(e) = self.cached.get_mut(&id) {
            e.1 = tick;
            return e.0;
        }
        unsafe {
            let gl = &self.gl;
            let bytes = (w.max(0) as usize) * (h.max(0) as usize) * 4;
            while self.cached_bytes + bytes > CACHE_BYTES && !self.cached.is_empty() {
                let Some((&old, &(t, _, b))) = self.cached.iter().min_by_key(|(_, (_, used, _))| *used) else { break };
                (gl.glDeleteTextures)(1, &t);
                self.cached.remove(&old);
                self.cached_bytes -= b;
            }
            self.cached_bytes += bytes;
            let mut t = 0;
            (gl.glGenTextures)(1, &mut t);
            (gl.glActiveTexture)(GL_TEXTURE0 + 1);
            (gl.glBindTexture)(GL_TEXTURE_2D, t);
            let filter = if smooth { GL_LINEAR } else { GL_NEAREST };
            for (k, v) in [(GL_TEXTURE_MIN_FILTER, filter), (GL_TEXTURE_MAG_FILTER, filter), (GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE), (GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE)] {
                (gl.glTexParameteri)(GL_TEXTURE_2D, k, v);
            }
            (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_RGBA as i32, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, data.as_ptr() as *const c_void);
            (gl.glActiveTexture)(GL_TEXTURE0);
            self.cached.insert(id, (t, tick, bytes));
            t
        }
    }

    unsafe fn flush(&mut self) {
        if self.verts.is_empty() {
            return;
        }
        let Some((_, _, u_isize, vbo, _)) = self.prog else { return };
        unsafe {
            let gl = &self.gl;
            if self.page_h > 0 {
                (gl.glActiveTexture)(GL_TEXTURE0 + 1);
                (gl.glBindTexture)(GL_TEXTURE_2D, self.image_tex);
                Self::nearest(gl);
                let n = (self.page_w * self.page_h * 4) as usize;
                (gl.glTexImage2D)(GL_TEXTURE_2D, 0, GL_RGBA as i32, self.page_w, self.page_h, 0, GL_RGBA, GL_UNSIGNED_BYTE, self.page[..n].as_ptr() as *const c_void);
                (gl.glActiveTexture)(GL_TEXTURE0);
                (gl.glUniform2f)(u_isize, self.page_w as f32, self.page_h as f32);
            }
            (gl.glBindBuffer)(GL_ARRAY_BUFFER, vbo);
            for chunk in self.verts.chunks(QUADS * 4) {
                (gl.glBufferData)(GL_ARRAY_BUFFER, std::mem::size_of_val(chunk) as isize, chunk.as_ptr() as *const c_void, GL_STREAM_DRAW);
                for (i, n, ty, norm, off) in [(0u32, 2, GL_FLOAT, 0u8, 0usize), (1, 2, GL_FLOAT, 0, 8), (2, 4, GL_UNSIGNED_BYTE, 1, 16), (3, 1, GL_UNSIGNED_BYTE, 0, 20)] {
                    (gl.glEnableVertexAttribArray)(i);
                    (gl.glVertexAttribPointer)(i, n, ty, norm, std::mem::size_of::<Vert>() as i32, off as *const c_void);
                }
                (gl.glDrawElements)(GL_TRIANGLES, (chunk.len() / 4 * 6) as i32, GL_UNSIGNED_SHORT, std::ptr::null());
            }
        }
        self.verts.clear();
        self.page_h = 0;
        self.shelf = (0, 0, 0);
    }

    /// Draws `cmds` into the bound framebuffer (`w`×`h` pixels). `clear`: starts transparent
    /// (else over what it has). `flip`: the first row of the picture at the bottom of the
    /// framebuffer (a texture that the compositor shows with the first row on top).
    ///
    /// # Safety
    /// A GL context has to be current, the same one each time.
    pub unsafe fn draw(&mut self, w: i32, h: i32, cmds: &[GCmd], clear: bool, flip: bool) -> bool {
        unsafe {
            // Other users of the context (the compositor) leave their own state; first the way
            // pixels are sent (an unpack buffer bound, rows of another length: GLES 3; on
            // GLES 2 the unknown names are ignored), before anything is sent.
            {
                let gl = &self.gl;
                (gl.glBindBuffer)(0x88EC, 0);
                if let Some(d) = self.divisor {
                    for i in 0..4 {
                        d(i, 0);
                    }
                }
                (gl.glPixelStorei)(GL_UNPACK_ALIGNMENT, 1);
                for p in [0x0CF2, 0x0CF3, 0x0CF4] {
                    (gl.glPixelStorei)(p, 0);
                }
                while (gl.glGetError)() != 0 {}
            }
            if !self.setup() {
                return false;
            }
            // `tick` counts the frames; a picture not drawn for a while (a finished
            // transition) gives its texture back.
            self.tick += 1;
            if self.tick % 60 == 0 {
                let now = self.tick;
                let gl = &self.gl;
                let mut freed = 0;
                self.cached.retain(|_, &mut (t, used, b)| {
                    let keep = now - used < STALE_FRAMES;
                    if !keep {
                        (gl.glDeleteTextures)(1, &t);
                        freed += b;
                    }
                    keep
                });
                self.cached_bytes -= freed;
            }
            let Some((prog, u_size, _, _, ibo)) = self.prog else { return false };
            let gl = &self.gl;
            (gl.glUseProgram)(prog);
            (gl.glBindBuffer)(GL_ELEMENT_ARRAY_BUFFER, ibo);
            (gl.glDisable)(GL_SCISSOR_TEST);
            if let Some(bs) = self.bind_sampler {
                bs(0, 0);
                bs(1, 0);
            }
            (gl.glActiveTexture)(GL_TEXTURE0);
            if let Some(a) = &self.atlas {
                (gl.glBindTexture)(GL_TEXTURE_2D, a.tex);
                Self::nearest(gl);
            }
            (gl.glViewport)(0, 0, w, h);
            (gl.glUniform2f)(u_size, w as f32, h as f32);
            (gl.glUniform1f)(self.u_flip, if flip { -1.0 } else { 1.0 });
            (gl.glEnable)(GL_BLEND);
            (gl.glBlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            (gl.glClearColor)(0.0, 0.0, 0.0, 0.0);
            if clear {
                (gl.glClear)(GL_COLOR_BUFFER_BIT);
            }
            // The page of pictures: as wide as the widest one (at least 1024).
            let widest = cmds.iter().map(|c| match c { GCmd::Image { w, .. } | GCmd::Mask { w, .. } => *w as i32, _ => 0 }).max().unwrap_or(0);
            self.page_w = widest.max(1024).min(self.max_tex);
            self.page_h = 0;
            self.shelf = (0, 0, 0);
            // The full pixels of the atlas, for the rectangles.
            let solid = [1.0, 1.0, 1.0, 1.0];
            for c in cmds {
                match c {
                    GCmd::Shape(sh) => {
                        self.flush();
                        if !self.draw_shape(sh, w, h, flip) {
                            // Without the program: the shape painted on the CPU, as a picture.
                            self.shape_as_picture(sh, w, h, flip);
                        }
                        (self.gl.glUseProgram)(prog);
                    }
                    GCmd::Rect { r, color } => Self::quad(&mut self.verts, r.map(|v| v as f32), solid, *color, 0),
                    GCmd::Glyph { x, y, key, bits, clip, color } => {
                        let slot = match self.glyph_slot(*key, bits) {
                            Some(s) => s,
                            None => {
                                // Full: what is queued is drawn, and the atlas starts over.
                                self.flush();
                                self.reset_atlas();
                                match self.glyph_slot(*key, bits) {
                                    Some(s) => s,
                                    None => continue,
                                }
                            }
                        };
                        let (gw, gh) = (bits.w as i32, bits.h as i32);
                        let x0 = (*x).max(clip[0]);
                        let y0 = (*y).max(clip[1]);
                        let x1 = (x + gw).min(clip[2]);
                        let y1 = (y + gh).min(clip[3]);
                        if x0 >= x1 || y0 >= y1 {
                            continue;
                        }
                        let (u0, v0) = (slot.0 + x0 - x, slot.1 + y0 - y);
                        let (u1, v1) = (slot.0 + x1 - x, slot.1 + y1 - y);
                        Self::quad(&mut self.verts, [x0 as f32, y0 as f32, x1 as f32, y1 as f32], [u0 as f32, v0 as f32, u1 as f32, v1 as f32], *color, 0);
                    }
                    GCmd::Cached { x, y, w: cw, h: ch, id, data, clip } => {
                        self.flush();
                        let (cw, ch) = (*cw as i32, *ch as i32);
                        if data.len() < (cw * ch * 4) as usize {
                            continue;
                        }
                        let x0 = (*x).max(clip[0]);
                        let y0 = (*y).max(clip[1]);
                        let x1 = (x + cw).min(clip[2]);
                        let y1 = (y + ch).min(clip[3]);
                        if x0 >= x1 || y0 >= y1 {
                            continue;
                        }
                        let tex = self.cached_tex(*id, cw, ch, data, false);
                        let Some((_, _, u_isize, _, _)) = self.prog else { continue };
                        let gl = &self.gl;
                        (gl.glActiveTexture)(GL_TEXTURE0 + 1);
                        (gl.glBindTexture)(GL_TEXTURE_2D, tex);
                        (gl.glActiveTexture)(GL_TEXTURE0);
                        (gl.glUniform2f)(u_isize, cw as f32, ch as f32);
                        let r = [x0 as f32, y0 as f32, x1 as f32, y1 as f32];
                        let uv = [(x0 - x) as f32, (y0 - y) as f32, (x1 - x) as f32, (y1 - y) as f32];
                        Self::quad(&mut self.verts, r, uv, [1.0; 4], 1);
                        // Drawn now, with this texture (no page of pictures in it).
                        self.page_h = 0;
                        self.flush();
                    }
                    GCmd::Sprite { dst, w: sw, h: sh, id, data, clip } => {
                        self.flush();
                        let (sw, sh) = (*sw as i32, *sh as i32);
                        let (dw, dh) = (dst[2] - dst[0], dst[3] - dst[1]);
                        if data.len() < (sw * sh * 4) as usize || dw <= 0.0 || dh <= 0.0 {
                            continue;
                        }
                        // Cropped to the clip, the picture's coordinates cut in proportion.
                        let x0 = dst[0].max(clip[0] as f32);
                        let y0 = dst[1].max(clip[1] as f32);
                        let x1 = dst[2].min(clip[2] as f32);
                        let y1 = dst[3].min(clip[3] as f32);
                        if x0 >= x1 || y0 >= y1 {
                            continue;
                        }
                        let (fx, fy) = (sw as f32 / dw, sh as f32 / dh);
                        let uv = [(x0 - dst[0]) * fx, (y0 - dst[1]) * fy, (x1 - dst[0]) * fx, (y1 - dst[1]) * fy];
                        let tex = self.cached_tex(*id, sw, sh, data, true);
                        let Some((_, _, u_isize, _, _)) = self.prog else { continue };
                        let gl = &self.gl;
                        (gl.glActiveTexture)(GL_TEXTURE0 + 1);
                        (gl.glBindTexture)(GL_TEXTURE_2D, tex);
                        (gl.glActiveTexture)(GL_TEXTURE0);
                        (gl.glUniform2f)(u_isize, sw as f32, sh as f32);
                        Self::quad(&mut self.verts, [x0, y0, x1, y1], uv, [1.0; 4], 1);
                        self.page_h = 0;
                        self.flush();
                    }
                    GCmd::Clear { r } => {
                        self.flush();
                        let gl = &self.gl;
                        (gl.glEnable)(GL_SCISSOR_TEST);
                        let y = if flip { r[1] } else { h - r[3] };
                        (gl.glScissor)(r[0], y, r[2] - r[0], r[3] - r[1]);
                        (gl.glClear)(GL_COLOR_BUFFER_BIT);
                        (gl.glDisable)(GL_SCISSOR_TEST);
                    }
                    GCmd::Mask { x, y, w: mw, h: mh, cov } => {
                        // What is there times the coverage: drawn on its own, with dst·src_alpha.
                        self.flush();
                        let (mw, mh) = (*mw as i32, *mh as i32);
                        let Some(slot) = self.page_slot(mw, mh) else { continue };
                        let need = (self.page_w * self.page_h * 4) as usize;
                        if self.page.len() < need {
                            self.page.resize(need, 0);
                        }
                        for row in 0..mh as usize {
                            for col in 0..mw as usize {
                                let d = ((slot.1 as usize + row) * self.page_w as usize + slot.0 as usize + col) * 4;
                                self.page[d..d + 4].fill(cov[row * mw as usize + col]);
                            }
                        }
                        let r = [*x as f32, *y as f32, (x + mw) as f32, (y + mh) as f32];
                        let uv = [slot.0 as f32, slot.1 as f32, (slot.0 + mw) as f32, (slot.1 + mh) as f32];
                        Self::quad(&mut self.verts, r, uv, [1.0; 4], 1);
                        (self.gl.glBlendFunc)(GL_ZERO, GL_SRC_ALPHA);
                        self.flush();
                        (self.gl.glBlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
                    }
                    GCmd::Image { x, y, w: iw, h: ih, data } => {
                        let (iw, ih) = ((*iw as i32).min(self.max_tex), *ih as i32);
                        let slot = match self.page_slot(iw, ih) {
                            Some(s) => s,
                            None => {
                                self.flush();
                                match self.page_slot(iw, ih) {
                                    Some(s) => s,
                                    None => continue,
                                }
                            }
                        };
                        let need = (self.page_w * self.page_h * 4) as usize;
                        if self.page.len() < need {
                            self.page.resize(need, 0);
                        }
                        let (pw, src_w) = (self.page_w as usize, *iw_src(c) as usize);
                        for row in 0..ih as usize {
                            let s0 = row * src_w * 4;
                            let d0 = ((slot.1 as usize + row) * pw + slot.0 as usize) * 4;
                            self.page[d0..d0 + iw as usize * 4].copy_from_slice(&data[s0..s0 + iw as usize * 4]);
                        }
                        let r = [*x as f32, *y as f32, (x + iw) as f32, (y + ih) as f32];
                        let uv = [slot.0 as f32, slot.1 as f32, (slot.0 + iw) as f32, (slot.1 + ih) as f32];
                        Self::quad(&mut self.verts, r, uv, [1.0; 4], 1);
                    }
                }
            }
            self.flush();
            true
        }
    }

    /// The program of shapes, compiled the first time.
    unsafe fn shape_program(&mut self) -> Option<(u32, [i32; 13])> {
        if let Some(p) = self.shape {
            return p;
        }
        let made = unsafe {
            let gl = &self.gl;
            let shader = |kind: u32, src: &str| {
                let s = (gl.glCreateShader)(kind);
                let p = src.as_ptr() as *const c_char;
                (gl.glShaderSource)(s, 1, &p, std::ptr::null());
                (gl.glCompileShader)(s);
                let mut ok = 0;
                (gl.glGetShaderiv)(s, GL_COMPILE_STATUS, &mut ok);
                (ok != 0).then_some(s)
            };
            match (shader(GL_VERTEX_SHADER, SHAPE_VS), shader(GL_FRAGMENT_SHADER, SHAPE_FS)) {
                (Some(vs), Some(fs)) => {
                    let prog = (gl.glCreateProgram)();
                    (gl.glAttachShader)(prog, vs);
                    (gl.glAttachShader)(prog, fs);
                    (gl.glBindAttribLocation)(prog, 0, c"a_pos".as_ptr());
                    (gl.glBindAttribLocation)(prog, 1, c"a_uv".as_ptr());
                    (gl.glLinkProgram)(prog);
                    (gl.glDeleteShader)(vs);
                    (gl.glDeleteShader)(fs);
                    let mut ok = 0;
                    (gl.glGetProgramiv)(prog, GL_LINK_STATUS, &mut ok);
                    if ok == 0 {
                        (gl.glDeleteProgram)(prog);
                        None
                    } else {
                        let names = [c"u_size", c"u_flip", c"u_rect", c"u_rad", c"u_oval", c"u_stroke", c"u_kind", c"u_color", c"u_geom", c"u_n", c"u_pos", c"u_col", c"u_mesh"];
                        let mut loc = [0i32; 13];
                        for (l, n) in loc.iter_mut().zip(names) {
                            *l = (gl.glGetUniformLocation)(prog, n.as_ptr());
                        }
                        Some((prog, loc))
                    }
                }
                _ => None,
            }
        };
        if made.is_none() {
            eprintln!("glove: the program of shapes did not compile; shapes painted on the CPU");
        }
        self.shape = Some(made);
        made
    }

    /// Draws one shape with its program. `false`: no program.
    unsafe fn draw_shape(&mut self, sh: &crate::gpu::ShapeCmd, w: i32, h: i32, flip: bool) -> bool {
        let Some((sp, loc)) = (unsafe { self.shape_program() }) else { return false };
        let Some((_, _, _, vbo, _)) = self.prog else { return false };
        let pad = sh.stroke / 2.0 + 1.5;
        let r = [
            (sh.rect[0] - pad).floor().max(sh.clip[0] as f32).max(0.0),
            (sh.rect[1] - pad).floor().max(sh.clip[1] as f32).max(0.0),
            (sh.rect[2] + pad).ceil().min(sh.clip[2] as f32).min(w as f32),
            (sh.rect[3] + pad).ceil().min(sh.clip[3] as f32).min(h as f32),
        ];
        if r[0] >= r[2] || r[1] >= r[3] {
            return true;
        }
        unsafe {
            let gl = &self.gl;
            (gl.glUseProgram)(sp);
            (gl.glUniform2f)(loc[0], w as f32, h as f32);
            (gl.glUniform1f)(loc[1], if flip { -1.0 } else { 1.0 });
            // A mesh: the "shape" covers everything (each pixel inside the quads is whole).
            if sh.mesh.is_some() {
                (gl.glUniform4f)(loc[2], -1.0e6, -1.0e6, 1.0e6, 1.0e6);
            } else {
                (gl.glUniform4f)(loc[2], sh.rect[0], sh.rect[1], sh.rect[2], sh.rect[3]);
            }
            (gl.glUniform4f)(loc[3], sh.radii[0], sh.radii[1], sh.radii[2], sh.radii[3]);
            (gl.glUniform1f)(loc[4], if sh.oval { 1.0 } else { 0.0 });
            (gl.glUniform1f)(loc[12], if sh.mesh.is_some() { 1.0 } else { 0.0 });
            (gl.glUniform1f)(loc[5], sh.stroke);
            let (kind, color, geom, stops): (f32, [f32; 4], [f32; 4], &[(f32, [f32; 4])]) = match &sh.fill {
                crate::gpu::GFill::Solid(c) => (0.0, *c, [0.0; 4], &[]),
                crate::gpu::GFill::Linear(g, st) => (1.0, [0.0; 4], *g, st),
                crate::gpu::GFill::Radial(g, st) => (2.0, [0.0; 4], *g, st),
            };
            (gl.glUniform1f)(loc[6], kind);
            (gl.glUniform4f)(loc[7], color[0], color[1], color[2], color[3]);
            (gl.glUniform4f)(loc[8], geom[0], geom[1], geom[2], geom[3]);
            (gl.glUniform1f)(loc[9], stops.len() as f32);
            if !stops.is_empty() {
                let mut pos = [0f32; 8];
                let mut col = [0f32; 32];
                for (i, (t, c)) in stops.iter().take(8).enumerate() {
                    pos[i] = *t;
                    col[i * 4..i * 4 + 4].copy_from_slice(c);
                }
                (gl.glUniform1fv)(loc[10], 8, pos.as_ptr());
                (gl.glUniform4fv)(loc[11], 8, col.as_ptr());
            }
            let mut v = Vec::with_capacity(4);
            let mut n = 6;
            if let Some(m) = &sh.mesh {
                // The quads as they are, cropped by the scissor.
                v.clear();
                // Each quad one pixel taller at both edges (the smoothed fringe), with the
                // distances (below the top, above the bottom) that make the coverage.
                for q in m.iter().take(QUADS) {
                    let (ta, tb, ba, bb) = (q[1], q[3], q[5], q[7]);
                    let (ha, hb) = (ba - ta, bb - tb);
                    for (x, y, e0, e1) in [(q[0], ta - 1.0, -1.0, ha + 1.0), (q[2], tb - 1.0, -1.0, hb + 1.0), (q[4], ba + 1.0, ha + 1.0, -1.0), (q[6], bb + 1.0, hb + 1.0, -1.0)] {
                        v.push(Vert { x, y, u: e0, v: e1, color: [0; 4], mode: [0; 4] });
                    }
                }
                n = (v.len() / 4 * 6) as i32;
                let c = [sh.clip[0].max(0), sh.clip[1].max(0), sh.clip[2].min(w), sh.clip[3].min(h)];
                (gl.glEnable)(GL_SCISSOR_TEST);
                let y = if flip { c[1] } else { h - c[3] };
                (gl.glScissor)(c[0], y, (c[2] - c[0]).max(0), (c[3] - c[1]).max(0));
            } else {
                Self::quad(&mut v, r, [0.0; 4], [0.0; 4], 0);
            }
            (gl.glBindBuffer)(GL_ARRAY_BUFFER, vbo);
            (gl.glBufferData)(GL_ARRAY_BUFFER, std::mem::size_of_val(v.as_slice()) as isize, v.as_ptr() as *const c_void, GL_STREAM_DRAW);
            for (i, n, ty, norm, off) in [(0u32, 2, GL_FLOAT, 0u8, 0usize), (1, 2, GL_FLOAT, 0, 8), (2, 4, GL_UNSIGNED_BYTE, 1, 16), (3, 1, GL_UNSIGNED_BYTE, 0, 20)] {
                (gl.glEnableVertexAttribArray)(i);
                (gl.glVertexAttribPointer)(i, n, ty, norm, std::mem::size_of::<Vert>() as i32, off as *const c_void);
            }
            (gl.glDrawElements)(GL_TRIANGLES, n, GL_UNSIGNED_SHORT, std::ptr::null());
            (gl.glDisable)(GL_SCISSOR_TEST);
        }
        true
    }

    /// Without the program of shapes: the shape painted on the CPU and drawn as a picture.
    unsafe fn shape_as_picture(&mut self, sh: &crate::gpu::ShapeCmd, w: i32, h: i32, flip: bool) {
        let pad = sh.stroke / 2.0 + 2.0;
        let x0 = ((sh.rect[0] - pad).floor() as i32).max(sh.clip[0]).max(0);
        let y0 = ((sh.rect[1] - pad).floor() as i32).max(sh.clip[1]).max(0);
        let x1 = ((sh.rect[2] + pad).ceil() as i32).min(sh.clip[2]).min(w);
        let y1 = ((sh.rect[3] + pad).ceil() as i32).min(sh.clip[3]).min(h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let Some(mut pm) = tiny_skia::Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32) else { return };
        let moved = crate::gpu::ShapeCmd {
            rect: sh.rect,
            radii: sh.radii,
            oval: sh.oval,
            stroke: sh.stroke,
            fill: sh.fill.clone(),
            clip: [0, 0, x1 - x0, y1 - y0],
            path: sh.path.clone().transform(tiny_skia::Transform::from_translate(-x0 as f32 / sh.scale, -y0 as f32 / sh.scale)).unwrap_or_else(|| sh.path.clone()),
            paint: sh.paint.clone(),
            scale: sh.scale,
            mesh: None,
        };
        crate::gpu::replay(&[GCmd::Shape(Box::new(moved))], &mut pm);
        let cmd = GCmd::Image { x: x0, y: y0, w: (x1 - x0) as u32, h: (y1 - y0) as u32, data: pm.data().to_vec() };
        // Drawn on its own (the page of pictures of the list around it is kept).
        let page_w = self.page_w;
        unsafe {
            self.draw(w, h, std::slice::from_ref(&cmd), false, flip);
        }
        self.page_w = page_w;
    }

    /// One step of a blur: reads the texture `src` (`sw`×`sh` pixels, smoothed) and writes
    /// the whole bound framebuffer (`dw`×`dh`), replacing what is there. `false`: it cannot
    /// (no program).
    ///
    /// # Safety
    /// A GL context has to be current, the same one each time; `src` has to be a texture of it.
    pub unsafe fn blur_pass(&mut self, src: u32, sw: i32, sh: i32, dw: i32, dh: i32, step: BlurStep) -> bool {
        unsafe {
            {
                let gl = &self.gl;
                (gl.glBindBuffer)(0x88EC, 0);
                if let Some(d) = self.divisor {
                    for i in 0..4 {
                        d(i, 0);
                    }
                }
                while (gl.glGetError)() != 0 {}
            }
            if !self.setup() {
                return false;
            }
            let Some((_, _, _, vbo, ibo)) = self.prog else { return false };
            let prog = match self.blur {
                Some(p) => p,
                None => {
                    let gl = &self.gl;
                    let shader = |kind: u32, src: &str| {
                        let s = (gl.glCreateShader)(kind);
                        let p = src.as_ptr() as *const c_char;
                        (gl.glShaderSource)(s, 1, &p, std::ptr::null());
                        (gl.glCompileShader)(s);
                        let mut ok = 0;
                        (gl.glGetShaderiv)(s, GL_COMPILE_STATUS, &mut ok);
                        (ok != 0).then_some(s)
                    };
                    let made = match (shader(GL_VERTEX_SHADER, BLUR_VS), shader(GL_FRAGMENT_SHADER, BLUR_FS)) {
                        (Some(vs), Some(fs)) => {
                            let prog = (gl.glCreateProgram)();
                            (gl.glAttachShader)(prog, vs);
                            (gl.glAttachShader)(prog, fs);
                            (gl.glBindAttribLocation)(prog, 0, c"a_pos".as_ptr());
                            (gl.glLinkProgram)(prog);
                            (gl.glDeleteShader)(vs);
                            (gl.glDeleteShader)(fs);
                            let mut ok = 0;
                            (gl.glGetProgramiv)(prog, GL_LINK_STATUS, &mut ok);
                            if ok == 0 {
                                (gl.glDeleteProgram)(prog);
                                None
                            } else {
                                let mut loc = [0i32; 5];
                                for (l, n) in loc.iter_mut().zip([c"u_texel", c"u_mode", c"u_sigma", c"u_dim", c"u_img"]) {
                                    *l = (gl.glGetUniformLocation)(prog, n.as_ptr());
                                }
                                Some((prog, loc))
                            }
                        }
                        _ => None,
                    };
                    if made.is_none() {
                        eprintln!("glove: the program of blurs did not compile");
                    }
                    self.blur = Some(made);
                    made
                }
            };
            let Some((bp, loc)) = prog else { return false };
            let gl = &self.gl;
            (gl.glUseProgram)(bp);
            (gl.glDisable)(GL_BLEND);
            (gl.glDisable)(GL_SCISSOR_TEST);
            (gl.glViewport)(0, 0, dw, dh);
            if let Some(bs) = self.bind_sampler {
                bs(0, 0);
            }
            (gl.glActiveTexture)(GL_TEXTURE0);
            (gl.glBindTexture)(GL_TEXTURE_2D, src);
            for (k, v) in [(GL_TEXTURE_MIN_FILTER, GL_LINEAR), (GL_TEXTURE_MAG_FILTER, GL_LINEAR), (GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE), (GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE)] {
                (gl.glTexParameteri)(GL_TEXTURE_2D, k, v);
            }
            (gl.glUniform1i)(loc[4], 0);
            (gl.glUniform2f)(loc[0], 1.0 / sw.max(1) as f32, 1.0 / sh.max(1) as f32);
            let (mode, sigma, dim) = match step {
                BlurStep::Down => (0.0, 1.0, 0.0),
                BlurStep::Across(s) => (1.0, s, 0.0),
                BlurStep::Down2(s, d) => (2.0, s, d),
            };
            (gl.glUniform1f)(loc[1], mode);
            (gl.glUniform1f)(loc[2], sigma.clamp(0.3, 8.0));
            (gl.glUniform1f)(loc[3], dim);
            let mut v = Vec::with_capacity(4);
            Self::quad(&mut v, [-1.0, -1.0, 1.0, 1.0], [0.0; 4], [0.0; 4], 0);
            (gl.glBindBuffer)(GL_ARRAY_BUFFER, vbo);
            (gl.glBindBuffer)(GL_ELEMENT_ARRAY_BUFFER, ibo);
            (gl.glBufferData)(GL_ARRAY_BUFFER, std::mem::size_of_val(v.as_slice()) as isize, v.as_ptr() as *const c_void, GL_STREAM_DRAW);
            for (i, n, ty, norm, off) in [(0u32, 2, GL_FLOAT, 0u8, 0usize), (1, 2, GL_FLOAT, 0, 8), (2, 4, GL_UNSIGNED_BYTE, 1, 16), (3, 1, GL_UNSIGNED_BYTE, 0, 20)] {
                (gl.glEnableVertexAttribArray)(i);
                (gl.glVertexAttribPointer)(i, n, ty, norm, std::mem::size_of::<Vert>() as i32, off as *const c_void);
            }
            (gl.glDrawElements)(GL_TRIANGLES, 6, GL_UNSIGNED_SHORT, std::ptr::null());
            (gl.glEnable)(GL_BLEND);
            true
        }
    }

    /// Leaves the GL state as the other users of the context expect it (the compositor).
    ///
    /// # Safety
    /// The context of `draw` has to be current.
    pub unsafe fn restore(&mut self) {
        unsafe {
            let gl = &self.gl;
            for i in 0..4 {
                (gl.glDisableVertexAttribArray)(i);
            }
            (gl.glBindBuffer)(GL_ARRAY_BUFFER, 0);
            (gl.glBindBuffer)(GL_ELEMENT_ARRAY_BUFFER, 0);
            (gl.glUseProgram)(0);
            (gl.glActiveTexture)(GL_TEXTURE0 + 1);
            (gl.glBindTexture)(GL_TEXTURE_2D, 0);
            (gl.glActiveTexture)(GL_TEXTURE0);
            (gl.glBindTexture)(GL_TEXTURE_2D, 0);
            (gl.glDisable)(GL_SCISSOR_TEST);
            (gl.glBlendFunc)(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            (gl.glPixelStorei)(GL_UNPACK_ALIGNMENT, 4);
        }
    }

    /// The last GL error (0 = none), for finding problems.
    ///
    /// # Safety
    /// A context has to be current.
    pub unsafe fn error(&self) -> u32 {
        unsafe { (self.gl.glGetError)() }
    }

    /// Waits for the GPU to finish (for measuring).
    ///
    /// # Safety
    /// A context has to be current.
    pub unsafe fn finish(&self) {
        unsafe { (self.gl.glFinish)() }
    }

    /// The pixels of the bound framebuffer (RGBA, rows from the bottom).
    ///
    /// # Safety
    /// A context has to be current.
    pub unsafe fn read(&self, w: i32, h: i32) -> Vec<u8> {
        let mut px = vec![0u8; (w * h * 4) as usize];
        unsafe { (self.gl.glReadPixels)(0, 0, w, h, GL_RGBA, GL_UNSIGNED_BYTE, px.as_mut_ptr() as *mut c_void) };
        px
    }

    /// The name of the GPU.
    ///
    /// # Safety
    /// A context has to be current.
    pub unsafe fn renderer_name(&self) -> String {
        unsafe {
            let p = (self.gl.glGetString)(0x1F01);
            if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }
}

/// The real width of a picture command (rows of its data).
fn iw_src(c: &GCmd) -> &u32 {
    match c {
        GCmd::Image { w, .. } => w,
        _ => &0,
    }
}

