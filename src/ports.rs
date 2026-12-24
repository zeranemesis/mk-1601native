//! What goes in the ports besides one pad each: adapters for four players, the mouse, and light guns.
use crate::md::{Io, Md, A, B, C, START};

/// Four pads, as the adapters of Sega and of Electronic Arts give them, or the pointer of the PC as one of three devices.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Plug { #[default] Pads, Four, Mouse, /** Sega. */ Menacer, /** Konami. */ Justifier }
/// Moves of the mouse since the last picture, its buttons (left, right, middle), and the dot it is on, if it is on the picture.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Pointer { pub by: (i32, i32), pub buttons: u8, pub on: Option<(i32, i32)> }

/// Where each port is in the talk with its device: lines as last seen, steps, what the mouse still has to tell.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Talk { lines: [u8; 2], step: [u8; 2], moved: [i32; 2], told: [i32; 2], /** Pads in the cartridge. */ cart: u8, /** The mouse answers a little late: a port to be read once more. Wacky Worlds, Cannon Fodder. */ late: u8, pub heart: crate::heart::Heart, pub master: crate::master::Master }

/// What the pointer can be in this game, from its header. Lethal Enforcers and its sequel only know the gun of Konami.
pub fn device(rom: &[u8]) -> Plug {
    let text = |r: std::ops::Range<usize>| rom.get(r).map_or(String::new(), |b| String::from_utf8_lossy(b).to_uppercase());
    let names = text(0x120..0x180);
    let kinds = text(0x190..0x1A0);
    let one = |list: &[&str]| list.iter().any(|n| names.contains(n));
    if one(&["LETHAL ENFORCERS"]) { return Plug::Justifier; }
    if one(&["MENACER", "T2 ; THE ARCADE", "TERMINATOR II ", "BODY COUNT"]) { return Plug::Menacer; }
    if names.contains("FUN N GAMES") || kinds.contains('M') && kinds.contains('J') && kinds.trim_end_matches('\0').chars().all(|c| c == ' ' || c.is_ascii_alphanumeric()) { Plug::Mouse } else { Plug::Pads }
}
/// Where these look for the mouse; the others want it in the place of the first pad.
pub fn port(rom: &[u8]) -> usize { let n = String::from_utf8_lossy(&rom[0x120..0x180]).to_uppercase(); ["CANNON FODDER", "LEMMINGS 2", "POPULOUS", "WACKY", "FUN N GAMES"].iter().any(|t| n.contains(t)) as usize }
/// How late the light of its gun is in each game, along the line and down the picture: what makes the shot land where one aims.
pub fn sight(rom: &[u8]) -> (u32, i32, bool) {
    let n = String::from_utf8_lossy(&rom[0x120..0x180]).to_uppercase();
    if n.contains("ENFORCERSII") { (24, 0, false) } else if n.contains("LETHAL") { (0, 0, false) } else if n.contains("T2 ;") || n.contains("TERMINATOR II ") { (0x84, -8, true) } else if n.contains("BODY COUNT") { (68, -24, true) } else { (0x52, 0, true) }
}
/// Does it know the adapter of Sega?
pub fn four(rom: &[u8]) -> bool { rom.get(0x190..0x1A0).is_some_and(|d| d[0] == b'J' && d.contains(&b'4')) }
/// Codemasters: two more pads plugged in the cartridge.
pub fn in_cart(rom: &[u8]) -> bool {
    rom.len() <= 0x20_0000 && rom.get(0x180..0x18E).is_some_and(|n| [&b"GM 00000000-00"[..], b"GM T-120096-50", b"GM T-123456-00"].contains(&n))
        && rom.chunks_exact(2).zip(rom.chunks_exact(2).skip(1)).zip(rom.chunks_exact(2).skip(2)).any(|((o, a), b)| (o == [0, 0] || o == [0, 1]) && (a == [0, 0x38] || a == [0, 0x3F]) && b == [0xFF, 0xFE])
}

