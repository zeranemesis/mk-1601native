//! SDL2, looked up at run time. Only what is used, as in its headers.
use super::{library, symbol, Ptr};
use std::{ffi::{c_char, c_int, c_void}, sync::OnceLock};

/// SDL_AudioSpec.
#[repr(C)]
pub struct Spec { pub rate: c_int, pub format: u16, pub channels: u8, pub silence: u8, pub samples: u16, pub pad: u16, pub size: u32, pub fill: unsafe extern "C" fn(*mut c_void, *mut u8, c_int), pub user: *mut c_void }
/// SDL_DisplayMode.
#[repr(C)]
pub struct Mode { pub format: u32, pub w: c_int, pub h: c_int, pub rate: c_int, pub more: Ptr }
/// SDL_Surface, up to its dots.
#[repr(C)]
pub struct Surface { pub flags: u32, pub format: Ptr, pub w: c_int, pub h: c_int, pub pitch: c_int, pub dots: *mut u8 }
/// SDL_Event: 56 bytes, read by their places.
#[repr(C, align(8))]
pub struct Event(pub [u8; 56]);
impl Event {
    pub fn long(&self, at: usize) -> i32 { i32::from_ne_bytes(self.0[at..at + 4].try_into().unwrap()) }
    pub fn kind(&self) -> u32 { self.long(0) as u32 }
}

macro_rules! functions { ($($name:ident ($($t:ty),*) $(-> $r:ty)?;)*) => {
    pub struct Sdl { $(pub $name: unsafe extern "C" fn($($t),*) $(-> $r)?),* }
    impl Sdl {
        pub(super) unsafe fn load() -> Option<Sdl> {
            let l = library(&[c"libSDL2-2.0.so.0", c"libSDL2-2.0.so", c"libSDL2.so"]);
            if l.is_null() { return None; }
            Some(Sdl { $($name: {
                let f = symbol(l, std::ffi::CStr::from_bytes_with_nul(concat!("SDL_", stringify!($name), "\0").as_bytes()).unwrap());
                if f.is_null() { return None; }
                std::mem::transmute::<Ptr, unsafe extern "C" fn($($t),*) $(-> $r)?>(f)
            }),* })
        }
    }
} }
#[allow(non_snake_case)]
mod all {
    use super::*;
    functions! {
        InitSubSystem(u32) -> c_int; SetHint(*const c_char, *const c_char) -> c_int; GetError() -> *const c_char; PollEvent(*mut Event) -> c_int;
        CreateWindow(*const c_char, c_int, c_int, c_int, c_int, u32) -> Ptr; DestroyWindow(Ptr); ShowWindow(Ptr); GetWindowFlags(Ptr) -> u32; SetWindowFullscreen(Ptr, u32) -> c_int;
        GetWindowPosition(Ptr, *mut c_int, *mut c_int); GetWindowSize(Ptr, *mut c_int, *mut c_int); GetWindowDisplayIndex(Ptr) -> c_int; GetDisplayBounds(c_int, *mut [c_int; 4]) -> c_int;
        GetCurrentDisplayMode(c_int, *mut Mode) -> c_int; GetKeyboardFocus() -> Ptr; GetWindowSurface(Ptr) -> *mut Surface; UpdateWindowSurface(Ptr) -> c_int;
        ShowSimpleMessageBox(u32, *const c_char, *const c_char, Ptr) -> c_int;
        GetMouseState(*mut c_int, *mut c_int) -> u32; WarpMouseInWindow(Ptr, c_int, c_int); ShowCursor(c_int) -> c_int; CreateSystemCursor(c_int) -> Ptr; SetCursor(Ptr);
        GetKeyFromScancode(c_int) -> c_int;
        GL_SetAttribute(c_int, c_int) -> c_int; GL_CreateContext(Ptr) -> Ptr; GL_DeleteContext(Ptr); GL_MakeCurrent(Ptr, Ptr) -> c_int; GL_GetProcAddress(*const c_char) -> Ptr;
        GL_SetSwapInterval(c_int) -> c_int; GL_SwapWindow(Ptr); GL_GetDrawableSize(Ptr, *mut c_int, *mut c_int);
        OpenAudioDevice(*const c_char, c_int, *const Spec, *mut Spec, c_int) -> u32; PauseAudioDevice(u32, c_int); CloseAudioDevice(u32); GetAudioDeviceStatus(u32) -> c_int;
        NumJoysticks() -> c_int; IsGameController(c_int) -> c_int; JoystickGetDeviceInstanceID(c_int) -> c_int; JoystickGetDeviceVendor(c_int) -> u16; JoystickGetDeviceProduct(c_int) -> u16;
        GameControllerOpen(c_int) -> Ptr; GameControllerClose(Ptr); GameControllerGetAttached(Ptr) -> c_int; GameControllerGetJoystick(Ptr) -> Ptr;
        GameControllerGetButton(Ptr, c_int) -> u8; GameControllerGetAxis(Ptr, c_int) -> i16;
        JoystickOpen(c_int) -> Ptr; JoystickClose(Ptr); JoystickGetAttached(Ptr) -> c_int; JoystickInstanceID(Ptr) -> c_int;
        JoystickGetAxis(Ptr, c_int) -> i16; JoystickGetButton(Ptr, c_int) -> u8; JoystickGetHat(Ptr, c_int) -> u8;
    }
}
pub use all::Sdl;

/// None when this PC has no SDL2.
pub fn sdl() -> Option<&'static Sdl> {
    static SDL: OnceLock<Option<Sdl>> = OnceLock::new();
    SDL.get_or_init(|| unsafe { Sdl::load() }).as_ref()
}
/// A part of SDL: started once.
pub fn part(which: u32) -> Option<&'static Sdl> {
    static ON: std::sync::Mutex<(u32, u32)> = std::sync::Mutex::new((0, 0));
    let s = sdl()?;
    let mut on = ON.lock().ok()?;
    if (on.0 | on.1) & which == 0 {
        // The buttons of a pad by their place, whatever is written on them, as Windows gives them.
        unsafe { (s.SetHint)(c"SDL_GAMECONTROLLER_USE_BUTTON_LABELS".as_ptr(), c"0".as_ptr()); }
        // Read behind other windows too, as Windows does: the program decides (pads.rs).
        unsafe { (s.SetHint)(c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS".as_ptr(), c"1".as_ptr()); }
        if unsafe { (s.InitSubSystem)(which) } == 0 { on.0 |= which; } else { on.1 |= which; }
    }
    (on.0 & which != 0).then_some(s)
}
pub const AUDIO: u32 = 0x10; pub const VIDEO: u32 = 0x20; pub const PADS: u32 = 0x2000;
