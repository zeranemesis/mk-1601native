//! PNG pictures of the achievements. They come from a server: anything odd gives `None`, never a crash.
use crate::zip::inflate;

/// Width, height, and colours; what is clear shows black.
pub fn read(d: &[u8]) -> Option<(usize, usize, Vec<u32>)> {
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
    let &[bits, kind, _, _, 0] = head.get(8..13)? else { return None };
    let parts = match kind { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
    if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) || !matches!(bits, 1 | 2 | 4 | 8) || bits < 8 && parts > 1 { return None; }
    let line = (w * parts * bits as usize).div_ceil(8);
    let mut raw = inflate(packed.get(2..)?, (line + 1) * h)?;
    let mut out = Vec::with_capacity(w * h);
    let mut above = vec![0; line];
    for row in raw.chunks_exact_mut(line + 1) {
        let (how, row) = row.split_first_mut()?;
        for i in 0..line {
            let a = if i < parts { 0 } else { row[i - parts] } as i32;
            let (b, c) = (above[i] as i32, if i < parts { 0 } else { above[i - parts] } as i32);
            let guess = match how {
                0 => 0, 1 => a, 2 => b, 3 => (a + b) / 2,
                4 => { let (p, q, r) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs()); if p <= q && p <= r { a } else if q <= r { b } else { c } }
                _ => return None,
            };
            row[i] = row[i].wrapping_add(guess as u8);
        }
        above.copy_from_slice(row);
        for x in 0..w {
            let at = |k: usize| row[x * parts + k] as u32;
            let v = if bits == 8 { at(0) } else { let k = x * bits as usize; (row[k / 8] >> (8 - bits as usize - k % 8)) as u32 & ((1 << bits) - 1) };
            let (rgb, a) = match kind {
                0 => ([v * 255 / ((1 << bits) - 1); 3], 255),
                2 => ([v, at(1), at(2)], 255),
                3 => { let c = colors.get(v as usize * 3..v as usize * 3 + 3)?; ([c[0] as u32, c[1] as u32, c[2] as u32], clear.get(v as usize).map_or(255, |&a| a as u32)) }
                4 => ([v; 3], at(1)),
                _ => ([v, at(1), at(2)], at(3)),
            };
            out.push(rgb.iter().fold(0, |s, c| s << 8 | c * a / 255));
        }
    }
    Some((w, h, out))
}

/// A picture `wide` dots across, as a file. Only what repeats the row above or the dot before is made shorter: pictures of games are full of it.
pub fn write(dots: &[u32], wide: usize) -> Vec<u8> {
    let (stride, high) = (wide * 3 + 1, dots.len() / wide.max(1));
    let raw: Vec<u8> = dots.chunks_exact(wide).flat_map(|r| std::iter::once(0).chain(r.iter().flat_map(|d| [(d >> 16) as u8, (d >> 8) as u8, *d as u8]))).collect();
    // One block with the codes that everyone knows.
    let (mut out, mut hold, mut n) = (vec![0x78, 1], 0u64, 0);
    let mut put = |out: &mut Vec<u8>, v: u32, bits: u32| { hold |= (v as u64) << n; n += bits; while n >= 8 { out.push(hold as u8); hold >>= 8; n -= 8; } };
    // Codes go with their first bit first.
    let turned = |v: u32, bits: u32| v.reverse_bits() >> (32 - bits);
    let symbol = |s: u32| match s { 0..=143 => (turned(0x30 + s, 8), 8), 144..=255 => (turned(0x190 + s - 144, 9), 9), 256..=279 => (turned(s - 256, 7), 7), _ => (turned(0xC0 + s - 280, 8), 8) };
    put(&mut out, 3, 3);
    let mut at = 0;
    while at < raw.len() {
        let like = |far: usize| if far > at || far > 32768 { 0 } else { raw[at..].iter().zip(&raw[at - far..]).take(258).take_while(|(a, b)| a == b).count() };
        let (len, far) = [3, stride].map(|f| (like(f), f)).into_iter().max().unwrap();
        if len < 8 { let (v, b) = symbol(raw[at] as u32); put(&mut out, v, b); at += 1; continue; }
        // Lengths from 3, distances from 1: a code for each range, then where in it.
        let (l, d) = (len as u32 - 3, far as u32 - 1);
        let (code, more, bits) = if len == 258 { (285, 0, 0) } else if l < 8 { (257 + l, 0, 0) } else { let e = 31 - l.leading_zeros() - 2; (257 + 4 * e + (l >> e), l & (1 << e) - 1, e) };
        let (v, b) = symbol(code);
        put(&mut out, v, b); put(&mut out, more, bits);
        let (code, more, bits) = if d < 4 { (d, 0, 0) } else { let e = 31 - d.leading_zeros() - 1; (2 * e + (d >> e), d & (1 << e) - 1, e) };
        put(&mut out, turned(code, 5), 5); put(&mut out, more, bits);
        at += len;
    }
    let (v, b) = symbol(256);
    put(&mut out, v, b); put(&mut out, 0, 7);
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| { let a = (a + v as u32) % 65521; (a, (b + a) % 65521) });
    out.extend((b << 16 | a).to_be_bytes());
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut piece = |kind: &[u8], body: &[u8]| {
        file.extend((body.len() as u32).to_be_bytes());
        let from = file.len();
        file.extend(kind); file.extend(body);
        let sum = !file[from..].iter().fold(!0u32, |c, &b| (0..8).fold(c ^ b as u32, |c, _| c >> 1 ^ if c & 1 != 0 { 0xEDB8_8320 } else { 0 }));
        file.extend(sum.to_be_bytes());
    };
    let head: Vec<u8> = [(wide as u32).to_be_bytes(), (high as u32).to_be_bytes()].concat().into_iter().chain([8, 2, 0, 0, 0]).collect();
    piece(b"IHDR", &head); piece(b"IDAT", &out); piece(b"IEND", &[]);
    file
}

#[test]
fn pictures_are_read() {
    // Two dots, red then half clear green, not packed.
    let raw = [0, 255, 0, 0, 255, 0, 255, 0, 128];
    let z = [&[0x78, 1, 1, 9, 0, 0xF6, 0xFF][..], &raw, &[0; 4]].concat();
    let mut d = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, body) in [(b"IHDR", vec![0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0]), (b"IDAT", z), (b"IEND", vec![])] { d.extend((body.len() as u32).to_be_bytes()); d.extend(name); d.extend(body); d.extend([0; 4]); }
    assert_eq!(read(&d), Some((2, 1, vec![0xFF0000, 0x008000])));
    for n in 0..d.len() - 12 { assert_eq!(read(&d[..n]), None); }
}

#[test]
fn a_picture_comes_back() {
    let dots: Vec<u32> = (0..400 * 90).map(|k| if k / 400 % 3 == 0 { (k as u32).wrapping_mul(0x9E3779B1) >> 8 } else if k % 400 < 200 { 0x123456 } else { (k % 7) as u32 * 0x10203 }).collect();
    let file = write(&dots, 400);
    assert!(read(&file) == Some((400, 90, dots)) && file.len() < 90000, "{}", file.len());
}
