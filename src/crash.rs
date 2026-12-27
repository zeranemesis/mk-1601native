//! What is written when the program stops by itself: the game, the version, the place. Nothing is sent anywhere.
use std::{ffi::c_void, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed}, Mutex, OnceLock}};

static TO: OnceLock<PathBuf> = OnceLock::new();
/// What runs: the name of the game, and its console.
static GAME: Mutex<String> = Mutex::new(String::new());
static CONSOLE: AtomicPtr<crate::md::Md> = AtomicPtr::new(std::ptr::null_mut());
static DONE: AtomicBool = AtomicBool::new(false);

#[repr(C)]
struct Record { code: u32, flags: u32, next: *const Record, at: usize, count: u32, more: [usize; 15] }
#[repr(C)]
struct Pointers { record: *const Record, context: *const u8 }
type Handler = unsafe extern "system" fn(*const Pointers) -> i32;
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn AddVectoredExceptionHandler(first: u32, f: Handler) -> *const c_void;
    fn SetUnhandledExceptionFilter(f: Handler) -> *const c_void;
    fn SetThreadStackGuarantee(n: *mut u32) -> i32;
    fn GetModuleHandleExW(how: u32, at: usize, m: *mut usize) -> i32;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetModuleFileNameW(m: usize, to: *mut u16, n: u32) -> u32;
}

/// `to`: the file of the report.
pub fn watch(to: PathBuf) {
    let _ = TO.set(to);
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| { write(&format!("arret du programme : {p}")); usual(p); }));
    // Room left to write when it is the stack that is full.
    unsafe { SetThreadStackGuarantee(&mut 0x1_0000); AddVectoredExceptionHandler(0, first); SetUnhandledExceptionFilter(last); }
}
pub fn playing(name: &str, c: Option<&mut crate::md::Md>) {
    if let Ok(mut g) = GAME.lock() { *g = name.into(); }
    CONSOLE.store(c.map_or(std::ptr::null_mut(), |c| c), Relaxed);
}
/// The report of the last time, put aside so that it is told once.
pub fn found(at: &Path) -> Option<PathBuf> {
    let kept = at.with_file_name("dernier-plantage.txt");
    std::fs::rename(at, &kept).ok().map(|_| kept)
}

fn write(what: &str) {
    if DONE.swap(true, Relaxed) { return; }
    let Some(to) = TO.get() else { return };
    let (y, mo, d, _, h, mi, s) = crate::local_time();
    let game = GAME.try_lock().map_or(String::new(), |g| g.clone());
    let mut t = format!("mk-1601native {}\n{d:02}/{mo:02}/{y} {h:02}:{mi:02}:{s:02}\njeu : {}\n{what}\n", env!("CARGO_PKG_VERSION"), if game.is_empty() { "aucun" } else { &game });
    let c = CONSOLE.load(Relaxed);
    // The console never moves, and is forgotten before it goes.
    if !c.is_null() { let c = unsafe { &*c }; t += &format!("68000 : bloc {:06X}, Z80 : bloc {:04X}, image {}, ligne {}, derniere faute {} en {:06X}\n", c.cpu.key & 0xFF_FFFF, c.z.key & 0xFFFF, c.vdp.frame, c.vdp.y, c.fault.0, c.fault.1); }
    if let Some(d) = to.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(to, t);
}

/// The module that holds an address.
unsafe fn module(at: usize) -> usize { let mut m = 0; if GetModuleHandleExW(6, at, &mut m) == 0 { 0 } else { m } }
unsafe fn tell(p: *const Pointers) {
    let r = &*(*p).record;
    let m = module(r.at);
    let place = if m == 0 { format!("code traduit, {:X}", r.at) } else {
        let mut name = [0; 260];
        let n = GetModuleFileNameW(m, name.as_mut_ptr(), 260) as usize;
        // The name of the file alone: its folder may hold the name of someone.
        let name = String::from_utf16_lossy(&name[..n]);
        format!("{}+{:X}", name.rsplit(['\\', '/']).next().unwrap_or(""), r.at - m)
    };
    let touched = if r.code == 0xC000_0005 && r.count >= 2 { format!(", {} {:X}", match r.more[0] { 0 => "lecture en", 1 => "ecriture en", _ => "execution en" }, r.more[1]) } else { String::new() };
    // In the state of the processor: the first register at 0x78, sixteen of them, and where it was.
    const NAMES: [&str; 17] = ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "rip"];
    let regs = NAMES.iter().enumerate().map(|(k, n)| format!("{n}={:X}", (*p).context.add(0x78 + k * 8).cast::<u64>().read_unaligned())).collect::<Vec<_>>().join(" ");
    write(&format!("exception {:08X} dans {place}{touched}\n{regs}", r.code));
}
/// Before anyone else: the translated code has no table for Windows to climb out of, which may then end the program without a word.
/// What happens inside another library is left to it: some expect it.
unsafe extern "system" fn first(p: *const Pointers) -> i32 {
    let r = &*(*p).record;
    if matches!(r.code, 0xC000_0005 | 0xC000_0006 | 0xC000_001D | 0xC000_0094 | 0xC000_0096 | 0xC000_00FD) { let m = module(r.at); if m == 0 || m == GetModuleHandleW(std::ptr::null()) { tell(p); } }
    0
}
unsafe extern "system" fn last(p: *const Pointers) -> i32 { tell(p); 0 }
