//! PNG, JPEG, WebP and BMP pictures, which Windows reads by itself. They come from servers: anything odd gives `None`, never a crash.
use super::{library, symbol, Ptr};
use crate::zip::inflate;
use std::sync::OnceLock;

/// Width, then colours; what is clear shows black.
pub fn read(d: &[u8]) -> Option<(usize, Vec<u32>)> {
    match d { [0x89, b'P', b'N', b'G', ..] => png(d), [0xFF, 0xD8, ..] => jpeg(d), [b'R', b'I', b'F', b'F', ..] => webp(d), [b'B', b'M', ..] => bmp(d), _ => None }
}
/// 16 million dots at most.
fn room(w: usize, h: usize) -> Option<usize> { if w == 0 || h == 0 { None } else { w.checked_mul(h).filter(|&n| n <= 1 << 24) } }
fn dim(c: [u8; 3], a: u32) -> u32 { c.iter().fold(0, |s, &v| s << 8 | (v as u32 * a + 127) / 255) }

fn png(d: &[u8]) -> Option<(usize, Vec<u32>)> {
    let mut d = d.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut head, mut colors, mut clear, mut packed): (&[u8], &[u8], &[u8], _) = (&[], &[], &[], vec![]);
    while d.len() >= 12 {
        let n = u32::from_be_bytes(d[..4].try_into().ok()?) as usize;
        let body = d.get(8..n.checked_add(8)?)?;
        match &d[4..8] { b"IHDR" => head = body, b"PLTE" => colors = body, b"tRNS" => clear = body, b"IDAT" => packed.extend(body), b"IEND" => break, _ => {} }
        d = d.get(n + 12..)?;
    }
    let size = |k: usize| Some(u32::from_be_bytes(head.get(k..k + 4)?.try_into().ok()?) as usize);
    let (w, h) = (size(0)?, size(4)?);
    let &[bits, kind, _, _, laced] = head.get(8..13)? else { return None };
    let parts = match kind { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) || bits < 8 && parts > 1 || laced > 1 { return None; }
    let mut out = vec![0u32; room(w, h)?];
    // Whole, or in seven passes: where each starts, and its steps.
    let passes: &[[usize; 4]] = if laced == 1 { &[[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] } else { &[[0, 0, 1, 1]] };
    let sizes = passes.iter().map(|&[x, y, dx, dy]| (w.saturating_sub(x).div_ceil(dx), h.saturating_sub(y).div_ceil(dy))).collect::<Vec<_>>();
    let line = |w: usize| (w * parts * bits as usize).div_ceil(8);
    let raw = inflate(packed.get(2..)?, sizes.iter().map(|&(w, h)| if w == 0 { 0 } else { (line(w) + 1) * h }).sum())?;
    let (mut raw, back) = (&raw[..], (parts * bits as usize / 8).max(1));
    for (&[x0, y0, dx, dy], &(pw, ph)) in passes.iter().zip(&sizes) {
        if pw == 0 { continue; }
        let n = line(pw);
        let mut above = vec![0u8; n];
        for y in 0..ph {
            let (way, mut now) = (*raw.first()?, raw.get(1..n + 1)?.to_vec());
            raw = &raw[n + 1..];
            for k in 0..n {
                let (a, b, c) = (if k >= back { now[k - back] } else { 0 }, above[k], if k >= back { above[k - back] } else { 0 });
                let guess = match way { 0 => 0, 1 => a, 2 => b, 3 => ((a as u16 + b as u16) / 2) as u8,
                    4 => { let p = a as i32 + b as i32 - c as i32; let [pa, pb, pc] = [a, b, c].map(|v| (p - v as i32).abs()); if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c } }
                    _ => return None };
                now[k] = now[k].wrapping_add(guess);
            }
            for x in 0..pw {
                // The highest eight bits of each part are enough.
                let part = |k: usize| match bits { 16 => now[(x * parts + k) * 2], 8 => now[x * parts + k], _ => now[x * bits as usize / 8] >> (8 - bits as usize - x * bits as usize % 8) & ((1u16 << bits) - 1) as u8 };
                let gray = |v: u8| if bits < 8 { (v as u32 * 255 / ((1 << bits) - 1)) as u8 } else { v };
                // A colour said to be clear: written with two bytes for each part.
                let gone = |v: &[u8]| bits <= 8 && clear.len() >= v.len() * 2 && v.iter().zip(clear.chunks_exact(2)).all(|(&v, c)| c == [0, v]);
                out[(y0 + y * dy) * w + x0 + x * dx] = match kind {
                    0 => { let v = part(0); if gone(&[v]) { 0 } else { dim([gray(v); 3], 255) } }
                    2 => { let v = [part(0), part(1), part(2)]; if gone(&v) { 0 } else { dim(v, 255) } }
                    3 => { let v = part(0) as usize; dim(colors.get(v * 3..v * 3 + 3)?.try_into().ok()?, clear.get(v).map_or(255, |&a| a as u32)) }
                    4 => dim([part(0); 3], part(1) as u32),
                    _ => dim([part(0), part(1), part(2)], part(3) as u32),
                };
            }
            above = now;
        }
    }
    Some((w, out))
}

