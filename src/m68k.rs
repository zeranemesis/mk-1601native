//! The 68000 to x86-64. Its registers stay in memory, its flags follow those of the host, which have the same meaning.
//! Time is exact to the instruction: a block that would run past the next event is replaced by its instructions one by one.
use crate::{asm::*, jit::{Jit, MARKS}, md::Md};
use std::mem::offset_of;

/// Key: address, bank of the cartridge from bit 24, and this for a single instruction.
pub const STEP: u32 = 1 << 31;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Cpu {
    pub cyc: u64, pub next: u64, pub key: u32,
    /// D0 to D7, A0 to A7.
    pub r: [u32; 16],
    /// The stack pointer not in use.
    pub other: u32,
    /// Each flag is 0 or 1. V and C are cleared together.
    pub x: u8, pub n: u8, pub z: u8, pub v: u8, pub c: u8,
    /// Upper half of the status register.
    pub sr: u8, pub stopped: u8, pub ram_code: u8,
    /// Something that changes with time was read: the loop doing it is no idle one.
    pub timed: u32,
    /// What a key adds to an address, for each 512K.
    pub banks: [u32; 32],
}
const CYC: i32 = offset_of!(Cpu, cyc) as i32; const NEXT: i32 = offset_of!(Cpu, next) as i32; const KEY: i32 = offset_of!(Cpu, key) as i32;
const X_: i32 = offset_of!(Cpu, x) as i32; const N_: i32 = offset_of!(Cpu, n) as i32; const Z_: i32 = offset_of!(Cpu, z) as i32; const V_: i32 = offset_of!(Cpu, v) as i32; const C_: i32 = offset_of!(Cpu, c) as i32;
const REGS: i32 = offset_of!(Cpu, r) as i32; const OTHER: i32 = offset_of!(Cpu, other) as i32; const SR: i32 = offset_of!(Cpu, sr) as i32; const BANKS: i32 = offset_of!(Cpu, banks) as i32;
pub const KEY_AT: i32 = KEY; pub const CYC_AT: i32 = CYC;
const fn reg(r: usize) -> Rm { At(RBX, REGS + r as i32 * 4) }
const SP: usize = 15;

impl Cpu {
    pub fn status(&self) -> u32 { (self.sr as u32) << 8 | (self.x << 4 | self.n << 3 | self.z << 2 | self.v << 1 | self.c) as u32 }
    pub fn set_ccr(&mut self, v: u32) { let b = |n: u32| (v >> n & 1) as u8; (self.x, self.n, self.z, self.v, self.c) = (b(4), b(3), b(2), b(1), b(0)); }
    pub fn set_status(&mut self, v: u32) {
        self.set_ccr(v);
        let new = (v >> 8) as u8 & 0xA7;
        if (new ^ self.sr) & 0x20 != 0 { std::mem::swap(&mut self.r[SP], &mut self.other); }
        self.sr = new;
        // An interrupt may be waiting for this.
        self.next = 0;
    }
}

/// One entry for each 64K: a host address, or 0 when Rust must answer.
#[repr(C)]
pub struct Map { pub rd: [usize; 256], pub wr: [usize; 256] }

// ---- What native code asks of Rust ----
extern "win64" fn read8(m: &mut Md, at: u32, from: usize) -> u32 { m.from = from; m.read8(at & 0xFF_FFFF) as u32 }
extern "win64" fn read16(m: &mut Md, at: u32, from: usize) -> u32 { m.from = from; m.read16(at & 0xFF_FFFF) as u32 }
extern "win64" fn read32(m: &mut Md, at: u32, from: usize) -> u32 { m.from = from; (m.read16(at & 0xFF_FFFF) as u32) << 16 | m.read16(at.wrapping_add(2) & 0xFF_FFFF) as u32 }
extern "win64" fn write8(m: &mut Md, at: u32, v: u32) { m.write8(at & 0xFF_FFFF, v as u8); }
extern "win64" fn write16(m: &mut Md, at: u32, v: u32) { m.write16(at & 0xFF_FFFF, v as u16); }
extern "win64" fn write32(m: &mut Md, at: u32, v: u32) { m.write16(at & 0xFF_FFFF, (v >> 16) as u16); m.write16(at.wrapping_add(2) & 0xFF_FFFF, v as u16); }
extern "win64" fn changed(m: &mut Md, host: usize) { let at = host - m.mem.as_ptr() as usize; for k in at..at + 4 { m.rewritten(k); } }
extern "win64" fn idle(m: &mut Md, turn: u32) { let c = &mut m.cpu; if c.timed == 0 && c.next > c.cyc { c.cyc += (c.next - c.cyc - 1) / turn as u64 * turn as u64; } c.timed = 0; }
extern "win64" fn status(m: &mut Md) -> u32 { m.cpu.status() }
extern "win64" fn set_status(m: &mut Md, v: u32) { m.cpu.set_status(v); }
extern "win64" fn set_ccr(m: &mut Md, v: u32) { m.cpu.set_ccr(v); }
extern "win64" fn trap(m: &mut Md, vector: u32, back: u32) { m.exception(vector, back); }
extern "win64" fn rte(m: &mut Md) {
    let sp = m.cpu.r[SP];
    let (s, pc) = (read16(m, sp, m.from), read32(m, sp.wrapping_add(2), m.from));
    m.cpu.r[SP] = sp.wrapping_add(6);
    m.cpu.set_status(s);
    m.go(pc);
}
extern "win64" fn rtr(m: &mut Md) {
    let sp = m.cpu.r[SP];
    let (s, pc) = (read16(m, sp, m.from), read32(m, sp.wrapping_add(2), m.from));
    m.cpu.r[SP] = sp.wrapping_add(6);
    m.cpu.set_ccr(s);
    m.go(pc);
}
extern "win64" fn reset_line(m: &mut Md) { m.reset_line(); }
/// Zero if the division is refused: by zero, it has its own exception.
extern "win64" fn divide(m: &mut Md, by: u32, to: u32) -> u32 {
    let (c, signed) = (&mut m.cpu, to & 8 != 0);
    let r = to as usize & 7;
    if by & 0xFFFF == 0 { (c.n, c.z, c.v, c.c) = (0, 0, 0, 0); return 0; }
    let n = c.r[r];
    c.c = 0;
    let (q, rest, fits) = if signed {
        let (n, by) = (n as i32 as i64, by as u16 as i16 as i64);
        let q = n / by;
        (q as u32, (n % by) as u32, (-0x8000..0x8000).contains(&q))
    } else { let by = by & 0xFFFF; (n / by, n % by, n / by < 0x10000) };
    if fits { (c.n, c.z, c.v) = ((q >> 15 & 1) as u8, (q & 0xFFFF == 0) as u8, 0); c.r[r] = rest << 16 | q & 0xFFFF; } else { (c.n, c.z, c.v) = (1, 0, 1); }
    1
}
/// Decimal. `kind`: 0 adds, 1 takes `s` away from `d`.
extern "win64" fn decimal(c: &mut Cpu, s: u32, d: u32, kind: u32) -> u32 {
    let (s, d, x) = (s & 255, d & 255, c.x as u32);
    let r = if kind == 0 {
        let plain = s + d + x;
        let fix = if (s & 15) + (d & 15) + x > 9 { 6 } else { 0 };
        let carry = plain + fix > 0x9F;
        let r = plain + fix + if carry { 0x60 } else { 0 };
        c.c = carry as u8;
        c.v = (!plain & r & 0x80 != 0) as u8;
        r
    } else {
        let plain = d.wrapping_sub(s).wrapping_sub(x);
        let fix = if (d & 15) < (s & 15) + x { 6 } else { 0 };
        let r = plain.wrapping_sub(fix).wrapping_sub(if d < s + x { 0x60 } else { 0 });
        c.c = (d < s + x || plain.wrapping_sub(fix) & 0x100 != 0 && d >= s + x) as u8;
        c.v = (plain & !r & 0x80 != 0) as u8;
        r
    } & 255;
    c.x = c.c;
    c.n = (r >> 7) as u8;
    if r != 0 { c.z = 0; }
    r
}
/// `kind`: ASR LSR ROXR ROR, then the same to the left from 4; size in bytes from bit 4. Time goes with the count.
extern "win64" fn shift(m: &mut Md, kind: u32, v: u32, n: u32) -> u32 {
    let turn = m.turn as u64;
    let c = &mut m.cpu;
    let (bits, n) = ((kind >> 4) * 8, n & 63);
    c.cyc += 2 * n as u64 * turn;
    let mask = if bits == 32 { !0 } else { (1 << bits) - 1 };
    let top = bits - 1;
    let mut v = v & mask;
    let first = v;
    let mut out = if kind & 3 == 2 { c.x as u32 } else { 0 };
    let mut moved = 0;
    for _ in 0..n {
        if kind & 4 != 0 {
            let into = match kind & 3 { 2 => out, 3 => v >> top & 1, _ => 0 };
            out = v >> top & 1;
            v = (v << 1 | into) & mask;
            moved |= v ^ first;
        } else {
            let into = match kind & 3 { 0 => v >> top & 1, 1 => 0, 2 => out, _ => v & 1 };
            out = v & 1;
            v = v >> 1 | into << top;
        }
    }
    if n > 0 && kind & 3 != 3 { c.x = out as u8; }
    c.c = out as u8;
    (c.n, c.z, c.v) = ((v >> top & 1) as u8, (v == 0) as u8, (kind & 7 == 4 && moved >> top & 1 != 0) as u8);
    v
}

