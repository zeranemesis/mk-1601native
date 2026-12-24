//! The Z80 to x86-64. Its flags are those the host leaves in AH, but for the overflow and two bits nobody documented.
//! Rare instructions are functions of Rust, called from the native code.
use crate::{asm::*, cart::Kind, jit::{Jit, MARKS}, md::{Md, ZRAM}};
use std::mem::offset_of;

/// Key: address, and this for a single instruction.
pub const STEP: u32 = 1 << 31;
/// Clocks of the machine for one of the processor.
pub const TURN: u32 = 15;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Cpu {
    pub cyc: u64, pub next: u64, pub key: u32,
    /// C B E D L H F A.
    pub r: [u8; 8],
    /// IX, IY, SP.
    pub w: [u16; 3], pub im: u8, pub i: u8,
    pub other: [u8; 8],
    /// `ei`: interrupts are accepted after the next instruction.
    pub iff: u8, pub kept: u8, pub ei: u8, pub halt: u8,
}
const CYC: i32 = offset_of!(Cpu, cyc) as i32; const NEXT: i32 = offset_of!(Cpu, next) as i32; const KEY: i32 = offset_of!(Cpu, key) as i32;
const REGS: i32 = offset_of!(Cpu, r) as i32; const WIDE: i32 = offset_of!(Cpu, w) as i32; const OTHER: i32 = offset_of!(Cpu, other) as i32;
pub const KEY_AT: i32 = KEY; pub const CYC_AT: i32 = CYC;
const F: Rm = At(RBX, REGS + 6); const A_: Rm = At(RBX, REGS + 7); const SP_: Rm = At(RBX, WIDE + 4);
const CF: u8 = 1; const NF: u8 = 2; const PF: u8 = 4; const HF: u8 = 16; const ZF: u8 = 64; const SF: u8 = 128;

/// One entry for each 256 bytes: a host address less that of the page, or 0 when Rust must answer.
#[repr(C)]
pub struct Map { pub rd: [usize; 256], pub wr: [usize; 256] }

extern "win64" fn read_slow(m: &mut Md, at: u32) -> u32 { m.zread(at & 0xFFFF) as u32 }
extern "win64" fn write_slow(m: &mut Md, at: u32, v: u32) { m.zwrite(at & 0xFFFF, v as u8); }
extern "win64" fn changed(m: &mut Md, host: usize) { let at = host - m.mem.as_ptr() as usize; m.rewritten(at); }

