//! The Mega Drive around its processors: memory map, pads, and the clock that drives everything.
//! The clock is that of the machine: 53693175 a second in America, 53203424 in Europe.
use crate::{asm::Asm, cart::{self, Cart, Kind}, ports::{self, Plug, Pointer, Talk}, jit::{Jit, MARKS}, m68k, sound::{self, Level, Psg, Ym}, vdp::{Screen, Vdp, SEEN}, z80};
use std::alloc::{alloc_zeroed, dealloc, handle_alloc_error, Layout};

// Places in `mem`; the memory of the 68000 comes first.
pub const ZRAM: usize = 0x1_0000;
pub const KEPT: usize = 0x2_0000;
pub const VRAM: usize = 0x3_0000;
pub const SVP: usize = 0x4_0000;
pub const LINE: u64 = 3420;

/// Buttons, from the lowest bit up.
pub const A: u16 = 1; pub const B: u16 = 2; pub const C: u16 = 4; pub const X: u16 = 8; pub const Y: u16 = 16; pub const Z: u16 = 32; pub const START: u16 = 64; pub const MODE: u16 = 128;
pub const RIGHT: u16 = 256; pub const LEFT: u16 = 512; pub const UP: u16 = 1024; pub const DOWN: u16 = 2048;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Io {
    /// Pads: lines as written, their directions, how many times TH moved, and when it was last.
    pub data: [u8; 3], pub way: [u8; 3], turns: [u8; 2], moved: [u64; 2],
    /// The Z80: bit 0 when it is not held in reset, bit 1 when its bus was asked for.
    zstate: u8, pub serial: [u8; 9],
    bank: u32, /** When its interrupt began. */ zint: u64,
    pub cart: cart::Regs,
}

#[repr(C)]
pub struct Md {
    /// Everything the processors can write and run, and the memory of the picture.
    pub mem: [u8; MARKS],
    /// Must follow `mem`: where code was translated from. Bit 0 for the 68000, 1 for the Z80.
    pub marks: [u8; MARKS],
    pub cpu: m68k::Cpu, pub z: z80::Cpu, pub io: Io, pub vdp: Vdp, pub ym: Ym, pub psg: Psg, pub svp: crate::svp::Svp,
    /** New parts go last: older states stop before them. */ pub talk: Talk,
    // Below: nothing that a saved state holds.
    pub map: m68k::Map, pub zmap: z80::Map,
    pub rom: Vec<u8>, pub cart: Cart, /** Bit 7: not Japan, bit 6: Europe. */ region: u8,
    jit: Jit, pub zjit: Jit, bus: m68k::Bus, zbus: z80::Bus,
    pub pcm: Vec<[i16; 2]>, level: Level, /** Sound as the console filters it, as rough as the first model, and tenths of the voices, of the simple chip, of the samples. */ pub soft: bool, pub plain: bool, pub loud: [i32; 3],
    pub screen: Screen, /** Four pads. */ pub keys: [u16; 4], /** With six buttons. */ pub six: bool,
    /// What is plugged besides them, where, and the pointer of the PC. The game knows the adapter for four pads; has two plugs of its own.
    pub plug: Plug, pub at: usize, pub pointer: Pointer, pub taps: bool, pub in_cart: bool, pub sight: (u32, i32, bool),
    /// Clocks of the machine for one of the 68000: 7, or less to make it faster.
    pub turn: u32,
    /// The ROM never changes below this address.
    fixed: u32, odd: bool, /** Level of an interrupt just allowed: one more instruction first. */ pub hold: u8, pub in_z: bool,
    /// One instruction at a time, always: slower, to check the blocks against.
    pub step: bool,
    /** Last error of the program: vector and address. */ pub fault: (u32, u32, u32),
    pub ahead: usize, pub draw: crate::svp::Draw,
    /// Cheat codes, and the bytes of the ROM they replaced.
    pub codes: crate::cheats::Cheats, pub kept: Vec<(usize, u8)>, /** Of the header and the size: tells the games apart. */ pub game: u32,
    /// Where in the native code the last slow read came from.
    pub from: usize,
}

/// A machine in memory that never moves: the native code holds its addresses.
pub struct Console(*mut Md);
unsafe impl Send for Console {}
impl std::ops::Deref for Console { type Target = Md; fn deref(&self) -> &Md { unsafe { &*self.0 } } }
impl std::ops::DerefMut for Console { fn deref_mut(&mut self) -> &mut Md { unsafe { &mut *self.0 } } }
impl Drop for Console { fn drop(&mut self) { unsafe { std::ptr::drop_in_place(self.0); dealloc(self.0 as *mut u8, Layout::new::<Md>()); } } }

