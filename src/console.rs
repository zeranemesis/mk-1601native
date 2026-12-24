//! The console put into bytes and back: saved states, going back in time, and playing a few pictures ahead.
pub use crate::md::Console;
use crate::lang::tr;
use std::collections::VecDeque;

/// Change it whenever what a state holds changes.
const FORMAT: u32 = 1;
const PIECE: usize = 64;

/// Choices of the player that change the picture, the sound or the pads: colours, every sprite shown, more on both sides, number in
/// `ui::CHIP`, loudness of the voices, pads with six buttons, clocks for one of the 68000.
#[derive(Clone, Copy, PartialEq)]
pub struct Look { pub tint: bool, pub all: bool, pub wide: bool, pub chip: u8, pub loud: [i32; 3], pub six: bool, pub turn: u32 }

pub fn sum(d: &[u8]) -> u32 { d.iter().fold(0x811C_9DC5, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193)) }

impl Console {
    /// Runs to the next picture; without drawing it when `skip`.
    pub fn play(&mut self, keys: [u16; 4], skip: bool) { self.keys = keys; self.screen.skip = skip; self.hold_codes(); self.frame(); }
    pub fn look(&mut self, l: &Look) {
        if self.screen.tint != l.tint { self.screen.tint = l.tint; self.screen.stale(); }
        (self.screen.all, self.screen.wide, self.soft, self.plain, self.loud, self.six) = (l.all, l.wide, l.chip != 2, l.chip == 1, l.loud, l.six);
        self.speed(l.turn);
    }

    /// The console between two pictures.
    pub fn put(&mut self, out: &mut Vec<u8>) {
        out.clear();
        out.extend_from_slice(&self.mem);
        out.extend_from_slice(self.parts());
    }
    /// Back to what `put` gave. Code translated from memory that differs is forgotten, the rest stays.
    pub fn take(&mut self, from: &[u8]) {
        let (mem, parts) = from.split_at(self.mem.len());
        for (k, new) in mem.chunks_exact(PIECE).enumerate() {
            let at = k * PIECE..(k + 1) * PIECE;
            if self.mem[at.clone()] == *new { continue; }
            if self.marks[at.clone()] == [0; PIECE] { self.mem[at].copy_from_slice(new); continue; }
            for (at, &v) in at.zip(new) { if self.mem[at] != v { self.mem[at] = v; self.rewritten(at); } }
        }
        self.parts().copy_from_slice(parts);
        self.restored();
    }
    /// As kept in a file: format, game, contents, then the bytes without their repetitions.
    pub fn save(&mut self) -> Vec<u8> {
        let mut all = vec![];
        self.put(&mut all);
        let mut out: Vec<u8> = [FORMAT, self.game, sum(&all)].iter().flat_map(|v| v.to_le_bytes()).collect();
        pack(&all, &mut out);
        out
    }
    /// Goes back to a saved state; nothing changes if it is refused.
    pub fn load(&mut self, state: &[u8]) -> Result<(), &'static str> {
        let word = |k: usize| state.get(k * 4..k * 4 + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(tr("ETAT ILLISIBLE"));
        if word(0)? != FORMAT { return Err(tr("ETAT D'UNE AUTRE VERSION")); }
        if word(1)? != self.game { return Err(tr("ETAT D'UN AUTRE JEU")); }
        let size = self.mem.len() + self.parts().len();
        let mut all = unpack(&state[12..], size).ok_or(tr("ETAT ILLISIBLE"))?;
        // Before version 0.2 nothing was said of what is plugged in the ports.
        let old = size - (std::mem::size_of::<crate::ports::Talk>() + 7 & !7);
        if all.len() != size && all.len() != old || word(2)? != sum(&all) { return Err(tr("ETAT ILLISIBLE")); }
        all.resize(size, 0);
        self.take(&all);
        Ok(())
    }
}

