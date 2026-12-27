//! OpenGL 3.3, through SDL2: pictures on the graphics card, small programs that draw one from others, and the screen.
//! In every picture here, line 0 is the top one; only the screen has it at the bottom.
use super::{sdl::{sdl, Sdl}, Ptr};
use std::{ffi::{c_char, c_int, c_void, CStr, CString}, ptr::{null, null_mut}};

macro_rules! functions { ($($name:ident ($($t:ty),*) $(-> $r:ty)?;)*) => {
    #[allow(non_snake_case)]
    struct Calls { $($name: unsafe extern "C" fn($($t),*) $(-> $r)?),* }
    impl Calls { unsafe fn load(s: &Sdl) -> Option<Calls> { Some(Calls { $($name: {
        let f = (s.GL_GetProcAddress)(CStr::from_bytes_with_nul(concat!("gl", stringify!($name), "\0").as_bytes()).unwrap().as_ptr());
        if f.is_null() { return None; }
        std::mem::transmute::<Ptr, unsafe extern "C" fn($($t),*) $(-> $r)?>(f)
    }),* }) } }
} }
functions! {
    GetString(u32) -> *const c_char; Viewport(c_int, c_int, c_int, c_int); ClearColor(f32, f32, f32, f32); Clear(u32); Finish(); Enable(u32); Disable(u32); BlendFunc(u32, u32);
    GenTextures(c_int, *mut u32); DeleteTextures(c_int, *const u32); BindTexture(u32, u32); ActiveTexture(u32); TexParameteri(u32, u32, c_int); PixelStorei(u32, c_int);
    TexImage2D(u32, c_int, c_int, c_int, c_int, c_int, u32, u32, *const c_void); TexSubImage2D(u32, c_int, c_int, c_int, c_int, c_int, u32, u32, *const c_void);
    GenFramebuffers(c_int, *mut u32); DeleteFramebuffers(c_int, *const u32); BindFramebuffer(u32, u32); FramebufferTexture2D(u32, u32, u32, u32, c_int); CheckFramebufferStatus(u32) -> u32;
    BlitFramebuffer(c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, u32, u32); ReadPixels(c_int, c_int, c_int, c_int, u32, u32, *mut c_void);
    GenVertexArrays(c_int, *mut u32); BindVertexArray(u32); DrawArrays(u32, c_int, c_int); GetIntegerv(u32, *mut c_int);
    CreateShader(u32) -> u32; ShaderSource(u32, c_int, *const *const c_char, *const c_int); CompileShader(u32); GetShaderiv(u32, u32, *mut c_int); GetShaderInfoLog(u32, c_int, *mut c_int, *mut c_char); DeleteShader(u32);
    CreateProgram() -> u32; AttachShader(u32, u32); LinkProgram(u32); GetProgramiv(u32, u32, *mut c_int); UseProgram(u32); GetUniformLocation(u32, *const c_char) -> c_int; Uniform1i(c_int, c_int); Uniform4fv(c_int, c_int, *const f32);
}
const PLANE: u32 = 0x0DE1; const DRAW: u32 = 0x8CA9; const READ: u32 = 0x8CA8; const NEAREST: c_int = 0x2600; const LINEAR: c_int = 0x2601;
/// Blue, green, red, nothing, as `Source` has them.
const ORDER: u32 = 0x80E1; const KIND: u32 = 0x8367;

/// A picture on the card, to be read by a program, and drawn on by another.
#[derive(Default)]
pub struct Sheet { texture: u32, frame: u32, pub size: (i32, i32), light: bool }
/// A program of the card, and where it takes its numbers.
pub struct Program { id: u32, known: c_int }
/// Where a program draws: a sheet, or a place of the screen (left, top, width, height), itself of this height.
pub enum To<'a> { Sheet(&'a Sheet), Screen((i32, i32, i32, i32), i32) }

pub struct Gl { sdl: &'static Sdl, window: Ptr, context: Ptr, gl: Calls, turns: c_int, most: i32,
    /// A graphics card, and not the processor in its place.
    pub graphics: bool }