/// 24 or 32 bits, not packed.
fn bmp(d: &[u8]) -> Option<(usize, Vec<u32>)> {
    let long = |k: usize| Some(i32::from_le_bytes(d.get(k..k + 4)?.try_into().ok()?));
    let (from, w, h, bytes) = (long(10)? as usize, usize::try_from(long(18)?).ok()?, long(22)?, long(28)? as usize & 0xFFFF);
    let (tall, bytes) = (h.unsigned_abs() as usize, match (bytes, long(30)?) { (24, 0) => 3, (32, 0 | 3) => 4, _ => return None });
    let mut out = Vec::with_capacity(room(w, tall)?);
    let line = (w * bytes).next_multiple_of(4);
    for y in 0..tall { let row = d.get(from.checked_add(line * if h > 0 { tall - 1 - y } else { y })?..)?.get(..w * bytes)?; out.extend(row.chunks_exact(bytes).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0]))); }
    Some((w, out))
}

/// By libwebp, when this PC has it.
fn webp(d: &[u8]) -> Option<(usize, Vec<u32>)> {
    type Decode = unsafe extern "C" fn(*const u8, usize, *mut i32, *mut i32) -> *mut u8;
    type Free = unsafe extern "C" fn(*mut u8);
    static WEBP: OnceLock<Option<(Decode, Free)>> = OnceLock::new();
    let (decode, free) = (*WEBP.get_or_init(|| unsafe {
        let l = library(&[c"libwebp.so.7", c"libwebp.so.6", c"libwebp.so"]);
        if l.is_null() { return None; }
        let (a, b) = (symbol(l, c"WebPDecodeBGRA"), symbol(l, c"WebPFree"));
        (!a.is_null() && !b.is_null()).then(|| (std::mem::transmute::<Ptr, Decode>(a), std::mem::transmute::<Ptr, Free>(b)))
    }))?;
    unsafe {
        let (mut w, mut h) = (0, 0);
        let at = decode(d.as_ptr(), d.len(), &mut w, &mut h);
        if at.is_null() { return None; }
        let out = room(w as usize, h as usize).map(|n| std::slice::from_raw_parts(at, n * 4).chunks_exact(4).map(|c| dim([c[2], c[1], c[0]], c[3] as u32)).collect());
        free(at);
        out.map(|o| (w as usize, o))
    }
}

// ---- JPEG: the usual kind and the one that comes little by little (progressive), eight bits, by Huffman codes ----

