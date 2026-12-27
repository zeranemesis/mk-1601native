//! The keyboard: SDL's keys as Windows numbers them.
use super::sdl::sdl;

/// Place of a key on the keyboard (SDL_Scancode) and what is written on it (SDL_Keycode), as Windows says it. 0: a key it does not know.
pub fn windows(place: i32, key: i32) -> u16 {
    // Letters follow the layout, as on Windows; the row of digits keeps its numbers whatever it writes.
    if (0x61..=0x7A).contains(&key) { return key as u16 - 0x20; }
    match place {
        30..=38 => 0x31 + (place - 30) as u16, 39 => 0x30,
        4..=29 => 0x41 + (place - 4) as u16,
        40 | 88 => 0x0D, 41 => 0x1B, 42 => 0x08, 43 => 0x09, 44 => 0x20, 45 => 0xBD, 46 => 0xBB, 47 => 0xDB, 48 => 0xDD, 49 | 50 => 0xDC, 51 => 0xBA, 52 => 0xDE, 53 => 0xC0, 54 => 0xBC, 55 => 0xBE, 56 => 0xBF,
        57 => 0x14, 58..=69 => 0x70 + (place - 58) as u16, 70 => 0x2C, 71 => 0x91, 72 => 0x13, 73 => 0x2D, 74 => 0x24, 75 => 0x21, 76 => 0x2E, 77 => 0x23, 78 => 0x22, 79 => 0x27, 80 => 0x25, 81 => 0x28, 82 => 0x26,
        83 => 0x90, 84 => 0x6F, 85 => 0x6A, 86 => 0x6D, 87 => 0x6B, 89..=97 => 0x61 + (place - 89) as u16, 98 => 0x60, 99 => 0x6E, 100 => 0xE2, 101 => 0x5D, 104..=115 => 0x7C + (place - 104) as u16,
        224 | 228 => 0x11, 225 | 229 => 0x10, 226 | 230 => 0x12, 227 => 0x5B, 231 => 0x5C,
        _ => 0,
    }
}
/// For the keys there are two of: which one, for Windows.
pub fn side(place: i32) -> u16 { match place { 225 => 0xA0, 229 => 0xA1, 224 => 0xA2, 228 => 0xA3, 226 => 0xA4, 230 => 0xA5, _ => 0 } }

/// Places as the keyboards of the PC have always numbered them.
fn place(code: u32) -> i32 {
    match code {
        0x01 => 41, 0x02..=0x0B => 30 + code as i32 - 2, 0x0C => 45, 0x0D => 46, 0x0E => 42, 0x0F => 43,
        0x10..=0x19 => [20, 26, 8, 21, 23, 28, 24, 12, 18, 19][code as usize - 0x10], 0x1A => 47, 0x1B => 48, 0x1C => 40, 0x1D => 224,
        0x1E..=0x26 => [4, 22, 7, 9, 10, 11, 13, 14, 15][code as usize - 0x1E], 0x27 => 51, 0x28 => 52, 0x29 => 53, 0x2A => 225, 0x2B => 49,
        0x2C..=0x32 => [29, 27, 6, 25, 5, 17, 16][code as usize - 0x2C], 0x33 => 54, 0x34 => 55, 0x35 => 56, 0x36 => 229, 0x38 => 226, 0x39 => 44, 0x3B..=0x44 => 58 + code as i32 - 0x3B, 0x56 => 100, 0x57 => 68, 0x58 => 69,
        _ => 0,
    }
}
#[no_mangle]
extern "system" fn MapVirtualKeyW(code: u32, _: u32) -> u32 {
    let p = place(code);
    windows(p, sdl().map_or(0, |s| unsafe { (s.GetKeyFromScancode)(p) })) as u32
}

#[test]
fn keys_keep_the_numbers_of_windows() {
    // W, or Z in its place on a French keyboard; a digit there, which writes `&`; an arrow, F1, Enter.
    assert_eq!([(26, 'w' as i32), (26, 'z' as i32), (30, '&' as i32), (82, 0), (58, 0), (40, 13), (229, 0), (300, 0)].map(|(p, k)| windows(p, k)), [0x57, 0x5A, 0x31, 0x26, 0x70, 0x0D, 0x10, 0]);
    // The keys of the usual places, one after the other: ZXCV, then the end of the row of the digits.
    assert_eq!([0x2C, 0x2D, 0x2E, 0x2F, 0x0B, 0x1E, 0x10, 0x32, 0x39].map(|c| windows(place(c), 0)), [0x5A, 0x58, 0x43, 0x56, 0x30, 0x41, 0x51, 0x4D, 0x20]);
}
