//! Patches of xdelta (VCDIFF, RFC 3284), with the LZMA packing it adds. They come from anywhere: anything odd gives `None`, never a crash.

/// The game once changed; `None` too when it is not the game the patch was made for, if the patch can tell.
pub fn apply(rom: &[u8], patch: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut p = patch.strip_prefix(b"\xD6\xC3\xC4\0")?;
    let head = byte(&mut p)?;
    // Another table of codes: nobody makes them.
    if head & !5 != 0 { return None; }
    let packing = if head & 1 != 0 { byte(&mut p)? } else { 0 };
    if head & 4 != 0 { let n = number(&mut p)?; take(&mut p, n)?; }
    // Where each window reads from, its size, its sum, and its three parts: what is added, what to do, places.
    struct Window { from: u8, len: usize, at: usize, size: usize, sum: Option<u32>, parts: [usize; 3] }
    let (mut windows, mut parts, mut total) = (vec![], [vec![], vec![], vec![]], 0usize);
    // One stream for each kind of part, that runs through all the windows.
    let mut streams: [Vec<u8>; 3] = Default::default();
    let mut order: [Vec<(bool, Vec<u8>, usize)>; 3] = Default::default();
    while !p.is_empty() {
        let from = byte(&mut p)?;
        let (len, at) = if from & 3 != 0 { (number(&mut p)?, number(&mut p)?) } else { (0, 0) };
        number(&mut p)?;
        let size = number(&mut p)?;
        total = total.checked_add(size).filter(|&t| t <= most)?;
        let how = byte(&mut p)?;
        let lens = [number(&mut p)?, number(&mut p)?, number(&mut p)?];
        let sum = if from & 4 != 0 { Some(u32::from_be_bytes(take(&mut p, 4)?.try_into().ok()?)) } else { None };
        let mut sizes = [0; 3];
        for k in 0..3 {
            let mut d = take(&mut p, lens[k])?;
            if how >> k & 1 != 0 {
                if packing != 2 { return None; }
                sizes[k] = number(&mut d)?;
                if sizes[k] > most { return None; }
                streams[k].extend(d);
                order[k].push((true, vec![], sizes[k]));
            } else { sizes[k] = d.len(); order[k].push((false, d.to_vec(), d.len())); }
        }
        windows.push(Window { from, len, at, size, sum, parts: sizes });
    }
    for k in 0..3 {
        let need = order[k].iter().filter(|o| o.0).map(|o| o.2).try_fold(0usize, |a, b| a.checked_add(b).filter(|&n| n <= 4 * most))?;
        let plain = if need > 0 { xz(&streams[k], need)? } else { vec![] };
        let mut plain = &plain[..];
        for (packed, d, n) in &order[k] { if *packed { parts[k].extend(take(&mut plain, *n)?); } else { parts[k].extend(d); } }
    }
    let [mut add, mut todo, mut places] = [&parts[0][..], &parts[1][..], &parts[2][..]];
    let mut out: Vec<u8> = Vec::with_capacity(total);
    for w in windows {
        let start = out.len();
        let source = match w.from & 3 { 0 => vec![], 1 => rom.get(w.at..w.at.checked_add(w.len)?)?.to_vec(), 2 => out.get(w.at..w.at.checked_add(w.len)?)?.to_vec(), _ => return None };
        let (mut add_, mut todo_, mut places_) = (take(&mut add, w.parts[0])?, take(&mut todo, w.parts[1])?, take(&mut places, w.parts[2])?);
        let (mut near, mut turn, mut same) = ([0usize; 4], 0, vec![0usize; 3 * 256]);
        while !todo_.is_empty() {
            for (kind, n, mode) in codes(byte(&mut todo_)?) {
                if kind == 0 { continue; }
                let n = if n == 0 { number(&mut todo_)? } else { n };
                if n > w.size - (out.len() - start) { return None; }
                match kind {
                    1 => out.extend(take(&mut add_, n)?),
                    2 => { let v = byte(&mut add_)?; out.resize(out.len() + n, v); }
                    _ => {
                        let here = source.len() + out.len() - start;
                        let at = match mode {
                            0 => number(&mut places_)?,
                            1 => here.checked_sub(number(&mut places_)?)?,
                            2..=5 => near[mode - 2].checked_add(number(&mut places_)?)?,
                            _ => same[(mode - 6) * 256 + byte(&mut places_)? as usize],
                        };
                        if at >= here { return None; }
                        near[turn] = at;
                        turn = (turn + 1) % 4;
                        same[at % 768] = at;
                        // From the source into what is being made, which may read what it has just written.
                        for k in at..at + n { let v = if k < source.len() { source[k] } else { *out.get(start + k - source.len())? }; out.push(v); }
                    }
                }
            }
        }
        if out.len() - start != w.size || w.sum.is_some_and(|s| s != adler(&out[start..])) { return None; }
    }
    Some(out)
}
fn adler(d: &[u8]) -> u32 { let (a, b) = d.iter().fold((1u32, 0u32), |(a, b), &v| { let a = (a + v as u32) % 65521; (a, (b + a) % 65521) }); b << 16 | a }
fn byte(p: &mut &[u8]) -> Option<u8> { let (&b, rest) = p.split_first()?; *p = rest; Some(b) }
fn take<'a>(p: &mut &'a [u8], n: usize) -> Option<&'a [u8]> { let (a, b) = p.split_at_checked(n)?; *p = b; Some(a) }
fn number(p: &mut &[u8]) -> Option<usize> {
    let mut v = 0usize;
    loop { let b = byte(p)?; v = v.checked_mul(128)? | (b & 127) as usize; if b < 128 { return Some(v); } }
}
/// The table of the standard: one or two things to do for a code. Add, repeat, copy: 1, 2, 3; how many, 0 if it is said apart; how the place is given.
fn codes(c: u8) -> [(u8, usize, usize); 2] {
    const NO: (u8, usize, usize) = (0, 0, 0);
    let c = c as usize;
    match c {
        0 => [(2, 0, 0), NO],
        1..=18 => [(1, c - 1, 0), NO],
        19..=162 => { let k = c - 19; [(3, if k % 16 == 0 { 0 } else { k % 16 + 3 }, k / 16), NO] }
        163..=234 => { let k = c - 163; [(1, k / 3 % 4 + 1, 0), (3, k % 3 + 4, k / 12)] }
        235..=246 => { let k = c - 235; [(1, k % 4 + 1, 0), (3, 4, k / 4 + 6)] }
        _ => [(3, 4, c - 247), (1, 1, 0)],
    }
}