/// Regions a game says it is for, the fastest pictures first: America, Japan, Europe.
fn region(rom: &[u8]) -> u8 {
    let Some(h) = rom.get(0x1F0..0x1F3) else { return 0x80 };
    let has = |c: u8| h.contains(&c);
    if has(b'U') { return 0x80; }
    if has(b'J') && !has(b'E') { return 0; }
    if has(b'E') && !has(b'J') { return if h[1..] == [b' '; 2] || h[1] == 0 || has(b'E') && !has(b'4') { 0xC0 } else { 0x80 }; }
    if has(b'J') { return 0; }
    // One digit with a bit for each: Japan, then America, then Europe.
    match (h[0] as char).to_digit(16) { Some(d) if d & 4 != 0 => 0x80, Some(d) if d & 1 != 0 => 0, Some(d) if d & 8 != 0 => 0xC0, _ => 0x80 }
}

impl Console {
    pub fn new(rom: Vec<u8>) -> Result<Console, String> {
        let mut rom = cart::straight(rom);
        if rom.len() < 0x200 { return Err(crate::lang::tr("FICHIER TROP PETIT").into()); }
        rom.truncate(32 << 20);
        let cart = Cart::new(&rom);
        let region = region(&rom);
        let sight = ports::sight(&rom);
        let (taps, in_cart, at) = (ports::four(&rom), ports::in_cart(&rom), ports::port(&rom));
        // Whole pages; what is missing reads as nothing.
        let full = rom.len().next_multiple_of(0x1_0000) + match cart.kind { Kind::Folded => 0x10_0000, Kind::Menu => 0x1_0000, _ => 0 };
        if cart.kind == Kind::Menu { for _ in 0..8 { rom.extend_from_within(0x7_E000..0x8_0000); } }
        rom.resize(full, 0xFF);
        unsafe {
            let layout = Layout::new::<Md>();
            let p = alloc_zeroed(layout) as *mut Md;
            if p.is_null() { handle_alloc_error(layout); }
            let mut jit = Jit::new(&raw mut (*p).cpu as usize, p as usize, &raw mut (*p).map as usize, m68k::KEY_AT, m68k::CYC_AT, 1);
            let bus = m68k::Bus::new(&mut jit);
            let mut zjit = Jit::new(&raw mut (*p).z as usize, p as usize, &raw mut (*p).zmap as usize, z80::KEY_AT, z80::CYC_AT, 2);
            let zbus = z80::Bus::new(&mut zjit);
            (&raw mut (*p).jit).write(jit);
            (&raw mut (*p).zjit).write(zjit);
            (&raw mut (*p).bus).write(bus);
            (&raw mut (*p).zbus).write(zbus);
            (&raw mut (*p).codes).write(Default::default());
            (&raw mut (*p).kept).write(vec![]);
            (&raw mut (*p).game).write(crate::console::sum(&rom[..0x200]) ^ rom.len() as u32);
            (&raw mut (*p).rom).write(rom);
            (&raw mut (*p).cart).write(cart);
            (&raw mut (*p).region).write(region);
            (&raw mut (*p).pcm).write(Vec::with_capacity(sound::ROOM));
            (&raw mut (*p).level).write(Level::default());
            (&raw mut (*p).soft).write(true);
            (&raw mut (*p).loud).write([10; 3]);
            (&raw mut (*p).screen).write(Screen::new());
            (&raw mut (*p).six).write(true);
            (&raw mut (*p).plug).write(Plug::Pads);
            (&raw mut (*p).at).write(at);
            (&raw mut (*p).draw).write(Default::default());
            ((*p).taps, (*p).in_cart, (*p).sight) = (taps, in_cart, sight);
            (&raw mut (*p).turn).write(7);
            let mut c = Console(p);
            c.mem[KEPT..VRAM].fill(0xFF);
            c.reset();
            Ok(c)
        }
    }
    /// Runs to the end of the picture.
    pub fn frame(&mut self) {
        self.pcm.clear();
        let f = self.vdp.frame;
        let mut out = vec![];
        while self.vdp.frame == f { unsafe { run(self.0, &mut out); } }
        self.sound();
    }
}

impl Md {
    /// The console is turned off and on. What the cartridge keeps stays.
    pub fn reset(&mut self) {
        self.mem[..KEPT].fill(0);
        self.mem[VRAM..].fill(0);
        self.svp_reset();
        self.cpu = m68k::Cpu::default();
        self.z = z80::Cpu { w: [0, 0, 0xFFFF], ..Default::default() };
        self.io = unsafe { std::mem::zeroed() };
        self.talk = unsafe { std::mem::zeroed() };
        self.vdp.reset(if self.region & 0x40 != 0 { 313 } else { 262 });
        self.ym.reset(0);
        self.psg.reset();
        self.level = Level::default();
        self.screen.dots.fill(0);
        self.screen.stale();
        self.io.zint = u64::MAX / 2;
        self.cart_reset();
        self.remap();
        self.cpu.sr = 0x27;
        self.cpu.r[15] = self.long(0);
        let start = self.long(4);
        self.jit.flush();
        self.zjit.flush();
        self.marks.fill(0);
        self.explore();
        self.go(start);
        if self.cart.kind == Kind::Master { self.master_reset(); }
    }
    /// 0: the one the game asks for; America, Japan, Europe. Another one than before turns the console off and on.
    pub fn place(&mut self, which: u8) { let r = match which { 1 => 0x80, 2 => 0, 3 => 0xC0, _ => region(&self.rom) }; if self.region != r { self.region = r; self.reset(); } }
    pub fn europe(&self) -> bool { self.vdp.lines == 313 }
    pub fn speed(&mut self, turn: u32) { if self.turn != turn { self.turn = turn; self.again(); } }
    /// Everything of the 68000 is translated again.
    pub fn again(&mut self) { self.jit.flush(); for m in &mut self.marks { *m &= !1; } self.svp_again(); self.explore(); }

