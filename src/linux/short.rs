//! Sound with little delay, over SDL2: what `audio.rs` does on Windows, in the same way.
use crate::linux::sdl::{part, Spec, AUDIO};
use std::{collections::VecDeque, ffi::{c_int, c_void}, sync::Mutex};

/// Samples kept waiting once a picture was given, as in `audio.rs`: what SDL takes at once is counted too.
/// For 48000 samples a second; fewer when there are fewer.
const AIM: u32 = 1500; const MORE: u32 = 300; const MOST: u32 = 3300; const ONE: u32 = 800; const AT_ONCE: u16 = 256;
type Queue = Mutex<VecDeque<[i16; 2]>>;
pub struct Short { device: u32, queue: Box<Queue>, rate: u32, aim: u32, idle: bool, full: bool }

unsafe extern "C" fn fill(user: *mut c_void, to: *mut u8, n: c_int) {
    let to = std::slice::from_raw_parts_mut(to.cast::<[i16; 2]>(), n as usize / 4);
    let mut q = (*user.cast::<Queue>()).lock().unwrap_or_else(|e| e.into_inner());
    for o in to { *o = q.pop_front().unwrap_or_default(); }
}

impl Short {
    pub unsafe fn open(rate: u32) -> Option<Short> {
        let s = part(AUDIO)?;
        let queue: Box<Queue> = Box::default();
        let want = Spec { rate: rate as c_int, format: 0x8010, channels: 2, silence: 0, samples: AT_ONCE, pad: 0, size: 0, fill, user: (&raw const *queue).cast_mut().cast() };
        let device = (s.OpenAudioDevice)(std::ptr::null(), 0, &want, std::ptr::null_mut(), 0);
        if device == 0 { return None; }
        let s = (Short { device, queue, rate, aim: AIM, idle: true, full: false }, s);
        s.0.give((0..s.0.of(AIM - ONE)).map(|_| [0; 2]));
        (s.1.PauseAudioDevice)(device, 0);
        Some(s.0)
    }
    fn of(&self, n: u32) -> u32 { n * self.rate / 48000 }
    fn waiting(&self) -> u32 { self.queue.lock().map_or(0, |q| q.len() as u32) }
    fn give(&self, all: impl Iterator<Item = [i16; 2]>) { if let Ok(mut q) = self.queue.lock() { q.extend(all); } }
    /// The game stopped on purpose: what runs dry then says nothing of the PC.
    pub fn rest(&mut self) { self.idle = true; }
    /// False once the output is gone: to be opened again. Another one that is preferred is followed by the desktop itself.
    pub unsafe fn play(&mut self, pcm: &[[i16; 2]], volume: u8) -> bool {
        if part(AUDIO).is_none_or(|s| (s.GetAudioDeviceStatus)(self.device) != 1) { return false; }
        let mut left = self.waiting();
        // Nothing left playing: some silence ahead, so that small delays stay inaudible.
        if left == 0 {
            if !self.idle { self.aim = (self.aim + MORE).min(MOST); }
            left = self.of(self.aim - ONE);
            self.give((0..left).map(|_| [0; 2]));
        }
        self.idle = false;
        // Far too much waits: one clean cut, rather than a late sound or many small cuts.
        self.full = left > self.of(if self.full { self.aim - 600 } else { self.aim + 1000 });
        if !self.full { self.give(pcm.iter().map(|s| s.map(|s| (s as i32 * volume as i32 / 10) as i16))); }
        true
    }
    /// From -1, nearly nothing waits, to 1, too much does.
    pub unsafe fn ahead(&self) -> f64 { ((self.waiting() as f64 - self.of(self.aim) as f64) / self.of(600) as f64).clamp(-1.0, 1.0) }
}
/// SDL must let go of the queue before it is freed.
impl Drop for Short { fn drop(&mut self) { if let Some(s) = part(AUDIO) { unsafe { (s.CloseAudioDevice)(self.device); } } } }
