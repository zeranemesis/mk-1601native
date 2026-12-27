//! The queue of sounds of Windows (waveOut), over SDL2.
use super::{sdl::{part, Spec, AUDIO}, Ptr};
use std::{collections::VecDeque, ffi::{c_int, c_void}, sync::Mutex};

#[repr(C)]
struct Format { tag: u16, channels: u16, rate: u32 }
#[repr(C)]
struct Header { data: *const u8, len: u32, recorded: u32, user: usize, flags: u32 }
/// In the queue, and done.
const WAITS: u32 = 16; const DONE: u32 = 1;
/// The buffers that wait, and how much of the first one was played.
struct Out { device: u32, queue: Mutex<(VecDeque<usize>, usize)> }

unsafe extern "C" fn fill(user: *mut c_void, to: *mut u8, n: c_int) {
    let to = std::slice::from_raw_parts_mut(to, n as usize);
    let Ok(mut q) = (*user.cast::<Out>()).queue.lock() else { return to.fill(0) };
    let mut at = 0;
    while at < to.len() {
        let Some(&h) = q.0.front() else { to[at..].fill(0); return };
        let h = h as *mut Header;
        let (len, from) = ((*h).len as usize, q.1);
        let k = (len - from).min(to.len() - at);
        to[at..at + k].copy_from_slice(std::slice::from_raw_parts((*h).data.add(from), k));
        at += k;
        q.1 += k;
        if q.1 >= len { q.0.pop_front(); q.1 = 0; let f = &raw mut (*h).flags; f.write_volatile(f.read_volatile() & !WAITS | DONE); }
    }
}
#[no_mangle]
unsafe extern "system" fn waveOutOpen(to: *mut Ptr, _: u32, f: *const Format, _: usize, _: usize, _: u32) -> u32 {
    let Some(s) = part(AUDIO) else { return 2 };
    let out = Box::into_raw(Box::new(Out { device: 0, queue: Mutex::default() }));
    let want = Spec { rate: (*f).rate as c_int, format: 0x8010, channels: (*f).channels as u8, silence: 0, samples: 512, pad: 0, size: 0, fill, user: out.cast() };
    let device = (s.OpenAudioDevice)(std::ptr::null(), 0, &want, std::ptr::null_mut(), 0);
    if device == 0 { drop(Box::from_raw(out)); return 2; }
    (*out).device = device;
    (s.PauseAudioDevice)(device, 0);
    *to = out as Ptr;
    0
}
#[no_mangle] unsafe extern "system" fn waveOutPrepareHeader(_: Ptr, h: *mut Header, _: u32) -> u32 { (*h).flags |= 2; 0 }
#[no_mangle]
unsafe extern "system" fn waveOutWrite(o: Ptr, h: *mut Header, _: u32) -> u32 {
    let Ok(mut q) = (*o.cast::<Out>()).queue.lock() else { return 1 };
    (*h).flags = (*h).flags & !DONE | WAITS;
    if (*h).len == 0 { (*h).flags = (*h).flags & !WAITS | DONE; } else { q.0.push_back(h as usize); }
    0
}
#[no_mangle]
unsafe extern "system" fn waveOutReset(o: Ptr) -> u32 {
    if let Ok(mut q) = (*o.cast::<Out>()).queue.lock() { for h in q.0.drain(..) { let h = h as *mut Header; (*h).flags = (*h).flags & !WAITS | DONE; } q.1 = 0; }
    0
}
#[no_mangle]
unsafe extern "system" fn waveOutClose(o: Ptr) -> u32 {
    let out = o as *mut Out;
    // Comes back once nothing plays any more.
    if let Some(s) = part(AUDIO) { (s.CloseAudioDevice)((*out).device); }
    drop(Box::from_raw(out));
    0
}

#[test]
fn buffers_play_one_after_the_other() {
    unsafe {
        let out = Out { device: 0, queue: Mutex::default() };
        let data: Vec<u8> = (1..=12).collect();
        let mut h = [(0, 8), (8, 4)].map(|(at, len)| Header { data: data.as_ptr().add(at), len, recorded: 0, user: 0, flags: 2 });
        for h in &mut h { waveOutWrite((&raw const out).cast(), h, 32); }
        let mut to = [9; 6];
        fill((&raw const out).cast_mut().cast(), to.as_mut_ptr(), 6);
        assert!(to == [1, 2, 3, 4, 5, 6] && h[0].flags & WAITS != 0);
        fill((&raw const out).cast_mut().cast(), to.as_mut_ptr(), 6);
        assert!(to == [7, 8, 9, 10, 11, 12] && h.iter().all(|h| h.flags & WAITS == 0));
        fill((&raw const out).cast_mut().cast(), to.as_mut_ptr(), 6);
        assert_eq!(to, [0; 6]);
    }
}