/// Shared routines: address in ESI, which is kept like EDI; result in EAX, value written in EDI. For 1, 2 and 4 bytes.
#[derive(Clone, Copy)]
pub struct Bus { rd: [usize; 3], wr: [usize; 3], code: usize }
impl Bus {
    pub fn new(j: &mut Jit) -> Bus {
        const WR: i32 = 256 * 8;
        let marks = MARKS as i32;
        let far = |a: &mut Asm, f: usize| { a.st(8, At(RBX, CYC), R12); a.mov(8, RCX, RBP); a.alui(SUB, 8, R(RSP), 40); a.call_far(f); a.alui(ADD, 8, R(RSP), 40); a.ld(8, R12, At(RBX, CYC)); a.ret(); };
        // Host address of the page in RAX, place in it in EDX.
        let page = |a: &mut Asm, table: i32| {
            a.mov(4, RCX, RSI); a.sh(SHR, 4, R(RCX), 16); a.ld(1, RCX, R(RCX));
            a.ld(8, RAX, Ix(R13, RCX, 3, table)); a.ld(2, RDX, R(RSI)); a.test(8, RAX, RAX);
            a.jcc(Z)
        };
        let mut rd = |w: u8, f: usize| j.shared(|a| {
            let slow = page(a, 0);
            let edge = if w == 4 { a.alui(CMP, 4, R(RDX), 0xFFFC); Some(a.jcc(A)) } else { None };
            a.ld(w, RAX, Ix(RAX, RDX, 0, 0));
            if w == 2 { a.sh(ROL, 2, R(RAX), 8); } else if w == 4 { a.swap(RAX); }
            a.ret();
            a.land(slow);
            if let Some(e) = edge { a.land(e); }
            // Where the block called from: what the processor read ahead is known there.
            a.mov(4, RDX, RSI); a.ld(8, R8, At(RSP, 0)); far(a, f);
        });
        let rd = [rd(1, read8 as usize), rd(2, read16 as usize), rd(4, read32 as usize)];
        // Host address in RAX: what was written there was code.
        let code = j.shared(|a| { a.mov(8, RDX, RAX); far(a, changed as usize); });
        let mut wr = |w: u8, f: usize| j.shared(|a| {
            let slow = page(a, WR);
            let edge = if w == 4 { a.alui(CMP, 4, R(RDX), 0xFFFC); Some(a.jcc(A)) } else { None };
            a.lea(8, RAX, Ix(RAX, RDX, 0, 0));
            a.mov(4, RCX, RDI);
            if w == 2 { a.sh(ROL, 2, R(RCX), 8); } else if w == 4 { a.swap(RCX); }
            a.st(w, At(RAX, 0), RCX);
            a.alui(CMP, w, At(RAX, marks), 0);
            a.jcc_to(NZ, code);
            a.ret();
            a.land(slow);
            if let Some(e) = edge { a.land(e); }
            a.mov(4, RDX, RSI); a.mov(4, R8, RDI); far(a, f);
        });
        let wr = [wr(1, write8 as usize), wr(2, write16 as usize), wr(4, write32 as usize)];
        Bus { rd, wr, code }
    }
}

// ---- Reading instructions ----
const FX: u8 = 1; const FN: u8 = 2; const FZ: u8 = 4; const FV: u8 = 8; const FC: u8 = 16;
const NZVC: u8 = FN | FZ | FV | FC; const ALL: u8 = 31;
#[derive(Clone, Copy, PartialEq, Debug)]
enum K {
    Illegal, LineA, LineF,
    /// Operation of the host with a number.
    Imm(u8), ToCcr(u8), ToSr(u8), Bit, Movep, Move, Movea,
    FromSr, MoveCcr, MoveSr, Negx, Clr, Neg, Not, Nbcd, Swap, Pea, Ext, Movem, Tst, Tas, Trap, Link, Unlk, Usp, Reset, Nop, Stop, Rte, Rts, Trapv, Rtr, Jsr, Jmp, Chk, Lea,
    Quick(u8), Scc, Dbcc, Bcc, Bsr, Moveq,
    /// Operation of the host between a register and the rest.
    Two(u8), Adr(u8), With(u8), Div, Mul, Bcd, Cmpm, Exg, Shift, ShiftMem,
}
#[derive(Clone, Copy)]
struct Ins { at: u32, op: u16, k: K, len: u32, cyc: u32, /** Longest time. */ most: u32, need: u8, give: u8 }

const DATA: u16 = 0xFFD; const CHANGE: u16 = 0x1FD; const MEMORY: u16 = 0x1FC; const CONTROL: u16 = 0x7E4;
fn place(ea: u16) -> usize { let (m, r) = (ea >> 3 & 7, ea & 7); if m < 7 { m as usize } else { 7 + r as usize } }
fn fits(ea: u16, kinds: u16) -> bool { place(ea) < 12 && kinds >> place(ea) & 1 != 0 }
/// Size in bytes from the usual two bits, 0 for the fourth value.
fn size(op: u16) -> u8 { [1, 2, 4, 0][(op >> 6 & 3) as usize] }

