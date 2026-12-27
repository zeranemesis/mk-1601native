//! Sound with little delay, straight to the mixer of Windows (WASAPI). When it cannot be had, `win.rs` uses the older way.
use crate::gpu::com;
use std::{ffi::c_void, ptr::null, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Weak}, time::Duration};

type Ptr = *const c_void;
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
static MAKER: Guid = Guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
static LIST: Guid = Guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
static CLIENT: Guid = Guid(0x1CB9AD4C, 0xDBFA, 0x4C32, [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2]);
static OUTPUT: Guid = Guid(0xF294ACFC, 0x3146, 0x4483, [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2]);
#[repr(C)]
struct Format { tag: u16, channels: u16, rate: u32, bytes: u32, align: u16, bits: u16, extra: u16 }

#[cfg_attr(windows, link(name = "ole32"))]
extern "system" {
    fn CoInitializeEx(p: Ptr, how: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: Ptr, place: u32, id: *const Guid, out: *mut Ptr) -> i32;
    fn CoTaskMemFree(p: Ptr);
}

/// An object let go of at the end.
struct Com(Ptr);
impl Drop for Com { fn drop(&mut self) { if !self.0.is_null() { unsafe { com!(self.0, 2); } } } }

/// Samples kept waiting once a picture was given: that one, and enough for a late one. More on a PC that proves uneven.
const AIM: u32 = 1500; const MORE: u32 = 300; const MOST: u32 = 3300;
/// `other`: Windows prefers another output now.
pub struct Short { out: Com, client: Com, other: Arc<AtomicBool>, room: u32, aim: u32, idle: bool, full: bool }

unsafe fn outputs() -> Option<Com> { let mut l = null(); if CoCreateInstance(&MAKER, null(), 1, &LIST, &mut l) < 0 || l.is_null() { None } else { Some(Com(l)) } }
/// Headphones come and go: looks now and then at the output Windows prefers, away from the game, which may not wait for the answer.
fn watch(name: Vec<u16>, other: Weak<AtomicBool>) {
    unsafe { CoInitializeEx(null(), 0); }
    loop {
        std::thread::sleep(Duration::from_millis(1500));
        // The sound was closed.
        let Some(other) = other.upgrade() else { return };
        if unsafe { outputs().and_then(|l| usual(&l)) }.is_none_or(|u| u.1 != name) { other.store(true, Relaxed); return; }
    }
}

/// The output Windows prefers, and its name.
unsafe fn usual(list: &Com) -> Option<(Com, Vec<u16>)> {
    let mut d = null();
    if com!(list.0, 4, 0 => u32, 0 => u32, &mut d => *mut Ptr) < 0 || d.is_null() { return None; }
    let d = Com(d);
    let mut id: *const u16 = null();
    if com!(d.0, 5, &mut id => *mut *const u16) < 0 || id.is_null() { return None; }
    let name = (0..).map(|k| *id.add(k)).take_while(|&c| c != 0).collect();
    CoTaskMemFree(id.cast());
    Some((d, name))
}

impl Short {
    pub unsafe fn open(rate: u32) -> Option<Short> {
        CoInitializeEx(null(), 0);
        let (device, name) = usual(&outputs()?)?;
        let mut client = null();
        if com!(device.0, 3, &CLIENT => *const Guid, 1 => u32, null() => Ptr, &mut client => *mut Ptr) < 0 || client.is_null() { return None; }
        let client = Com(client);
        let f = Format { tag: 1, channels: 2, rate, bytes: rate * 4, align: 4, bits: 16, extra: 0 };
        // Shared with the other programs, converted by Windows; a tenth of a second at most, in tenths of microseconds.
        if com!(client.0, 3, 0 => u32, 0x8800_0000 => u32, 1_000_000 => i64, 0 => i64, &f => *const Format, null() => Ptr) < 0 { return None; }
        let (mut room, mut out) = (0, null());
        if com!(client.0, 4, &mut room => *mut u32) < 0 || room < MOST + 1000 || com!(client.0, 14, &OUTPUT => *const Guid, &mut out => *mut Ptr) < 0 || out.is_null() { return None; }
        let s = Short { out: Com(out), client, other: Arc::default(), room, aim: AIM, idle: true, full: false };
        s.give(AIM - 800, |_| [0; 2]);
        if com!(s.client.0, 10) < 0 { return None; }
        let other = Arc::downgrade(&s.other);
        std::thread::spawn(move || watch(name, other));
        Some(s)
    }
    unsafe fn waiting(&self) -> Option<u32> { let mut n = 0; if com!(self.client.0, 6, &mut n => *mut u32) < 0 { None } else { Some(n) } }
    unsafe fn give(&self, n: u32, f: impl Fn(usize) -> [i16; 2]) -> bool {
        let mut to: *mut [i16; 2] = std::ptr::null_mut();
        if n == 0 { return true; }
        if com!(self.out.0, 3, n => u32, &mut to => *mut *mut [i16; 2]) < 0 || to.is_null() { return false; }
        for k in 0..n as usize { to.add(k).write_unaligned(f(k)); }
        com!(self.out.0, 4, n => u32, 0 => u32) >= 0
    }
    /// The game stopped on purpose: what runs dry then says nothing of the PC.
    pub fn rest(&mut self) { self.idle = true; }
    /// False once the output is gone, or another one is preferred: to be opened again.
    pub unsafe fn play(&mut self, pcm: &[[i16; 2]], volume: u8) -> bool {
        if self.other.load(Relaxed) { return false; }
        let Some(mut left) = self.waiting() else { return false };
        // Nothing left playing: some silence ahead, so that small delays stay inaudible.
        if left == 0 {
            if !self.idle { self.aim = (self.aim + MORE).min(MOST); }
            if !self.give(self.aim - 800, |_| [0; 2]) { return false; }
            left = self.aim - 800;
        }
        self.idle = false;
        // Far too much waits, as when the output slept: one clean cut, rather than a late sound or many small cuts.
        self.full = left > if self.full { self.aim - 600 } else { self.aim + 1000 };
        if self.full { return true; }
        let n = (pcm.len() as u32).min(self.room.saturating_sub(left));
        self.give(n, |k| pcm[k].map(|s| (s as i32 * volume as i32 / 10) as i16))
    }
    /// From -1, nearly nothing waits, to 1, too much does.
    pub unsafe fn ahead(&self) -> f64 { self.waiting().map_or(0.0, |n| ((n as f64 - self.aim as f64) / 600.0).clamp(-1.0, 1.0)) }
}
