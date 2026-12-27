//! The window, its messages, the mouse, and the plain way to draw, over SDL2.
use super::{keys, sdl::{self, sdl, Event, Mode}, text, Ptr};
use std::{collections::VecDeque, ffi::{CStr, CString}, ptr::null, sync::Mutex};

type Proc = extern "system" fn(Ptr, u32, usize, isize) -> isize;
#[repr(C)]
#[derive(Clone, Copy)]
struct Msg { hwnd: usize, msg: u32, w: usize, l: isize, time: u32, x: i32, y: i32 }
/// `down`: keys and buttons of the mouse held, by the numbers of Windows. `cursor`: what the mouse shows, and the ones made so far.
struct State { queue: VecDeque<Msg>, down: [bool; 256], proc: Option<Proc>, cursor: usize, shown: i32, made: Vec<(usize, usize)> }
static STATE: Mutex<State> = Mutex::new(State { queue: VecDeque::new(), down: [false; 256], proc: None, cursor: usize::MAX, shown: 0, made: vec![] });
fn state() -> std::sync::MutexGuard<'static, State> { STATE.lock().unwrap_or_else(|e| e.into_inner()) }

const FULL: u32 = 0x1001; const OPENGL: u32 = 2; const HIDDEN: u32 = 8;

/// Dots inside a window, which may be more than its size when the desktop makes all larger.
unsafe fn inside(h: Ptr) -> (i32, i32) {
    let (mut w, mut hh) = (0, 0);
    if let Some(s) = sdl() { if (s.GetWindowFlags)(h) & OPENGL != 0 { (s.GL_GetDrawableSize)(h, &mut w, &mut hh); } else { (s.GetWindowSize)(h, &mut w, &mut hh); } }
    (w, hh)
}
/// A place in a window, in dots.
unsafe fn dots(h: Ptr, x: i32, y: i32) -> (i32, i32) {
    let (mut w, mut hh) = (0, 0);
    if let Some(s) = sdl() { (s.GetWindowSize)(h, &mut w, &mut hh); }
    let (dw, dh) = inside(h);
    (x * dw / w.max(1), y * dh / hh.max(1))
}

#[repr(C)]
struct WndClass { style: u32, proc: Proc, more: [i32; 2] }
#[no_mangle]
unsafe extern "system" fn RegisterClassW(c: *const WndClass) -> u16 { state().proc = Some((*c).proc); 1 }
pub unsafe fn open(title: &str, style: u32, w: i32, h: i32) -> Ptr {
    let Some(s) = sdl::part(sdl::VIDEO) else {
        eprintln!("{}", match sdl() { None => "SDL2 est absent : installez libsdl2-2.0-0 (Debian, Ubuntu), SDL2 (Fedora) ou sdl2 (Arch). / SDL2 is missing.".into(), Some(s) => format!("Pas d'ecran / no display: {}", CStr::from_ptr((s.GetError)()).to_string_lossy()) });
        std::process::exit(1);
    };
    // OpenGL 3.3, without what is out of date, two pictures.
    for (what, v) in [(17, 3), (18, 3), (21, 1), (5, 1)] { (s.GL_SetAttribute)(what, v); }
    let name = CString::new(title.replace('\0', "")).unwrap_or_default();
    let (middle, how) = (0x2FFF_0000, 0x20 | 0x2000 | if style & 0x1000_0000 != 0 { 0 } else { HIDDEN });
    let window = (s.CreateWindow)(name.as_ptr(), middle, middle, w, h, how | OPENGL);
    // Without OpenGL, the plain way is left.
    if window.is_null() { (s.CreateWindow)(name.as_ptr(), middle, middle, w, h, how) } else { window }
}
#[no_mangle]
unsafe extern "system" fn CreateWindowExW(_: u32, _: *const u16, title: *const u16, style: u32, _: i32, _: i32, w: i32, h: i32, _: Ptr, _: Ptr, _: Ptr, _: Ptr) -> Ptr {
    // Windows counts the frame of the window in its size.
    open(&text(title), style, w - 16, h - 39)
}
#[no_mangle]
unsafe extern "system" fn CreateWindowExA(_: u32, _: *const u8, _: Ptr, style: u32, _: i32, _: i32, w: i32, h: i32, _: Ptr, _: Ptr, _: Ptr, _: Ptr) -> Ptr { open("", style, w, h) }
#[no_mangle]
unsafe extern "system" fn DestroyWindow(h: Ptr) -> i32 { if let Some(s) = sdl() { (s.DestroyWindow)(h); } 1 }
#[no_mangle]
unsafe extern "system" fn ShowWindow(h: Ptr, _: i32) -> i32 { if let Some(s) = sdl() { (s.ShowWindow)(h); } 1 }
#[no_mangle] extern "system" fn DefWindowProcW(_: Ptr, _: u32, _: usize, _: isize) -> isize { 0 }
#[no_mangle] extern "system" fn PostQuitMessage(_: i32) { state().queue.push_back(Msg { hwnd: 0, msg: 0x12, w: 0, l: 0, time: 0, x: 0, y: 0 }); }
#[no_mangle] extern "system" fn DispatchMessageW(_: Ptr) -> isize { 0 }
#[no_mangle] extern "system" fn TranslateMessage(_: Ptr) -> i32 { 1 }
#[no_mangle] extern "system" fn SetProcessDPIAware() -> i32 { 1 }

