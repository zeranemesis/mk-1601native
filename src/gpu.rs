//! The picture given to the graphics card, which shows it exactly when the screen starts again: no tearing, no uneven steps.
//! Direct3D 9, there since Windows Vista and on every PC. When it fails, whoever asks draws as before.
//! The filters are small programs of the card, made from `tube.hlsl` by a part of Windows.
use std::{ffi::c_void, ptr::{null, null_mut}, sync::OnceLock, time::Instant};

type Ptr = *const c_void;
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" { fn LoadLibraryA(name: *const u8) -> Ptr; fn GetProcAddress(m: Ptr, name: *const u8) -> Ptr; }
#[cfg_attr(windows, link(name = "user32"))]
extern "system" { fn MonitorFromWindow(h: Ptr, how: u32) -> Ptr; }

/// Calls function `n` of a COM object.
macro_rules! com { ($o:expr, $n:literal $(, $a:expr => $t:ty)*) => {{ let o: Ptr = $o; let f: unsafe extern "system" fn(Ptr $(, $t)*) -> i32 = std::mem::transmute(*(*(o as *const *const Ptr)).add($n)); f(o $(, $a)*) }} }

/// Programs of the card, in the order of `PROGRAMS`; none if Windows cannot make them.
static MADE: OnceLock<Option<Vec<Vec<u8>>>> = OnceLock::new();
const PROGRAMS: [(&[u8], &[u8]); 5] = [(b"place\0", b"vs_3_0\0"), (b"dots\0", b"ps_3_0\0"), (b"grid\0", b"ps_3_0\0"), (b"tube\0", b"ps_3_0\0"), (b"over\0", b"ps_3_0\0")];
const OVER: usize = 4;
unsafe fn programs() -> Option<Vec<Vec<u8>>> {
    let m = [&b"d3dcompiler_47.dll\0"[..], b"d3dcompiler_43.dll\0"].into_iter().map(|n| LoadLibraryA(n.as_ptr())).find(|m| !m.is_null())?;
    let f = GetProcAddress(m, b"D3DCompile\0".as_ptr());
    if f.is_null() { return None; }
    type Compile = unsafe extern "system" fn(*const u8, usize, Ptr, Ptr, Ptr, *const u8, *const u8, u32, u32, *mut Ptr, *mut Ptr) -> i32;
    let compile: Compile = std::mem::transmute(f);
    let text = include_bytes!("tube.hlsl");
    PROGRAMS.iter().map(|(name, kind)| {
        let (mut code, mut said) = (null(), null());
        let r = compile(text.as_ptr(), text.len(), null(), null(), null(), name.as_ptr(), kind.as_ptr(), 0, 0, &mut code, &mut said);
        let (code, _said) = (Com(code), Com(said));
        #[cfg(test)]
        if !_said.0.is_null() { println!("{}", String::from_utf8_lossy(std::slice::from_raw_parts(bytes(_said.0, 3) as *const u8, bytes(_said.0, 4)))); }
        if r < 0 || code.0.is_null() { return None; }
        Some(std::slice::from_raw_parts(bytes(code.0, 3) as *const u8, bytes(code.0, 4)).to_vec())
    }).collect()
}
/// Function `n` of an object that holds bytes: 3 gives their place, 4 how many.
unsafe fn bytes(o: Ptr, n: usize) -> usize { let f: unsafe extern "system" fn(Ptr) -> usize = std::mem::transmute(*(*(o as *const *const Ptr)).add(n)); f(o) }

