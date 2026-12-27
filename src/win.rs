//! Minimal Win32 front end: no dependency, and nothing written to the disk but settings, saved games and states.
use crate::{art::Art, audio::Short, cheats::Cheats, crash, console::{Console, Look, Rewind}, filter::{Filter, How, Source}, gpu::{self, Gpu, Raw}, late::Late, lang::{self, say, tr}, mods, net::{self, Ra}, menu::Clock, pause::{Choice, Pause}, ui::{self, Config, From, Game, Input, Launcher, Order, Screen}, zip::{Entry, Library}};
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

#[cfg_attr(windows, link(name = "user32"))]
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
#[cfg_attr(windows, link(name = "gdi32"))]
extern "system" {
    #[cfg(windows)]
    fn GetPixel(dc: Ptr, x: i32, y: i32) -> u32;
    fn StretchDIBits(dc: Ptr, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: Ptr, info: *const Dib, usage: u32, rop: u32) -> i32;
    fn SetStretchBltMode(dc: Ptr, m: i32) -> i32;
    fn PatBlt(dc: Ptr, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
}
#[cfg_attr(windows, link(name = "winmm"))]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn joyGetPosEx(id: u32, s: *mut Stick) -> u32;
    fn joyGetDevCapsW(id: usize, k: *mut Kind, size: u32) -> u32;
    fn waveOutOpen(h: *mut Ptr, dev: u32, f: *const WaveFormat, cb: usize, inst: usize, flags: u32) -> u32;
    fn waveOutPrepareHeader(h: Ptr, b: *mut WaveHdr, size: u32) -> u32;
    fn waveOutReset(h: Ptr) -> u32;
    fn waveOutClose(h: Ptr) -> u32;
    fn waveOutWrite(h: Ptr, b: *mut WaveHdr, size: u32) -> u32;
}
#[cfg_attr(windows, link(name = "kernel32"))]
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
/// The older way to play sounds, a little late; stays silent when the PC has no output.
struct Wave { out: Ptr, hdr: Box<[WaveHdr; BUFFERS]>, pcm: Box<[[[i16; 2]; ROOM]; BUFFERS]>, turn: usize }

