//! The Mega Drive as a Master System, which one of its cartridges asks for: Phantasy Star Fukkokuban holds the game of 1987 as it was.
//! The Z80 runs alone, with its ports, and the picture is that of the older chip: 256 by 192, one layer, 32 colours.
use crate::md::{run_z, Md, B, C, DOWN, KEPT, LEFT, LINE, RIGHT, UP, VRAM, ZRAM};

const HIGH: u32 = 192;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Master {
    line_at: u64, line: u32, addr: u16,
    v: [u8; 16], cram: [u8; 32], what: u8, half: u8, ahead: u8, status: u8,
    /** The interrupt of the line counter. */ hint: u8, count: u8, scroll: u8,
    /** Pages of 16K, then what the third one shows. */ banks: [u8; 3], control: u8, /** Code of the first two moved. */ pub turned: u8,
    sockets: u8, held: u8,
}

/// The mark that the Master System itself looks for, and no header of the Mega Drive.
pub fn wants(rom: &[u8]) -> bool { rom.get(0x7FF0..0x7FF8) == Some(b"TMR SEGA") && rom.get(0x100..0x104) != Some(b"SEGA") }

impl Md {
    pub fn master_reset(&mut self) {
        self.talk.master.banks = [0, 1, 2];
        self.talk.master.count = 0xFF;
        self.z.w[2] = 0xDFF0;
        self.zjit.flush();
        self.slots();
    }
    /// What the Z80 sees: 48K of ROM, then its memory twice. The last page is left to `master_write`: it holds the registers of the cartridge.
    pub fn slots(&mut self) {
        let (rom, own, m) = (self.rom.as_ptr() as usize, self.mem.as_ptr() as usize, self.talk.master);
        let pages = self.rom.len() >> 14;
        for p in 0..256usize {
            let from = p << 8;
            let (rd, wr) = match p {
                // The first kilobyte never moves.
                0..4 => (rom + from, 0),
                0x80..0xC0 if m.control & 8 != 0 => { let h = own + KEPT + ((m.control as usize & 4) << 12) + (from & 0x3FFF); (h, h) }
                0..0xC0 => (rom + ((m.banks[p >> 6] as usize % pages) << 14) + (from & 0x3FFF), 0),
                _ => { let h = own + ZRAM + (from & 0x1FFF); (h, if p == 0xFF { 0 } else { h }) }
            };
            self.zmap.rd[p] = rd.wrapping_sub(from);
            self.zmap.wr[p] = if wr != 0 { wr.wrapping_sub(from) } else { 0 };
        }
    }
    pub fn master_write(&mut self, at: u32, v: u8) {
        if at < 0xC000 { return; }
        let host = ZRAM + (at as usize & 0x1FFF);
        self.mem[host] = v;
        self.rewritten(host);
        let m = &mut self.talk.master;
        match at {
            0xFFFC => m.control = v,
            0xFFFD.. => {
                let k = at as usize - 0xFFFD;
                if std::mem::replace(&mut m.banks[k], v) != v && k < 2 { m.turned = 1; self.z.next = 0; }
            }
            _ => return,
        }
        self.slots();
    }
    /// The interrupt line of the picture.
    pub fn asked(&self) -> bool { let m = &self.talk.master; m.status & 0x80 != 0 && m.v[1] & 0x20 != 0 || m.hint != 0 && m.v[0] & 0x10 != 0 }
    pub fn master_out(&mut self, port: u8, v: u8) {
        let m = &mut self.talk.master;
        match port & 0xC1 {
            1 => {
                let up = |s: u8, way: u8, bit: u8| s & way != 0 || s & bit != 0;
                let old = std::mem::replace(&mut m.sockets, v);
                // A line that rises keeps the place of the beam.
                if [(2, 0x20), (8, 0x80)].iter().any(|&(w, b)| !up(old, w, b) && up(v, w, b)) {
                    let p = ((self.z.cyc - m.line_at).min(LINE - 1) as u32 / 10 + 266) % 342 / 2;
                    m.held = (if p <= 0x93 { p } else { p + 0xE9 - 0x94 }) as u8;
                }
            }
            0x40 | 0x41 => { self.sound(); self.psg.write(v); }
            0x80 => {
                (m.half, m.ahead) = (0, v);
                if m.what == 3 { m.cram[m.addr as usize & 31] = v; } else { self.mem[VRAM + m.addr as usize] = v; }
                m.addr = m.addr + 1 & 0x3FFF;
            }
            0x81 if m.half == 0 => { m.half = 1; m.addr = m.addr & 0x3F00 | v as u16; }
            0x81 => {
                m.half = 0;
                m.addr = m.addr & 0xFF | (v as u16 & 63) << 8;
                m.what = v >> 6;
                if m.what == 0 { m.ahead = self.mem[VRAM + m.addr as usize]; m.addr = m.addr + 1 & 0x3FFF; }
                if m.what == 2 { m.v[v as usize & 15] = m.addr as u8; if self.asked() { self.z.next = 0; } }
            }
            _ => {}
        }
    }
    pub fn master_in(&mut self, port: u8) -> u8 {
        let k = [0, 1].map(|n| { let k = self.keys[n]; [UP, DOWN, LEFT, RIGHT, B, C].iter().enumerate().fold(0x3F, |v, (i, b)| if k & b != 0 { v & !(1 << i) } else { v }) });
        let japan = !self.europe() && self.read8(0xA1_0001) & 0x80 == 0;
        let m = &mut self.talk.master;
        match port & 0xC1 {
            0x40 => { let l = m.line + ((self.z.cyc - m.line_at) / LINE) as u32; (if self.vdp.lines == 313 { if l > 242 { l - 57 } else { l } } else if l > 218 { l - 6 } else { l }) as u8 }
            0x41 => m.held,
            0x80 => { m.half = 0; let v = m.ahead; m.ahead = self.mem[VRAM + m.addr as usize]; m.addr = m.addr + 1 & 0x3FFF; v }
            0x81 => { let v = m.status; (m.status, m.hint, m.half) = (0, 0, 0); v | 0x1F }
            0xC0 => k[0] | k[1] << 6,
            0xC1 => {
                // The consoles of Japan answer the other way round: how a game tells them apart.
                let up = |way: u8, bit: u8| m.sockets & way != 0 || (m.sockets & bit != 0) != japan;
                k[1] >> 2 | 0x30 | (up(2, 0x20) as u8) << 6 | (up(8, 0x80) as u8) << 7
            }
            _ => 0xFF,
        }
    }
    /// One line: its picture, then its time given to the Z80.
    /// # Safety
    /// As for `run`: nothing else may hold the machine.
    pub unsafe fn master_line(c: *mut Md) {
        let m = &raw mut (*c).talk.master;
        let y = (*m).line;
        if y == 0 { (*m).scroll = (*m).v[9]; }
        if y < HIGH { (*c).master_draw(y as usize); }
        if y == HIGH + 1 { (*m).status |= 0x80; }
        if y > HIGH { (*m).count = (*m).v[10]; } else if (*m).count == 0 { (*m).count = (*m).v[10]; (*m).hint = 1; } else { (*m).count -= 1; }
        let to = (*m).line_at + LINE;
        (*c).in_z = true;
        run_z(c, to);
        (*c).in_z = false;
        (*m).line_at = to;
        (*c).cpu.cyc = to;
        (*m).line += 1;
        if (*m).line == (*c).vdp.lines {
            (*m).line = 0;
            (*c).vdp.frame += 1;
            if !(*c).screen.skip { ((*c).screen.w, (*c).screen.h, (*c).screen.side) = (256, HIGH as usize, 0); }
        }
    }