fn kind(op: u16) -> K {
    let (ea, s) = (op & 63, size(op));
    let when = |ok: bool, k: K| if ok { k } else { K::Illegal };
    let two = |host: u8| if op & 0x100 == 0 { when(s != 0 && fits(ea, if matches!(host, ADD | SUB | CMP) && s > 1 { 0xFFF } else { DATA }), K::Two(host)) } else { when(s != 0 && fits(ea, MEMORY), K::With(host)) };
    match op >> 12 {
        0 => {
            if op & 0x138 == 0x108 { return K::Movep; }
            if op & 0x100 != 0 { return when(fits(ea, if s == 1 { DATA } else { CHANGE }), K::Bit); }
            let host = match op >> 9 & 7 { 0 => OR, 1 => AND, 2 => SUB, 3 => ADD, 4 => return when(fits(ea, if s == 1 { 0x7FD } else { CHANGE }), K::Bit), 5 => XOR, 6 => CMP, _ => return K::Illegal };
            if matches!(host, OR | AND | XOR) && ea == 0x3C { return match s { 1 => K::ToCcr(host), 2 => K::ToSr(host), _ => K::Illegal }; }
            when(s != 0 && fits(ea, CHANGE), K::Imm(host))
        }
        1..=3 => {
            let to = (op >> 6 & 7) << 3 | op >> 9 & 7;
            let byte = op >> 12 == 1;
            if !fits(ea, if byte { DATA } else { 0xFFF }) { return K::Illegal; }
            if to >> 3 == 1 { when(!byte, K::Movea) } else { when(fits(to, CHANGE), K::Move) }
        }
        4 => match op >> 6 & 63 {
            _ if op & 0x1C0 == 0x1C0 => when(fits(ea, CONTROL), K::Lea),
            _ if op & 0x1C0 == 0x180 => when(fits(ea, DATA), K::Chk),
            3 => when(fits(ea, CHANGE), K::FromSr), 0x13 => when(fits(ea, DATA), K::MoveCcr), 0x1B => when(fits(ea, DATA), K::MoveSr),
            0..=2 => when(fits(ea, CHANGE), K::Negx), 8..=10 => when(fits(ea, CHANGE), K::Clr), 0x10..=0x12 => when(fits(ea, CHANGE), K::Neg), 0x18..=0x1A => when(fits(ea, CHANGE), K::Not),
            0x20 => when(fits(ea, CHANGE), K::Nbcd),
            0x21 => if ea < 8 { K::Swap } else { when(fits(ea, CONTROL), K::Pea) },
            0x22 | 0x23 => if ea < 8 { K::Ext } else { when(fits(ea, 0x1F4), K::Movem) },
            0x32 | 0x33 => when(fits(ea, 0x7EC), K::Movem),
            0x28..=0x2A => when(fits(ea, CHANGE), K::Tst), 0x2B => when(fits(ea, CHANGE), K::Tas),
            0x39 => match ea { 0..=15 => K::Trap, 16..=23 => K::Link, 24..=31 => K::Unlk, 32..=47 => K::Usp, 48 => K::Reset, 49 => K::Nop, 50 => K::Stop, 51 => K::Rte, 53 => K::Rts, 54 => K::Trapv, 55 => K::Rtr, _ => K::Illegal },
            0x3A => when(fits(ea, CONTROL), K::Jsr), 0x3B => when(fits(ea, CONTROL), K::Jmp),
            _ => K::Illegal,
        },
        5 => if s != 0 { when(fits(ea, if s == 1 { CHANGE } else { 0x1FF }), K::Quick(if op & 0x100 != 0 { SUB } else { ADD })) } else if ea >> 3 == 1 { K::Dbcc } else { when(fits(ea, CHANGE), K::Scc) },
        6 => if op >> 8 & 15 == 1 { K::Bsr } else { K::Bcc },
        7 => when(op & 0x100 == 0, K::Moveq),
        0xA => K::LineA, 0xF => K::LineF,
        8 | 0xC if s == 0 => when(fits(ea, DATA), if op >> 12 == 8 { K::Div } else { K::Mul }),
        8 | 0xC if op & 0x1F0 == 0x100 => K::Bcd,
        8 => two(OR),
        0xC if matches!(op & 0x1F8, 0x140 | 0x148 | 0x188) => K::Exg,
        0xC => two(AND),
        9 | 0xD => {
            let host = if op >> 12 == 9 { SUB } else { ADD };
            if s == 0 { K::Adr(host) } else if op & 0x130 == 0x100 { K::With(if host == ADD { ADC } else { SBB }) } else { two(host) }
        }.checked(ea),
        0xB => if s == 0 { K::Adr(CMP).checked(ea) } else if op & 0x100 == 0 { two(CMP) } else if ea >> 3 == 1 { K::Cmpm } else { when(fits(ea, CHANGE), K::With(XOR)) },
        _ => if s != 0 { K::Shift } else { when(op & 0x800 == 0 && fits(ea, MEMORY), K::ShiftMem) },
    }
}
impl K { fn checked(self, ea: u16) -> K { if matches!(self, K::Adr(_)) && !fits(ea, 0xFFF) { K::Illegal } else { self } } }

/// Bytes after the instruction for an address.
fn more(ea: u16, s: u8) -> u32 { match place(ea) { 5 | 6 | 7 | 9 | 10 => 2, 8 => 4, 11 => if s == 4 { 4 } else { 2 }, _ => 0 } }
/// Time to reach an operand.
fn reach(ea: u16, s: u8) -> u32 { let t = [0, 0, 4, 4, 6, 8, 10, 8, 12, 8, 10, 4][place(ea)]; if s == 4 && t > 0 { t + 4 } else { t } }

fn decode(at: u32, code: &dyn Fn(u32) -> u16) -> Ins {
    let op = code(at);
    let k = kind(op);
    let (ea, s) = (op & 63, size(op));
    let long = |a: u32, b: u32| if s == 4 { b } else { a };
    let direct = ea < 16;
    // Registers and numbers have nothing to read meanwhile.
    let quiet = direct || ea == 0x3C;
    let (mut len, mut cyc, mut need, mut give) = (2, 4, 0, 0);
    let mut extra = 0;
    let mut e = |s: u8| { len += more(ea, s); reach(ea, s) };
    match k {
        K::Illegal | K::LineA | K::LineF | K::Trap => cyc = 34,
        K::Imm(h) => {
            let r = e(s);
            cyc = r + if direct { if h == CMP { long(8, 14) } else { long(8, 16) } } else if h == CMP { long(8, 12) } else { long(12, 20) };
            len += if s == 4 { 4 } else { 2 };
            give = if matches!(h, ADD | SUB) { ALL } else { NZVC };
        }
        K::ToCcr(_) | K::ToSr(_) => { len = 4; cyc = 20; (need, give) = (ALL, 0); }
        K::Bit => {
            let r = e(1);
            let number = op & 0x100 == 0;
            cyc = r + match (op >> 6 & 3, direct) { (0, true) => 6, (0, false) => 4, (2, true) => 10, _ => 8 } + if number { 4 } else { 0 };
            if number { len += 2; }
            give = FZ;
        }
        K::Movep => { len = 4; cyc = if op & 0x40 != 0 { 24 } else { 16 }; }
        K::Move | K::Movea => {
            let s = [0, 1, 4, 2][(op >> 12) as usize];
            let to = (op >> 6 & 7) << 3 | op >> 9 & 7;
            cyc = 4 + e(s) + reach(to, s) - if to >> 3 == 4 { 2 } else { 0 };
            len += more(to, s);
            if k == K::Move { give = NZVC; }
        }
        K::FromSr => { cyc = if direct { 6 } else { 8 + e(2) }; need = ALL; }
        K::MoveCcr | K::MoveSr => { cyc = 12 + e(2); give = ALL; }
        K::Negx => { cyc = if direct { long(4, 6) } else { long(8, 12) + e(s) }; (need, give) = (FX | FZ, ALL); }
        K::Clr | K::Not | K::Neg => { cyc = if direct { long(4, 6) } else { long(8, 12) + e(s) }; give = if k == K::Neg { ALL } else { NZVC }; }
        K::Nbcd => { cyc = if direct { 6 } else { 8 + e(1) }; (need, give) = (FX | FZ, ALL); }
        K::Swap | K::Ext | K::Moveq => give = NZVC,
        K::Pea => { cyc = [0, 0, 12, 0, 0, 16, 20, 16, 20, 16, 20, 0][place(ea)]; e(4); }
        K::Lea => { cyc = [0, 0, 4, 0, 0, 8, 12, 8, 12, 8, 12, 0][place(ea)]; e(4); }
        K::Jmp => { cyc = [0, 0, 8, 0, 0, 10, 14, 10, 12, 10, 14, 0][place(ea)]; e(4); }
        K::Jsr => { cyc = [0, 0, 16, 0, 0, 18, 22, 18, 20, 18, 22, 0][place(ea)]; e(4); }
        K::Movem => {
            let n = code(at + 2).count_ones() * if op & 0x40 != 0 { 8 } else { 4 };
            cyc = if op & 0x400 != 0 { 12 } else { 8 } + n + match place(ea) { 5 | 7 | 9 => 4, 6 | 10 => 6, 8 => 8, _ => 0 };
            e(4);
            len += 2;
        }
        K::Tst => { cyc = 4 + e(s); give = NZVC; }
        K::Tas => { cyc = if direct { 4 } else { 10 + e(1) }; give = NZVC; }
        K::Link => { len = 4; cyc = 16; }
        K::Unlk => cyc = 12,
        K::Reset => cyc = 132,
        K::Stop => len = 4,
        K::Rte | K::Rtr => (cyc, need) = (20, ALL),
        K::Rts => cyc = 16,
        K::Trapv => (need, extra) = (FV, 30),
        K::Chk => { cyc = 10 + e(2); extra = 34; give = NZVC; }
        K::Quick(_) => { cyc = if ea >> 3 == 1 { 8 } else if direct { long(4, 8) } else { long(8, 12) + e(s) }; if ea >> 3 != 1 { give = ALL; } }
        K::Scc => { cyc = if direct { 4 } else { 8 + e(1) }; extra = 2; need = tested(op >> 8 & 15); }
        K::Dbcc => { len = 4; cyc = 10; extra = 4; need = tested(op >> 8 & 15); }
        K::Bcc => { len = if op & 255 == 0 { 4 } else { 2 }; cyc = if op & 0xF00 == 0 { 10 } else if len == 4 { 12 } else { 8 }; extra = 2; need = tested(op >> 8 & 15); }
        K::Bsr => { len = if op & 255 == 0 { 4 } else { 2 }; cyc = 18; }
        K::Two(h) => { cyc = e(s) + if h == CMP { long(4, 6) } else { long(4, if quiet { 8 } else { 6 }) }; give = if matches!(h, ADD | SUB) { ALL } else { NZVC }; }
        K::Adr(h) => { let s = if op & 0x100 != 0 { 4 } else { 2 }; cyc = e(s) + if h == CMP { 6 } else if s == 2 || quiet { 8 } else { 6 }; if h == CMP { give = NZVC; } }
        K::With(ADC | SBB) => { cyc = if ea < 8 { long(4, 8) } else { long(18, 30) }; (need, give) = (FX | FZ, ALL); }
        K::With(h) => { cyc = if direct { long(4, 8) } else { long(8, 12) + e(s) }; give = if h == XOR || h == OR || h == AND { NZVC } else { ALL }; }
        // The time of these depends on the numbers: their mean.
        K::Div => { cyc = e(2) + if op & 0x100 != 0 { 150 } else { 132 }; extra = 38; give = NZVC; }
        K::Mul => { cyc = e(2) + 54; give = NZVC; }
        K::Bcd => { cyc = if op & 8 == 0 { 6 } else { 18 }; (need, give) = (FX | FZ, ALL); }
        K::Cmpm => { cyc = long(12, 20); give = NZVC; }
        K::Exg => cyc = 6,
        K::Shift => {
            cyc = long(6, 8);
            if op & 0x20 == 0 { cyc += 2 * count(op); } else { extra = 126; }
            // By a register, the count may be zero: X stays.
            need = if op >> 3 & 3 == 2 || op & 0x20 != 0 { FX } else { 0 };
            give = if op >> 3 & 3 == 3 { NZVC } else { ALL };
        }
        K::ShiftMem => { cyc = 8 + e(2); need = if op >> 9 & 3 == 2 { FX } else { 0 }; give = if op >> 9 & 3 == 3 { NZVC } else { ALL }; }
        K::Usp | K::Nop => {}
    }
    Ins { at, op, k, len, cyc, most: cyc + extra, need, give }
}
fn count(op: u16) -> u32 { ((op as u32 >> 9) + 7 & 7) + 1 }
/// Flags that a condition looks at.
fn tested(c: u16) -> u8 { match c { 0 | 1 => 0, 2 | 3 => FC | FZ, 4 | 5 => FC, 6 | 7 => FZ, 8 | 9 => FV, 10 | 11 => FN, 12 | 13 => FN | FV, _ => FN | FV | FZ } }
/// Does the block stop here, whatever happens?
fn ends(i: &Ins) -> bool { matches!(i.k, K::Illegal | K::LineA | K::LineF | K::Trap | K::Stop | K::Rte | K::Rtr | K::Rts | K::Jsr | K::Jmp | K::Bsr | K::Reset) || i.k == K::Bcc && i.op & 0xF00 == 0 }