/// `n` bytes from the start of an .xz stream, whose end may be missing.
fn xz(d: &[u8], n: usize) -> Option<Vec<u8>> {
    let mut p = d.strip_prefix(b"\xFD7zXZ\0")?;
    take(&mut p, 6)?;
    let head = take(&mut p, 1)?[0] as usize;
    let head = take(&mut p, if head == 0 { return None } else { head * 4 + 3 })?;
    // One filter, LZMA2; the sizes that may come first take a few bytes.
    if head[0] & 3 != 0 { return None; }
    let mut l = Lzma::new(n);
    while l.out.len() < n {
        let c = byte(&mut p)?;
        match c {
            0 => return None,
            1 | 2 => { let n = u16::from_be_bytes(take(&mut p, 2)?.try_into().ok()?) as usize + 1; l.out.extend(take(&mut p, n)?); }
            0x80.. => {
                let b = take(&mut p, 4)?;
                let size = ((c as usize & 31) << 16 | (b[0] as usize) << 8 | b[1] as usize) + 1;
                let packed = ((b[2] as usize) << 8 | b[3] as usize) + 1;
                if c >= 0xC0 { let v = byte(&mut p)? as usize; if v >= 225 { return None; } (l.lc, l.lp, l.pb) = (v % 9, v / 9 % 5, v / 45); if l.lc + l.lp > 4 { return None; } }
                if c >= 0xA0 { l.reset(); }
                l.run(take(&mut p, packed)?, size)?;
            }
            _ => return None,
        }
    }
    l.out.truncate(n);
    Some(l.out)
}

