//! What cartridges hold besides the game: saved memory, small serial memories, banks, and the locks of unlicensed ones.
use crate::md::{place, Md, KEPT};

/// Where the two wires of a serial memory are: clock, data in, data out; address and bit. Then its size in bytes, that of
/// a page, and the bytes of its address.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Serial { clock: (u32, u8), write: (u32, u8), read: (u32, u8), size: u16, page: u16, long: u8 }
impl Serial { /** Is one of its wires in this page? */ pub fn touches(&self, page: u32) -> bool { [self.clock.0, self.write.0, self.read.0].iter().any(|a| a >> 16 == page) } }
const fn serial(kind: u8, size: u16, page: u16, long: u8) -> Serial {
    match kind {
        // Sega and Capcom, Electronic Arts, Codemasters, then both of Acclaim.
        0 => Serial { clock: (0x200001, 1), write: (0x200001, 0), read: (0x200001, 0), size, page, long },
        1 => Serial { clock: (0x200001, 6), write: (0x200001, 7), read: (0x200001, 7), size, page, long },
        2 => Serial { clock: (0x300000, 1), write: (0x300000, 0), read: (0x380001, 7), size, page, long },
        3 => Serial { clock: (0x200001, 1), write: (0x200001, 0), read: (0x200001, 1), size, page, long },
        _ => Serial { clock: (0x200000, 0), write: (0x200001, 0), read: (0x200001, 0), size, page, long },
    }
}
/// Games by the number in their header. `long` 0: seven bits of address, in the first byte.
const SERIALS: [(&str, Serial); 26] = [
    ("MK-1215", serial(0, 128, 4, 0)), ("MK-1228", serial(0, 128, 4, 0)), ("G-5538", serial(0, 128, 4, 0)), ("PR-1993", serial(0, 128, 4, 0)), ("G-4060", serial(0, 128, 4, 0)),
    ("00001211", serial(0, 128, 4, 0)), ("00004076", serial(0, 128, 4, 0)), ("G-4524", serial(0, 128, 4, 0)), ("00054503", serial(0, 128, 4, 0)),
    ("T-12046", serial(0, 128, 4, 0)), ("T-12053", serial(0, 128, 4, 0)),
    ("T-50176", serial(1, 128, 4, 0)), ("T-50396", serial(1, 128, 4, 0)), ("T-50446", serial(1, 128, 4, 0)), ("T-50516", serial(1, 128, 4, 0)), ("T-50606", serial(1, 128, 4, 0)),
    ("T-120106", serial(2, 1024, 16, 1)), ("T-120096", serial(2, 1024, 16, 1)), ("T-120146", serial(2, 8192, 32, 2)),
    ("T-081326", serial(3, 256, 8, 1)), ("T-81033", serial(3, 256, 8, 1)), ("T-081276", serial(4, 256, 8, 1)), ("T-81406", serial(4, 512, 16, 1)),
    ("T-081586", serial(4, 2048, 16, 1)), ("T-81476", serial(4, 8192, 32, 2)), ("T-81576", serial(4, 8192, 32, 2)),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Plain, /** A game of the Master System. */ Master, /** The box of HeartBeat on the first port. */ Heart, /** Eight banks of 512K. */ Banks, /** Its own processor: Virtua Racing. */ Drawing, /** The whole ROM starts from another place. */ Turned, /** Sixteen pages with address lines forced up, and a small calculator. */ Folded, /** Two cells to write and read back. */ Echo, /** Super Mario World 64: a chip that mixes bytes, and two pages to choose. */ Mixer, /** Its upper half shows the lower one once asked. */ Twice, /** Realtec: starts on its last 8K, then on the part chosen. */ Menu, /** Tenchi o Kurau III: two cells, and pages that hide others. */ Cells, /** Tekken Special: gives back one less than it was told. */ Less, /** Starts from the page whose place is written. */ Written }
impl Kind { pub fn banked(self) -> bool { matches!(self, Kind::Banks | Kind::Turned | Kind::Folded | Kind::Twice | Kind::Menu | Kind::Cells | Kind::Written) } }

