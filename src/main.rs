//! mk-1601native: Mega Drive games turned into native code in memory, then run. No emulated processor, nothing of a game on the disk.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(function_casts_as_integer)]
mod art; mod asm; mod cart; mod cheats; mod console; mod crash; mod delta; mod filter; mod jit; mod lang; mod late; mod m68k; mod md; mod mods; mod net; mod png; mod heart; mod master;
mod ports; mod ra; mod sound; mod svp; mod ui; mod vdp; mod win; mod font; mod menu; mod pause; mod z80; mod zip;
#[cfg(windows)] mod audio;
#[cfg(not(windows))] use linux::short as audio;
#[cfg(not(windows))] #[allow(dead_code)] mod linux;
#[cfg_attr(not(windows), path = "gpu_linux.rs")] mod gpu;

/// Year, month, day, day of the week, hours, minutes, seconds.
pub fn local_time() -> (u64, u64, u64, u64, u64, u64, u64) {
    #[cfg_attr(windows, link(name = "kernel32"))]
    extern "system" { fn GetLocalTime(t: *mut [u16; 8]); }
    let mut t = [0; 8];
    unsafe { GetLocalTime(&mut t); }
    let [y, mo, w, d, h, mi, s, _] = t.map(|v| v as u64);
    (y, mo, d, w, h, mi, s)
}
/// Windows would run a program it finds unimportant on its slowest cores, or stretch its waits.
fn full_speed() {
    #[cfg_attr(windows, link(name = "kernel32"))]
    extern "system" { fn GetCurrentProcess() -> isize; fn SetProcessInformation(p: isize, what: i32, d: *const [u32; 3], size: u32) -> i32; }
    // Power throttling: version 1, speed and timers under control, both off.
    unsafe { SetProcessInformation(GetCurrentProcess(), 4, &[1, 5, 0], 12); }
}

