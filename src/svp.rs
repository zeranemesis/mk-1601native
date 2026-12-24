//! The processor in the cartridge of Virtua Racing: an SSP1601 that draws in 128K shared with the 68000.
//! Its program becomes native code as it is met. The one kept in its own memory is known by its content: the game changes it many times a picture.
use crate::{asm::{self, *}, jit::Jit, md::{Md, SVP}};
use std::mem::offset_of;

const ACC: usize = 3; const ST: usize = 4; const PM0: usize = 8; const XST: usize = 11; const AL: usize = 15;
const Z: u16 = 1 << 13; const N: u16 = 1 << 15; const FLAGS: u16 = 0xF000;
/// States of the register that sets the others: an address was given, then a mode.
const ADDRESS: u8 = 1; const SET: u8 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Svp {
    ram: [u16; 512], inner: [u16; 0x400],
    /// X, Y, status and the outside ones; the accumulator is apart. The first, always read as FFFF, holds the instructions run ahead of time.
    r: [u16; 16], a: u32, p: [u8; 8], stack: [u16; 8], top: u8, set: u8, pc: u16,
    /// Address, and mode in the upper half, of each window: read, then written.
    windows: [u32; 16], pmc: u32,
}

/// What the native code needs and no saved state holds.
#[repr(C)]
#[derive(Default)]
pub struct Draw {
    left: i64, key: u32,
    /// Which of `seen` is in its own memory, in the upper half; `stale`: to be looked for again.
    image: u32, pub stale: u32,
    jit: Option<Jit>, seen: Vec<Box<[u16; 0x400]>>,
}
// Everything is reached from the registers.
const OUT: i32 = offset_of!(Md, draw) as i32 - offset_of!(Md, svp) as i32;
const LEFT: i32 = OUT + offset_of!(Draw, left) as i32; const KEY: i32 = OUT + offset_of!(Draw, key) as i32;
const IMAGE: Rm = At(RBX, OUT + offset_of!(Draw, image) as i32); const STALE: Rm = At(RBX, OUT + offset_of!(Draw, stale) as i32);
const RAM: i32 = offset_of!(Svp, ram) as i32; const SUM: i32 = offset_of!(Svp, a) as i32; const POINT: i32 = offset_of!(Svp, p) as i32;
const TOTAL: Rm = At(RBX, SUM); const HIGH: Rm = At(RBX, SUM + 2); const SETS: Rm = At(RBX, offset_of!(Svp, set) as i32);
const fn reg(r: usize) -> Rm { At(RBX, offset_of!(Svp, r) as i32 + r as i32 * 2) }
/// Bits of a pointer that move, for each size of circle.
static CIRCLE: [u8; 8] = [0xFF, 1, 3, 7, 15, 31, 63, 127];
const LONGEST: u32 = 64;

extern "win64" fn get(m: &mut Md, r: u32) -> u32 { m.svp_get(r as usize, 0) as u32 }
extern "win64" fn put(m: &mut Md, r: u32, v: u32) { m.svp_set(r as usize, v as u16); }
extern "win64" fn word(m: &mut Md, at: u32) -> u32 { m.svp_word(at as u16) as u32 }

fn step(mode: u32) -> u32 {
    let n = mode >> 11 & 7;
    let n = if n == 0 { 0 } else { 1 << if n == 7 { 7 } else { n - 1 } };
    if mode & 0x8000 != 0 { 0u32.wrapping_sub(n) } else { n }
}

