//! What the program asks of Windows, given by Linux. The same files are in every engine: a change goes to all of them.
//! The functions of Windows that the rest of the program declares are defined here under the same names, over SDL2, which nearly every
//! Linux has. It is looked up at run time: the program starts and says what is missing without it.
#![allow(non_snake_case, clippy::missing_safety_doc)]
mod crash;
pub mod gl;
pub mod image;
mod keys;
pub mod net;
mod pads;
pub mod sdl;
pub mod short;
mod sound;
mod window;

use std::{ffi::{c_char, c_int, c_void, CStr, OsStr}, path::{Path, PathBuf}, process::Command};

pub type Ptr = *const c_void;

extern "C" {
    fn dlopen(name: *const c_char, how: c_int) -> Ptr;
    fn dlsym(library: Ptr, name: *const c_char) -> Ptr;
    fn localtime_r(t: *const i64, to: *mut Moment) -> Ptr;
    fn statvfs(path: *const c_char, to: *mut [u64; 16]) -> c_int;
    fn _exit(code: c_int) -> !;
}

/// A window for the tests.
#[cfg(test)]
pub unsafe fn window(w: i32, h: i32) -> Ptr { window::open("", 0, w, h) }

/// The first of these libraries that is there; null for none.
pub(crate) fn library(names: &[&CStr]) -> Ptr { names.iter().map(|n| unsafe { dlopen(n.as_ptr(), 2) }).find(|p| !p.is_null()).unwrap_or(std::ptr::null()) }
pub(crate) unsafe fn symbol(library: Ptr, name: &CStr) -> Ptr { dlsym(library, name.as_ptr()) }

/// Text of Windows, up to its end mark.
pub(crate) unsafe fn text(s: *const u16) -> String { if s.is_null() { return String::new(); } String::from_utf16_lossy(&(0..).map(|k| *s.add(k)).take_while(|&c| c != 0).collect::<Vec<_>>()) }

/// Once, before anything else: the rest of the program finds its folders where Windows would tell them.
pub fn start() {
    let set = |name: &str| std::env::var_os(name).filter(|d| Path::new(d).is_absolute()).map(PathBuf::from);
    let Some(home) = set("HOME") else { return };
    // Settings, saved games and covers: $XDG_DATA_HOME, or ~/.local/share.
    if std::env::var_os("APPDATA").is_none() { std::env::set_var("APPDATA", set("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"))); }
    if std::env::var_os("USERPROFILE").is_none() { std::env::set_var("USERPROFILE", home); }
}

/// The program that reads the 7z and rar archives, as `tar` does on Windows: that of libarchive, or `tar` itself when it is the same one.
pub fn tar() -> Command {
    let there = |name: &str| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()));
    Command::new(if there("bsdtar") { "bsdtar" } else { "tar" })
}

/// Names of files come from people who use Windows: `\` parts them, and capitals do not count.
pub fn find(dir: &Path, name: &str) -> PathBuf {
    let mut at = dir.to_path_buf();
    for part in name.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        let exact = at.join(part);
        at = if exact.exists() { exact } else {
            std::fs::read_dir(&at).into_iter().flatten().flatten().find(|f| f.file_name().to_string_lossy().to_lowercase() == part.to_lowercase()).map_or(exact, |f| f.path())
        };
    }
    at
}

/// Where to look for games first, as Windows has its drives: the folder of the player, the disks and keys plugged in, then everything.
pub fn drives() -> Vec<String> {
    let user = std::env::var("USER").unwrap_or_default();
    let mut all: Vec<PathBuf> = std::env::var_os("HOME").map(PathBuf::from).into_iter().collect();
    for d in [PathBuf::from("/run/media").join(&user), PathBuf::from("/media").join(&user), "/run/media".into(), "/media".into(), "/mnt".into()] {
        let mut l: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_dir() && !p.ends_with(&user)).collect();
        l.sort();
        for p in l { if !all.contains(&p) { all.push(p); } }
    }
    all.push("/".into());
    all.iter().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()).collect()
}

/// As `std::os::windows` has them.
pub trait OsStrExt { fn encode_wide(&self) -> std::vec::IntoIter<u16>; }
impl OsStrExt for OsStr { fn encode_wide(&self) -> std::vec::IntoIter<u16> { self.to_string_lossy().encode_utf16().collect::<Vec<_>>().into_iter() } }
pub trait CommandExt { fn creation_flags(&mut self, flags: u32) -> &mut Self; }
impl CommandExt for Command { fn creation_flags(&mut self, _: u32) -> &mut Self { self } }