impl Wave {
    unsafe fn open() -> Wave {
        let pcm = Box::new([[[0; 2]; ROOM]; BUFFERS]);
        let hdr = Box::new(std::array::from_fn(|i| WaveHdr { data: pcm[i].as_ptr(), len: (ROOM * 4) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: null(), reserved: 0 }));
        let mut s = Wave { out: null(), hdr, pcm, turn: 0 };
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
impl Drop for Wave { fn drop(&mut self) { if !self.out.is_null() { unsafe { waveOutReset(self.out); waveOutClose(self.out); } } } }

/// `quick`: with little delay, if Windows can; tried again now and then once it failed.
struct Sound { quick: bool, short: Option<Short>, wave: Option<Wave>, again: u32 }
impl Sound {
    unsafe fn play(&mut self, pcm: &[[i16; 2]], volume: u8) {
        if pcm.is_empty() { return; }
        if !self.quick { self.short = None; }
        if self.quick && self.short.is_none() && self.again == 0 { self.short = Short::open(RATE); self.again = 600; }
        self.again = self.again.saturating_sub(1);
        if let Some(s) = &mut self.short {
            self.wave = None;
            if s.play(pcm, volume) { return; }
            (self.short, self.again) = (None, 0);
            return;
        }
        self.wave.get_or_insert_with(|| Wave::open()).play(pcm, volume);
    }
    fn rest(&mut self) { if let Some(s) = &mut self.short { s.rest(); } }
    /// From -1, nearly nothing waits, to 1, too much does.
    unsafe fn ahead(&self) -> f64 {
        if let Some(s) = &self.short { return s.ahead(); }
        match self.wave.as_ref().map_or(0, |w| w.queued()) { 0 | 3 | 4 => 0.0, 1 | 2 => -1.0, _ => 1.0 }
    }
}

#[repr(C)]
#[derive(Default)]
struct PadState { packet: u32, buttons: u16, triggers: [u8; 2], lx: i16, ly: i16, rx: i16, ry: i16 }
/// Any other controller, as Windows has always seen them.
#[repr(C)]
#[derive(Default)]
struct Stick { size: u32, flags: u32, x: u32, y: u32, z: u32, r: u32, u: u32, v: u32, buttons: u32, number: u32, hat: u32, spare: [u32; 2] }
use crate::ports::{Plug, Pointer};
use crate::md::{B, C, X, Z, START, MODE, RIGHT, LEFT, UP, DOWN};
type ReadPad = unsafe extern "system" fn(u32, *mut PadState) -> u32;
/// What Windows knows of such a controller.
#[repr(C)]
struct Kind { maker: u16, model: u16, name: [u16; 32], range: [u32; 6], buttons: u32, period: [u32; 2], more: [u32; 6], caps: u32, most: u32, axes: u32, most_buttons: u32, keys: [u16; 32 + 260] }
const _: () = assert!(size_of::<Kind>() == 728);
/// Four pads at most, the first ones that answer: Xbox-compatible ones, looked up at run time so that the program starts
/// without the DLL, then any other kind. `now`: buttons of each as the player chose them, `menu`: as they are for the menus,
/// `pull`: triggers of any, `both`: Back and Start of one of them, `new`: a button just pressed, its kind and its number.
struct Pad { read: Option<ReadPad>, wait: [u32; 8], raw: [u16; 8], now: [u16; 4], menu: u16, /** How many answer. */ count: usize, pull: [bool; 2], both: bool, new: Option<(u8, u8)> }

impl Pad {
    unsafe fn open() -> Pad {
        let m = LoadLibraryA(b"xinput9_1_0.dll\0".as_ptr());
        let f = if m.is_null() { null() } else { GetProcAddress(m, b"XInputGetState\0".as_ptr()) };
        Pad { read: if f.is_null() { None } else { Some(std::mem::transmute::<Ptr, ReadPad>(f)) }, wait: [0; 8], raw: [0; 8], now: [0; 4], menu: 0, count: 0, pull: [false; 2], both: false, new: None }
    }
    /// Once for each picture.
    unsafe fn poll(&mut self, cfg: &Config) {
        (self.now, self.menu, self.pull, self.count, self.both, self.new) = ([0; 4], 0, [false; 2], 0, false, None);
        let dead = ui::DEAD[cfg.dead as usize].1;
        let axis = |v: i32, lo: u16, hi: u16| if v < -dead { lo } else if v > dead { hi } else { 0 };
        for id in 0..8 {
            if self.count == 4 { return; }
            // Asking for an absent pad is slow: retry every two seconds.
            if self.wait[id] > 0 { self.wait[id] -= 1; continue; }
            // Buttons by their number, then directions of the cross and of the stick.
            let (raw, cross, stick) = if id < 4 {
                let mut s = PadState::default();
                if !self.read.is_some_and(|read| read(id as u32, &mut s) == 0) { self.wait[id] = 120; continue; }
                let raw = s.buttons & 0xF3FF | ((s.triggers[0] > 100) as u16) << 10 | ((s.triggers[1] > 100) as u16) << 11;
                (raw, [UP, DOWN, LEFT, RIGHT].iter().enumerate().fold(0, |a, (k, b)| if raw >> k & 1 != 0 { a | b } else { a }), axis(s.lx as i32, LEFT, RIGHT) | axis(s.ly as i32, DOWN, UP))
            } else {
                let mut s = Stick { size: size_of::<Stick>() as u32, flags: 0xFF, ..Stick::default() };
                if joyGetPosEx(id as u32 - 4, &mut s) != 0 { self.wait[id] = 120; continue; }
                // Windows shows those of the Xbox here a second time: made by Microsoft, or with their ten buttons and five axes.
                let mut k: Kind = std::mem::zeroed();
                if self.read.is_some() && (joyGetDevCapsW(id - 4, &mut k, size_of::<Kind>() as u32) != 0 || k.maker == 0x45E || k.buttons == 10 && k.axes == 5) { self.wait[id] = 120; continue; }
                let hat = if s.hat > 35900 { 0 } else { [UP, UP | RIGHT, RIGHT, RIGHT | DOWN, DOWN, DOWN | LEFT, LEFT, LEFT | UP][(s.hat as usize + 2250) / 4500 % 8] };
                (s.buttons as u16, hat, axis(s.x as i32 - 0x8000, LEFT, RIGHT) | axis(s.y as i32 - 0x8000, UP, DOWN))
            };
            let kind = (id > 3) as usize;
            let of = |list: &[u8; 8]| (0..8).fold(0, |a, k| if raw >> list[k] & 1 != 0 { a | 1u16 << k } else { a });
            let usual = &ui::USUAL[kind];
            let mine: [u8; 8] = std::array::from_fn(|k| match cfg.pads[kind][k] { 0 => usual[k], n => n - 1 & 15 });
            // What was given to a button of the console does nothing else.
            let free = |b: u8| !mine.contains(&b);
            let cross_free = if kind == 0 { [UP, DOWN, LEFT, RIGHT].iter().enumerate().fold(0, |a, (k, b)| if free(k as u8) { a | cross & b } else { a }) } else { cross };
            self.now[self.count] = of(&mine) | cross_free | stick;
            self.menu |= of(usual) | cross | stick;
            self.both |= of(usual) & (MODE | START) == MODE | START;
            for (k, b) in [[10, 11], [6, 7]][kind].into_iter().enumerate() { self.pull[k] |= free(b) && raw >> b & 1 != 0; }
            let new = raw & !self.raw[id];
            if new != 0 { self.new = Some((kind as u8, new.trailing_zeros() as u8)); }
            self.raw[id] = raw;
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
/// Shape of the menus.
const MENUS: (i32, i32) = (16, 9);
/// Shape of a picture: the console fills the same place of the television with 256 or 320 dots.
fn shape(s: &Source) -> (i32, i32) { (2048, 7 * s.h as i32) }
/// Where it goes. `exact`: all its dots of the same size, if there is room.
fn place(cw: i32, ch: i32, s: &Source, exact: bool) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = fit(cw, ch, shape(s));
    let (dw, dh) = (s.w as i32, s.h as i32);
    if !exact || w < dw || h < dh { return (x, y, w, h); }
    let tall = h / dh;
    // The nearest width: dots of the console are not square.
    let wide = ((w as i64 * tall as i64 * 2 / h as i64 + 1) / 2 * dh as i64 / dw as i64).max(0) as i32;
    let wide = [wide + 1, wide].into_iter().find(|&k| k * dw <= cw && ((k * dw) as i64 * h as i64) <= w as i64 * (tall * dh) as i64 * 9 / 8).unwrap_or(1).max(1);
    let (w, h) = (wide * dw, tall * dh);
    ((cw - w) / 2, (ch - h) / 2, w, h)
}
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
/// Where the player left the game.
fn left_path(id: &str) -> PathBuf { save_path(id, "quitte.etat") }
/// The settings, and those that the game has for itself.
fn keep(cfg: &Config, id: &str) {
    write_config(cfg);
    let own = save_path(id, "reglages");
    match cfg.write_own() { Some(t) => if let Err(e) = write_whole(&own, t.as_bytes()) { eprintln!("Reglages non enregistres ({}): {e}", own.display()); }, None => { let _ = std::fs::remove_file(own); } }
}
/// Takes those of the game, if it has some: `play` gives the others back.
fn enter(cfg: &mut Config, id: &str) { if let Ok(t) = std::fs::read_to_string(save_path(id, "reglages")) { cfg.enter(&t); } }
/// A picture of the game, written by a thread of its own; what to say of it.
fn capture(title: &str, (dots, wide): (Vec<u32>, usize)) -> String {
    let (y, mo, d, _, h, mi, s) = crate::local_time();
    let name = format!("{} {y}-{mo:02}-{d:02} {h:02}h{mi:02}-{s:02}.png", mods::safe(title, 80));
    let path = config_path().with_file_name("captures").join(&name);
    if std::fs::create_dir_all(path.with_file_name("")).is_err() { return tr("CAPTURE NON ENREGISTREE").into(); }
    std::thread::spawn(move || { if let Err(e) = write_whole(&path, &crate::png::write(&dots, wide)) { eprintln!("Capture non enregistree ({}): {e}", path.display()); } });
    say!("CAPTURE: {}", name)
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

struct Window { hwnd: Ptr, dib: Dib, filter: Filter, /** How pictures are shown; the glass of the tube; dots all of the same size. */ how: How, curve: bool, exact: bool, /** What goes over the picture. */ over: Vec<u32>, sound: Sound, mixer: Mixer, /** Small sounds of the program, over the game. */ voice: Vec<[i16; 2]>,
    pad: Pad, due: Instant, full: bool, place: [i32; 4], input: Input, held: u16, repeat: u32, keys: ui::Keys,
    /// The graphics card, how many times in a row it failed, and pictures to wait before it is tried again.
    gpu: Option<Gpu>, failed: u32, again: u32,
    /// Turns of the screen for the next picture, or 0 to wait with the clock; its rate and when it was read; whether it is followed.
    turns: u32, hz: u32, read: u32, judge: gpu::Judge, follows: bool, last: Instant, sync: bool,
    /// Where the mouse was last, in the window.
    cursor: [i32; 2],
    /// Once pictures were handed to Windows, nothing else can draw in the window; when the buttons are read.
    flipped: bool, /** A window over the other one for the usual way, once `flipped`; null without. */ pane: Ptr, late: Late,
    /// To measure: pictures left, and when each one went; the game is given the rate of the screen, whatever it is.
    test: Option<(u32, Vec<Instant>)>, fake: bool,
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
        Window { hwnd, dib, filter: Filter::default(), how: How::default(), curve: true, exact: false, over: vec![], sound: Sound { quick: true, short: None, wave: None, again: 0 }, mixer: Mixer::new(false), voice: vec![], pad: Pad::open(), due: Instant::now(), full: false, place: [0; 4], input: Input::default(), cursor: [-1; 2], held: 0, repeat: 0, keys: [0; 12], gpu: None, failed: 0, again: 0, turns: 0, hz: 0, read: 0, judge: gpu::Judge::default(), follows: true, last: Instant::now(), sync: true, flipped: false, pane: null(), late: Late::new(), test: None, fake: false, hidden: false, gun: false, rest: [0.0; 2], note: (String::new(), 0), effect: None, ra: Ra::start(), art: Art::start(config_path().with_file_name("jaquettes")) }
    }

    /// Reads messages into `input`; false once the window is closed.
    unsafe fn poll(&mut self, cfg: &mut Config) -> bool {
        if let Some((left, all)) = &mut self.test { all.push(Instant::now()); if *left == 0 { return false; } *left -= 1; }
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
                        0x09 => i.menu |= new, 0x70 => i.f1 |= new, 0x21 => i.page_up = true, 0x22 => i.page_down = true, 0x08 => i.erase = true,
                        _ => {}
                    }
                }
                // The mouse in the menus. Windows also says that it moved when it did not.
                0x200 | 0x201 | 0x204 => {
                    let at = [m.l as i16 as i32, (m.l >> 16) as i16 as i32];
                    if m.msg != 0x200 || at != self.cursor {
                        let mut rc = [0; 4];
                        GetClientRect(self.hwnd, &mut rc);
                        let (x, y, _, h) = fit(rc[2], rc[3], MENUS);
                        if h > 0 { i.mouse = Some([at[0] - x, at[1] - y].map(|v| v as f32 * 640.0 / h as f32).into()); }
                    }
                    self.cursor = at;
                    i.click |= m.msg == 0x201; i.away |= m.msg == 0x204;
                }
                0x20A => if (m.w >> 16) as i16 > 0 { i.up = true } else { i.down = true }, // the wheel
                0x102 => if let Some(c) = char::from_u32(m.w as u32) { if !c.is_control() { i.text.push(c); } },
                _ => {}
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if cfg.full != self.full { self.set_full(cfg.full); }
        // Keys left as they were follow their place on this keyboard.
        for (k, o) in self.keys.iter_mut().enumerate() { *o = if cfg.keys[k] != 0 { cfg.keys[k] } else { usual(ui::PLACES[k]) }; }
        self.pad.poll(cfg);
        self.input.pad = if self.front() { self.pad.new } else { None };
        self.dress(cfg);
        if self.sync != cfg.sync { (self.sync, self.follows, self.failed, self.again) = (cfg.sync, true, 0, 0); }
        if !self.sync && !self.flipped { self.gpu = None; }
        true
    }

    /// As the player wants the games.
    fn dress(&mut self, cfg: &Config) { (self.how, self.curve, self.exact, self.sound.quick) = (How { kind: cfg.filter, force: cfg.force, melt: cfg.melt }, cfg.curve, cfg.exact, cfg.quick); }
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
        let (x, y, w, h) = place(rc[2], rc[3], dots, self.exact);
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
        let b = if self.front() { self.pad.menu } else { 0 };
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
        let (_, _, w, h) = place(rc[2].max(1), rc[3].max(1), s, self.exact);
        self.through(s, (w as usize, h as usize))
    }
    /// The same at another size.
    fn through(&mut self, s: &Source, to: (usize, usize)) -> (Vec<u32>, usize) {
        let (w, _, dots) = self.filter.apply(self.how, s, to);
        (dots.to_vec(), w)
    }
    /// What goes over the picture of the game, `w` dots wide.
    fn lay(&mut self, dots: &mut [u32], w: usize) {
        if self.note.1 > 0 { self.note.1 -= 1; ui::stamp(dots, w, &self.note.0); }
        if self.effect.as_mut().is_some_and(|e| !e.draw(dots, w)) { self.effect = None; }
        if self.ra.toasts.front_mut().is_some_and(|t| !t.draw(dots, w, &self.ra.badges)) { self.ra.toasts.pop_front(); }
    }
    unsafe fn show(&mut self, s: &Source) { self.put(s, false); }
    unsafe fn put(&mut self, s: &Source, menu: bool) {
        let mut rc = [0; 4];
        GetClientRect(self.hwnd, &mut rc);
        let (cw, ch) = (rc[2], rc[3]);
        let (x, y, w, h) = if menu { fit(cw, ch, MENUS) } else { place(cw, ch, s, self.exact) };
        if w <= 0 || h <= 0 { return; }
        let over = self.note.1 > 0 || self.effect.is_some() || !self.ra.toasts.is_empty();
        if self.sync && self.failed < 3 || self.flipped {
            if self.again > 0 { self.again -= 1; } else if self.gpu.is_none() {
                // Once pictures were handed over, Windows no longer shows those that are copied.
                self.gpu = Gpu::open(self.hwnd, cw as u32, ch as u32, self.turns > 0).filter(|g| g.flips || !self.flipped);
                if self.gpu.is_none() { self.lost(); }
                self.flipped |= self.gpu.as_ref().is_some_and(|g| g.flips);
            }
        }
        if !self.sync && !self.flipped { self.gpu = None; }
        if self.gpu.as_ref().is_some_and(|g| g.able()) {
            // The card does the rest: only what goes over the picture is made at the size of the window.
            let (tw, th) = if h > 1440 { ((w * 1440 / h) as usize, 1440) } else { (w as usize, h as usize) };
            if over {
                let mut sheet = std::mem::take(&mut self.over);
                sheet.clear();
                sheet.resize(tw * th, 0xFF00_0000);
                self.lay(&mut sheet, tw);
                self.over = sheet;
            }
            let (wide, dots) = self.filter.plain(self.how, s);
            let raw = Raw { dots, wide, kind: self.how.kind, cells: (s.w, s.h), curve: self.curve, over: over.then_some((&self.over[..], tw)) };
            if self.gpu.as_mut().is_some_and(|g| g.finish(&raw, (x, y, w, h), (cw as u32, ch as u32), self.turns)) { self.shown(); return; }
            self.lost();
        }
        self.filter.apply(self.how, s, (w as usize, h as usize));
        if over {
            let (pw, _, dots) = self.filter.apply(self.how, s, (w as usize, h as usize));
            let mut dots = dots.to_vec();
            self.lay(&mut dots, pw);
            self.filter.put(dots);
        }
        let (pw, _, dots) = self.filter.made();
        if let Some(g) = &mut self.gpu {
            if g.show(dots, pw, (x, y, w, h), (cw as u32, ch as u32), self.turns) { self.shown(); return; }
            // The card was taken away, or Windows sleeps: the usual way until it is back.
            self.lost();
        }
        let (pw, ph, dots) = self.filter.made();
        (self.dib.w, self.dib.h) = (pw as i32, -(ph as i32));
        if self.flipped {
            // Its own top window: Windows draws a child in the picture of its parent, hidden too. WS_EX_NOACTIVATE; WS_POPUP, WS_DISABLED.
            if self.pane.is_null() { let class = "STATIC\0".encode_utf16().collect::<Vec<u16>>(); self.pane = CreateWindowExW(0x0800_0000, class.as_ptr(), null(), 0x8800_0000, 0, 0, cw, ch, self.hwnd, null(), null(), null()); }
            let mut at = [0; 2];
            ClientToScreen(self.hwnd, &mut at);
            // SWP_SHOWWINDOW, SWP_NOACTIVATE, SWP_NOZORDER.
            SetWindowPos(self.pane, null(), at[0], at[1], cw, ch, 0x54);
        }
        let on = if self.pane.is_null() { self.hwnd } else { self.pane };
        let dc = GetDC(on);
        SetStretchBltMode(dc, 3);
        StretchDIBits(dc, x, y, w, h, 0, 0, pw as i32, ph as i32, dots.as_ptr().cast(), &self.dib, 0, 0x00CC_0020);
        for (bx, by, bw, bh) in [(0, 0, x, ch), (x + w, 0, cw - x - w, ch), (0, 0, cw, y), (0, y + h, cw, ch - y - h)] {
            if bw > 0 && bh > 0 { PatBlt(dc, bx, by, bw, bh, 0x42); }
        }
        ReleaseDC(on, dc);
    }
    /// No card for now: asked again in a second, then less and less often.
    fn lost(&mut self) { (self.gpu, self.again, self.failed, self.turns) = (None, 60 << self.failed.min(5), self.failed + 1, 0); }
    /// The card took a picture.
    fn shown(&mut self) {
        self.failed = 0;
        if !self.pane.is_null() { unsafe { DestroyWindow(std::mem::replace(&mut self.pane, null())); } }
        if let Some(g) = &self.gpu { self.late.made(g.ready); }
    }
    /// The size at which the menu is drawn: that of its place in the window, or 1080 lines, stretched on larger ones.
    unsafe fn room(&self) -> (usize, usize) {
        let mut rc = [0; 4];
        GetClientRect(self.hwnd, &mut rc);
        let (_, _, w, h) = fit(rc[2].max(1), rc[3].max(1), MENUS);
        if h > 1080 { (1920, 1080) } else { (w.max(1) as usize, h.max(1) as usize) }
    }
    /// Menus stay sharp, whatever the filter of the games: a picture `wide` dots wide.
    unsafe fn menus(&mut self, dots: &[u32], wide: usize) {
        self.how = How::default();
        let h = dots.len() / wide;
        self.put(&Source { dots, stride: wide, sub: 0, left: 0, w: wide, h, scale: &vec![(1, 1); h] }, true);
    }

    /// Whether a picture of that color can be seen in the middle of the window.
    #[cfg(windows)]
    unsafe fn seen(&mut self, color: u32) -> bool {
        let dots = vec![color; ui::PW * ui::PH];
        self.how = How::default();
        for _ in 0..3 { self.show(&Source { dots: &dots, stride: ui::PW, sub: 0, left: 0, w: ui::PW, h: ui::PH, scale: &[(1, 1); ui::PH] }); std::thread::sleep(Duration::from_millis(60)); }
        let mut rc = [0; 4];
        GetWindowRect(self.hwnd, &mut rc);
        let dc = GetDC(null());
        let c = GetPixel(dc, (rc[0] + rc[2]) / 2, (rc[1] + rc[3]) / 2);
        ReleaseDC(null(), dc);
        c == (color & 0xFF) << 16 | color & 0xFF00 | color >> 16 & 0xFF
    }

    /// The sound of a picture, with the small sounds of the program over it.
    unsafe fn hear(&mut self, pcm: &[[i16; 2]], volume: u8) {
        self.mixer.run(pcm);
        let n = self.voice.len().min(self.mixer.out.len());
        for (o, v) in self.mixer.out.iter_mut().zip(self.voice.drain(..n)) { for k in 0..2 { o[k] = o[k].saturating_add(v[k]); } }
        self.sound.play(&self.mixer.out, volume);
    }
    /// The game is stopped: only the small sounds.
    unsafe fn hush(&mut self, volume: u8) { self.sound.rest(); if !self.voice.is_empty() { self.hear(&[[0; 2]; 888], volume); } }
    /// Until the next picture, `period` after this one. `sound`: its queue is followed too.
    unsafe fn wait(&mut self, period: Duration, sound: bool) {
        // The sound card has its own clock: follow it, so that its queue never runs dry nor overflows.
        let more = if sound { self.sound.ahead() } else { 0.0 };
        if self.turns > 0 { if let Some(g) = &self.gpu { g.turn(); } }
        let took = self.last.elapsed().as_secs_f64() / period.as_secs_f64();
        if self.turns > 0 {
            // The screen kept the time, unless the window is hidden or the driver does not wait.
            if took < 0.6 { std::thread::sleep(period.mul_f64(1.0 - took)); }
            self.late.came(took, self.turns);
            if !self.judge.sees(took) { self.follows = false; }
            self.due = Instant::now();
        } else {
            self.due += period.mul_f64(1.0 + more / 200.0);
            match self.due.checked_duration_since(Instant::now()) { Some(d) => std::thread::sleep(d), None => self.due = Instant::now() }
        }
        self.last = Instant::now();
        if self.read == 0 { (self.read, self.hz) = (120, self.rate()); }
        self.read -= 1;
        let turns = if self.sync && self.gpu.is_some() && self.follows { gpu::turns(self.hz, 1.0 / period.as_secs_f64()) } else { 0 };
        if turns != self.turns { (self.turns, self.judge) = (turns, gpu::Judge::default()); }
        // As the picture keeps the time of the screen, it is the sound that bends: a third of a percent, that no ear tells.
        let pace = if turns > 0 { (self.hz as f64 / turns as f64 * period.as_secs_f64()) as f32 * (1.0 + more as f32 / 300.0) } else { 1.0 };
        self.mixer.step = self.mixer.usual * pace;
    }
    /// Then until the last moment to read the buttons, if the screen sets the pace: see `Late`. The next picture is due at its next turn.
    fn linger(&mut self, period: Duration) {
        let held = self.turns > 0 && self.gpu.as_ref().is_some_and(|g| g.tells());
        if held { std::thread::sleep((self.last + self.late.rest(period.as_secs_f64() / self.turns as f64)).saturating_duration_since(Instant::now())); }
        self.late.reads(held);
    }
}
/// The key at a place of the keyboard; beyond 0x100, those of the arrows.
pub fn usual(place: u16) -> u16 { match place { 0x148 => 0x26, 0x150 => 0x28, 0x14B => 0x25, 0x14D => 0x27, p => unsafe { MapVirtualKeyW(p as u32, 1) as u16 } } }

/// `place`: number in `ui::PLACE`; the one of the game is told by its name, or else by its header.
pub fn open(e: &Entry, place: u8) -> Result<Console, String> {
    let mut c = Console::new(e.read()?)?;
    c.place(if place == 0 { e.kind } else { place });
    Ok(c)
}

/// Plays until the user leaves; false if the window was closed.
unsafe fn play(w: &mut Window, cfg: &mut Config, c: &mut Console, e: &Entry, from: From) -> bool {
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
        w.voice = crate::menu::saved(RATE);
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
                w.voice = crate::menu::loaded(RATE);
                w.ra.book.restart();
            }
            Ok((_, Err(why))) => w.say(why),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => w.say(tr("AUCUN ETAT SAUVE")),
            Err(_) => w.say(tr("ETAT ILLISIBLE")),
        }
    };
    let look = |cfg: &Config| Look { tint: cfg.tint, all: cfg.all, chip: cfg.chip, loud: [cfg.fm, cfg.psg, cfg.dac].map(i32::from), six: cfg.six, turn: ui::CPU[cfg.cpu as usize].1 };
    let mut looks = look(cfg);
    let device = crate::ports::device(&c.rom);
    if let Ok(t) = std::fs::read_to_string(save_path(id, "codes")) { c.cheat(Cheats::read(&t)); }
    let hz = if w.fake { w.rate() } else { 0 };
    let period = if hz > 0 { Duration::from_secs_f64(1.0 / hz as f64) } else { period(c) };
    w.mixer = Mixer::new(c.europe());
    c.look(&looks);
    w.effect = None;
    w.ra.open(cfg, e);
    crash::playing(&title, Some(c));
    if let Some(p) = crash::found(&crash_path()) { w.say(&say!("ARRET LA DERNIERE FOIS: {}", p.file_name().unwrap_or_default().to_string_lossy())); }
    if !cfg.mouse && device != Plug::Pads { w.say(tr(if device == Plug::Mouse { "JEU A LA SOURIS: VOIR REGLAGES" } else { "JEU AU PISTOLET: VOIR REGLAGES" })); }
    match from {
        From::State => load(w, c, slot),
        From::Left => match std::fs::read(left_path(id)).map(|d| c.load(&d)) { Ok(Ok(())) => {} Ok(Err(why)) => w.say(why), Err(_) => w.say(tr("ETAT ILLISIBLE")) },
        From::Start => {}
    }
    // Unless there is something else to say.
    if w.note.1 == 0 { w.say(tr("F1: MENU")); }
    let mut pause: Option<Pause> = None;
    // The game behind the menu, and the settings that made it.
    let mut behind = (None, vec![]);
    let (mut screen, mut clock) = (vec![], Clock::default());
    let (mut tick, mut combo) = (0u32, false);
    // The window was in front on the last picture of the game.
    let mut was_front = false;
    // Pictures shown for each one played, and whether the player asks for them one by one.
    let (mut slow, mut single) = (1u32, false);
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
            for b in p.wanted(cfg, &w.ra.book) { w.ra.badge(&b); }
            w.art.poll(if cfg.covers { vec![e.name.clone()] } else { vec![] });
            let choice = p.update(&w.input, cfg, (&w.ra.book, &w.ra.badges, &w.art.map), &clock);
            // The same picture with other settings: played once more, then taken back.
            if looks != look(cfg) { looks = look(cfg); c.look(&looks); c.put(&mut now); c.play([0; 4], false); c.take(&now); behind.0 = None; }
            let (wide, high) = w.room();
            let size = Some(((cfg.filter, cfg.force, cfg.melt, cfg.exact), (wide, high)));
            let new = behind.0 != size;
            if new {
                w.dress(cfg);
                let from = c.screen.source();
                let (x, y, gw, gh) = place(wide as i32, high as i32, &from, cfg.exact);
                let shot = w.through(&from, (gw.max(1) as usize, gh.max(1) as usize));
                behind = (size, vec![0; wide * high]);
                ui::behind(&mut behind.1, wide, [x, y, gw, gh], &shot);
            }
            if new || p.moves() {
                screen.clone_from(&behind.1);
                p.draw(&mut screen, wide, cfg, (&w.ra.book, &w.ra.badges, &w.art.map), &clock);
            }
            w.menus(&screen, wide);
            w.hush(cfg.volume);
            w.wait(TICK, false);
            w.dress(cfg);
            if p.cheats != c.codes {
                c.cheat(p.cheats.clone());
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
            if pause.is_none() { keep(cfg, id); }
            continue;
        }
        if looks != look(cfg) { looks = look(cfg); c.look(&looks); }
        // Keys the game uses are left to it.
        let used = w.keys;
        let free = |k: u16| !used.contains(&k);
        match w.input.key { Some(0x74) if free(0x74) => save(w, c, slot), Some(0x76) if free(0x76) => load(w, c, slot),
            // The next place for F5 and F7.
            Some(0x75) if free(0x75) => { slot = (slot + 1) % ui::SLOTS; w.say(&say!("EMPLACEMENT {}: {}", slot + 1, tr(if state_path(id, slot).is_file() { "OCCUPE" } else { "VIDE" }))); }
            Some(0x7B) if free(0x7B) => { let shot = w.shot(&c.screen.source()); w.say(&capture(&title, shot)); } _ => {} }
        // F8: slower, then as usual; F9: one picture more.
        let mut one = false;
        match w.input.key {
            Some(0x77) if free(0x77) => { slow = if single { 1 } else { slow % 4 * 2 }; if slow == 0 { slow = 1; } single = false; w.note = if slow > 1 { (say!("RALENTI X1/{}", slow), 60) } else { (String::new(), 0) }; }
            Some(0x78) if free(0x78) => { if !single { w.note = (tr("F9: SUIVANTE  F8: REPRENDRE").into(), 120); } (single, one) = (true, true); }
            _ => {}
        }
        if w.effect.as_ref().is_some_and(|e| e.holds()) {
            w.show(&c.screen.source());
            w.hush(cfg.volume);
            w.wait(period, false);
            continue;
        }
        let mut b = w.buttons(cfg.second);
        // Buttons that fire by themselves: two pictures down, two up.
        if count & 2 != 0 { for b in &mut b { *b &= !cfg.auto; } }
        for k in 0..4 { stale[k] &= b[k]; }
        // Backspace or the left trigger goes back in time, Tab or the right one runs faster.
        let front = w.front();
        let held = |k: u16, pull: bool| front && (pull || free(k) && GetAsyncKeyState(k as i32) < 0);
        let (back, fast) = (held(0x08, w.pad.pull[0]), held(0x09, w.pad.pull[1]));
        // F1 or Escape, or Mode and Start together on a pad.
        let both = w.pad.both;
        // Going to another window opens the menu, if the player wants it.
        let left = was_front && !front && cfg.rest;
        was_front = front;
        if w.input.f1 || w.input.back || both && !combo || left { w.held = w.pad.menu; w.effect = None; w.note.1 = 0; behind.0 = None; clock.rest(); w.voice = crate::menu::opening(RATE); pause = Some(Pause::new(title.clone(), if cfg.covers { e.name.clone() } else { String::new() }, slots(id), slot, c.codes.clone(), cfg, both)); }
        combo = both;
        let keys = std::array::from_fn(|k| b[k] & !stale[k]);
        if !back && !fast && (single && !one || !single && tick % slow != 0) {
            w.show(&c.screen.source());
            w.hush(cfg.volume);
            w.wait(period, false);
            continue;
        }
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
            if c.codes.active() == 0 && w.ra.frame(c, cfg) { w.voice = ui::chime(RATE); keep(cfg, id); }
            if count % Rewind::EVERY == 0 { past.push(c); }
        }
        let usual = !fast && !back && !single && slow == 1;
        if usual { w.hear(&c.pcm, cfg.volume); } else { w.sound.rest(); }
        // The game answers some pictures late: that much is played ahead, shown, then taken back.
        if ahead > 0 {
            c.put(&mut now);
            for k in 1..=ahead { c.play(keys, k < ahead); }
        }
        w.show(&c.screen.source());
        clock.beat();
        if ahead > 0 { c.take(&now); }
        w.wait(period, usual);
        if !fast { w.linger(period); }
    };
    w.effect = None;
    w.pointer(Plug::Pads, &c.screen.source());
    w.voice.clear();
    w.ra.close();
    crash::playing("", None);
    // The second call waits for the first, and tries again if it failed.
    battery.keep(c);
    if !battery.keep(c) && !battery.keep(c) { eprintln!("Sauvegarde impossible ({})", battery.path.display()); }
    // Not for a game only looked at.
    if cfg.resume && count > 300 { let _ = write_whole(&left_path(id), &c.save()); }
    keep(cfg, id);
    cfg.leave();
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
    enter(&mut cfg, &e.id());
    let mut c = open(&e, cfg.place)?;
    cfg.full = true;
    let left = cfg.resume && left_path(&e.id()).exists();
    unsafe {
        let mut w = Window::open(&e.name);
        if left { w.say(tr("REPRISE DE LA PARTIE. POUR RECOMMENCER: ECHAP")); }
        play(&mut w, &mut cfg, &mut c, &e, if left { From::Left } else { From::Start });
        DestroyWindow(w.hwnd);
    }
    Ok(())
}