/// A picture for the card to finish. `kind`: number in `filter::NAMES`; `cells`: dots of the console in it; `over`: what goes over it, with its
/// width, where the first byte tells how clear a dot is.
pub struct Raw<'a> { pub dots: &'a [u32], pub wide: usize, pub kind: u8, pub cells: (usize, usize), pub curve: bool, pub over: Option<(&'a [u32], usize)> }

#[cfg(windows)]
pub(crate) use com;

/// An object let go of at the end.
struct Com(Ptr);
impl Drop for Com { fn drop(&mut self) { if !self.0.is_null() { unsafe { com!(self.0, 2); } } } }

#[repr(C)]
#[derive(Clone, Copy)]
struct Present { w: u32, h: u32, format: u32, count: u32, many: u32, quality: u32, swap: u32, window: Ptr, windowed: i32, depth: i32, depth_format: u32, flags: u32, rate: u32, wait: u32 }
#[repr(C)]
struct Locked { pitch: i32, dots: *mut u8 }

// The order matters: the surfaces go before the device, and the device before what made it.
pub struct Gpu { up: Com, on: Com, size: (u32, u32), /** The picture and what goes over it, with their sizes; then the programs. */ sheets: [(Com, (u32, u32)); 2], made: Vec<Com>, device: Com, _maker: Com, now: Present, /** Pictures are handed to Windows, not copied. */ pub flips: bool, /** When the last picture was ready to be shown. */ pub ready: Instant }
impl Gpu {
    /// For a window `w` x `h` inside. `wait`: each picture waits for the screen.
    pub unsafe fn open(window: Ptr, w: u32, h: u32, wait: bool) -> Option<Gpu> {
        let m = LoadLibraryA(b"d3d9.dll\0".as_ptr());
        let f = if m.is_null() { null() } else { GetProcAddress(m, b"Direct3DCreate9Ex\0".as_ptr()) };
        if f.is_null() { return None; }
        let create: unsafe extern "system" fn(u32, *mut Ptr) -> i32 = std::mem::transmute(f);
        let mut maker = null();
        if create(32, &mut maker) < 0 || maker.is_null() { return None; }
        let maker = Com(maker);
        // The card and the screen that hold the window: their turns are those waited for.
        let at = MonitorFromWindow(window, 2);
        let monitor: unsafe extern "system" fn(Ptr, u32) -> Ptr = std::mem::transmute(*(*(maker.0 as *const *const Ptr)).add(15));
        let which = (0..com!(maker.0, 4) as u32).find(|&k| monitor(maker.0, k) == at).unwrap_or(0);
        // Two pictures that change places with the desktop's, one turn sooner than a copy; Windows Vista only copies.
        let mut now = Present { w, h, format: 22, count: 2, many: 0, quality: 0, swap: 5, window, windowed: 1, depth: 0, depth_format: 0, flags: 0, rate: 0, wait: if wait { 1 } else { 0x8000_0000 } };
        let mut device = null();
        // The usual card; what little is drawn needs nothing of it. It leaves the window and the numbers of the processor alone.
        let make = |now: &mut Present, device: &mut Ptr| com!(maker.0, 20, which => u32, 1 => u32, window => Ptr, 0x20 | 0x800 | 2 => u32, now => *mut Present, null() => Ptr, device => *mut Ptr) >= 0 && !device.is_null();
        if !make(&mut now, &mut device) {
            (now.w, now.h, now.count, now.swap) = (w, h, 1, 1);
            if !make(&mut now, &mut device) { return None; }
        }
        let device = Com(device);
        // One picture ahead at most: the pads answer sooner.
        com!(device.0, 126, 1 => u32);
        let mut made = vec![];
        for (k, code) in MADE.get_or_init(|| programs()).iter().flatten().enumerate() {
            let mut new = null();
            let r = if k == 0 { com!(device.0, 91, code.as_ptr() => *const u8, &mut new => *mut Ptr) } else { com!(device.0, 106, code.as_ptr() => *const u8, &mut new => *mut Ptr) };
            // An old card: all is done without it, as before.
            if r < 0 || new.is_null() { made.clear(); break; }
            made.push(Com(new));
        }
        Some(Gpu { up: Com(null()), on: Com(null()), size: (0, 0), sheets: [(Com(null()), (0, 0)), (Com(null()), (0, 0))], made, device, _maker: maker, flips: now.swap == 5, now, ready: Instant::now() })
    }
    /// The window or the way to wait changed.
    unsafe fn fit(&mut self, w: u32, h: u32, wait: bool) -> bool {
        let wait = if wait { 1 } else { 0x8000_0000 };
        if (self.now.w, self.now.h, self.now.wait) == (w, h, wait) { return true; }
        (self.up, self.on, self.size) = (Com(null()), Com(null()), (0, 0));
        self.sheets = [(Com(null()), (0, 0)), (Com(null()), (0, 0))];
        (self.now.w, self.now.h, self.now.wait) = (w, h, wait);
        com!(self.device.0, 132, &mut self.now => *mut Present, null() => Ptr) >= 0
    }
    /// Whether `turn` knows when that is.
    pub fn tells(&self) -> bool { true }
    /// Until the screen starts another turn.
    pub unsafe fn turn(&self) { com!(self.device.0, 124, 0 => u32); }
    /// The card can finish pictures by itself.
    pub fn able(&self) -> bool { self.made.len() == PROGRAMS.len() }
    /// Gives dots to the card, `k`: the picture or what goes over it.
    unsafe fn sheet(&mut self, k: usize, dots: &[u32], wide: usize) -> bool {
        let size = (wide as u32, (dots.len() / wide) as u32);
        if self.sheets[k].1 != size {
            self.sheets[k] = (Com(null()), (0, 0));
            let mut new = null();
            // One size, written often, with a byte for what is clear.
            if com!(self.device.0, 23, size.0 => u32, size.1 => u32, 1 => u32, 0x200 => u32, 21 => u32, 0 => u32, &mut new => *mut Ptr, null_mut() => *mut c_void) < 0 { return false; }
            self.sheets[k] = (Com(new), size);
        }
        let mut l = Locked { pitch: 0, dots: null_mut() };
        if com!(self.sheets[k].0.0, 19, 0 => u32, &mut l => *mut Locked, null() => Ptr, 0x2000 => u32) < 0 || l.dots.is_null() { return false; }
        for (y, row) in dots.chunks_exact(wide).enumerate() { std::ptr::copy_nonoverlapping(row.as_ptr().cast::<u8>(), l.dots.offset(y as isize * l.pitch as isize), wide * 4); }
        com!(self.sheets[k].0.0, 20, 0 => u32) >= 0
    }
    /// As `show`, for a picture that the card finishes.
    pub unsafe fn finish(&mut self, p: &Raw, place: (i32, i32, i32, i32), (w, h): (u32, u32), times: u32) -> bool {
        if !self.fit(w, h, times > 0) || !self.sheet(0, p.dots, p.wide) { return false; }
        if let Some((dots, wide)) = p.over { if !self.sheet(1, dots, wide) { return false; } }
        let (x, y, dw, dh) = (place.0 as f32, place.1 as f32, place.2 as f32, place.3 as f32);
        // The middle of the dots of the window is half a dot further than their numbers.
        let across = |v: f32| (v - 0.5) / w as f32 * 2.0 - 1.0;
        let down = |v: f32| 1.0 - (v - 0.5) / h as f32 * 2.0;
        let corners = [[across(x), down(y), 0.0, 0.0, 0.0], [across(x + dw), down(y), 0.0, 1.0, 0.0], [across(x), down(y + dh), 0.0, 0.0, 1.0], [across(x + dw), down(y + dh), 0.0, 1.0, 1.0f32]];
        let known = [[p.wide as f32, (p.dots.len() / p.wide) as f32, dw, dh], [p.cells.0 as f32, p.cells.1 as f32, 0.0, 0.0], [p.curve as u8 as f32, 0.0, 0.0, 0.0f32]];
        let program = match p.kind { 3 => 2, crate::filter::GLOW => 3, _ => 1 };
        let d = self.device.0;
        for k in 0..times.max(1) {
            if com!(d, 43, 0 => u32, null() => Ptr, 1 => u32, 0 => u32, 0.0 => f32, 0 => u32) < 0 || com!(d, 41) < 0 { return false; }
            com!(d, 57, 22 => u32, 1 => u32);
            com!(d, 57, 7 => u32, 0 => u32);
            com!(d, 57, 19 => u32, 5 => u32);
            com!(d, 57, 20 => u32, 6 => u32);
            // Smooth between dots, and nothing beyond the edges.
            for (what, how) in [(1, 3), (2, 3), (5, 2), (6, 2)] { com!(d, 69, 0 => u32, what => u32, how => u32); }
            com!(d, 89, 0x102 => u32);
            com!(d, 92, self.made[0].0 => Ptr);
            com!(d, 109, 0 => u32, known.as_ptr().cast() => Ptr, 3 => u32);
            let mut r = 0;
            for n in 0..1 + p.over.is_some() as usize {
                com!(d, 57, 27 => u32, n as u32 => u32);
                com!(d, 65, 0 => u32, self.sheets[n].0.0 => Ptr);
                com!(d, 107, self.made[if n == 0 { program } else { OVER }].0 => Ptr);
                r |= com!(d, 83, 5 => u32, 2 => u32, corners.as_ptr().cast() => Ptr, 20 => u32);
            }
            if com!(d, 42) < 0 || r < 0 { return false; }
            if k == 0 { self.ready = Instant::now(); }
            if com!(d, 17, null() => Ptr, null() => Ptr, null() => Ptr, null() => Ptr) < 0 { return false; }
        }
        true
    }
    /// Shows `dots`, `pw` wide, at `place` (left, top, width, height) of a window `w` x `h`, black around it, during `times` turns
    /// of the screen, or at once when that is 0. False: to be opened again.
    pub unsafe fn show(&mut self, dots: &[u32], pw: usize, place: (i32, i32, i32, i32), (w, h): (u32, u32), times: u32) -> bool {
        if !self.fit(w, h, times > 0) { return false; }
        let size = (pw as u32, (dots.len() / pw) as u32);
        if self.size != size {
            // One in the memory of the PC, one on the card.
            for (s, pool) in [(&mut self.up, 2), (&mut self.on, 0)] {
                *s = Com(null());
                let mut new = null();
                if com!(self.device.0, 36, size.0 => u32, size.1 => u32, 22 => u32, pool => u32, &mut new => *mut Ptr, null_mut() => *mut c_void) < 0 { return false; }
                *s = Com(new);
            }
            self.size = size;
        }
        let mut l = Locked { pitch: 0, dots: null_mut() };
        if com!(self.up.0, 13, &mut l => *mut Locked, null() => Ptr, 0 => u32) < 0 || l.dots.is_null() { return false; }
        for (y, row) in dots.chunks_exact(pw).enumerate() { std::ptr::copy_nonoverlapping(row.as_ptr().cast::<u8>(), l.dots.offset(y as isize * l.pitch as isize), pw * 4); }
        com!(self.up.0, 14);
        if com!(self.device.0, 30, self.up.0 => Ptr, null() => Ptr, self.on.0 => Ptr, null() => Ptr) < 0 { return false; }
        let (x, y, dw, dh) = place;
        let to = [x, y, x + dw, y + dh];
        for k in 0..times.max(1) {
            let mut back = null();
            if com!(self.device.0, 18, 0 => u32, 0 => u32, 0 => u32, &mut back => *mut Ptr) < 0 { return false; }
            let back = Com(back);
            if to != [0, 0, w as i32, h as i32] { com!(self.device.0, 35, back.0 => Ptr, null() => Ptr, 0 => u32); }
            // As it is, or smoothed if the size differs.
            if com!(self.device.0, 34, self.on.0 => Ptr, null() => Ptr, back.0 => Ptr, &to => *const [i32; 4], if (dw as u32, dh as u32) == size { 1 } else { 2 } => u32) < 0 { return false; }
            drop(back);
            if k == 0 { self.ready = Instant::now(); }
            if com!(self.device.0, 17, null() => Ptr, null() => Ptr, null() => Ptr, null() => Ptr) < 0 { return false; }
        }
        true
    }
}

/// How many turns of a screen, `hz` a second as Windows says, make one picture of `rate` a second; 0 when they do not go together.
pub fn turns(hz: u32, rate: f64) -> u32 {
    // 59 stands for 59.94, 119 for 119.88.
    let real = if hz % 60 == 59 { (hz + 1) as f64 / 1.001 } else { hz as f64 };
    (1..=6).find(|&n| (real / n as f64 / rate - 1.0).abs() < 0.015).unwrap_or(0)
}
/// Whether the pictures really follow the screen: some drivers do not wait, or the screen is not what Windows says.
#[derive(Default)]
pub struct Judge { n: u32, sum: f64, bad: u32 }
impl Judge {
    /// `took`: from a picture to the next, for one expected. False once it is clear that it does not work.
    pub fn sees(&mut self, took: f64) -> bool {
        // A pause of Windows says nothing.
        self.sum += took.min(3.0);
        self.n += 1;
        if self.n < 90 { return true; }
        self.bad = if (0.94..1.04).contains(&(self.sum / self.n as f64)) { 0 } else { self.bad + 1 };
        (self.n, self.sum) = (0, 0.0);
        self.bad < 3
    }
}

#[test]
fn screens_and_games_go_together() {
    let (us, eu) = (59.92, 49.70);
    assert_eq!([60, 59, 120, 119, 144, 240, 75, 165, 50, 100, 180, 0].map(|hz| turns(hz, us)), [1, 1, 2, 2, 0, 4, 0, 0, 0, 0, 3, 0]);
    assert_eq!([60, 50, 100, 144, 200, 250].map(|hz| turns(hz, eu)), [0, 1, 2, 0, 4, 5]);
    let run = |f: &dyn Fn(u32) -> f64| { let mut j = Judge::default(); (0..1000).all(|k| j.sees(f(k))) };
    assert!(run(&|k| if k % 200 == 0 { 9.0 } else { 1.0 }) && run(&|k| [0.8, 1.2][k as usize % 2]));
    assert!(!run(&|_| 0.4) && !run(&|_| 1.2));
}

/// Windows makes the programs of the card without a word.
#[cfg(windows)]
#[test]
fn filters_of_the_card() { assert!(unsafe { programs() }.is_some_and(|p| p.len() == PROGRAMS.len() && p.iter().all(|c| c.len() > 100))); }