    // ---- Memory map ----
    pub fn remap(&mut self) {
        if self.cart.kind == Kind::Folded && self.io.cart.banks[0] != 0 {
            // Halves of pages: the pieces are put side by side after the ROM.
            let (n, own) = ((self.io.cart.banks[0] as usize) << 15, self.rom.len() - 0x10_0000);
            for at in (0..0x10_0000).step_by(0x8000) { let from = (at | n) & own - 1; self.rom.copy_within(from..from + 0x8000, own + at); }
        }
        let host = self.mem.as_ptr() as usize;
        let rom = self.rom.as_ptr() as usize;
        let pages = self.rom.len() >> 16;
        let c = &self.io.cart;
        let ram = if c.on & 1 != 0 && self.cart.ram.0 < self.cart.ram.1 { self.cart.ram.0 >> 16..(self.cart.ram.1 >> 16) + 1 } else { 0..0 };
        let banked = self.cart.kind.banked();
        self.map.wr = [0; 256];
        self.map.rd = [0; 256];
        let chips = |at: u32| self.cart.serial.is_some_and(|s| s.touches(at)) || self.cart.locks.iter().any(|l| l.0 >> 16 == at) || matches!(self.cart.kind, Kind::Echo | Kind::Less) && at == 0x40 || self.in_cart && matches!(at, 0x38 | 0x3F);
        for p in 0..0xA0u32 {
            if ram.contains(&p) { self.map.rd[p as usize] = host + KEPT; if c.on & 2 == 0 { self.map.wr[p as usize] = host + KEPT; } continue; }
            if chips(p) { continue; }
            if self.cart.kind == Kind::Drawing && p >= 0x30 {
                if p < 0x38 { let h = host + SVP + ((p as usize & 1) << 16); (self.map.rd[p as usize], self.map.wr[p as usize]) = (h, h); }
                continue;
            }
            if let Some(q) = place(p, &self.cart, &c.banks, pages) { self.map.rd[p as usize] = rom + (q << 16); }
        }
        for p in 0xE0..0x100 { (self.map.rd[p], self.map.wr[p]) = (host, host); }
        self.hold = 0;
        self.fixed = if banked { 0 } else { (0..0x40).find(|&p| self.map.rd[p as usize] != rom + ((p as usize) << 16)).unwrap_or(0x40).min(self.cart.ram.0 >> 16 | if self.cart.ram.0 < self.cart.ram.1 { 0 } else { 0x40 }) << 16 };
        for k in 0..8 { self.cpu.banks[k] = if banked { (c.banks[k] as u32) << 24 } else { 0 }; }
        for p in 0..256usize {
            let h = if p < 0x40 { (host + ZRAM + ((p & 0x1F) << 8)).wrapping_sub(p << 8) } else { 0 };
            (self.zmap.rd[p], self.zmap.wr[p]) = (h, h);
        }
        if self.cart.kind == Kind::Master { self.slots(); return; }
        self.zwindow();
    }
    /// The upper half of the memory of the Z80 shows 32K of that of the 68000.
    fn zwindow(&mut self) {
        let from = (self.io.bank as usize & 0x1FF) << 15;
        let page = if from < 0xA0_0000 { self.map.rd[from >> 16] } else { 0 };
        self.zmap.rd[0x80..].fill(if page != 0 { (page + (from & 0x8000)).wrapping_sub(0x8000) } else { 0 });
    }
    pub fn rom_at(&self, at: u32) -> u8 { place(at >> 16, &self.cart, &self.io.cart.banks, self.rom.len() >> 16).map_or(0xFF, |p| self.rom[p << 16 | at as usize & 0xFFFF]) }
    fn long(&mut self, at: u32) -> u32 { (self.read16(at) as u32) << 16 | self.read16(at + 2) as u32 }