/// No port answers on the Mega Drive, but that of a game of the Master System.
extern "win64" fn port_in(m: &mut Md, port: u32) -> u32 { if m.cart.kind == Kind::Master { m.master_in(port as u8) as u32 } else { 0xFF } }
extern "win64" fn port_out(m: &mut Md, port: u32, v: u32) { if m.cart.kind == Kind::Master { m.master_out(port as u8, v as u8); } }
extern "win64" fn port_flags(m: &mut Md, port: u32) -> u32 { let v = port_in(m, port); m.z.r[6] = m.z.r[6] & CF | signs(v as u8) | even(v as u8); v }
fn signs(v: u8) -> u8 { v & (SF | 0x28) | if v == 0 { ZF } else { 0 } }
fn even(v: u8) -> u8 { if v.count_ones() & 1 == 0 { PF } else { 0 } }
impl Cpu {
    fn pair(&self, k: usize) -> u16 { self.r[k * 2] as u16 | (self.r[k * 2 + 1] as u16) << 8 }
    fn set(&mut self, k: usize, v: u16) { [self.r[k * 2], self.r[k * 2 + 1]] = v.to_le_bytes(); }
}
/// Rotations, shifts and tests of bits: the whole page after CB.
extern "win64" fn bits(c: &mut Cpu, op: u32, v: u32) -> u32 {
    let (v, k, f) = (v as u8, op >> 3 & 7, c.r[6]);
    match op >> 6 {
        0 => {
            let (r, out) = match k {
                0 => (v.rotate_left(1), v >> 7), 1 => (v.rotate_right(1), v & 1), 2 => (v << 1 | f & 1, v >> 7), 3 => (v >> 1 | f << 7, v & 1),
                4 => (v << 1, v >> 7), 5 => ((v as i8 >> 1) as u8, v & 1), 6 => (v << 1 | 1, v >> 7), _ => (v >> 1, v & 1),
            };
            c.r[6] = signs(r) | even(r) | out;
            r as u32
        }
        1 => { let b = v & 1 << k; c.r[6] = f & CF | HF | v & 0x28 | b & SF | if b == 0 { ZF | PF } else { 0 }; v as u32 }
        2 => (v & !(1 << k)) as u32,
        _ => (v | 1 << k) as u32,
    }
}
/// RLCA RRCA RLA RRA DAA CPL SCF CCF.
extern "win64" fn accumulator(c: &mut Cpu, k: u32) {
    let (a, f) = (c.r[7], c.r[6]);
    let keep = f & (SF | ZF | PF);
    let (r, f) = match k {
        0 => (a.rotate_left(1), keep | a >> 7), 1 => (a.rotate_right(1), keep | a & 1), 2 => (a << 1 | f & 1, keep | a >> 7), 3 => (a >> 1 | f << 7, keep | a & 1),
        4 => {
            let mut fix = 0;
            if f & HF != 0 || a & 15 > 9 { fix |= 6; }
            let carry = f & CF != 0 || a > 0x99;
            if carry { fix |= 0x60; }
            let r = if f & NF != 0 { a.wrapping_sub(fix) } else { a.wrapping_add(fix) };
            (r, signs(r) | even(r) | f & NF | (a ^ r) & HF | carry as u8)
        }
        5 => (!a, f | HF | NF), 6 => (a, keep | CF), _ => (a, keep | if f & CF != 0 { HF } else { CF }),
    };
    (c.r[7], c.r[6]) = (r, f);
}
/// `to`: HL, IX, IY.
extern "win64" fn add16(c: &mut Cpu, to: u32, v: u32) {
    let a = if to == 0 { c.pair(2) } else { c.w[to as usize - 1] };
    let r = a as u32 + v;
    c.r[6] = c.r[6] & (SF | ZF | PF) | ((a as u32 ^ v ^ r) >> 8) as u8 & HF | (r >> 16) as u8;
    if to == 0 { c.set(2, r as u16); } else { c.w[to as usize - 1] = r as u16; }
}
/// HL with a carry: `less` takes away.
extern "win64" fn adc16(c: &mut Cpu, less: u32, v: u32) {
    let (a, v, x) = (c.pair(2), v as u16, (c.r[6] & CF) as u32);
    let r = if less != 0 { (a as u32).wrapping_sub(v as u32).wrapping_sub(x) } else { a as u32 + v as u32 + x };
    let over = if less != 0 { (a ^ v) & (a ^ r as u16) } else { !(a ^ v) & (a ^ r as u16) };
    c.r[6] = (r >> 8) as u8 & SF | if r as u16 == 0 { ZF } else { 0 } | ((a as u32 ^ v as u32 ^ r) >> 8) as u8 & HF | (over >> 13) as u8 & PF | if less != 0 { NF } else { 0 } | (r >> 16) as u8 & CF;
    c.set(2, r as u16);
}
/// One step of LDI, CPI, INI, OUTI and theirs; one if it must be done again.
extern "win64" fn block(m: &mut Md, op: u32) -> u32 {
    let by = if op & 8 == 0 { 1u16 } else { 0xFFFF };
    let c = &mut m.z;
    let (bc, de, hl) = (c.pair(0), c.pair(1), c.pair(2));
    c.set(2, hl.wrapping_add(by));
    let again = match op & 3 {
        0 => {
            let v = m.zread(hl as u32);
            m.zwrite(de as u32, v);
            let c = &mut m.z;
            c.set(1, de.wrapping_add(by));
            c.set(0, bc.wrapping_sub(1));
            c.r[6] = c.r[6] & (SF | ZF | CF) | if bc != 1 { PF } else { 0 };
            bc != 1
        }
        1 => {
            let v = m.zread(hl as u32);
            let c = &mut m.z;
            let a = c.r[7];
            let r = a.wrapping_sub(v);
            c.set(0, bc.wrapping_sub(1));
            c.r[6] = c.r[6] & CF | r & SF | if r == 0 { ZF } else { 0 } | (a ^ v ^ r) & HF | NF | if bc != 1 { PF } else { 0 };
            bc != 1 && r != 0
        }
        k => {
            if k == 2 { let v = port_in(m, bc as u32 & 0xFF); m.zwrite(hl as u32, v as u8); } else { let v = m.zread(hl as u32); port_out(m, bc as u32 & 0xFF, v as u32); }
            let b = (bc >> 8) as u8;
            let b = b.wrapping_sub(1);
            m.z.r[1] = b;
            m.z.r[6] = signs(b) | NF;
            b != 0
        }
    };
    (again && op & 16 != 0) as u32
}
/// Digits turn between A and (HL).
extern "win64" fn digits(m: &mut Md, left: u32) {
    let hl = m.z.pair(2) as u32;
    let (v, a) = (m.zread(hl), m.z.r[7]);
    let (v, a) = if left != 0 { (v << 4 | a & 15, a & 0xF0 | v >> 4) } else { (v >> 4 | a << 4, a & 0xF0 | v & 15) };
    m.zwrite(hl, v);
    m.z.r[7] = a;
    m.z.r[6] = m.z.r[6] & CF | signs(a) | even(a);
}
/// A from I, or from the counter of refreshes, which nobody can predict.
extern "win64" fn special(c: &mut Cpu, r: u32) {
    let v = if r != 0 { (c.cyc / 60) as u8 & 127 } else { c.i };
    c.r[7] = v;
    c.r[6] = c.r[6] & CF | signs(v) | if c.kept != 0 { PF } else { 0 };
}