/// --window <game> <pictures> [filter] [sync] [tot] [fixe]: as it is played, on the screen; then how regular the pictures were. `fake`: at the rate of the screen,
/// to try the synchronisation anywhere.
pub fn measure(path: &Path, n: u32, filter: Option<u8>, fake: bool, early: bool, still: bool) {
    let e = Entry::from(path);
    let (mut cfg, mut c) = (read_config(), match open(&e, 0) { Ok(c) => c, Err(why) => return println!("{why}") });
    unsafe {
        let mut w = Window::open(&e.name);
        (w.test, w.fake, cfg.full, cfg.resume) = (Some((n, vec![])), fake, true, false);
        if let Some(f) = filter { cfg.filter = f; }
        (w.late.off, w.late.still) = (early, still);
        // Nothing stops the game while it is measured.
        cfg.rest = false;
        play(&mut w, &mut cfg, &mut c, &e, From::Start);
        // The first second starts everything.
        let all: Vec<f64> = w.test.take().map_or(vec![], |t| t.1).windows(2).skip(60).map(|t| (t[1] - t[0]).as_secs_f64() * 1000.0).collect();
        let mean = all.iter().sum::<f64>() / all.len().max(1) as f64;
        let off = |by: f64| all.iter().filter(|t| (*t - mean).abs() > by).count();
        println!("image={} ecran={} par_image={} moyenne={mean:.2} pire={:.2} ecarts_1ms={} ecarts_5ms={} sur={} son={} avance_son={:.1} {}", match &w.gpu { Some(g) if g.flips => "direct3d_echange", Some(_) => "direct3d_copie", None => "gdi" }, w.hz, w.turns, all.iter().fold(0.0, |a, &b| b.max(a)), off(1.0), off(5.0), all.len(), match (&w.sound.short, &w.sound.wave) { (Some(_), _) => "court", (_, Some(_)) => "ancien", _ => "aucun" }, w.sound.ahead(), w.late);
        // The card goes away, then comes back: each time, a picture of one color must be on the screen.
        #[cfg(windows)]
        {
            w.effect = None; w.note.1 = 0; w.ra.toasts.clear();
            w.lost();
            let gone = w.seen(0x00C0_4020);
            w.again = 0;
            println!("sans_carte={gone} carte_revenue={} {}", w.seen(0x0020_40C0), if w.gpu.is_some() { "carte" } else { "gdi" });
        }
        DestroyWindow(w.hwnd);
    }
}