    pub fn read8(&mut self, at: u32) -> u8 {
        let page = self.map.rd[at as usize >> 16];
        if page != 0 { return unsafe { *((page + (at as usize & 0xFFFF)) as *const u8) }; }
        match at >> 16 {
            0..0xA0 => self.cart_read(at),
            0xA0 => { self.zsync(); self.cpu.timed = 1; if self.io.zstate == 3 { self.zread(at & 0x7FFF) } else { self.silent(at) } }
            0xA1 => { self.cpu.timed = 1; self.port(at) }
            0xC0..0xE0 => { let w = self.vdp_read(at); if at & 1 == 0 { (w >> 8) as u8 } else { w as u8 } }
            _ => 0xFF,
        }
    }
    /// Nobody answers: the last word on the bus stays there, the one the processor read ahead. Time Killers and
    /// The Killing Game Show wait for bits of it.
    pub fn silent(&self, at: u32) -> u8 {
        if self.in_z { return 0xFF; }
        let next = self.jit.resume(self.from) as usize;
        let page = self.map.rd[next >> 16 & 255];
        if page == 0 { 0xFF } else { unsafe { *((page + (next & 0xFFFE | at as usize & 1)) as *const u8) } }
    }
    pub fn read16(&mut self, at: u32) -> u16 {
        match at >> 16 {
            // The same byte twice.
            0xA0 => self.read8(at) as u16 * 0x101,
            0xA1 if at & 0xFF00 == 0x1100 => (self.read8(at) as u16) << 8 | self.silent(at | 1) as u16,
            0xC0..0xE0 => self.vdp_read(at),
            _ => (self.read8(at) as u16) << 8 | self.read8(at.wrapping_add(1) & 0xFF_FFFF) as u16,
        }
    }
    pub fn write8(&mut self, at: u32, v: u8) {
        match at >> 16 {
            0..0xA0 => self.cart_write(at, v),
            0xA0 => { self.zsync(); if self.io.zstate == 3 { self.zwrite(at & 0x7FFF, v); } }
            0xA1 => self.set_port(at, v),
            0xC0..0xE0 => self.vdp_write(at, v as u16 * 0x101),
            0xE0.. => { let at = at as usize & 0xFFFF; self.mem[at] = v; self.rewritten(at); }
            _ => {}
        }
    }
    pub fn write16(&mut self, at: u32, v: u16) {
        match at >> 16 {
            0xA0 => self.write8(at, (v >> 8) as u8),
            0xA1 if at & 0xFF00 == 0x1100 || at & 0xFF00 == 0x1200 => self.write8(at, (v >> 8) as u8),
            0xC0..0xE0 => self.vdp_write(at, v),
            _ => { self.write8(at, (v >> 8) as u8); self.write8(at.wrapping_add(1) & 0xFF_FFFF, v as u8); }
        }
    }
    /// The byte at a place of `mem` changed: code made from it is out of date.
    pub fn rewritten(&mut self, at: usize) {
        if at >= MARKS || self.marks[at] == 0 { return; }
        if self.marks[at] & 1 != 0 && self.jit.changed(at as u32) { self.cpu.next = 0; }
        if self.marks[at] & 2 != 0 && self.zjit.changed(at as u32) { self.z.next = 0; }
        self.marks[at] = 0;
    }

