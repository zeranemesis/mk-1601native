//! Minimal Win32 front end: no dependency, and nothing written to the disk but settings, saved games and states.
use crate::{art::Art, cheats::Cheats, crash, console::{Console, Look, Rewind}, filter::{Filter, Source}, gpu::{self, Gpu}, lang::{self, say, tr}, mods, net::{self, Ra}, ui::{self, Choice, Config, Game, Input, Launcher, Order, Pause, Screen}, zip::{Entry, Library}};
use std::{sync::mpsc::{channel, Receiver}, ffi::c_void, io::Write as _, mem::size_of, path::{Path, PathBuf}, ptr::null, time::{Duration, Instant}};

const RATE: u32 = 48000;
/// Most samples in a picture of the console, at the rate of the sound card.
const ROOM: usize = crate::sound::ROOM;

type Ptr = *const c_void;
#[repr(C)]
struct WndClass { style: u32, proc: extern "system" fn(Ptr, u32, usize, isize) -> isize, cls: i32, wnd: i32, inst: Ptr, icon: Ptr, cursor: Ptr, brush: Ptr, menu: *const u16, name: *const u16 }
#[repr(C)]
#[derive(Clone, Copy)]
struct Msg { hwnd: Ptr, msg: u32, w: usize, l: isize, time: u32, x: i32, y: i32 }
#[repr(C)]
struct Dib { size: u32, w: i32, h: i32, planes: u16, bits: u16, comp: u32, image: u32, xp: i32, yp: i32, used: u32, important: u32 }

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WndClass) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Ptr, menu: Ptr, inst: Ptr, p: Ptr) -> Ptr;
    fn DefWindowProcW(h: Ptr, m: u32, w: usize, l: isize) -> isize;
    fn PostQuitMessage(c: i32);
    fn PeekMessageW(m: *mut Msg, h: Ptr, a: u32, b: u32, r: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn TranslateMessage(m: *const Msg) -> i32;
    fn DestroyWindow(h: Ptr) -> i32;
    fn SetWindowLongW(h: Ptr, i: i32, v: i32) -> i32;
    fn SetWindowPos(h: Ptr, after: Ptr, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetWindowRect(h: Ptr, r: *mut [i32; 4]) -> i32;
    fn MonitorFromWindow(h: Ptr, flags: u32) -> Ptr;
    fn GetMonitorInfoW(m: Ptr, i: *mut Monitor) -> i32;
    fn EnumDisplaySettingsW(name: *const u16, which: u32, m: *mut Mode) -> i32;
    fn GetClientRect(h: Ptr, r: *mut [i32; 4]) -> i32;
    fn GetDC(h: Ptr) -> Ptr;
    fn ReleaseDC(h: Ptr, dc: Ptr) -> i32;
    fn GetAsyncKeyState(k: i32) -> i16;
    fn GetForegroundWindow() -> Ptr;
    fn GetCursorPos(p: *mut [i32; 2]) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn ScreenToClient(h: Ptr, p: *mut [i32; 2]) -> i32;
    fn ClientToScreen(h: Ptr, p: *mut [i32; 2]) -> i32;
    fn ShowCursor(on: i32) -> i32;
    fn SetClassLongPtrW(h: Ptr, i: i32, v: Ptr) -> usize;
    fn LoadCursorW(i: Ptr, n: Ptr) -> Ptr;
    fn SetProcessDPIAware() -> i32;
    fn MessageBoxW(h: Ptr, text: *const u16, title: *const u16, kind: u32) -> i32;
    fn MapVirtualKeyW(code: u32, how: u32) -> u32;
}
#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(dc: Ptr, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: Ptr, info: *const Dib, usage: u32, rop: u32) -> i32;
    fn SetStretchBltMode(dc: Ptr, m: i32) -> i32;
    fn PatBlt(dc: Ptr, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
}
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn joyGetPosEx(id: u32, s: *mut Stick) -> u32;
    fn waveOutOpen(h: *mut Ptr, dev: u32, f: *const WaveFormat, cb: usize, inst: usize, flags: u32) -> u32;
    fn waveOutPrepareHeader(h: Ptr, b: *mut WaveHdr, size: u32) -> u32;
    fn waveOutReset(h: Ptr) -> u32;
    fn waveOutClose(h: Ptr) -> u32;
    fn waveOutWrite(h: Ptr, b: *mut WaveHdr, size: u32) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryA(name: *const u8) -> Ptr;
    fn GetProcAddress(m: Ptr, name: *const u8) -> Ptr;
}
#[repr(C)]
struct Monitor { size: u32, full: [i32; 4], work: [i32; 4], flags: u32, name: [u16; 32] }
/// How a screen is set; only its rate is read.
#[repr(C)]
struct Mode { name: [u16; 32], version: [u16; 2], size: u16, extra: u16, other: [u32; 28], rate: u32, end: [u32; 8] }
const _: () = assert!(size_of::<Mode>() == 220 && size_of::<Monitor>() == 104);

#[repr(C)]
struct WaveFormat { tag: u16, channels: u16, rate: u32, bytes: u32, align: u16, bits: u16, extra: u16 }
#[repr(C)]
struct WaveHdr { data: *const [i16; 2], len: u32, recorded: u32, user: usize, flags: u32, loops: u32, next: Ptr, reserved: usize }

const BUFFERS: usize = 8;
/// Sound queue; stays silent when the PC has no output.
struct Sound { out: Ptr, hdr: Box<[WaveHdr; BUFFERS]>, pcm: Box<[[[i16; 2]; ROOM]; BUFFERS]>, turn: usize }