impl Md {
    /// What is plugged for the next picture, and what the pointer did.
    pub fn point(&mut self, plug: Plug, p: Pointer) {
        self.plug = plug;
        self.pointer = p;
        for (m, by) in self.talk.moved.iter_mut().zip([p.by.0, -p.by.1]) { *m += by; }
    }
    /// The lines the game drives, those it only reads being up.
    fn lines(io: &Io, n: usize) -> u8 { (io.data[n] | !io.way[n]) & 0x7F }
    /// After a write to a port: the devices count the moves of two of its lines.
    pub fn told(&mut self, n: usize) {
        if n > 1 { return; }
        let now = Md::lines(&self.io, n);
        let t = &mut self.talk;
        let moved = (now ^ t.lines[n]) & 0x60;
        t.lines[n] = now;
        if moved == 0 { return; }
        t.late |= 1 << n;
        if now & 0x40 != 0 { t.step[n] = 0; return; }
        t.step[n] = t.step[n].saturating_add(1);
        // What was gathered so far goes out now.
        if t.step[n] == 1 && self.plug == Plug::Mouse { t.told = t.moved.map(|v| v.clamp(-255, 255)); t.moved = [0; 2]; }
    }
    /// What the device of a port answers; none when it is a plain pad.
    pub fn device(&mut self, n: usize) -> Option<u8> {
        let (lines, step) = (Md::lines(&self.io, n), self.talk.step[n] as usize);
        // The other side follows the third line with its own.
        let heard = (lines & 0x20) >> 1;
        let v = match self.plug {
            Plug::Four => {
                // Electronic Arts: the second port says which pad the first one is.
                if self.io.way[1] == 0x7F && self.io.data[1] & 15 == 12 { return Some(match (n, self.io.data[1] >> 4 & 7) { (1, _) => 0x7F, (_, k @ 0..4) => self.buttons(k as usize, 0), _ => 0x70 }); }
                // Sega: in the first port. Only for the games that know it, or that speak its language.
                if n != 0 || !self.taps && self.io.way[0] != 0x60 { return None; }
                match step {
                    0 => 0x73, 1 => 0x3F, 2 | 3 => heard,
                    4..8 => heard | self.six as u8,
                    _ => {
                        let each = if self.six { 3 } else { 2 };
                        let k = self.keys.get((step - 8) / each).copied().unwrap_or(0);
                        let on = |list: [u16; 4]| list.iter().enumerate().fold(15, |v, (i, b)| if k & b != 0 { v & !(1 << i) } else { v });
                        use crate::md::{DOWN, LEFT, MODE, RIGHT, UP, X, Y, Z};
                        heard | match (step - 8) % each { 0 => on([UP, DOWN, LEFT, RIGHT]), 1 => on([B, C, A, START]), _ => on([Z, Y, X, MODE]) }
                    }
                }
            }
            Plug::Mouse if n == self.at => {
                let [x, y] = self.talk.told;
                let b = self.pointer.buttons;
                let late = self.talk.late >> n & 1;
                self.talk.late &= !(1 << n);
                heard ^ late << 4 | match step {
                    0 => 0, 1 => 11, 2 | 3 => 15,
                    4 => (x < 0) as u8 | ((y < 0) as u8) << 1,
                    5 => b & 7 | if self.keys[0] & START != 0 { 8 } else { 0 },
                    6 => (x.unsigned_abs() >> 4) as u8 & 15, 7 => x.unsigned_abs() as u8 & 15,
                    8 => (y.unsigned_abs() >> 4) as u8 & 15, _ => y.unsigned_abs() as u8 & 15,
                }
            }
            // B, trigger, C; its Start stays on the pad: T2 wants one of them at a time.
            Plug::Menacer if n == 1 => { let b = self.pointer.buttons; 0x30 | (b & 4) >> 2 | (b & 1) << 1 | (b & 2) << 1 }
            Plug::Justifier if n == 1 => match lines & 0x70 {
                _ if self.io.way[1] & self.io.data[1] & 0x40 != 0 => 0x30,
                // The blue one; the pink one answers with the third line up, and nobody holds it. Trigger, Start.
                0x40 => 0x73 & !(self.pointer.buttons & 3),
                _ => 0x73,
            },
            _ => return None,
        };
        let (data, way) = (self.io.data[n], self.io.way[n]);
        Some(data & (way | 0x80) | v & !way & 0x7F)
    }
    /// The gun sees the dot it aims at being drawn, on this line: the place is kept, and the game told.
    pub fn seen_by_gun(&mut self) {
        if !matches!(self.plug, Plug::Menacer | Plug::Justifier) || self.io.way[1] & 0x80 == 0 { return; }
        let Some((x, y)) = self.pointer.on else { return };
        let (late, down, wide) = self.sight;
        if self.vdp.y as i32 == y + down { self.vdp.flash(x as u32, late, wide); }
    }
    /// The two pads of the cartridge, in one word.
    pub fn cart_pads(&mut self) -> u16 {
        let high = if self.talk.cart & 1 != 0 { 64 } else { 0 };
        let v = [2, 3].map(|k| self.held_by(k, high != 0, 0));
        (v[0] as u16 | high) << 8 | v[1] as u16 | high
    }
    pub fn cart_line(&mut self, v: u8) { self.talk.cart = v & 1; }
}