    // ---- Ports ----
    fn port(&mut self, at: u32) -> u8 {
        match at & 0xFFFF {
            0x0000..=0x001F => match at >> 1 & 15 {
                0 => self.region | 0x20,
                k @ 1..=3 => self.pad(k as usize - 1),
                k @ 4..=6 => self.io.way[k as usize - 4],
                k => { let v = self.io.serial[k as usize - 7]; if k == 8 { self.io.serial[2] &= !2; } v }
            },
            0x5000..=0x500F if self.cart.kind == Kind::Drawing => self.svp_read(at),
            0x3000..=0x30FF if self.cart.kind == Kind::Turned => {
                // Star Odyssey asks which bank comes first; the others choose it by the place they read.
                if self.rom.len() == 0x20_0000 { return self.io.cart.banks[0] << 2; }
                self.turn_rom((at >> 1 & 63) as u8); 0xFF
            }
            0x1100..=0x11FF => { let v = self.silent(at); if at & 1 == 0 { v & 0xFE | (self.io.zstate != 3) as u8 } else { v } },
            _ => self.answer(at).unwrap_or(0xFF),
        }
    }
    fn set_port(&mut self, at: u32, v: u8) {
        match at & 0xFFFF {
            0x0000..=0x001F => match at >> 1 & 15 {
                0 => {}
                k @ 1..=6 => {
                    let n = (k as usize - 1) % 3;
                    let th = |io: &Io| (io.data[n] | !io.way[n]) & 64;
                    let old = th(&self.io);
                    if k < 4 { self.io.data[n] = v; } else { self.io.way[n] = v; }
                    self.told(n);
                    if n < 2 && th(&self.io) != old {
                        // A millisecond and a half without a move: from the start.
                        if self.cpu.cyc > self.io.moved[n] + 80_000 { self.io.turns[n] = 0; }
                        self.io.moved[n] = self.cpu.cyc;
                        if old != 0 { self.io.turns[n] = self.io.turns[n] + 1 & 7; }
                    }
                }
                k => { self.io.serial[k as usize - 7] = v; if k == 7 && self.cart.kind == Kind::Heart { self.heart_told(v); } }
            },
            0x1100..=0x11FF => if at & 1 == 0 { self.zsync(); self.io.zstate = self.io.zstate & 1 | (v & 1) << 1; },
            0x1200..=0x12FF => if at & 1 == 0 {
                self.zsync();
                self.io.zstate = self.io.zstate & 2 | v & 1;
                if v & 1 == 0 {
                    // The sound chip is reset with it.
                    self.sound();
                    let now = self.cpu.cyc / sound::SAMPLE * sound::SAMPLE;
                    self.ym.reset(now);
                    self.z = z80::Cpu { cyc: self.z.cyc, w: [0, 0, self.z.w[2]], r: self.z.r, ..Default::default() };
                }
            },
            0x5000..=0x500F if self.cart.kind == Kind::Drawing => self.svp_write(at, v),
            0x3000..=0x30FF if self.cart.kind == Kind::Written => self.turn_rom((at & 62) as u8),
            0x3000..=0x30FF => self.cart_register(at, v),
            _ => {}
        }
    }
    fn pad(&mut self, n: usize) -> u8 {
        let (data, way) = (self.io.data[n], self.io.way[n]);
        if n == 2 { return data & way | !way & 0x7F; }
        if self.plug != Plug::Pads { if let Some(v) = self.device(n) { return v; } }
        let v = self.buttons(n, n);
        data & (way | 0x80) | v & !way & 0x7F
    }
    /// Pad `k` as it answers through port `n`.
    pub fn buttons(&mut self, k: usize, n: usize) -> u8 {
        let high = (self.io.data[n] | !self.io.way[n]) & 64 != 0;
        if self.cpu.cyc > self.io.moved[n] + 80_000 { self.io.turns[n] = 0; }
        self.held_by(k, high, if self.six { self.io.turns[n] } else { 0 }) | if high { 64 } else { 0 }
    }
    pub fn held_by(&self, k: usize, high: bool, turn: u8) -> u8 {
        let k = self.keys[k];
        // Pressed is zero.
        let on = |b: u16, bit: u8| if k & b != 0 { bit } else { 0 };
        let cross = on(UP, 1) | on(DOWN, 2) | on(LEFT, 4) | on(RIGHT, 8);
        let v = match (high, turn) {
            (true, 3) => on(Z, 1) | on(Y, 2) | on(X, 4) | on(MODE, 8) | on(B, 16) | on(C, 32),
            (true, _) => cross | on(B, 16) | on(C, 32),
            (false, 3) => 15 | on(A, 16) | on(START, 32),
            (false, 4) => on(A, 16) | on(START, 32),
            _ => cross & 3 | 12 | on(A, 16) | on(START, 32),
        };
        !v & 0x3F
    }

    // ---- Z80 ----
    /// The Z80 catches up with the 68000.
    fn zsync(&mut self) { if !self.in_z { let to = self.cpu.cyc; self.in_z = true; unsafe { run_z(self, to); } self.in_z = false; } }
    pub fn zread(&mut self, at: u32) -> u8 {
        let page = self.zmap.rd[at as usize >> 8];
        if page != 0 { return unsafe { *(page.wrapping_add(at as usize) as *const u8) }; }
        match at {
            0x4000..0x6000 => { self.sound(); let now = self.now(); self.ym.status(now) }
            0x8000.. => { self.z.cyc += 45; let at = self.io.bank << 15 | at & 0x7FFF; if at >> 16 == 0xA0 { 0xFF } else { self.read8(at) } }
            _ => 0xFF,
        }
    }
    pub fn zwrite(&mut self, at: u32, v: u8) {
        if self.cart.kind == Kind::Master { return self.master_write(at, v); }
        match at {
            0..0x4000 => { let at = ZRAM + (at as usize & 0x1FFF); self.mem[at] = v; self.rewritten(at); }
            0x4000..0x6000 => { self.sound(); let now = self.now(); if at & 1 == 0 { self.ym.select(at as usize >> 1 & 1, v); } else { self.ym.write(now, v); } }
            0x6000..0x6100 => { self.io.bank = (self.io.bank >> 1 | (v as u32 & 1) << 8) & 0x1FF; self.zwindow(); }
            0x7F10..0x7F18 => { self.sound(); self.psg.write(v); }
            0x8000.. => { self.z.cyc += 45; let at = self.io.bank << 15 | at & 0x7FFF; if at >> 16 != 0xA0 { self.write8(at, v); } }
            _ => {}
        }
    }
    /// The time of the processor that is running.
    fn now(&self) -> u64 { if self.in_z { self.z.cyc } else { self.cpu.cyc } }
    pub fn sound(&mut self) {
        let now = self.now();
        let (pcm, level, soft) = (&mut self.pcm, &mut self.level, self.soft);
        sound::run(&mut self.ym, &mut self.psg, now, self.plain, self.loud, |s| { let s = level.take(s, soft); if pcm.len() < sound::ROOM { pcm.push(s); } });
    }
    pub fn reset_line(&mut self) { self.zsync(); self.sound(); let now = self.cpu.cyc / sound::SAMPLE * sound::SAMPLE; self.ym.reset(now); }