/// Lengths of what comes as it is, then of a byte repeated.
fn pack(d: &[u8], out: &mut Vec<u8>) {
    let mut at = 0;
    while at < d.len() {
        let from = at;
        while at < d.len() && at - from < 0xFFFF && !(at + 8 <= d.len() && d[at..at + 8] == [d[at]; 8]) { at += 1; }
        let v = d.get(at).copied().unwrap_or(0);
        let run = d[at..].iter().take(0xFFFF).take_while(|&&b| b == v).count();
        let run = if run < 8 { 0 } else { run };
        out.extend(((at - from) as u16).to_le_bytes());
        out.extend(&d[from..at]);
        out.extend((run as u16).to_le_bytes());
        out.push(v);
        at += run;
    }
}
fn unpack(mut d: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(most);
    while !d.is_empty() {
        let n = u16::from_le_bytes([*d.first()?, *d.get(1)?]) as usize;
        out.extend(d.get(2..2 + n)?);
        let t = d.get(2 + n..5 + n)?;
        out.resize(out.len() + u16::from_le_bytes([t[0], t[1]]) as usize, t[2]);
        if out.len() > most { return None; }
        d = &d[5 + n..];
    }
    Some(out)
}

/// The last minutes of play: the latest state, and what changed from each one to the next.
#[derive(Default)]
pub struct Rewind { now: Vec<u8>, new: Vec<u8>, past: VecDeque<Vec<u8>>, size: usize }
impl Rewind {
    /// Pictures between two states.
    pub const EVERY: u32 = 6;
    /// Bytes kept.
    const ROOM: usize = 96 << 20;

    pub fn push(&mut self, m: &mut Console) {
        m.put(&mut self.new);
        if !self.now.is_empty() {
            let mut d = vec![];
            for (i, (a, b)) in self.now.chunks(32).zip(self.new.chunks(32)).enumerate() {
                if a != b { d.extend((i as u32).to_le_bytes()); d.extend(a.iter().zip(b).map(|(a, b)| a ^ b)); }
            }
            self.size += d.len();
            self.past.push_back(d);
            while self.size > Self::ROOM { self.size -= self.past.pop_front().map_or(0, |d| d.len()); }
        }
        std::mem::swap(&mut self.now, &mut self.new);
    }
    /// One state back; stays on the oldest one.
    pub fn back(&mut self, m: &mut Console) {
        if self.now.is_empty() { return; }
        m.take(&self.now);
        let Some(d) = self.past.pop_back() else { return };
        self.size -= d.len();
        // Only the last piece may be shorter.
        for p in d.chunks(36) {
            let at = u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as usize * 32;
            for (o, x) in self.now[at..].iter_mut().zip(&p[4..]) { *o ^= x; }
        }
    }
}

