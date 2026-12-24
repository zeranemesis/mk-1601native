//! The HeartBeat Catalyst: a box between an exercise bicycle, a pad and the console, on the serial line of the first port. Four games.
//! It takes one command at a time and answers with a set count of bytes, the first pad among them.
use crate::md::{Md, KEPT};

const PAGE: usize = 0x40;
/// Its memory, kept like that of a cartridge.
pub const SIZE: usize = 0x80 * PAGE;
/// What the cyclist does. shortcut: always the same good pace, a real bicycle or heart belt if someone ever plugs one.
const PULSE: u8 = 120; const SPEED: u8 = 60;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Heart { ask: [u8; 72], got: u8, len: u8, sent: u8, clock: [u8; 5], answer: [u8; 72], due: u64 }

pub fn wants(rom: &[u8]) -> bool { rom.len() == 0x10_0000 && rom.windows(19).any(|w| w == b"(C) HEARTBEAT CORP.") }
/// Bytes that follow each command.
fn follow(command: u8) -> usize { match command { 3 => 2, 5 | 10 => 1, 6 => 1 + PAGE, 8 => 5, 12 => 19, 13 => 9, _ => 0 } }

impl Md {
    /// Clocks of a byte with its start and stop, at the speed the game chose.
    fn byte_time(&self) -> u64 { 53_693_175 * 10 / [4800, 2400, 1200, 300][self.io.serial[2] as usize >> 6] }
    pub fn heart_told(&mut self, v: u8) {
        let due = self.cpu.cyc + self.byte_time();
        let pad = !self.held_by(0, true, 0) & 0x3F | (!self.held_by(0, false, 0) & 0x30) << 2;
        let h = &mut self.talk.heart;
        h.ask[h.got as usize] = v;
        h.got += 1;
        if h.got as usize <= follow(h.ask[0]) { return; }
        h.got = 0;
        let page = KEPT + h.ask[1] as usize % 0x80 * PAGE;
        let a = &mut h.answer;
        a.fill(0);
        a[0] = 1;
        h.len = match h.ask[0] {
            1 | 2 => { a[..3].copy_from_slice(&[PULSE, SPEED, pad]); if h.ask[0] == 1 { 6 } else { 3 } }
            3 => { a[0] = self.mem[KEPT + u16::from_be_bytes([h.ask[1], h.ask[2]]) as usize % SIZE]; 1 }
            5 => { a[..PAGE].copy_from_slice(&self.mem[page..page + PAGE]); PAGE as u8 }
            6 => { self.mem[page..page + PAGE].copy_from_slice(&h.ask[2..2 + PAGE]); 1 }
            7 => { a[..5].copy_from_slice(&h.clock); 5 }
            8 => { h.clock.copy_from_slice(&h.ask[1..6]); 1 }
            // Never used: the game then prepares it.
            9 => { a[0] = self.mem[KEPT..KEPT + SIZE].iter().all(|&b| b == 0xFF) as u8; 1 }
            10 => 1,
            11 => { a[..2].copy_from_slice(&[PAGE as u8, 0x80]); 2 }
            12 => 18,
            13 => { self.mem[KEPT..KEPT + SIZE].fill(0xFF); 1 }
            _ => 0,
        };
        h.sent = 0;
        h.due = due;
    }
    /// Once per line: the next byte of the answer, if it had the time to come.
    pub fn heart_line(&mut self) {
        let step = self.byte_time();
        let h = &mut self.talk.heart;
        if h.sent >= h.len || self.vdp.line_at < h.due { return; }
        self.io.serial[1] = h.answer[h.sent as usize];
        h.sent += 1;
        h.due += step;
        self.io.serial[2] |= 2;
        if self.io.serial[2] & 8 != 0 { self.vdp.r[31] = 1; }
    }
}

#[test]
fn the_box_answers() {
    let mut rom = vec![0u8; 0x10_0000];
    rom[..8].copy_from_slice(&[0, 0xFF, 0, 0, 0, 0, 2, 0]);
    rom[0x200..0x202].copy_from_slice(&[0x60, 0xFE]);
    rom[0x300..0x313].copy_from_slice(b"(C) HEARTBEAT CORP.");
    let mut c = crate::md::Console::new(rom).unwrap();
    c.write8(0xA1_0013, 0x78);
    let mut ask = |list: &[u8]| {
        for &b in list { c.write8(0xA1_000F, b); }
        let mut got = vec![];
        for _ in 0..70 * 65 { c.vdp.line_at += crate::md::LINE; c.heart_line(); if c.read8(0xA1_0013) & 2 != 0 { got.push(c.read8(0xA1_0011)); } }
        got
    };
    assert_eq!(ask(&[9]), [1]);
    assert_eq!(ask(&[11]), [0x40, 0x80]);
    let page: Vec<u8> = (0..64).collect();
    assert_eq!(ask(&[&[6, 3][..], &page].concat()), [1]);
    assert_eq!(ask(&[5, 3]), page);
    assert_eq!(ask(&[9]), [0]);
    assert_eq!(ask(&[2]), [PULSE, SPEED, 0]);
}