    // ---- 68000 ----
    pub fn go(&mut self, pc: u32) { let pc = pc & 0xFF_FFFF; self.cpu.key = pc | self.cpu.banks[pc as usize >> 19]; }
    pub fn exception(&mut self, vector: u32, back: u32) {
        if matches!(vector, 2..=4 | 8 | 10 | 11) { self.fault = (vector, back, self.fault.2 + 1); }
        let s = self.cpu.status();
        self.cpu.set_status(s & 0x7FFF | 0x2000);
        let sp = self.cpu.r[15].wrapping_sub(6);
        self.cpu.r[15] = sp;
        self.write16(sp & 0xFF_FFFF, s as u16);
        self.write16(sp.wrapping_add(2) & 0xFF_FFFF, (back >> 16) as u16);
        self.write16(sp.wrapping_add(4) & 0xFF_FFFF, back as u16);
        let to = self.long(vector * 4);
        self.go(to);
    }
    /// What was due before this access.
    pub fn late(&mut self) {
        if self.cpu.cyc >= self.vdp.ev_at { self.events(); if self.vdp.level() > self.cpu.sr & 7 { self.cpu.next = 0; } }
        self.catch_up();
    }

    // ---- Time ----
    /// Everything due by now, then the time of what comes next.
    fn events(&mut self) {
        while self.vdp.ev_at <= self.cpu.cyc {
            if self.vdp.phase == 2 {
                // It can be read a little before it interrupts: Marvel Land waits for it so, or stays in its pause.
                self.vdp.phase = 1;
                self.vdp.vint |= 1;
                self.vdp.ev_at += SEEN;
            } else if self.vdp.phase == 1 {
                self.vdp.phase = 0;
                self.vdp.vint = 3;
                self.io.zint = self.vdp.ev_at;
                self.vdp.ev_at = self.vdp.line_at + LINE;
            } else { self.next_line(); self.seen_by_gun(); match self.cart.kind { Kind::Drawing => self.svp_run(800), Kind::Heart => self.heart_line(), _ => {} } }
        }
        if self.cpu.next != 0 { self.cpu.next = self.vdp.ev_at; }
    }

    // ---- Native code ----
    /// Translates everything reachable before the game starts.
    fn explore(&mut self) {
        let before = self.jit.count;
        let most = self.rom.len().min(0x40_0000);
        let vectors: Vec<u32> = (1..64).map(|k| self.long(k * 4) & 0xFF_FFFF).collect();
        let mut todo: Vec<u32> = vectors.into_iter().filter(|&a| a & 1 == 0 && a >= 0x100 && (a as usize) < most).map(|a| a | self.cpu.banks[a as usize >> 19]).collect();
        let m: *mut Md = self;
        while let Some(key) = todo.pop() {
            if self.jit.count - before > 40_000 { break; }
            if self.jit.known(key) || self.map.rd[key as usize >> 16 & 0xFF] == 0 { continue; }
            unsafe { let mem = &raw mut (*m).mem as *mut u8; (*m).jit.get(key, mem, |j, a| (*m).translate(j, a, key, &mut todo)); }
        }
        self.ahead = self.jit.count - before;
    }
    fn translate(&mut self, j: &mut Jit, a: &mut Asm, key: u32, out: &mut Vec<u32>) -> (Option<u32>, u32) {
        let at = key & 0xFF_FFFF;
        let (map, fixed, rom) = (&self.map, self.fixed, &self.rom);
        let slow = std::cell::Cell::new(false);
        let code = |at: u32| -> u16 {
            let at = at as usize & 0xFF_FFFF;
            let page = map.rd[at >> 16];
            if page == 0 { slow.set(true); return if (at as u32) < 0xA0_0000 { (self.rom_byte(at as u32) as u16) << 8 | self.rom_byte(at as u32 + 1) as u16 } else { 0xFFFF }; }
            unsafe { ((page + (at & 0xFFFE)) as *const u16).read_unaligned().swap_bytes() }
        };
        let around = m68k::Around { code: &code, rom: &|at| (at < fixed).then(|| rom[at as usize]), turn: self.turn, banked: self.cart.kind.banked() };
        let len = m68k::translate(self.bus, j, a, key, &around, out);
        self.odd = slow.get();
        let page = self.map.rd[at as usize >> 16].wrapping_sub(self.mem.as_ptr() as usize);
        if page < MARKS { let p = at & 0xFFFF; (Some(page as u32 + p), len.min(0x1_0000 - p)) } else { (None, len) }
    }
    /// A byte as the 68000 would read it from the cartridge, without a trace.
    fn rom_byte(&self, at: u32) -> u8 { let r = &self.cart.ram; if self.io.cart.on & 1 != 0 && (r.0..=r.1).contains(&at) { self.mem[KEPT + (at as usize & 0xFFFF)] } else { self.rom_at(at) } }

