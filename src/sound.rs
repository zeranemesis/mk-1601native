//! The two sound chips: the YM2612 (six voices of four operators, one of them able to play samples) and the PSG.
//! One sample for each turn of the YM2612: 1008 clocks of the machine.
use std::f64::consts::PI;
use std::sync::LazyLock;

pub const SAMPLE: u64 = 1008;
/// Most samples in a picture, a long one of a European console included.
pub const ROOM: usize = 1400;

struct Tables { sine: [u16; 256], power: [u16; 256] }
static TABLES: LazyLock<Tables> = LazyLock::new(|| Tables {
    sine: std::array::from_fn(|i| (-((i as f64 + 0.5) * PI / 512.0).sin().log2() * 256.0).round() as u16),
    power: std::array::from_fn(|i| (((1.0 - (i as f64 + 1.0) / 256.0).exp2() - 1.0) * 1024.0).round() as u16 | 0x400),
});
#[rustfmt::skip]
const DETUNE: [[u8; 32]; 4] = [
    [0; 32],
    [0,0,0,0,1,1,1,1,1,1,1,1,2,2,2,2,2,3,3,3,4,4,4,5,5,6,6,7,8,8,8,8],
    [1,1,1,1,2,2,2,2,2,3,3,3,4,4,4,5,5,6,6,7,8,8,9,10,11,12,13,14,16,16,16,16],
    [2,2,2,2,2,3,3,3,4,4,4,5,5,6,6,7,8,8,9,10,11,12,13,14,16,17,19,20,22,22,22,22],
];
#[rustfmt::skip]
const VIBRATO: [[[u8; 8]; 8]; 2] = [
    [[7;8],[7;8],[7,7,7,7,7,7,1,1],[7,7,7,7,1,1,1,1],[7,7,7,1,1,1,1,0],[7,7,1,1,0,0,0,0],[7,7,1,1,0,0,0,0],[7,7,1,1,0,0,0,0]],
    [[7;8],[7,7,7,7,2,2,2,2],[7,7,7,2,2,2,7,7],[7,7,2,2,7,7,2,2],[7,7,2,7,7,7,2,7],[7,7,7,2,7,7,2,1],[7,7,7,2,7,7,2,1],[7,7,7,2,7,7,2,1]],
];
const LFO: [u8; 8] = [108, 77, 71, 67, 62, 44, 8, 5];
/// Steps of an envelope, in the order of the counter, for the two low bits of its rate.
const STEPS: [[u8; 8]; 4] = [[0, 1, 0, 1, 0, 1, 0, 1], [0, 1, 0, 1, 1, 1, 0, 1], [0, 1, 1, 1, 0, 1, 1, 1], [0, 1, 1, 1, 1, 1, 1, 1]];
const FAST: [[u8; 8]; 4] = [[1; 8], [1, 1, 1, 2, 1, 1, 1, 2], [1, 2, 1, 2, 1, 2, 1, 2], [1, 2, 2, 2, 1, 2, 2, 2]];
const ATTACK: u8 = 0; const DECAY: u8 = 1; const SUSTAIN: u8 = 2; const RELEASE: u8 = 3;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Op {
    phase: u32, step: u32,
    level: u16, tl: u16, sustain: u16,
    state: u8, key: u8, /** Asked by the third voice alone. */ csm: u8, flip: u8,
    mul: u8, dt: u8, ks: u8, am: u8, ssg: u8,
    rates: [u8; 4], code: u8, pad: [u8; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Voice { op: [Op; 4], fnum: u16, block: u8, algo: u8, feed: u8, ams: u8, pms: u8, pan: u8, last: [i32; 2], late: i32, stale: u32 }
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Ym {
    at: u64, busy: u64, v: [Voice; 6],
    /// Frequencies of the operators of the third voice when each has its own.
    own: [u16; 3], own_block: [u8; 3], high: [u8; 2],
    reg: [u8; 2], port: u8, lfo_on: u8, lfo: u8, lfo_wait: u8, lfo_rate: u8, third: u8,
    turn: u16, thirds: u8, dac_on: u8, dac: u8, status: u8, control: u8, pad: u8,
    ta: u16, na: u16, tb: u16, nb: u16,
}
impl Default for Ym { fn default() -> Ym { let mut y: Ym = unsafe { std::mem::zeroed() }; y.reset(0); y } }

fn note(fnum: u16, block: u8) -> u8 { let f = fnum >> 7; let top = f >> 3 & 1; let low = if top != 0 { (f & 7 != 0) as u16 } else { (f & 7 == 7) as u16 }; block << 2 | (top << 1 | low) as u8 }

impl Op {
    fn rate(&self, k: usize) -> u32 { let r = self.rates[k] as u32; if r == 0 { 0 } else { (2 * r + (self.code >> (3 - self.ks)) as u32).min(63) } }
    fn on(&mut self) { self.phase = 0; self.flip = 0; self.state = ATTACK; if self.rate(0) >= 62 { self.level = 0; self.state = if self.sustain == 0 { SUSTAIN } else { DECAY }; } }
    fn press(&mut self, on: bool) {
        if on == (self.key != 0) { return; }
        self.key = on as u8;
        if self.csm != 0 { return; }
        if on { self.on(); } else { self.off(); }
    }
    fn off(&mut self) {
        if self.state == RELEASE { return; }
        self.state = RELEASE;
        if self.ssg & 8 != 0 { self.level = self.shape(); self.flip = 0; if self.level >= 0x200 { self.level = 0x3FF; } }
    }
    /// The level once turned upside down, if it is.
    fn shape(&self) -> u16 { if self.ssg & 8 != 0 && self.state != RELEASE && (self.flip ^ self.ssg >> 2) & 1 != 0 { 0x200u16.wrapping_sub(self.level) & 0x3FF } else { self.level } }
    /// Envelopes that repeat: once for each sample.
    fn repeat(&mut self) {
        if self.level < 0x200 || self.state == RELEASE { return; }
        if self.ssg & 1 != 0 {
            // Holds.
            if self.ssg & 2 != 0 { self.flip = 1; }
            if self.state != ATTACK && (self.flip ^ self.ssg >> 2) & 1 == 0 { self.level = 0x3FF; }
        } else {
            if self.ssg & 2 != 0 { self.flip ^= 1; } else { self.phase = 0; }
            if self.state != ATTACK { let f = self.flip; let p = self.phase; self.on(); (self.flip, self.phase) = (f, p); }
        }
    }
    fn envelope(&mut self, turn: u16) {
        let rate = self.rate(self.state as usize);
        if rate < 2 { return; }
        let q = rate >> 2;
        let shift = 11u32.saturating_sub(q);
        if turn & ((1 << shift) - 1) != 0 { return; }
        let k = (turn >> shift & 7) as usize;
        let inc = if rate < 48 { STEPS[rate as usize & 3][k] } else if rate < 60 { FAST[rate as usize & 3][k] << (q - 12) } else { 8 } as i32;
        let fast = self.ssg & 8 != 0;
        let level = self.level as i32;
        match self.state {
            ATTACK => {
                if rate < 62 { self.level = (level + (!level * inc >> 4)).max(0) as u16; }
                if self.level == 0 { self.state = if self.sustain == 0 { SUSTAIN } else { DECAY }; }
            }
            _ => {
                if fast && level >= 0x200 { return; }
                self.level = (level + if fast { inc * 4 } else { inc }).min(0x3FF) as u16;
                if self.state == DECAY && self.level >= self.sustain { self.state = SUSTAIN; }
            }
        }
    }
    /// What comes out, on 14 bits, with a phase moved by another operator.
    #[inline(always)]
    fn out(&self, t: &Tables, by: i32, am: u32) -> i32 {
        let level = self.shape() as u32 + self.tl as u32 + if self.am != 0 { am } else { 0 };
        if level >= 0x340 { return 0; }
        let p = (self.phase >> 10).wrapping_add(by as u32);
        let k = if p & 0x100 != 0 { !p & 255 } else { p & 255 };
        let a = t.sine[k as usize] as u32 + (level << 2);
        let v = ((t.power[(a & 255) as usize] as i32) << 2) >> (a >> 8);
        if p & 0x200 != 0 { -v } else { v }
    }
}

impl Ym {
    pub fn reset(&mut self, at: u64) {
        *self = unsafe { std::mem::zeroed() };
        self.at = at;
        (self.ta, self.tb) = (1024, 256);
        for v in &mut self.v { v.pan = 3; v.stale = 1; for o in &mut v.op { o.level = 0x3FF; o.state = RELEASE; o.rates = [0, 0, 0, 1]; } }
    }
    pub fn status(&mut self, now: u64) -> u8 { self.status | if now < self.busy { 0x80 } else { 0 } }
    pub fn select(&mut self, port: usize, v: u8) { self.reg[port & 1] = v; self.port = port as u8 & 1; }
    pub fn write(&mut self, now: u64, v: u8) {
        self.busy = now + 1344;
        let (port, r) = (self.port as usize & 1, self.reg[self.port as usize & 1]);
        if r < 0x30 { if port == 0 { self.global(r, v); } return; }
        if r & 3 == 3 { return; }
        let n = port * 3 + (r & 3) as usize;
        // The registers name them in the order 1, 3, 2, 4.
        let voice = &mut self.v[n];
        let o = &mut voice.op[[0, 2, 1, 3][(r >> 2 & 3) as usize]];
        match r >> 4 {
            3 => (o.dt, o.mul) = (v >> 4 & 7, v & 15),
            4 => o.tl = (v as u16 & 127) << 3,
            5 => (o.ks, o.rates[0]) = (v >> 6, v & 31),
            6 => (o.am, o.rates[1]) = (v >> 7, v & 31),
            7 => o.rates[2] = v & 31,
            8 => { let s = (v >> 4) as u16; o.sustain = if s == 15 { 0x3E0 } else { s << 5 }; o.rates[3] = (v & 15) * 2 + 1; }
            9 => o.ssg = v & 15,
            10 => match r >> 2 & 3 {
                0 => { voice.fnum = (self.high[0] as u16 & 7) << 8 | v as u16; voice.block = self.high[0] >> 3 & 7; }
                1 => self.high[0] = v,
                k => if port == 0 { if k == 2 { let n = (r & 3) as usize; self.own[n] = (self.high[1] as u16 & 7) << 8 | v as u16; self.own_block[n] = self.high[1] >> 3 & 7; self.v[2].stale = 1; } else { self.high[1] = v; } return; },
            },
            11 => match r >> 2 & 3 { 0 => (voice.feed, voice.algo) = (v >> 3 & 7, v & 7), 1 => (voice.pan, voice.ams, voice.pms) = (v >> 6, v >> 4 & 3, v & 7), _ => {} },
            _ => {}
        }
        voice.stale = 1;
    }
    fn global(&mut self, r: u8, v: u8) {
        match r {
            0x22 => { self.lfo_rate = v & 7; self.lfo_on = v >> 3 & 1; if self.lfo_on == 0 { (self.lfo, self.lfo_wait) = (0, 0); for v in &mut self.v { v.stale = 1; } } }
            0x24 => self.na = self.na & 3 | (v as u16) << 2,
            0x25 => self.na = self.na & 0x3FC | v as u16 & 3,
            0x26 => self.nb = v as u16,
            0x27 => {
                if (self.control ^ v) & 0xC0 != 0 { self.third = v >> 6; self.v[2].stale = 1; }
                if v & 1 != 0 && self.control & 1 == 0 { self.ta = 1024 - self.na; }
                if v & 2 != 0 && self.control & 2 == 0 { self.tb = 256 - self.nb; }
                self.status &= !(v >> 4 & 3);
                self.control = v;
            }
            0x28 => { if v & 3 == 3 { return; } let n = (v & 3) as usize + if v & 4 != 0 { 3 } else { 0 }; for (k, bit) in [4, 5, 6, 7].into_iter().enumerate() { self.v[n].op[k].press(v >> bit & 1 != 0); } }
            0x2A => self.dac = v,
            0x2B => self.dac_on = v >> 7,
            _ => {}
        }
    }
    /// Phase steps of a voice, after a register or the slow wave changed.
    fn tune(&mut self, n: usize) {
        let (third, own, own_block, wave) = (self.third != 0 && n == 2, self.own, self.own_block, self.lfo >> 2);
        let v = &mut self.v[n];
        v.stale = 0;
        for (k, o) in v.op.iter_mut().enumerate() {
            // Its own frequencies: the first three operators, in the order 3, 1, 2 of the registers.
            let (fnum, block) = if third && k < 3 { let r = [1, 2, 0][k]; (own[r], own_block[r]) } else { (v.fnum, v.block) };
            o.code = note(fnum, block);
            let mut f = (fnum as u32) << 1;
            if v.pms != 0 {
                let step = (if wave & 8 != 0 { wave ^ 15 } else { wave }) as usize & 7;
                let h = fnum as u32 >> 4;
                let mut d = (h >> VIBRATO[0][v.pms as usize & 7][step]) + (h >> VIBRATO[1][v.pms as usize & 7][step]);
                if v.pms > 5 { d <<= v.pms - 5; }
                d >>= 2;
                f = if wave & 16 != 0 { f.wrapping_sub(d) } else { f + d } & 0xFFF;
            }
            let base = f << block >> 2;
            let d = DETUNE[o.dt as usize & 3][o.code as usize & 31] as u32;
            let base = if o.dt & 4 != 0 { base.wrapping_sub(d) } else { base + d } & 0x1_FFFF;
            o.step = if o.mul == 0 { base >> 1 } else { base * o.mul as u32 } & 0xF_FFFF;
        }
    }
    /// One sample, both sides. `plain`: with the coarse steps of the original converter; `loud`: tenths of the voices, of the simple chip, of the samples.
    fn sample(&mut self, t: &Tables, plain: bool, loud: [i32; 3]) -> [i32; 2] {
        if self.lfo_on != 0 {
            self.lfo_wait += 1;
            if self.lfo_wait >= LFO[self.lfo_rate as usize & 7] {
                self.lfo_wait = 0;
                self.lfo = self.lfo + 1 & 127;
                if self.lfo & 3 == 0 { for v in &mut self.v { v.stale |= (v.pms != 0) as u32; } }
            }
        }
        let am = (if self.lfo & 64 != 0 { self.lfo & 63 } else { self.lfo ^ 63 } as u32) << 1;
        let am = if self.lfo_on != 0 { am } else { 0 };
        self.thirds += 1;
        let turn = self.thirds >= 3;
        if turn { self.thirds = 0; self.turn = if self.turn >= 4095 { 1 } else { self.turn + 1 }; }
        let mut mix = [0; 2];
        for n in 0..6 {
            if self.v[n].stale != 0 { self.tune(n); }
            let v = &mut self.v[n];
            for o in &mut v.op { if o.ssg & 8 != 0 { o.repeat(); } }
            let am = am >> [8, 3, 1, 0][v.ams as usize & 3];
            let [s1, s2, s3, s4] = &v.op;
            let back = if v.feed != 0 { v.last[0] + v.last[1] >> (10 - v.feed.min(7)) } else { 0 };
            let a = s1.out(t, back, am);
            // The first operator is heard one sample late by the others.
            let a1 = v.last[0];
            v.last = [a, a1];
            let a = a1;
            let late = v.late;
            let (l, out) = match v.algo & 7 {
                0 => { let c = s3.out(t, late >> 1, am); (s2.out(t, a >> 1, am), s4.out(t, c >> 1, am)) }
                1 => { let c = s3.out(t, late >> 1, am); (a + s2.out(t, 0, am), s4.out(t, c >> 1, am)) }
                2 => { let c = s3.out(t, late >> 1, am); (s2.out(t, 0, am), s4.out(t, a + c >> 1, am)) }
                3 => { let c = s3.out(t, 0, am); (s2.out(t, a >> 1, am), s4.out(t, late + c >> 1, am)) }
                4 => { let c = s3.out(t, 0, am); (0, s2.out(t, a >> 1, am) + s4.out(t, c >> 1, am)) }
                5 => (a, s2.out(t, a >> 1, am) + s3.out(t, late >> 1, am) + s4.out(t, a >> 1, am)),
                6 => (0, s2.out(t, a >> 1, am) + s3.out(t, 0, am) + s4.out(t, 0, am)),
                _ => (0, a + s2.out(t, 0, am) + s3.out(t, 0, am) + s4.out(t, 0, am)),
            };
            v.late = l;
            for o in &mut v.op { o.phase = o.phase.wrapping_add(o.step) & 0xF_FFFF; if turn { o.envelope(self.turn); } }
            let mut out = if n == 5 && self.dac_on != 0 { (self.dac as i32 - 128) << 6 } else { out.clamp(-8192, 8191) };
            // Nine bits, and a gap around zero.
            if plain { out = (out >> 5 << 5) + if out < 0 { -96 } else { 128 }; }
            let tenths = loud[if n == 5 && self.dac_on != 0 { 2 } else { 0 }];
            if tenths != 10 { out = out * tenths / 10; }
            for k in 0..2 { if v.pan >> (1 - k) & 1 != 0 { mix[k] += out; } else if plain { mix[k] += if out < 0 { -128 } else { 128 }; } }
        }
        if self.control & 1 != 0 {
            self.ta = self.ta.wrapping_sub(1);
            if self.ta == 0 || self.ta > 1024 {
                self.ta = 1024 - self.na;
                if self.control & 4 != 0 { self.status |= 1; }
                if self.third == 2 { for o in &mut self.v[2].op { if o.key == 0 { o.on(); o.csm = 1; } } }
            } else if self.third == 2 || self.v[2].op[0].csm != 0 { for o in &mut self.v[2].op { if o.csm != 0 { o.csm = 0; if o.key == 0 { o.off(); } } } }
        }
        if self.control & 2 != 0 {
            // Sixteen times slower.
            self.pad = self.pad + 1 & 15;
            if self.pad == 0 { self.tb = self.tb.wrapping_sub(1); if self.tb == 0 || self.tb > 256 { self.tb = 256 - self.nb; if self.control & 8 != 0 { self.status |= 2; } } }
        }
        mix
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Psg { count: [u16; 4], period: [u16; 4], volume: [u8; 4], on: [u8; 4], noise: u16, shift: u16, which: u8, left: u8, pad: [u8; 2] }
/// Two decibels for each step.
const LOUD: [i32; 16] = { let mut t = [0; 16]; let mut v = 4200u64 * 65536; let mut k = 0; while k < 15 { t[k] = (v >> 16) as i32; v = v * 52057 / 65536; k += 1; } t };
impl Psg {
    pub fn reset(&mut self) { *self = Psg { volume: [15; 4], period: [1, 1, 1, 16], shift: 0x8000, left: 5, ..Psg::default() }; }
    pub fn write(&mut self, v: u8) {
        if v & 0x80 != 0 { self.which = v >> 4 & 7; }
        let (k, w) = ((self.which >> 1) as usize & 3, v as u16);
        if self.which & 1 != 0 { self.volume[k] = v & 15; }
        else if k == 3 { self.noise = w & 7; self.shift = 0x8000; if w & 3 < 3 { self.period[3] = 16 << (w & 3); } }
        else { self.period[k] = if v & 0x80 != 0 { self.period[k] & 0x3F0 | w & 15 } else { self.period[k] & 15 | (w & 63) << 4 }; }
    }
    fn step(&mut self) {
        for k in 0..4 {
            self.count[k] = self.count[k].saturating_sub(1);
            if self.count[k] != 0 { continue; }
            self.count[k] = if k == 3 && self.noise & 3 == 3 { self.period[2] } else { self.period[k] }.max(1);
            self.on[k] ^= 1;
            if k == 3 && self.on[3] != 0 { let s = self.shift; let into = if self.noise & 4 != 0 { (s ^ s >> 3) & 1 } else { s & 1 }; self.shift = s >> 1 | into << 15; }
        }
    }
    fn level(&self) -> i32 { (0..4).map(|k| if (if k == 3 { self.shift & 1 } else { self.on[k] as u16 }) != 0 { LOUD[self.volume[k] as usize & 15] } else { 0 }).sum() }
    /// The mean of what is heard during one sample: 21 parts, a step every 5.
    fn sample(&mut self) -> i32 {
        let (mut need, mut sum) = (21, 0);
        if self.volume == [15; 4] { let n = 21 + 5 - self.left as i32; for _ in 0..n / 5 { self.step(); } self.left = 5 - (n % 5) as u8; return 0; }
        while need > 0 {
            let n = (self.left as i32).min(need);
            sum += self.level() * n;
            need -= n;
            self.left -= n as u8;
            if self.left == 0 { self.left = 5; self.step(); }
        }
        sum / 21
    }
}

/// Gives the samples that are complete by now. `plain`: as rough as the first console; `loud`: as for `sample`.
pub fn run(y: &mut Ym, p: &mut Psg, now: u64, plain: bool, loud: [i32; 3], mut to: impl FnMut([i32; 2])) {
    let t = &*TABLES;
    while y.at + SAMPLE <= now {
        y.at += SAMPLE;
        let s = p.sample() * loud[1] / 10;
        to(y.sample(t, plain, loud).map(|v| v + s));
    }
}

/// From the chips to the loudspeaker: the slow filter of the console removes what never moves and softens the rest.
#[derive(Default, Clone, Copy)]
pub struct Level { low: [f32; 2], still: [f32; 2] }
impl Level {
    pub fn take(&mut self, s: [i32; 2], soft: bool) -> [i16; 2] {
        std::array::from_fn(|k| {
            let v = s[k] as f32 * 0.55;
            self.low[k] += (v - self.low[k]) * if soft { 0.33 } else { 1.0 };
            self.still[k] += (self.low[k] - self.still[k]) * 0.0006;
            (self.low[k] - self.still[k]).clamp(-32768.0, 32767.0) as i16
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn count(s: &[i32]) -> usize { s.windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count() }

    #[test]
    fn a_note_has_its_pitch() {
        let (mut y, mut p) = (Ym::default(), Psg::default());
        p.reset();
        let set = |y: &mut Ym, r: u8, v: u8| { y.select(0, r); y.write(0, v); };
        // One operator heard alone, at full volume: 440 hertz.
        for r in [0x40, 0x44, 0x48] { set(&mut y, r, 127); }
        for (r, v) in [(0x3C, 1), (0x4C, 0), (0x5C, 31), (0x8C, 15), (0xB0, 7), (0xB4, 0xC0), (0xA4, 4 << 3 | (1083u32 >> 8) as u8), (0xA0, (1083u32 & 255) as u8), (0x28, 0xF0)] { set(&mut y, r, v); }
        let mut out = vec![];
        run(&mut y, &mut p, SAMPLE * 53267, false, [10; 3], |s| out.push(s[0]));
        assert_eq!(out.len(), 53267);
        assert!((438..=442).contains(&count(&out)), "{}", count(&out));
        assert!((8000..=8192).contains(out.iter().max().unwrap()));
        // Released: silence.
        set(&mut y, 0x28, 0);
        out.clear();
        run(&mut y, &mut p, SAMPLE * 2 * 53267, false, [10; 3], |s| out.push(s[0]));
        assert!(out[50000..].iter().all(|&s| s == 0));
    }
    #[test]
    fn a_square_and_a_timer() {
        let (mut y, mut p) = (Ym::default(), Psg::default());
        p.reset();
        // 3579545 / 32 / 254 = 440 hertz.
        for v in [0x80 | 14, 15, 0x90] { p.write(v); }
        let mut out = vec![];
        for (r, v) in [(0x24, 255), (0x25, 0), (0x27, 5)] { y.select(0, r); y.write(0, v); }
        run(&mut y, &mut p, SAMPLE * 3, false, [10; 3], |s| out.push(s[0]));
        assert_eq!(y.status(u64::MAX), 0);
        run(&mut y, &mut p, SAMPLE * 53267, false, [10; 3], |s| out.push(s[0] - 2100));
        assert_eq!(y.status(u64::MAX), 1);
        assert!((438..=442).contains(&count(&out)), "{}", count(&out));
    }
}