/// Order in which the parts of a block come.
const ORDER: [u8; 64] = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];
/// For each length: the first code, one past the last, and where their values start.
#[derive(Clone, Default)]
struct Codes { of: [(i32, i32, usize); 17], values: Vec<u8> }
struct Plane { id: u8, h: usize, v: usize, table: usize, /** Blocks in a line and in all, with those that fill the last squares. */ wide: usize, blocks: Vec<[i16; 64]>, dc: usize, ac: usize, last: i32 }
struct Bits<'a> { d: &'a [u8], at: usize, now: u32, n: u32 }
impl Bits<'_> {
    /// Past the end or before a mark: zeros.
    fn bit(&mut self) -> i32 {
        if self.n == 0 {
            let b = match self.d.get(self.at..) { Some([0xFF, 0, ..]) => { self.at += 2; 0xFF } Some([0xFF, ..]) | Some([]) | None => 0, Some([b, ..]) => { self.at += 1; *b } };
            (self.now, self.n) = (b as u32, 8);
        }
        self.n -= 1;
        (self.now >> self.n & 1) as i32
    }
    fn take(&mut self, n: u32) -> i32 { (0..n).fold(0, |v, _| v << 1 | self.bit()) }
    /// A number written on `n` bits, those that start with 0 being under zero.
    fn signed(&mut self, n: u32) -> i32 { if n == 0 { return 0; } let v = self.take(n); if v < 1 << (n - 1) { v - (1 << n) + 1 } else { v } }
    fn code(&mut self, c: &Codes) -> Option<u8> {
        let mut v = 0;
        for &(first, end, at) in &c.of[1..] { v = v << 1 | self.bit(); if v < end { return c.values.get(at + (v - first) as usize).copied(); } }
        None
    }
}
/// What a pass over the picture brings: which parts, and which bit of them.
#[derive(Clone, Copy)]
struct Scan { from: usize, to: usize, high: u32, low: u32 }
fn block(b: &mut Bits, s: Scan, dc: &Codes, ac: &Codes, last: &mut i32, run: &mut u32, o: &mut [i16; 64]) -> Option<()> {
    let mut k = s.from;
    if k == 0 {
        if s.high == 0 { let n = b.code(dc)?; if n > 15 { return None; } *last = last.wrapping_add(b.signed(n as u32)); o[0] = (*last << s.low) as i16; } else if b.bit() != 0 { o[0] |= 1 << s.low; }
        k = 1;
    }
    if s.to == 0 { return Some(()); }
    if s.high == 0 {
        if *run > 0 { *run -= 1; return Some(()); }
        while k <= s.to {
            let c = b.code(ac)?;
            let (zeros, n) = ((c >> 4) as usize, c as u32 & 15);
            if n == 0 { if zeros == 15 { k += 16; continue; } *run = (1 << zeros) - 1 + b.take(zeros as u32) as u32; break; }
            k += zeros;
            if k > 63 { return None; }
            o[ORDER[k] as usize] = (b.signed(n) << s.low) as i16;
            k += 1;
        }
        return Some(());
    }
    // One more bit for what is known already, and new ones between.
    let more = 1i16 << s.low;
    let refine = |b: &mut Bits, v: &mut i16| if b.bit() != 0 && *v & more == 0 { *v += if *v > 0 { more } else { -more }; };
    if *run == 0 {
        while k <= s.to {
            let c = b.code(ac)?;
            let (mut zeros, n) = (c >> 4, c & 15);
            let mut new = 0;
            if n == 0 { if zeros < 15 { *run = (1 << zeros) + b.take(zeros as u32) as u32; break; } } else { new = if b.bit() != 0 { more } else { -more }; }
            while k <= s.to {
                let v = &mut o[ORDER[k] as usize];
                k += 1;
                if *v != 0 { refine(b, v); } else if zeros == 0 { *v = new; break; } else { zeros -= 1; }
            }
        }
    }
    if *run > 0 { while k <= s.to { let v = &mut o[ORDER[k] as usize]; if *v != 0 { refine(b, v); } k += 1; } *run -= 1; }
    Some(())
}
/// The dots of a block, from its waves.
fn dots(o: &[i16; 64], table: &[u16; 64], waves: &[[f32; 8]; 8]) -> [u8; 64] {
    let (mut half, mut out) = ([0f32; 64], [0; 64]);
    for v in 0..8 { for u in 0..8 { let c = o[v * 8 + u]; if c != 0 { let c = c as f32 * table[v * 8 + u] as f32; for x in 0..8 { half[v * 8 + x] += c * waves[u][x]; } } } }
    for y in 0..8 { for x in 0..8 { let s: f32 = (0..8).map(|v| half[v * 8 + x] * waves[v][y]).sum(); out[y * 8 + x] = (s + 128.5) as u8; } }
    out
}
fn jpeg(d: &[u8]) -> Option<(usize, Vec<u32>)> {
    let (mut tables, mut codes) = ([[1u16; 64]; 4], vec![Codes::default(); 8]);
    let (mut planes, mut size, mut most, mut gradual, mut every, mut plain): (Vec<Plane>, _, _, _, usize, _) = (vec![], (0, 0), (1, 1), false, 0, false);
    let mut at = 2;
    loop {
        while *d.get(at)? != 0xFF { at += 1; }
        while *d.get(at)? == 0xFF { at += 1; }
        let mark = d[at];
        at += 1;
        if matches!(mark, 0 | 1 | 0xD0..=0xD8) { continue; }
        if mark == 0xD9 { break; }
        let n = u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as usize;
        let mut body = d.get(at + 2..at + n.max(2))?;
        at += n.max(2);
        match mark {
            0xDB => while let [kind, rest @ ..] = body {
                let wide = (kind >> 4 != 0) as usize + 1;
                let t = tables.get_mut(*kind as usize & 15)?;
                for (k, v) in rest.get(..64 * wide)?.chunks_exact(wide).enumerate() { t[ORDER[k] as usize] = v.iter().fold(0, |s, &b| s << 8 | b as u16); }
                body = &rest[64 * wide..];
            },
            0xC4 => while let [kind, rest @ ..] = body {
                let counts = rest.get(..16)?;
                let c = codes.get_mut((*kind as usize & 3) + (*kind as usize >> 4 & 1) * 4)?;
                let (mut code, mut sum) = (0i32, 0);
                for (k, &n) in counts.iter().enumerate() { c.of[k + 1] = (code, code + n as i32, sum); sum += n as usize; code = (code + n as i32) << 1; }
                c.values = rest.get(16..16 + sum)?.to_vec();
                body = &rest[16 + sum..];
            },
            0xDD => every = u16::from_be_bytes(body.get(..2)?.try_into().ok()?) as usize,
            // Adobe: colours that are not transformed.
            0xEE => plain = body.starts_with(b"Adobe") && body.get(11) == Some(&0),
            0xC0..=0xC2 => {
                if !planes.is_empty() { return None; }
                gradual = mark == 0xC2;
                let &[8, h1, h0, w1, w0, n, ref rest @ ..] = body else { return None };
                size = (u16::from_be_bytes([w1, w0]) as usize, u16::from_be_bytes([h1, h0]) as usize);
                room(size.0, size.1)?;
                if !matches!(n, 1 | 3) { return None; }
                let all = rest.get(..n as usize * 3)?.chunks_exact(3).map(|c| (c[0], c[1] as usize >> 4, c[1] as usize & 15, c[2] as usize & 3)).collect::<Vec<_>>();
                if all.iter().any(|c| !(1..=4).contains(&c.1) || !(1..=4).contains(&c.2)) { return None; }
                most = (all.iter().map(|c| c.1).max()?, all.iter().map(|c| c.2).max()?);
                let (mw, mh) = (size.0.div_ceil(8 * most.0), size.1.div_ceil(8 * most.1));
                planes = all.into_iter().map(|(id, h, v, table)| Plane { id, h, v, table, wide: mw * h, blocks: vec![[0; 64]; mw * h * mh * v], dc: 0, ac: 0, last: 0 }).collect();
            }
            0xC3 | 0xC5..=0xCF => return None,
            0xDA => {
                let n = *body.first()? as usize;
                let mut mine = vec![];
                for c in body.get(1..1 + n * 2)?.chunks_exact(2) { let k = planes.iter().position(|p| p.id == c[0])?; (planes[k].dc, planes[k].ac) = (c[1] as usize >> 4 & 3, 4 + (c[1] as usize & 3)); mine.push(k); }
                let &[from, to, bits] = body.get(1 + n * 2..4 + n * 2)? else { return None };
                let s = if gradual { Scan { from: from as usize, to: to as usize, high: bits as u32 >> 4, low: bits as u32 & 15 } } else { Scan { from: 0, to: 63, high: 0, low: 0 } };
                if mine.is_empty() || s.to > 63 || s.from > s.to || s.low > 13 || gradual && s.from == 0 && s.to != 0 { return None; }
                // Alone, a plane comes block after block without those that only fill; together, by squares.
                let (w, h) = if let [k] = mine[..] { let p = &planes[k]; ((size.0 * p.h).div_ceil(8 * most.0), (size.1 * p.v).div_ceil(8 * most.1)) } else { (size.0.div_ceil(8 * most.0), size.1.div_ceil(8 * most.1)) };
                let (mut b, mut run) = (Bits { d, at, now: 0, n: 0 }, 0);
                for p in &mut planes { p.last = 0; }
                for i in 0..w * h {
                    if every > 0 && i > 0 && i % every == 0 {
                        // A mark, from which all starts again.
                        while !matches!(d.get(b.at..), Some([0xFF, 0xD0..=0xD7, ..]) | Some([] | [_]) | None) { b.at += 1; }
                        (b.at, b.n, run) = (b.at + 2, 0, 0);
                        for p in &mut planes { p.last = 0; }
                    }
                    for &k in &mine {
                        let p = &mut planes[k];
                        let (bw, bh) = if mine.len() == 1 { (1, 1) } else { (p.h, p.v) };
                        for y in 0..bh { for x in 0..bw { let o = (i / w * bh + y) * p.wide + i % w * bw + x; block(&mut b, s, &codes[p.dc], &codes[p.ac], &mut p.last, &mut run, p.blocks.get_mut(o)?)?; } }
                    }
                }
                at = b.at;
            }
            _ => {}
        }
        // Cut short: what is there is shown.
        if at >= d.len() { break; }
    }
    if planes.is_empty() { return None; }
    let waves: [[f32; 8]; 8] = std::array::from_fn(|u| std::array::from_fn(|x| ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos() * if u == 0 { 0.125f32.sqrt() } else { 0.5 }));
    let sheets: Vec<Vec<u8>> = planes.iter().map(|p| {
        let line = p.wide * 8;
        let mut s = vec![0; p.blocks.len() * 64];
        for (k, b) in p.blocks.iter().enumerate() { let (x, y) = (k % p.wide * 8, k / p.wide * 8); for (r, d) in dots(b, &tables[p.table], &waves).chunks_exact(8).enumerate() { s[(y + r) * line + x..][..8].copy_from_slice(d); } }
        s
    }).collect();
    let mut out = Vec::with_capacity(size.0 * size.1);
    for y in 0..size.1 {
        for x in 0..size.0 {
            // Colours have fewer dots than light: mixed between their middles.
            let part = |k: usize| {
                let (p, s) = (&planes[k], &sheets[k]);
                let line = p.wide * 8;
                if (p.h, p.v) == most { return s[y * line + x] as f32; }
                let place = |v: usize, own: usize, all: usize, end: usize| { let q = ((v as f32 + 0.5) * own as f32 / all as f32 - 0.5).max(0.0); let i = (q as usize).min(end); (i, (i + 1).min(end), q - i as f32) };
                let (x0, x1, fx) = place(x, p.h, most.0, (size.0 * p.h).div_ceil(most.0) - 1);
                let (y0, y1, fy) = place(y, p.v, most.1, (size.1 * p.v).div_ceil(most.1) - 1);
                let at = |x: usize, y: usize| s[y * line + x] as f32;
                (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
            };
            let l = part(0);
            let [r, g, b] = if planes.len() == 1 { [l; 3] } else { let (b, r) = (part(1), part(2)); if plain { [l, b, r] } else { let (b, r) = (b - 128.0, r - 128.0); [l + 1.402 * r, l - 0.344_136 * b - 0.714_136 * r, l + 1.772 * b] } };
            out.push(((r + 0.5) as u8 as u32) << 16 | ((g + 0.5) as u8 as u32) << 8 | (b + 0.5) as u8 as u32);
        }
    }
    Some((size.0, out))
}

#[test]
fn pictures_are_read() {
    // Two dots, red then half clear green, not packed.
    let z = [&[0x78, 1, 1, 9, 0, 0xF6, 0xFF][..], &[0, 255, 0, 0, 255, 0, 255, 0, 128], &[0; 4]].concat();
    let mut d = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, body) in [(&b"IHDR"[..], vec![0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0]), (b"IDAT", z), (b"IEND", vec![])] { d.extend((body.len() as u32).to_be_bytes()); d.extend(name); d.extend(&body); d.extend([0; 4]); }
    assert_eq!(read(&d), Some((2, vec![0xFF0000, 0x008000])));
    // Two dots, red then blue.
    let mut d = b"BM".to_vec();
    for v in [62u32, 0, 54, 40, 2, 1, 1 | 24 << 16, 0, 8, 0, 0, 0, 0] { d.extend(v.to_le_bytes()); }
    d.extend([0, 0, 255, 255, 0, 0, 0, 0]);
    assert_eq!(read(&d), Some((2, vec![0xFF0000, 0x0000FF])));
    assert_eq!(read(b"<html>"), None);
}
/// The same picture, a slope of colours with a disc, by another program: the usual kind, then little by little.
#[test]
fn photographs_are_read() {
    for d in [&include_bytes!("essai.jpg")[..], include_bytes!("essai-progressif.jpg")] {
        let (w, dots) = read(d).unwrap();
        assert_eq!((w, dots.len()), (61, 61 * 45));
        let wanted = |x: usize, y: usize| if x.abs_diff(30).pow(2) + y.abs_diff(22).pow(2) < 100 { [240, 200, 20] } else { [x * 4, y * 5, 128] };
        let far: usize = (0..61 * 45).map(|k| { let (c, o) = (wanted(k % 61, k / 61), dots[k]); (0..3).map(|p| (o as usize >> (16 - 8 * p) & 255).abs_diff(c[p])).sum::<usize>() }).sum();
        assert!(far < 61 * 45 * 3 * 6, "{far}");
        // Damaged, no crash.
        for n in (0..d.len()).step_by(37) { read(&d[..n]); let mut b = d.to_vec(); b[n] ^= 0x5A; read(&b); }
    }
}