/// struct tm.
#[repr(C)]
#[derive(Default)]
struct Moment { parts: [c_int; 9], more: [usize; 2] }
#[no_mangle]
unsafe extern "system" fn GetLocalTime(to: *mut [u16; 8]) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut m = Moment::default();
    localtime_r(&(now.as_secs() as i64), &mut m);
    let [s, mi, h, d, mo, y, w, ..] = m.parts;
    to.write_unaligned([y + 1900, mo + 1, w, d, h, mi, s, now.subsec_millis() as c_int].map(|v| v as u16));
}
/// The number that Windows gives to the language of the player.
#[no_mangle]
extern "system" fn GetUserDefaultUILanguage() -> u16 {
    let said = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|n| std::env::var(n).ok()).find(|v| !v.is_empty()).unwrap_or_default();
    match said.get(..2) { Some("fr") => 0x0C, Some("es") => 0x0A, Some("de") => 0x07, Some("it") => 0x10, _ => 0x09 }
}
#[no_mangle]
unsafe extern "system" fn GetDiskFreeSpaceExW(dir: *const u16, mine: *mut u64, all: *mut u64, left: *mut u64) -> i32 {
    let Ok(dir) = std::ffi::CString::new(text(dir)) else { return 0 };
    let mut s = [0; 16];
    if statvfs(dir.as_ptr(), &mut s) != 0 { return 0; }
    let [_, unit, blocks, free, available, ..] = s;
    (*mine, *all, *left) = (available * unit, blocks * unit, free * unit);
    1
}
/// Shows a folder.
#[no_mangle]
unsafe extern "system" fn ShellExecuteW(_: Ptr, _: *const u16, file: *const u16, _: *const u16, _: *const u16, _: i32) -> Ptr {
    let _ = Command::new("xdg-open").arg(text(file)).spawn();
    33 as Ptr
}

// Nothing to do here: Linux neither slows the program down nor gives it a console.
#[no_mangle] extern "system" fn FreeConsole() -> i32 { 1 }
#[no_mangle] extern "system" fn timeBeginPeriod(_: u32) -> u32 { 0 }
#[no_mangle] extern "system" fn SetProcessInformation(_: isize, _: i32, _: Ptr, _: u32) -> i32 { 1 }
#[no_mangle] extern "system" fn SetErrorMode(_: u32) -> u32 { 0 }
#[no_mangle] extern "system" fn GetCurrentProcess() -> isize { -1 }
/// At once.
#[no_mangle] unsafe extern "system" fn TerminateProcess(_: isize, code: u32) -> i32 { _exit(code as c_int & 255) }

/// No library of Windows is here, but for the one that reads the pads.
#[no_mangle]
unsafe extern "system" fn LoadLibraryA(name: *const u8) -> Ptr { if CStr::from_ptr(name.cast()).to_bytes().starts_with(b"xinput") { 1 as Ptr } else { std::ptr::null() } }
#[no_mangle]
unsafe extern "system" fn LoadLibraryExA(name: *const u8, _: Ptr, _: u32) -> Ptr { LoadLibraryA(name) }
#[no_mangle]
unsafe extern "system" fn GetProcAddress(_: Ptr, name: *const u8) -> Ptr { if CStr::from_ptr(name.cast()) == c"XInputGetState" { pads::state as Ptr } else { std::ptr::null() } }
#[no_mangle] extern "system" fn WaitForSingleObject(_: Ptr, _: u32) -> u32 { 0 }
#[no_mangle] extern "system" fn CloseHandle(_: Ptr) -> i32 { 1 }

#[test]
fn files_named_by_windows_are_found() {
    let dir = std::env::temp_dir().join(format!("{}-find-{}", env!("CARGO_PKG_NAME"), std::process::id()));
    std::fs::create_dir_all(dir.join("Sons")).unwrap();
    std::fs::write(dir.join("Sons/Theme.OGG"), b"x").unwrap();
    assert_eq!(find(&dir, "sons\\theme.ogg"), dir.join("Sons/Theme.OGG"));
    assert_eq!(find(&dir, "sons/absent.ogg"), dir.join("Sons/absent.ogg"));
    let (mut mine, mut all, mut left) = (0, 0, 0);
    let name: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    assert!(unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut mine, &mut all, &mut left) } == 1 && mine <= left && left <= all && all > 0);
    std::fs::remove_dir_all(&dir).unwrap();
}