impl Sound {
    unsafe fn open() -> Sound {
        let pcm = Box::new([[[0; 2]; ROOM]; BUFFERS]);
        let hdr = Box::new(std::array::from_fn(|i| WaveHdr { data: pcm[i].as_ptr(), len: (ROOM * 4) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: null(), reserved: 0 }));
        let mut s = Sound { out: null(), hdr, pcm, turn: 0 };
        let f = WaveFormat { tag: 1, channels: 2, rate: RATE, bytes: RATE * 4, align: 4, bits: 16, extra: 0 };
        if waveOutOpen(&mut s.out, u32::MAX, &f, 0, 0, 0) != 0 { s.out = null(); return s; }
        for h in s.hdr.iter_mut() { waveOutPrepareHeader(s.out, h, size_of::<WaveHdr>() as u32); }
        s
    }
    /// Buffers that wait or play: the driver changes the flags on its side.
    unsafe fn queued(&self) -> usize { self.hdr.iter().filter(|h| std::ptr::read_volatile(&h.flags) & 16 != 0).count() }
    unsafe fn play(&mut self, pcm: &[[i16; 2]], volume: u8) {
        if self.out.is_null() || pcm.is_empty() { return; }
        // Nothing left playing: put some silence ahead so that small delays stay inaudible.
        let silence = if self.queued() == 0 { 2 } else { 0 };
        for k in 0..=silence {
            let i = self.turn;
            if std::ptr::read_volatile(&self.hdr[i].flags) & 16 != 0 { return; }
            if k < silence { self.pcm[i] = [[0; 2]; ROOM]; } else { for (o, s) in self.pcm[i].iter_mut().zip(pcm) { *o = s.map(|s| (s as i32 * volume as i32 / 10) as i16); } }
            self.hdr[i].len = pcm.len().min(ROOM) as u32 * 4;
            waveOutWrite(self.out, &mut self.hdr[i], size_of::<WaveHdr>() as u32);
            self.turn = (i + 1) % BUFFERS;
        }
    }
}

/// The driver must let go of the buffers before they are freed.
impl Drop for Sound { fn drop(&mut self) { if !self.out.is_null() { unsafe { waveOutReset(self.out); waveOutClose(self.out); } } } }

#[repr(C)]
#[derive(Default)]
struct PadState { packet: u32, buttons: u16, triggers: [u8; 2], lx: i16, ly: i16, rx: i16, ry: i16 }
/// Any other controller, as Windows has always seen them.
#[repr(C)]
#[derive(Default)]
struct Stick { size: u32, flags: u32, x: u32, y: u32, z: u32, r: u32, u: u32, v: u32, buttons: u32, number: u32, hat: u32, spare: [u32; 2] }
use crate::ports::{Plug, Pointer};
use crate::md::{A, B, C, X, Y, Z, START, MODE, RIGHT, LEFT, UP, DOWN};
type ReadPad = unsafe extern "system" fn(u32, *mut PadState) -> u32;
/// Four pads at most, the first ones that answer: Xbox-compatible ones, looked up at run time so that the program starts
/// without the DLL, or else any other kind. `now`, `pull`: buttons of each, triggers of either.
/// shortcut: an Xbox pad and one of another kind do not work together, as Windows shows the first ones twice; tell them apart if someone needs both.
struct Pad { read: Option<ReadPad>, wait: [u32; 8], now: [u16; 4], /** How many answer. */ count: usize, pull: [bool; 2] }

impl Pad {
    unsafe fn open() -> Pad {
        let m = LoadLibraryA(b"xinput9_1_0.dll\0".as_ptr());
        let f = if m.is_null() { null() } else { GetProcAddress(m, b"XInputGetState\0".as_ptr()) };
        Pad { read: if f.is_null() { None } else { Some(std::mem::transmute::<Ptr, ReadPad>(f)) }, wait: [0; 8], now: [0; 4], count: 0, pull: [false; 2] }
    }
    /// Once for each picture.
    unsafe fn poll(&mut self) {
        (self.now, self.pull, self.count) = ([0; 4], [false; 2], 0);
        let to = |list: &[(u32, u16)], down: u32| list.iter().fold(0, |s, &(bit, b)| if down & bit != 0 { s | b } else { s });
        for id in 0..8 {
            if self.count == 4 || id == 4 && self.count > 0 { return; }
            // Asking for an absent pad is slow: retry every two seconds.
            if self.wait[id] > 0 { self.wait[id] -= 1; continue; }
            let (now, pull) = if id < 4 {
                let mut s = PadState::default();
                if !self.read.is_some_and(|read| read(id as u32, &mut s) == 0) { self.wait[id] = 120; continue; }
                let axis = |v: i16, lo: u16, hi: u16| if v < -12000 { lo } else if v > 12000 { hi } else { 0 };
                // The three lower buttons in a row, the three upper ones above them.
                (to(&[(0x4000, A), (0x1000, B), (0x2000, C), (0x100, X), (0x8000, Y), (0x200, Z), (0x20, MODE), (0x10, START), (1, UP), (2, DOWN), (4, LEFT), (8, RIGHT)], s.buttons as u32)
                    | axis(s.lx, LEFT, RIGHT) | axis(s.ly, DOWN, UP), s.triggers.map(|t| t > 100))
            } else {
                let mut s = Stick { size: size_of::<Stick>() as u32, flags: 0xFF, ..Stick::default() };
                if joyGetPosEx(id as u32 - 4, &mut s) != 0 { self.wait[id] = 120; continue; }
                let axis = |v: u32, lo: u16, hi: u16| if v < 0x4000 { lo } else if v > 0xC000 { hi } else { 0 };
                let hat = if s.hat > 35900 { 0 } else { [UP, UP | RIGHT, RIGHT, RIGHT | DOWN, DOWN, DOWN | LEFT, LEFT, LEFT | UP][(s.hat as usize + 2250) / 4500 % 8] };
                (to(&[(1, A), (2, B), (4, C), (8, Y), (16, X), (32, Z), (256, MODE), (512, START)], s.buttons) | hat | axis(s.x, LEFT, RIGHT) | axis(s.y, UP, DOWN), [s.buttons & 64 != 0, s.buttons & 128 != 0])
            };
            self.now[self.count] = now;
            for k in 0..2 { self.pull[k] |= pull[k]; }
            self.count += 1;
        }
    }
}

