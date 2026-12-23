//! The processor in the cartridge of Virtua Racing: an SSP1601 that draws in 128K shared with the 68000.
//! shortcut: the only processor here that is interpreted, for one game, half a millisecond a picture; translate it if that is ever felt.
use crate::md::{Md, SVP};

const ACC: usize = 3; const ST: usize = 4; const PM0: usize = 8; const XST: usize = 11; const AL: usize = 15;
const Z: u16 = 1 << 13; const N: u16 = 1 << 15; const FLAGS: u16 = 0xF000;
/// States of the register that sets the others: an address was given, then a mode.
const ADDRESS: u8 = 1; const SET: u8 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Svp {
    ram: [u16; 512], inner: [u16; 0x400],
    /// X, Y, status and the outside ones; the accumulator is apart.
    r: [u16; 16], a: u32, p: [u8; 8], stack: [u16; 8], top: u8, set: u8, pc: u16,
    /// Address, and mode in the upper half, of each window: read, then written.
    windows: [u32; 16], pmc: u32,
}

fn step(mode: u32) -> u32 {
    let n = mode >> 11 & 7;
    let n = if n == 0 { 0 } else { 1 << if n == 7 { 7 } else { n - 1 } };
    if mode & 0x8000 != 0 { 0u32.wrapping_sub(n) } else { n }
}

impl Md {
    pub fn svp_reset(&mut self) { self.svp = unsafe { std::mem::zeroed() }; self.svp.pc = 0x400; }
    /// What the 68000 sees of it.
    pub fn svp_read(&mut self, at: u32) -> u8 {
        let k = match at & 15 { 0..=3 => XST, 4 | 5 => PM0, _ => return 0 };
        let v = self.svp.r[k];
        if at & 15 == 5 { self.svp.r[PM0] &= !1; }
        if at & 1 == 0 { (v >> 8) as u8 } else { v as u8 }
    }
    pub fn svp_write(&mut self, at: u32, v: u8) {
        if at & 15 > 3 { return; }
        let r = &mut self.svp.r;
        if at & 1 == 0 { r[XST] = r[XST] & 0xFF | (v as u16) << 8; } else { r[XST] = r[XST] & 0xFF00 | v as u16; r[PM0] |= 2; }
    }
    /// Its memory with the lines of eight dots side by side, as pictures want them.
    pub fn svp_cells(&self, at: u32) -> u8 {
        let a = at as usize >> 1 & 0x7FFF;
        let a = if at >> 16 == 0x39 { a & 0x7001 | (a & 0x3E) << 6 | (a & 0xFC0) >> 5 } else { a & 0x7801 | (a & 0x1E) << 6 | (a & 0x7E0) >> 4 };
        self.mem[SVP + a * 2 + (at as usize & 1)]
    }