    // ---- Saved states ----
    /// Processors, registers and sound: everything between the marks and the memory map.
    pub fn parts(&mut self) -> &mut [u8] {
        let (from, to) = (std::mem::offset_of!(Md, cpu), std::mem::offset_of!(Md, map));
        // Sound: plain numbers side by side, allocated zeroed; whoever writes there puts back what was read.
        unsafe { std::slice::from_raw_parts_mut((self as *mut Md as *mut u8).add(from), to - from) }
    }
    pub fn blocks(&self) -> usize { self.jit.count + self.zjit.count }
    /// After `mem` and `parts` were put back.
    pub fn restored(&mut self) { self.remap(); self.draw.stale = 1; self.screen.stale(); self.cpu.next = 0; self.z.next = 0; }
    pub fn battery(&mut self) -> &mut [u8] { &mut self.mem[KEPT..KEPT + self.cart.battery] }
    /// Memory in the order of RetroAchievements: words of the 68000 with their bytes exchanged, then what the cartridge keeps.
    pub fn seen(&self, at: u32) -> u8 { match at as usize { a @ 0..0x1_0000 => self.mem[a ^ 1], a @ 0x1_0000..0x2_0000 => self.mem[KEPT + a - 0x1_0000], _ => 0 } }
}
/// The page of the ROM seen at a page of the map.
pub fn place(p: u32, cart: &Cart, banks: &[u8; 8], pages: usize) -> Option<usize> {
    if (cart.moved.0..cart.moved.2).contains(&p) { return Some((p - cart.moved.0 + cart.moved.1) as usize); }
    let p = p as usize;
    match cart.kind {
        Kind::Turned | Kind::Written => return (p < 0x40).then(|| (p + banks[0] as usize) % pages),
        Kind::Folded => return (p < 0x40).then(|| if banks[0] != 0 && p < 16 { pages - 16 + p } else { p % (pages - 16) }),
        Kind::Mixer if p & !1 == 0x60 => return Some(8 + (banks[0] as usize >> ((1 - (p & 1)) * 3) & 7)),
        Kind::Cells => return (p < 0x40).then(|| (p | banks[0] as usize) % pages),
        Kind::Twice if banks[0] != 0 && (0x20..0x3C).contains(&p) => return Some(p - 0x20),
        Kind::Menu => return (p < 0x40).then(|| if banks[0] == 0 { pages - 1 } else { ((banks[0] as usize - 1) * 2 + p) % (pages - 1) }),
        _ => {}
    }
    let banked = cart.kind == Kind::Banks;
    if banked { return if p >= 0x40 { None } else { Some((banks[p >> 3] as usize) << 3 | p & 7).filter(|&q| q < pages) }; }
    if p < pages { return Some(p); }
    // Smaller chips answer several times.
    if p < 0x40 && cart.mirror && pages.is_power_of_two() { Some(p & pages - 1) } else { None }
}