/// What unlicensed cartridges answer: sum of the ROM, then places and words.
type Answers = &'static [(u32, u16)];
const LOCKS: &[(u32, Answers)] = &[
    (0x485CFCA3, &[(0xA13000, 0x28), (0xA13002, 1), (0xA1303E, 0x1F)]), // A Bug's Life
    (0xBC2EEF66, &[(0xA13000, 0x14), (0xA13002, 1), (0xA1303E, 0x1F)]), (0x7CA6EA59, &[(0xA13000, 0), (0xA13002, 1), (0xA1303E, 0x1F)]), // Pikachu
    (0x47BEA4A0, &[(0xA13000, 0), (0xA13002, 1), (0xA1303E, 0x1F)]), // The King of Fighters '99
    (0x6D7E6345, &[(0xA13000, 0x0C)]), (0x625BFC4E, &[(0xA13000, 0x0C)]), (0x9F9498CF, &[(0xA13000, 0x0A)]), // Rockman X3, Super Mario Bros., Super Mario 2
    (0x70F69450, &[(0x400000, 0x9000), (0x400002, 0xD300)]), (0x04A4D151, &[(0x400000, 0x9000), (0x401000, 0xD300)]), // Chaoji Mahjong Club, Fengkuang Taohuayuan
    (0xF6E01DCF, &[(0x400004, 0xC900)]), (0xE9B65E1A, &[(0x400004, 0xC900)]), // Shiliu Zhang Mahjong II, Shisan Zhang Mahjong
    (0x034EAF06, &[(0x400000, 0x6300), (0x400002, 0x9800), (0x400004, 0xC900), (0x400006, 0xF000)]), // Wukong Waizhuan
    (0x20082639, &[(0x400000, 0x6300), (0x400002, 0x9800), (0x400004, 0xC900), (0x400006, 0x1800)]), // Diguo Wangchao
    (0x669F9B47, &[(0x400000, 0x9000), (0x401000, 0xD300)]), // Mahjong Qingren
    (0x863CD7F6, &[(0x400000, 0x5500), (0x400002, 0x0F00), (0x400004, 0xAA00), (0x400006, 0xF000)]), // Sanguo Yanyi
    (0xC5CCAF4B, &[(0x400000, 0x5500), (0x400002, 0x0F00)]), // Super Bubble Bobble
    (0x13E14941, &[(0x400002, 0x0F00), (0x400006, 0x1800)]), (0xF33D62A5, &[(0x400002, 0x9800), (0x400006, 0xF000)]), // Power Rangers - The Fighting Edition, Soul Blade
    (0x84A020F9, &[(0x500008, 0x5000)]), (0x3DECA165, &[(0x500008, 0x5000), (0x500208, 0xA000)]), // Rockheaven, Rockworld
    (0xF1BDAB9E, &[(0x400000, 0x5500), (0x400002, 0x0F00), (0x400004, 0xAA00), (0x400006, 0xF000)]), // Leidian Chuanshuo II
];
pub struct Cart {
    pub kind: Kind, pub serial: Option<Serial>,
    /// First and last byte of the saved memory: a whole page.
    pub ram: (u32, u32), pub battery: usize,
    pub locks: Answers,
    /// Pages from the first on show the ROM from the second on, up to the third.
    pub moved: (u32, u32, u32),
    /** A small ROM answers several times. */ pub mirror: bool,
}

/// State of the serial memory and of the banks.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Regs { pub banks: [u8; 8], pub on: u8, clock: u8, data: u8, out: u8, step: u8, bits: u8, shift: u8, reading: u8, at: u32, base: u32, pub lock: [u16; 4] }

fn text(rom: &[u8], at: std::ops::Range<usize>) -> String { rom.get(at).map_or(String::new(), |b| b.iter().map(|&c| if (32..127).contains(&c) { c as char } else { ' ' }).collect()) }
fn long(rom: &[u8], at: usize) -> u32 { rom.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) }