/// Shared routines: address in ESI, which is kept; result in EAX, value written in EDI.
#[derive(Clone, Copy)]
pub struct Bus { rd8: usize, rd16: usize, wr8: usize, wr16: usize }
impl Bus {
    pub fn new(j: &mut Jit) -> Bus {
        const WR: i32 = 256 * 8;
        let far = |a: &mut Asm, f: usize| { a.st(8, At(RBX, CYC), R12); a.mov(8, RCX, RBP); a.alui(SUB, 8, R(RSP), 40); a.call_far(f); a.alui(ADD, 8, R(RSP), 40); a.ld(8, R12, At(RBX, CYC)); a.ret(); };
        let page = |a: &mut Asm, table: i32| { a.mov(4, RCX, RSI); a.sh(SHR, 4, R(RCX), 8); a.ld(8, RAX, Ix(R13, RCX, 3, table)); a.test(8, RAX, RAX); a.jcc(Z) };
        let rd8 = j.shared(|a| { let slow = page(a, 0); a.ld(1, RAX, Ix(RAX, RSI, 0, 0)); a.ret(); a.land(slow); a.mov(4, RDX, RSI); far(a, read_slow as usize); });
        let code = j.shared(|a| { a.mov(8, RDX, RAX); far(a, changed as usize); });
        let wr8 = j.shared(|a| {
            let slow = page(a, WR);
            a.lea(8, RAX, Ix(RAX, RSI, 0, 0));
            a.st(1, At(RAX, 0), RDI); a.alui(CMP, 1, At(RAX, MARKS as i32), 0); a.jcc_to(NZ, code); a.ret();
            a.land(slow); a.mov(4, RDX, RSI); a.mov(4, R8, RDI); far(a, write_slow as usize);
        });
        let rd16 = j.shared(|a| {
            a.alui(SUB, 8, R(RSP), 24);
            a.call_to(rd8); a.st(4, At(RSP, 0), RAX);
            a.alui(ADD, 4, R(RSI), 1); a.ld(2, RSI, R(RSI));
            a.call_to(rd8); a.sh(SHL, 4, R(RAX), 8); a.alu(OR, 4, RAX, At(RSP, 0));
            a.alui(ADD, 8, R(RSP), 24); a.ret();
        });
        let wr16 = j.shared(|a| {
            a.alui(SUB, 8, R(RSP), 8);
            a.call_to(wr8); a.sh(SHR, 4, R(RDI), 8);
            a.alui(ADD, 4, R(RSI), 1); a.ld(2, RSI, R(RSI));
            a.call_to(wr8);
            a.alui(ADD, 8, R(RSP), 8); a.ret();
        });
        Bus { rd8, rd16, wr8, wr16 }
    }
}