/// What SDL says, as messages of Windows.
unsafe fn hear(e: &Event, h: Ptr) {
    let long = |at: usize| e.long(at);
    let spot = |x: i32, y: i32| { let (x, y) = dots(h, x, y); ((y as u32) << 16 | x as u32 & 0xFFFF) as isize };
    // Asked before the state is taken.
    let l = match e.kind() { 0x400 | 0x401 => spot(long(20), long(24)), _ => 0 };
    let mut s = state();
    let mut say = |msg: u32, w: usize, l: isize| s.queue.push_back(Msg { hwnd: h as usize, msg, w, l, time: long(4) as u32, x: 0, y: 0 });
    match e.kind() {
        0x100 => say(0x12, 0, 0),
        // The window: closed, or no longer the one that hears the keyboard.
        0x200 => match e.0[12] { 14 => say(0x12, 0, 0), 13 => s.down = [false; 256], _ => {} },
        kind @ (0x300 | 0x301) => {
            let (place, key, on) = (long(16), long(20), kind == 0x300);
            let (k, side) = (keys::windows(place, key), keys::side(place));
            if k == 0 { return; }
            let alt = e.0[24..26] != [0, 0] && u16::from_ne_bytes([e.0[24], e.0[25]]) & 0x100 != 0;
            if on { say(if alt { 0x104 } else { 0x100 }, k as usize, 1 | (e.0[13] != 0) as isize * (1 << 30)); }
            s.down[k as usize] = on;
            if side != 0 { s.down[side as usize] = on; }
        }
        0x303 => { let t = &e.0[12..44]; for c in String::from_utf8_lossy(&t[..t.iter().position(|&b| b == 0).unwrap_or(32)]).chars() { say(0x102, c as usize, 1); } }
        0x400 => say(0x200, 0, l),
        kind @ (0x401 | 0x402) => {
            let on = kind == 0x401;
            // Left, middle, right: 1, 4 and 2 for Windows.
            let k = match e.0[16] { 1 => 1, 2 => 4, 3 => 2, _ => return };
            if on { if let Some(m) = match k { 1 => Some(0x201), 2 => Some(0x204), _ => None } { say(m, 0, l); } }
            s.down[k] = on;
        }
        0x403 => { let turn = long(20); if turn != 0 { say(0x20A, ((turn.signum() * 120) as i16 as u16 as usize) << 16, 0); } }
        _ => {}
    }
}
#[no_mangle]
unsafe extern "system" fn PeekMessageW(m: *mut Msg, _: Ptr, _: u32, _: u32, _: u32) -> i32 {
    if let Some(m0) = state().queue.pop_front() { *m = m0; return 1; }
    let Some(s) = sdl() else { return 0 };
    let mut e = Event([0; 56]);
    let mut any = false;
    while (s.PollEvent)(&mut e) != 0 { let h = (s.GetKeyboardFocus)(); hear(&e, if h.is_null() { last() } else { h }); any = true; }
    // WM_SETCURSOR, for the windows that choose at each move.
    let proc = state().proc;
    if let Some(p) = proc { p(null(), 0x20, 0, 1); }
    if !any { return 0; }
    match state().queue.pop_front() { Some(m0) => { *m = m0; 1 } None => 0 }
}
/// The window that was asked its size last: there is one at a time.
static LAST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn last() -> Ptr { LAST.load(std::sync::atomic::Ordering::Relaxed) as Ptr }

