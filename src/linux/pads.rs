//! Controllers: those SDL knows answer as Xbox pads do on Windows, the others by the numbers of their buttons.
use super::{sdl::{part, Sdl, PADS}, Ptr};
use std::{ffi::c_int, sync::Mutex};

/// Four that SDL knows, four that it does not; 0 for none.
static OPEN: Mutex<[[usize; 4]; 2]> = Mutex::new([[0; 4]; 2]);

/// The one in this place, looked for if it is empty.
unsafe fn pad(s: &Sdl, known: bool, id: usize) -> Option<Ptr> {
    let mut all = OPEN.lock().ok()?;
    let mine = &mut all[known as usize];
    let place = *mine.get(id)? as Ptr;
    if !place.is_null() {
        if (if known { s.GameControllerGetAttached } else { s.JoystickGetAttached })(place) != 0 { return Some(place); }
        (if known { s.GameControllerClose } else { s.JoystickClose })(place);
        mine[id] = 0;
    }
    let stick = |p: usize| if known { (s.GameControllerGetJoystick)(p as Ptr) } else { p as Ptr };
    let taken: Vec<c_int> = mine.iter().filter(|p| **p != 0).map(|&p| (s.JoystickInstanceID)(stick(p))).collect();
    let n = (0..(s.NumJoysticks)()).find(|&n| ((s.IsGameController)(n) != 0) == known && !taken.contains(&(s.JoystickGetDeviceInstanceID)(n)))?;
    let new = (if known { s.GameControllerOpen } else { s.JoystickOpen })(n);
    mine[id] = new as usize;
    (!new.is_null()).then_some(new)
}

#[repr(C)]
pub struct PadState { packet: u32, buttons: u16, triggers: [u8; 2], sticks: [i16; 4] }
/// XInputGetState.
pub unsafe extern "system" fn state(id: u32, to: *mut PadState) -> u32 {
    let Some((s, p)) = part(PADS).and_then(|s| Some((s, pad(s, true, id as usize)?))) else { return 1167 };
    // Bottom, right, left and top buttons, select, home, start, sticks, shoulders, cross.
    const BITS: [u16; 15] = [0x1000, 0x2000, 0x4000, 0x8000, 0x20, 0, 0x10, 0x40, 0x80, 0x100, 0x200, 1, 2, 4, 8];
    let buttons = BITS.iter().enumerate().fold(0, |b, (k, bit)| if (s.GameControllerGetButton)(p, k as c_int) != 0 { b | bit } else { b });
    let axis = |k: c_int| (s.GameControllerGetAxis)(p, k);
    // Up is above zero for Windows, below for SDL.
    *to = PadState { packet: 0, buttons, triggers: [4, 5].map(|k| (axis(k).max(0) >> 7) as u8), sticks: [axis(0), !axis(1), axis(2), !axis(3)] };
    0
}

/// JOYINFOEX.
#[repr(C)]
struct Stick { size: u32, flags: u32, axes: [u32; 6], buttons: u32, number: u32, hat: u32 }
#[no_mangle]
unsafe extern "system" fn joyGetPosEx(id: u32, to: *mut Stick) -> u32 {
    let Some((s, p)) = part(PADS).and_then(|s| Some((s, pad(s, false, id as usize)?))) else { return 167 };
    for k in 0..6 { (*to).axes[k] = ((s.JoystickGetAxis)(p, k as c_int) as i32 + 0x8000) as u32; }
    (*to).buttons = (0..32).fold(0, |b, k| b | ((s.JoystickGetButton)(p, k) as u32) << k);
    (*to).hat = angle((s.JoystickGetHat)(p, 0));
    0
}
/// Hundredths of a degree from the top, clockwise, for up, right, down and left as bits.
fn angle(hat: u8) -> u32 { match hat { 1 => 0, 3 => 4500, 2 => 9000, 6 => 13500, 4 => 18000, 12 => 22500, 8 => 27000, 9 => 31500, _ => 0xFFFF } }
/// Maker and model are enough.
#[no_mangle]
unsafe extern "system" fn joyGetDevCapsW(id: usize, to: *mut u16, _: u32) -> u32 {
    let Some((s, p)) = part(PADS).and_then(|s| Some((s, pad(s, false, id)?))) else { return 167 };
    let Some(n) = (0..(s.NumJoysticks)()).find(|&n| (s.JoystickGetDeviceInstanceID)(n) == (s.JoystickInstanceID)(p)) else { return 167 };
    to.write((s.JoystickGetDeviceVendor)(n));
    to.add(1).write((s.JoystickGetDeviceProduct)(n));
    0
}
// No pad is seen twice here.
#[no_mangle] unsafe extern "system" fn GetRawInputDeviceList(_: Ptr, n: *mut u32, _: u32) -> u32 { *n = 0; 0 }
#[no_mangle] extern "system" fn GetRawInputDeviceInfoW(_: Ptr, _: u32, _: *mut u16, _: *mut u32) -> u32 { u32::MAX }

#[test]
fn crosses_turn_clockwise() { assert_eq!([0, 1, 2, 4, 8, 9, 15].map(angle), [0xFFFF, 0, 9000, 18000, 27000, 31500, 0xFFFF]); }
/// A pad made up by SDL itself, read as the program reads those of Windows.
#[test]
fn a_pad_answers() {
    // SDL_JoystickAttachVirtual, and what presses its buttons.
    let l = super::library(&[c"libSDL2-2.0.so.0"]);
    let find = |n| unsafe { super::symbol(l, n) };
    let (attach, press, push) = (find(c"SDL_JoystickAttachVirtual"), find(c"SDL_JoystickSetVirtualButton"), find(c"SDL_JoystickSetVirtualAxis"));
    if l.is_null() || attach.is_null() { return eprintln!("pas de manette d'essai ici"); }
    unsafe {
        let attach: unsafe extern "C" fn(c_int, c_int, c_int, c_int) -> c_int = std::mem::transmute(attach);
        let press: unsafe extern "C" fn(Ptr, c_int, u8) -> c_int = std::mem::transmute(press);
        let push: unsafe extern "C" fn(Ptr, c_int, i16) -> c_int = std::mem::transmute(push);
        let update: unsafe extern "C" fn() = std::mem::transmute(find(c"SDL_GameControllerUpdate"));
        let s = part(PADS).expect("pas de manettes ici");
        let mut to = PadState { packet: 0, buttons: 0, triggers: [0; 2], sticks: [0; 4] };
        assert_eq!(state(0, &mut to), 1167);
        assert!(attach(1, 6, 15, 0) >= 0);
        assert_eq!(state(0, &mut to), 0);
        let stick = (s.GameControllerGetJoystick)(OPEN.lock().unwrap()[1][0] as Ptr);
        // Bottom button, start, left of the cross; the left stick up, the right trigger, the left one let go: SDL 2.0.20 takes its zero for half way.
        for k in [0, 6, 13] { press(stick, k, 1); }
        push(stick, 1, -32768);
        push(stick, 4, -32768);
        push(stick, 5, 32767);
        // SDL skips an update while another thread, of another test here, makes one.
        for _ in 0..100 { update(); assert_eq!(state(0, &mut to), 0); if to.buttons != 0 { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
        assert!(to.buttons == 0x1014 && to.sticks[1] == 32767 && to.triggers == [0, 255], "{:X} {:?} {:?}", to.buttons, to.sticks, to.triggers);
        assert_eq!(state(1, &mut to), 1167);
    }
}