/// Some dumps come in halves of 8K, one for the even bytes and one for the odd ones, after a header of 512.
pub fn straight(mut rom: Vec<u8>) -> Vec<u8> {
    if rom.len() % 0x4000 == 512 && (rom.get(8..10) == Some(&[0xAA, 0xBB]) || rom.get(0x280..0x284) != Some(b"SEGA") && rom.get(0x300..0x304) != Some(b"SEGA")) && rom.get(0x100..0x104) != Some(b"SEGA") {
        rom.drain(..512);
        for b in rom.chunks_exact_mut(0x4000) { let old = b.to_vec(); for k in 0..0x2000 { (b[k * 2 + 1], b[k * 2]) = (old[k], old[k + 0x2000]); } }
    }
    // Words with their bytes exchanged.
    if rom.get(0x100..0x104) == Some(b"ESAG") { for w in rom.chunks_exact_mut(2) { w.swap(0, 1); } }
    rom
}

impl Cart {
    pub fn new(rom: &[u8]) -> Cart {
        let number = text(rom, 0x180..0x18E);
        let mut c = Cart { kind: Kind::Plain, serial: None, ram: (1, 0), battery: 0, locks: &[], moved: (0, 0, 0), mirror: true };
        if crate::heart::wants(rom) { c.kind = Kind::Heart; c.battery = crate::heart::SIZE; return c; }
        if crate::master::wants(rom) { c.kind = Kind::Master; c.battery = 0x8000; return c; }
        // Chips wired elsewhere than one after the other: Triple Play, QuackShot.
        // Game no Kanzume: programs the Mega-CD put at 200000. Cut from their disc, the "Vol." ones erase what they call; the same games run from Sega Game Toshokan.
        if long(rom, 4) == 0x20_0214 && rom.len() < 0x4_0000 { c.moved = (0x20, 0, 0x20 + rom.len().div_ceil(0x1_0000) as u32); return c; }
        match (rom.len(), long(rom, 0x1A4)) { (0x30_0000, 0x3F_FFFF) if long(rom, 0x1B4) >> 16 == 0x20 => c.moved = (0x30, 0x20, 0x40), (0x8_0000, 0x13_FFFF) => c.moved = (0x10, 0x04, 0x14), _ => {} }
        if rom.len() > 0x40_0000 || text(rom, 0x100..0x10F).starts_with("SEGA SSF") { c.kind = Kind::Banks; }
        let sum = rom.chunks_exact(4).fold(0u32, |n, b| n.wrapping_add(u32::from_be_bytes([b[0], b[1], b[2], b[3]])));
        c.locks = LOCKS.iter().find(|l| l.0 == sum).map_or(&[], |l| l.1);
        match sum {
            0xC0270B10 | 0x530CC7AB | 0x25E08034 => c.kind = Kind::Turned, // Arcade Legends, Star Odyssey
            // Lion King III, Super King Kong 99, Super Donkey Kong 99, Samurai Shodown vs Soul Edge, Top Fighter 2000, Pokemon Stadium, Pikachu II, Gunfight, Mulan
            0xC48BF608 | 0x63FB888C | 0xD80CAB12 | 0x3B0FBC57 | 0x250A57A3 | 0x92DBFC08 | 0xB153E1BA | 0x7D10B7CF | 0x327439E2 => c.kind = Kind::Folded,
            0x97583E05 | 0x85659D4E | 0xF6461021 => c.kind = Kind::Echo, // Lion King II, Tiny Toon Adventures 3, Squirrel King
            0xC5497E75 => c.kind = Kind::Mixer,
            0xE0262673 => c.kind = Kind::Cells,
            0x83CD971C => c.kind = Kind::Less,
            0xAC3C8212 => c.kind = Kind::Written, // Wisdom Tree Collection
            0x2EC5F69B => c.kind = Kind::Twice, // Legend of Wukong, Super Fighter Team
            _ if rom.len() == 0x8_0000 && rom[0x7_E000..0x7_E005] == [0, 0xFF, 0xFF, 0, 0] && rom[0x7_E100..].starts_with(b"SEGA") => c.kind = Kind::Menu,
            _ => {}
        }
        if rom.get(0x1C8..0x1CA) == Some(b"SV") { c.kind = Kind::Drawing; return c; }
        // Sonic & Knuckles looks for another cartridge above itself.
        if number.contains("MK-1563") && rom.len() == 0x20_0000 { c.mirror = false; }
        c.serial = SERIALS.iter().find(|s| number.contains(s.0)).map(|s| s.1);
        // Micro Machines: numbers left empty, told apart by their sums.
        if c.serial.is_none() && number.contains("00000000") { c.serial = match (rom.get(0x18E), rom.get(0x18F)) { (Some(0x16), Some(0x8B)) | (Some(0xCE), Some(0xE0)) => Some(serial(2, 1024, 16, 1)), (Some(0x2C), Some(0x41)) => Some(serial(2, 8192, 32, 2)), _ => None }; }
        if let Some(s) = c.serial { c.battery = s.size as usize; return c; }
        if rom.get(0x1B0..0x1B2) == Some(b"RA") {
            let (from, to) = (long(rom, 0x1B4) & !1, long(rom, 0x1B8) | 1);
            if rom[0x1B3] & 0x40 != 0 && from == 0x20_0000 && to <= 0x20_0001 { c.serial = Some(serial(0, 128, 4, 0)); c.battery = 128; return c; }
            if (0x10_0000..0x80_0000).contains(&from) { c.ram = (from & !0xFFFF, from | 0xFFFF); } else { c.ram = (0x20_0000, 0x20_FFFF); }
        }
        // Without a word in the header: many keep their games there all the same.
        else if rom.len() <= 0x20_0000 { c.ram = (0x20_0000, 0x20_FFFF); }
        if matches!(sum, 0x404CB032 | 0xDCF47B82) { c.ram = (0x23_0000, 0x23_FFFF); } // Barkley Shut Up and Jam 2, and Hoops, the same for the Evercade
        if c.ram.0 < c.ram.1 { c.battery = 0x1_0000; }
        c
    }
}