#[derive(Clone, Copy)]
enum Loc { Reg(usize), /** Address in ESI. */ Mem, Abs(u32), Num(u32) }
use Loc::*;
/// What the flags of the host still say.
#[derive(Clone, Copy, PartialEq)]
enum Fresh { No, Zero, All }
/// What the translator needs to know of the cartridge and the clock.
pub struct Around<'a> { pub code: &'a dyn Fn(u32) -> u16, /** What never changes there. */ pub rom: &'a dyn Fn(u32) -> Option<u8>, /** Clocks of the machine for one of the processor. */ pub turn: u32, pub banked: bool }
struct Tr<'a> { a: &'a mut Asm, j: &'a mut Jit, b: Bus, w: &'a Around<'a>, out: &'a mut Vec<u32>, key: u32, i: Ins, pc: u32, late: u32, live: u8, fresh: Fresh, wrote: bool, soft: bool }
/// Longest block, in instructions.
const LONG: usize = 40;

/// Writes the block at `key`, and returns the length read.
pub fn translate(b: Bus, j: &mut Jit, a: &mut Asm, key: u32, w: &Around, out: &mut Vec<u32>) -> u32 {
    let start = key & 0xFF_FFFF;
    let step = key & STEP != 0;
    // Another bank may follow; memory starts again after 64K.
    let edge = if w.banked && start < 0x40_0000 { (start | 0x7_FFFF) + 1 } else { (start | 0xFFFF) + 1 };
    let mut list = Vec::with_capacity(LONG);
    let mut at = start;
    loop {
        let i = decode(at, w.code);
        list.push(i);
        at += i.len;
        if step || ends(&i) || list.len() == LONG || at >= edge { break; }
    }
    let target = |i: &Ins| match i.k { K::Dbcc => Some(i.at + 2), K::Bcc | K::Bsr => Some(i.at + 2), _ => None }.map(|p| p.wrapping_add_signed(if i.len == 4 { (w.code)(p) as i16 as i32 } else { i.op as u8 as i8 as i32 }) & 0xFF_FFFF);
    let mut live = vec![ALL; list.len() + 1];
    for k in (0..list.len()).rev() {
        let i = &list[k];
        // Whatever leaves the block may need them all.
        if ends(i) || matches!(i.k, K::Bcc | K::Dbcc | K::Trapv | K::Chk | K::Div) { live[k + 1] = ALL; }
        live[k] = live[k + 1] & !i.give | i.need;
    }
    let exit = j.exit;
    // Up to the end of the memory: a word further would be read elsewhere.
    let soft = !step && start >= 0xE0_0000 && at & 0xFFFF > start & 0xFFFF && at & 0xFFFF <= 0xFFFC && j.restless(key);
    let mut x = Tr { soft, a, j, b, w, out, key, i: list[0], pc: 0, late: 0, live: 0, fresh: Fresh::No, wrote: false };
    if step { x.a.alu(CMP, 8, R12, At(RBX, NEXT)); x.a.jcc_to(NC, exit); }
    else { let all: u32 = list.iter().map(|i| i.most).sum(); x.a.lea(8, RAX, At(R12, (all * w.turn) as i32)); x.a.alu(CMP, 8, RAX, At(RBX, NEXT)); x.a.jcc_to(A, exit); }
    let mut open = true;
    for (k, &i) in list.iter().enumerate() {
        (x.i, x.pc, x.live, x.wrote) = (i, i.at + 2, live[k + 1], false);
        let wait = !step && target(&i) == Some(start) && waits(&list[..=k]);
        open = x.one(if wait { list[..k].iter().map(|i| i.cyc).sum::<u32>() + 10 } else { 0 });
        if x.wrote && open {
            // A register of the machine was changed, or code: time to look.
            x.settle();
            x.fresh = Fresh::No;
            x.a.alui(CMP, 8, At(RBX, NEXT), 0);
            let on = x.a.jcc(NZ);
            x.leave(i.at + i.len);
            x.a.land(on);
        }
    }
    if open { x.settle(); x.link(at); }
    at - start
}
/// Only looks at memory, through registers that stay the same.
fn waits(list: &[Ins]) -> bool {
    let last = &list[list.len() - 1];
    let still = |ea: u16| !matches!(ea >> 3, 3 | 4);
    last.k == K::Bcc && list[..list.len() - 1].iter().all(|i| {
        let ea = i.op & 63;
        match i.k {
            K::Tst | K::Nop | K::Imm(CMP) => still(ea),
            K::Bit => i.op >> 6 & 3 == 0 && still(ea),
            K::Two(CMP) | K::Adr(CMP) => still(ea),
            // Loaded again on each turn.
            K::Move => i.op >> 6 & 7 == 0 && still(ea) && ea >= 16 && !matches!(ea, 0x30..=0x37 | 0x3B),
            K::Two(AND) | K::Imm(AND) => i.at != list[0].at && (ea < 8 || i.k == K::Two(AND)) && still(ea),
            K::Bcc => i.op & 0xF00 != 0,
            _ => false,
        }
    })
}