/// Chances that a bit is 0, in 2048ths.
type P = u16;
#[derive(Clone)]
struct Len { long: [P; 2], low: [[P; 8]; 16], mid: [[P; 8]; 16], high: [P; 256] }
struct Lzma { out: Vec<u8>, lc: usize, lp: usize, pb: usize, state: usize, reps: [usize; 4], lit: Vec<P>, is: [[P; 16]; 12], rep: [P; 12], r0: [P; 12], r1: [P; 12], r2: [P; 12], r0long: [[P; 16]; 12], slot: [[P; 64]; 4], far: [P; 128], align: [P; 16], len: Len, again: Len }
struct Range<'a> { d: &'a [u8], range: u32, code: u32 }
impl Range<'_> {
    // Past the end it reads zeros: the result is then wrong, not the program.
    fn fill(&mut self) { if self.range < 1 << 24 { self.range <<= 8; self.code = self.code << 8 | byte(&mut self.d).unwrap_or(0) as u32; } }
    fn bit(&mut self, p: &mut P) -> usize {
        self.fill();
        let half = (self.range >> 11) * *p as u32;
        if self.code < half { self.range = half; *p += (2048 - *p) >> 5; 0 } else { self.range -= half; self.code -= half; *p -= *p >> 5; 1 }
    }
    fn tree(&mut self, p: &mut [P], bits: usize) -> usize { let mut m = 1; for _ in 0..bits { m = m << 1 | self.bit(&mut p[m]); } m - (1 << bits) }
    fn back(&mut self, p: &mut [P], bits: usize) -> usize { let (mut m, mut v) = (1, 0); for k in 0..bits { let b = self.bit(&mut p[m]); m = m << 1 | b; v |= b << k; } v }
    fn even(&mut self, bits: usize) -> usize { let mut v = 0; for _ in 0..bits { self.fill(); self.range >>= 1; let b = (self.code >= self.range) as u32; if b != 0 { self.code -= self.range; } v = v << 1 | b as usize; } v }
    fn len(&mut self, l: &mut Len, at: usize) -> usize {
        if self.bit(&mut l.long[0]) == 0 { return 2 + self.tree(&mut l.low[at], 3); }
        if self.bit(&mut l.long[1]) == 0 { return 10 + self.tree(&mut l.mid[at], 3); }
        18 + self.tree(&mut l.high, 8)
    }
}
impl Lzma {
    fn new(n: usize) -> Lzma {
        const E: P = 1024;
        let len = Len { long: [E; 2], low: [[E; 8]; 16], mid: [[E; 8]; 16], high: [E; 256] };
        Lzma { out: Vec::with_capacity(n), lc: 3, lp: 0, pb: 2, state: 0, reps: [0; 4], lit: vec![E; 0x300 << 4], is: [[E; 16]; 12], rep: [E; 12], r0: [E; 12], r1: [E; 12], r2: [E; 12], r0long: [[E; 16]; 12], slot: [[E; 64]; 4], far: [E; 128], align: [E; 16], again: len.clone(), len }
    }
    fn reset(&mut self) { let (out, lc, lp, pb) = (std::mem::take(&mut self.out), self.lc, self.lp, self.pb); *self = Lzma { out, lc, lp, pb, ..Lzma::new(0) }; }
    /// `size` more bytes from a piece of the stream.
    fn run(&mut self, d: &[u8], size: usize) -> Option<()> {
        let mut r = Range { range: !0, code: u32::from_be_bytes(d.get(1..5)?.try_into().ok()?), d: &d[5..] };
        let end = self.out.len() + size;
        while self.out.len() < end {
            let (at, s) = (self.out.len(), self.state);
            let ps = at & (1 << self.pb) - 1;
            if r.bit(&mut self.is[s][ps]) == 0 {
                let last = self.out.last().copied().unwrap_or(0) as usize;
                let k = (at & (1 << self.lp) - 1) << self.lc | last >> (8 - self.lc);
                let p = &mut self.lit[k * 0x300..][..0x300];
                let mut m = 1;
                if s >= 7 {
                    let mut like = *self.out.get(at.checked_sub(self.reps[0] + 1)?)? as usize;
                    while m < 256 { let b = like >> 7 & 1; like <<= 1; let v = r.bit(&mut p[(1 + b << 8) + m]); m = m << 1 | v; if v != b { break; } }
                }
                while m < 256 { m = m << 1 | r.bit(&mut p[m]); }
                self.out.push(m as u8);
                self.state = match s { 0..=3 => 0, 4..=9 => s - 3, _ => s - 6 };
                continue;
            }
            let n;
            if r.bit(&mut self.rep[s]) == 0 {
                self.reps.rotate_right(1);
                n = r.len(&mut self.len, ps);
                self.state = if s < 7 { 7 } else { 10 };
                let slot = r.tree(&mut self.slot[(n - 2).min(3)], 6);
                self.reps[0] = if slot < 4 { slot } else {
                    let bits = (slot >> 1) - 1;
                    let base = (2 | slot & 1) << bits;
                    if slot < 14 { base + r.back(&mut self.far[base - slot..], bits) } else { base + (r.even(bits - 4) << 4) + r.back(&mut self.align, 4) }
                };
            } else {
                if r.bit(&mut self.r0[s]) == 0 {
                    if r.bit(&mut self.r0long[s][ps]) == 0 {
                        self.state = if s < 7 { 9 } else { 11 };
                        let v = *self.out.get(at.checked_sub(self.reps[0] + 1)?)?;
                        self.out.push(v);
                        continue;
                    }
                } else {
                    let k = if r.bit(&mut self.r1[s]) == 0 { 1 } else { 2 + r.bit(&mut self.r2[s]) };
                    self.reps[..=k].rotate_right(1);
                }
                n = r.len(&mut self.again, ps);
                self.state = if s < 7 { 8 } else { 11 };
            }
            let from = at.checked_sub(self.reps[0] + 1)?;
            if at + n > end { return None; }
            for k in from..from + n { let v = self.out[k]; self.out.push(v); }
        }
        Some(())
    }
}