    // ---- Picture ----
    fn master_draw(&mut self, y: usize) {
        let v = self.talk.master.v;
        let back = 16 | v[7] & 15;
        let mut line = [back; 256];
        if v[1] & 0x40 != 0 {
            let mut top = [0u8; 256];
            self.master_sprites(y, &mut top);
            if self.screen.skip { return; }
            let x = if v[0] & 0x40 != 0 && y < 16 { 0 } else { v[8] as usize };
            for at in x & 7..256 {
                let (k, dot) = ((at - (x & 7)) >> 3, (at - (x & 7)) & 7);
                let row = (y + if v[0] & 0x80 != 0 && k >= 24 { 0 } else { self.talk.master.scroll as usize }) % 224;
                let n = VRAM + ((v[2] as usize & 14) << 10) + (row >> 3) * 64 + (k + 32 - (x >> 3) & 31) * 2;
                let e = u16::from_le_bytes([self.mem[n], self.mem[n + 1]]) as usize;
                let r = if e & 0x400 != 0 { 7 - (row & 7) } else { row & 7 };
                let d = self.master_dot((e & 511) * 32 + r * 4, if e & 0x200 != 0 { dot } else { 7 - dot });
                line[at] = if top[at] != 0 && (e & 0x1000 == 0 || d == 0) { 16 | top[at] } else { d | (e >> 7 & 16) as u8 };
            }
            for at in 0..x & 7 { if top[at] != 0 { line[at] = 16 | top[at]; } }
            if v[0] & 0x20 != 0 { line[..8].fill(back); }
        } else if self.screen.skip { return; }
        let inks = self.talk.master.cram.map(|c| { let one = |s: u8| (c >> s & 3) as u32 * 85; one(0) << 16 | one(2) << 8 | one(4) });
        self.screen.row(y, line.iter().map(|&d| inks[d as usize]));
    }
    fn master_dot(&self, at: usize, bit: usize) -> u8 { (0..4).fold(0, |d, p| d | (self.mem[VRAM + at + p] >> bit & 1) << p) }
    fn master_sprites(&mut self, y: usize, out: &mut [u8; 256]) {
        let v = self.talk.master.v;
        let tall = v[1] & 2 != 0;
        let table = VRAM + ((v[5] as usize & 0x7E) << 7);
        let (mut n, mut seen) = (0, 0);
        for k in 0..64 {
            let at = self.mem[table + k] as usize;
            if at == 0xD0 { break; }
            // Those just above the picture have the highest numbers.
            let row = (y + 255 - at) & 255;
            if row >= if tall { 16 } else { 8 } { continue; }
            n += 1;
            if n > 8 { seen |= 0x40; if !self.screen.all { break; } }
            let x = self.mem[table + 128 + k * 2] as usize as isize - if v[0] & 8 != 0 { 8 } else { 0 };
            let t = self.mem[table + 129 + k * 2] as usize & if tall { 0xFE } else { 0xFF };
            for dot in 0..8 {
                let d = self.master_dot(((v[6] as usize & 4) << 11) + t * 32 + row * 4, 7 - dot);
                let Some(o) = out.get_mut((x + dot as isize) as usize) else { continue };
                if d == 0 { continue; }
                if *o == 0 { *o = d; } else if n <= 8 { seen |= 0x20; }
            }
        }
        self.talk.master.status |= seen;
    }
}

