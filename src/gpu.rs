//! The picture given to the graphics card, which shows it exactly when the screen starts again: no tearing, no uneven steps.
//! Direct3D 9, there since Windows Vista and on every PC. When it fails, whoever asks draws as before.
use std::{ffi::c_void, ptr::{null, null_mut}};

type Ptr = *const c_void;
#[link(name = "kernel32")]
extern "system" { fn LoadLibraryA(name: *const u8) -> Ptr; fn GetProcAddress(m: Ptr, name: *const u8) -> Ptr; }

/// Calls function `n` of a COM object.
macro_rules! com { ($o:expr, $n:literal $(, $a:expr => $t:ty)*) => {{ let o: Ptr = $o; let f: unsafe extern "system" fn(Ptr $(, $t)*) -> i32 = std::mem::transmute(*(*(o as *const *const Ptr)).add($n)); f(o $(, $a)*) }} }

/// An object let go of at the end.
struct Com(Ptr);
impl Drop for Com { fn drop(&mut self) { if !self.0.is_null() { unsafe { com!(self.0, 2); } } } }

#[repr(C)]
#[derive(Clone, Copy)]
struct Present { w: u32, h: u32, format: u32, count: u32, many: u32, quality: u32, swap: u32, window: Ptr, windowed: i32, depth: i32, depth_format: u32, flags: u32, rate: u32, wait: u32 }
#[repr(C)]
struct Locked { pitch: i32, dots: *mut u8 }

// The order matters: the surfaces go before the device, and the device before what made it.
pub struct Gpu { up: Com, on: Com, size: (u32, u32), device: Com, _maker: Com, now: Present }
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
        let mut now = Present { w, h, format: 22, count: 1, many: 0, quality: 0, swap: 1, window, windowed: 1, depth: 0, depth_format: 0, flags: 0, rate: 0, wait: if wait { 1 } else { 0x8000_0000 } };
        let mut device = null();
        // The usual card; what little is drawn needs nothing of it. It leaves the window and the numbers of the processor alone.
        if com!(maker.0, 20, 0 => u32, 1 => u32, window => Ptr, 0x20 | 0x800 | 2 => u32, &mut now => *mut Present, null() => Ptr, &mut device => *mut Ptr) < 0 || device.is_null() { return None; }
        let device = Com(device);
        // One picture ahead at most: the pads answer sooner.
        com!(device.0, 126, 1 => u32);
        Some(Gpu { up: Com(null()), on: Com(null()), size: (0, 0), device, _maker: maker, now })
    }
    /// The window or the way to wait changed.
    unsafe fn fit(&mut self, w: u32, h: u32, wait: bool) -> bool {
        let wait = if wait { 1 } else { 0x8000_0000 };
        if (self.now.w, self.now.h, self.now.wait) == (w, h, wait) { return true; }
        (self.up, self.on, self.size) = (Com(null()), Com(null()), (0, 0));
        (self.now.w, self.now.h, self.now.wait) = (w, h, wait);
        com!(self.device.0, 132, &mut self.now => *mut Present, null() => Ptr) >= 0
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
        for _ in 0..times.max(1) {
            let mut back = null();
            if com!(self.device.0, 18, 0 => u32, 0 => u32, 0 => u32, &mut back => *mut Ptr) < 0 { return false; }
            let back = Com(back);
            if to != [0, 0, w as i32, h as i32] { com!(self.device.0, 35, back.0 => Ptr, null() => Ptr, 0 => u32); }
            // As it is, or smoothed if the size differs.
            if com!(self.device.0, 34, self.on.0 => Ptr, null() => Ptr, back.0 => Ptr, &to => *const [i32; 4], if (dw as u32, dh as u32) == size { 1 } else { 2 } => u32) < 0 { return false; }
            drop(back);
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