/// What is due, then native code until the next event.
/// Raw pointers throughout: the native code changes the machine behind the compiler's back.
unsafe fn run(m: *mut Md, out: &mut Vec<u32>) {
    if (*m).cart.kind == Kind::Master { return Md::master_line(m); }
    let f = (*m).vdp.frame;
    (*m).cpu.next = 1;
    (*m).events();
    (*m).zsync();
    if (*m).vdp.frame != f { return; }
    let go = move |key: u32, out: &mut Vec<u32>| {
        let mem = &raw mut (*m).mem as *mut u8;
        out.clear();
        (*m).jit.run(key, mem, |j, a| (*m).translate(j, a, key, out));
        if (*m).odd { (*m).odd = false; (*m).jit.drop_key(key); }
    };
    let mut held = std::mem::take(&mut (*m).hold);
    if held > (*m).cpu.sr & 7 && (*m).cpu.stopped == 0 {
        let key = (*m).cpu.key | m68k::STEP;
        (*m).cpu.next = (*m).vdp.ev_at.max((*m).cpu.cyc + 1);
        go(key, out);
        if (*m).vdp.frame != f { return; }
    } else { held = 0; }
    let level = if held != 0 { held } else { (*m).vdp.level() };
    if level > (*m).cpu.sr & 7 {
        // The picture does not know which level the processor answers: its highest one is served. Fatal Rewind needs it.
        if (*m).vdp.level() == 6 { (*m).vdp.vint = 0; } else if (*m).vdp.level() == 4 { (*m).vdp.hint = 0; } else { (*m).vdp.r[31] = 0; }
        (*m).hold = 0;
        (*m).cpu.stopped = 0;
        (*m).cpu.cyc += 44 * (*m).turn as u64;
        let back = (*m).cpu.key & 0xFF_FFFF;
        (*m).exception(24 + level as u32, back);
        (*m).cpu.sr = (*m).cpu.sr & 0xF8 | level;
    }
    (*m).cpu.next = (*m).vdp.ev_at;
    if (*m).cpu.stopped != 0 { let c = &mut (*m).cpu; c.cyc = c.cyc.max(c.next); return; }
    while (*m).cpu.cyc < (*m).cpu.next {
        let (key, before) = ((*m).cpu.key, (*m).cpu.cyc);
        if (*m).step { go(key | m68k::STEP, out); continue; }
        go(key, out);
        // Too close to the next event for the whole block.
        if (*m).cpu.cyc == before && (*m).cpu.next > before { go((*m).cpu.key | m68k::STEP, out); }
    }
}
/// The Z80 until a moment, if it may run.
pub unsafe fn run_z(m: *mut Md, to: u64) {
    let master = (*m).cart.kind == Kind::Master;
    if (*m).io.zstate != 1 && !master { (*m).z.cyc = (*m).z.cyc.max(to); return; }
    let go = move |key: u32| {
        let mem = &raw mut (*m).mem as *mut u8;
        let mut odd = false;
        (*m).zjit.run(key, mem, |j, a| {
            // Only what a page gives can run; elsewhere the bus is silent.
            let code = |at: u16| { let p = (*m).zmap.rd[at as usize >> 8]; if p != 0 { *(p.wrapping_add(at as usize) as *const u8) } else { 0xFF } };
            let len = z80::translate((*m).zbus, j, a, key, &code);
            let at = key as usize & 0xFFFF;
            if master && at < 0x8000 { (None, len) }
            else if master && at >= 0xC000 || at < 0x4000 { let at = ZRAM + (at & 0x1FFF); (Some(at as u32), len.min((ZRAM + 0x2000 - at) as u32)) } else { odd = true; (None, len) }
        });
        if odd { (*m).zjit.drop_key(key); }
    };
    while (*m).z.cyc < to {
        if std::mem::take(&mut (*m).talk.master.turned) != 0 { (*m).zjit.flush(); }
        // The interrupt lasts one line; that of the Master System, until the game reads why.
        let (from, end) = if !master { ((*m).io.zint, (*m).io.zint + LINE) } else if (*m).asked() { (0, u64::MAX) } else { (u64::MAX, u64::MAX) };
        let z = &mut (*m).z;
        z.next = if z.cyc < from { to.min(from) } else if z.cyc < end { to.min(end) } else { to };
        if z.cyc >= from && z.cyc < end && z.iff != 0 && z.ei == 0 {
            (z.iff, z.kept, z.halt) = (0, 0, 0);
            z.cyc += 13 * z80::TURN as u64;
            let sp = z.w[2].wrapping_sub(2);
            z.w[2] = sp;
            let (back, table) = (z.key, (z.i as u32) << 8 | 0xFF);
            let wide = z.im == 2;
            (*m).zwrite(sp as u32, back as u8);
            (*m).zwrite(sp.wrapping_add(1) as u32, (back >> 8) as u8);
            (*m).z.key = if wide { (*m).zread(table) as u32 | ((*m).zread(table + 1 & 0xFFFF) as u32) << 8 } else { 0x38 };
            continue;
        }
        if z.halt != 0 { z.cyc = z.next.max(z.cyc + 60); continue; }
        let (key, before) = (z.key, z.cyc);
        if z.ei != 0 { z.ei = 0; go(key | z80::STEP); continue; }
        go(key);
        if (*m).z.cyc == before && (*m).z.next > before { go((*m).z.key | z80::STEP); }
    }
}

/// Marvel Land waits for the end of the picture while the interrupt that clears it is on: it must be seen, wherever the loop is then.
#[test]
fn the_end_of_the_picture_is_seen() {
    for wait in 0..8 {
        let mut rom = vec![0u8; 0x1_0000];
        rom[..8].copy_from_slice(&[0, 0xFF, 0x80, 0, 0, 0, 2, 0]);
        rom[0x78..0x7C].copy_from_slice(&[0, 0, 3, 0]);
        // Interrupt on; loop: read the state, again while the bit is off, else count one.
        let code = [0x33FCu16, 0x8164, 0x00C0, 0x0004, 0x46FC, 0x2000, 0x3039, 0x00C0, 0x0004, 0x4A00, 0x6AF6, 0x5279, 0x00FF, 0x0000, 0x60EE];
        for (k, w) in code.iter().enumerate() { rom[0x200 + k * 2..][..2].copy_from_slice(&w.to_be_bytes()); }
        for k in 0..wait { rom[0x300 + k * 2..][..2].copy_from_slice(&[0x4E, 0x71]); }
        rom[0x300 + wait * 2..][..2].copy_from_slice(&[0x4E, 0x73]);
        let mut c = Console::new(rom).unwrap();
        for _ in 0..20 { c.play([0; 4], false); }
        // The loop lasts two cycles more than the wait: a picture may be missed, not most of them.
        let seen = c.read16(0xFF_0000);
        assert!(seen >= 16, "{wait}: {seen}");
    }
}
