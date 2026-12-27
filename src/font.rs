//! Smooth letters: the Segoe UI of Windows, read where it is, or the Inter kept in the program when it is not there.
//! The same file in nes-recomp, snes-recomp, mk-1601native and segamark3native.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face { Regular, Bold }
/// How much of each dot a letter or a drawing covers, out of 255; `left` and `top`: from the pen, at the top of the line.
#[derive(Default)]
pub struct Mask { pub left: i32, pub top: i32, pub w: usize, pub cover: Vec<u8>, /** To the next letter, in dots. */ pub step: f32 }

type Points = Vec<Vec<(f32, f32, bool)>>;
/// A TrueType file. Anything out of place in it gives no letter, never a crash.
struct Font { d: Vec<u8>, glyf: usize, loca: usize, long: bool, hmtx: usize, wide: usize, map: usize, /** Over the line, and from the top to the bottom. */ rise: f32, tall: f32 }
impl Font {
    fn u16(&self, at: usize) -> Option<usize> { Some(u16::from_be_bytes(self.d.get(at..at + 2)?.try_into().ok()?) as usize) }
    fn i16(&self, at: usize) -> Option<f32> { Some(self.u16(at)? as u16 as i16 as f32) }
    fn u32(&self, at: usize) -> Option<usize> { Some(u32::from_be_bytes(self.d.get(at..at + 4)?.try_into().ok()?) as usize) }
    fn new(d: Vec<u8>) -> Option<Font> {
        let mut f = Font { d, glyf: 0, loca: 0, long: false, hmtx: 0, wide: 0, map: 0, rise: 0.0, tall: 0.0 };
        let table = |f: &Font, name: &[u8; 4]| (0..f.u16(4)?).map(|k| 12 + 16 * k).find(|&k| f.d.get(k..k + 4) == Some(name)).and_then(|k| f.u32(k + 8));
        let (head, hhea, cmap) = (table(&f, b"head")?, table(&f, b"hhea")?, table(&f, b"cmap")?);
        (f.glyf, f.loca, f.hmtx) = (table(&f, b"glyf")?, table(&f, b"loca")?, table(&f, b"hmtx")?);
        (f.long, f.wide) = (f.u16(head + 50)? != 0, f.u16(hhea + 34)?);
        (f.rise, f.tall) = (f.i16(hhea + 4)?, f.i16(hhea + 4)? - f.i16(hhea + 6)?);
        // The table of the usual characters.
        f.map = (0..f.u16(cmap + 2)?).filter_map(|k| Some(cmap + f.u32(cmap + 4 + 8 * k + 4)?)).find(|&t| f.u16(t) == Some(4))?;
        (f.tall > 0.0 && f.wide > 0 && f.glyph('A')? != 0).then_some(f)
    }
    fn glyph(&self, c: char) -> Option<usize> {
        let (c, m) = (c as usize, self.map);
        let n = self.u16(m + 6)? / 2;
        let k = (0..n).find(|k| self.u16(m + 14 + 2 * k).is_some_and(|end| end >= c))?;
        let (from, delta, at) = (self.u16(m + 16 + 2 * n + 2 * k)?, self.u16(m + 16 + 4 * n + 2 * k)?, m + 16 + 6 * n + 2 * k);
        if from > c { return Some(0); }
        Some(match self.u16(at)? { 0 => c + delta & 0xFFFF, o => match self.u16(at + o + 2 * (c - from))? { 0 => 0, g => g + delta & 0xFFFF } })
    }
    fn step(&self, g: usize) -> f32 { self.u16(self.hmtx + 4 * g.min(self.wide - 1)).unwrap_or(0) as f32 }
    /// The curves of a letter; those with an accent are made of two.
    fn shape(&self, g: usize, deep: u32, out: &mut Points) -> Option<()> {
        let place = |g: usize| if self.long { self.u32(self.loca + 4 * g) } else { Some(self.u16(self.loca + 2 * g)? * 2) };
        let (at, end) = (self.glyf + place(g)?, self.glyf + place(g + 1)?);
        if end <= at || deep > 4 { return Some(()); }
        let n = self.i16(at)?;
        if n < 0.0 {
            let mut p = at + 10;
            loop {
                let (flags, part) = (self.u16(p)?, self.u16(p + 2)?);
                p += 4;
                let small = |p: usize| Some(*self.d.get(p)? as i8 as f32);
                let (dx, dy) = if flags & 1 != 0 { p += 4; (self.i16(p - 4)?, self.i16(p - 2)?) } else { p += 2; (small(p - 2)?, small(p - 1)?) };
                let mut m = [1.0, 0.0, 0.0, 1.0];
                let part_of = |p: usize| Some(self.i16(p)? / 16384.0);
                if flags & 8 != 0 { m[0] = part_of(p)?; m[3] = m[0]; p += 2; }
                else if flags & 0x40 != 0 { (m[0], m[3]) = (part_of(p)?, part_of(p + 2)?); p += 4; }
                else if flags & 0x80 != 0 { for (k, m) in m.iter_mut().enumerate() { *m = part_of(p + 2 * k)?; } p += 8; }
                let first = out.len();
                self.shape(part, deep + 1, out)?;
                let (dx, dy) = if flags & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
                for q in out[first..].iter_mut().flatten() { (q.0, q.1) = (q.0 * m[0] + q.1 * m[2] + dx, q.0 * m[1] + q.1 * m[3] + dy); }
                if flags & 0x20 == 0 { return Some(()); }
            }
        }
        let n = n as usize;
        let ends: Vec<usize> = (0..n).map(|k| self.u16(at + 10 + 2 * k)).collect::<Option<_>>()?;
        let count = ends.last()? + 1;
        let mut p = at + 12 + 2 * n + self.u16(at + 10 + 2 * n)?;
        let mut flags = Vec::with_capacity(count);
        while flags.len() < count {
            let f = *self.d.get(p)?;
            p += 1;
            flags.push(f);
            if f & 8 != 0 { for _ in 0..*self.d.get(p)? { flags.push(f); } p += 1; }
        }
        let mut read = |short: u8, same: u8| {
            let mut v = 0.0;
            flags[..count].iter().map(|f| {
                if f & short != 0 { v += *self.d.get(p)? as f32 * if f & same != 0 { 1.0 } else { -1.0 }; p += 1; }
                else if f & same == 0 { v += self.i16(p)?; p += 2; }
                Some(v)
            }).collect::<Option<Vec<f32>>>()
        };
        let (x, y) = (read(2, 16)?, read(4, 32)?);
        let mut from = 0;
        for e in ends { if e >= from && e < count { out.push((from..=e).map(|k| (x[k], y[k], flags[k] & 1 != 0)).collect()); from = e + 1; } }
        Some(())
    }
    /// `size`: dots from the top of a line to its bottom.
    fn letter(&self, c: char, size: f32) -> Mask {
        let g = self.glyph(c).filter(|&g| g != 0).or(self.glyph('?')).unwrap_or(0);
        let k = size / self.tall;
        let mut curves = vec![];
        if self.shape(g, 0, &mut curves).is_none() { curves.clear(); }
        let mut lines = vec![];
        for c in curves.iter().filter(|c| c.len() > 1) {
            let at = |i: usize| { let p = c[i % c.len()]; (p.0 * k, (self.rise - p.1) * k, p.2) };
            let half = |a: (f32, f32, bool), b: (f32, f32, bool)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            // Between two points off the curve, one in the middle is on it.
            let start = if at(0).2 { (at(0).0, at(0).1) } else { half(at(0), at(c.len() - 1)) };
            let mut last = start;
            for i in 0..c.len() {
                let p = at(i);
                if p.2 { lines.push([last, (p.0, p.1)]); last = (p.0, p.1); continue; }
                let next = at(i + 1);
                let end = if i + 1 == c.len() { start } else if next.2 { (next.0, next.1) } else { half(p, next) };
                let from = last;
                for s in 1..=6 {
                    let t = s as f32 / 6.0;
                    let q = |a: f32, b: f32, c: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * c;
                    let to = (q(from.0, p.0, end.0), q(from.1, p.1, end.1));
                    lines.push([last, to]);
                    last = to;
                }
            }
            lines.push([last, start]);
        }
        Mask { step: self.step(g) * k, ..filled(&lines) }
    }
}