    fn svp_word(&self, at: u16) -> u16 { if at < 0x400 { self.svp.inner[at as usize] } else { let a = at as usize * 2; self.rom.get(a..a + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]])) } }
    fn svp_next(&mut self) -> u16 { let v = self.svp_word(self.svp.pc); self.svp.pc = self.svp.pc.wrapping_add(1); v }
    /// A window on the memory outside, if it is open.
    fn svp_window(&mut self, k: usize, write: Option<u16>) -> Option<u16> {
        let s = &mut self.svp;
        let w = k + if write.is_some() { 8 } else { 0 };
        if s.set & SET != 0 { s.windows[w] = s.pmc; s.set = 0; return Some(0); }
        s.set = 0;
        if k != 4 && s.r[ST] & 0x60 == 0 { return None; }
        let (mode, at) = (s.windows[w] >> 16, s.windows[w] as u16 as usize);
        let place = SVP + at * 2;
        let mut out = 0;
        if let Some(d) = write {
            if mode & 0x3FF == 0x18 {
                let old = u16::from_be_bytes([self.mem[place], self.mem[place + 1]]);
                // Dots left at zero keep what was there.
                let d = if mode & 0x400 != 0 { [0xF000, 0xF00, 0xF0, 0xF].iter().fold(old, |o, &m| if d & m != 0 { o & !m | d & m } else { o }) } else { d };
                [self.mem[place], self.mem[place + 1]] = d.to_be_bytes();
                s.windows[w] = s.windows[w].wrapping_add(if mode & 0x4000 != 0 { if at & 1 != 0 { 31 } else { 1 } } else { step(mode) });
            } else if mode & 0x47FF == 0x1C { s.inner[at & 0x3FF] = d; s.windows[w] = s.windows[w].wrapping_add(step(mode)); }
        } else if mode & 0xFFF0 == 0x800 {
            let a = (at | (mode as usize & 15) << 16) * 2;
            out = self.rom.get(a..a + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
            s.windows[w] = s.windows[w].wrapping_add(1);
        } else if mode & 0x47FF == 0x18 { out = u16::from_be_bytes([self.mem[place], self.mem[place + 1]]); s.windows[w] = s.windows[w].wrapping_add(step(mode)); }
        s.pmc = s.windows[w];
        Some(out)
    }
    fn product(&self) -> u32 { ((self.svp.r[1] as i16 as i32 * self.svp.r[2] as i16 as i32) << 1) as u32 }
    fn svp_get(&mut self, r: usize, op: u16) -> u16 {
        match r {
            0 => 0xFFFF,
            ACC => (self.svp.a >> 16) as u16,
            5 => { let s = &mut self.svp; s.top = if s.top == 0 { 5 } else { s.top - 1 }; s.stack[s.top as usize] }
            6 => self.svp.pc,
            7 => (self.product() >> 16) as u16,
            8..=12 => match self.svp_window(r - 8, None) { Some(v) => v, None => { let v = self.svp.r[r]; if r == PM0 { self.svp.r[PM0] &= !2; } v } },
            14 => {
                let s = &mut self.svp;
                let low = s.pmc as u16;
                if s.set & ADDRESS != 0 { s.set = SET; low << 4 | low >> 4 & 15 } else { s.set |= ADDRESS; low }
            }
            AL => { if op == 0x000F { self.svp.set = 0; } self.svp.a as u16 }
            _ => self.svp.r[r],
        }
    }
    fn svp_set(&mut self, r: usize, v: u16) {
        match r {
            0 | 7 => {}
            ACC => self.svp.a = self.svp.a & 0xFFFF | (v as u32) << 16,
            5 => { let s = &mut self.svp; if s.top > 5 { s.top = 0; } s.stack[s.top as usize] = v; s.top += 1; }
            6 => self.svp.pc = v,
            8..=12 => if self.svp_window(r - 8, Some(v)).is_none() { if r == XST { self.svp.r[PM0] |= 1; } self.svp.r[r] = v; },
            14 => {
                let s = &mut self.svp;
                if s.set & ADDRESS != 0 { s.set = SET; s.pmc = s.pmc & 0xFFFF | (v as u32) << 16; } else { s.set |= ADDRESS; s.pmc = s.pmc & !0xFFFF | v as u32; }
            }
            AL => self.svp.a = self.svp.a & !0xFFFF | v as u32,
            _ => self.svp.r[r] = v,
        }
    }
    /// The word that a pointer shows; the pointer moves on. `k`: which one, `how`: the way it moves.
    fn svp_at(&mut self, k: usize, how: u16, write: bool) -> usize {
        let s = &mut self.svp;
        let side = (k & 4) << 6;
        if k & 3 == 3 { return side | how as usize; }
        let old = s.p[k];
        let by = match how { 0 => return side | old as usize, 2 => 0xFF, _ => 1 };
        let new = old.wrapping_add(by);
        let bits = s.r[ST] & 7;
        // Within a circle of so many words, except when told not to.
        s.p[k] = if how == 1 || bits == 0 || write { new } else { let m = (1u8 << bits) - 1; old & !m | new & m };
        side | old as usize
    }
    fn svp_load(&mut self, op: u16) -> u16 { let at = self.svp_at((op & 3 | op >> 6 & 4) as usize, op >> 2 & 3, false); self.svp.ram[at] }
    /// Through a pointer kept in memory, to a word of the program.
    fn svp_far(&mut self, op: u16) -> u16 {
        let k = (op & 3 | op >> 6 & 4) as usize;
        let at = (k & 4) << 6 | if k & 3 == 3 { op as usize >> 2 & 3 } else { self.svp.p[k] as usize };
        let v = self.svp.ram[at];
        self.svp.ram[at] = v.wrapping_add(1);
        self.svp_word(v)
    }
    fn svp_flags(&mut self, v: u32, which: u16) { let st = &mut self.svp.r[ST]; *st = *st & !which | if v == 0 { Z } else { (v >> 16) as u16 & N }; }
    fn svp_two(&mut self, op: u16) {
        let x = self.svp_at((op & 3) as usize, op >> 2 & 3, false);
        self.svp.r[1] = self.svp.ram[x];
        let y = self.svp_at((op >> 4 & 3) as usize | 4, op >> 6 & 3, false);
        self.svp.r[2] = self.svp.ram[y];
    }

    pub fn svp_run(&mut self, count: u32) {
        for _ in 0..count {
            let op = self.svp_next();
            let (low, to) = (op as usize & 15, op as usize >> 4 & 15);
            let point = (op & 3 | op >> 6 & 4) as usize;
            let when = |st: u16| match op & 0xF0 { 0 => true, 0x50 => (st >> 13 ^ op >> 8) & 1 == 0, 0x70 => (st >> 15 ^ op >> 8) & 1 == 0, _ => false };
            match op >> 9 {
                0 if op == 0 => {}
                0 if op == 0x37 => self.svp.a = self.product(),
                0 => { let v = self.svp_get(low, op); self.svp_set(to, v); }
                1 => { let v = self.svp_load(op); self.svp_set(to, v); }
                2 => { let v = self.svp_get(to, op); let at = self.svp_at(point, op >> 2 & 3, true); self.svp.ram[at] = v; }
                4 => { let v = self.svp_next(); self.svp_set(to, v); }
                5 => { let v = self.svp_far(op); self.svp_set(to, v); }
                6 => { let v = self.svp_next(); let at = self.svp_at(point, op >> 2 & 3, true); self.svp.ram[at] = v; }
                7 => self.svp.ram[op as usize & 0x1FF] = (self.svp.a >> 16) as u16,
                9 => { let v = self.svp.p[point] as u16; self.svp_set(to, v); }
                10 => { let v = self.svp_get(to, op); self.svp.p[point] = v as u8; }
                12..=15 => self.svp.p[op as usize >> 8 & 7] = op as u8,
                0x24 => { let new = self.svp_next(); if when(self.svp.r[ST]) { let pc = self.svp.pc; self.svp_set(5, pc); self.svp.pc = new; } }
                0x25 => { let v = self.svp_word((self.svp.a >> 16) as u16); self.svp_set(to, v); }
                0x26 => { let new = self.svp_next(); if when(self.svp.r[ST]) { self.svp.pc = new; } }
                0x48 => if when(self.svp.r[ST]) {
                    let a = &mut self.svp.a;
                    match op & 7 { 2 => *a = (*a as i32 >> 1) as u32, 3 => *a <<= 1, 6 => *a = a.wrapping_neg(), 7 => *a = (*a as i32).wrapping_abs() as u32, _ => {} }
                    let a = *a;
                    self.svp_flags(a, Z | N);
                },
                0x1B | 0x4B => {
                    let p = self.product();
                    self.svp.a = if op >> 9 == 0x1B { self.svp.a.wrapping_sub(p) } else { self.svp.a.wrapping_add(p) };
                    let a = self.svp.a;
                    self.svp_flags(a, Z | N);
                    self.svp_two(op);
                }
                0x5B => { self.svp.a = 0; self.svp.r[ST] &= !FLAGS; self.svp_two(op); }
                k => {
                    let v = match k & 15 {
                        0 if low == ACC => self.svp.a,
                        0 if low == 7 => self.product(),
                        0 => (self.svp_get(low, op) as u32) << 16,
                        1 => (self.svp_load(op) as u32) << 16,
                        3 => (self.svp.ram[op as usize & 0x1FF] as u32) << 16,
                        4 => (self.svp_next() as u32) << 16,
                        5 => (self.svp_far(op) as u32) << 16,
                        9 => (self.svp.p[point] as u32) << 16,
                        12 => (op as u32 & 255) << 16,
                        _ => continue,
                    };
                    let a = self.svp.a;
                    let new = match k >> 4 { 0 => { self.svp_set(ACC, (v >> 16) as u16); continue; } 1 | 3 => a.wrapping_sub(v), 4 => a.wrapping_add(v), 5 => a & v, 6 => a | v, 7 => a ^ v, _ => continue };
                    if k >> 4 != 3 { self.svp.a = new; }
                    self.svp_flags(new, FLAGS);
                }
            }
        }
    }
}