extern "system" fn proc(h: Ptr, m: u32, w: usize, l: isize) -> isize {
    if m == 2 { unsafe { PostQuitMessage(0) }; return 0; } // WM_DESTROY
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Where a picture goes in the window: as large as possible, never out of shape.
const fn fit(cw: i32, ch: i32, (a, b): (i32, i32)) -> (i32, i32, i32, i32) {
    let (w, h) = if cw * b > ch * a { (ch * a / b, ch) } else { (cw, cw * b / a) };
    ((cw - w) / 2, (ch - h) / 2, w, h)
}
/// Shape of a picture: menus as they are; the console fills the same place of the television with 256 or 320 dots.
fn shape(s: &Source) -> (i32, i32) { if s.w == ui::PW { (ui::W as i32, ui::H as i32) } else { (2048, 7 * s.h as i32) } }
const _: () = {
    assert!(matches!(fit(1920, 1080, (2048, 7 * 224)), (255, 0, 1410, 1080)));
    assert!(matches!(fit(600, 1200, (16, 9)), (0, 431, 600, 337)));
};

/// The only folder ever written to: settings, saved games, covers.
fn config_path() -> PathBuf {
    match std::env::var_os("APPDATA") { Some(d) => Path::new(&d).join("mk-1601native").join("reglages.txt"), None => "mk-1601native.txt".into() }
}
fn read_config() -> Config {
    let c = Config::read(&std::fs::read_to_string(config_path()).unwrap_or_default());
    lang::set(c.lang);
    c
}
fn write_config(c: &Config) {
    let p = config_path();
    if let Err(e) = write_whole(&p, c.write().as_bytes()) { eprintln!("Reglages non enregistres ({}): {e}", p.display()); }
}

/// Replaces a file in one go: a crash or a power cut leaves the old one or the new one, never half of it.
pub fn write_whole(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".{}.tmp", std::process::id()));
    let write = || { let mut f = std::fs::File::create(&new)?; f.write_all(data)?; f.sync_all()?; drop(f); std::fs::rename(&new, path) };
    write().inspect_err(|_| { let _ = std::fs::remove_file(&new); })
}

/// Memory kept by the battery of the cartridge, written while playing by a thread of its own.
struct Battery { path: PathBuf, last: Vec<u8>, job: Option<std::thread::JoinHandle<std::io::Result<()>>>, on: bool }
impl Battery {
    /// `on` stays false when a save exists but cannot be read: it must not be replaced.
    fn open(c: &mut Console, path: PathBuf, game: &Path) -> Battery {
        let none = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        // The save of another program, beside the game, is taken over the first time.
        let mut read = std::fs::read(&path);
        for kind in ["sav", "srm"] { if read.as_ref().is_err_and(none) { read = std::fs::read(game.with_extension(kind)); } }
        let to = c.battery();
        let on = match read { Ok(d) => { let n = d.len().min(to.len()); to[..n].copy_from_slice(&d[..n]); true } Err(e) => none(&e) };
        Battery { path, last: to.to_vec(), job: None, on }
    }
    /// Writes the memory if it changed; false if the previous writing failed.
    fn keep(&mut self, c: &mut Console) -> bool {
        let done = self.job.take().is_none_or(|j| matches!(j.join(), Ok(Ok(()))));
        if !done { self.last.clear(); }
        let now = c.battery();
        if self.on && self.last != now {
            self.last = now.to_vec();
            let (path, data) = (self.path.clone(), self.last.clone());
            self.job = Some(std::thread::spawn(move || write_whole(&path, &data)));
        }
        done
    }
}

pub fn crash_path() -> PathBuf { config_path().with_file_name("plantage.txt") }
fn save_path(id: &str, kind: &str) -> PathBuf { config_path().with_file_name("sauvegardes").join(format!("{id}.{kind}")) }
fn state_path(id: &str, slot: usize) -> PathBuf { save_path(id, &format!("{}.etat", slot + 1)) }
/// The place of the last state saved.
fn latest(id: &str) -> Option<usize> {
    (0..ui::SLOTS).filter_map(|k| Some((std::fs::metadata(state_path(id, k)).ok()?.modified().ok()?, k))).max().map(|l| l.1)
}
/// Size of the pictures kept with the states, whatever the game shows then.
const SHOT: (usize, usize) = (292, 224);
/// A state, then its picture.
fn read_state(id: &str, slot: usize) -> std::io::Result<(Vec<u8>, Vec<u32>)> {
    let mut d = std::fs::read(state_path(id, slot))?;
    let shot = d.split_off(d.len().saturating_sub(SHOT.0 * SHOT.1 * 3)).chunks_exact(3).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0])).collect();
    Ok((d, shot))
}
fn slots(id: &str) -> ui::Slots {
    std::array::from_fn(|k| {
        let age = std::fs::metadata(state_path(id, k)).ok()?.modified().ok()?.elapsed().unwrap_or_default().as_secs();
        let shot = read_state(id, k).ok()?.1;
        (shot.len() == SHOT.0 * SHOT.1).then_some(ui::Slot { shot, wide: SHOT.0, age })
    })
}

/// Clocks a second in America and Japan, then in Europe.
const CLOCK: [f64; 2] = [53_693_175.0, 53_203_424.0];
/// Lines in a picture, times the clocks of each: 59.92 pictures a second, 49.70 in Europe.
fn period(c: &Console) -> Duration { let e = c.europe() as usize; Duration::from_secs_f64([262.0, 313.0][e] * crate::md::LINE as f64 / CLOCK[e]) }
/// Time between two pictures of the menus.
const TICK: Duration = Duration::from_nanos(16_683_333);

/// From the rate of the console, one sample out of `SAMPLE` clocks, to the one of the sound card: each sample is the mean of the time it covers.
struct Mixer { step: f32, /** The same at the pace of the console: pictures that follow the screen change it a little. */ usual: f32, left: f32, sum: [f32; 2], out: Vec<[i16; 2]> }
impl Mixer {
    fn new(europe: bool) -> Mixer { let step = (CLOCK[europe as usize] / crate::sound::SAMPLE as f64 / RATE as f64) as f32; Mixer { step, usual: step, left: step, sum: [0.0; 2], out: Vec::with_capacity(ROOM) } }
    fn run(&mut self, pcm: &[[i16; 2]]) {
        self.out.clear();
        for s in pcm {
            let s = s.map(|v| v as f32);
            let mut more = 1.0;
            if self.left <= 1.0 {
                more -= self.left;
                self.out.push(std::array::from_fn(|k| ((self.sum[k] + s[k] * self.left) / self.step) as i16));
                (self.left, self.sum) = (self.step, [0.0; 2]);
            }
            for k in 0..2 { self.sum[k] += s[k] * more; }
            self.left -= more;
        }
    }
}