#[test]
fn a_game_of_the_older_console_runs() {
    let mut rom = vec![0u8; 0x8000];
    rom[0x7FF0..0x7FF8].copy_from_slice(b"TMR SEGA");
    // Colour 16 white and shown behind everything, then counts pictures at C000 by the interrupt.
    let code = [0x31, 0xF0, 0xDF, 0xED, 0x56, 0x21, 0x40, 0, 0x01, 0xBF, 6, 0xED, 0xB3, 0x3E, 0x3F, 0xD3, 0xBE, 0xFB, 0x18, 0xFE];
    rom[..code.len()].copy_from_slice(&code);
    rom[0x38..0x40].copy_from_slice(&[0xDB, 0xBF, 0x21, 0, 0xC0, 0x34, 0xFB, 0xC9]);
    rom[0x40..0x46].copy_from_slice(&[0x20, 0x81, 0x04, 0x80, 0x10, 0xC0]);
    let mut c = crate::md::Console::new(rom).unwrap();
    for _ in 0..10 { c.play([0; 4], false); }
    assert_eq!(c.mem[ZRAM], 10);
    let s = c.screen.source();
    assert_eq!((s.w, s.h, s.dots[0]), (256, 192, 0xFFFFFF));
    let kept = c.save();
    c.play([0; 4], false);
    c.load(&kept).unwrap();
    assert_eq!(c.mem[ZRAM], 10);
}