/// `dir`: a folder or an archive to look into, instead of the usual one.
pub fn launcher(dir: Option<&Path>) {
    let mut cfg = read_config();
    if let Some(d) = dir { cfg.dir = std::path::absolute(d).unwrap_or(d.into()); }
    let games = |dir: &Path| if dir.as_os_str().is_empty() { vec![] } else { Library::scan(dir).games.into_iter().map(|entry| Game { entry, state: false, left: false }).collect::<Vec<_>>() };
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
        // The settings are drawn on the launcher as it was when they opened, at the size of the window.
        let (mut under, mut over): ((Option<(usize, usize)>, Vec<u32>), Vec<u32>) = ((None, vec![]), vec![]);
        while w.poll(&mut l.cfg) {
            w.pad_input();
            if w.ra.poll(&mut l.cfg, None).is_some() || l.cfg.said == "CONNECTE" { l.cfg.said = tr("Connexion réussie").into(); write_config(&l.cfg); }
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
                Order::Play(e, from) => {
                    preview = None;
                    write_config(&l.cfg);
                    enter(&mut l.cfg, &e.id());
                    match open(&e, l.cfg.place) {
                        Ok(mut c) => { l.status.clear(); l.cfg.full = true; if !play(&mut w, &mut l.cfg, &mut c, &e, from) { break; } }
                        Err(why) => { l.cfg.leave(); l.status = why.replace('\n', " "); }
                    }
                    w.due = Instant::now();
                    l.filter();
                }
            }
            if let Some(Ok(r)) = web.as_ref().map(|w| w.try_recv()) { web = None; l.found(r); }
            if l.still % 30 == 0 { if let Some(g) = l.selected_mut() { let id = g.entry.id(); (g.state, g.left) = (latest(&id).is_some(), left_path(&id).exists()); } }
            // Half a second on the same game starts its preview.
            let chosen = l.selected().map(|g| &g.entry);
            if preview.as_ref().map(|p| &p.0) != chosen { preview = None; }
            if let (None, Some(e), true) = (&preview, chosen, l.still > 30) {
                let mut c = open(e, l.cfg.place);
                if let Ok(c) = &mut c { c.look(&Look { tint: l.cfg.tint, all: l.cfg.all, chip: 2, loud: [10; 3], six: l.cfg.six, turn: 7 }); }
                // Where the player left, if there is a state.
                resumed = c.as_mut().is_ok_and(|c| l.cfg.resume && std::fs::read(left_path(&e.id())).is_ok_and(|d| c.load(&d).is_ok()) || latest(&e.id()).is_some_and(|k| read_state(&e.id(), k).is_ok_and(|d| c.load(&d.0).is_ok())));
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
            // The settings come over the launcher as it was.
            let size = w.room();
            if l.board().is_none() || under.0 != Some(size) { l.draw(&mut screen, shown.as_ref().map_err(|e| *e), &w.art.map); }
            if let Some(b) = l.board() {
                let new = under.0 != Some(size);
                if new { under = (Some(size), vec![0; size.0 * size.1]); ui::behind(&mut under.1, size.0, [0, 0, size.0 as i32, size.1 as i32], &(screen.to_vec(), ui::PW)); }
                if new || b.moves() { over.clone_from(&under.1); b.draw(&mut over, size.0, &l.cfg); }
                w.menus(&over, size.0);
            } else { under.0 = None; w.menus(&screen[..], ui::PW); }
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