struct Window { hwnd: Ptr, dib: Dib, filter: Filter, kind: u8, sound: Sound, mixer: Mixer, /** Small sounds of the program, over the game. */ voice: Vec<[i16; 2]>,
    pad: Pad, due: Instant, full: bool, place: [i32; 4], input: Input, held: u16, repeat: u32, keys: ui::Keys,
    /// The graphics card, how many times in a row it failed, and pictures to wait before it is tried again.
    gpu: Option<Gpu>, failed: u32, again: u32,
    /// Turns of the screen for the next picture, or 0 to wait with the clock; its rate and when it was read; whether it is followed.
    turns: u32, hz: u32, read: u32, judge: gpu::Judge, follows: bool, last: Instant, sync: bool,
    /** The pointer: hidden, a gun, and parts of a dot it moved. */ hidden: bool, gun: bool, rest: [f32; 2],
    /// Message shown over the picture, and for how many more.
    note: (String, u32),
    /// A state being saved or loaded.
    effect: Option<ui::Effect>, ra: Ra, art: Art }

impl Window {
    unsafe fn open(title: &str) -> Window {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (class, name) = (wide("mk-1601native"), wide(title));
        let dib = Dib { size: 40, w: 0, h: 0, planes: 1, bits: 32, comp: 0, image: 0, xp: 0, yp: 0, used: 0, important: 0 };
        SetProcessDPIAware();
        timeBeginPeriod(1);
        RegisterClassW(&WndClass { style: 3, proc, cls: 0, wnd: 0, inst: null(), icon: null(), cursor: LoadCursorW(null(), 32512 as Ptr), brush: null(), menu: null(), name: class.as_ptr() });
        let hwnd = CreateWindowExW(0, class.as_ptr(), name.as_ptr(), 0x10CF_0000, 100, 100, 1296, 759, null(), null(), null(), null());
        assert!(!hwnd.is_null(), "fenetre refusee par Windows");
        Window { hwnd, dib, filter: Filter::default(), kind: 0, sound: Sound::open(), mixer: Mixer::new(false), voice: vec![], pad: Pad::open(), due: Instant::now(), full: false, place: [0; 4], input: Input::default(), held: 0, repeat: 0, keys: [0; 12], gpu: None, failed: 0, again: 0, turns: 0, hz: 0, read: 0, judge: gpu::Judge::default(), follows: true, last: Instant::now(), sync: true, hidden: false, gun: false, rest: [0.0; 2], note: (String::new(), 0), effect: None, ra: Ra::start(), art: Art::start(config_path().with_file_name("jaquettes")) }
    }