impl Tr<'_> {
    fn word(&mut self) -> u16 { self.pc += 2; (self.w.code)(self.pc - 2) }
    fn t(&mut self, n: u32) { self.late += n * self.w.turn; }
    /// Keeps the host flags.
    fn settle(&mut self) { if self.late > 0 { self.a.lea(8, R12, At(R12, self.late as i32)); self.late = 0; } }
    /// Calls Rust from the block; the clock goes through memory. The first argument is the machine.
    fn ask(&mut self, f: usize) { self.settle(); self.a.st(8, At(RBX, CYC), R12); self.a.mov(8, RCX, RBP); self.a.call_far(f); self.a.ld(8, R12, At(RBX, CYC)); }
    fn tag(&self, to: u32) -> Option<u32> { if !self.w.banked || to >= 0x40_0000 { Some(to) } else if to >> 19 == (self.key & 0xFF_FFFF) >> 19 { Some(to | self.key & 0x3F00_0000) } else { None } }
    fn link(&mut self, to: u32) {
        let to = to & 0xFF_FFFF;
        let Some(k) = self.tag(to) else {
            self.a.ld(4, RAX, At(RBX, BANKS + (to as i32 >> 19) * 4)); self.a.alui(OR, 4, R(RAX), to);
            return self.jump();
        };
        self.found(to);
        if self.key & STEP != 0 { self.a.sti(4, At(RBX, KEY), k); let e = self.j.exit; self.a.jmp_to(e); } else { self.j.link(self.a, KEY, k); }
    }
    /// Code to translate before the game starts.
    fn found(&mut self, to: u32) { if let Some(k) = self.tag(to & 0xFF_FFFF) { if to < 0x40_0000 && to & 1 == 0 { self.out.push(k); } } }
    /// To the key in EAX.
    fn jump(&mut self) { if self.key & STEP != 0 { self.a.st(4, At(RBX, KEY), RAX); let e = self.j.exit; self.a.jmp_to(e); } else { let i = self.j.indirect; self.a.jmp_to(i); } }
    /// To the address in EAX.
    fn far(&mut self) {
        self.settle();
        self.a.alui(AND, 4, R(RAX), 0xFF_FFFF);
        if self.w.banked { self.a.mov(4, RCX, RAX); self.a.sh(SHR, 4, R(RCX), 19); self.a.alu(OR, 4, RAX, Ix(RBX, RCX, 2, BANKS)); }
        self.jump();
    }
    /// Leaves for good, to go on at an address.
    fn leave(&mut self, to: u32) {
        let e = self.j.exit;
        match self.tag(to) { Some(k) => self.a.sti(4, At(RBX, KEY), k), None => { self.a.ld(4, RAX, At(RBX, BANKS + (to as i32 >> 19) * 4)); self.a.alui(OR, 4, R(RAX), to); self.a.st(4, At(RBX, KEY), RAX); } }
        self.a.jmp_to(e);
    }
    fn next(&self) -> u32 { self.i.at + self.i.len }
    fn trap(&mut self, vector: u32, back: u32) { self.a.movi(RDX, vector); self.a.movi(R8, back); self.ask(trap as usize); let e = self.j.exit; self.a.jmp_to(e); }
    /// Only for the system: anyone else gets an exception.
    fn guard(&mut self) {
        self.a.testi(1, At(RBX, SR), 0x20);
        let on = self.a.jcc(NZ);
        let late = self.late;
        let at = self.i.at;
        self.trap(8, at);
        self.late = late;
        self.a.land(on);
    }

    // ---- Operands ----
    /// Only ESI, ECX and EDX change.
    fn ea(&mut self, ea: u16, s: u8) -> Loc {
        if self.soft && matches!(place(ea), 7 | 8 | 11) {
            // The game keeps changing this operand: it is read as the block runs, and a change costs nothing.
            let n = if place(ea) == 7 { 2 } else if place(ea) == 8 || s == 4 { 4 } else { 2 };
            let at = self.pc;
            self.pc += n;
            self.j.holes.push((at & 0xFFFF, n));
            if place(ea) == 11 { return Abs(at + (s == 1) as u32); }
            self.a.ld(n as u8, RSI, At(RBP, at as i32 & 0xFFFF));
            if n == 2 { self.a.sh(ROL, 2, R(RSI), 8); self.a.lds(2, RSI, R(RSI)); } else { self.a.swap(RSI); }
            return Mem;
        }
        let r = (ea & 7) as usize;
        let by = if s == 1 && r == 7 { 2 } else { s as u32 };
        let an = reg(8 + r);
        match place(ea) {
            0 => return Reg(r),
            1 => return Reg(8 + r),
            2 => self.a.ld(4, RSI, an),
            3 => { self.a.ld(4, RSI, an); self.a.alui(ADD, 4, an, by); }
            4 => { self.a.alui(SUB, 4, an, by); self.a.ld(4, RSI, an); }
            5 => { let d = self.word() as i16 as u32; self.a.ld(4, RSI, an); if d != 0 { self.a.lea(4, RSI, At(RSI, d as i32)); } }
            6 => { self.a.ld(4, RSI, an); self.index(None); }
            7 => return Abs(self.word() as i16 as u32),
            8 => { let h = self.word() as u32; return Abs(h << 16 | self.word() as u32); }
            9 => { let pc = self.pc; return Abs(pc.wrapping_add(self.word() as i16 as u32)); }
            10 => { let pc = self.pc; self.index(Some(pc)); }
            _ => return Num(self.number(s)),
        }
        Mem
    }
    fn number(&mut self, s: u8) -> u32 { let v = self.word() as u32; match s { 1 => v & 255, 2 => v, _ => v << 16 | self.word() as u32 } }
    /// Adds the register and the byte of the next word to ESI, or to a known address.
    fn index(&mut self, base: Option<u32>) {
        let w = self.word();
        let x = reg((w >> 12) as usize);
        if w & 0x800 != 0 { self.a.ld(4, RCX, x); } else { self.a.lds(2, RCX, x); }
        let d = w as u8 as i8 as i32;
        match base { None => self.a.lea(4, RSI, Ix(RSI, RCX, 0, d)), Some(pc) => self.a.lea(4, RSI, At(RCX, pc.wrapping_add_signed(d) as i32)) }
    }
    /// To EAX; the rest of the register is cleared.
    fn load(&mut self, l: Loc, s: u8) {
        match l {
            Reg(r) => self.a.ld(s, RAX, reg(r)),
            Num(v) => self.a.movi(RAX, v),
            Mem => { self.settle(); let f = self.b.rd[s as usize / 2]; self.a.call_to(f); let (at, n) = (self.a.here(), self.next()); self.j.read_at(at, n); }
            Abs(at) => {
                let (at, mut v) = (at & 0xFF_FFFF, 0);
                if (0..s as u32).all(|k| match (self.w.rom)(at + k) { Some(b) => { v = v << 8 | b as u32; true } None => false }) { return self.a.movi(RAX, v); }
                if at >= 0xE0_0000 && at & 0xFFFF <= 0xFFFC {
                    self.a.ld(s, RAX, At(RBP, at as i32 & 0xFFFF));
                    if s == 2 { self.a.sh(ROL, 2, R(RAX), 8); } else if s == 4 { self.a.swap(RAX); }
                    return;
                }
                self.a.movi(RSI, at);
                self.load(Mem, s);
            }
        }
    }
    /// From EDI, which is kept.
    fn store(&mut self, l: Loc, s: u8) {
        match l {
            Reg(r) => self.a.st(s, reg(r), RDI),
            Mem => { self.settle(); let f = self.b.wr[s as usize / 2]; self.a.call_to(f); self.wrote = true; }
            Abs(at) if at & 0xFF_FFFF >= 0xE0_0000 && at & 0xFFFF <= 0xFFFC => {
                let p = at as i32 & 0xFFFF;
                let from = if s == 1 { RDI } else { self.a.mov(4, RCX, RDI); if s == 2 { self.a.sh(ROL, 2, R(RCX), 8); } else { self.a.swap(RCX); } RCX };
                self.a.st(s, At(RBP, p), from);
                self.a.alui(CMP, s, At(RBP, p + MARKS as i32), 0);
                let on = self.a.jcc(Z);
                self.a.lea(8, RAX, At(RBP, p));
                // The clock is only added once, on both ways.
                let late = self.late;
                self.settle();
                let f = self.b.code;
                self.a.call_to(f);
                if late > 0 { self.a.lea(8, R12, At(R12, -(late as i32))); }
                self.late = late;
                self.a.land(on);
                self.wrote = true;
            }
            Abs(at) => { self.a.movi(RSI, at); self.store(Mem, s); }
            Num(_) => {}
        }
    }
    fn push(&mut self) { self.a.alui(SUB, 4, reg(SP), 4); self.a.ld(4, RSI, reg(SP)); self.store(Mem, 4); }

    // ---- Flags ----
    fn on(&self, f: u8) -> bool { self.live & f != 0 }
    /// All of them from an addition or a subtraction. Keeps the host flags.
    fn sums(&mut self, x: bool) {
        for (f, at, cc) in [(FC, C_, C), (FX, X_, C), (FV, V_, O), (FN, N_, S), (FZ, Z_, Z)] { if self.on(f) && (x || f != FX) { self.a.set(cc, At(RBX, at)); } }
        self.fresh = Fresh::All;
    }
    /// N and Z from the host, V and C are zero there too.
    fn plain(&mut self) {
        for (f, at, cc) in [(FN, N_, S), (FZ, Z_, Z)] { if self.on(f) { self.a.set(cc, At(RBX, at)); } }
        if self.on(FV | FC) { self.a.sti(2, At(RBX, V_), 0); }
        self.fresh = Fresh::All;
    }
    fn tst(&mut self, s: u8, r: u8) { self.a.test(s, r, r); self.plain(); }
    /// The condition of the host that holds when condition `c` does.
    fn when(&mut self, c: u16) -> u8 {
        let c = c as usize;
        if self.fresh == Fresh::All || self.fresh == Fresh::Zero && matches!(c, 6 | 7) { return [0, 0, 7, 6, 3, 2, 5, 4, 1, 0, 9, 8, 13, 12, 15, 14][c]; }
        // What follows compares again: the host says nothing more of the game's flags.
        self.fresh = Fresh::No;
        let one = |s: &mut Self, at: i32| s.a.alui(CMP, 1, At(RBX, at), 0);
        match c & !1 {
            2 => { self.a.ld(1, RAX, At(RBX, C_)); self.a.alu(OR, 1, RAX, At(RBX, Z_)); }
            4 => one(self, C_), 6 => one(self, Z_), 8 => one(self, V_), 10 => one(self, N_),
            12 => { self.a.ld(1, RAX, At(RBX, N_)); self.a.alu(CMP, 1, RAX, At(RBX, V_)); }
            _ => { self.a.ld(1, RAX, At(RBX, N_)); self.a.alu(XOR, 1, RAX, At(RBX, V_)); self.a.alu(OR, 1, RAX, At(RBX, Z_)); }
        }
        if c & 1 == 0 { Z } else { NZ }
    }
    /// X in the carry of the host.
    fn carry(&mut self) { self.a.ld(1, RCX, At(RBX, X_)); self.a.un(3, 1, R(RCX)); }
    /// After an operation with X: Z only ever goes from one to zero.
    fn chained(&mut self) {
        for (f, at, cc) in [(FC, C_, C), (FX, X_, C), (FV, V_, O), (FN, N_, S)] { if self.on(f) { self.a.set(cc, At(RBX, at)); } }
        self.a.set(Z, R(RCX));
        self.a.alu(AND, 1, RCX, At(RBX, Z_));
        self.a.st(1, At(RBX, Z_), RCX);
    }

    /// EAX with `with`, the result is in EAX. Flags as they must be.
    fn alu(&mut self, host: u8, s: u8, with: Rm) {
        self.a.alu(host, s, RAX, with);
        if matches!(host, ADD | SUB | CMP) { self.sums(host != CMP); } else { self.plain(); }
    }
    /// Writes EAX, after the flags.
    fn put(&mut self, l: Loc, s: u8) {
        if let Reg(r) = l { return self.a.st(s, reg(r), RAX); }
        self.a.mov(4, RDI, RAX);
        self.store(l, s);
        self.fresh = Fresh::No;
    }
    fn table(&mut self, base: u32) {
        let word = |at: u32| (self.w.code)(at);
        let first = word(base);
        let mut l = vec![];
        if matches!(first, 0x6000 | 0x4EFA | 0x4EF9) {
            let by = if first == 0x4EF9 { 6 } else { 4 };
            for k in 0..256 { if word(base + k * by) != first { break; } l.push(base + k * by); }
        } else {
            // Distances from the table, which ends where the nearest one leads.
            let mut end = base + 1024;
            let mut at = base;
            while at < end { let d = word(at) as i16; if d & 1 != 0 { break; } let to = base.wrapping_add_signed(d as i32); if d > 0 { end = end.min(to); } if d != 0 { l.push(to); } at += 2; }
        }
        for t in l { if (self.w.rom)(t).is_some() { self.found(t); } }
    }

    /// False when nothing follows. `wait`: length of a loop that only waits, or 0.
    fn one(&mut self, wait: u32) -> bool {
        let Ins { op, k, .. } = self.i;
        let old = std::mem::replace(&mut self.fresh, Fresh::No);
        self.t(self.i.cyc);
        let (ea, s) = (op & 63, size(op));
        let dn = (op >> 9 & 7) as usize;
        let r = (op & 7) as usize;
        match k {
            K::Illegal => { let at = self.i.at; self.trap(4, at); return false; }
            K::LineA => { let at = self.i.at; self.trap(10, at); return false; }
            K::LineF => { let at = self.i.at; self.trap(11, at); return false; }
            K::Trap => { let n = self.next(); self.trap(32 + (op & 15) as u32, n); return false; }
            K::Nop => self.fresh = old,
            K::Imm(h) => {
                let v = self.number(s);
                let l = self.ea(ea, s);
                self.load(l, s);
                self.a.alui(if h == CMP { CMP } else { h }, s, R(RAX), v);
                if matches!(h, ADD | SUB | CMP) { self.sums(h != CMP); } else { self.plain(); }
                if h != CMP { self.put(l, s); }
            }
            K::ToCcr(h) | K::ToSr(h) => {
                let sr = matches!(k, K::ToSr(_));
                if sr { self.guard(); }
                let v = self.number(2);
                self.ask(status as usize);
                self.a.alui(h, 4, R(RAX), if sr { v } else { v & 255 | if h == AND { 0xFF00 } else { 0 } });
                self.a.mov(4, RDX, RAX);
                self.ask(if sr { set_status as usize } else { set_ccr as usize });
                self.wrote = sr;
            }
            K::MoveCcr | K::MoveSr => {
                let sr = k == K::MoveSr;
                if sr { self.guard(); }
                let l = self.ea(ea, 2);
                self.load(l, 2);
                self.a.mov(4, RDX, RAX);
                self.ask(if sr { set_status as usize } else { set_ccr as usize });
                self.wrote |= sr;
            }
            K::FromSr => { let l = self.ea(ea, 2); self.ask(status as usize); self.put(l, 2); }
            K::Bit => {
                let number = op & 0x100 == 0;
                let n = if number { self.word() as u32 } else { 0 };
                let l = self.ea(ea, 1);
                let s = if let Reg(_) = l { 4 } else { 1 };
                let mask = s as u32 * 8 - 1;
                self.load(l, s);
                let what = op >> 6 & 3;
                if number {
                    let bit = 1u32 << (n & mask);
                    self.a.testi(4, R(RAX), bit);
                    if self.on(FZ) { self.a.set(Z, At(RBX, Z_)); }
                    match what { 0 => {} 1 => self.a.alui(XOR, 4, R(RAX), bit), 2 => self.a.alui(AND, 4, R(RAX), !bit), _ => self.a.alui(OR, 4, R(RAX), bit) }
                } else {
                    self.a.ld(4, RCX, reg(dn)); self.a.alui(AND, 4, R(RCX), mask);
                    self.a.movi(RDX, 1); self.a.shc(SHL, 4, R(RDX));
                    self.a.test(4, RAX, RDX);
                    if self.on(FZ) { self.a.set(Z, At(RBX, Z_)); }
                    match what { 0 => {} 1 => self.a.alu(XOR, 4, RAX, R(RDX)), 2 => { self.a.un(2, 4, R(RDX)); self.a.alu(AND, 4, RAX, R(RDX)); } _ => self.a.alu(OR, 4, RAX, R(RDX)) }
                }
                if what == 0 { self.fresh = Fresh::Zero; } else { self.put(l, s); }
            }
            K::Movep => {
                let d = self.word() as i16 as i32;
                self.a.ld(4, RSI, reg(8 + r)); if d != 0 { self.a.lea(4, RSI, At(RSI, d)); }
                let n = if op & 0x40 != 0 { 4 } else { 2 };
                for k in (0..n).rev() {
                    if op & 0x80 != 0 { self.a.ld(1, RDI, At(RBX, REGS + dn as i32 * 4 + k)); self.store(Mem, 1); }
                    else { self.load(Mem, 1); self.a.st(1, At(RBX, REGS + dn as i32 * 4 + k), RAX); }
                    self.a.alui(ADD, 4, R(RSI), 2);
                }
            }
            K::Move | K::Movea => {
                let s = [0, 1, 4, 2][(op >> 12) as usize];
                let from = self.ea(ea, s);
                if k == K::Movea {
                    self.load(from, s);
                    if s == 2 { self.a.lds(2, RAX, R(RAX)); }
                    self.a.st(4, reg(8 + dn), RAX);
                    return true;
                }
                self.load(from, s);
                if op >> 6 & 7 == 0 { self.a.st(s, reg(dn), RAX); self.tst(s, RAX); return true; }
                self.a.mov(4, RDI, RAX);
                self.tst(s, RDI);
                let to = self.ea((op >> 6 & 7) << 3 | op >> 9 & 7, s);
                self.store(to, s);
                self.fresh = Fresh::No;
            }
            K::Moveq => {
                let v = op as u8 as i8 as i32;
                self.a.sti(4, reg(dn), v as u32);
                for (f, at, on) in [(FN, N_, v < 0), (FZ, Z_, v == 0)] { if self.on(f) { self.a.sti(1, At(RBX, at), on as u32); } }
                if self.on(FV | FC) { self.a.sti(2, At(RBX, V_), 0); }
            }
            K::Clr => {
                let l = self.ea(ea, s);
                self.a.movi(RDI, 0);
                if self.on(FN) { self.a.sti(1, At(RBX, N_), 0); }
                if self.on(FZ) { self.a.sti(1, At(RBX, Z_), 1); }
                if self.on(FV | FC) { self.a.sti(2, At(RBX, V_), 0); }
                self.store(l, s);
            }
            K::Neg | K::Negx => {
                let l = self.ea(ea, s);
                self.load(l, s);
                self.a.mov(4, RDX, RAX); self.a.movi(RAX, 0);
                if k == K::Neg { self.a.alu(SUB, s, RAX, R(RDX)); self.sums(true); } else { self.carry(); self.a.alu(SBB, s, RAX, R(RDX)); self.chained(); }
                self.put(l, s);
            }
            K::Not => { let l = self.ea(ea, s); self.load(l, s); self.a.un(2, 4, R(RAX)); self.tst(s, RAX); self.put(l, s); }
            K::Nbcd => {
                let l = self.ea(ea, 1);
                self.load(l, 1);
                self.a.mov(4, RDX, RAX); self.a.movi(R8, 0); self.a.movi(R9, 1); self.a.mov(8, RCX, RBX); self.a.call_far(decimal as usize);
                self.put(l, 1);
            }
            K::Bcd => {
                let kind = (op >> 12 == 8) as u32;
                if op & 8 == 0 { self.a.ld(1, RDX, reg(r)); self.a.ld(1, R8, reg(dn)); }
                else { self.ea(0x20 | r as u16, 1); self.load(Mem, 1); self.a.mov(4, RDI, RAX); self.ea(0x20 | dn as u16, 1); self.load(Mem, 1); self.a.mov(4, RDX, RDI); self.a.mov(4, R8, RAX); }
                self.a.movi(R9, kind); self.a.mov(8, RCX, RBX); self.a.call_far(decimal as usize);
                self.put(if op & 8 == 0 { Reg(dn) } else { Mem }, 1);
            }
            K::Swap => { self.a.ld(4, RAX, reg(r)); self.a.sh(ROL, 4, R(RAX), 16); self.a.st(4, reg(r), RAX); self.tst(4, RAX); }
            K::Ext => { let l = op & 0x40 != 0; self.a.lds(if l { 2 } else { 1 }, RAX, reg(r)); let s = if l { 4 } else { 2 }; self.a.st(s, reg(r), RAX); self.tst(s, RAX); }
            K::Lea | K::Pea => {
                let l = self.ea(ea, 4);
                match l { Abs(at) => self.a.movi(RDI, at), _ => self.a.mov(4, RDI, RSI) }
                if k == K::Lea { self.a.st(4, reg(8 + dn), RDI); } else { self.push(); }
            }
            K::Movem => self.movem(ea),
            K::Tst => { let l = self.ea(ea, s); self.load(l, s); self.tst(s, RAX); }
            K::Tas => {
                let l = self.ea(ea, 1);
                self.load(l, 1);
                self.tst(1, RAX);
                // The bus of the console does not let it write to memory.
                if let Reg(_) = l { self.a.alui(OR, 4, R(RAX), 0x80); self.put(l, 1); }
            }
            K::Link => {
                let d = self.word() as i16 as u32;
                self.a.alui(SUB, 4, reg(SP), 4);
                self.a.ld(4, RDI, reg(8 + r)); self.a.ld(4, RSI, reg(SP)); self.store(Mem, 4);
                self.a.st(4, reg(8 + r), RSI);
                self.a.alui(ADD, 4, reg(SP), d);
            }
            K::Unlk => {
                self.a.ld(4, RSI, reg(8 + r)); self.load(Mem, 4);
                self.a.alui(ADD, 4, R(RSI), 4); self.a.st(4, reg(SP), RSI); self.a.st(4, reg(8 + r), RAX);
            }
            K::Usp => {
                self.guard();
                if op & 8 != 0 { self.a.ld(4, RAX, At(RBX, OTHER)); self.a.st(4, reg(8 + r), RAX); } else { self.a.ld(4, RAX, reg(8 + r)); self.a.st(4, At(RBX, OTHER), RAX); }
            }
            K::Reset => { self.guard(); self.ask(reset_line as usize); let n = self.next(); self.leave(n); return false; }
            K::Stop => {
                self.guard();
                let v = self.word() as u32;
                self.a.movi(RDX, v);
                self.ask(set_status as usize);
                self.a.sti(1, At(RBX, offset_of!(Cpu, stopped) as i32), 1);
                let n = self.next();
                self.leave(n);
                return false;
            }
            K::Rte => { self.guard(); self.ask(rte as usize); let e = self.j.exit; self.a.jmp_to(e); return false; }
            K::Rtr => { self.ask(rtr as usize); let e = self.j.exit; self.a.jmp_to(e); return false; }
            K::Rts => { self.a.ld(4, RSI, reg(SP)); self.a.alui(ADD, 4, reg(SP), 4); self.load(Mem, 4); self.far(); return false; }
            K::Trapv => { self.a.alui(CMP, 1, At(RBX, V_), 0); let on = self.a.jcc(Z); let late = self.late; self.t(30); let n = self.next(); self.trap(7, n); self.late = late; self.a.land(on); }
            K::Chk => {
                let l = self.ea(ea, 2);
                self.load(l, 2);
                self.a.lds(2, RAX, R(RAX)); self.a.lds(2, RDX, reg(dn));
                self.a.sti(1, At(RBX, Z_), 0); self.a.sti(2, At(RBX, V_), 0);
                self.settle();
                self.a.sti(1, At(RBX, N_), 1);
                self.a.test(4, RDX, RDX);
                let low = self.a.jcc(S);
                self.a.sti(1, At(RBX, N_), 0);
                self.a.alu(CMP, 4, RDX, R(RAX));
                let on = self.a.jcc(14);
                self.a.land(low);
                self.t(34);
                let n = self.next();
                self.trap(6, n);
                self.a.land(on);
            }
            K::Jsr | K::Jmp => {
                let l = self.ea(ea, 4);
                let n = self.next();
                let to = if let Abs(at) = l { Some(at) } else { self.a.mov(4, R14, RSI); None };
                if ea == 0x3B { let w = (self.w.code)(self.i.at + 2); self.table((self.i.at + 2).wrapping_add_signed(w as u8 as i8 as i32)); }
                if k == K::Jsr { self.a.movi(RDI, n); self.push(); self.found(n); }
                match to { Some(at) => { self.settle(); self.link(at); } None => { self.a.mov(4, RAX, R14); self.far(); } }
                return false;
            }
            K::Bcc | K::Bsr => {
                let to = self.target();
                let c = op >> 8 & 15;
                if k == K::Bsr { let n = self.next(); self.a.movi(RDI, n); self.push(); self.settle(); self.found(n); self.link(to); return false; }
                if c == 0 { self.idle(wait); self.settle(); self.link(to); return false; }
                self.fresh = old;
                self.late -= self.i.cyc * self.w.turn;
                self.settle();
                let cc = self.when(c);
                let skip = self.a.jcc(cc ^ 1);
                let kept = self.fresh;
                self.t(10);
                self.idle(wait);
                self.settle();
                self.link(to);
                self.a.land(skip);
                self.t(self.i.cyc);
                self.fresh = kept;
            }
            K::Dbcc => {
                let to = self.target();
                let c = op >> 8 & 15;
                if c == 0 { return true; }
                self.fresh = old;
                self.settle();
                let done = if c == 1 { None } else { let cc = self.when(c); Some(self.a.jcc(cc)) };
                self.a.alui(SUB, 2, reg(r), 1);
                let end = self.a.jcc(C);
                self.link(to);
                self.a.land(end);
                if let Some(d) = done { self.a.land(d); }
                self.t(3);
                self.fresh = Fresh::No;
            }
            K::Scc => {
                let c = op >> 8 & 15;
                let l = self.ea(ea, 1);
                match c { 0 => self.a.movi(RAX, 255), 1 => self.a.movi(RAX, 0), _ => { let cc = self.when(c); self.a.set(cc, R(RAX)); self.a.un(3, 1, R(RAX)); } }
                self.put(l, 1);
            }
            K::Quick(h) => {
                let n = if dn == 0 { 8 } else { dn as u32 };
                if ea >> 3 == 1 { self.a.alui(h, 4, reg(8 + r), n); return true; }
                let l = self.ea(ea, s);
                if let Reg(r) = l { self.a.alui(h, s, reg(r), n); self.sums(true); return true; }
                self.load(l, s);
                self.a.alui(h, s, R(RAX), n);
                self.sums(true);
                self.put(l, s);
            }
            K::Two(h) => {
                let l = self.ea(ea, s);
                let with = match l { Reg(r) => reg(r), Num(v) => { self.a.ld(s, RAX, reg(dn)); self.a.alui(h, s, R(RAX), v); if matches!(h, ADD | SUB | CMP) { self.sums(h != CMP); } else { self.plain(); } if h != CMP { self.a.st(s, reg(dn), RAX); } return true; } _ => { self.load(l, s); self.a.mov(4, RDX, RAX); R(RDX) } };
                self.a.ld(s, RAX, reg(dn));
                self.alu(h, s, with);
                if h != CMP { self.a.st(s, reg(dn), RAX); }
            }
            K::Adr(h) => {
                let s = if op & 0x100 != 0 { 4 } else { 2 };
                let l = self.ea(ea, s);
                if let Num(v) = l { let v = if s == 2 { v as i16 as u32 } else { v }; self.a.alui(h, 4, reg(8 + dn), v); if h == CMP { self.sums(false); } return true; }
                self.load(l, s);
                if s == 2 { self.a.lds(2, RAX, R(RAX)); }
                self.a.ld(4, RDX, reg(8 + dn));
                self.a.alu(h, 4, RDX, R(RAX));
                if h == CMP { self.sums(false); } else { self.a.st(4, reg(8 + dn), RDX); }
            }
            K::With(h @ (ADC | SBB)) => {
                if op & 8 == 0 { self.a.ld(s, RAX, reg(dn)); self.a.ld(s, RDX, reg(r)); }
                else { self.ea(0x20 | r as u16, s); self.load(Mem, s); self.a.mov(4, RDI, RAX); self.ea(0x20 | dn as u16, s); self.load(Mem, s); self.a.mov(4, RDX, RDI); }
                self.carry();
                self.a.alu(h, s, RAX, R(RDX));
                self.chained();
                self.put(if op & 8 == 0 { Reg(dn) } else { Mem }, s);
            }
            K::With(h) => { let l = self.ea(ea, s); self.load(l, s); self.alu(h, s, reg(dn)); self.put(l, s); }
            K::Cmpm => { self.ea(0x18 | r as u16, s); self.load(Mem, s); self.a.mov(4, RDI, RAX); self.ea(0x18 | dn as u16, s); self.load(Mem, s); self.alu(CMP, s, R(RDI)); }
            K::Exg => {
                let (a, b) = match op >> 3 & 31 { 8 => (dn, r), 9 => (8 + dn, 8 + r), _ => (dn, 8 + r) };
                self.a.ld(4, RAX, reg(a)); self.a.ld(4, RDX, reg(b)); self.a.st(4, reg(a), RDX); self.a.st(4, reg(b), RAX);
                self.fresh = old;
            }
            K::Mul => {
                let l = self.ea(ea, 2);
                self.load(l, 2);
                if op & 0x100 != 0 { self.a.lds(2, RAX, R(RAX)); self.a.lds(2, RDX, reg(dn)); } else { self.a.ld(2, RDX, reg(dn)); }
                self.a.imul(4, RAX, R(RDX));
                self.a.st(4, reg(dn), RAX);
                self.tst(4, RAX);
            }
            K::Div => {
                let l = self.ea(ea, 2);
                self.load(l, 2);
                self.a.mov(4, RDX, RAX);
                self.a.movi(R8, dn as u32 | if op & 0x100 != 0 { 8 } else { 0 });
                self.ask(divide as usize);
                self.a.test(4, RAX, RAX);
                let on = self.a.jcc(NZ);
                let n = self.next();
                self.trap(5, n);
                self.a.land(on);
            }
            K::Shift => {
                let left = op & 0x100 != 0;
                let how = op >> 3 & 3;
                let n = count(op);
                // The helper adds its own time for the count.
                if op & 0x20 != 0 || n == 8 && s == 1 {
                    if op & 0x20 == 0 { self.late -= 16 * self.w.turn; }
                    self.a.ld(4, R8, reg(r));
                    if op & 0x20 != 0 { self.a.ld(4, R9, reg(dn)); } else { self.a.movi(R9, n); }
                    self.a.movi(RDX, how as u32 | (left as u32) << 2 | (s as u32) << 4);
                    self.ask(shift as usize);
                    self.a.st(s, reg(r), RAX);
                } else { self.a.ld(s, RAX, reg(r)); self.turned(how, left, s, n as u8); self.a.st(s, reg(r), RAX); }
            }
            K::ShiftMem => { let l = self.ea(ea, 2); self.load(l, 2); self.turned(op >> 9 & 3, op & 0x100 != 0, 2, 1); self.put(l, 2); }
        }
        true
    }
    fn target(&mut self) -> u32 { let pc = self.i.at + 2; let d = if self.i.len == 4 { self.word() as i16 as i32 } else { self.i.op as u8 as i8 as i32 }; pc.wrapping_add_signed(d) & 0xFF_FFFF }
    /// A loop that only waits is left at once for the next event.
    fn idle(&mut self, wait: u32) { if wait > 0 { self.a.movi(RDX, wait * self.w.turn); self.ask(idle as usize); } }
    /// EAX by a known count.
    fn turned(&mut self, how: u16, left: bool, s: u8, n: u8) {
        if how == 0 && left && self.on(FV) {
            // Overflow: the bits that go through the top are not all the same.
            if s == 4 { self.a.mov(4, RDX, RAX); } else { self.a.lds(s, RDX, R(RAX)); }
            self.a.sh(SAR, 4, R(RDX), s * 8 - 1 - n);
            self.a.alui(ADD, 4, R(RDX), 1);
            self.a.alui(CMP, 4, R(RDX), 1);
            self.a.set(A, R(RDX));
        }
        if how == 2 { self.carry(); }
        self.a.sh(match (how, left) { (0, false) => SAR, (1, false) => SHR, (0 | 1, true) => SHL, (2, false) => RCR, (2, true) => RCL, (_, false) => ROR, _ => ROL }, s, R(RAX), n);
        if self.on(FC) { self.a.set(C, At(RBX, C_)); }
        if how != 3 && self.on(FX) { self.a.set(C, At(RBX, X_)); }
        if self.on(FN | FZ) { self.a.test(s, RAX, RAX); }
        for (f, at, cc) in [(FN, N_, S), (FZ, Z_, Z)] { if self.on(f) { self.a.set(cc, At(RBX, at)); } }
        if self.on(FV) { if how == 0 && left { self.a.st(1, At(RBX, V_), RDX); } else { self.a.sti(1, At(RBX, V_), 0); } }
        self.fresh = if self.on(FN | FZ) { Fresh::Zero } else { Fresh::No };
    }
    fn movem(&mut self, ea: u16) {
        let list = self.word();
        let s = if self.i.op & 0x40 != 0 { 4 } else { 2 };
        let r = 8 + (ea & 7) as usize;
        let read = self.i.op & 0x400 != 0;
        if ea >> 3 == 4 {
            // Backwards, A7 first; the register itself is written as it was.
            self.a.ld(4, RSI, reg(r));
            for k in 0..16 { if list >> k & 1 != 0 { self.a.ld(4, RDI, reg(15 - k)); self.a.alui(SUB, 4, R(RSI), s as u32); self.store(Mem, s); } }
            self.a.st(4, reg(r), RSI);
            return;
        }
        match self.ea(if ea >> 3 == 3 { 0x10 | ea & 7 } else { ea }, s) { Abs(at) => self.a.movi(RSI, at), _ => {} }
        for k in 0..16 {
            if list >> k & 1 == 0 { continue; }
            if read { self.load(Mem, s); if s == 2 { self.a.lds(2, RAX, R(RAX)); } self.a.st(4, reg(k), RAX); } else { self.a.ld(4, RDI, reg(k)); self.store(Mem, s); }
            self.a.alui(ADD, 4, R(RSI), s as u32);
        }
        if ea >> 3 == 3 { self.a.st(4, reg(r), RSI); }
    }
}