/// `page`: 0, 0xCB or 0xED. `ix`: 0, or 1 for IX and 2 for IY, with `d` beside them.
#[derive(Clone, Copy)]
struct Ins { at: u16, page: u8, ix: u8, op: u8, d: i8, n: u16, len: u16, cyc: u32, most: u32 }
#[rustfmt::skip]
const TIME: [u8; 256] = [
    4,10,7,6,4,4,7,4,4,11,7,6,4,4,7,4, 8,10,7,6,4,4,7,4,12,11,7,6,4,4,7,4, 7,10,16,6,4,4,7,4,7,11,16,6,4,4,7,4, 7,10,13,6,11,11,10,4,7,11,13,6,4,4,7,4,
    4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4, 4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4, 4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4, 7,7,7,7,7,7,4,7,4,4,4,4,4,4,7,4,
    4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4, 4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4, 4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4, 4,4,4,4,4,4,7,4,4,4,4,4,4,4,7,4,
    5,10,10,10,10,11,7,11,5,10,10,4,10,17,7,11, 5,10,10,11,10,11,7,11,5,4,10,11,10,4,7,11, 5,10,10,19,10,11,7,11,5,4,10,4,10,4,7,11, 5,10,10,4,10,11,7,11,5,6,10,4,10,4,7,11,
];
/// Uses (HL), so (IX+d).
fn memory(op: u8) -> bool { matches!(op, 0x34..=0x36) || (0x40..0xC0).contains(&op) && op != 0x76 && (op & 7 == 6 || op & 0xF8 == 0x70) }
fn decode(at: u16, code: &dyn Fn(u16) -> u8) -> Ins {
    let mut p = at;
    let mut take = || { p = p.wrapping_add(1); code(p.wrapping_sub(1)) };
    let mut i = Ins { at, page: 0, ix: 0, op: take(), d: 0, n: 0, len: 1, cyc: 0, most: 0 };
    let mut extra = 0;
    if matches!(i.op, 0xDD | 0xFD) {
        // Before another prefix it does nothing.
        if matches!(code(at.wrapping_add(1)), 0xDD | 0xED | 0xFD) { return Ins { op: 0, cyc: 4, most: 4, ..i }; }
        i.ix = if i.op == 0xDD { 1 } else { 2 };
        i.op = take();
        i.cyc = 4;
    }
    match i.op {
        0xCB => {
            i.page = 0xCB;
            if i.ix != 0 { i.d = take() as i8; }
            i.op = take();
            i.cyc = match (i.ix != 0, i.op & 7 == 6, i.op >> 6 == 1) { (true, _, true) => 20, (true, ..) => 23, (_, true, true) => 12, (_, true, _) => 15, _ => 8 };
        }
        0xED => {
            i.page = 0xED;
            i.op = take();
            i.cyc = match i.op { 0x40..=0x7F => match i.op & 7 { 0 | 1 => 12, 2 => 15, 3 => 20, 5 => 14, 7 => if i.op & 0x20 != 0 { 18 } else { 9 }, _ => 8 }, 0xA0..=0xBF if i.op & 7 < 4 => 16, _ => 8 };
            if i.op & 0xC7 == 0x43 { i.n = take() as u16; i.n |= (take() as u16) << 8; }
            if i.op >= 0xB0 { extra = 5; }
        }
        op => {
            i.cyc += TIME[op as usize] as u32;
            if i.ix != 0 && memory(op) { i.d = take() as i8; i.cyc += if op == 0x36 { 5 } else { 8 }; }
            match op {
                0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 | 0xC6 | 0xCE | 0xD3 | 0xD6 | 0xDB | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => i.n = take() as u16,
                0x01 | 0x11 | 0x21 | 0x31 | 0x22 | 0x2A | 0x32 | 0x3A | 0xC3 | 0xCD => { i.n = take() as u16; i.n |= (take() as u16) << 8; }
                0xC0..=0xFF if matches!(op & 7, 2 | 4) => { i.n = take() as u16; i.n |= (take() as u16) << 8; }
                _ => {}
            }
            extra = match op { 0x10 | 0x20 | 0x28 | 0x30 | 0x38 => 5, 0xC0..=0xFF if op & 7 == 0 => 6, 0xC0..=0xFF if op & 7 == 4 => 7, _ => 0 };
        }
    }
    i.len = p.wrapping_sub(at);
    i.most = i.cyc + extra;
    i
}
fn ends(i: &Ins) -> bool { match i.page { 0 => matches!(i.op, 0x18 | 0xC3 | 0xC9 | 0xCD | 0xE9 | 0x76 | 0xFB) || i.op & 0xC7 == 0xC7, 0xED => i.op & 0xC7 == 0x45 || i.op & 0xF4 == 0xB0, _ => false } }

struct Tr<'a> { a: &'a mut Asm, j: &'a mut Jit, b: Bus, key: u32, i: Ins, late: u32, wrote: bool, soft: bool }
const LONG: usize = 32;

