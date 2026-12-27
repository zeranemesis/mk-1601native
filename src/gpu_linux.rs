//! The picture given to the graphics card, on Linux: the same as `gpu.rs`, by OpenGL.
#[allow(dead_code)]
#[path = "gpu.rs"]
mod windows;
use crate::linux::{gl::{Gl, Program, Sheet, To}, Ptr};
use std::time::Instant;
pub use windows::{turns, Judge, Raw};

const PROGRAMS: [&str; 4] = ["dots", "grid", "tube", "over"];
const OVER: usize = 3;

pub struct Gpu { gl: Gl, made: Vec<Program>, /** The picture and what goes over it. */ sheets: [Sheet; 2], /** As in `gpu.rs`: pictures are never handed over here. */ pub flips: bool, /** When the last picture was ready to be shown. */ pub ready: Instant }
impl Gpu {
    /// The size and the way to wait are told again for each picture.
    pub unsafe fn open(window: Ptr, _w: u32, _h: u32, _wait: bool) -> Option<Gpu> {
        let gl = Gl::open(window)?;
        // The processor in place of a card is quicker with the filters of the program.
        let made = if gl.graphics || cfg!(test) { programs(&gl).unwrap_or_default() } else { vec![] };
        Some(Gpu { gl, made, sheets: Default::default(), flips: false, ready: Instant::now() })
    }
    /// Not known here, once `show` waited: the buttons are read at once, as `late.rs` wants it then.
    pub fn tells(&self) -> bool { false }
    pub unsafe fn turn(&self) {}
    /// The card can finish pictures by itself.
    pub fn able(&self) -> bool { self.made.len() == PROGRAMS.len() }
    unsafe fn sheet(&mut self, k: usize, dots: &[u32], wide: usize) -> bool {
        if !self.gl.fit(&mut self.sheets[k], (wide as i32, (dots.len() / wide) as i32), false) { return false; }
        self.gl.write(&self.sheets[k], dots);
        true
    }
    unsafe fn draw(&self, p: &Raw, place: (i32, i32, i32, i32), h: u32) {
        let known = [[p.wide as f32, (p.dots.len() / p.wide) as f32, place.2 as f32, place.3 as f32], [p.cells.0 as f32, p.cells.1 as f32, p.curve as u8 as f32, 0.0], [place.0 as f32, place.1 as f32, h as f32, 0.0]];
        let program = match p.kind { 3 => 1, crate::filter::GLOW => 2, _ => 0 };
        self.gl.black();
        self.gl.pass(&self.made[program], &[&self.sheets[0]], &known, To::Screen(place, h as i32), false);
        if p.over.is_some() { self.gl.pass(&self.made[OVER], &[&self.sheets[1]], &known, To::Screen(place, h as i32), true); }
    }
    /// As `show`, for a picture that the card finishes.
    pub unsafe fn finish(&mut self, p: &Raw, place: (i32, i32, i32, i32), (_, h): (u32, u32), times: u32) -> bool {
        if !self.sheet(0, p.dots, p.wide) { return false; }
        if let Some((dots, wide)) = p.over { if !self.sheet(1, dots, wide) { return false; } }
        for _ in 0..times.max(1) { self.draw(p, place, h); self.gl.show(times > 0); }
        // One picture ahead at most: the pads answer sooner.
        if times > 0 { self.gl.finish(); }
        true
    }
    /// Shows `dots`, `pw` wide, at `place` (left, top, width, height) of a window `h` high, black around it, during `times` turns
    /// of the screen, or at once when that is 0.
    pub unsafe fn show(&mut self, dots: &[u32], pw: usize, place: (i32, i32, i32, i32), (_, h): (u32, u32), times: u32) -> bool {
        if !self.sheet(0, dots, pw) { return false; }
        for _ in 0..times.max(1) { self.gl.black(); self.gl.put(&self.sheets[0], place, h as i32); self.gl.show(times > 0); }
        if times > 0 { self.gl.finish(); }
        true
    }
}
unsafe fn programs(gl: &Gl) -> Option<Vec<Program>> { PROGRAMS.iter().map(|n| gl.program(&include_str!("tube.glsl").replace("PROGRAM(", &format!("{n}(")))).collect() }

/// The card puts the dots where they belong, as bright as they are, and messages over them.
#[test]
fn a_card_makes_the_same_picture() {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() { return eprintln!("pas d'ecran ici"); }
    unsafe {
        let (w, h) = (700usize, 520usize);
        let mut g = Gpu::open(crate::linux::window(w as i32, h as i32), w as u32, h as u32, false).expect("pas d'OpenGL 3.3 ici");
        assert!(g.able());
        // Four corners of different colours, 64 x 48, eight times larger with a band around.
        let dots: Vec<u32> = (0..64 * 48).map(|k| match (k % 64 < 32, k / 64 < 24) { (true, true) => 0xC04020, (false, true) => 0x20C040, (true, false) => 0x4020C0, _ => 0xA0A0A0 }).collect();
        // Clear but for a square at the top left.
        let over: Vec<u32> = (0..512 * 384).map(|k| if k % 512 < 40 && k / 512 < 40 { 0x00FF_FFFF } else { 0xFF00_0000 }).collect();
        let place = (20, 30, 512, 384);
        for kind in [0, 3, crate::filter::GLOW] {
            let raw = Raw { dots: &dots, wide: 64, kind, cells: (64, 48), curve: false, over: Some((&over, 512)) };
            assert!(g.finish(&raw, place, (w as u32, h as u32), 0));
            g.draw(&raw, place, h as u32);
            let mut all = vec![];
            g.gl.read(&g.gl.screen((w as i32, h as i32)), &mut all);
            let at = |x: usize, y: usize| all[(h - 1 - y) * w + x];
            assert_eq!([at(5, 5), at(19, 200), at(600, 200), at(200, 29), at(200, 415)], [0; 5], "{kind}");
            assert_eq!([at(21, 31), at(59, 69)], [0xFFFFFF; 2], "{kind}");
            // Mean of a piece of each corner.
            for (x, y, c) in [(100, 100, 0xC04020u32), (400, 100, 0x20C040), (100, 300, 0x4020C0), (400, 300, 0xA0A0A0)] {
                for s in [0, 8, 16] {
                    let mean = (0..48 * 48).map(|k| (at(x + k % 48, y + k / 48) >> s & 255) as f32).sum::<f32>() / 2304.0;
                    let real = (c >> s & 255) as f32;
                    assert!(if kind == 0 { mean == real } else { (mean - real).abs() < real * 0.35 + 20.0 }, "{kind} {x},{y}: {mean} pour {real}");
                }
            }
        }
    }
}