/// A cartridge that counts in the first word of memory, forever.
#[cfg(test)]
pub fn counts(serial: &[u8]) -> Vec<u8> {
    let mut rom = vec![0; 0x400];
    rom[0..8].copy_from_slice(&[0, 0xFF, 0xFE, 0, 0, 0, 2, 0]);
    rom[0x100..0x104].copy_from_slice(b"SEGA");
    rom[0x180..0x180 + serial.len()].copy_from_slice(serial);
    rom[0x200..0x208].copy_from_slice(&[0x52, 0x78, 0x80, 0, 0x60, 0xFA, 0, 0]); // addq.w #1,$8000; bra back
    rom
}
#[test]
fn states_come_back() {
    let at = 0x8000;
    let mut c = Console::new(counts(b"GM 00000001-00")).unwrap();
    let count = |c: &Console| c.seen(at + 1) as u16 * 256 + c.seen(at) as u16;
    for _ in 0..3 { c.play([0; 4], false); }
    let state = c.save();
    let run = |c: &mut Console| (0..5).map(|_| { c.play([0; 4], false); count(c) }).collect::<Vec<_>>();
    let after = run(&mut c);
    // Clocks of a picture over those of both instructions: 262 lines, 26 clocks.
    let turns = 262 * 3420 / 7 / 26;
    assert!((turns - 60..turns + 5).contains(&(after[1].wrapping_sub(after[0]) as i32)), "{after:?} {turns}");
    assert_eq!(c.load(&state), Ok(()));
    assert_eq!(run(&mut c), after);
    let mut r = Rewind::default();
    let mut seen = vec![];
    for _ in 0..4 { c.play([0; 4], false); seen.push(count(&c)); r.push(&mut c); }
    for k in [3, 2, 1, 0, 0] { r.back(&mut c); assert_eq!(count(&c), seen[k]); }
    let mut bad = state.clone();
    let middle = bad.len() / 2;
    bad[middle] ^= 1;
    assert!(c.load(&bad).is_err() && c.load(&state[..40]).is_err() && c.load(&[]).is_err());
    assert_eq!(Console::new(counts(b"GM 00000002-00")).unwrap().load(&state), Err("ETAT D'UN AUTRE JEU"));
}
/// Both processors on sums done by hand, with code that keeps changing its own operands; blocks and single steps must agree.
#[test]
fn processors_count_right() {
    let z80: &[u8] = &[
        0x0E, 100, 0x21, 0, 0, // ld c,100; ld hl,0
        0x79, 0x32, 0x0C, 0, 0x16, 0, 0x1E, 0, 0x19, 0x0D, 0x20, 0xF4, // ld a,c; ld (operand),a; ld d,0; ld e,operand; add hl,de; dec c; jr nz
        0x22, 0, 0x10, 0x3E, 0x15, 0xC6, 0x27, 0x27, 0x32, 2, 0x10, // ld (1000),hl; ld a,15; add a,27; daa; ld (1002),a
        0xDD, 0x21, 0, 0x10, 0xDD, 0x7E, 0, 0xED, 0x44, 0x32, 3, 0x10, 0x18, 0xFE, // ld ix,1000; ld a,(ix+0); neg; ld (1003),a; jr back
    ];
    let mut code: Vec<u16> = vec![
        0x21FC, 0x303C, 0, 0x9000, 0x21FC, 0xD240, 0x4E75, 0x9004, // at 9000: move.w #operand,d0; add.w d0,d1; rts
        0x7200, 0x7400, 0x5242, 0x31C2, 0x9002, 0x4EB8, 0x9000, 0x0C42, 100, 0x66F0, 0x31C1, 0x8000, // operands from 1 to 100
        0x44FC, 0, 0x7645, 0x7838, 0xC704, 0x11C3, 0x8002, // abcd 45+38
        0x70F9, 0x81FC, 2, 0x21C0, 0x8004, 0x303C, 0xFFFF, 0xC0FC, 0xFFFF, 0x21C0, 0x8008, // divs -7/2; mulu
        0x44FC, 0x10, 0x7080, 0xE310, 0x40C1, 0x11C0, 0x800C, 0x11C1, 0x800D, // roxl.b, and its flags
        0x7604, 0xE24B, 0x6502, 0x66FA, 0x11C3, 0x800E, // moveq #4,d3; lsr.w #1,d3; bcs out; bne back: two branches on one shift
        0x33FC, 0x100, 0xA1, 0x1100, 0x33FC, 0x100, 0xA1, 0x1200, 0x43F9, 0xA0, 0, 0x7000 | z80.len() as u16 - 1, 0x41FA, 0, 0x12D8, 0x51C8, 0xFFFC, // the program of the Z80
        0x33FC, 0, 0xA1, 0x1200, 0x33FC, 0, 0xA1, 0x1100, 0x33FC, 0x100, 0xA1, 0x1200, 0x60FE,
    ];
    let hole = code.iter().position(|&w| w == 0x41FA).unwrap() + 1;
    code[hole] = ((code.len() - hole) * 2) as u16;
    let mut rom = counts(b"GM 00000003-00");
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_be_bytes()).chain(z80.iter().copied()).collect();
    rom[0x200..0x200 + bytes.len()].copy_from_slice(&bytes);
    let [blocks, steps] = [false, true].map(|step| {
        let mut c = Console::new(rom.clone()).unwrap();
        c.step = step;
        for _ in 0..4 { c.play([0; 4], false); }
        assert_eq!(c.mem[0x8000..0x8010], [0x13, 0xBA, 0x83, 0, 0xFF, 0xFF, 0xFF, 0xFD, 0xFF, 0xFE, 0, 1, 1, 0x11, 0, 0], "68000, step {step}");
        assert_eq!(c.mem[0x1_1000..0x1_1004], [0xBA, 0x13, 0x42, 0x46], "Z80, step {step}");
        c.mem[..0x1_2000].to_vec()
    });
    assert!(blocks == steps);
}
/// What unlicensed cartridges need, on empty ones: the ROM that turns, and the one with its lines forced.
#[test]
fn cartridges_turn() {
    use crate::cart::Kind;
    let mut rom = vec![0; 0x20_0000];
    for (k, b) in rom.chunks_exact_mut(0x8000).enumerate() { b.fill(k as u8); }
    rom[..0x210].copy_from_slice(&counts(b"GM 00000004-00")[..0x210]);
    let mut c = Console::new(rom.clone()).unwrap();
    c.cart.kind = Kind::Turned;
    c.turn_rom(4);
    assert_eq!([0x300, 0x1_8000, 0x1C_0000].map(|a| c.read8(a)), [8, 11, 0]);
    rom.resize(0x30_0000, 0);
    let mut c = Console::new(rom).unwrap();
    c.cart.kind = Kind::Folded;
    for (at, v) in [(0x60_0001, 0xD2), (0x60_0003, 2), (0x70_0001, 5)] { c.write8(at, v); }
    assert_eq!([0x300, 0x8300, 0x1_0300, 0x10_0300, 0x60_0005].map(|a| c.read8(a)), [5, 5, 7, 0x20, 0x2D]);
    let state = c.save();
    c.write8(0x70_0001, 0);
    assert_eq!(c.read8(0x1_8300), 3);
    c.load(&state).unwrap();
    assert_eq!(c.read8(0x1_0300), 7);
    // Made for 512K: the last 8K everywhere, then the ROM from the pages chosen.
    let mut rom: Vec<u8> = (0..0x8_0000u32).map(|a| (a >> 13) as u8).collect();
    rom[0x7_E100..0x7_E104].copy_from_slice(b"SEGA");
    rom[0x7_E000..0x7_E006].copy_from_slice(&[0, 0xFF, 0xFF, 0, 0, 0]);
    let mut c = Console::new(rom).unwrap();
    assert_eq!([0x300, 0x2300, 0x3_E300].map(|a| c.read8(a)), [63; 3]);
    c.write8(0x40_4000, 2);
    assert_eq!([0x300, 0x1_2300].map(|a| c.read8(a)), [32, 41]);
    // Tenchi o Kurau III: what is written comes back at other places, and a page hides another until told otherwise.
    let paged = |kind| { let mut c = Console::new((0..0x20_0000u32).map(|a| (a >> 16) as u8).collect()).unwrap(); c.cart.kind = kind; c.remap(); c };
    let mut c = paged(Kind::Cells);
    for (at, v) in [(0x4C_AC92, 0x20), (0x4D_8076, 0x63), (0x6F_8A80, 0xD7)] { c.write8(at, v); }
    assert_eq!([0x4C_A480, 0x4C_3454, 0x4_C800].map(|a| c.read8(a)), [0x20, 0x63, 7]);
    c.write8(0x61_0230, 0);
    assert_eq!(c.read8(0x4_C800), 4);
    // Tekken Special: bits 0 and 3 make nine, the answer is eight.
    let mut c = paged(Kind::Less);
    for at in [0x40_0000, 0x40_0004, 0x40_0004, 0x40_000A] { c.write8(at, 1); }
    assert_eq!(c.read8(0x40_0002), 8);
    // Wisdom Tree Collection: the place written is the page.
    let mut c = paged(Kind::Written);
    c.write8(0xA1_3010, 0);
    assert_eq!([0x300, 0x1_0300].map(|a| c.read8(a)), [0x10, 0x11]);
    // The mixer: a key, a byte, and what comes out; then a page.
    let mut rom = vec![0; 0x10_0000];
    for (k, b) in rom.chunks_exact_mut(0x1_0000).enumerate() { b.fill(k as u8); }
    let mut c = Console::new(rom).unwrap();
    c.cart.kind = Kind::Mixer;
    c.cart_reset();
    for (at, v) in [(0x60_0001, 0), (0x60_0003, 0x79), (0x64_0001, 0x42), (0x64_0003, 0xF0)] { c.write8(at, v); }
    assert_eq!([0x67_0001, 0x66_0001, 0x66_0003, 0x66_0009].map(|a| c.read8(a)), [0x40, 0xFC, 0xFD, 0xC0]);
    for (at, v) in [(0x60_0001, 7), (0x60_0003, 0x10), (0x67_0001, 0xE8)] { c.write8(at, v); }
    assert_eq!([0x60_4DC0, 0x61_4DC0].map(|a| c.read8(a)), [10, 12]);
}
