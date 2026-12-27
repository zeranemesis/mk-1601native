//! Falls of the program, told as Windows tells them: `crash.rs` writes the same report.
use super::Ptr;
use std::{ffi::{c_char, c_int, c_void, CStr}, sync::atomic::{AtomicUsize, Ordering::Relaxed}};

type Handler = unsafe extern "system" fn(*const Both) -> i32;
/// EXCEPTION_RECORD.
#[repr(C)]
struct Record { code: u32, flags: u32, next: Ptr, at: usize, count: u32, more: [usize; 15] }
#[repr(C)]
struct Both { record: *const Record, context: *const u8 }
/// struct sigaction, and stack_t.
#[repr(C)]
struct Action { call: usize, mask: [u64; 16], flags: c_int, restore: usize }
#[repr(C)]
struct Stack { at: *mut u8, flags: c_int, size: usize }
#[repr(C)]
struct Info { file: *const c_char, base: usize, name: *const c_char, start: usize }
extern "C" {
    fn sigaction(n: c_int, new: *const Action, old: *mut Action) -> c_int;
    fn sigaltstack(new: *const Stack, old: *mut Stack) -> c_int;
    fn dladdr(at: usize, to: *mut Info) -> c_int;
}
/// Who is told: the first, then the last.
static TOLD: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
/// Illegal instruction, bus error, division, segmentation fault.
const SIGNALS: [(c_int, u32); 4] = [(4, 0xC000_001D), (7, 0xC000_0005), (8, 0xC000_0094), (11, 0xC000_0005)];

unsafe extern "C" fn fall(n: c_int, info: *const u8, context: *const u8) {
    // The next fall ends the program: the same one, once this function comes back.
    for (n, _) in SIGNALS { sigaction(n, &Action { call: 0, mask: [0; 16], flags: 0, restore: 0 }, std::ptr::null_mut()); }
    // The registers of ucontext_t: r8 to r15, rdi, rsi, rbp, rbx, rdx, rax, rcx, rsp, rip, flags, segments, error.
    let reg = |k: usize| context.add(40 + k * 8).cast::<usize>().read_unaligned();
    let (at, sp, error) = (reg(16), reg(15), reg(19));
    let touched = info.add(16).cast::<usize>().read_unaligned();
    let mut code = SIGNALS.iter().find(|s| s.0 == n).map_or(0xC000_0005, |s| s.1);
    // Just under the end of the stack.
    if n == 11 && touched.abs_diff(sp) < 0x1_0000 { code = 0xC000_00FD; }
    let mut r = Record { code, flags: 0, next: std::ptr::null(), at, count: 2, more: [0; 15] };
    (r.more[0], r.more[1]) = (if error & 16 != 0 { 8 } else { (error & 2 != 0) as usize }, touched);
    // As CONTEXT has them: rax, rcx, rdx, rbx, rsp, rbp, rsi, rdi, r8 to r15, rip, from 0x78.
    let mut c = [0usize; 64];
    for (k, from) in [13, 14, 12, 11, 15, 10, 9, 8, 0, 1, 2, 3, 4, 5, 6, 7, 16].into_iter().enumerate() { c[15 + k] = reg(from); }
    let both = Both { record: &r, context: c.as_ptr().cast() };
    for t in &TOLD { let f = t.load(Relaxed); if f != 0 { std::mem::transmute::<usize, Handler>(f)(&both); } }
}
unsafe fn listen(which: usize, f: Handler) -> Ptr {
    TOLD[which].store(f as usize, Relaxed);
    // On the other stack, with all it knows, and again within itself.
    for (n, _) in SIGNALS { sigaction(n, &Action { call: fall as *const () as usize, mask: [0; 16], flags: 0x0800_0000 | 4 | 0x4000_0000, restore: 0 }, std::ptr::null_mut()); }
    f as *const c_void
}
#[no_mangle] unsafe extern "system" fn AddVectoredExceptionHandler(_: u32, f: Handler) -> Ptr { listen(0, f) }
#[no_mangle] unsafe extern "system" fn SetUnhandledExceptionFilter(f: Handler) -> Ptr { listen(1, f) }
/// Another stack for this thread, to tell that its own is full.
#[no_mangle]
unsafe extern "system" fn SetThreadStackGuarantee(_: *mut u32) -> i32 {
    let room = Box::leak(vec![0u8; 256 << 10].into_boxed_slice());
    (sigaltstack(&Stack { at: room.as_mut_ptr(), flags: 0, size: room.len() }, std::ptr::null_mut()) == 0) as i32
}

unsafe fn holder(at: usize) -> Option<Info> { let mut i = Info { file: std::ptr::null(), base: 0, name: std::ptr::null(), start: 0 }; (dladdr(at, &mut i) != 0).then_some(i) }
#[no_mangle]
unsafe extern "system" fn GetModuleHandleExW(_: u32, at: usize, m: *mut usize) -> i32 { *m = holder(at).map_or(0, |i| i.base); (*m != 0) as i32 }
#[no_mangle]
unsafe extern "system" fn GetModuleHandleW(_: *const u16) -> usize { holder(fall as *const () as usize).map_or(0, |i| i.base) }
/// The name of the file alone: its folder may hold the name of someone.
#[no_mangle]
unsafe extern "system" fn GetModuleFileNameW(m: usize, to: *mut u16, room: u32) -> u32 {
    let Some(i) = holder(m).filter(|i| !i.file.is_null()) else { return 0 };
    let name = CStr::from_ptr(i.file).to_string_lossy();
    let name: Vec<u16> = name.rsplit('/').next().unwrap_or("").encode_utf16().take(room as usize).collect();
    to.copy_from(name.as_ptr(), name.len());
    name.len() as u32
}