impl Gl {
    pub unsafe fn open(window: Ptr) -> Option<Gl> {
        let s = sdl()?;
        // A window made without OpenGL is drawn the plain way.
        if window.is_null() || (s.GetWindowFlags)(window) & 2 == 0 { return None; }
        let context = (s.GL_CreateContext)(window);
        if context.is_null() { return None; }
        let Some(gl) = Calls::load(s) else { (s.GL_DeleteContext)(context); return None };
        let name = (gl.GetString)(0x1F01);
        let name = if name.is_null() { String::new() } else { CStr::from_ptr(name).to_string_lossy().to_lowercase() };
        let (mut array, mut most) = (0, 0);
        // One triangle over everything needs no corner, but a list of them must be named.
        (gl.GenVertexArrays)(1, &mut array);
        (gl.BindVertexArray)(array);
        (gl.GetIntegerv)(0x0D33, &mut most);
        (gl.PixelStorei)(0x0CF5, 4);
        Some(Gl { sdl: s, window, context, gl, turns: c_int::MIN, most, graphics: !["llvmpipe", "softpipe", "swrast", "software"].iter().any(|n| name.contains(n)) })
    }
    /// `text`: the program, without its first line. Its numbers are `vec4 known[...]`; its pictures, `picture0` and `picture1`.
    pub unsafe fn program(&self, text: &str) -> Option<Program> {
        let g = &self.gl;
        let make = |kind: u32, text: String| {
            let (id, text) = ((g.CreateShader)(kind), CString::new(text).ok()?);
            (g.ShaderSource)(id, 1, &text.as_ptr(), null());
            (g.CompileShader)(id);
            let mut fine = 0;
            (g.GetShaderiv)(id, 0x8B81, &mut fine);
            if fine == 0 { let mut said = [0u8; 2000]; (g.GetShaderInfoLog)(id, 1999, null_mut(), said.as_mut_ptr().cast()); eprintln!("{}", CStr::from_ptr(said.as_ptr().cast()).to_string_lossy()); return None; }
            Some(id)
        };
        let over = make(0x8B31, "#version 330 core\nvoid main() { gl_Position = vec4(gl_VertexID == 1 ? 3 : -1, gl_VertexID == 2 ? 3 : -1, 0, 1); }".into())?;
        let mine = make(0x8B30, format!("#version 330 core\n{text}"))?;
        let id = (g.CreateProgram)();
        for s in [over, mine] { (g.AttachShader)(id, s); }
        (g.LinkProgram)(id);
        for s in [over, mine] { (g.DeleteShader)(s); }
        let mut fine = 0;
        (g.GetProgramiv)(id, 0x8B82, &mut fine);
        if fine == 0 { return None; }
        (g.UseProgram)(id);
        for (k, n) in [c"picture0", c"picture1"].iter().enumerate() { (g.Uniform1i)((g.GetUniformLocation)(id, n.as_ptr()), k as c_int); }
        Some(Program { id, known: (g.GetUniformLocation)(id, c"known".as_ptr()) })
    }
    /// The same sheet again, or a new one when its size changed. `light`: with room for the darkest light. False when the card refuses.
    pub unsafe fn fit(&self, s: &mut Sheet, size: (i32, i32), light: bool) -> bool {
        if s.texture != 0 && (s.size, s.light) == (size, light) { return true; }
        self.drop(std::mem::take(s));
        if size.0 < 1 || size.1 < 1 || size.0 > self.most || size.1 > self.most { return false; }
        let g = &self.gl;
        (s.size, s.light) = (size, light);
        (g.GenTextures)(1, &mut s.texture);
        (g.BindTexture)(PLANE, s.texture);
        for (what, how) in [(0x2801, LINEAR), (0x2800, LINEAR), (0x2802, 0x812F), (0x2803, 0x812F), (0x813D, 0)] { (g.TexParameteri)(PLANE, what, how); }
        // Sixteen bits with a point, or eight.
        (g.TexImage2D)(PLANE, 0, if light { 0x881A } else { 0x8058 }, size.0, size.1, 0, ORDER, KIND, null());
        (g.GenFramebuffers)(1, &mut s.frame);
        (g.BindFramebuffer)(DRAW, s.frame);
        (g.FramebufferTexture2D)(DRAW, 0x8CE0, PLANE, s.texture, 0);
        (g.CheckFramebufferStatus)(DRAW) == 0x8CD5
    }
    pub unsafe fn drop(&self, s: Sheet) { if s.texture != 0 { (self.gl.DeleteFramebuffers)(1, &s.frame); (self.gl.DeleteTextures)(1, &s.texture); } }
    /// Gives dots to the card.
    pub unsafe fn write(&self, s: &Sheet, dots: &[u32]) {
        assert!(dots.len() >= s.size.0 as usize * s.size.1 as usize);
        (self.gl.BindTexture)(PLANE, s.texture);
        (self.gl.TexSubImage2D)(PLANE, 0, 0, 0, s.size.0, s.size.1, ORDER, KIND, dots.as_ptr().cast());
    }
    pub unsafe fn read(&self, s: &Sheet, to: &mut Vec<u32>) {
        to.clear();
        to.resize(s.size.0 as usize * s.size.1 as usize, 0);
        (self.gl.BindFramebuffer)(READ, s.frame);
        (self.gl.ReadPixels)(0, 0, s.size.0, s.size.1, ORDER, KIND, to.as_mut_ptr().cast());
        for c in to { *c &= 0xFF_FFFF; }
    }
    /// Runs a program over the whole of `to`. `mixed`: over what is there, as much as its last number says.
    pub unsafe fn pass(&self, p: &Program, from: &[&Sheet], known: &[[f32; 4]], to: To, mixed: bool) {
        let g = &self.gl;
        match to {
            To::Sheet(s) => { (g.BindFramebuffer)(DRAW, s.frame); (g.Viewport)(0, 0, s.size.0, s.size.1); }
            To::Screen((x, y, w, h), tall) => { (g.BindFramebuffer)(DRAW, 0); (g.Viewport)(x, tall - y - h, w, h); }
        }
        (g.UseProgram)(p.id);
        (g.Uniform4fv)(p.known, known.len() as c_int, known.as_ptr().cast());
        for (k, s) in from.iter().enumerate() { (g.ActiveTexture)(0x84C0 + k as u32); (g.BindTexture)(PLANE, s.texture); }
        (g.ActiveTexture)(0x84C0);
        if mixed { (g.Enable)(0x0BE2); (g.BlendFunc)(0x0302, 0x0303); }
        (g.DrawArrays)(4, 0, 3);
        if mixed { (g.Disable)(0x0BE2); }
    }
    /// All the screen black.
    pub unsafe fn black(&self) { (self.gl.BindFramebuffer)(DRAW, 0); (self.gl.ClearColor)(0.0, 0.0, 0.0, 1.0); (self.gl.Clear)(0x4000); }
    /// Puts a sheet at its place on a screen `tall` dots high, smoothed if the sizes differ.
    pub unsafe fn put(&self, s: &Sheet, (x, y, w, h): (i32, i32, i32, i32), tall: i32) {
        (self.gl.BindFramebuffer)(READ, s.frame);
        (self.gl.BindFramebuffer)(DRAW, 0);
        (self.gl.BlitFramebuffer)(0, 0, s.size.0, s.size.1, x, tall - y, x + w, tall - y - h, 0x4000, if s.size == (w, h) { NEAREST } else { LINEAR } as u32);
    }
    /// Shows what was drawn: when the screen starts again, or at once.
    pub unsafe fn show(&mut self, wait: bool) {
        if self.turns != wait as c_int { self.turns = wait as c_int; (self.sdl.GL_SetSwapInterval)(self.turns); }
        (self.sdl.GL_SwapWindow)(self.window);
    }
    /// For the tests: the screen itself, to be read before it is shown. Its line 0 is the bottom one.
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn screen(&self, size: (i32, i32)) -> Sheet { Sheet { size, ..Default::default() } }
    /// Until all that was asked is done: no picture waits behind another.
    pub unsafe fn finish(&self) { (self.gl.Finish)(); }
}
/// All its sheets and programs go with it.
impl Drop for Gl { fn drop(&mut self) { unsafe { (self.sdl.GL_DeleteContext)(self.context); } } }