/// Writes the block at `key`, and returns the length read.
pub fn translate(b: Bus, j: &mut Jit, a: &mut Asm, key: u32, code: &dyn Fn(u16) -> u8) -> u32 {
    let start = key as u16;
    let step = key & STEP != 0;
    let edge = (start | 0x1FFF) as u32 + 1;
    let mut list = Vec::with_capacity(LONG);
    let mut at = start as u32;
    loop {
        let i = decode(at as u16, code);
        list.push(i);
        at += i.len as u32;
        if step || ends(&i) || list.len() == LONG || at >= edge { break; }
    }
    let exit = j.exit;
    let soft = !step && start < 0x4000 && at <= edge && j.restless(key);
    let mut x = Tr { soft, a, j, b, key, i: list[0], late: 0, wrote: false };
    if step { x.a.alu(CMP, 8, R12, At(RBX, NEXT)); x.a.jcc_to(NC, exit); }
    else { let all: u32 = list.iter().map(|i| i.most).sum(); x.a.lea(8, RAX, At(R12, (all * TURN) as i32)); x.a.alu(CMP, 8, RAX, At(RBX, NEXT)); x.a.jcc_to(A, exit); }
    let mut open = true;
    for &i in &list {
        (x.i, x.wrote) = (i, false);
        open = x.one();
        if x.wrote && open {
            x.settle();
            x.a.alui(CMP, 8, At(RBX, NEXT), 0);
            let on = x.a.jcc(NZ);
            x.leave();
            x.a.land(on);
        }
    }
    if open { x.settle(); x.link(at as u16); }
    at - start as u32
}

