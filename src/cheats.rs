//! Cheat codes: Game Genie, `ABCD-EFGH`, or Action Replay, an address and a value, `FFFE12:0009`.
use crate::md::Console;

/// Address, value, and whether it is a word.
type Change = (u32, u16, bool);
#[derive(Clone, PartialEq, Debug)]
pub struct Code { pub text: String, pub on: bool, change: Change }
/// Those of a game, as typed by the player.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Cheats(pub Vec<Code>);

fn genie(t: &str) -> Option<Change> {
    let t = t.replace('-', "");
    let n: Vec<u32> = t.bytes().map(|c| b"ABCDEFGHJKLMNPRSTVWXYZ0123456789".iter().position(|&o| o == c).map(|k| k as u32)).collect::<Option<_>>()?;
    let [a, b, c, d, e, f, g, h] = n[..] else { return None };
    let at = (d & 15) << 20 | (e >> 1) << 16 | (b & 3) << 14 | c << 9 | (d >> 4) << 8 | (g & 7) << 5 | h;
    Some((at, ((f & 1) << 15 | (g >> 3) << 13 | (e & 1) << 12 | (f >> 1) << 8 | a << 3 | b >> 2) as u16, true))
}
fn replay(t: &str) -> Option<Change> {
    let t = t.replace([':', '-'], "");
    if !matches!(t.len(), 8 | 10) || !t.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let (at, v) = (u32::from_str_radix(&t[..6], 16).ok()?, u16::from_str_radix(&t[6..], 16).ok()?);
    // The codes found everywhere count on it: in the memory of the console, 00 then two digits is one byte.
    Some((at, v, t.len() == 10 && (at < 0x40_0000 || v > 0xFF)))
}
impl Code {
    /// None if it is not a code, or if it aims at neither the cartridge nor the memory of the console.
    pub fn new(t: &str) -> Option<Code> {
        let text = t.trim().to_ascii_uppercase();
        // Eight hexadecimal digits in a row are both: an Action Replay code has its colon there.
        let change = if text.contains(':') || text.len() == 10 { replay(&text) } else { genie(&text) }?;
        let (at, _, word) = change;
        ((at < 0x40_0000 || at >= 0xE0_0000) && !(word && at & 1 == 1)).then_some(Code { text, on: true, change })
    }
}
impl Cheats {
    /// One code per line, `-` before those that are off.
    pub fn read(t: &str) -> Cheats {
        Cheats(t.lines().filter_map(|l| { let off = l.strip_prefix('-'); Some(Code { on: off.is_none(), ..Code::new(off.unwrap_or(l))? }) }).collect())
    }
    pub fn write(&self) -> String { self.0.iter().map(|c| format!("{}{}\n", if c.on { "" } else { "-" }, c.text)).collect() }
    pub fn active(&self) -> usize { self.0.iter().filter(|c| c.on).count() }
    /// Bytes to put, one by one.
    fn bytes(&self, rom: bool) -> impl Iterator<Item = (usize, u8)> + '_ {
        self.0.iter().filter(move |c| c.on && (c.change.0 < 0x40_0000) == rom).flat_map(|c| {
            let (at, v, word) = c.change;
            [word.then_some((at as usize, (v >> 8) as u8)), Some((at as usize + word as usize, v as u8))].into_iter().flatten()
        })
    }
}

impl Console {
    /// Other codes than before; the game goes on where it is.
    pub fn cheat(&mut self, codes: Cheats) {
        let mut changed = !self.kept.is_empty();
        for (at, v) in std::mem::take(&mut self.kept).into_iter().rev() { self.rom[at] = v; }
        // shortcut: the address is taken as the place in the file; games with banks would need the bank there now.
        for (at, v) in codes.bytes(true) {
            let Some(&old) = self.rom.get(at) else { continue };
            changed = true;
            // Many games add up all of the cartridge when they start: the sum in the header follows.
            let sum = u16::from_be_bytes([self.rom[0x18E], self.rom[0x18F]]);
            let by = |v: u8| if at & 1 == 0 { (v as u16) << 8 } else { v as u16 };
            let new = if at >= 0x200 { sum.wrapping_sub(by(old)).wrapping_add(by(v)) } else { sum }.to_be_bytes();
            for (at, v) in [(0x18E, new[0]), (0x18F, new[1]), (at, v)] { let old = self.rom[at]; self.kept.push((at, old)); self.rom[at] = v; }
        }
        self.codes = codes;
        if changed { self.again(); }
    }
    /// Before each picture: those in the memory of the console, which the game writes too.
    pub fn hold_codes(&mut self) {
        if self.codes.0.is_empty() { return; }
        let all: Vec<_> = self.codes.bytes(false).collect();
        for (at, v) in all { let at = at & 0xFFFF; if self.mem[at] != v { self.mem[at] = v; self.rewritten(at); } }
    }
}

#[test]
fn codes() {
    let of = |t| Code::new(t).map(|c| c.change);
    // The first Sonic: no life taken, and no check of the cartridge.
    assert_eq!(of("gj6a-ca7a"), Some((0x138A0, 0x6032, true)));
    assert_eq!(of("ATBT-AA32"), Some((0x338, 0x6004, true)));
    assert_eq!((of("FFFE12:0009"), of("FFFE120009"), of("FFFE13:09")), (Some((0xFFFE12, 9, false)), Some((0xFFFE12, 9, false)), Some((0xFFFE13, 9, false))));
    for t in ["", "ABCD", "ABCD-EFGI", "FFFE13:0109", "000203:0009", "A00000:0001", "FFFE12:9", "FFFE12:00G9", "é:é", "ÉÉÉÉÉ"] { assert_eq!(of(t), None, "{t}"); }
    let list = Cheats::read("FFFE12:0009\n-ATBT-AA32\r\nBONJOUR\n");
    assert_eq!((list.0.len(), list.active(), Cheats::read(&list.write()) == list), (2, 1, true));

    // move.w #5,$FF0000 ; move.w $FF0002,$FF0004 ; and again.
    let mut rom = vec![0u8; 0x400];
    rom[2] = 0xFF; rom[4..8].copy_from_slice(&0x200u32.to_be_bytes());
    for (k, w) in [0x33FCu16, 5, 0xFF, 0, 0x33F9, 0xFF, 2, 0xFF, 4, 0x60EC].iter().enumerate() { rom[0x200 + k * 2..][..2].copy_from_slice(&w.to_be_bytes()); }
    rom[0x18E..0x190].copy_from_slice(&[0x12, 0x34]);
    let mut c = Console::new(rom).unwrap();
    let before = c.rom.clone();
    c.play([0; 4], true);
    assert_eq!(c.mem[..6], [0, 5, 0, 0, 0, 0]);
    let state = c.save();
    // The same place twice: the last one wins, and all of it comes back.
    c.cheat(Cheats::read("000202:0006\n000202:0007\nFF0002:1122\n"));
    c.play([0; 4], true);
    assert_eq!(c.mem[..6], [0, 7, 0x11, 0x22, 0x11, 0x22]);
    assert_eq!(c.rom[0x18E..0x190], [0x12, 0x36]);
    assert!(c.load(&state).is_ok());
    c.cheat(Cheats::read("-000202:0007\n3FFFFE:0001\n"));
    c.play([0; 4], true);
    assert_eq!((c.mem[1], c.rom == before), (5, true));
}