impl Md {
    pub fn cart_reset(&mut self) {
        self.io.cart = Regs { banks: if self.cart.kind == Kind::Banks { [0, 1, 2, 3, 4, 5, 6, 7] } else { [0; 8] }, on: (self.rom.len() as u32 <= self.cart.ram.0 || self.cart.moved.0 == 0x30) as u8, clock: 1, data: 1, out: 1, step: 0, bits: 0, shift: 0, reading: 0, at: 0, base: 0, lock: if self.cart.kind == Kind::Mixer { [0, 0, 0xFFFF, 0] } else { [0; 4] } };
    }
    /// A place of the cartridge that is not plain memory.
    pub fn cart_read(&mut self, at: u32) -> u8 {
        if self.in_cart && at & 0xFFFE == 0xFFFE { return self.cart_pads().to_be_bytes()[at as usize & 1]; }
        if let Some(s) = self.cart.serial {
            if at & !1 == s.read.0 & !1 { // Nobody pulls the wire: it shows what the console puts there.
            let c = &self.io.cart;
            return if at == s.read.0 { (if c.step == 5 && c.bits < 8 { c.out } else { c.out & c.data }) << s.read.1 } else { 0 }; }
        }
        if self.cart.kind == Kind::Drawing && matches!(at >> 16, 0x39 | 0x3A) { return self.svp_cells(at); }
        if let Some(v) = self.answer(at) { return v; }
        let lock = self.io.cart.lock;
        if self.cart.kind == Kind::Echo && at >> 16 == 0x40 { return if at & 2 != 0 { lock[(at >> 2 & 1) as usize] as u8 } else { 0 }; }
        if self.cart.kind == Kind::Cells && at >> 20 == 4 { return lock[(at >> 2 & 1) as usize] as u8; }
        if self.cart.kind == Kind::Less && at >> 16 == 0x40 { return if at & 15 == 2 { lock[0].wrapping_sub(1) as u8 & 15 } else { 0 }; }
        if self.cart.kind == Kind::Folded && at >> 20 == 6 {
            let v = lock[0] as u8;
            return if at & 15 < 5 { 0 } else { match lock[1] & 3 { 0 => v << 1, 1 => v >> 1, 2 => v.rotate_left(4), _ => v.reverse_bits() } };
        }
        if self.cart.kind == Kind::Mixer && matches!(at >> 16, 0x62..0x68) {
            let [key, low, kept, mode] = self.io.cart.lock;
            return match (at >> 16, at >> 1 & 7) {
                (0x67, _) => { self.io.cart.lock[3] = mode & 0xFF | kept & 0xFF00; (kept >> 8 & kept) as u8 }
                (0x66, k @ 0..2) => ((key ^ mode >> 7) & 0xFE) as u8 | k as u8,
                (0x66, k @ 2..4) => (low & 0xFE) as u8 | k as u8 & 1,
                (0x66, k) => (kept << 2) as u8 | k as u8 & 3,
                _ => 0,
            };
        }
        match place(at >> 16, &self.cart, &self.io.cart.banks, self.rom.len() >> 16) { Some(_) => self.rom_at(at), _ => self.silent(at) }
    }
    /// What a lock says there.
    pub fn answer(&self, at: u32) -> Option<u8> { self.cart.locks.iter().find(|l| l.0 == at & !1).map(|l| l.1.to_be_bytes()[at as usize & 1]) }
    /// The ROM now starts from page `n`, or has `n` in its address lines.
    pub fn turn_rom(&mut self, n: u8) { if self.io.cart.banks[0] != n { self.io.cart.banks = [n; 8]; self.remap(); self.cpu.next = 0; } }
    pub fn cart_write(&mut self, at: u32, v: u8) {
        if self.in_cart && at & 0xF8_FFFF == 0x38_FFFF { self.cart_line(v); }
        match self.cart.kind {
            Kind::Echo if at >> 16 == 0x40 && at & 2 == 0 => self.io.cart.lock[(at >> 2 & 1) as usize] = v as u16,
            Kind::Folded if at >> 20 == 6 && at & 15 < 4 => self.io.cart.lock[(at >> 1 & 1) as usize] = v as u16,
            Kind::Folded if at >> 20 == 7 => self.turn_rom(v & 63),
            Kind::Cells if at >> 20 == 4 => self.io.cart.lock[(at >> 2 & 1) as usize] = v as u16,
            Kind::Cells if at >> 20 == 6 => self.turn_rom(match v { 0xD7 => 3, 0xD3 | 0xF1 => 1, _ => 0 }),
            // One bit a place, until the first one clears them.
            Kind::Less if at >> 16 == 0x40 => match at & 15 { 0 => self.io.cart.lock[0] = 0, k @ (4 | 6 | 8 | 10) => self.io.cart.lock[0] |= 1 << (k / 2 - 2), _ => {} },
            // Star Odyssey: eight banks of 256K.
            Kind::Mixer => {
                let pages = self.io.cart.banks[0];
                let l = &mut self.io.cart.lock;
                match (at >> 16, at & 2, l[3] & 7) {
                    (0x60, 0, _) => l[3] = l[3] & 0xFF00 | v as u16,
                    (0x60, _, 0) => l[0] = v as u16,
                    (0x60, _, 1) => l[1] = v as u16,
                    (0x60, _, 7) => self.turn_rom(pages & 0x38 | v >> 2 & 7),
                    (0x67, 0, _) => self.turn_rom(pages & 7 | (v >> 2 & 7) << 3),
                    (0x64, 0, _) => l[2] = l[2] & 0xFF | (v as u16) << 8,
                    (0x64, ..) => l[2] = l[2] & 0xFF00 | v as u16,
                    _ => {}
                }
            }
            Kind::Twice if at >> 8 == 0xE => self.turn_rom(v >> 7),
            Kind::Menu if matches!(at, 0x40_0000 | 0x40_4000) => {
                // From which pages: two bits, then three.
                let l = &mut self.io.cart.lock;
                l[(at >> 14 & 1) as usize] = v as u16;
                let n = 1 + (l[0] & 6) * 4 + (l[1] & 7);
                self.turn_rom(n as u8);
            }
            Kind::Turned if at >> 8 == 0xF => self.turn_rom((v >> 4 & 7) << 2),
            _ => {}
        }
        let Some(s) = self.cart.serial else { return };
        let c = &mut self.io.cart;
        let (mut clock, mut data) = (c.clock, c.data);
        if at == s.clock.0 || s.clock.0 == 0x30_0000 && at & !1 == s.clock.0 { clock = v >> s.clock.1 & 1; }
        if at == s.write.0 || s.write.0 == 0x30_0000 && at & !1 == s.write.0 { data = v >> s.write.1 & 1; }
        self.wires(s, clock, data);
    }
    /// Both wires of a serial memory, as they are now.
    fn wires(&mut self, s: Serial, clock: u8, data: u8) {
        let c = &mut self.io.cart;
        let (up, down) = (clock > c.clock, clock < c.clock);
        let (was, still) = (c.data, clock == 1 && c.clock == 1);
        (c.clock, c.data) = (clock, data);
        // Data moving while the clock is up: start, or stop.
        if still && data != was { (c.step, c.bits, c.out) = if data == 0 { (1, 0, 1) } else { (0, 0, 1) }; return; }
        if c.step == 0 { return; }
        if up && c.bits < 8 && (c.reading == 0 || c.step < 5) { c.shift = c.shift << 1 | data; }
        // The other side did not acknowledge: nothing more to read.
        if up && c.bits == 8 && c.step == 5 && data == 1 { c.step = 0; return; }
        if !down { return; }
        let mask = s.size as u32 - 1;
        if c.step == 1 && c.reading & 2 == 0 { c.reading = 2; c.bits = 0; c.shift = 0; return; }
        c.bits += 1;
        if c.step == 5 {
            // Bits of a byte being read, then the turn of the other side.
            if c.bits == 9 { c.bits = 0; c.at = c.at + 1 & mask; }
            c.out = if c.bits < 8 { self.mem[KEPT + (c.at & mask) as usize] >> (7 - c.bits) & 1 } else { 1 };
            return;
        }
        if c.bits == 8 { c.out = 0; return; }
        if c.bits < 9 { return; }
        // A whole byte, and its answer.
        (c.bits, c.out) = (0, 1);
        let b = c.shift;
        match c.step {
            1 => {
                c.reading = 0;
                let read = b & 1 != 0;
                if s.long == 0 { c.at = b as u32 >> 1 & mask; }
                else if s.long == 1 { c.base = (b as u32 >> 1 & 7) << 8 & mask; if !read { c.at = c.base | c.at & 255; } }
                c.step = if read { 5 } else { match s.long { 0 => 4, 1 => 3, _ => 2 } };
                if read { c.out = self.mem[KEPT + (c.at & mask) as usize] >> 7; }
            }
            2 => { c.at = (b as u32) << 8 & mask; c.step = 3; }
            3 => { c.at = c.at & 0xFF00 & mask | b as u32; c.step = 4; }
            _ => {
                self.mem[KEPT + (c.at & mask) as usize] = b;
                let page = s.page as u32 - 1;
                c.at = c.at & !page | c.at + 1 & page;
            }
        }
    }
    /// The registers at A130xx.
    pub fn cart_register(&mut self, at: u32, v: u8) {
        let k = (at >> 1 & 7) as usize;
        if at & 0xF1 != 0xF1 { return; }
        if k == 0 { self.io.cart.on = v & 3; } else if self.cart.kind == Kind::Banks { self.io.cart.banks[k] = v & 63; } else { return; }
        self.remap();
        // The code that asked may be gone.
        self.cpu.next = 0;
    }
}