impl Tr<'_> {
    fn t(&mut self, n: u32) { self.late += n * TURN; }
    fn settle(&mut self) { if self.late > 0 { self.a.lea(8, R12, At(R12, self.late as i32)); self.late = 0; } }
    fn next(&self) -> u16 { self.i.at.wrapping_add(self.i.len) }
    fn leave(&mut self) { let n = self.next() as u32; self.a.sti(4, At(RBX, KEY), n); let e = self.j.exit; self.a.jmp_to(e); }
    fn link(&mut self, to: u16) { if self.key & STEP != 0 { self.a.sti(4, At(RBX, KEY), to as u32); let e = self.j.exit; self.a.jmp_to(e); } else { self.j.link(self.a, KEY, to as u32); } }
    /// To the address in EAX.
    fn far(&mut self) { self.settle(); if self.key & STEP != 0 { self.a.st(4, At(RBX, KEY), RAX); let e = self.j.exit; self.a.jmp_to(e); } else { let i = self.j.indirect; self.a.jmp_to(i); } }
    /// The first argument is the machine.
    fn ask(&mut self, f: usize) { self.settle(); self.a.st(8, At(RBX, CYC), R12); self.a.mov(8, RCX, RBP); self.a.call_far(f); self.a.ld(8, R12, At(RBX, CYC)); }
    /// The first argument is the processor.
    fn own(&mut self, f: usize) { self.a.mov(8, RCX, RBX); self.a.call_far(f); }

    fn read(&mut self) { self.settle(); let f = self.b.rd8; self.a.call_to(f); }
    fn write(&mut self) { self.settle(); let f = self.b.wr8; self.a.call_to(f); self.wrote = true; }
    fn read2(&mut self) { self.settle(); let f = self.b.rd16; self.a.call_to(f); }
    fn write2(&mut self) { self.settle(); let f = self.b.wr16; self.a.call_to(f); self.wrote = true; }
    fn push(&mut self) { self.a.alui(SUB, 2, SP_, 2); self.a.ld(2, RSI, SP_); self.write2(); }
    fn pop(&mut self) { self.a.ld(2, RSI, SP_); self.a.alui(ADD, 2, SP_, 2); self.read2(); }
    /// An operand that the game keeps changing, `back` bytes before the next instruction: read as the block runs.
    fn live(&mut self, back: u16, n: u32) -> Rm {
        let at = ZRAM as u32 + (self.next().wrapping_sub(back) as u32 & 0x1FFF);
        self.j.holes.push((at, n));
        At(RBP, at as i32)
    }
    /// The number after the instruction, of one or two bytes, in a host register.
    fn number(&mut self, to: u8, s: u8) { if self.soft { let m = self.live(s as u16, s as u32); self.a.ld(s, to, m); } else { self.a.movi(to, self.i.n as u32); } }
    /// HL, IX or IY.
    fn hl(&self) -> Rm { At(RBX, if self.i.ix == 0 { REGS + 4 } else { WIDE + (self.i.ix as i32 - 1) * 2 }) }
    /// BC DE HL SP.
    fn r16(&self, k: u8) -> Rm { match k & 3 { 2 => self.hl(), 3 => SP_, k => At(RBX, REGS + k as i32 * 2) } }
    /// B C D E H L - A. `plain`: H and L are never halves of IX.
    fn r8(&self, k: u8, plain: bool) -> Rm {
        if self.i.ix != 0 && !plain && matches!(k, 4 | 5) { return At(RBX, WIDE + (self.i.ix as i32 - 1) * 2 + (5 - k as i32)); }
        At(RBX, REGS + [1, 0, 3, 2, 5, 4, 6, 7][k as usize])
    }
    /// The address of (HL) or (IX+d) in ESI.
    fn address(&mut self) {
        let h = self.hl();
        if self.soft && self.i.ix != 0 {
            let d = self.live(if self.i.page != 0 || self.i.op == 0x36 { 2 } else { 1 }, 1);
            self.a.ld(2, RSI, h); self.a.lds(1, RCX, d); self.a.alu(ADD, 4, RSI, R(RCX)); self.a.ld(2, RSI, R(RSI));
            return;
        }
        self.a.ld(2, RSI, h); if self.i.ix != 0 && self.i.d != 0 { self.a.alui(ADD, 4, R(RSI), self.i.d as i32 as u32); self.a.ld(2, RSI, R(RSI)); } }
    /// To EAX.
    fn get(&mut self, k: u8) { if k == 6 { self.address(); self.read(); } else { let r = self.r8(k, false); self.a.ld(1, RAX, r); } }

    /// Flags of the host after an operation on bytes; AL is kept. `keep`: bits of F that stay.
    fn sums(&mut self, less: bool, keep: u8) {
        self.a.lahf();
        self.a.set(O, R(RCX)); self.a.ld(1, RCX, R(RCX));
        if keep != 0 { self.a.ld(1, RDX, F); self.a.alui(AND, 4, R(RDX), keep as u32); self.a.lea(4, RCX, Ix(RDX, RCX, 2, 0)); } else { self.a.sh(SHL, 4, R(RCX), 2); }
        self.a.st_ah(RBX, REGS + 6);
        self.a.ld(1, RDX, F); self.a.alui(AND, 4, R(RDX), (0xD1 & !keep) as u32);
        self.a.lea(4, RDX, Ix(RDX, RCX, 0, if less { NF as i32 } else { 0 }));
        self.a.st(1, F, RDX);
    }
    /// A with EDX.
    fn alu(&mut self, k: u8) {
        self.a.ld(1, RAX, A_);
        if matches!(k, 1 | 3) { self.a.ld(1, RCX, F); self.a.sh(SHR, 1, R(RCX), 1); }
        self.a.alu([ADD, ADC, SUB, SBB, AND, XOR, OR, CMP][k as usize], 1, RAX, R(RDX));
        if k != 7 { self.a.st(1, A_, RAX); }
        if (4..7).contains(&k) {
            self.a.lahf(); self.a.st_ah(RBX, REGS + 6);
            self.a.ld(1, RDX, F); self.a.alui(AND, 4, R(RDX), 0xC4); if k == 4 { self.a.alui(OR, 4, R(RDX), 0x10); }
            self.a.st(1, F, RDX);
        } else { self.sums(k > 1, 0); }
    }
    /// The jump taken when the condition is false: NZ Z NC C PO PE P M.
    fn unless(&mut self, c: u8) -> usize { self.settle(); self.a.testi(1, F, [ZF, CF, PF, SF][c as usize >> 1] as u32); self.a.jcc(if c & 1 == 0 { NZ } else { Z }) }
    fn near(&self) -> u16 { self.next().wrapping_add(self.i.n as u8 as i8 as u16) }

    /// False when nothing follows.
    fn one(&mut self) -> bool {
        let Ins { op, n, page, .. } = self.i;
        self.t(self.i.cyc);
        if page == 0xCB { return self.bits(); }
        if page == 0xED { return self.extended(); }
        let (x, y) = (op >> 3 & 7, op & 7);
        match op {
            0x00 => {}
            0x01 | 0x11 | 0x21 | 0x31 => { let r = self.r16(op >> 4); if self.soft { self.number(RAX, 2); self.a.st(2, r, RAX); } else { self.a.sti(2, r, n as u32); } }
            0x02 | 0x12 => { let r = self.r16(op >> 4); self.a.ld(2, RSI, r); self.a.ld(1, RDI, A_); self.write(); }
            0x0A | 0x1A => { let r = self.r16(op >> 4); self.a.ld(2, RSI, r); self.read(); self.a.st(1, A_, RAX); }
            0x03 | 0x13 | 0x23 | 0x33 | 0x0B | 0x1B | 0x2B | 0x3B => { let r = self.r16(op >> 4); self.a.alui(if op & 8 == 0 { ADD } else { SUB }, 2, r, 1); }
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C | 0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
                self.get(x);
                self.a.alui(if y == 4 { ADD } else { SUB }, 1, R(RAX), 1);
                self.sums(y == 5, CF);
                if x == 6 { self.a.ld(1, RDI, R(RAX)); self.write(); } else { let r = self.r8(x, false); self.a.st(1, r, RAX); }
            }
            0x36 => { self.address(); self.number(RDI, 1); self.write(); }
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x3E => { let r = self.r8(x, false); if self.soft { self.number(RAX, 1); self.a.st(1, r, RAX); } else { self.a.sti(1, r, n as u32); } }
            0x07 | 0x0F | 0x17 | 0x1F | 0x27 | 0x2F | 0x37 | 0x3F => { self.a.movi(RDX, x as u32); self.own(accumulator as usize); }
            0x08 => { self.a.ld(2, RAX, F); self.a.ld(2, RDX, At(RBX, OTHER + 6)); self.a.st(2, F, RDX); self.a.st(2, At(RBX, OTHER + 6), RAX); }
            0x09 | 0x19 | 0x29 | 0x39 => { let r = self.r16(op >> 4); self.a.ld(2, R8, r); self.a.movi(RDX, self.i.ix as u32); self.own(add16 as usize); }
            0x10 => {
                self.settle();
                self.a.alui(SUB, 1, At(RBX, REGS + 1), 1);
                let end = self.a.jcc(Z);
                self.t(5); self.settle(); let to = self.near(); self.link(to);
                self.a.land(end);
            }
            0x18 => { self.settle(); let to = self.near(); self.link(to); return false; }
            0x20 | 0x28 | 0x30 | 0x38 => { let end = self.unless(x & 3); self.t(5); self.settle(); let to = self.near(); self.link(to); self.a.land(end); }
            0x22 => { let h = self.hl(); self.a.ld(2, RDI, h); self.number(RSI, 2); self.write2(); }
            0x2A => { self.number(RSI, 2); self.read2(); let h = self.hl(); self.a.st(2, h, RAX); }
            0x32 => { self.a.ld(1, RDI, A_); self.number(RSI, 2); self.write(); }
            0x3A => { self.number(RSI, 2); self.read(); self.a.st(1, A_, RAX); }
            0x76 => { self.settle(); self.a.sti(1, At(RBX, offset_of!(Cpu, halt) as i32), 1); self.leave(); return false; }
            0x40..=0x7F => {
                if x == 6 { let r = self.r8(y, true); self.a.ld(1, RDI, r); self.address(); self.write(); }
                else if y == 6 { self.get(6); let r = self.r8(x, true); self.a.st(1, r, RAX); }
                else if x != y { self.get(y); let r = self.r8(x, false); self.a.st(1, r, RAX); }
            }
            0x80..=0xBF => { self.get(y); self.a.mov(4, RDX, RAX); self.alu(x); }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => { self.number(RDX, 1); self.alu(x); }
            0xC0 | 0xC8 | 0xD0 | 0xD8 | 0xE0 | 0xE8 | 0xF0 | 0xF8 => { let end = self.unless(x); self.t(6); self.pop(); self.far(); self.a.land(end); }
            0xC2 | 0xCA | 0xD2 | 0xDA | 0xE2 | 0xEA | 0xF2 | 0xFA => { let end = self.unless(x); self.link(n); self.a.land(end); }
            0xC4 | 0xCC | 0xD4 | 0xDC | 0xE4 | 0xEC | 0xF4 | 0xFC => { let end = self.unless(x); self.t(7); self.call(n); self.a.land(end); }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => { self.call(op as u16 & 0x38); return false; }
            0xC1 | 0xD1 | 0xE1 => { self.pop(); let r = self.r16(x >> 1); self.a.st(2, r, RAX); }
            0xF1 => { self.pop(); self.a.st(2, F, RAX); }
            0xC5 | 0xD5 | 0xE5 => { let r = self.r16(x >> 1); self.a.ld(2, RDI, r); self.push(); }
            0xF5 => { self.a.ld(2, RDI, F); self.push(); }
            0xC3 if self.soft => { self.number(RAX, 2); self.far(); return false; }
            0xC3 => { self.settle(); self.link(n); return false; }
            0xC9 => { self.pop(); self.far(); return false; }
            0xCD => { self.call(n); return false; }
            0xD3 => { self.a.movi(RDX, n as u32); self.a.ld(1, R8, A_); self.ask(port_out as usize); self.wrote = true; }
            0xDB => { self.a.movi(RDX, n as u32); self.ask(port_in as usize); self.a.st(1, A_, RAX); }
            0xD9 => for k in 0..3 { self.a.ld(2, RAX, At(RBX, REGS + k * 2)); self.a.ld(2, RDX, At(RBX, OTHER + k * 2)); self.a.st(2, At(RBX, REGS + k * 2), RDX); self.a.st(2, At(RBX, OTHER + k * 2), RAX); },
            0xE3 => { self.a.ld(2, RSI, SP_); self.read2(); let h = self.hl(); self.a.ld(2, RDI, h); self.a.st(2, h, RAX); self.a.ld(2, RSI, SP_); self.write2(); }
            0xE9 => { let h = self.hl(); self.a.ld(2, RAX, h); self.far(); return false; }
            0xEB => { self.a.ld(2, RAX, At(RBX, REGS + 2)); self.a.ld(2, RDX, At(RBX, REGS + 4)); self.a.st(2, At(RBX, REGS + 2), RDX); self.a.st(2, At(RBX, REGS + 4), RAX); }
            0xF9 => { let h = self.hl(); self.a.ld(2, RAX, h); self.a.st(2, SP_, RAX); }
            0xF3 => self.a.sti(2, At(RBX, offset_of!(Cpu, iff) as i32), 0),
            0xFB => { self.settle(); self.a.sti(2, At(RBX, offset_of!(Cpu, iff) as i32), 0x101); self.a.sti(1, At(RBX, offset_of!(Cpu, ei) as i32), 1); self.leave(); return false; }
            _ => {}
        }
        true
    }
    fn call(&mut self, to: u16) { let n = self.next(); self.a.movi(RDI, n as u32); self.push(); self.settle(); self.link(to); }
    fn bits(&mut self) -> bool {
        let Ins { op, ix, .. } = self.i;
        let k = op & 7;
        let mem = k == 6 || ix != 0;
        if mem { self.address(); self.read(); } else { let r = self.r8(k, true); self.a.ld(1, RAX, r); }
        self.a.mov(4, R8, RAX); self.a.movi(RDX, op as u32);
        self.own(bits as usize);
        if op >> 6 == 1 { return true; }
        if k != 6 { let r = self.r8(k, true); self.a.st(1, r, RAX); }
        if mem { self.a.mov(4, RDI, RAX); self.write(); }
        true
    }
    fn extended(&mut self) -> bool {
        let op = self.i.op;
        match op {
            0x40..=0x7F => match op & 7 {
                0 => { self.a.ld(1, RDX, At(RBX, REGS)); self.ask(port_flags as usize); if op != 0x70 { let r = self.r8(op >> 3 & 7, true); self.a.st(1, r, RAX); } }
                1 => { self.a.ld(1, RDX, At(RBX, REGS)); if op == 0x71 { self.a.movi(R8, 0); } else { let r = self.r8(op >> 3 & 7, true); self.a.ld(1, R8, r); } self.ask(port_out as usize); self.wrote = true; }
                2 => { let r = self.r16(op >> 4); self.a.ld(2, R8, r); self.a.movi(RDX, (op & 8 == 0) as u32); self.own(adc16 as usize); }
                3 => { let r = self.r16(op >> 4); self.number(RSI, 2); if op & 8 == 0 { self.a.ld(2, RDI, r); self.write2(); } else { self.read2(); self.a.st(2, r, RAX); } }
                4 => { self.a.ld(1, RDX, A_); self.a.movi(RAX, 0); self.a.alu(SUB, 1, RAX, R(RDX)); self.a.st(1, A_, RAX); self.sums(true, 0); }
                5 => { self.pop(); self.a.ld(1, RCX, At(RBX, offset_of!(Cpu, kept) as i32)); self.a.st(1, At(RBX, offset_of!(Cpu, iff) as i32), RCX); self.a.sti(8, At(RBX, NEXT), 0); self.far(); return false; }
                6 => self.a.sti(1, At(RBX, offset_of!(Cpu, im) as i32), [0, 0, 1, 2][(op >> 3 & 3) as usize]),
                7 => match op {
                    0x47 => { self.a.ld(1, RAX, A_); self.a.st(1, At(RBX, offset_of!(Cpu, i) as i32), RAX); }
                    0x57 | 0x5F => { self.settle(); self.a.st(8, At(RBX, CYC), R12); self.a.movi(RDX, (op == 0x5F) as u32); self.own(special as usize); }
                    0x67 | 0x6F => { self.a.movi(RDX, (op == 0x6F) as u32); self.ask(digits as usize); self.wrote = true; }
                    _ => {}
                },
                _ => {}
            },
            0xA0..=0xBF if op & 7 < 4 => {
                self.a.movi(RDX, op as u32);
                self.ask(block as usize);
                self.wrote = true;
                if op < 0xB0 { return true; }
                self.a.test(4, RAX, RAX);
                let end = self.a.jcc(Z);
                self.t(5); self.settle(); let at = self.i.at; self.link(at);
                self.a.land(end);
            }
            _ => {}
        }
        true
    }
}