#[no_mangle]
extern "system" fn GetAsyncKeyState(k: i32) -> i16 { if state().down.get(k as usize) == Some(&true) { i16::MIN } else { 0 } }
#[no_mangle]
unsafe extern "system" fn GetForegroundWindow() -> Ptr { sdl().map_or(null(), |s| (s.GetKeyboardFocus)()) }

#[no_mangle]
unsafe extern "system" fn GetClientRect(h: Ptr, r: *mut [i32; 4]) -> i32 {
    LAST.store(h as usize, std::sync::atomic::Ordering::Relaxed);
    let (w, hh) = inside(h);
    *r = [0, 0, w, hh];
    1
}
#[no_mangle]
unsafe extern "system" fn GetWindowRect(h: Ptr, r: *mut [i32; 4]) -> i32 {
    let (mut x, mut y, mut w, mut hh) = (0, 0, 0, 0);
    if let Some(s) = sdl() { (s.GetWindowPosition)(h, &mut x, &mut y); (s.GetWindowSize)(h, &mut w, &mut hh); }
    *r = [x, y, x + w, y + hh];
    1
}
#[no_mangle] extern "system" fn GetWindowLongW(_: Ptr, _: i32) -> i32 { 0x1000_0000 }
/// A window without a frame covers the screen; SDL gives it back its place afterwards.
#[no_mangle]
unsafe extern "system" fn SetWindowLongW(h: Ptr, what: i32, v: i32) -> i32 {
    if let (-16, Some(s)) = (what, sdl()) { (s.SetWindowFullscreen)(h, if v & 0x00C0_0000 == 0 { FULL } else { 0 }); }
    0
}
#[no_mangle] extern "system" fn SetWindowPos(_: Ptr, _: Ptr, _: i32, _: i32, _: i32, _: i32, _: u32) -> i32 { 1 }

/// A screen: its number, from 1 up.
#[no_mangle]
unsafe extern "system" fn MonitorFromWindow(h: Ptr, _: u32) -> Ptr { (sdl().map_or(0, |s| (s.GetWindowDisplayIndex)(h)).max(0) + 1) as usize as Ptr }
#[repr(C)]
struct Monitor { size: u32, full: [i32; 4], work: [i32; 4], flags: u32, name: [u16; 32] }
#[no_mangle]
unsafe extern "system" fn GetMonitorInfoW(m: Ptr, i: *mut Monitor) -> i32 {
    let mut r = [0; 4];
    if let Some(s) = sdl() { (s.GetDisplayBounds)(m as i32 - 1, &mut r); }
    let full = [r[0], r[1], r[0] + r[2], r[1] + r[3]];
    ((*i).full, (*i).work) = (full, full);
    // The name stands for the screen in the next function; not everybody has room for it.
    if (*i).size as usize >= size_of::<Monitor>() { (*i).name = [0; 32]; (*i).name[0] = m as u16; }
    1
}
/// Only the rate, at its place in DEVMODEW.
#[no_mangle]
unsafe extern "system" fn EnumDisplaySettingsW(name: *const u16, _: u32, to: *mut u8) -> i32 {
    let mut m = Mode { format: 0, w: 0, h: 0, rate: 0, more: null() };
    let Some(s) = sdl() else { return 0 };
    if (s.GetCurrentDisplayMode)((*name).max(1) as i32 - 1, &mut m) != 0 { return 0; }
    to.add(184).cast::<u32>().write_unaligned(m.rate.max(0) as u32);
    1
}