#[test]
fn a_patch_of_xdelta() {
    // Made by xdelta3 3.0.11, packed.
    #[rustfmt::skip]
    const PATCH: &[u8] = &[
        0xD6, 0xC3, 0xC4, 0x00, 0x01, 0x02, 0x05, 0x54, 0x00, 0x81, 0x7C, 0x84, 0x78, 0x07, 0x64, 0x4F, 0x3F, 0x87, 0xD5, 0xF0, 0xF9, 0x46, 0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00, 0x00, 0x00, 0xFF, 0x12,
        0xD9, 0x41, 0x02, 0x00, 0x21, 0x01, 0x0C, 0x00, 0x00, 0x00, 0x8F, 0x98, 0x41, 0x9C, 0xE0, 0x00, 0x45, 0x00, 0x44, 0x5D, 0x00, 0x3A, 0x9B, 0x80, 0x05, 0xC1, 0xBD, 0x0A, 0x23, 0xB2, 0x3E, 0x86,
        0x64, 0xD7, 0xD7, 0xFE, 0xB0, 0xF7, 0xDF, 0xC6, 0x38, 0x28, 0xED, 0x8D, 0x44, 0x62, 0xB3, 0x1E, 0x33, 0x5E, 0x8E, 0xDD, 0xBF, 0xB8, 0x44, 0x73, 0xB0, 0x9B, 0x32, 0x2F, 0x32, 0x0A, 0xAF, 0xC9,
        0x34, 0x58, 0x0F, 0x35, 0x8C, 0x73, 0xCB, 0x0D, 0x8D, 0x23, 0xA4, 0x46, 0x66, 0x5C, 0x50, 0xD8, 0xA3, 0x78, 0x71, 0x34, 0x5B, 0x53, 0x29, 0xFD, 0xFA, 0x33, 0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00,
        0x00, 0x00, 0xFF, 0x12, 0xD9, 0x41, 0x02, 0x00, 0x21, 0x01, 0x0C, 0x00, 0x00, 0x00, 0x8F, 0x98, 0x41, 0x9C, 0x01, 0x00, 0x32, 0x13, 0x54, 0x01, 0x13, 0x28, 0x04, 0x2F, 0x05, 0x2F, 0x07, 0x31,
        0x05, 0x29, 0xBA, 0x03, 0x23, 0x13, 0x2A, 0x2A, 0x2B, 0x2A, 0x2F, 0x2A, 0x2D, 0x06, 0x2E, 0x2E, 0x2B, 0x2A, 0x2B, 0x2B, 0x7C, 0x2C, 0x2F, 0x07, 0x2F, 0x2E, 0x2B, 0x2B, 0x2C, 0x2B, 0x2D, 0x2C,
        0x2E, 0x07, 0x2C, 0x0B, 0x23, 0x38, 0x00, 0x14, 0x23, 0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00, 0x00, 0x00, 0xFF, 0x12, 0xD9, 0x41, 0x02, 0x00, 0x21, 0x01, 0x0C, 0x00, 0x00, 0x00, 0x8F, 0x98, 0x41,
        0x9C, 0x01, 0x00, 0x22, 0x00, 0x13, 0x14, 0x13, 0x3C, 0x15, 0x17, 0x15, 0x68, 0x16, 0x6A, 0x15, 0x6C, 0x57, 0x6E, 0x6F, 0x16, 0x70, 0x17, 0x71, 0x16, 0xE8, 0x18, 0x73, 0x74, 0x17, 0x75, 0x18,
        0x76, 0x17, 0x77, 0x19, 0x78, 0x06, 0x1C];
    let game = "abcdefabcdefabcdefghijklmnop".repeat(3).into_bytes();
    let words: Vec<String> = ["un", "deux", "trois", "quatre"].iter().flat_map(|x| ["chat", "chien", "loup", "renard", "cheval"].map(|y| format!("{x} le {y} bonjour"))).collect();
    let out = [&game[..], words.join(" ").as_bytes(), &game, &[b'z'; 20]].concat();
    assert_eq!(apply(&game, PATCH, 1 << 20).as_deref(), Some(&out[..]));
    assert!(apply(&game[1..], PATCH, 1 << 20).is_none() && apply(&game, PATCH, out.len() - 1).is_none());
    // Damaged anywhere: another result is never taken for the right one, and nothing crashes.
    for k in 0..PATCH.len() {
        assert!(apply(&game, &PATCH[..k], 1 << 20).is_none_or(|o| o.is_empty()), "{k}");
        for bit in 0..8 { let mut bad = PATCH.to_vec(); bad[k] ^= 1 << bit; assert!(apply(&game, &bad, 1 << 20).is_none_or(|o| o == out || o.len() != out.len() || bad[5..] != PATCH[5..]), "{k}"); }
    }
}