/// What closed lines surround: each adds the part of the dots on its right that it uncovers.
fn filled(lines: &[[(f32, f32); 2]]) -> Mask {
    let all = || lines.iter().flatten();
    let least = |v: fn(&(f32, f32)) -> f32| all().map(v).fold(f32::MAX, f32::min).floor();
    let most = |v: fn(&(f32, f32)) -> f32| all().map(v).fold(f32::MIN, f32::max).ceil();
    if lines.is_empty() { return Mask::default(); }
    let (l, t) = (least(|p| p.0), least(|p| p.1));
    let (w, h) = ((most(|p| p.0) - l) as usize + 3, (most(|p| p.1) - t) as usize + 1);
    if w > 1000 || h > 1000 { return Mask::default(); }
    let mut sum = vec![0.0f32; w * h];
    for &[a, b] in lines {
        if a.1 == b.1 { continue; }
        let (way, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        let (ax, ay, bx, by) = (a.0 - l, a.1 - t, b.0 - l, b.1 - t);
        let slope = (bx - ax) / (by - ay);
        let mut x = ax;
        for y in ay as usize..(by.ceil() as usize).min(h) {
            let dy = by.min(y as f32 + 1.0) - ay.max(y as f32);
            let next = x + slope * dy;
            let (d, x0, x1) = (dy * way, x.min(next), x.max(next));
            let (first, end) = (x0 as usize, (x1.ceil() as usize).max(x0 as usize + 1).min(w - 1));
            let row = &mut sum[y * w..][..w];
            // The part of the dots up to `v` that the line leaves on its left.
            let area = |v: f32| if x1 - x0 < 1e-4 { (v - x0).clamp(0.0, 1e9) } else if v <= x0 { 0.0 } else if v >= x1 { v - (x0 + x1) / 2.0 } else { (v - x0) * (v - x0) / (2.0 * (x1 - x0)) };
            let mut before = 0.0;
            let mut last = 0.0;
            for (k, s) in row.iter_mut().enumerate().take(end + 1).skip(first) {
                let to = area(k as f32 + 1.0);
                *s += d * (to - before - last);
                (last, before) = (to - before, to);
            }
            if end + 1 < w { row[end + 1] += d * (1.0 - last); }
            x = next;
        }
    }
    let mut cover = vec![0u8; w * h];
    for (row, out) in sum.chunks(w).zip(cover.chunks_mut(w)) { let mut s = 0.0; for (v, o) in row.iter().zip(out) { s += v; *o = (s.abs().min(1.0) * 255.0 + 0.5) as u8; } }
    Mask { left: l as i32, top: t as i32, w, cover, step: 0.0 }
}

fn fonts() -> [Font; 2] {
    // Both or none: they go together. The tests always have the same.
    let read = |n: &str| if cfg!(test) { None } else { Font::new(std::fs::read(std::path::Path::new(&std::env::var_os("WINDIR")?).join("Fonts").join(n)).ok()?) };
    if let (Some(a), Some(b)) = (read("segoeui.ttf"), read("seguisb.ttf")) { return [a, b]; }
    [&include_bytes!("inter-400.ttf")[..], include_bytes!("inter-600.ttf")].map(|d| Font::new(d.to_vec()).unwrap())
}
thread_local! {
    static FONTS: [Font; 2] = fonts();
    static LETTERS: RefCell<HashMap<(Face, char, u32), Rc<Mask>>> = RefCell::default();
}
/// A letter `size` dots high, kept for the next time.
pub fn letter(f: Face, c: char, size: f32) -> Rc<Mask> {
    LETTERS.with_borrow_mut(|l| {
        // The size of the window changed many times.
        if l.len() > 3000 { l.clear(); }
        l.entry((f, c, (size * 16.0) as u32)).or_insert_with(|| Rc::new(FONTS.with(|s| s[f as usize].letter(c, size)))).clone()
    })
}
pub fn width(f: Face, size: f32, t: &str) -> f32 { t.chars().map(|c| letter(f, c, size).step).sum() }

#[test]
fn letters_are_drawn() {
    for f in [Face::Regular, Face::Bold] {
        for c in ('!'..='~').chain("àâäçéèêëîïôöùûüßñáíóúìòÉÈÀÇÎÔœŒ’…–×·¿¡".chars()) {
            let m = letter(f, c, 40.0);
            let full = m.cover.iter().filter(|&&v| v > 250).count();
            assert!(full > 3 && m.step > 3.0 && m.cover.len() % m.w == 0, "{c} {full}");
            // Nothing leaks out of the letter: the last column is empty.
            assert!(m.cover.chunks(m.w).all(|r| r[m.w - 1] < 3), "{c}");
        }
    }
    assert!(letter(Face::Regular, ' ', 40.0).cover.is_empty() && width(Face::Bold, 20.0, "Reprendre") > width(Face::Regular, 20.0, "Reprendre"));
    // The bar of an l is full, and as wide as it should be.
    let m = letter(Face::Regular, 'l', 100.0);
    let row = &m.cover[m.w * (m.cover.len() / m.w / 2)..][..m.w];
    let wide: u32 = row.iter().map(|&v| v as u32).sum();
    assert!((6 * 255..12 * 255).contains(&wide), "{wide}");
    // Broken files say no.
    let d = include_bytes!("inter-400.ttf");
    for n in (0..d.len()).step_by(97) { if let Some(f) = Font::new(d[..n].to_vec()) { for c in "Aé@".chars() { f.letter(c, 20.0); } } }
    let mut bad = d.to_vec();
    for k in (300..bad.len()).step_by(7) { bad[k] ^= 0x5A; }
    if let Some(f) = Font::new(bad) { for c in ' '..'z' { f.letter(c, 20.0); } }
}
/// The letters of Windows, where there are some.
#[cfg(windows)]
#[test]
fn the_letters_of_windows_are_read() {
    let Some(d) = std::env::var_os("WINDIR") else { return };
    for n in ["segoeui.ttf", "seguisb.ttf"] {
        let Ok(d) = std::fs::read(std::path::Path::new(&d).join("Fonts").join(n)) else { println!("pas de {n} ici"); continue };
        let f = Font::new(d).unwrap();
        // Large, so that even the thin bar of `_` covers whole dots.
        for c in ('!'..='~').chain("éèàçÉ×…".chars()) { let m = f.letter(c, 100.0); assert!(f.glyph(c) != Some(0) && m.step > 3.0 && m.cover.iter().any(|&v| v > 250), "{n} {c}"); }
        println!("{n} lu");
    }
}