// The mouse is always given from the corner of the window.
#[no_mangle]
unsafe extern "system" fn GetCursorPos(p: *mut [i32; 2]) -> i32 {
    let (mut x, mut y) = (0, 0);
    if let Some(s) = sdl() { (s.GetMouseState)(&mut x, &mut y); }
    let (x, y) = dots(last(), x, y);
    *p = [x, y];
    1
}
#[no_mangle] extern "system" fn ScreenToClient(_: Ptr, _: *mut [i32; 2]) -> i32 { 1 }
#[no_mangle] extern "system" fn ClientToScreen(_: Ptr, _: *mut [i32; 2]) -> i32 { 1 }
#[no_mangle]
unsafe extern "system" fn SetCursorPos(x: i32, y: i32) -> i32 {
    let Some(s) = sdl() else { return 0 };
    let (mut w, mut h) = (0, 0);
    (s.GetWindowSize)(last(), &mut w, &mut h);
    let (dw, dh) = inside(last());
    (s.WarpMouseInWindow)(last(), x * w / dw.max(1), y * h / dh.max(1));
    1
}
#[no_mangle]
unsafe extern "system" fn ShowCursor(on: i32) -> i32 {
    let n = { let mut s = state(); s.shown += if on != 0 { 1 } else { -1 }; s.shown };
    if let Some(s) = sdl() { (s.ShowCursor)((n >= 0) as i32); }
    n
}
#[no_mangle] extern "system" fn LoadCursorW(_: Ptr, n: Ptr) -> Ptr { n }
#[no_mangle]
unsafe extern "system" fn SetCursor(c: Ptr) -> Ptr {
    let (Some(s), mut st) = (sdl(), state()) else { return null() };
    let old = std::mem::replace(&mut st.cursor, c as usize);
    if old == c as usize { return c; }
    if !c.is_null() {
        // An arrow, or a cross.
        let made = match st.made.iter().find(|m| m.0 == c as usize) { Some(m) => m.1, None => { let new = (s.CreateSystemCursor)(if c as usize == 32515 { 3 } else { 0 }) as usize; st.made.push((c as usize, new)); new } };
        (s.SetCursor)(made as Ptr);
    }
    (s.ShowCursor)((!c.is_null() && st.shown >= 0) as i32);
    old as Ptr
}
#[no_mangle]
unsafe extern "system" fn SetClassLongPtrW(_: Ptr, what: i32, v: Ptr) -> Ptr { if what == -12 { SetCursor(v) } else { null() } }

#[no_mangle]
unsafe extern "system" fn MessageBoxW(_: Ptr, words: *const u16, title: *const u16, _: u32) -> i32 {
    let (words, title) = (text(words), text(title));
    eprintln!("{title}: {words}");
    let c = |t: String| CString::new(t).unwrap_or_default();
    if let Some(s) = sdl::part(sdl::VIDEO) { (s.ShowSimpleMessageBox)(0x20, c(title).as_ptr(), c(words).as_ptr(), null()); }
    1
}

// ---- The plain way to draw, for a PC without OpenGL 3.3 ----
#[no_mangle] extern "system" fn GetDC(h: Ptr) -> Ptr { h }
#[no_mangle]
unsafe extern "system" fn ReleaseDC(h: Ptr, _: Ptr) -> i32 { if let Some(s) = sdl() { (s.UpdateWindowSurface)(h); } 1 }
#[no_mangle] extern "system" fn SetStretchBltMode(_: Ptr, _: i32) -> i32 { 3 }
#[no_mangle] extern "system" fn GetStockObject(_: i32) -> Ptr { null() }
/// A row of the window, cut to it.
unsafe fn rows(h: Ptr, x: i32, y: i32, w: i32, hh: i32, mut f: impl FnMut(i32, i32, &mut [u32])) {
    let Some(s) = sdl() else { return };
    let to = (s.GetWindowSurface)(h);
    if to.is_null() || (*to).dots.is_null() { return; }
    let (left, right) = (x.max(0), (x + w).min((*to).w));
    if left >= right { return; }
    for v in y.max(0)..(y + hh).min((*to).h) { f(left - x, v - y, std::slice::from_raw_parts_mut((*to).dots.offset(v as isize * (*to).pitch as isize).cast::<u32>().add(left as usize), (right - left) as usize)); }
}
#[no_mangle]
unsafe extern "system" fn PatBlt(dc: Ptr, x: i32, y: i32, w: i32, h: i32, _: u32) -> i32 { rows(dc, x, y, w, h, |_, _, row| row.fill(0)); 1 }
/// Whole pictures only, from the top.
#[no_mangle]
unsafe extern "system" fn StretchDIBits(dc: Ptr, x: i32, y: i32, w: i32, h: i32, _: i32, _: i32, sw: i32, sh: i32, bits: *const u32, _: Ptr, _: u32, _: u32) -> i32 {
    if w <= 0 || h <= 0 { return 0; }
    let from = std::slice::from_raw_parts(bits, sw as usize * sh as usize);
    rows(dc, x, y, w, h, |left, v, row| {
        let line = &from[(v as i64 * sh as i64 / h as i64) as usize * sw as usize..][..sw as usize];
        for (k, o) in row.iter_mut().enumerate() { *o = line[((left as i64 + k as i64) * sw as i64 / w as i64) as usize]; }
    });
    sh
}