    /// Reads messages into `input`; false once the window is closed.
    unsafe fn poll(&mut self, cfg: &mut Config) -> bool {
        self.input = Input::default();
        lang::set(cfg.lang);
        let mut m: Msg = std::mem::zeroed();
        while PeekMessageW(&mut m, null(), 0, 0, 1) != 0 {
            let i = &mut self.input;
            match m.msg {
                0x12 => return false, // WM_QUIT
                0x100 | 0x104 => { // WM_KEYDOWN, WM_SYSKEYDOWN
                    // Bit 30: the key was already down.
                    let new = m.l & 1 << 30 == 0;
                    if new { i.key = Some(m.w as u16); }
                    match m.w {
                        0x26 => i.up = true, 0x28 => i.down = true, 0x25 => i.left = true, 0x27 => i.right = true,
                        0x0D if m.msg == 0x104 => cfg.full ^= new, // Alt+Enter
                        0x0D => i.ok |= new, 0x1B => i.back |= new,
                        0x7A => cfg.full ^= new, // F11
                        0x09 => i.menu |= new, 0x21 => i.page_up = true, 0x22 => i.page_down = true, 0x08 => i.erase = true,
                        _ => {}
                    }
                }
                0x102 => if let Some(c) = char::from_u32(m.w as u32) { if !c.is_control() { i.text.push(c); } },
                _ => {}
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if cfg.full != self.full { self.set_full(cfg.full); }
        // Keys left as they were follow their place on this keyboard.
        for (k, o) in self.keys.iter_mut().enumerate() { *o = if cfg.keys[k] != 0 { cfg.keys[k] } else { usual(ui::PLACES[k]) }; }
        self.pad.poll();
        self.kind = cfg.filter;
        if self.sync != cfg.sync { (self.sync, self.follows, self.failed, self.again) = (cfg.sync, true, 0, 0); }
        if !self.sync { self.gpu = None; }
        true
    }

    fn say(&mut self, t: &str) { self.note = (t.into(), 150); }

    unsafe fn front(&self) -> bool { GetForegroundWindow() == self.hwnd }
    /// Buttons of all players, from the pads and the keyboard.
    unsafe fn buttons(&mut self, player: u8) -> [u16; 4] {
        if !self.front() { return [0; 4]; }
        let mut all = self.pad.now;
        for (i, &k) in self.keys.iter().enumerate() { if GetAsyncKeyState(k as i32) < 0 { all[player as usize] |= 1 << i; } }
        // Opposite directions at once crash some games.
        for b in &mut all { for both in [UP | DOWN, LEFT | RIGHT] { if *b & both == both { *b &= !both; } } }
        all
    }

    /// The mouse of the PC as one of the console, kept in the middle of the window, or as a gun on the picture.
    /// `plug`: what it stands for; anything else gives it back to Windows.
    unsafe fn pointer(&mut self, plug: Plug, dots: &Source) -> Pointer {
        let hide = plug == Plug::Mouse && self.front();
        let new = hide != self.hidden;
        if new { self.hidden = hide; ShowCursor(!hide as i32); }
        let gun = matches!(plug, Plug::Menacer | Plug::Justifier);
        if gun != self.gun { self.gun = gun; SetClassLongPtrW(self.hwnd, -12, LoadCursorW(null(), if gun { 32515 } else { 32512 } as Ptr)); }
        if !self.front() || !hide && !gun { return Pointer::default(); }
        let (mut p, mut rc) = ([0; 2], [0; 4]);
        GetCursorPos(&mut p);
        GetClientRect(self.hwnd, &mut rc);
        let (x, y, w, h) = fit(rc[2], rc[3], shape(dots));
        if w <= 0 || h <= 0 { return Pointer::default(); }
        let buttons = [1, 2, 4].iter().enumerate().fold(0, |b, (i, &k)| if GetAsyncKeyState(k) < 0 { b | 1 << i } else { b });
        if gun {
            ScreenToClient(self.hwnd, &mut p);
            let on = ((p[0] - x) * dots.w as i32 / w, (p[1] - y) * dots.h as i32 / h);
            let inside = p[0] >= x && p[1] >= y && p[0] < x + w && p[1] < y + h;
            return Pointer { buttons, on: inside.then_some(on), ..Pointer::default() };
        }
        let mut middle = [rc[2] / 2, rc[3] / 2];
        ClientToScreen(self.hwnd, &mut middle);
        SetCursorPos(middle[0], middle[1]);
        if new { self.rest = [0.0; 2]; return Pointer::default(); }
        // As far on the picture as on the desk of Windows; what is less than a dot waits.
        let by = [0, 1].map(|k| { let v = self.rest[k] + (p[k] - middle[k]) as f32 * dots.h as f32 / h as f32; self.rest[k] = v.fract(); v as i32 });
        Pointer { by: (by[0], by[1]), buttons, on: None }
    }

    /// The pad drives the menus too, repeating while a direction is held.
    unsafe fn pad_input(&mut self) {
        let b = if self.front() { self.pad.now.iter().fold(0, |a, b| a | b) } else { 0 };
        self.repeat = if b != 0 && b == self.held { self.repeat + 1 } else { 0 };
        let new = b & !self.held | if self.repeat > 20 && self.repeat % 4 == 0 { b & (UP | DOWN | LEFT | RIGHT) } else { 0 };
        self.held = b;
        let i = &mut self.input;
        i.ok |= new & (B | START) != 0; i.back |= new & C != 0; i.menu |= new & MODE != 0; i.page_up |= new & X != 0; i.page_down |= new & Z != 0;
        i.up |= new & UP != 0; i.down |= new & DOWN != 0; i.left |= new & LEFT != 0; i.right |= new & RIGHT != 0;
    }

    unsafe fn monitor(&self) -> Monitor {
        let mut m = Monitor { size: size_of::<Monitor>() as u32, full: [0; 4], work: [0; 4], flags: 0, name: [0; 32] };
        GetMonitorInfoW(MonitorFromWindow(self.hwnd, 2), &mut m);
        m
    }
    /// Pictures a second of the screen that holds the window; 0 if unknown.
    unsafe fn rate(&self) -> u32 {
        let mut m: Mode = std::mem::zeroed();
        m.size = size_of::<Mode>() as u16;
        if EnumDisplaySettingsW(self.monitor().name.as_ptr(), u32::MAX, &mut m) == 0 { 0 } else { m.rate }
    }
    unsafe fn set_full(&mut self, on: bool) {
        self.full = on;
        (self.read, self.follows) = (0, true);
        if on {
            GetWindowRect(self.hwnd, &mut self.place);
            let m = self.monitor();
            SetWindowLongW(self.hwnd, -16, 0x9000_0000u32 as i32);
            SetWindowPos(self.hwnd, null(), m.full[0], m.full[1], m.full[2] - m.full[0], m.full[3] - m.full[1], 0x20);
        } else {
            let p = self.place;
            SetWindowLongW(self.hwnd, -16, 0x10CF_0000);
            SetWindowPos(self.hwnd, null(), p[0], p[1], p[2] - p[0], p[3] - p[1], 0x20);
        }
    }

    /// The picture as it is shown, and its width.
    unsafe fn shot(&mut self, s: &Source) -> (Vec<u32>, usize) {
        let mut rc = [0; 4];
        GetClientRect(self.hwnd, &mut rc);
        let (_, _, w, h) = fit(rc[2].max(1), rc[3].max(1), shape(s));
        let (w, _, dots) = self.filter.apply(self.kind, s, (w as usize, h as usize));
        (dots.to_vec(), w)
    }
    unsafe fn show(&mut self, s: &Source) {
        let mut rc = [0; 4];
        GetClientRect(self.hwnd, &mut rc);
        let (cw, ch) = (rc[2], rc[3]);
        let (x, y, w, h) = fit(cw, ch, shape(s));
        if w <= 0 || h <= 0 { return; }
        let (pw, _, dots) = self.filter.apply(self.kind, s, (w as usize, h as usize));
        let over = self.note.1 > 0 || self.effect.is_some() || !self.ra.toasts.is_empty();
        if self.note.1 > 0 { self.note.1 -= 1; ui::stamp(dots, pw, &self.note.0); }
        if self.effect.as_mut().is_some_and(|e| !e.draw(dots, pw)) { self.effect = None; }
        if self.ra.toasts.front_mut().is_some_and(|t| !t.draw(dots, pw, &self.ra.badges)) { self.ra.toasts.pop_front(); }
        if over { self.filter.again(); }
        let (pw, ph, dots) = self.filter.made();
        if self.sync && self.failed < 3 {
            if self.again > 0 { self.again -= 1; } else if self.gpu.is_none() { self.gpu = Gpu::open(self.hwnd, cw as u32, ch as u32, self.turns > 0); if self.gpu.is_none() { (self.failed, self.again) = (self.failed + 1, 60); } }
            if let Some(g) = &mut self.gpu {
                if g.show(dots, pw, (x, y, w, h), (cw as u32, ch as u32), self.turns) { self.failed = 0; return; }
                // The card was taken away, or Windows sleeps: the usual way until it is back.
                (self.gpu, self.failed, self.again, self.turns) = (None, self.failed + 1, 60, 0);
            }
        }
        (self.dib.w, self.dib.h) = (pw as i32, -(ph as i32));
        let dc = GetDC(self.hwnd);
        SetStretchBltMode(dc, 3);
        StretchDIBits(dc, x, y, w, h, 0, 0, pw as i32, ph as i32, dots.as_ptr().cast(), &self.dib, 0, 0x00CC_0020);
        for (bx, by, bw, bh) in [(0, 0, x, ch), (x + w, 0, cw - x - w, ch), (0, 0, cw, y), (0, y + h, cw, ch - y - h)] {
            if bw > 0 && bh > 0 { PatBlt(dc, bx, by, bw, bh, 0x42); }
        }
        ReleaseDC(self.hwnd, dc);
    }
    /// Menus stay sharp, whatever the filter of the games.
    unsafe fn menus(&mut self, s: &Screen) { self.kind = 0; self.show(&Source { dots: s, stride: ui::PW, sub: 0, left: 0, w: ui::PW, h: ui::PH, scale: &[(1, 1); ui::PH] }); }

    /// The sound of a picture, with the small sounds of the program over it.
    unsafe fn hear(&mut self, pcm: &[[i16; 2]], volume: u8) {
        self.mixer.run(pcm);
        let n = self.voice.len().min(self.mixer.out.len());
        for (o, v) in self.mixer.out.iter_mut().zip(self.voice.drain(..n)) { for k in 0..2 { o[k] = o[k].saturating_add(v[k]); } }
        self.sound.play(&self.mixer.out, volume);
    }
    /// The game is stopped: only the small sounds.
    unsafe fn hush(&mut self, volume: u8) { if !self.voice.is_empty() { self.hear(&[[0; 2]; 888], volume); } }
    /// Until the next picture, `period` after this one. `sound`: its queue is followed too.
    unsafe fn wait(&mut self, period: Duration, sound: bool) {
        // The sound card has its own clock: follow it, so that its queue never runs dry nor overflows.
        let queue = if sound { self.sound.queued() } else { 0 };
        let more = if queue == 0 { 0.0 } else if queue > 4 { 1.0 } else if queue < 3 { -1.0 } else { 0.0 };
        let took = self.last.elapsed().as_secs_f64() / period.as_secs_f64();
        if self.turns > 0 {
            // The screen kept the time, unless the window is hidden or the driver does not wait.
            if took < 0.6 { std::thread::sleep(period.mul_f64(1.0 - took)); }
            if !self.judge.sees(took) { self.follows = false; }
            self.due = Instant::now();
        } else {
            self.due += period.mul_f64(1.0 + more / 200.0);
            match self.due.checked_duration_since(Instant::now()) { Some(d) => std::thread::sleep(d), None => self.due = Instant::now() }
        }
        self.last = Instant::now();
        if self.read == 0 { (self.read, self.hz) = (120, self.rate()); }
        self.read -= 1;
        let turns = if self.gpu.is_some() && self.follows { gpu::turns(self.hz, 1.0 / period.as_secs_f64()) } else { 0 };
        if turns != self.turns { (self.turns, self.judge) = (turns, gpu::Judge::default()); }
        // As the picture keeps the time of the screen, it is the sound that bends: a third of a percent, that no ear tells.
        let pace = if turns > 0 { (self.hz as f64 / turns as f64 * period.as_secs_f64()) as f32 * (1.0 + more as f32 / 300.0) } else { 1.0 };
        self.mixer.step = self.mixer.usual * pace;
    }
}
/// The key at a place of the keyboard; beyond 0x100, those of the arrows.
unsafe fn usual(place: u16) -> u16 { match place { 0x148 => 0x26, 0x150 => 0x28, 0x14B => 0x25, 0x14D => 0x27, p => MapVirtualKeyW(p as u32, 1) as u16 } }

/// `place`: number in `ui::PLACE`; the one of the game is told by its name, or else by its header.
pub fn open(e: &Entry, place: u8) -> Result<Console, String> {
    let mut c = Console::new(e.read()?)?;
    c.place(if place == 0 { e.kind } else { place });
    Ok(c)
}

/// Plays until the user leaves; false if the window was closed.
unsafe fn play(w: &mut Window, cfg: &mut Config, c: &mut Console, e: &Entry, from_launcher: bool, resume: bool) -> bool {
    let id = &e.id();
    // A mod does not start from the save of the game: its own may be beside it.
    let mut battery = Battery::open(c, save_path(id, "sav"), e.patch.as_deref().unwrap_or(e.file()));
    let title = e.mod_name().unwrap_or(e.name.clone());
    if !battery.on { w.say(tr("SAUVEGARDE ILLISIBLE, NON REMPLACEE")); }
    let (mut past, mut count, mut now) = (Rewind::default(), 0u32, vec![]);
    // The place that F5 and F7 use: the last one saved, loaded or chosen.
    let mut slot = latest(id).unwrap_or(0);
    let save = |w: &mut Window, c: &mut Console, slot: usize| {
        let mut d = c.save();
        let s = c.screen.source();
        for j in 0..SHOT.1 { for i in 0..SHOT.0 { d.extend(&s.small(i, j, SHOT.0, SHOT.1).to_le_bytes()[..3]); } }
        if write_whole(&state_path(id, slot), &d).is_err() { return w.say(tr("ETAT NON SAUVE")); }
        w.effect = Some(ui::Effect::saved(slot, w.shot(&c.screen.source())));
        w.voice = ui::chime(true, RATE);
    };
    let load = |w: &mut Window, c: &mut Console, slot: usize| {
        match read_state(id, slot).map(|d| { let before = w.shot(&c.screen.source()); (before, c.load(&d.0)) }) {
            Ok((before, Ok(()))) => {
                // Its picture is only known once it is played: then back to the state.
                let mut now = vec![];
                c.put(&mut now);
                c.play([0; 4], false);
                w.effect = Some(ui::Effect::loaded(slot, before, w.shot(&c.screen.source())));
                c.take(&now);
                w.voice = ui::chime(false, RATE);
                w.ra.book.restart();
            }
            Ok((_, Err(why))) => w.say(why),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => w.say(tr("AUCUN ETAT SAUVE")),
            Err(_) => w.say(tr("ETAT ILLISIBLE")),
        }
    };
    let look = |cfg: &Config| Look { tint: cfg.tint, all: cfg.all, soft: cfg.soft, six: cfg.six, turn: ui::CPU[cfg.cpu as usize].1 };
    let mut looks = look(cfg);
    let device = crate::ports::device(&c.rom);
    if let Ok(t) = std::fs::read_to_string(save_path(id, "codes")) { c.cheat(Cheats::read(&t)); }
    let period = period(c);
    w.mixer = Mixer::new(c.europe());
    c.look(&looks);
    w.effect = None;
    w.ra.open(cfg, e);
    crash::playing(&title, Some(c));
    if let Some(p) = crash::found(&crash_path()) { w.say(&say!("ARRET LA DERNIERE FOIS: {}", p.file_name().unwrap_or_default().to_string_lossy())); }
    if !cfg.mouse && device != Plug::Pads { w.say(tr(if device == Plug::Mouse { "JEU A LA SOURIS: VOIR REGLAGES" } else { "JEU AU PISTOLET: VOIR REGLAGES" })); }
    if resume { load(w, c, slot); }
    let mut pause: Option<Pause> = None;
    let mut screen: Box<Screen> = ui::blank();
    let (mut tick, mut combo) = (0u32, false);
    // Buttons still down since a menu: not for the game until they are released.
    let mut stale = [0xFFFF; 4];
    w.due = Instant::now();
    let open = loop {
        if !w.poll(cfg) { break false; }
        tick = tick.wrapping_add(1);
        // Every five seconds.
        if tick % 300 == 0 && !battery.keep(c) { w.say(tr("SAUVEGARDE IMPOSSIBLE")); }
        if let Some(t) = w.ra.poll(cfg, Some(e)) { w.say(&t); }
        if let Some(p) = &mut pause {
            stale = [0xFFFF; 4];
            w.pointer(Plug::Pads, &c.screen.source());
            w.pad_input();
            let choice = p.update(&w.input, cfg, &w.ra.book);
            if let Some(b) = p.badge(&w.ra.book).map(String::from) { w.ra.badge(&b); }
            let (_, _, wide, _) = fit(ui::W as i32, ui::H as i32, shape(&c.screen.source()));
            let wide = wide as usize;
            screen.fill(0);
            ui::picture(&mut screen, &c.screen.source(), ((ui::W - wide) / 2, 0, wide, ui::H), true);
            p.draw(&mut screen, cfg, &title, SHOT, (&w.ra.book, &w.ra.badges), tick);
            w.menus(&screen);
            w.hush(cfg.volume);
            w.wait(TICK, false);
            w.kind = cfg.filter;
            if p.codes != c.codes {
                c.cheat(p.codes.clone());
                w.ra.book.restart();
                if write_whole(&save_path(id, "codes"), c.codes.write().as_bytes()).is_err() { w.say(tr("CODES NON ENREGISTRES")); }
            }
            match choice {
                Choice::Stay => {}
                Choice::Resume => pause = None,
                Choice::Save(k) => { slot = k; save(w, c, k); pause = None; }
                Choice::Load(k) => { slot = k; load(w, c, k); pause = None; }
                Choice::Reset => { c.reset(); w.ra.book.restart(); pause = None; }
                Choice::Quit => break true,
            }
            if pause.is_none() { write_config(cfg); }
            continue;
        }
        if looks != look(cfg) { looks = look(cfg); c.look(&looks); }
        // Keys the game uses are left to it.
        let used = w.keys;
        let free = |k: u16| !used.contains(&k);
        match w.input.key { Some(0x74) if free(0x74) => save(w, c, slot), Some(0x76) if free(0x76) => load(w, c, slot), _ => {} }
        if w.effect.as_ref().is_some_and(|e| e.holds()) {
            w.show(&c.screen.source());
            w.hush(cfg.volume);
            w.wait(period, false);
            continue;
        }
        let b = w.buttons(cfg.second);
        for k in 0..4 { stale[k] &= b[k]; }
        // Backspace or the left trigger goes back in time, Tab or the right one runs faster.
        let front = w.front();
        let held = |k: u16, pull: bool| front && (pull || free(k) && GetAsyncKeyState(k as i32) < 0);
        let (back, fast) = (held(0x08, w.pad.pull[0]), held(0x09, w.pad.pull[1]));
        // Escape, or Mode and Start together on a pad.
        let both = w.pad.now.iter().any(|p| p & (MODE | START) == MODE | START);
        if w.input.back || both && !combo { w.held = w.pad.now.iter().fold(0, |a, b| a | b); w.effect = None; pause = Some(Pause::new(from_launcher, slots(id), slot, c.codes.clone())); }
        combo = both;
        let keys = std::array::from_fn(|k| b[k] & !stale[k]);
        // The adapter for four stays once someone needed it: a game looks for it when it starts.
        let plug = if cfg.mouse && device != Plug::Pads { device } else if w.pad.count > 2 || cfg.second > 1 || c.plug == Plug::Four { Plug::Four } else { Plug::Pads };
        let p = w.pointer(plug, &c.screen.source());
        c.point(plug, p);
        // Three times faster than it was played.
        if back { if tick % 2 == 0 { past.back(c); w.ra.book.restart(); } w.note = ("<<".into(), 2); } else if fast { w.note = (">>".into(), 2); }
        let times = if fast && !back { ui::FAST[cfg.fast as usize] } else { 1 };
        // Playing ahead would show what a rewind just left.
        let ahead = if fast || back { 0 } else { cfg.ahead };
        for k in 1..=times {
            c.play(keys, k < times || ahead > 0);
            count += 1;
            // Going back plays again what was played: nothing to win there.
            if back { continue; }
            if c.codes.active() == 0 && w.ra.frame(c, cfg) { w.voice = ui::chime(true, RATE); write_config(cfg); }
            if count % Rewind::EVERY == 0 { past.push(c); }
        }
        if !fast && !back { w.hear(&c.pcm, cfg.volume); }
        // The game answers some pictures late: that much is played ahead, shown, then taken back.
        if ahead > 0 {
            c.put(&mut now);
            for k in 1..=ahead { c.play(keys, k < ahead); }
        }
        w.show(&c.screen.source());
        if ahead > 0 { c.take(&now); }
        w.wait(period, !fast && !back);
    };
    w.effect = None;
    w.pointer(Plug::Pads, &c.screen.source());
    w.voice.clear();
    w.ra.close();
    crash::playing("", None);
    // The second call waits for the first, and tries again if it failed.
    battery.keep(c);
    if !battery.keep(c) && !battery.keep(c) { eprintln!("Sauvegarde impossible ({})", battery.path.display()); }
    write_config(cfg);
    open
}

/// A game given by its path, or dropped on the program: played at once.
pub fn direct(path: &Path) {
    if let Err(why) = start(&std::path::absolute(path).unwrap_or(path.into())) {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe { MessageBoxW(null(), wide(&why).as_ptr(), wide("MK-1601NATIVE").as_ptr(), 0x30); }
    }
}
fn start(path: &Path) -> Result<(), String> {
    let mut cfg = read_config();
    if !path.exists() { return Err(say!("FICHIER ABSENT\n{}", path.display())); }
    let kind = path.extension().unwrap_or_default().to_string_lossy().to_uppercase();
    let e = if path.is_file() && kind != "ZIP" {
        Entry::from(path)
    } else {
        let mut l = Library::scan(path);
        // A folder, or several games: to be chosen.
        if path.is_dir() || l.games.len() > 1 { launcher(Some(path)); return Ok(()); }
        l.games.pop().ok_or(tr("AUCUN JEU ICI"))?
    };
    let mut c = open(&e, cfg.place)?;
    cfg.full = true;
    unsafe {
        let mut w = Window::open(&e.name);
        play(&mut w, &mut cfg, &mut c, &e, false, false);
        DestroyWindow(w.hwnd);
    }
    Ok(())
}

/// `dir`: a folder or an archive to look into, instead of the usual one.
pub fn launcher(dir: Option<&Path>) {
    let mut cfg = read_config();
    if let Some(d) = dir { cfg.dir = std::path::absolute(d).unwrap_or(d.into()); }
    let games = |dir: &Path| if dir.as_os_str().is_empty() { vec![] } else { Library::scan(dir).games.into_iter().map(|entry| Game { entry, state: false }).collect::<Vec<_>>() };
    let list = games(&cfg.dir);
    let mut l = Launcher::new(cfg, list);
    l.mods = config_path().with_file_name("mods");
    if let Some(p) = crash::found(&crash_path()) { l.status = say!("ARRET LA DERNIERE FOIS, RAPPORT: {}", p.display()); }
    // Where the last question to GameBanana is answered: older ones no longer matter.
    let mut web: Option<Receiver<Result<mods::Page, String>>> = None;
    unsafe {
        let mut w = Window::open("MK-1601NATIVE");
        let mut screen: Box<Screen> = ui::blank();
        let mut preview: Option<(Entry, Result<Console, String>)> = None;
        let mut resumed = false;
        while w.poll(&mut l.cfg) {
            w.pad_input();
            if w.ra.poll(&mut l.cfg, None).is_some() || l.cfg.said == "CONNECTE" { l.cfg.said = tr("CONNEXION REUSSIE").into(); write_config(&l.cfg); }
            let input = std::mem::take(&mut w.input);
            match l.update(&input) {
                Order::Nothing => {}
                Order::Quit => break,
                Order::Ask(e, ask) => {
                    let ((to, from), dir) = (channel(), l.mods_dir());
                    std::thread::spawn(move || { let _ = to.send(mods::answer(&e, &dir, ask, &net::mods)); });
                    web = Some(from);
                }
                Order::Keep => write_config(&l.cfg),
                Order::Rescan => { l.games = games(&l.cfg.dir); l.filter(); l.status.clear(); write_config(&l.cfg); }
                Order::Play(e, resume) => {
                    preview = None;
                    write_config(&l.cfg);
                    match open(&e, l.cfg.place) {
                        Ok(mut c) => { l.status.clear(); l.cfg.full = true; if !play(&mut w, &mut l.cfg, &mut c, &e, true, resume) { break; } }
                        Err(why) => l.status = why.replace('\n', " "),
                    }
                    w.due = Instant::now();
                    l.filter();
                }
            }
            if let Some(Ok(r)) = web.as_ref().map(|w| w.try_recv()) { web = None; l.found(r); }
            if l.still % 30 == 0 { if let Some(g) = l.selected_mut() { g.state = latest(&g.entry.id()).is_some(); } }
            // Half a second on the same game starts its preview.
            let chosen = l.selected().map(|g| &g.entry);
            if preview.as_ref().map(|p| &p.0) != chosen { preview = None; }
            if let (None, Some(e), true) = (&preview, chosen, l.still > 30) {
                let mut c = open(e, l.cfg.place);
                if let Ok(c) = &mut c { c.look(&Look { tint: l.cfg.tint, all: l.cfg.all, soft: false, six: l.cfg.six, turn: 7 }); }
                // Where the player left, if there is a state.
                resumed = c.as_mut().is_ok_and(|c| latest(&e.id()).is_some_and(|k| read_state(&e.id(), k).is_ok_and(|d| c.load(&d.0).is_ok())));
                crash::playing(&e.name, None);
                preview = Some((e.clone(), c));
            }
            let tick = l.still;
            let shown = match &mut preview {
                Some((_, Ok(c))) => { c.play([if tick % 128 < 4 && tick > 200 && !resumed { START } else { 0 }, 0, 0, 0], false); Ok(c.screen.source()) }
                Some((_, Err(why))) => Err(why.as_str()),
                None => Err("..."),
            };
            w.art.poll(l.wanted());
            l.draw(&mut screen, shown.as_ref().map_err(|e| *e), &w.art.map);
            w.menus(&screen);
            w.wait(TICK, false);
        }
        write_config(&l.cfg);
        DestroyWindow(w.hwnd);
    }
}

#[test]
fn sound_keeps_its_length_and_level() {
    let mut m = Mixer::new(false);
    let mut n = 0;
    for _ in 0..64 { m.run(&[[1000, -1000]; 1000]); n += m.out.len(); assert!(m.out.iter().all(|s| (999..=1000).contains(&s[0]) && s[1] == -s[0])); }
    assert!((57670..=57673).contains(&n), "{n}"); // 64000 * 48000 / 53267
}