/// Plays a game without a window: its speed, and four moments side by side in a picture.
fn bench(rom: &str, n: u32, out: &str) {
    let t = std::time::Instant::now();
    let mut c = win::open(&zip::Entry::from(std::path::Path::new(rom)), std::env::var("REGION").map_or(0, |v| v.parse().unwrap())).expect("jeu");
    if std::env::var_os("STEP").is_some() { c.step = true; }
    let load = t.elapsed();
    let t = std::time::Instant::now();
    let (mut shots, mut loud, mut sum) = (vec![], 0u64, 0xCBF2_9CE4_8422_2325u64);
    // PLAY: "from-to:buttons ..." in hexadecimal for the buttons, then "@1" to "@3" for the other players, "@4" for the mouse.
    let script: Option<Vec<(u32, u32, u16, usize)>> = std::env::var("PLAY").ok().map(|v| v.split_whitespace().map(|p| { let (t, k) = p.split_once(':').unwrap(); let (a, b) = t.split_once('-').unwrap(); let (k, who) = k.split_once('@').unwrap_or((k, "0")); (a.parse().unwrap(), b.parse().unwrap(), u16::from_str_radix(k, 16).unwrap(), who.parse().unwrap()) }).collect());
    // FRAMES: a file for one picture out of 20, dot by dot, to compare with another program.
    let mut frames = std::env::var_os("FRAMES").map(|p| std::io::BufWriter::new(std::fs::File::create(p).expect("images")));
    if std::env::var_os("ALL").is_some() { c.screen.all = true; }
    if std::env::var_os("THREE").is_some() { c.six = false; }
    if let Ok(v) = std::env::var("CODES") { c.cheat(cheats::Cheats::read(&v.replace(' ', "\n"))); }
    // PLUG, PORT, then MOVE each picture or AIM, "x,y".
    let plug = match std::env::var("PLUG").as_deref() { Ok("four") => ports::Plug::Four, Ok("auto") => ports::device(&c.rom), Ok("mouse") => ports::Plug::Mouse, _ => ports::Plug::Pads };
    if let Ok(v) = std::env::var("PORT") { c.at = v.parse().unwrap(); }
    let pair = |name: &str| std::env::var(name).ok().map(|v| { let (x, y) = v.split_once(',').unwrap(); (x.parse().unwrap(), y.parse().unwrap()) });
    // CRASH: stops at this picture, to try the report.
    let crash = std::env::var("CRASH").ok().and_then(|v| v.parse().ok());
    crash::playing(&std::path::Path::new(rom).file_stem().unwrap_or_default().to_string_lossy(), Some(&mut c));
    for f in 0..n {
        if crash == Some(f) { unsafe { std::ptr::null_mut::<u32>().wrapping_add(f as usize).write_volatile(1); } }
        if let Some(l) = &script {
            let k: [u16; 5] = std::array::from_fn(|n| l.iter().filter(|p| p.3 == n && (p.0..p.1).contains(&f)).fold(0, |k, p| k | p.2));
            c.point(plug, ports::Pointer { by: pair("MOVE").unwrap_or_default(), on: pair("AIM"), buttons: k[4] as u8 });
            c.play([k[0], k[1], k[2], k[3]], false);
        }
        else { c.play([if f % 128 < 6 { md::START } else if f % 64 == 40 { md::A } else if f % 64 == 50 { md::C } else { 0 }, 0, 0, 0], false); }
        loud += c.pcm.iter().map(|s| s[0].unsigned_abs() as u64).sum::<u64>();
        for b in c.mem[..0x1_0000].chunks_exact(8) { sum = (sum ^ u64::from_le_bytes(b.try_into().unwrap())).wrapping_mul(0x100_0000_01B3).rotate_left(5); }
        if let (Some(o), 19) = (&mut frames, f % 20) {
            use std::io::Write;
            let s = c.screen.source();
            for v in [s.w as u32, s.h as u32, f].into_iter().chain((0..s.h).flat_map(|y| { let s = &s; (0..s.w).map(move |x| s.small(x, y, s.w, s.h)) })) { o.write_all(&v.to_le_bytes()).unwrap(); }
        }
        if (f + 1) % (n / 4).max(1) == 0 { let s = c.screen.source(); shots.push((0..240).map(|y| (0..320).map(|x| s.small(x, y, 320, 240)).collect::<Vec<_>>()).collect::<Vec<_>>()); }
    }
    if let Some(p) = std::env::var_os("MEMORY") { std::fs::write(p, &c.mem[..0x1_0000]).expect("memoire"); }
    let looks = shots.iter().map(|s| s.iter().flatten().collect::<std::collections::HashSet<_>>().len().to_string()).collect::<Vec<_>>().join("/");
    let region = c.read8(0xA1_0001) & 0xC0;
    println!("chargement {load:?}, {:.0} images/s, {} blocs d'avance, son {}, pc {:06X}, somme {sum:016X}, couleurs {looks}, faute {} {:06X} x{}, blocs {}, region {:02X}", n as f64 / t.elapsed().as_secs_f64(), c.ahead, loud / n as u64 / 800, c.cpu.key & 0xFF_FFFF, c.fault.0, c.fault.1, c.fault.2, c.blocks(), region);
    let (w, h) = (320 * shots.len(), 240);
    let mut o = b"BM".to_vec();
    for v in [54 + (w * h * 4) as u32, 0, 54, 40, w as u32, h as u32, 1 | 32 << 16, 0, (w * h * 4) as u32, 0, 0, 0, 0] { o.extend(v.to_le_bytes()); }
    for y in (0..h).rev() { for s in &shots { for d in &s[y] { o.extend(d.to_le_bytes()); } } }
    std::fs::write(out, o).expect("image");
}

fn main() {
    #[cfg(not(windows))]
    linux::start();
    full_speed();
    crash::watch(win::crash_path());
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--bench", rom, n, out] => bench(rom, n.parse().expect("nombre d'images"), out),
        ["--window", rom, n, ref rest @ ..] => win::measure(std::path::Path::new(rom), n.parse().unwrap_or(600), rest.first().and_then(|f| f.parse().ok()), rest.contains(&"sync"), rest.contains(&"tot"), rest.contains(&"fixe")),
        // More than a path: spaces not quoted by whoever starts us.
        [] => win::launcher(None),
        _ => win::direct(std::path::Path::new(&args.join(" "))),
    }
}