#[cfg(test)]
fn plugged(name: &str) -> crate::md::Console {
    let mut rom = vec![0u8; 0x1_0000];
    rom[..8].copy_from_slice(&[0, 0xFF, 0, 0, 0, 0, 2, 0]);
    rom[0x120..0x120 + name.len()].copy_from_slice(name.as_bytes());
    rom[0x190..0x192].copy_from_slice(b"J4");
    rom[0x200..0x202].copy_from_slice(&[0x60, 0xFE]);
    crate::md::Console::new(rom).unwrap()
}
#[test]
fn four_pads_are_read() {
    let mut c = plugged("TEST");
    c.point(Plug::Four, Pointer::default());
    c.keys = [A, B, C, START];
    c.six = false;
    // Sega: the lines go down in turn, sixteen steps with pads of three buttons.
    c.write8(0xA1_0009, 0x60);
    c.write8(0xA1_0003, 0x60);
    let mut seen = vec![];
    for k in 0..16 { c.write8(0xA1_0003, if k & 1 == 0 { 0x20 } else { 0 }); seen.push(c.read8(0xA1_0003) & 15); }
    assert_eq!(seen[7..15], [15, 11, 15, 14, 15, 13, 15, 7]);
    // Electronic Arts: the second port names the pad.
    c.write8(0xA1_000B, 0x7F);
    c.write8(0xA1_0009, 0x40);
    c.write8(0xA1_0003, 0x40);
    let each: Vec<u8> = (0..4).map(|k| { c.write8(0xA1_0005, k << 4 | 12); c.read8(0xA1_0003) & 0x3F }).collect();
    assert_eq!(each, [0x3F, 0x2F, 0x1F, 0x3F]);
}
#[test]
fn mouse_and_guns_are_read() {
    let mut c = plugged("TEST");
    c.point(Plug::Mouse, Pointer { by: (5, 18), buttons: 1, on: None });
    c.write8(0xA1_0009, 0x60);
    c.write8(0xA1_0003, 0x60);
    let seen: Vec<u8> = (0..9).map(|k| { c.write8(0xA1_0003, if k & 1 == 0 { 0x20 } else { 0 }); c.read8(0xA1_0003) & 15 }).collect();
    // Which one it is, signs (down is less), buttons, then five to the right and eighteen down.
    assert_eq!(seen, [11, 15, 15, 2, 1, 0, 5, 1, 2]);
    let mut c = plugged("BODY COUNT");
    assert_eq!((device(&c.rom), sight(&c.rom)), (Plug::Menacer, (68, -24, true)));
    c.point(Plug::Menacer, Pointer { buttons: 1, on: Some((100, 100)), ..Default::default() });
    assert_eq!(c.read8(0xA1_0005) & 15, 2);
    assert_eq!(device(&plugged("LETHAL ENFORCERS").rom), Plug::Justifier);
}