impl Md {
    pub fn svp_reset(&mut self) { self.svp = unsafe { std::mem::zeroed() }; self.svp.pc = 0x400; self.draw.stale = 1; }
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
    #[cfg(test)]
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
            } else if mode & 0x47FF == 0x1C { s.inner[at & 0x3FF] = d; self.draw.stale = 1; s.windows[w] = s.windows[w].wrapping_add(step(mode)); }
        } else if mode & 0xFFF0 == 0x800 {
            let a = (at | (mode as usize & 15) << 16) * 2;
            out = self.rom.get(a..a + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
            s.windows[w] = s.windows[w].wrapping_add(1);
        } else if mode & 0x47FF == 0x18 { out = u16::from_be_bytes([self.mem[place], self.mem[place + 1]]); s.windows[w] = s.windows[w].wrapping_add(step(mode)); }
        s.pmc = s.windows[w];
        Some(out)
    }
    #[cfg(test)]
    fn product(&self) -> u32 { ((self.svp.r[1] as i16 as i32 * self.svp.r[2] as i16 as i32) << 1) as u32 }
    fn svp_get(&mut self, r: usize, op: u16) -> u16 {
        match r {
            0 => 0xFFFF,
            ACC => (self.svp.a >> 16) as u16,
            5 => { let s = &mut self.svp; s.top = if s.top == 0 { 5 } else { s.top - 1 }; s.stack[s.top as usize] }
            #[cfg(test)]
            6 => self.svp.pc,
            #[cfg(test)]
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
    #[cfg(test)]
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
    #[cfg(test)]
    fn svp_load(&mut self, op: u16) -> u16 { let at = self.svp_at((op & 3 | op >> 6 & 4) as usize, op >> 2 & 3, false); self.svp.ram[at] }
    /// Through a pointer kept in memory, to a word of the program.
    #[cfg(test)]
    fn svp_far(&mut self, op: u16) -> u16 {
        let k = (op & 3 | op >> 6 & 4) as usize;
        let at = (k & 4) << 6 | if k & 3 == 3 { op as usize >> 2 & 3 } else { self.svp.p[k] as usize };
        let v = self.svp.ram[at];
        self.svp.ram[at] = v.wrapping_add(1);
        self.svp_word(v)
    }
    #[cfg(test)]
    fn svp_flags(&mut self, v: u32, which: u16) { let st = &mut self.svp.r[ST]; *st = *st & !which | if v == 0 { Z } else { (v >> 16) as u16 & N }; }
    #[cfg(test)]
    fn svp_two(&mut self, op: u16) {
        let x = self.svp_at((op & 3) as usize, op >> 2 & 3, false);
        self.svp.r[1] = self.svp.ram[x];
        let y = self.svp_at((op >> 4 & 3) as usize | 4, op >> 6 & 3, false);
        self.svp.r[2] = self.svp.ram[y];
    }

    /// One instruction after another, as the manual tells it: what the native code is checked against.
    #[cfg(test)]
    fn svp_told(&mut self, count: u32) {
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

/// Makes one block.
struct Make<'a> { a: &'a mut Asm, j: &'a mut Jit, /** Upper half of the keys, for code in its own memory. */ image: u32, inner: bool, pc: u16, /** Instructions so far, and the places that give back the others when the block is left early. */ n: u32, early: Vec<(usize, u32)> }

impl Make<'_> {
    fn call(&mut self, f: usize) { self.a.mov(8, RCX, RBP); self.a.call_far(f); }
    /// To a place known now.
    fn go(&mut self, pc: u16) {
        if pc >= 0x400 { self.j.link(self.a, KEY, pc as u32); }
        else if self.inner { self.j.link(self.a, KEY, self.image | pc as u32); }
        else { self.a.movi(RAX, pc as u32); self.go_far(); }
    }
    /// To the place in EAX.
    fn go_far(&mut self) {
        let a = &mut *self.a;
        a.alui(CMP, 4, R(RAX), 0x400);
        let outside = a.jcc(NC);
        a.st(4, At(RBX, KEY), RAX);
        a.alui(CMP, 4, STALE, 0);
        a.jcc_to(NZ, self.j.exit);
        a.alu(OR, 4, RAX, IMAGE);
        a.land(outside);
        a.jmp_to(self.j.indirect);
    }
    /// EAX = the product, twice.
    fn product(&mut self) { let a = &mut *self.a; a.lds(2, RAX, reg(1)); a.lds(2, RCX, reg(2)); a.imul(4, RAX, R(RCX)); a.alu(ADD, 4, RAX, R(RAX)); }
    /// EAX = a register.
    fn get(&mut self, r: usize, op: u16) {
        match r {
            0 => self.a.movi(RAX, 0xFFFF),
            ACC => self.a.ld(2, RAX, HIGH),
            6 => self.a.movi(RAX, self.pc as u32),
            7 => { self.product(); self.a.sh(SHR, 4, R(RAX), 16); }
            5 | 8..=12 | 14 => { self.a.movi(RDX, r as u32); self.call(get as usize); }
            AL => { if op == 0x000F { self.a.sti(1, SETS, 0); } self.a.ld(2, RAX, TOTAL); }
            _ => self.a.ld(2, RAX, reg(r)),
        }
    }
    /// A register = EAX. True if the block ends there.
    fn set(&mut self, r: usize) -> bool {
        match r {
            0 | 7 => {}
            ACC => self.a.st(2, HIGH, RAX),
            6 => { self.a.ld(2, RAX, R(RAX)); self.go_far(); return true; }
            5 | 8..=12 | 14 => {
                self.a.mov(4, R8, RAX); self.a.movi(RDX, r as u32);
                self.call(put as usize);
                // It may have written over this very block.
                if self.inner && (8..=12).contains(&r) {
                    self.a.alui(CMP, 4, STALE, 0);
                    let same = self.a.jcc(asm::Z);
                    self.a.sti(4, At(RBX, KEY), self.pc as u32);
                    self.a.alui(ADD, 8, R(R12), 0x7FFF);
                    self.early.push((self.a.buf.len() - 4, self.n));
                    self.a.jmp_to(self.j.exit);
                    self.a.land(same);
                }
            }
            AL => self.a.st(2, TOTAL, RAX),
            _ => self.a.st(2, reg(r), RAX),
        }
        false
    }
    /// The word that a pointer shows, in terms of RBX; the pointer moves on. Keeps EAX.
    fn at(&mut self, k: usize, how: u16, write: bool) -> Rm {
        let side = RAM + ((k & 4) as i32) * 128;
        if k & 3 == 3 { return At(RBX, side + how as i32 * 2); }
        let (a, p) = (&mut *self.a, At(RBX, POINT + k as i32));
        a.ld(1, RCX, p);
        match how {
            0 => {}
            1 => a.alui(ADD, 1, p, 1),
            _ if write => a.alui(ADD, 1, p, if how == 2 { 0xFF } else { 1 }),
            _ => {
                a.ld(2, R8, reg(ST)); a.alui(AND, 4, R(R8), 7);
                a.mov64(RDX, CIRCLE.as_ptr() as usize);
                a.ld(1, R8, Ix(RDX, R8, 0, 0));
                // The bits that change, within the circle.
                a.lea(4, RDX, At(RCX, if how == 2 { -1 } else { 1 }));
                a.alu(XOR, 4, RDX, R(RCX)); a.alu(AND, 4, RDX, R(R8)); a.alu(XOR, 4, RDX, R(RCX));
                a.st(1, p, RDX);
            }
        }
        Ix(RBX, RCX, 1, side)
    }
    fn load(&mut self, op: u16) { let at = self.at(point(op), op >> 2 & 3, false); self.a.ld(2, RAX, at); }
    fn far(&mut self, op: u16) {
        let k = point(op);
        let at = self.at(k, if k & 3 == 3 { op >> 2 & 3 } else { 0 }, false);
        self.a.ld(2, RDX, at); self.a.alui(ADD, 2, at, 1);
        self.call(word as usize);
    }
    fn two(&mut self, op: u16) {
        for (k, how, r) in [(op & 3, op >> 2 & 3, 1), (op >> 4 & 3 | 4, op >> 6 & 3, 2)] { let at = self.at(k as usize, how, false); self.a.ld(2, RAX, at); self.a.st(2, reg(r), RAX); }
    }
    /// The flags of EAX.
    fn flags(&mut self, which: u16) {
        let a = &mut *self.a;
        a.ld(2, RCX, reg(ST)); a.alui(AND, 4, R(RCX), !which as u32);
        a.alu(XOR, 4, RDX, R(RDX)); a.test(4, RAX, RAX); a.set(asm::Z, R(RDX)); a.sh(SHL, 4, R(RDX), 13);
        a.sh(SHR, 4, R(RAX), 16); a.alui(AND, 4, R(RAX), N as u32);
        a.alu(OR, 4, RCX, R(RDX)); a.alu(OR, 4, RCX, R(RAX));
        a.st(2, reg(ST), RCX);
    }
    /// Jumps when the condition of `op` does not hold. `Err`: it never does, or always.
    fn unless(&mut self, op: u16) -> Result<usize, bool> {
        let bit = match op & 0xF0 { 0 => return Err(true), 0x50 => Z, 0x70 => N, _ => return Err(false) };
        self.a.testi(2, reg(ST), bit as u32);
        Ok(self.a.jcc(if op & 0x100 != 0 { asm::Z } else { NZ }))
    }
}
fn point(op: u16) -> usize { (op & 3 | op >> 6 & 4) as usize }

impl Md {
    /// Runs so many instructions, or a few more that the next time makes up for.
    pub fn svp_run(&mut self, count: u32) {
        self.draw.left += count as i64 - self.svp.r[0] as i64;
        let m: *mut Md = self;
        while self.draw.left > 0 {
            let pc = self.svp.pc;
            if pc < 0x400 && self.draw.stale != 0 { self.svp_image(); }
            let key = if pc < 0x400 { self.draw.image | pc as u32 } else { pc as u32 };
            self.draw.key = key;
            // Sound: the machine never moves, and what makes a block does not touch the blocks themselves.
            unsafe {
                let jit = (*m).draw.jit.get_or_insert_with(|| Jit::new(&raw mut (*m).svp as usize, m as usize, m as usize, KEY, LEFT, 0));
                jit.run(key, std::ptr::null_mut(), |j, a| (None, (*m).svp_block(j, a, key)));
            }
            self.svp.pc = self.draw.key as u16;
        }
        self.svp.r[0] = -std::mem::take(&mut self.draw.left) as u16;
    }
    /// The code changed under the blocks: a cheat in the cartridge.
    pub fn svp_again(&mut self) { if let Some(j) = &mut self.draw.jit { j.flush(); } }
    fn svp_image(&mut self) {
        let d = &mut self.draw;
        let k = d.seen.iter().position(|s| **s == self.svp.inner).unwrap_or_else(|| {
            // shortcut: numbers mixed with the program make a new one each time they change; the game does not do it.
            if d.seen.len() == 1024 { d.seen.clear(); if let Some(j) = &mut d.jit { j.flush(); } }
            d.seen.push(Box::new(self.svp.inner));
            d.seen.len() - 1
        });
        (d.image, d.stale) = ((k as u32 + 1) << 16, 0);
    }
    fn svp_block(&self, j: &mut Jit, a: &mut Asm, key: u32) -> u32 {
        a.test(8, R12, R12);
        a.jcc_to(LE, j.exit);
        a.alui(SUB, 8, R(R12), 0x7FFF);
        let count = a.buf.len() - 4;
        let start = key as u16;
        let mut b = Make { a, j, image: key & 0xFFFF_0000, inner: start < 0x400, pc: start, n: 0, early: vec![] };
        let mut open = true;
        while open && b.n < LONGEST && (b.n == 0 || b.inner == (b.pc < 0x400)) { b.n += 1; open = !self.svp_one(&mut b); }
        if open { let pc = b.pc; b.go(pc); }
        let (n, early) = (b.n, b.early);
        a.buf[count..count + 4].copy_from_slice(&n.to_le_bytes());
        for (at, done) in early { a.buf[at..at + 4].copy_from_slice(&(n - done).to_le_bytes()); }
        n
    }
    /// Translates an instruction. True if the block ends there.
    fn svp_one(&self, b: &mut Make) -> bool {
        let next = |b: &mut Make| { let v = self.svp_word(b.pc); b.pc = b.pc.wrapping_add(1); v };
        let op = next(b);
        let (low, to, point) = (op as usize & 15, op as usize >> 4 & 15, point(op));
        let pointer = At(RBX, POINT + point as i32);
        let direct = At(RBX, RAM + (op as i32 & 0x1FF) * 2);
        match op >> 9 {
            0 if op == 0 => {}
            0 if op == 0x37 => { b.product(); b.a.st(4, TOTAL, RAX); }
            0 => { b.get(low, op); return b.set(to); }
            1 => { b.load(op); return b.set(to); }
            2 => { b.get(to, op); let at = b.at(point, op >> 2 & 3, true); b.a.st(2, at, RAX); }
            4 => { let v = next(b); b.a.movi(RAX, v as u32); return b.set(to); }
            5 => { b.far(op); return b.set(to); }
            6 => { let v = next(b); let at = b.at(point, op >> 2 & 3, true); b.a.sti(2, at, v as u32); }
            7 => { b.a.ld(2, RAX, HIGH); b.a.st(2, direct, RAX); }
            9 => { b.a.ld(1, RAX, pointer); return b.set(to); }
            10 => { b.get(to, op); b.a.st(1, pointer, RAX); }
            12..=15 => b.a.sti(1, At(RBX, POINT + (op as i32 >> 8 & 7)), op as u32 & 255),
            0x24 | 0x26 => {
                let new = next(b);
                let after = b.pc;
                let not = b.unless(op);
                if not == Err(false) { return false; }
                if op >> 9 == 0x24 { b.a.movi(RAX, after as u32); b.set(5); }
                b.go(new);
                if let Ok(not) = not { b.a.land(not); b.go(after); }
                return true;
            }
            0x25 => { b.a.ld(2, RDX, HIGH); b.call(word as usize); return b.set(to); }
            0x48 => {
                let not = b.unless(op);
                if not == Err(false) { return false; }
                b.a.ld(4, RAX, TOTAL);
                match op & 7 {
                    2 => b.a.sh(SAR, 4, R(RAX), 1), 3 => b.a.alu(ADD, 4, RAX, R(RAX)), 6 => b.a.un(3, 4, R(RAX)),
                    7 => { b.a.mov(4, RCX, RAX); b.a.sh(SAR, 4, R(RCX), 31); b.a.alu(XOR, 4, RAX, R(RCX)); b.a.alu(SUB, 4, RAX, R(RCX)); }
                    _ => {}
                }
                b.a.st(4, TOTAL, RAX);
                b.flags(Z | N);
                if let Ok(not) = not { b.a.land(not); }
            }
            0x1B | 0x4B => {
                b.product();
                b.a.mov(4, RCX, RAX); b.a.ld(4, RAX, TOTAL); b.a.alu(if op >> 9 == 0x1B { SUB } else { ADD }, 4, RAX, R(RCX)); b.a.st(4, TOTAL, RAX);
                b.flags(Z | N);
                b.two(op);
            }
            0x5B => { b.a.sti(4, TOTAL, 0); b.a.alui(AND, 2, reg(ST), !FLAGS as u32); b.two(op); }
            k => {
                let mut whole = false;
                match k & 15 {
                    0 if low == ACC => { b.a.ld(4, RAX, TOTAL); whole = true; }
                    0 if low == 7 => { b.product(); whole = true; }
                    0 => b.get(low, op),
                    1 => b.load(op),
                    3 => b.a.ld(2, RAX, direct),
                    4 => { let v = next(b); b.a.movi(RAX, v as u32); }
                    5 => b.far(op),
                    9 => b.a.ld(1, RAX, pointer),
                    12 => b.a.movi(RAX, op as u32 & 255),
                    _ => return false,
                }
                if k >> 4 == 0 { if whole { b.a.sh(SHR, 4, R(RAX), 16); } b.a.st(2, HIGH, RAX); return false; }
                let how = match k >> 4 { 1 | 3 => SUB, 4 => ADD, 5 => AND, 6 => OR, 7 => XOR, _ => return false };
                if !whole { b.a.sh(SHL, 4, R(RAX), 16); }
                b.a.mov(4, RCX, RAX); b.a.ld(4, RAX, TOTAL); b.a.alu(how, 4, RAX, R(RCX));
                if k >> 4 != 3 { b.a.st(4, TOTAL, RAX); }
                b.flags(FLAGS);
            }
        }
        false
    }
}

/// Programs made at random run the same both ways.
#[test]
fn as_told() {
    let mut seed = 0x2545_F491u32;
    let mut any = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
    let mut ran = [0u32; 128];
    let machine = |rom: &[u8]| { let c = crate::md::Console::new(rom.to_vec()).unwrap(); assert!(c.cart.kind == crate::cart::Kind::Drawing); c };
    for round in 0..60 {
        // The first half of the cartridge is program, all of it can be read.
        let mut op = || -> u16 {
            let v = any() as u16;
            match any() % 16 {
                0 => 0x0800 | v & 0xF0, 1 => 0x4C00 | v & 0x1F0, 2 => 0x4800 | v & 0x1F0, 3 => 0x9000 | v & 0x1F7, 4 => 0x9600 | v & 0x1FF, 5 => 0x3600 | v & 0x1FF,
                6 => 0x0000 | v & 0xFF, 7 => [0x0065, 0x4A00, 0x4A60, 0xB700, 0x0037, 0x00EF, 0x00FE, 0x0840][v as usize & 7],
                // The windows, in modes that reach the memories.
                8 => 0x0880 | v & 0x70, 9 => 0x0080 | v & 0x7F, 10 => 0x0008 | v & 0xF7,
                _ => v,
            }
        };
        let mut rom: Vec<u8> = (0..0x2_0000).flat_map(|_| op().to_be_bytes()).collect();
        rom[..8].copy_from_slice(&[0, 0xFF, 0, 0, 0, 0, 2, 0]);
        rom[0x100..0x200].fill(b' ');
        rom[0x1C8..0x1CA].copy_from_slice(b"SV");
        rom[0x200..0x202].copy_from_slice(&[0x60, 0xFE]);
        let (mut a, mut b) = (machine(&rom), machine(&rom));
        let inner: Vec<u16> = (0..0x400).map(|_| op()).collect();
        let modes = [0x0018, 0x4018, 0x0418, 0x0818, 0x8818, 0x0800, 0x0801, 0x081C, 0x001C, 0x3818, 0x4418];
        let words: Vec<u32> = (0..16).map(|_| modes[any() as usize % modes.len()] << 16 | any() & 0xFFFF).collect();
        let ram: Vec<u16> = (0..512).map(|_| any() as u16).collect();
        for c in [&mut a, &mut b] {
            c.svp.inner.copy_from_slice(&inner); c.svp.windows.copy_from_slice(&words); c.svp.ram.copy_from_slice(&ram);
            c.svp.pc = if round & 1 == 0 { 0x400 } else { 0 };
            c.svp.r[ST] = 0x60;
            c.draw.stale = 1;
        }
        for turn in 0..400 {
            let n = 1 + any() % 300;
            let before = a.svp.r[0] as u32;
            a.svp_run(n);
            let ahead = a.svp.r[0] as u32;
            // The other processor speaks to it too, and a random jump leaves the loops.
            let real = n + ahead - before;
            for _ in 0..real { let op = b.svp_word(b.svp.pc); ran[op as usize >> 9] += 1; b.svp_told(1); }
            let (mut x, y) = (a.svp, b.svp);
            x.r[0] = 0;
            assert!(x.pc == y.pc && x.a == y.a && x.r == y.r && x.p == y.p && x.stack == y.stack && x.set == y.set && x.top == y.top && x.windows == y.windows && x.pmc == y.pmc && x.ram == y.ram && x.inner == y.inner, "{round} {turn}: {:X} {:X}, {:X} {:X}, {:X?} {:X?}, {:X?} {:X?}", x.pc, y.pc, x.a, y.a, x.r, y.r, x.p, y.p);
            let (pc, st, set) = (any() as u16 & 0x7FFF, any() as u16 & 0x67, any() as u8 & 15);
            for c in [&mut a, &mut b] { c.svp_write(set as u32, st as u8); if turn & 3 == 0 { c.svp.pc = if st & 1 == 0 { pc } else { pc & 0x3FF }; c.svp.r[ST] ^= st; } }
        }
        assert!(a.mem[SVP..] == b.mem[SVP..], "{round}: memory");
    }
    // Every kind of instruction was met.
    for (k, n) in ran.iter().enumerate() { assert!(*n > 0, "{k:X}"); }
}
