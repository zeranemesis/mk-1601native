//! The picture: registers, transfers, and the drawing of each line.
//! A dot is `colour | palette << 4 | priority << 6` until the whole line is painted.
use crate::{filter::Source, md::{Md, LINE, VRAM}};

/// The same loop twice, the second time for processors that take many dots at once: the choice is made when it runs.
macro_rules! wide { ($(#[$m:meta])* $v:vis fn $name:ident($($a:ident: $t:ty),* $(,)?) $body:block) => {
    $(#[$m])*
    #[inline]
    $v fn $name($($a: $t),*) {
        #[inline(always)]
        fn any($($a: $t),*) $body
        #[target_feature(enable = "avx2")]
        unsafe fn eight($($a: $t),*) { any($($a),*) }
        if std::is_x86_feature_detected!("avx2") { unsafe { eight($($a),*) } } else { any($($a),*) }
    }
} }
pub(crate) use wide;

/// Most dots on a line: 320, and what a wide screen shows besides.
pub const W: usize = 320 + 2 * 56;
pub const H: usize = 240;
/// Clocks from the end of a line to the first dot of the next one.
const SHOWN: u64 = 840;
/// And to the interrupt, on the line after the last one.
pub const ALARM: u64 = 788;
/// How long before it the end of the picture can already be read.
pub const SEEN: u64 = 200;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vdp {
    pub line_at: u64, pub ev_at: u64, pub frame: u64, fifo: [u64; 4], last: u64, busy: u64,
    /** The chip has 24; the last two are for the gun: lines during which the place it saw stays readable, and its interrupt. */ pub r: [u8; 32], cram: [u16; 64], /** Vertical shifts: 40, and at the end the two that the line shown began with. */ vsram: [u16; 64], /** What the chip remembers of its list of sprites. */ sat: [u8; 0x280],
    code: u32, addr: u32, half: u32, fill: u32, turn: u32,
    pub y: u32, pub phase: u32, count: u32, /** 1 it can be read, 2 it interrupts. */ pub vint: u32, pub hint: u32, /** Too many sprites, then two that meet. */ flags: u32, odd: u32,
    drawn: u32, x: u32, held: u32, crowded: u32, pub lines: u32,
}

/// The finished picture and what it is made with: nothing of it is in a saved state.
pub struct Screen {
    pub dots: Vec<u32>, pub skip: bool, scale: [(u8, u8); H], pub w: usize, pub h: usize, line: [[u8; W]; 2],
    inks: [u32; 192], stale: bool, pub tint: bool, /** As many sprites on a line as the game wants. */ pub all: bool,
    /** A picture for wide screens. */ pub wide: bool, /** What it adds on each side of this one. */ pub side: usize,
}
impl Screen {
    pub fn new() -> Screen { Screen { dots: vec![0; W * 2 * H], skip: false, scale: [(1, 1); H], w: 320, h: 224, line: [[0; W]; 2], inks: [0; 192], stale: true, tint: false, all: false, wide: false, side: 0 } }
    pub fn source(&self) -> Source<'_> { Source { dots: &self.dots, stride: W * 2, sub: W, left: 0, w: self.w, h: self.h, scale: &self.scale } }
    /// A line made elsewhere, in colours.
    pub fn row(&mut self, y: usize, dots: impl Iterator<Item = u32>) { self.scale[y] = (1, 1); for (o, d) in self.dots[y * 2 * W..].iter_mut().zip(dots) { *o = d; } }
    pub fn stale(&mut self) { self.stale = true; }
}

/// Dots of a row of eight: four bits each, the first on the left.
#[inline(always)]
fn eight(v: u32, flip: bool) -> u64 {
    let v = v as u64;
    let v = (v | v << 16) & 0x0000_FFFF_0000_FFFF;
    let v = (v | v << 8) & 0x00FF_00FF_00FF_00FF;
    let v = (v | v << 4) & 0x0F0F_0F0F_0F0F_0F0F;
    if flip { v } else { v.swap_bytes() }
}
const ONES: u64 = 0x0101_0101_0101_0101;

wide! { fn lay(a: &[u8; W], b: &[u8; W], s: &[u8; W], back: u8, out: &mut [u8; W]) {
    for k in 0..W {
        // The highest rank wins: priority first, then sprites, A and B.
        let rank = |d: u8, r: u8| if d & 15 != 0 { (d >> 4 & 4) | r } else { 0 };
        let (ra, rb, rs) = (rank(a[k], 2), rank(b[k], 1), rank(s[k], 3));
        let (d, r) = if ra > rb { (a[k], ra) } else { (b[k], rb) };
        let (d, r) = if rs > r { (s[k], rs) } else { (d, r) };
        out[k] = if r == 0 { back } else { d & 63 };
    }
} }
/// The same with shadows (64) and lights (128).
fn lay_lit(a: &[u8; W], b: &[u8; W], s: &[u8; W], back: u8, out: &mut [u8; W]) {
    for k in 0..W {
        let rank = |d: u8, r: u8| if d & 15 != 0 { (d >> 4 & 4) | r } else { 0 };
        let (ra, rb, rs) = (rank(a[k], 2), rank(b[k], 1), rank(s[k], 3));
        let (d, r) = if ra > rb { (a[k], ra) } else { (b[k], rb) };
        let under = if r == 0 { back } else { d & 63 };
        let dim = if (a[k] | b[k]) & 64 != 0 { 0 } else { 64 };
        out[k] = if rs <= r { under | dim } else {
            match s[k] & 63 {
                0x3E => if dim != 0 { under } else { under | 128 },
                0x3F => under | 64,
                c if c & 15 == 14 || s[k] & 64 != 0 => c,
                c => c | dim,
            }
        };
    }
}
wide! { fn paint(from: &[u8], inks: &[u32; 192], to: &mut [u32]) { for (o, &d) in to.iter_mut().zip(from) { *o = inks[(d as usize).min(191)]; } } }

fn ink(c: u16, light: usize, tint: bool) -> u32 {
    const SEEN: [u32; 15] = [0, 29, 52, 70, 87, 101, 116, 130, 144, 158, 172, 187, 206, 228, 255];
    let one = |v: u16| {
        let v = (v & 7) as usize;
        // Shadow: half as bright; light: half way to white.
        let k = [v * 2, v, v + 7][light];
        if tint { SEEN[k] } else { k as u32 * 255 / 14 }
    };
    one(c >> 1) << 16 | one(c >> 5) << 8 | one(c >> 9)
}

/// Games whose name says that they draw what lies on both sides of the picture: tried by others with wide screens.
/// shortcut: three games, those reported to work as they are; add the others as they are tried.
pub fn known_wide(rom: &[u8]) -> bool {
    let names: String = rom.get(0x120..0x180).unwrap_or(&[]).split(|b| !b.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(|w| format!(" {}", String::from_utf8_lossy(w).to_uppercase())).collect();
    ["STREETS OF RAGE", "BARE KNUCKLE", "THUNDER FORCE IV", "THUNDER FORCE 4", "LIGHTENING FORCE", "WORLD OF ILLUSION"].iter().any(|n| names.contains(n))
}

impl Vdp {
    pub fn reset(&mut self, lines: u32) {
        *self = unsafe { std::mem::zeroed() };
        self.lines = lines;
        self.y = lines - 1;
        self.r[1] = 4;
        self.ev_at = LINE;
    }
    pub fn high(&self) -> u32 { if self.r[1] & 8 != 0 { 240 } else { 224 } }
    fn large(&self) -> bool { self.r[12] & 1 != 0 }
    fn width(&self) -> usize { if self.large() { 320 } else { 256 } }
    fn double(&self) -> bool { self.r[12] & 6 == 6 }
    /// Nothing is being shown: transfers go fast.
    fn free(&self, y: u32) -> bool { self.r[1] & 64 == 0 || y >= self.high() }
    /// The interrupt asked of the 68000.
    pub fn level(&self) -> u8 { if self.vint & 2 != 0 && self.r[1] & 32 != 0 { 6 } else if self.hint != 0 && self.r[0] & 16 != 0 { 4 } else if self.r[31] != 0 && self.r[11] & 8 != 0 { 2 } else { 0 } }
    /// A gun saw dot `x` of this line, `late` steps of the counter after it. Those of the Menacer stretch what they read by a tenth.
    pub fn flash(&mut self, x: u32, late: u32, wide: bool) {
        let (w, steps, jump) = if self.large() { (320, 210, (0xB7, 0x2D)) } else { (256, 171, (0x94, 0x55)) };
        let c = if !wide { x / 2 + late } else { (x * 145 / w + late) % steps };
        self.held = self.hv(self.line_at) as u32 & 0xFF00 | if c < jump.0 { c } else { c + jump.1 };
        self.r[30] = 3;
        self.r[31] = 1;
    }
    fn sprites_at(&self) -> usize { (self.r[5] as usize & if self.large() { 0x7E } else { 0x7F }) << 9 }
    /// Dots counted since the line began, as the chip counts them.
    fn column(&self, now: u64) -> u32 {
        let t = (now.saturating_sub(self.line_at)).min(LINE - 1);
        if self.large() { let c = 0x14A + (t * 420 / LINE) as u32; let c = if c > 0x16C { c + 0x5C } else { c }; c & 0x1FF }
        else { let c = 0x10A + (t * 342 / LINE) as u32; let c = if c > 0x127 { c + 0xAA } else { c }; c & 0x1FF }
    }
    fn hv(&self, now: u64) -> u16 {
        let last = match (self.lines == 262, self.high() == 240) { (true, _) => 0xEA, (_, false) => 0x102, _ => 0x10A };
        let mut v = if self.y > last { self.y.wrapping_sub(self.lines) & 0x1FF } else { self.y };
        if self.r[12] & 2 != 0 { if self.double() { v <<= 1; } v = v & !1 | v >> 8 & 1; }
        (v << 8) as u16 | (self.column(now) >> 1) as u16
    }
}

impl Md {
    // ---- Ports ----
    pub fn vdp_read(&mut self, at: u32) -> u16 {
        self.late();
        self.cpu.timed = 1;
        let now = self.cpu.cyc;
        match at & 0x1C {
            0 => self.vdp_get(),
            4 => {
                let v = &mut self.vdp;
                v.half = 0;
                let c = v.column(now);
                let blank = if v.large() { c >= 0x166 || c < 0x0A } else { c >= 0x126 || c < 0x0A };
                let s = 0x3400 | (v.last <= now) as u16 * 0x200 | (v.fifo[v.turn as usize & 3] > now) as u16 * 0x100 | (v.vint as u16 & 1) << 7 | (v.flags as u16 & 3) << 5
                    | (v.odd as u16 & 1) << 4 | (v.free(v.y) as u16) << 3 | (blank as u16) << 2 | ((v.busy > now) as u16) << 1 | (v.lines == 313) as u16;
                v.flags = 0;
                s
            }
            8 | 12 => if self.vdp.r[0] & 2 != 0 || self.vdp.r[30] != 0 { self.vdp.held as u16 } else { self.vdp.hv(now) },
            _ => 0xFFFF,
        }
    }
    pub fn vdp_write(&mut self, at: u32, v: u16) {
        self.late();
        match at & 0x1C { 0 => self.vdp_put(v), 4 => self.vdp_order(v), 0x10 | 0x14 => { self.sound(); self.psg.write(v as u8); } _ => {} }
    }
    fn vdp_get(&mut self) -> u16 {
        let v = &mut self.vdp;
        v.half = 0;
        let a = v.addr as usize & 0xFFFF;
        v.addr = v.addr.wrapping_add(v.r[15] as u32) & 0x1_FFFF;
        match v.code & 15 {
            0 => { let a = VRAM + (a & 0xFFFE); (self.mem[a] as u16) << 8 | self.mem[a + 1] as u16 }
            4 => { let k = a >> 1 & 63; v.vsram[if k < 40 { k } else { 0 }] }
            8 => v.cram[a >> 1 & 63],
            12 => self.mem[VRAM + (a ^ 1)] as u16,
            _ => 0,
        }
    }
    fn vdp_put(&mut self, d: u16) {
        self.vdp.half = 0;
        let now = self.cpu.cyc;
        let y = self.vdp.y;
        if !self.vdp.free(y) {
            // Four words wait at most: then the processor does too.
            let v = &mut self.vdp;
            let cost = LINE / if v.large() { 18 } else { 16 } * if v.code & 15 == 1 { 2 } else { 1 };
            let k = v.turn as usize & 3;
            if v.fifo[k] > now { self.cpu.cyc = v.fifo[k]; }
            v.last = v.last.max(self.cpu.cyc) + cost;
            v.fifo[k] = v.last;
            v.turn = v.turn.wrapping_add(1);
        }
        self.store(d);
        if self.vdp.fill != 0 { self.vdp.fill = 0; self.fill(d); }
    }
    /// One word where the address says, which moves on.
    fn store(&mut self, d: u16) {
        let v = &mut self.vdp;
        let a = v.addr as usize & 0xFFFF;
        v.addr = v.addr.wrapping_add(v.r[15] as u32) & 0x1_FFFF;
        match v.code & 15 {
            1 => { let [h, l] = if a & 1 != 0 { d.swap_bytes() } else { d }.to_be_bytes(); self.poke(a & 0xFFFE, h); self.poke(a | 1, l); }
            3 => self.color(a >> 1 & 63, d & 0xEEE),
            5 => { let k = a >> 1 & 63; if k < 40 { v.vsram[k] = d & 0x7FF; } }
            _ => {}
        }
    }
    fn poke(&mut self, a: usize, d: u8) {
        self.mem[VRAM + a] = d;
        let k = a.wrapping_sub(self.vdp.sprites_at());
        if k < 0x280 { self.vdp.sat[k] = d; }
    }
    fn color(&mut self, k: usize, c: u16) {
        if self.vdp.cram[k] == c { return; }
        // The dots already shown keep the old one.
        if self.vdp.drawn != 0 && self.vdp.y < self.vdp.high() {
            let w = self.vdp.width();
            let x = (self.cpu.cyc.saturating_sub(self.vdp.line_at + SHOWN) as usize * w / 2560).min(w);
            self.paint(x);
        }
        self.vdp.cram[k] = c;
        self.screen.stale = true;
    }
    fn vdp_order(&mut self, d: u16) {
        let v = &mut self.vdp;
        if v.half == 0 {
            v.code = v.code & 0x3C | d as u32 >> 14;
            if d & 0xC000 == 0x8000 { return self.register(d as usize >> 8 & 31, d as u8); }
            v.addr = v.addr & 0x1_C000 | d as u32 & 0x3FFF;
            v.half = 1;
            return;
        }
        v.half = 0;
        v.addr = v.addr & 0x3FFF | (d as u32 & 7) << 14;
        v.code = v.code & 3 | d as u32 >> 2 & 0x3C;
        if v.code & 32 == 0 || v.r[1] & 16 == 0 { return; }
        match v.r[23] >> 6 { 2 => v.fill = 1, 3 => self.copy(), _ => self.dma() }
    }
    fn register(&mut self, r: usize, d: u8) {
        if r > 23 || self.vdp.r[1] & 4 == 0 && r > 10 { return; }
        let old = std::mem::replace(&mut self.vdp.r[r], d);
        match r {
            0 => { if d & 2 != 0 && old & 2 == 0 { self.vdp.held = self.vdp.hv(self.cpu.cyc) as u32; } if d & 16 & !old != 0 && self.vdp.level() != 0 { self.cpu.next = 0; self.hold = self.vdp.level(); } }
            1 => if d & 32 & !old != 0 && self.vdp.level() != 0 { self.cpu.next = 0; self.hold = self.vdp.level(); },
            _ => {}
        }
    }

    // ---- Transfers ----
    fn length(&mut self) -> u32 { let r = &mut self.vdp.r; let n = r[19] as u32 | (r[20] as u32) << 8; (r[19], r[20]) = (0, 0); if n == 0 { 0x10000 } else { n } }
    /// Clocks until `n` pieces have gone, `rates` for each line while nothing is shown, then while the picture is, for both widths.
    fn takes(&self, n: u32, rates: [u64; 4]) -> u64 {
        let v = &self.vdp;
        let (mut n, mut y, mut left, mut t) = (n as u64, v.y, (v.line_at + LINE).saturating_sub(self.cpu.cyc), 0);
        loop {
            let rate = rates[if v.free(y) { 0 } else { 2 } + v.large() as usize];
            let fits = left * rate / LINE;
            if fits >= n { return t + n * LINE / rate; }
            n -= fits;
            t += left;
            left = LINE;
            y = (y + 1) % v.lines;
        }
    }
    fn dma(&mut self) {
        let n = self.length();
        let r = &self.vdp.r;
        let top = (r[23] as u32 & 0x7F) << 17;
        let mut low = ((r[22] as u32) << 8 | r[21] as u32) << 1;
        // The memory of Virtua Racing answers one word late.
        if self.cart.kind == crate::cart::Kind::Drawing && (0x18..0x20).contains(&(top >> 17)) { low = low.wrapping_sub(2) & 0x1_FFFF; }
        for _ in 0..n { let d = self.fetch(top | low); self.store(d); low = low + 2 & 0x1_FFFF; }
        self.vdp.r[21] = (low >> 1) as u8;
        self.vdp.r[22] = (low >> 9) as u8;
        // The memory of the picture takes bytes, the others words.
        let bytes = if self.vdp.code & 15 == 1 { n * 2 } else { n };
        self.cpu.cyc += self.takes(bytes, [167, 205, 16, 18]);
        self.vdp.code &= 31;
    }
    fn fetch(&mut self, at: u32) -> u16 {
        let page = self.map.rd[at as usize >> 16];
        if page != 0 { return unsafe { (*((page + (at as usize & 0xFFFE)) as *const u16)).swap_bytes() }; }
        if matches!(at >> 20, 0xA..=0xD) { 0xFFFF } else { self.read16(at) }
    }
    fn fill(&mut self, d: u16) {
        let n = self.length();
        let t = self.takes(n, [166, 204, 15, 17]);
        for _ in 0..n {
            if self.vdp.code & 15 == 1 {
                let a = self.vdp.addr as usize & 0xFFFF;
                self.poke(a ^ 1, (d >> 8) as u8);
                self.vdp.addr = self.vdp.addr.wrapping_add(self.vdp.r[15] as u32) & 0x1_FFFF;
            } else { self.store(d); }
        }
        self.vdp.busy = self.cpu.cyc + t;
        self.vdp.code &= 31;
    }
    fn copy(&mut self) {
        let n = self.length();
        let t = self.takes(n, [83, 102, 8, 9]);
        let mut from = self.vdp.r[21] as usize | (self.vdp.r[22] as usize) << 8;
        for _ in 0..n {
            let a = self.vdp.addr as usize & 0xFFFF;
            let d = self.mem[VRAM + (from ^ 1)];
            self.poke(a ^ 1, d);
            from = from + 1 & 0xFFFF;
            self.vdp.addr = self.vdp.addr.wrapping_add(self.vdp.r[15] as u32) & 0x1_FFFF;
        }
        (self.vdp.r[21], self.vdp.r[22]) = (from as u8, (from >> 8) as u8);
        self.vdp.busy = self.cpu.cyc + t;
        self.vdp.code &= 31;
    }

    // ---- Time ----
    /// Draws the line that is being shown, if its first dot is out: what the game changes now is for the next one.
    pub fn catch_up(&mut self) { let v = &self.vdp; if v.drawn == 0 && v.y < v.high() && self.cpu.cyc >= v.line_at + SHOWN { self.draw(); } }
    /// The next line begins.
    pub fn next_line(&mut self) {
        if self.vdp.y < self.vdp.high() { if self.vdp.drawn == 0 { self.draw(); } self.paint(320); }
        let v = &mut self.vdp;
        v.line_at = v.ev_at;
        // Read once for the whole line, as it begins: what the interrupt of Panorama Cotton or Comix Zone writes is for the next.
        (v.vsram[62], v.vsram[63]) = (v.vsram[0], v.vsram[1]);
        v.ev_at += LINE;
        v.drawn = 0;
        v.x = 0;
        v.r[30] = v.r[30].saturating_sub(1);
        v.y += 1;
        if v.y >= v.lines { v.y = 0; v.odd = if v.r[12] & 2 != 0 { v.odd ^ 1 } else { 0 }; }
        let h = v.high();
        if v.y <= h {
            if v.count == 0 { v.count = v.r[10] as u32; v.hint = 1; } else { v.count -= 1; }
        } else { v.count = v.r[10] as u32; }
        if v.y == h {
            v.frame += 1;
            v.phase = 2;
            v.ev_at = v.line_at + ALARM - SEEN;
            if !self.screen.skip { self.screen.h = h as usize; }
        }
    }

    // ---- Drawing ----
    fn draw(&mut self) {
        self.vdp.drawn = 1;
        let y = self.vdp.y as usize;
        let on = self.vdp.r[1] & 64 != 0 && self.vdp.r[1] & 4 != 0;
        let double = self.vdp.double();
        // Of the same shape for both widths.
        let side = if self.screen.wide { if self.vdp.large() { 56 } else { 48 } } else { 0 };
        let mut sprites = [[0u8; W]; 2];
        if on { for s in 0..=double as usize { self.sprites(if double { y * 2 + s } else { y }, side, &mut sprites[s]); } } else { self.vdp.crowded = 0; }
        if self.screen.skip { return; }
        // The first line decides for the picture.
        if y == 0 { (self.screen.w, self.screen.side) = (self.vdp.width() + 2 * side, side); }
        self.screen.scale[y] = if double { (1, 2) } else { (1, 1) };
        let r = self.vdp.r;
        for s in 0..=double as usize {
            let back = r[7] & 63;
            let mut line = [back; W];
            if on {
                let yy = if double { y * 2 + s } else { y };
                let (mut a, mut b) = ([0; W], [0; W]);
                self.plane(yy, y, 0, side, &mut a);
                self.plane(yy, y, 1, side, &mut b);
                if r[12] & 8 != 0 { lay_lit(&a, &b, &sprites[s], back, &mut line); } else { lay(&a, &b, &sprites[s], back, &mut line); }
                if r[0] & 32 != 0 && side == 0 { line[..8].fill(back); }
            }
            self.screen.line[s] = line;
        }
    }
    /// Turns the dots of the line into colours, up to `to`; both sides go with the first and the last ones.
    fn paint(&mut self, to: usize) {
        if self.screen.skip { return; }
        let (from, w) = (self.vdp.x as usize, self.vdp.width());
        let to = to.min(w);
        if from >= to { return; }
        self.vdp.x = to as u32;
        let s = &mut self.screen;
        let side = if s.wide { if w == 320 { 56 } else { 48 } } else { 0 };
        let (from, to, w) = (if from == 0 { 0 } else { from + side }, if to == w { to + 2 * side } else { to + side }, w + 2 * side);
        if s.stale { s.stale = false; for l in 0..3 { for k in 0..64 { s.inks[l * 64 + k] = ink(self.vdp.cram[k], l, s.tint); } } }
        let y = self.vdp.y as usize;
        // A line of another width than the picture stays in its middle.
        let (left, skip) = (s.w.saturating_sub(w) / 2, w.saturating_sub(s.w) / 2);
        for k in 0..s.scale[y].1 as usize {
            let row = &mut s.dots[(y * 2 + k) * W..][..W];
            if from == 0 && left > 0 { row.fill(s.inks[(self.vdp.r[7] & 63) as usize]); }
            let (a, b) = (from.max(skip), to.min(skip + s.w));
            if a < b { paint(&s.line[k][a..b], &s.inks, &mut row[left + a - skip..left + b - skip]); }
        }
    }
    fn word(&self, a: usize) -> usize { let a = VRAM + (a & 0xFFFE); (self.mem[a] as usize) << 8 | self.mem[a + 1] as usize }
    /// Eight dots of a cell, `row` lines below its top.
    #[inline(always)]
    fn cell(&self, name: usize, row: usize, double: bool) -> u64 {
        let tall = if double { 15 } else { 7 };
        let row = if name & 0x1000 != 0 { tall - row } else { row };
        let a = VRAM + ((if double { (name & 0x3FF) << 6 } else { (name & 0x7FF) << 5 }) + row * 4 & 0xFFFC);
        let v = u32::from_be_bytes([self.mem[a], self.mem[a + 1], self.mem[a + 2], self.mem[a + 3]]);
        eight(v, name & 0x800 != 0) | ((name >> 9 & 0x70) as u64) * ONES
    }
    /// Layer A with the window, or B. `yy`: line, counted twice as fine when the picture is; `side`: dots more on each side.
    fn plane(&self, yy: usize, y: usize, k: usize, side: usize, out: &mut [u8; W]) {
        let v = &self.vdp;
        let (r, w, double) = (&v.r, v.width(), v.double());
        let (mut from, mut to) = (0, w + 2 * side);
        if k == 0 {
            // The window takes the place of layer A.
            let (h, down) = ((r[18] & 31) as usize * 8, r[18] & 128 != 0);
            let x = ((r[17] & 31) as usize * 16).min(w);
            let whole = if down { y >= h } else { y < h };
            let (a, b) = if whole { (0, w) } else if r[17] & 128 != 0 { (x, w) } else { (0, x) };
            if a < b {
                let base = (r[3] as usize & if v.large() { 0x3C } else { 0x3E }) << 10;
                let (line, fine) = if double { (yy >> 4, yy & 15) } else { (yy >> 3, yy & 7) };
                let row = base + line * if v.large() { 128 } else { 64 };
                for c in a / 8..b / 8 { let d = self.cell(self.word(row + c * 2), fine, double); out[side + c * 8..side + c * 8 + 8].copy_from_slice(&d.to_le_bytes()); }
                // It says nothing of the sides: layer A stays on the one it does not touch.
                if whole { return; }
                if a == 0 { from = side + b; } else { to = side + a; }
            }
            if from >= to { return; }
        }
        let base = if k == 0 { (r[2] as usize & 0x38) << 10 } else { (r[4] as usize & 7) << 13 };
        // A map never takes more than 8K: larger ones fold, and the size that does not exist repeats its first row.
        let (wide, step, rows) = ([32, 64, 32, 128][r[16] as usize & 3], [64, 128, 0, 256][r[16] as usize & 3], [31, 63, 95, 127][r[16] as usize >> 4 & 3]);
        let line = match r[11] & 3 { 0 => 0, 1 => y & 7, 2 => y & !7, _ => y };
        let across = self.word(((r[13] as usize & 63) << 10) + line * 4 + k * 2) & 0x3FF;
        let (shift, mask) = if double { (4, 15) } else { (3, 7) };
        let row = |c: i32| -> usize {
            let s = if r[11] & 4 == 0 { v.vsram[62 + k] } else if c < 0 && side == 0 { if v.large() { v.vsram[38] & v.vsram[39] } else { 0 } } else { v.vsram[c.clamp(0, w as i32 / 16 - 1) as usize * 2 + k] };
            yy + s as usize
        };
        let fine = across & 15;
        // Two cells at a time: they share their vertical shift.
        let mut line = [0u8; W + 32];
        let first = wide * 8 - (across & !15) % (wide * 8);
        let more = side.div_ceil(16) as i32;
        for c in -1 - more + (fine == 0) as i32..w as i32 / 16 + more + (fine == 0) as i32 {
            let x = c * 16 + fine as i32 + 16 + side as i32;
            if x < 0 { continue; }
            let x = x as usize;
            if x > to + 16 || x + 16 <= from + 16 { continue; }
            let yy = row(c);
            let names = base + ((yy >> shift & rows) * step & 0x1FFF);
            let col = (first as i32 + c * 16).rem_euclid(wide as i32 * 8) as usize / 8;
            for half in 0..2 {
                let d = self.cell(self.word(names + (col + half & wide - 1) * 2), yy & mask, double);
                line[x + half * 8..x + half * 8 + 8].copy_from_slice(&d.to_le_bytes());
            }
        }
        out[from..to].copy_from_slice(&line[from + 16..to + 16]);
    }
    fn sprites(&mut self, yy: usize, side: usize, out: &mut [u8; W]) {
        let v = &self.vdp;
        let (large, double, w) = (v.large(), v.double(), v.width());
        let (most, on_line, dots) = if large { (80, 20, 320i32) } else { (64, 16, 256) };
        let base = v.sprites_at();
        let (top, shift) = if double { (256, 4) } else { (128, 3) };
        let mut line = [0u8; 512 + 32];
        let (mut n, mut left, mut k, mut seen, mut hidden, mut flags) = (0, dots, 0usize, v.crowded != 0, false, 0);
        // Past what the chip can do on a line, `over`: only for those who want no flicker, and only for the eye, never for the game.
        // Half of the room spent on nothing is a mask: the game wants the rest hidden, like the legs of Sonic behind his title.
        let (mut over, mut blank) = (false, 0);
        let stop = |blank: i32| !self.screen.all || blank * 2 >= dots;
        'list: for _ in 0..most {
            let s = &v.sat[k * 8..k * 8 + 4];
            let at = ((s[0] as usize) << 8 | s[1] as usize) & if double { 0x3FF } else { 0x1FF };
            let (cols, rows) = ((s[2] >> 2 & 3) as usize + 1, (s[2] & 3) as usize + 1);
            let next = s[3] as usize & 127;
            let row = (yy + top).wrapping_sub(at);
            if row < rows << shift {
                if !over && (n == on_line || left <= 0) {
                    if left > 0 { flags |= 2; }
                    if stop(blank) { break; }
                    over = true;
                }
                n += 1;
                let (name, x) = (self.word(base + k * 8 + 4), self.word(base + k * 8 + 6) & 0x1FF);
                // At the very left, it hides those that follow.
                if x == 0 { if seen { hidden = true; } } else { seen = true; }
                let row = if name & 0x1000 != 0 { (rows << shift) - 1 - row } else { row };
                for c in 0..cols {
                    if !over && left <= 0 { if stop(blank) { break 'list; } over = true; }
                    if !over { left -= 8; }
                    if hidden { continue; }
                    let across = if name & 0x800 != 0 { cols - 1 - c } else { c };
                    let cell = name & 0xE800 | name + across * rows + (row >> shift) & 0x7FF;
                    let d = self.cell(cell, row & (1 << shift) - 1, double);
                    let x = x + c * 8;
                    if d & 0x0F0F_0F0F_0F0F_0F0F == 0 || x + 8 <= 128 - side || x >= 128 + w + side { blank += 8; continue; }
                    // Beside the picture of the console: nothing the game could know of.
                    let beside = x + 8 <= 128 || x >= 128 + w;
                    let old = u64::from_le_bytes(line[x..x + 8].try_into().unwrap());
                    // The first one drawn stays.
                    let full = |v: u64| ((v & 0x0F0F_0F0F_0F0F_0F0F) + 0x7F7F_7F7F_7F7F_7F7F >> 7 & ONES) * 255;
                    if full(old) & full(d) != 0 && !over && !beside { flags |= 1; }
                    let new = old | d & full(d) & !full(old);
                    line[x..x + 8].copy_from_slice(&new.to_le_bytes());
                }
            }
            if next == 0 || next >= most { break; }
            k = next;
        }
        self.vdp.flags |= flags;
        self.vdp.crowded = (left <= 0) as _;
        out[..w + 2 * side].copy_from_slice(&line[128 - side..128 + w + side]);
    }
}

/// A wide picture holds the usual one in its middle, dot for dot, and the game does not know.
#[test]
fn wide_holds_the_usual() {
    let shots = |wide: bool, large: u8| {
        let mut c = crate::md::Console::new(crate::console::counts(b"GM 00000008-00")).unwrap();
        c.screen.wide = wide;
        // Cells, maps, shifts and sprites at random.
        let mut seed = 0x1234_5678u32;
        let mut any = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
        for k in VRAM..VRAM + 0x1_0000 { c.mem[k] = any() as u8; }
        for k in 0..80 { c.vdp.sat[k * 8..k * 8 + 4].copy_from_slice(&[0, 128 + (k as u8) / 2, any() as u8 & 15, (k as u8 + 1) % 64]); }
        for k in 0..64 { c.vdp.cram[k] = any() as u16 & 0xEEE; c.vdp.vsram[k] = any() as u16 & 0x3FF; }
        let mut out = vec![];
        for (planes, window, side) in [(0x01, 0, 0), (0x11, 0, 5), (0x03, 0x8A, 0x86), (0x00, 9, 0)] {
            for (r, v) in [(0, 4), (1, 0x44), (2, 0x30), (3, 0x28), (4, 7), (5, 0x5C), (7, 3), (11, 7), (12, 0x80 | large), (13, 0x37), (16, planes), (17, side), (18, window)] { c.vdp.r[r] = v; }
            c.play([0; 4], false); c.play([0; 4], false);
            let s = c.screen.source();
            let edge = (s.w - if large != 0 { 320 } else { 256 }) / 2;
            out.push(((0..s.h).flat_map(|y| s.dots[y * s.stride + edge..][..s.w - 2 * edge].to_vec()).collect::<Vec<_>>(), c.vdp.flags));
        }
        out
    };
    for large in [0, 0x81 & 1] {
        let (usual, wide) = (shots(false, large), shots(true, large));
        // With columns of their own shift, the half column at the far left has a rule of its own on the console.
        for (k, (a, b)) in usual.iter().zip(&wide).enumerate() {
            let w = a.0.len() / 224;
            assert!(a.1 == b.1 && a.0.chunks(w).zip(b.0.chunks(w)).all(|(a, b)| a[16..] == b[16..]), "{large} {k}");
        }
        assert!(usual.iter().all(|a| a.0.iter().collect::<std::collections::HashSet<_>>().len() > 30));
    }
}
