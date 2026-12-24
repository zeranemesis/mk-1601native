//! Launcher, pause menu, saved states, achievements and settings.
//! Nothing here depends on Windows, so that every screen can be drawn and tested anywhere.
use crate::{cheats::{Cheats, Code}, filter::{blend, share, Source, NAMES}, lang::{self, say, tr}, mods::{self, Ask, Page as Mods, Pick}, ra::Book, zip::{Entry, KINDS}};
use std::{collections::HashMap, path::{Path, PathBuf}};

pub const W: usize = 640;
pub const H: usize = 360;
/// Places are given on 640 x 360 points, each drawn with 2 x 2 dots: covers need the detail.
pub const DOTS: usize = 2;
pub const PW: usize = W * DOTS;
pub const PH: usize = H * DOTS;
pub type Screen = [u32; PW * PH];
const D: i32 = DOTS as i32;
pub fn blank() -> Box<Screen> { vec![0; PW * PH].into_boxed_slice().try_into().unwrap() }

const BLACK: u32 = 0x08090D;
const WHITE: u32 = 0xFFFFFF;
const PANEL: u32 = 0x1D202B;
const EDGE: u32 = 0x3A4056;
const PALE: u32 = 0xC8CCDC;
const GREY: u32 = 0x868CA0;
const GOLD: u32 = 0xF2C14E;
/// A colour for each region, in the order of `KINDS`.
const REGION: [u32; 4] = [0x35B8C8, 0x4C8DF0, 0xE84858, 0x9BBC0F];
/// One for each place of a saved state.
pub const SLOTS: usize = 6;
const CARD: [u32; SLOTS] = [0xE0488C, 0xF2C14E, 0x9BBC0F, 0x35B8C8, 0x7C78E8, 0xF07A3C];

const ARROW: u8 = 96;
const STAR: u8 = 97;
#[rustfmt::skip]
static FONT: [u64; 67] = [
    0,0x183C3C1818001800,0x6C6C480000000000,0x6CFE6C6CFE6C0000,0x107CD07C16FC1000,0xC6CC183066C60000,0x386C3876DCCC7600,0x1818300000000000,
    0x0C18303030180C00,0x30180C0C0C183000,0x00663CFF3C660000,0x0018187E18180000,0x0000000000181830,0x0000007E00000000,0x0000000000181800,0x060C183060C08000,
    0x384CC6C6C6643800,0x1838181818187E00,0x7CC60E3C78E0FE00,0x7E0C183C06C67C00,0x1C3C6CCCFE0C0C00,0xFCC0FC0606C67C00,0x3C60C0FCC6C67C00,0xFEC60C1830303000,
    0x7CC6C67CC6C67C00,0x7CC6C67E060C7800,0x0018180018180000,0x0018180018183000,0x0C18306030180C00,0x00007E007E000000,0x6030180C18306000,0x7CC60C1818001800,
    0x7CC6DEDEDEC07C00,0x386CC6C6FEC6C600,0xFCC6C6FCC6C6FC00,0x3C66C0C0C0663C00,0xF8CCC6C6C6CCF800,0xFEC0C0FCC0C0FE00,0xFEC0C0FCC0C0C000,0x3E60C0CEC6663E00,
    0xC6C6C6FEC6C6C600,0x7E18181818187E00,0x1E060606C6C67C00,0xC6CCD8F0F8DCCE00,0x6060606060607E00,0xC6EEFEFED6C6C600,0xC6E6F6FEDECEC600,0x7CC6C6C6C6C67C00,
    0xFCC6C6C6FCC0C000,0x7CC6C6C6DECC7A00,0xFCC6C6CEF8DCCE00,0x78CCC07C06C67C00,0x7E18181818181800,0xC6C6C6C6C6C67C00,0xC6C6C6EE7C381000,0xC6C6D6FEFEEEC600,
    0xC6EE7C387CEEC600,0x6666663C18181800,0xFE0E1C3870E0FE00,0x3C30303030303C00,0xC06030180C060200,0x3C0C0C0C0C0C3C00,0x10386CC600000000,0x00000000000000FE,
    0x4060707870604000,0x1038FE7C386C4400,0x02060CD870200000,
];

/// In a picture `wide` dots wide.
fn fill(s: &mut [u32], wide: usize, x: i32, y: i32, w: i32, h: i32, c: u32) {
    let (from, to) = (x.clamp(0, wide as i32) as usize, (x + w).clamp(0, wide as i32) as usize);
    if from < to { for row in s.chunks_exact_mut(wide).take((y + h).max(0) as usize).skip(y.max(0) as usize) { row[from..to].fill(c); } }
}
fn rect(s: &mut Screen, x: i32, y: i32, w: i32, h: i32, c: u32) { fill(s, PW, x * D, y * D, w * D, h * D, c); }
fn letter(s: &mut [u32], wide: usize, x: i32, y: i32, g: u8, c: u32, size: i32) {
    let bits = FONT[(g as usize).wrapping_sub(32).min(66)];
    for k in 0..64 { if bits >> (63 - k) & 1 != 0 { fill(s, wide, x + k % 8 * size, y + k / 8 * size, size, size, c); } }
}
fn glyph(s: &mut Screen, x: i32, y: i32, g: u8, c: u32, size: i32) { letter(s, PW, x * D, y * D, g, c, size * D); }
/// A picture `from`, `fw` dots wide, at any size and place: the same dots when the size is the same.
fn paste(s: &mut [u32], wide: usize, [x, y, w, h]: [i32; 4], from: &[u32], fw: usize) {
    if w <= 0 || h <= 0 || fw == 0 || from.len() < fw { return; }
    let fh = from.len() / fw;
    // Two points for each dot, both ways: smooth enough when it shrinks.
    let two = |k: i32, n: i32, of: usize| [1, 3].map(|q| (k as usize * 4 + q) * of / (n as usize * 4));
    let columns: Vec<[usize; 2]> = (x.max(0)..(x + w).min(wide as i32)).map(|i| two(i - x, w, fw)).collect();
    let half = |a: u32, b: u32| (a & b) + ((a ^ b) >> 1 & 0x7F7F7F);
    let (top, end) = (y.max(0) as usize, (y + h).clamp(0, (s.len() / wide) as i32) as usize);
    if top >= end || columns.is_empty() { return; }
    share(&mut s[top * wide..end * wide], wide, |first, part| for (j, row) in part.chunks_exact_mut(wide).enumerate() {
        let [a, b] = two((top + first + j) as i32 - y, h, fh).map(|r| &from[r * fw..][..fw]);
        let row = &mut row[x.max(0) as usize..];
        if x == 0 && w as usize == fw && std::ptr::eq(a, b) { row[..fw].copy_from_slice(a); continue; }
        for (o, &[l, r]) in row.iter_mut().zip(&columns) { *o = half(half(a[l], a[r]), half(b[l], b[r])); }
    });
}
crate::vdp::wide! { fn tint(dots: &mut [u32], c: u32, n: u32) { for d in dots.iter_mut() { *d = blend(*d, c, n); } } }
/// `n` 256ths of black over a part of the screen, in dots.
fn shade(s: &mut Screen, [x, y, w, h]: [i32; 4], n: u32) {
    if n == 0 { return; }
    let (from, to) = (x.clamp(0, PW as i32) as usize, (x + w).clamp(0, PW as i32) as usize);
    for row in s.chunks_exact_mut(PW).take((y + h).max(0) as usize).skip(y.max(0) as usize) { tint(&mut row[from..to.max(from)], BLACK, n); }
}
/// Upper case without accents, like most cartridges.
fn fold(c: char) -> u8 {
    match c {
        'à' | 'â' | 'ä' | 'À' | 'Â' => b'A', 'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => b'E', 'î' | 'ï' => b'I',
        'ô' | 'ö' | 'ō' => b'O', 'ù' | 'û' | 'ü' | 'ū' => b'U', 'ç' | 'Ç' => b'C', '’' | '‘' | '`' => b'\'', '“' | '”' | '«' | '»' => b'"', '…' => b'.', '\u{A0}' => b' ', '•' => b'-', '~' | '–' => b'-',
        ' '..='z' => c.to_ascii_uppercase() as u8, _ => b'?',
    }
}
fn text(s: &mut Screen, x: i32, y: i32, t: &str, c: u32) { for (i, ch) in t.chars().enumerate() { glyph(s, x + i as i32 * 8, y, fold(ch), c, 1); } }
/// At most `n` characters; a selected line that is too long slides.
fn fitted(t: &str, n: usize, slide: Option<u32>) -> String {
    let len = t.chars().count();
    if len <= n { return t.into(); }
    let Some(tick) = slide else { return t.chars().take(n - 1).chain(['.']).collect() };
    let turn = len - n + 8;
    t.chars().skip((tick as usize / 10 % turn).saturating_sub(4).min(len - n)).take(n).collect()
}

/// Rounded corners.
fn round(s: &mut Screen, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) { curved(s, [x, y, w, h].map(|v| v * D), r * D, c); }
/// The same, placed on the dots.
fn curved(s: &mut Screen, [x, y, w, h]: [i32; 4], r: i32, c: u32) {
    for j in 0..h {
        // How far the line starts from the side, in the corners.
        let d = (r - 1 - j).max(j - (h - r)).max(0);
        let cut = if d == 0 { 0 } else { r - ((r * r - d * d).max(0) as f32).sqrt().round() as i32 };
        fill(s, PW, x + cut, y + j, w - 2 * cut, 1, c);
    }
}
fn panel(s: &mut Screen, x: i32, y: i32, w: i32, h: i32, edge: u32) { round(s, x, y, w, h, 6, edge); round(s, x + 1, y + 1, w - 2, h - 2, 5, PANEL); }
fn middle(s: &mut Screen, x: i32, y: i32, t: &str, c: u32) { text(s, x - t.chars().count() as i32 * 4, y, t, c); }

#[derive(Default, Clone)]
pub struct Input {
    pub up: bool, pub down: bool, pub left: bool, pub right: bool, pub ok: bool, pub back: bool, pub menu: bool,
    pub page_up: bool, pub page_down: bool, pub erase: bool, /** Opens the menu, and closes it from anywhere. */ pub f1: bool,
    pub text: String,
    /// Last key pressed, as a Windows virtual key; last button of a pad, 1 for those unlike the Xbox, and its number.
    pub key: Option<u16>, pub pad: Option<(u8, u8)>,
}

/// Buttons in the order of the consoles, from the lowest bit up.
pub const BUTTONS: [&str; 12] = ["A", "B", "C", "X", "Y", "Z", "START", "MODE", "DROITE", "GAUCHE", "HAUT", "BAS"];
pub type Keys = [u16; 12];
/// Places on the keyboard, whatever is printed on the keys.
pub const PLACES: Keys = [0x2C, 0x2D, 0x2E, 0x1E, 0x1F, 0x20, 0x1C, 0x2A, 0x14D, 0x14B, 0x148, 0x150];

fn key_name(k: u16) -> String {
    match k {
        0x30..=0x39 | 0x41..=0x5A => (k as u8 as char).to_string(),
        0x60..=0x69 => say!("PAVE {}", k - 0x60), 0x70..=0x7B => format!("F{}", k - 0x6F),
        0x0D => tr("ENTREE").into(), 0x10 => tr("MAJ").into(), 0x11 => tr("CTRL").into(), 0x12 => "ALT".into(), 0x20 => tr("ESPACE").into(), 0x09 => "TAB".into(), 0x08 => tr("RETOUR").into(),
        0x25 => tr("GAUCHE").into(), 0x26 => tr("HAUT").into(), 0x27 => tr("DROITE").into(), 0x28 => tr("BAS").into(),
        _ => say!("TOUCHE {}", k),
    }
}

/// Choices of the settings: what they say, and what they do.
/// Clocks for each one of the 68000: fewer make it faster, against the slowdowns of the games.
pub const CPU: [(&str, u32); 4] = [("D'ORIGINE", 7), ("X1,4 (MOINS DE RALENTIS)", 5), ("X1,75", 4), ("X2,3", 3)];
/// In the order of `Console::place`.
pub const PLACE: [&str; 4] = ["CELLE DU JEU", "USA (60 HZ)", "JAPON (60 HZ)", "EUROPE (50 HZ)"];
pub const AHEAD: [&str; 4] = ["D'ORIGINE", "1 IMAGE PLUS TOT", "2 IMAGES PLUS TOT", "3 IMAGES PLUS TOT"];
pub const CHIP: [&str; 3] = ["COMME LA CONSOLE", "MODELE 1 (RUGUEUX)", "CLAIR"];
pub const WIDE: [&str; 3] = ["D'ORIGINE", "16:9, JEUX CONNUS", "16:9, TOUS LES JEUX"];
/// For the smooth edges, in 4ths.
pub const FORCE: [&str; 4] = ["LEGER", "MOYEN", "FORT", "TOTAL"];
/// How far a stick goes before it counts, in 32768ths.
pub const DEAD: [(&str, i32); 4] = [("PETITE", 7000), ("MOYENNE", 12000), ("GRANDE", 18000), ("TRES GRANDE", 25000)];
/// Buttons of a pad of the Xbox, by their number in `Input::pad`.
pub const XBOX: [&str; 16] = ["CROIX HAUT", "CROIX BAS", "CROIX GAUCHE", "CROIX DROITE", "START", "BACK", "STICK G", "STICK D", "LB", "RB", "LT", "RT", "A", "B", "X", "Y"];
/// Those used when nothing is chosen: of the Xbox, then of any other pad.
pub const USUAL: [Buttons; 2] = [[14, 12, 13, 8, 15, 9, 4, 5], [0, 1, 2, 4, 3, 5, 9, 8]];
pub const PLAYERS: [&str; 4] = ["JOUEUR 1", "JOUEUR 2", "JOUEUR 3", "JOUEUR 4"];
pub const FAST: [u32; 3] = [2, 4, 8];
/// An achievement won that the server does not know yet: player, number, hash of the game, and when.
#[derive(Clone, PartialEq)]
pub struct Waiting { pub user: String, pub id: u32, pub hash: String, pub when: u64 }

#[derive(Clone, PartialEq)]
pub struct Config {
    /// Of the games, and of the mods if they are not beside the settings.
    pub dir: PathBuf, pub mods: PathBuf, pub full: bool,
    /// Numbers in `filter::NAMES`, `CPU`, `PLACE`, `AHEAD`, `FAST`, `lang::NAMES`.
    pub filter: u8, pub cpu: u8, pub place: u8, pub ahead: u8, pub fast: u8, pub lang: u8,
    /// Colours as the console gives them; every sprite shown; sound smoothed by the console; pads with six buttons; the
    /// mouse of the PC is the one of the console, or its gun, in the games that know them.
    pub tint: bool, pub all: bool, pub six: bool, pub mouse: bool,
    /// Numbers in `CHIP`, `WIDE`, `FORCE`, `DEAD`; volumes of the voices, of the simple chip and of the samples, 0 to 10.
    pub chip: u8, pub wide: u8, pub force: u8, pub dead: u8, pub fm: u8, pub psg: u8, pub dac: u8,
    /// Patterns of dots melted into colours; dots all of the same size; the rounded glass of the tube.
    pub melt: bool, pub exact: bool, pub curve: bool,
    /// Buttons of the pads, 0 for the usual one, else 1 more than their number: like those of the Xbox, and others. Those that fire by themselves.
    pub pads: [Buttons; 2], pub auto: u16,
    /// Sound with little delay; the place where the player leaves is kept.
    pub quick: bool, pub resume: bool,
    /// Pictures follow the screen, through the graphics card; covers of the games are asked from the Internet.
    pub sync: bool, pub covers: bool,
    /** Who has the keyboard, from 0. */ pub second: u8,
    /// 0 to 10.
    pub volume: u8,
    /// 0 for the usual one.
    pub keys: Keys,
    pub favorites: Vec<String>, pub recents: Vec<String>,
    /// RetroAchievements: the token stands for the password, which is never kept.
    pub user: String, pub token: String, pub waiting: Vec<Waiting>,
    /// Not written: name and password to try, and what the server said.
    pub ask: Option<(String, String)>, pub said: String,
    /// While a game with its own settings is played: those of all the others.
    pub all_games: Option<Box<Config>>,
}
/// The buttons that a pad can move, in the order of `BUTTONS`.
pub type Buttons = [u8; 8];
/// What a game can have for itself.
macro_rules! own { ($a:expr, $b:expr) => { own!($a, $b; filter cpu place ahead fast tint all six mouse chip wide force dead fm psg dac melt exact curve pads auto keys second) }; ($a:expr, $b:expr; $($f:ident)*) => { $($a.$f = $b.$f;)* } }
impl Default for Config {
    fn default() -> Config {
        Config { dir: PathBuf::new(), mods: PathBuf::new(), full: true, filter: 0, cpu: 0, place: 0, ahead: 0, fast: 1, lang: 0, tint: true, all: false, six: true, mouse: false, chip: 0, wide: 0, force: 2, dead: 1, fm: 10, psg: 10, dac: 10, melt: false, exact: false, curve: true, pads: [[0; 8]; 2], auto: 0, quick: true, resume: true, sync: true, covers: true, second: 0, volume: 10, keys: [0; 12], favorites: vec![], recents: vec![],
            user: String::new(), token: String::new(), waiting: vec![], ask: None, said: String::new(), all_games: None }
    }
}
impl Config {
    pub fn read(t: &str) -> Config { let mut c = Config::default(); c.add(t); c }
    /// Lines written before take the place of what is there.
    fn add(&mut self, t: &str) {
        let c = self;
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            let below = |n: usize, or: u8| v.parse().ok().filter(|&f: &u8| (f as usize) < n).unwrap_or(or);
            match k {
                "dossier" => c.dir = v.into(),
                "dossier_mods" => c.mods = v.into(),
                // Another name than before 0.2, when a window was the rule: that choice was nobody's.
                "ecran_entier" => c.full = v == "1",
                "filtre" => c.filter = below(NAMES.len(), 0),
                "processeur" => c.cpu = below(CPU.len(), 0),
                "region" => c.place = below(PLACE.len(), 0),
                "avance" => c.ahead = below(AHEAD.len(), 0),
                "rapide" => c.fast = below(FAST.len(), 1),
                "langue" => c.lang = below(lang::NAMES.len(), 0),
                "couleurs_console" => c.tint = v == "1",
                "sprites_tous" => c.all = v == "1",
                // Before 0.3 there were two choices only.
                "adouci" => c.chip = if v == "1" { 0 } else { 2 },
                "puce" => c.chip = below(CHIP.len(), 0),
                "large" => c.wide = below(WIDE.len(), 0),
                "lissage" => c.force = below(FORCE.len(), 2),
                "zone_morte" => c.dead = below(DEAD.len(), 1),
                "volume_fm" => c.fm = below(11, 10),
                "volume_psg" => c.psg = below(11, 10),
                "volume_voix" => c.dac = below(11, 10),
                "fondu" => c.melt = v == "1",
                "pixels_entiers" => c.exact = v == "1",
                "bombe" => c.curve = v == "1",
                "tir_auto" => c.auto = v.parse().unwrap_or(0) & 0xFF,
                "son_court" => c.quick = v == "1",
                "reprise" => c.resume = v == "1",
                "boutons_xbox" | "boutons_autres" => { let list: Vec<u8> = v.split(' ').filter_map(|k| k.parse().ok()).filter(|&k| k <= 16).collect(); if let Ok(list) = list.try_into() { c.pads[(k == "boutons_autres") as usize] = list; } }
                "six_boutons" => c.six = v == "1",
                "souris" => c.mouse = v == "1",
                "synchro" => c.sync = v == "1",
                "jaquettes" => c.covers = v == "1",
                "clavier_joueur_2" => c.second = below(4, 0),
                "volume" => c.volume = below(11, 10),
                "touches" => { let list: Vec<u16> = v.split(' ').filter_map(|k| k.parse().ok()).collect(); if let Ok(list) = list.try_into() { c.keys = list; }
                    // F1 is for the menu.
                    for k in &mut c.keys { if *k == 0x70 { *k = 0; } } }
                "favori" => c.favorites.push(v.into()),
                "recent" => c.recents.push(v.into()),
                "compte" => c.user = v.into(),
                "jeton" => c.token = v.into(),
                "attente" => if let [user, id, hash, when] = v.split(' ').collect::<Vec<_>>()[..] {
                    if let (Ok(id), Ok(when)) = (id.parse(), when.parse()) { c.waiting.push(Waiting { user: user.into(), id, hash: hash.into(), when }); }
                },
                _ => {}
            }
        }
    }
    /// What a game can have for itself.
    fn tuned(&self) -> String {
        let list = |l: &[u8]| l.iter().map(u8::to_string).collect::<Vec<_>>().join(" ");
        format!("filtre={}\nprocesseur={}\nregion={}\navance={}\nrapide={}\ncouleurs_console={}\nsprites_tous={}\nsix_boutons={}\nsouris={}\npuce={}\nlarge={}\nlissage={}\nzone_morte={}\nvolume_fm={}\nvolume_psg={}\nvolume_voix={}\nfondu={}\npixels_entiers={}\nbombe={}\nboutons_xbox={}\nboutons_autres={}\ntir_auto={}\nclavier_joueur_2={}\ntouches={}\n",
            self.filter, self.cpu, self.place, self.ahead, self.fast, self.tint as u8, self.all as u8, self.six as u8, self.mouse as u8, self.chip, self.wide, self.force, self.dead, self.fm, self.psg, self.dac, self.melt as u8, self.exact as u8, self.curve as u8, list(&self.pads[0]), list(&self.pads[1]), self.auto, self.second, self.keys.map(|k| k.to_string()).join(" "))
    }
    pub fn write(&self) -> String {
        let mut t = format!("dossier={}\ndossier_mods={}\necran_entier={}\nlangue={}\nsynchro={}\njaquettes={}\nson_court={}\nreprise={}\nvolume={}\ncompte={}\njeton={}\n", self.dir.display(), self.mods.display(), self.full as u8, self.lang, self.sync as u8, self.covers as u8, self.quick as u8, self.resume as u8, self.volume, self.user, self.token);
        t += &self.all_games.as_deref().unwrap_or(self).tuned();
        for f in &self.favorites { t += &format!("favori={f}\n"); }
        for r in &self.recents { t += &format!("recent={r}\n"); }
        for w in &self.waiting { t += &format!("attente={} {} {} {}\n", w.user, w.id, w.hash, w.when); }
        t
    }
    /// The settings of the game being played, if it has its own.
    pub fn write_own(&self) -> Option<String> { self.all_games.as_ref().map(|_| self.tuned()) }
    /// From here on, what changes is for one game only, which starts with `kept`.
    pub fn enter(&mut self, kept: &str) { if self.all_games.is_none() { self.all_games = Some(Box::new(self.clone())); } self.add(kept); }
    /// Back to the settings of all games.
    pub fn leave(&mut self) { if let Some(g) = self.all_games.take() { own!(self, g); } }
}

fn step(at: usize, n: usize, i: &Input) -> usize {
    if n == 0 { return 0; }
    if i.down { (at + 1) % n } else if i.up { (at + n - 1) % n } else { at }
}
/// `at`, one step further or back among `n`.
fn turn(at: u8, n: usize, back: bool) -> u8 { ((at as usize + if back { n - 1 } else { 1 }) % n) as u8 }

/// Settings shared by the launcher and the pause menu.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page { Settings, Image, Sound, Game, Controls, Program, Keys, Pad, Account, Help, /** For the launcher to show. */ Folder, Disk }
/// A line of the settings.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Set {
    To(Page), Own, Reset, Full, Volume, Filter, Force, Curve, Melt, Exact, Wide, Sync, Tint, All, Chip, Fm, Psg, Dac, Quick, Cpu, Ahead, Fast, Place, Resume, Six, Second, Mouse, Dead, Covers, Lang,
}
use Set::*;
struct Settings { /** In the launcher. */ home: bool, page: Page, at: usize, /** Pages behind this one. */ under: Vec<(Page, usize)>, waiting: bool, /** The kind of the last pad used. */ kind: usize, user: String, pass: String }
/// The other keys, on the keyboard and on the pad.
pub const HELP: [(&str, &str); 12] = [("MENU", "F1 OU ECHAP"), ("PLEIN ECRAN", "F11"), ("SAUVER L'ETAT", "F5"), ("CHARGER L'ETAT", "F7"), ("AVANCE RAPIDE", "TENIR TAB"),
    ("REVENIR EN ARRIERE", "TENIR RETOUR"), ("RALENTI", "F8"), ("IMAGE PAR IMAGE", "F9"), ("CAPTURE D'ECRAN", "F12"), ("MANETTE: MENU", "BACK+START"), ("MANETTE: RAPIDE", "GACHETTE DROITE"), ("MANETTE: REVENIR", "GACHETTE GAUCHE")];

impl Settings {
    fn new(home: bool) -> Settings { Settings { home, page: Page::Settings, at: 0, under: vec![], waiting: false, kind: 0, user: String::new(), pass: String::new() } }
    /// Straight to the controls.
    fn controls() -> Settings { let mut p = Settings::new(false); p.at = p.lines(Page::Settings).iter().position(|l| *l == To(Page::Controls)).unwrap(); p.open(Page::Controls); p }
    /// Lines of a page; none for those with a look of their own.
    fn lines(&self, page: Page) -> &'static [Set] {
        match page {
            Page::Settings if self.home => &[To(Page::Image), To(Page::Sound), To(Page::Game), To(Page::Controls), To(Page::Program), To(Page::Account), To(Page::Folder), To(Page::Disk), Reset],
            Page::Settings => &[Own, To(Page::Image), To(Page::Sound), To(Page::Game), To(Page::Controls), To(Page::Program), To(Page::Account), Reset],
            Page::Image => &[Filter, Force, Curve, Melt, Wide, Exact, Tint, All, Sync],
            Page::Sound => &[Volume, Chip, Fm, Psg, Dac, Quick],
            Page::Game => &[Resume, Cpu, Ahead, Fast, Place],
            Page::Controls => &[To(Page::Pad), To(Page::Keys), Six, Dead, Second, Mouse, To(Page::Help)],
            Page::Program => &[Full, Lang, Covers],
            _ => &[],
        }
    }
    fn open(&mut self, page: Page) { self.under.push((self.page, self.at)); (self.page, self.at) = (page, 0); }
    /// True when there is no page behind.
    fn back(&mut self) -> bool { match self.under.pop() { Some((page, at)) => { (self.page, self.at) = (page, at); false } None => true } }
    /// Changes what the line `what` says: `less` goes back, `ok` goes round.
    fn change(&mut self, what: Set, c: &mut Config, less: bool, ok: bool) {
        let loud = |v: &mut u8| *v = if less { v.saturating_sub(1) } else if ok && *v == 10 { 0 } else { (*v + 1).min(10) };
        match what {
            Own => if c.all_games.is_some() { c.leave(); } else { c.enter(""); },
            Full => c.full = !c.full, Sync => c.sync = !c.sync, Tint => c.tint = !c.tint, All => c.all = !c.all, Six => c.six = !c.six, Mouse => c.mouse = !c.mouse, Covers => c.covers = !c.covers,
            Curve => c.curve = !c.curve, Melt => c.melt = !c.melt, Exact => c.exact = !c.exact, Quick => c.quick = !c.quick, Resume => c.resume = !c.resume,
            Volume => loud(&mut c.volume), Fm => loud(&mut c.fm), Psg => loud(&mut c.psg), Dac => loud(&mut c.dac),
            Filter => c.filter = turn(c.filter, NAMES.len(), less), Force => c.force = turn(c.force, FORCE.len(), less), Wide => c.wide = turn(c.wide, WIDE.len(), less), Chip => c.chip = turn(c.chip, CHIP.len(), less),
            Cpu => c.cpu = turn(c.cpu, CPU.len(), less), Ahead => c.ahead = turn(c.ahead, AHEAD.len(), less), Fast => c.fast = turn(c.fast, FAST.len(), less), Place => c.place = turn(c.place, PLACE.len(), less),
            Second => c.second = turn(c.second, PLAYERS.len(), less), Dead => c.dead = turn(c.dead, DEAD.len(), less), Lang => c.lang = turn(c.lang, lang::NAMES.len(), less),
            Reset if ok => {
                let new = Config::default();
                let (keys, pads) = (c.keys, c.pads);
                own!(c, new);
                (c.keys, c.pads, c.volume, c.sync, c.covers, c.quick, c.resume) = (keys, pads, new.volume, new.sync, new.covers, new.quick, new.resume);
            }
            To(page) if ok => { if page == Page::Account { self.user = c.user.clone(); } self.open(page); }
            _ => {}
        }
    }
    /// The words of a line.
    fn says(&self, what: Set, c: &Config) -> (&'static str, String) {
        let either = |on: bool, yes: &'static str, no: &'static str| if on { yes } else { no }.to_string();
        let yes = |on: bool| either(on, tr("OUI"), tr("NON"));
        let loud = |v: u8| format!("{v}/10");
        match what {
            To(Page::Account) => ("RETROACHIEVEMENTS", if c.token.is_empty() { tr("NON CONNECTE").into() } else { c.user.clone() }),
            To(p) => (match p { Page::Image => tr("IMAGE"), Page::Sound => tr("SON"), Page::Game => tr("JEU"), Page::Controls => tr("COMMANDES"), Page::Program => tr("PROGRAMME"), Page::Keys => tr("TOUCHES DU CLAVIER"), Page::Pad => tr("BOUTONS DE LA MANETTE"), Page::Help => tr("AUTRES COMMANDES"), Page::Folder => tr("DOSSIER DES JEUX"), _ => tr("ESPACE DISQUE DES MODS") }, "...".into()),
            Own => (tr("CE JEU SEULEMENT"), yes(c.all_games.is_some())),
            Reset => (tr("REGLAGES D'ORIGINE"), String::new()),
            Full => (tr("PLEIN ECRAN"), yes(c.full)),
            Volume => (tr("VOLUME"), loud(c.volume)),
            Filter => (tr("FILTRE"), tr(NAMES[c.filter as usize]).into()),
            Force => (tr("LISSAGE"), tr(FORCE[c.force as usize]).into()),
            Curve => (tr("TUBE BOMBE"), yes(c.curve)),
            Melt => (tr("TRAMES EN TRANSPARENCE"), yes(c.melt)),
            Exact => (tr("PIXELS ENTIERS"), yes(c.exact)),
            Wide => (tr("LARGEUR"), tr(WIDE[c.wide as usize]).into()),
            Sync => (tr("RYTHME"), either(c.sync, tr("SUIT L'ECRAN"), tr("SIMPLE"))),
            Tint => (tr("COULEURS"), either(c.tint, tr("COMME LA CONSOLE"), tr("VIVES"))),
            All => (tr("SPRITES"), either(c.all, tr("SANS CLIGNOTEMENT"), tr("D'ORIGINE"))),
            Chip => (tr("CONSOLE"), tr(CHIP[c.chip as usize]).into()),
            Fm => (tr("SYNTHESE FM"), loud(c.fm)), Psg => (tr("SONS SIMPLES (PSG)"), loud(c.psg)), Dac => (tr("VOIX ET BATTERIE"), loud(c.dac)),
            Quick => (tr("DELAI"), either(c.quick, tr("COURT"), tr("LONG, PLUS SUR"))),
            Cpu => (tr("PROCESSEUR"), tr(CPU[c.cpu as usize].0).into()),
            Ahead => (tr("REPONSE"), tr(AHEAD[c.ahead as usize]).into()),
            Fast => (tr("AVANCE RAPIDE"), format!("X{}", FAST[c.fast as usize])),
            Place => (tr("REGION (AU DEPART)"), tr(PLACE[c.place as usize]).into()),
            Resume => (tr("GARDER OU J'AI QUITTE"), yes(c.resume)),
            Six => (tr("MANETTES"), either(c.six, tr("6 BOUTONS"), tr("3 BOUTONS"))),
            Second => (tr("CLAVIER"), tr(PLAYERS[c.second as usize]).into()),
            Mouse => (tr("SOURIS DU PC"), either(c.mouse, tr("SOURIS OU PISTOLET"), tr("NON"))),
            Dead => (tr("ZONE MORTE DU STICK"), tr(DEAD[c.dead as usize].0).into()),
            Covers => (tr("JAQUETTES (INTERNET)"), yes(c.covers)),
            Lang => (tr("LANGUE"), tr(lang::NAMES[c.lang as usize]).into()),
        }
    }
    /// True once left.
    fn update(&mut self, i: &Input, c: &mut Config) -> bool {
        if let Some(p) = i.pad { self.kind = p.0 as usize & 1; }
        match self.page {
            Page::Pad => {
                if self.waiting {
                    if i.key == Some(0x1B) { self.waiting = false; }
                    if let Some((kind, b)) = i.pad {
                        let l = &mut c.pads[kind as usize & 1];
                        // The one that had it takes the other: no button does two things.
                        let of = |l: &Buttons, k: usize| if l[k] == 0 { USUAL[kind as usize & 1][k] + 1 } else { l[k] };
                        if let Some(o) = (0..8).find(|&k| k != self.at && of(l, k) == b + 1) { l[o] = of(l, self.at); }
                        l[self.at] = b + 1;
                        self.waiting = false;
                    }
                    return false;
                }
                if i.back { return self.back(); }
                if self.at < 8 && (i.left || i.right) { c.auto ^= 1 << self.at; }
                if i.ok { if self.at == 8 { (c.pads, c.auto) = ([[0; 8]; 2], 0); } else { self.waiting = true; } }
                self.at = step(self.at, 9, i);
            }
            Page::Keys => {
                if self.waiting {
                    match i.key { Some(0x1B) => self.waiting = false, Some(k) => { c.keys[self.at] = k; self.waiting = false; } None => {} }
                    return false;
                }
                if i.back { return self.back(); }
                if i.ok { if self.at == BUTTONS.len() { c.keys = [0; 12]; } else { self.waiting = true; } }
                self.at = step(self.at, BUTTONS.len() + 1, i);
            }
            Page::Account => {
                if i.back { (self.user, self.pass) = Default::default(); return self.back(); }
                if !c.token.is_empty() { if i.ok { c.token.clear(); c.said.clear(); } return false; }
                let field = match self.at { 0 => Some(&mut self.user), 1 => Some(&mut self.pass), _ => None };
                if let Some(f) = field { if i.erase { f.pop(); } if f.chars().count() < 64 { *f += &i.text; } }
                if i.ok {
                    if self.at < 2 { self.at += 1; }
                    else if !self.user.is_empty() && !self.pass.is_empty() { c.ask = Some((self.user.trim().into(), std::mem::take(&mut self.pass))); c.said = tr("CONNEXION...").into(); }
                    else { c.said = tr("NOM ET MOT DE PASSE, SVP").into(); }
                    return false;
                }
                self.at = step(self.at, 3, &Input { down: i.down || i.menu, ..i.clone() });
            }
            Page::Folder | Page::Disk => {}
            Page::Help => if i.back || i.ok { return self.back(); },
            _ => {
                if i.back { return self.back(); }
                let l = self.lines(self.page);
                if i.right || i.ok || i.left { let n = self.under.len(); self.change(l[self.at], c, i.left, i.ok); if self.under.len() != n { return false; } }
                self.at = step(self.at, l.len(), i);
            }
        }
        false
    }
    /// What a line is for.
    fn about(what: Set) -> &'static str {
        match what {
            Full => tr("FENETRE OU PLEIN ECRAN, AUSSI AVEC F11"), Lang => tr("LANGUE DES MENUS"), Covers => tr("DEMANDEES A GITHUB, GARDEES SUR CE PC"),
            Filter => tr("L'ASPECT DE L'IMAGE: PIXELS, LISSE OU TELE"), Force => tr("POUR LE FILTRE LISSE"), Curve => tr("POUR LE FILTRE TELE A TUBE"), Melt => tr("LES POINTS MELANGES DEVIENNENT UNE COULEUR"),
            Wide => tr("MONTRE PLUS DE DECOR, SELON LES JEUX"), Exact => tr("IMAGE PLUS PETITE, PIXELS TOUS EGAUX"), Tint => tr("VIVES: PLUS ECLATANTES QUE LA CONSOLE"),
            All => tr("LA CONSOLE EN CACHE QUAND IL Y EN A TROP"), Sync => tr("SIMPLE: SANS LA CARTE GRAPHIQUE"),
            Volume => tr("LE SON DE TOUT LE JEU"), Chip => tr("LE SON CHANGE SELON LE MODELE DE CONSOLE"), Fm => tr("MUSIQUE ET BRUITAGES DE SYNTHESE"), Psg => tr("PETITS SONS ELECTRONIQUES ET BRUITS"), Dac => tr("SONS ENREGISTRES: VOIX, BATTERIE"), Quick => tr("LONG: SI LE SON CRAQUE"),
            Resume => tr("LE JEU REPREND LA OU IL A ETE QUITTE"), Cpu => tr("PLUS RAPIDE: MOINS DE RALENTIS"), Ahead => tr("MOINS DE DELAI, PLUS DE CALCUL"), Fast => tr("VITESSE QUAND TAB EST TENUE"), Place => tr("CHANGE AU PROCHAIN LANCEMENT DU JEU"),
            Six => tr("3 BOUTONS: SI UN JEU REFUSE LES 6"), Dead => tr("PLUS GRANDE SI LE PERSONNAGE BOUGE SEUL"), Second => tr("LE JOUEUR QUI SE SERT DU CLAVIER"), Mouse => tr("POUR LES JEUX A LA SOURIS OU AU PISTOLET"),
            Own => tr("LES AUTRES JEUX NE CHANGENT PAS"), Reset => tr("LES TOUCHES ET LE COMPTE SONT GARDES"),
            To(Page::Pad) => tr("CHOISIR LES BOUTONS ET LE TIR AUTO"), To(Page::Keys) => tr("CHOISIR LES TOUCHES DU CLAVIER"), To(Page::Help) => tr("SAUVER, ACCELERER, RALENTIR, CAPTURER"), To(Page::Disk) => tr("PLACE PRISE, MODS A EFFACER OU A DEPLACER"), To(_) => "",
        }
    }
    /// The themes on the left; on the right, the page open or the one that would be.
    fn draw(&self, s: &mut Screen, c: &Config, color: u32, tick: u32) {
        let root = self.lines(Page::Settings);
        let (at, live) = (self.under.first().map_or(self.at, |u| u.1), self.page != Page::Settings);
        let names: Vec<_> = root.iter().map(|&l| { let (a, b) = self.says(l, c); (a, if l == Own { b } else { String::new() }) }).collect();
        side(s, &names, at, !live, color);
        let what = root[at];
        match if live { self.page } else if let To(p) = what { p } else { Page::Settings } {
            Page::Settings | Page::Folder | Page::Disk => {
                sheet(s, self.says(what, c).0, &[], usize::MAX, color, tick);
                let t = if what == To(Page::Folder) { c.dir.to_string_lossy().into_owned() } else { Self::about(what).into() };
                for (k, l) in wrapped(&t, 44).iter().take(8).enumerate() { text(s, RIGHT[0] + 16, RIGHT[1] + 40 + k as i32 * 14, l, PALE); }
            }
            p => self.page(s, p, if live { self.at } else { usize::MAX }, c, color, tick),
        }
    }
    fn page(&self, s: &mut Screen, page: Page, at: usize, c: &Config, color: u32, tick: u32) {
        let line = |a: &str, b: &str| (a.to_string(), b.to_string());
        let title = self.says(To(page), c).0;
        let mut about = "";
        match page {
            Page::Pad => {
                let name = |k: usize| {
                    let n = match c.pads[self.kind][k] { 0 => USUAL[self.kind][k], n => n - 1 } as usize;
                    let name = if self.kind == 0 { tr(XBOX[n & 15]).to_string() } else { say!("BOUTON {}", n + 1) };
                    if c.auto >> k & 1 != 0 { format!("{} + {name}", tr("TIR AUTO")) } else { name }
                };
                let mut l: Vec<_> = (0..8).map(|k| (tr(BUTTONS[k]).to_string(), if self.waiting && k == at { tr("APPUYEZ...").into() } else { name(k) })).collect();
                l.push(line(tr("REMETTRE A ZERO"), ""));
                sheet(s, title, &l, at, color, tick);
                about = tr("ENTREE: CHANGER  GAUCHE OU DROITE: TIR AUTO");
            }
            Page::Keys => {
                let mut l: Vec<_> = (0..BUTTONS.len()).map(|b| (tr(BUTTONS[b]).to_string(), if self.waiting && b == at { tr("APPUYEZ...").into() } else { key_name(if c.keys[b] != 0 { c.keys[b] } else { crate::win::usual(PLACES[b]) }) })).collect();
                l.push(line(tr("REMETTRE A ZERO"), ""));
                sheet(s, title, &l, at, color, tick);
                about = tr("ENTREE, PUIS LA NOUVELLE TOUCHE");
            }
            Page::Help => help(s, title, color, tick),
            Page::Account => {
                let blink = |k: usize| if at == k && tick / 20 % 2 == 0 { "_" } else { "" };
                let end = |t: String| { let n = t.chars().count(); t.chars().skip(n.saturating_sub(22)).collect::<String>() };
                if c.token.is_empty() {
                    sheet(s, title, &[(tr("NOM").into(), end(format!("{}{}", self.user, blink(0)))), (tr("MOT DE PASSE").into(), end(format!("{}{}", "*".repeat(self.pass.chars().count()), blink(1)))), line(tr("SE CONNECTER"), "")], at, color, tick);
                } else { sheet(s, title, &[line(tr("SE DECONNECTER"), &c.user)], if at == usize::MAX { at } else { 0 }, color, tick); }
                middle(s, RIGHT[0] + RIGHT[2] / 2, 180, &c.said, GOLD);
                about = tr("LE MOT DE PASSE N'EST PAS CONSERVE");
            }
            _ => {
                let lines = self.lines(page);
                let l: Vec<_> = lines.iter().map(|&k| { let (a, b) = self.says(k, c); (a.to_string(), b) }).collect();
                sheet(s, title, &l, at, color, tick);
                // Volumes are seen better than read.
                for (k, l) in lines.iter().enumerate() {
                    let v = match l { Volume => c.volume, Fm => c.fm, Psg => c.psg, Dac => c.dac, _ => continue } as i32;
                    for n in 0..10 { rect(s, RIGHT[0] + RIGHT[2] - 160 + n * 9, RIGHT[1] + 36 + k as i32 * pitch(lines.len()), 7, 8, if n < v { if k == at { WHITE } else { color } } else { BLACK }); }
                }
                if let Some(&l) = lines.get(at) { about = Self::about(l); }
            }
        }
        middle(s, RIGHT[0] + RIGHT[2] / 2, RIGHT[1] + RIGHT[3] - 18, about, PALE);
    }
}

/// Writes a message at the bottom left of a finished picture, `w` dots wide.
pub fn stamp(dots: &mut [u32], w: usize, t: &str) {
    let h = (dots.len() / w) as i32;
    // A long one is written smaller.
    let size = (h / 240).min(w as i32 / (t.chars().count() as i32 * 8 + 20)).max(1);
    fill(dots, w, 8 * size, h - 20 * size, (t.chars().count() as i32 * 8 + 4) * size, 12 * size, BLACK);
    for (k, c) in t.chars().enumerate() { letter(dots, w, (10 + k as i32 * 8) * size, h - 18 * size, fold(c), WHITE, size); }
}

/// Pictures of the achievements by name; none when they cannot be had.
pub type Badges = HashMap<String, Option<(usize, Vec<u32>)>>;
/// An achievement just won: slides in at the top, stays, and leaves.
pub struct Toast { pub title: String, pub text: String, pub badge: String, pub at: u32 }
impl Toast {
    const MOVE: u32 = 20;
    const STAY: u32 = 240;
    pub fn new(title: String, text: String, badge: String) -> Toast { Toast { title, text, badge, at: 0 } }
    /// Over a finished picture, `w` dots wide; false once it is over.
    pub fn draw(&mut self, dots: &mut [u32], w: usize, badges: &Badges) -> bool {
        let (wide, size) = (w as i32, (dots.len() as i32 / w as i32 / 240).max(1));
        // On a narrow window the end of the words goes.
        let n = (((wide / size - 60) / 8).max(4) as usize).min(self.title.chars().count().max(self.text.chars().count()).clamp(16, 38));
        let (tw, th) = ((n as i32 * 8 + 48) * size, 40 * size);
        let shown = slow(self.at + 1, Self::MOVE) - slow(self.at.saturating_sub(Self::MOVE + Self::STAY), Self::MOVE);
        let (x, y) = ((wide - tw) / 2, (shown * (th + 8 * size) as f32) as i32 - th);
        fill(dots, w, x - size, y - size, tw + 2 * size, th + 2 * size, GOLD);
        fill(dots, w, x, y, tw, th, BLACK);
        match badges.get(&self.badge) {
            Some(Some((bw, b))) => paste(dots, w, [x + 4 * size, y + 4 * size, 32 * size, 32 * size], b, *bw),
            _ => letter(dots, w, x + 8 * size, y + 8 * size, STAR, GOLD, 3 * size),
        }
        for (t, dy, c) in [(&self.title, 9, GOLD), (&self.text, 23, WHITE)] {
            for (k, ch) in fitted(t, n, Some(self.at)).chars().enumerate() { letter(dots, w, x + (42 + k as i32 * 8) * size, y + dy * size, fold(ch), c, size); }
        }
        self.at += 1;
        self.at < 2 * Self::MOVE + Self::STAY
    }
}

/// The picture kept with a state, of the size of the screen of the console.
pub struct Slot { pub shot: Vec<u32>, pub wide: usize, /** Seconds since then. */ pub age: u64 }
pub type Slots = [Option<Slot>; SLOTS];
fn ago(age: u64) -> String { match age { 0..60 => tr("A L'INSTANT").into(), a @ 60..3600 => say!("IL Y A {} MIN", a / 60), a @ 3600..86400 => say!("IL Y A {} H", a / 3600), a => say!("IL Y A {} J", a / 86400) } }

/// Two notes go up when a state is saved, down when it comes back, for `n` samples of `rate` a second.
pub fn chime(up: bool, rate: u32) -> Vec<[i16; 2]> {
    let n = rate / 5;
    (0..n).map(|k| {
        let first = k < n / 3;
        let t = (if first { k } else { k - n / 3 }) as f32 / rate as f32;
        let v = (t * if first == up { 784.0 } else { 1175.0 } * std::f32::consts::TAU).sin() * (-t * 22.0).exp() * 5000.0;
        [v as i16; 2]
    }).collect()
}

/// From 0 to 1, slower and slower.
fn slow(at: u32, n: u32) -> f32 { let t = 1.0 - (at as f32 / n as f32).min(1.0); 1.0 - t * t * t }
fn pop(open: u32, k: usize) -> f32 { let t = ((open as f32 - k as f32 * 2.0) / 16.0).clamp(0.0, 1.0) - 1.0; 1.0 + 2.7 * t * t * t + 1.7 * t * t }
fn between(a: [i32; 4], b: [i32; 4], t: f32) -> [i32; 4] { std::array::from_fn(|k| a[k] + ((b[k] - a[k]) as f32 * t).round() as i32) }

/// Over the game: the picture shrinks into a card when a state is saved, and grows out of it when it comes back.
/// Each picture comes with its width.
pub struct Effect { save: bool, slot: usize, before: (Vec<u32>, usize), after: (Vec<u32>, usize), at: u32 }
impl Effect {
    /// Pictures for the card to move, for it to be read, and to leave.
    const MOVE: u32 = 24;
    const STAY: u32 = 80;
    const LEAVE: u32 = 14;
    pub fn saved(slot: usize, shot: (Vec<u32>, usize)) -> Effect { Effect { save: true, slot, before: (vec![], 0), after: shot, at: 0 } }
    /// From the picture that is left to the one of the state.
    pub fn loaded(slot: usize, mut before: (Vec<u32>, usize), after: (Vec<u32>, usize)) -> Effect { tint(&mut before.0, 0, 128); Effect { save: false, slot, before, after, at: 0 } }
    /// The game waits until its picture is there.
    pub fn holds(&self) -> bool { !self.save && self.at < Self::MOVE }
    /// Over a finished picture, `w` dots wide; false once it is over.
    pub fn draw(&mut self, dots: &mut [u32], w: usize) -> bool {
        let (wide, h) = (w as i32, (dots.len() / w) as i32);
        let size = (h / 240).max(1);
        let color = CARD[self.slot % SLOTS];
        // The name goes below the card.
        let name = say!("ETAT {} {}", self.slot + 1, if self.save { tr("SAUVE") } else { tr("CHARGE") });
        let cw = (name.len() as i32 * 8 + 28) * size;
        let (bar, ch) = (16 * size, cw * h / wide);
        let away = slow((self.at + 1).saturating_sub(Self::MOVE + Self::STAY), Self::LEAVE);
        let x = wide - cw - 8 * size + (away * (cw + 12 * size) as f32) as i32;
        let (full, card) = ([0, 0, wide, h], [x, h - ch - bar - 8 * size, cw, ch]);
        let t = slow(self.at, Self::MOVE);
        let place = if self.save { between(full, card, t) } else { between(card, full, t * t) };
        if self.holds() {
            paste(dots, w, full, &self.before.0, self.before.1);
        }
        if self.save || self.holds() {
            let [x, y, cw, ch] = place;
            let edge = 2 * size;
            fill(dots, w, x - edge, y - edge, cw + 2 * edge, ch + 2 * edge, color);
            paste(dots, w, place, &self.after.0, self.after.1);
        }
        if !self.holds() && self.at >= Self::MOVE * 2 / 3 {
            let (x, y) = (card[0] - 2 * size, h - bar - 8 * size);
            fill(dots, w, x, y, cw + 4 * size, bar, color);
            fill(dots, w, x + 2 * size, y + 2 * size, cw, bar - 4 * size, BLACK);
            for (k, c) in name.chars().enumerate() { letter(dots, w, x + (8 + k as i32 * 8) * size, y + 4 * size, fold(c), WHITE, size); }
        }
        // A single soft flash.
        let flash = if self.save { 8u32.saturating_sub(self.at) * 14 } else { 0 };
        // Over nothing yet, it is as clear as it is weak.
        if flash > 0 { share(dots, w, |_, part| for d in part { *d = if *d >> 24 != 0 { (255 - flash) << 24 | WHITE } else { blend(*d, WHITE, flash) }; }); }
        self.at += 1;
        self.at < Self::MOVE + Self::STAY + Self::LEAVE
    }
}

/// Choice of a place for a state, over a paused game: cards that slide, the chosen one in front.
struct Picker { save: bool, at: usize, /** Where the cards are, on their way to `at`. */ glide: f32, tick: u32, refused: u32 }
impl Picker {
    fn new(save: bool, at: usize) -> Picker { Picker { save, at, glide: at as f32, tick: 0, refused: 0 } }
    /// The place chosen, or none to leave.
    fn update(&mut self, i: &Input, slots: &Slots) -> Option<Option<usize>> {
        self.tick += 1;
        self.refused = self.refused.saturating_sub(1);
        self.glide += (self.at as f32 - self.glide) * 0.25;
        if i.back { return Some(None); }
        if i.ok { if self.save || slots[self.at].is_some() { return Some(Some(self.at)); } self.refused = 16; }
        if i.right && self.at + 1 < SLOTS { self.at += 1; } else if i.left && self.at > 0 { self.at -= 1; }
        None
    }
    fn draw(&self, s: &mut Screen, slots: &Slots, shape: (usize, usize)) {
        for (y, h) in [(36, 26), (288, 48)] { rect(s, 0, y, W as i32, h, BLACK); rect(s, 0, y, W as i32, 1, CARD[self.at]); rect(s, 0, y + h - 1, W as i32, 1, CARD[self.at]); }
        middle(s, 320, 45, if self.save { tr("SAUVER L'ETAT") } else { tr("CHARGER L'ETAT") }, WHITE);
        // The farthest first: those in front cover them.
        let mut order: Vec<usize> = (0..SLOTS).collect();
        order.sort_by(|&a, &b| (b as f32 - self.glide).abs().total_cmp(&(a as f32 - self.glide).abs()));
        let high = 168.0;
        let wide = high * shape.0 as f32 / shape.1 as f32;
        for k in order {
            let d = k as f32 - self.glide;
            let near = 1.0 - d.abs().min(1.0);
            let grow = 0.52 + 0.48 * near - 0.05 * (d.abs() - 1.0).clamp(0.0, 3.0);
            // They come up one after the other; an empty one shakes its head.
            let up = (240.0 * (1.0 - slow(self.tick.saturating_sub(k as u32 * 3), 18))) as i32;
            let shake = if k == self.at && self.refused > 0 { [0, 4, 0, -4][self.refused as usize % 4] } else { 0 };
            let side = d.clamp(-1.0, 1.0) * wide * 0.78 + (d - d.clamp(-1.0, 1.0)) * wide * 0.4;
            let (w, h) = ((wide * grow) as i32, (high * grow) as i32);
            let (x, y) = (320 + side as i32 - w / 2 + shake, 174 - h / 2 + up);
            let edge = if near > 0.5 { 3 } else { 1 };
            rect(s, x - edge, y - edge, w + 2 * edge, h + 2 * edge, blend(EDGE, CARD[k], (near * 256.0) as u32));
            match &slots[k] {
                Some(l) => paste(s, PW, [x, y, w, h].map(|v| v * D), &l.shot, l.wide),
                None => { rect(s, x, y, w, h, PANEL); middle(s, x + w / 2, y + h / 2 - 4, tr("VIDE"), GREY); }
            }
            let dark = ((1.0 - near) * 130.0) as u32;
            shade(s, [x, y, w, h].map(|v| v * D), dark);
            rect(s, x, y, 14, 14, CARD[k]);
            glyph(s, x + 3, y + 3, b'1' + k as u8, BLACK, 1);
        }
        middle(s, 320, 296, &slots[self.at].as_ref().map_or(tr("EMPLACEMENT VIDE").into(), |l| ago(l.age)), WHITE);
        for k in 0..SLOTS { let on = k == self.at; rect(s, 320 - SLOTS as i32 * 6 + k as i32 * 12 + 2, 309, 8, 3, if on { CARD[k] } else { EDGE }); }
        middle(s, 320, 319, if self.save { tr("ENTREE:SAUVER ICI  ECHAP:RETOUR") } else { tr("ENTREE:CHARGER  ECHAP:RETOUR") }, GREY);
    }
}
/// The picture of a game among the menus.
pub fn picture(s: &mut Screen, from: &Source, (x, y, w, h): (usize, usize, usize, usize), dark: bool) {
    let d: Vec<u32> = (0..from.w * from.h).map(|k| { let c = from.small(k % from.w, k / from.w, from.w, from.h); if dark { c >> 2 & 0x3F3F3F } else { c } }).collect();
    paste(s, PW, [x, y, w, h].map(|v| (v * DOTS) as i32), &d, from.w);
}

/// Centred window.
fn menu(s: &mut Screen, title: &str, lines: &[(String, String)], at: usize, tick: u32) {
    // Closer lines when there are many.
    let tall = if lines.len() > 19 { 14 } else { 16 };
    let (w, h) = (336, 44 + lines.len() as i32 * tall);
    let (x, y) = ((W as i32 - w) / 2, (H as i32 - h) / 2);
    panel(s, x, y, w, h, GREY);
    middle(s, 320, y + 12, &fitted(title, 38, Some(tick)), GOLD);
    for (k, (name, value)) in lines.iter().enumerate() {
        let (ly, on) = (y + 32 + k as i32 * tall, k == at);
        if on { round(s, x + 6, ly - tall / 2 + 4, w - 12, tall, 4, EDGE); if tick / 16 % 4 != 3 { glyph(s, x + 12, ly, ARROW, GOLD, 1); } }
        let c = if on { WHITE } else { PALE };
        text(s, x + 26, ly, name, c);
        text(s, x + w - 14 - value.chars().count() as i32 * 8, ly, value, c);
    }
}

/// The two parts of the menus: what there is, and what is in it.
const LEFT: [i32; 4] = [12, 36, 226, 296];
const RIGHT: [i32; 4] = [246, 36, 382, 296];
/// Buttons one below the other, each with a word on its right. `live`: the player is there, not on the right.
fn side(s: &mut Screen, lines: &[(&str, String)], at: usize, live: bool, color: u32) {
    let [x, y, w, h] = LEFT;
    panel(s, x, y, w, h, if live { color } else { EDGE });
    for (k, (name, value)) in lines.iter().enumerate() {
        let (by, on) = (y + 12 + k as i32 * 30, k == at);
        round(s, x + 10, by, w - 20, 24, 6, if on && live { color } else { EDGE });
        if on && !live { round(s, x + 10, by, 5, 24, 2, color); }
        let c = if on && live { BLACK } else if on { WHITE } else { PALE };
        text(s, x + 20, by + 8, name, c);
        text(s, x + w - 18 - value.chars().count() as i32 * 8, by + 8, value, c);
    }
}
/// From a line to the next.
fn pitch(n: usize) -> i32 { (222 / n.max(1) as i32).min(24) }
/// The part on the right: lines with their values. `at`: past the end when the player is not there.
fn sheet(s: &mut Screen, title: &str, lines: &[(String, String)], at: usize, color: u32, tick: u32) {
    let ([x, y, w, h], tall) = (RIGHT, pitch(lines.len()));
    panel(s, x, y, w, h, if at < lines.len() { color } else { EDGE });
    text(s, x + 16, y + 12, &fitted(title, 43, Some(tick)), GOLD);
    rect(s, x + 16, y + 25, w - 32, 1, EDGE);
    for (k, (name, value)) in lines.iter().enumerate() {
        let (ly, on) = (y + 36 + k as i32 * tall, k == at);
        if on { round(s, x + 8, ly - tall / 2 + 4, w - 16, tall, 5, EDGE); round(s, x + 8, ly - tall / 2 + 4, 4, tall, 2, color); }
        text(s, x + 20, ly, name, if on { WHITE } else { PALE });
        text(s, x + w - 18 - value.chars().count() as i32 * 8, ly, value, if on { WHITE } else if value == tr("NON") { GREY } else { color });
    }
}
fn help(s: &mut Screen, title: &str, color: u32, tick: u32) { sheet(s, title, &HELP.map(|l| (tr(l.0).to_string(), tr(l.1).to_string())), usize::MAX, color, tick); }
/// Keys and what they do, `KEY:WORDS` two spaces apart, each key in its cap.
fn hints(s: &mut Screen, mut x: i32, y: i32, t: &str) {
    for part in t.split("  ") {
        let Some((key, does)) = part.split_once(':') else { continue };
        let w = key.len() as i32 * 8 + 8;
        round(s, x, y - 3, w, 14, 3, EDGE);
        text(s, x + 4, y, key, WHITE);
        text(s, x + w + 5, y, does, PALE);
        x += w + does.len() as i32 * 8 + 17;
    }
}

/// The achievements of the game, the chosen one on top with its picture.
struct Trophies { at: usize, tick: u32 }
impl Trophies {
    const ROWS: usize = 14;
    fn draw(&self, s: &mut Screen, book: &Book, badges: &Badges) {
        panel(s, 60, 20, 520, 320, GREY);
        let Some(t) = book.list.get(self.at) else { return };
        rect(s, 76, 34, 68, 68, if t.got { GOLD } else { EDGE });
        rect(s, 78, 36, 64, 64, BLACK);
        if let Some(Some((w, b))) = badges.get(&t.badge) { paste(s, PW, [78, 36, 64, 64].map(|v| v * D), b, *w); }
        text(s, 156, 38, &fitted(&t.title, 50, Some(self.tick)), if t.got { GOLD } else { WHITE });
        text(s, 156, 54, &fitted(&t.text, 50, Some(self.tick)), PALE);
        let state = if t.got { tr("GAGNE").into() } else if let Some(t) = &t.trigger { t.measured.filter(|m| m.1 > 0).map_or(tr("A GAGNER").into(), |(n, of)| say!("{} SUR {}", n.min(of), of)) } else { tr("NON PRIS EN CHARGE").to_string() };
        text(s, 156, 74, &say!("{} POINTS   {}", t.points, state), GREY);
        // How much of the game is done.
        let (got, all) = (book.got(), book.list.len());
        rect(s, 156, 92, 400, 6, EDGE);
        rect(s, 156, 92, (400 * got / all) as i32, 6, GOLD);
        let top = self.at.saturating_sub(Self::ROWS / 2).min(all.saturating_sub(Self::ROWS));
        for (row, t) in book.list.iter().skip(top).take(Self::ROWS).enumerate() {
            let (y, on) = (114 + row as i32 * 15, top + row == self.at);
            if on { rect(s, 70, y - 3, 500, 14, EDGE); }
            glyph(s, 78, y, STAR, if t.got { GOLD } else { EDGE }, 1);
            text(s, 94, y, &fitted(&t.title, 52, None), if on { WHITE } else if t.got { PALE } else { GREY });
            let p = t.points.to_string();
            text(s, 560 - p.len() as i32 * 8, y, &p, GREY);
        }
        middle(s, 320, 327, &say!("{} SUR {}", got, all), GREY);
    }
}

/// The cheat codes of the game: one per line, then the one being typed.
#[derive(Default)]
struct Codes { at: usize, typed: String, bad: bool }
impl Codes {
    /// As many as the screen holds.
    const MOST: usize = 14;
    /// True once left.
    fn update(&mut self, i: &Input, codes: &mut Cheats) -> bool {
        if i.back { return true; }
        let l = &mut codes.0;
        if self.at < l.len() {
            if i.key == Some(0x2E) { l.remove(self.at); return false; }
            if i.ok || i.left || i.right { l[self.at].on ^= true; }
        } else if l.len() < Self::MOST {
            if i.erase { self.typed.pop(); }
            if !i.text.is_empty() || i.erase { self.bad = false; }
            if self.typed.len() < 64 { self.typed += &i.text.replace(|c: char| !c.is_ascii_graphic() && c != ' ', ""); }
            if i.ok && !self.typed.is_empty() {
                // Some codes come in several parts.
                let new: Option<Vec<_>> = self.typed.split([' ', '+', ',']).filter(|t| !t.is_empty()).map(Code::new).collect();
                match new { Some(n) if l.len() + n.len() <= Self::MOST => { l.extend(n); self.typed.clear(); self.at = l.len(); } _ => self.bad = true }
                return false;
            }
        }
        self.at = step(self.at.min(l.len()), l.len() + 1, i);
        false
    }
    fn draw(&self, s: &mut Screen, codes: &Cheats, tick: u32) {
        let end = self.typed.to_ascii_uppercase();
        let new = if self.typed.is_empty() && self.at < codes.0.len() { String::new() } else { format!("{}{}", &end[end.len().saturating_sub(18)..], if tick / 20 % 2 == 0 { "_" } else { " " }) };
        let mut l: Vec<_> = codes.0.iter().map(|c| (c.text.clone(), if c.on { tr("OUI") } else { tr("NON") }.to_string())).collect();
        l.push((if l.len() < Self::MOST { tr("NOUVEAU CODE") } else { tr("LISTE PLEINE") }.into(), if l.len() < Self::MOST { new } else { String::new() }));
        menu(s, tr("CODES DE TRICHE"), &l, self.at, tick);
        let (t, c) = if self.bad { (tr("CODE INCONNU. EXEMPLES: ABCD-EFGH, FFFE12:0009"), GOLD) } else { (tr("ENTREE:OUI OU NON  SUPPR:EFFACER  ECHAP:RETOUR"), PALE) };
        middle(s, 320, 324, t, c);
        middle(s, 320, 340, tr("PAS DE SUCCES TANT QU'UN CODE EST ACTIF"), GREY);
    }
}

#[derive(PartialEq, Debug)]
pub enum Choice { Stay, Resume, Save(usize), Load(usize), Reset, Quit }
/// Menu shown over a paused game.
pub struct Pause { at: usize, settings: Option<Settings>, picker: Option<Picker>, trophies: Option<Trophies>, page: Option<Codes>, /** Cheat codes, that the player may have changed. */ pub codes: Cheats, slots: Slots, slot: usize, from_launcher: bool, /** Colour of its region. */ color: u32, /** Starting again was asked once. */ sure: bool }
impl Pause {
    /// `slot`: the last place used.
    pub fn new(from_launcher: bool, slots: Slots, slot: usize, codes: Cheats, kind: u8) -> Pause { Pause { color: REGION[kind as usize & 3], sure: false, at: 0, settings: None, picker: None, trophies: None, page: None, codes, slots, slot, from_launcher } }
    pub fn update(&mut self, i: &Input, c: &mut Config, book: &Book) -> Choice {
        if i.f1 { return Choice::Resume; }
        if let Some(p) = &mut self.settings { if p.update(i, c) { self.settings = None; } return Choice::Stay; }
        if let Some(p) = &mut self.page { if p.update(i, &mut self.codes) { self.page = None; } return Choice::Stay; }
        if let Some(t) = &mut self.trophies {
            t.tick += 1;
            let (at, last) = (t.at, book.list.len().saturating_sub(1));
            t.at = if i.page_down { (at + Trophies::ROWS).min(last) } else if i.page_up { at.saturating_sub(Trophies::ROWS) } else { step(at.min(last), last + 1, i) };
            if t.at != at { t.tick = 0; }
            if i.back { self.trophies = None; }
            return Choice::Stay;
        }
        if let Some(p) = &mut self.picker {
            let save = p.save;
            return match p.update(i, &self.slots) {
                None => Choice::Stay,
                Some(None) => { self.picker = None; Choice::Stay }
                Some(Some(k)) => if save { Choice::Save(k) } else { Choice::Load(k) },
            };
        }
        if i.back { return Choice::Resume; }
        if i.ok {
            match self.at {
                0 => return Choice::Resume,
                1 | 2 => { self.picker = Some(Picker::new(self.at == 1, self.slot)); return Choice::Stay; }
                3 => { if !book.list.is_empty() { self.trophies = Some(Trophies { at: 0, tick: 0 }); } }
                4 => self.page = Some(Codes { at: self.codes.0.len(), ..Codes::default() }),
                5 => self.settings = Some(Settings::new(false)),
                6 => self.settings = Some(Settings::controls()),
                // Twice: what was not saved is lost.
                7 => { if self.sure { return Choice::Reset; } self.sure = true; }
                _ => return Choice::Quit,
            }
            return Choice::Stay;
        }
        let at = self.at;
        self.at = step(at, 9, i);
        self.sure &= self.at == at;
        Choice::Stay
    }
    /// The picture of the achievement being read.
    pub fn badge<'a>(&self, book: &'a Book) -> Option<&'a str> { Some(&book.list.get(self.trophies.as_ref()?.at)?.badge) }
    /// Over the picture of the game, `now`. `shape`: that of the pictures of the states.
    pub fn draw(&self, s: &mut Screen, c: &Config, title: &str, now: &Source, shape: (usize, usize), (book, badges): (&Book, &Badges), tick: u32) {
        if let Some(p) = &self.picker { return p.draw(s, &self.slots, shape); }
        if let Some(t) = &self.trophies { return t.draw(s, book, badges); }
        if let Some(p) = &self.page { return p.draw(s, &self.codes, tick); }
        let color = self.color;
        shade(s, [0, 0, PW as i32, 30 * D], 150);
        rect(s, 0, 30, W as i32, 1, color);
        for (k, ch) in fitted(title, 38, Some(tick)).chars().enumerate() { glyph(s, 12 + k as i32 * 16, 8, fold(ch), WHITE, 2); }
        shade(s, [0, 338 * D, PW as i32, 22 * D], 150);
        if let Some(p) = &self.settings {
            hints(s, 12, 346, if p.page == Page::Settings { tr("ENTREE:CHOISIR  ECHAP:RETOUR  F1:REPRENDRE") } else { tr("GAUCHE DROITE:CHANGER  ECHAP:RETOUR  F1:REPRENDRE") });
            return p.draw(s, c, color, tick);
        }
        hints(s, 12, 346, tr("HAUT BAS:CHOISIR  ENTREE:VALIDER  F1:REPRENDRE"));
        let quit = if self.from_launcher { tr("RETOUR AU LANCEUR") } else { tr("QUITTER") };
        let names = [(tr("REPRENDRE"), "F1"), (tr("SAUVER L'ETAT"), "F5"), (tr("CHARGER L'ETAT"), "F7"), (tr("SUCCES"), ""), (tr("CODES DE TRICHE"), ""), (tr("REGLAGES"), ""), (tr("COMMANDES"), ""), (tr("RECOMMENCER"), ""), (quit, "")].map(|l| (l.0, l.1.to_string()));
        side(s, &names, self.at, true, color);
        let ([x, y, w, _], none) = (RIGHT, usize::MAX);
        let line = |a: &str, b: String| (a.to_string(), b);
        // What the line would give, before it is chosen.
        let says = match self.at {
            0 => {
                sheet(s, tr("LA PARTIE EST EN PAUSE"), &[], none, color, tick);
                rect(s, x + 38, y + 36, 306, 230, BLACK);
                picture(s, now, (x as usize + 40, y as usize + 38, 302, 226), false);
                return;
            }
            1 | 2 => {
                sheet(s, names[self.at].0, &[], none, color, tick);
                for (k, slot) in self.slots.iter().enumerate() {
                    let (cx, cy) = (x + 16 + k as i32 % 3 * 119, y + 40 + k as i32 / 3 * 116);
                    rect(s, cx - 1, cy - 1, 114, 86, if k == self.slot { CARD[k] } else { EDGE });
                    match slot { Some(l) => paste(s, PW, [cx, cy, 112, 84].map(|v| v * D), &l.shot, l.wide), None => { rect(s, cx, cy, 112, 84, BLACK); middle(s, cx + 56, cy + 38, tr("VIDE"), GREY); } }
                    rect(s, cx, cy, 14, 14, CARD[k]);
                    glyph(s, cx + 3, cy + 3, b'1' + k as u8, BLACK, 1);
                    if let Some(l) = slot { middle(s, cx + 56, cy + 92, &fitted(&ago(l.age), 14, None), PALE); }
                }
                return;
            }
            3 if book.list.is_empty() => { sheet(s, names[3].0, &[], none, color, tick); [if c.token.is_empty() { tr("CONNECTEZ-VOUS DANS LES REGLAGES") } else { tr("AUCUN SUCCES POUR CE JEU") }, ""] }
            3 => {
                let l: Vec<_> = book.list.iter().filter(|t| !t.got).take(8).map(|t| (fitted(&t.title, 36, None), t.points.to_string())).collect();
                sheet(s, &say!("{} SUR {}", book.got(), book.list.len()), &l, none, color, tick);
                rect(s, x + 16, y + 25, w - 32, 4, EDGE);
                rect(s, x + 16, y + 25, (w - 32) * book.got() as i32 / book.list.len() as i32, 4, GOLD);
                return;
            }
            4 => {
                let l: Vec<_> = self.codes.0.iter().map(|c| line(&c.text, if c.on { tr("OUI") } else { tr("NON") }.into())).collect();
                sheet(s, names[4].0, &l, none, color, tick);
                if !l.is_empty() { return; }
                [tr("AUCUN CODE. ENTREE POUR EN AJOUTER"), tr("PAS DE SUCCES TANT QU'UN CODE EST ACTIF")]
            }
            5 => {
                let p = Settings::new(false);
                let l = [Own, Filter, Wide, Melt, Volume, Cpu, Ahead, Six].map(|k| { let (a, b) = p.says(k, c); line(a, b) });
                return sheet(s, names[5].0, &l, none, color, tick);
            }
            6 => return help(s, names[6].0, color, tick),
            7 => { sheet(s, names[7].0, &[], none, color, tick); if self.sure { [tr("ENTREE ENCORE UNE FOIS POUR CONFIRMER"), ""] } else { [tr("LE JEU REPART DU DEBUT"), tr("CE QUI N'EST PAS SAUVE EST PERDU")] } }
            _ => { sheet(s, quit, &[], none, color, tick); [if c.resume { tr("LE JEU REPRENDRA ICI LA PROCHAINE FOIS") } else { tr("CE QUI N'EST PAS SAUVE EST PERDU") }, ""] }
        };
        for (k, l) in says.iter().enumerate() { text(s, x + 16, y + 40 + k as i32 * 16, l, if self.sure { GOLD } else { PALE }); }
    }
}

/// A television with the console below it; the place of the picture is returned. `on`: their lights.
fn television(s: &mut Screen, on: bool) -> (usize, usize, usize, usize) {
    let light = if on { 0xF03030 } else { 0x40202A };
    round(s, 318, 54, 316, 236, 10, 0x3A3D48);
    round(s, 320, 55, 312, 233, 9, 0x23252D);
    round(s, 327, 58, 298, 228, 5, BLACK);
    // The console: its round lid, the slot, the switches and the light.
    round(s, 388, 293, 176, 24, 7, 0x4A4D59);
    round(s, 389, 294, 174, 22, 6, 0x17181E);
    round(s, 440, 291, 72, 24, 12, 0x2B2D37);
    rect(s, 452, 299, 48, 4, BLACK);
    rect(s, 452, 306, 48, 1, 0x4A4D59);
    for x in [404, 416] { rect(s, x, 300, 6, 9, 0x5A5D6B); }
    rect(s, 526, 303, 24, 2, light);
    (330, 60, 292, 224)
}

pub struct Game {
    pub entry: Entry,
    /// Has a saved state: only known for the selected game.
    pub state: bool,
    /// So does the place where the player left it.
    pub left: bool,
}
#[derive(Clone, Copy)]
enum Action { Play, Go, Resume, Star, Mods }

enum View { List, Actions(usize), Settings(Settings), /** An empty page: the answer is awaited. */ Mods { page: Mods, at: usize }, /** `mods`: for them instead of the games. */ Folder { mods: bool, path: PathBuf, list: Vec<String>, at: usize } }
/// From its start, from where the player left, from its last saved state.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum From { Start, Left, State }
#[derive(PartialEq, Debug)]
pub enum Order { Nothing, Play(Entry, From), Ask(Entry, Ask), /** The settings changed. */ Keep, Rescan, Quit }

const TABS: [(&str, u32); 7] = [("TOUS", PALE), (KINDS[0], REGION[0]), (KINDS[1], REGION[1]), (KINDS[2], REGION[2]), (KINDS[3], REGION[3]), ("FAVORIS", GOLD), ("RECENTS", 0xF07A3C)];
/// Covers side by side.
const COLUMNS: usize = 4;
/// Of the games, by name, with their width; none when they cannot be had.
pub type Pictures = HashMap<String, Option<(usize, Vec<u32>)>>;

/// Colours of a few places of a picture, for the background: 4 across, 3 down.
type Mood = [[f32; 3]; 12];
fn mood(p: Option<&(usize, Vec<u32>)>, color: u32) -> Mood {
    std::array::from_fn(|k| {
        let mut sum = [0.0; 3];
        for n in 0..64 {
            let c = p.map_or(color, |(w, d)| { let h = d.len() / w; d[((k / 4 * 8 + n / 8) * h / 24) * w + (k % 4 * 8 + n % 8) * w / 32] });
            for (q, s) in sum.iter_mut().enumerate() { *s += (c >> (16 - q * 8) & 255) as f32; }
        }
        // Without a cover, the light comes from the top.
        let light = if p.is_some() { 0.42 } else { [0.34, 0.2, 0.1][k / 4] } / 64.0;
        sum.map(|s| s * light + 9.0)
    })
}
/// The background, from one row of dots to another.
fn wash(s: &mut Screen, m: &Mood, from: usize, to: usize) {
    let between = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) };
    // By squares of 4 dots: no one sees them.
    for (y, rows) in s[from * PW..to * PW].chunks_mut(PW * 4).enumerate() {
        let v = ((from + y * 4) as f32 / PH as f32 * 3.0 - 0.5).clamp(0.0, 2.0);
        let j = (v as usize).min(1);
        let line: [[f32; 3]; 4] = std::array::from_fn(|i| between(m[j * 4 + i], m[j * 4 + 4 + i], v - j as f32));
        let (first, rest) = rows.split_at_mut(PW);
        for (x, o) in first.chunks_mut(4).enumerate() {
            let u = (x as f32 * 16.0 / PW as f32 - 0.5).clamp(0.0, 3.0);
            let i = (u as usize).min(2);
            let c = between(line[i], line[i + 1], u - i as f32);
            o.fill((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32);
        }
        for r in rest.chunks_mut(PW) { r.copy_from_slice(first); }
    }
}
/// Words on lines of `n` letters at most.
fn wrapped(t: &str, n: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in t.split_whitespace() {
        match out.last_mut() { Some(l) if l.chars().count() + 1 + w.chars().count() <= n => { l.push(' '); l.push_str(w); } _ => out.push(w.chars().take(n).collect()) }
    }
    out
}
/// A game without a cover: a black box of that time with its name, in dots.
fn boxed(s: &mut Screen, [x, y, w, h]: [i32; 4], name: &str, color: u32) {
    curved(s, [x, y, w, h], 6, 0x3A3D48);
    curved(s, [x + 2, y + 2, w - 4, h - 4], 5, 0x14151B);
    // Too small to be read while it comes.
    if w < 60 || h < 80 { return; }
    for k in (12..w - 4).step_by(12) { fill(s, PW, x + k, y + 4, 1, h - 8, 0x23252F); }
    for k in (12..h - 4).step_by(12) { fill(s, PW, x + 4, y + k, w - 8, 1, 0x23252F); }
    fill(s, PW, x + 2, y + 14, w - 4, 6, color);
    let name = name.split(" (").next().unwrap_or(name);
    // Large letters when every word holds.
    let n = (w as usize - 12) / 16;
    let size = if name.split_whitespace().all(|w| w.chars().count() <= n) && wrapped(name, n).len() as i32 * 18 < h - 40 { 2 } else { 1 };
    let lines = wrapped(name, n * 2 / size as usize);
    let tall = 9 * size + 2;
    let n = lines.len().min(((h - 32) / tall) as usize);
    let top = y + 20 + (h - 20 - n as i32 * tall) / 2;
    for (k, l) in lines.iter().take(n).enumerate() {
        let left = x + (w - l.chars().count() as i32 * 8 * size) / 2;
        fill(s, PW, left - 4, top + k as i32 * tall - 2, l.chars().count() as i32 * 8 * size + 8, tall, 0x14151B);
        for (i, c) in l.chars().enumerate() { letter(s, PW, left + i as i32 * 8 * size, top + k as i32 * tall, fold(c), WHITE, size); }
    }
}
/// A picture as large as its place allows, over its shadow, in dots.
fn framed(s: &mut Screen, [x, y, w, h]: [i32; 4], (pw, d): &(usize, Vec<u32>), edge: Option<u32>) {
    let (pw, ph) = (*pw as i32, (d.len() / pw) as i32);
    let (fw, fh) = if pw * h > ph * w { (w, (ph * w / pw).max(1)) } else { ((pw * h / ph).max(1), h) };
    let (x, y) = (x + (w - fw) / 2, y + (h - fh) / 2);
    shade(s, [x + 5, y + 6, fw, fh], 120);
    if let Some(c) = edge { fill(s, PW, x - 4, y - 4, fw + 8, fh + 8, c); }
    paste(s, PW, [x, y, fw, fh], d, pw as usize);
}

pub struct Launcher {
    pub cfg: Config, pub games: Vec<Game>,
    /// Usual folder of the mods.
    pub mods: PathBuf,
    /// Pages of mods behind the one shown.
    under: Vec<(Mods, usize)>,
    /// Pages already read on GameBanana, the one being fetched while the list stays open, and ticks since the choice moved.
    seen: HashMap<u32, Mods>, peek: Option<u32>, rest: u32,
    /// What the installed mod chosen says of itself.
    own: Option<(PathBuf, mods::Card)>,
    /// Games of the current tab that match the search.
    shown: Vec<usize>, at: usize, tab: usize, search: String,
    view: View, /** Page of the description of a mod. */ read: usize, pub status: String, pub tick: u32,
    /// Ticks since the selection last moved.
    pub still: u32,
    /// Pictures since the tab was opened; first line of covers shown, on its way; colours of the background, on theirs.
    open: u32, slide: f32, mood: Mood,
}
/// Moves among `n` things on lines of `wide`.
fn walk(at: usize, n: usize, wide: usize, i: &Input) -> usize {
    let last = n.saturating_sub(1);
    if i.right { (at + 1).min(last) } else if i.left { at.saturating_sub(1) }
    else if i.down { if at + wide <= last { at + wide } else if at / wide < last / wide { last } else { at } }
    else if i.up { if at >= wide { at - wide } else { at } } else { at }
}
/// First line to show for the selected one to be in the middle of three.
fn first(at: usize, n: usize, wide: usize) -> usize { (at / wide).saturating_sub(1).min(n.div_ceil(wide).saturating_sub(3)) }


fn folders(p: &Path) -> Vec<String> {
    // Without a parent: the drives.
    if p.as_os_str().is_empty() { return ('A'..='Z').map(|d| format!("{d}:\\")).filter(|d| Path::new(d).is_dir()).collect(); }
    let mut l: Vec<String> = std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into()).collect();
    l.sort_by_key(|n| n.to_lowercase());
    l.insert(0, "..".into());
    l.insert(0, tr("CHOISIR CE DOSSIER").into());
    l
}

impl Launcher {
    pub fn new(cfg: Config, games: Vec<Game>) -> Launcher {
        let mut l = Launcher { cfg, games, mods: PathBuf::new(), under: vec![], seen: HashMap::new(), peek: None, rest: 0, own: None, shown: vec![], at: 0, tab: 0, search: String::new(), view: View::List, read: 0, status: String::new(), tick: 0, still: 0, open: 0, slide: 0.0, mood: mood(None, 0) };
        l.filter();
        if l.games.is_empty() { l.browse(false); }
        l
    }
    pub fn mods_dir(&self) -> PathBuf { if self.cfg.mods.as_os_str().is_empty() { self.mods.clone() } else { self.cfg.mods.clone() } }
    fn browse(&mut self, mods: bool) {
        let path = if !mods && self.cfg.dir.is_dir() { self.cfg.dir.clone() } else { PathBuf::new() };
        self.view = View::Folder { mods, list: folders(&path), path, at: 0 };
    }
    pub fn filter(&mut self) {
        let words: Vec<String> = self.search.to_lowercase().split_whitespace().map(String::from).collect();
        let keep = |g: &Game| {
            let name = g.entry.name.to_lowercase();
            words.iter().all(|w| name.contains(w)) && match self.tab { 0 => true, k @ 1..=4 => g.entry.kind as usize == k - 1, 5 => self.cfg.favorites.contains(&g.entry.id()), _ => self.cfg.recents.contains(&g.entry.id()) }
        };
        self.shown = (0..self.games.len()).filter(|&i| keep(&self.games[i])).collect();
        if self.tab == 6 { let r = &self.cfg.recents; let g = &self.games; self.shown.sort_by_cached_key(|&i| { let id = g[i].entry.id(); r.iter().position(|n| *n == id) }); }
        self.at = self.at.min(self.shown.len().saturating_sub(1));
        self.still = 0;
    }
    pub fn selected(&self) -> Option<&Game> { self.shown.get(self.at).map(|&i| &self.games[i]) }
    pub fn selected_mut(&mut self) -> Option<&mut Game> { self.shown.get(self.at).map(|&i| &mut self.games[i]) }
    /// What can be done with a game.
    fn actions(&self, g: &Game) -> Vec<(Action, &'static str)> {
        let mut l = vec![(Action::Play, tr("JOUER"))];
        if g.left && self.cfg.resume { l = vec![(Action::Go, tr("REPRENDRE LA PARTIE")), (Action::Play, tr("RECOMMENCER LE JEU"))]; }
        if g.state { l.push((Action::Resume, tr("REPRENDRE L'ETAT SAUVE"))); }
        l.push((Action::Star, if self.cfg.favorites.contains(&g.entry.id()) { tr("RETIRER DES FAVORIS") } else { tr("AJOUTER AUX FAVORIS") }));
        l.push((Action::Mods, "MODS..."));
        l
    }
    /// What GameBanana answered, unless the player went on to something else.
    pub fn found(&mut self, r: Result<Mods, String>) {
        if let Some(id) = self.peek.take() { if let Ok(p) = r { self.seen.insert(id, p); } return; }
        let View::Mods { page, at } = &mut self.view else { return };
        if !waits(page) { return; }
        match r { Ok(p) => (*page, *at) = (p, 0), Err(why) => { self.status = why; self.back(); } }
    }
    /// To the page of mods before this one, or to the games.
    fn back(&mut self) { self.view = self.under.pop().map_or(View::List, |(page, at)| View::Mods { page, at }); }
    /// A page of mods over the one shown.
    fn over(&mut self, page: Mods) { if let View::Mods { page: old, at } = std::mem::replace(&mut self.view, View::Mods { page, at: 0 }) { self.under.push((old, at)); } }
    /// What a line of a page of mods does.
    fn pick(&mut self, pick: Pick) -> Order {
        match pick {
            Pick::Back => self.back(),
            Pick::Disk => self.over(mods::disk(&self.mods_dir())),
            Pick::Folder => self.browse(true),
            Pick::Erase(path, n) => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                self.over(Mods { title: say!("EFFACER {} ?", name), list: vec![(tr("NON, LE GARDER").into(), Pick::Back), (say!("OUI, LIBERER {}", mods::size(n)), Pick::Remove(path))], card: None });
            }
            Pick::Remove(path) => {
                self.status = match mods::remove(&self.mods_dir(), &path) { Ok(()) => tr("MOD EFFACE, SES SAUVEGARDES RESTENT").into(), Err(why) => why };
                let dir = self.mods_dir();
                for (page, at) in &mut self.under {
                    if page.list.iter().any(|l| l.1 == Pick::Folder) { *page = mods::disk(&dir); }
                    page.list.retain(|l| !matches!(&l.1, Pick::Play(p, _) if !p.exists()));
                    *at = (*at).min(page.list.len().saturating_sub(1));
                }
                self.back();
            }
            Pick::Play(patch, _) => {
                let Some(mut entry) = self.selected().map(|g| g.entry.clone()) else { return Order::Nothing };
                (self.view, self.under) = (View::List, vec![]);
                self.played(entry.id());
                entry.patch = Some(patch);
                return Order::Play(entry, From::Start);
            }
            Pick::Ask(ask) => {
                let Some(entry) = self.selected().map(|g| g.entry.clone()) else { return Order::Nothing };
                self.status.clear();
                (self.read, self.peek) = (0, None);
                if let Some(p) = match &ask { Ask::Files(id, _) => self.seen.get(id).cloned(), _ => None } { self.over(p); return Order::Nothing; }
                // Once installed, the mods of the game take the place of the site.
                if matches!(ask, Ask::Install(..)) { (self.view, self.under) = (View::List, vec![]); }
                self.over(Mods { title: "GAMEBANANA".into(), list: vec![], card: None });
                return Order::Ask(entry, ask);
            }
        }
        Order::Nothing
    }
    fn played(&mut self, id: String) {
        self.cfg.recents.retain(|n| *n != id);
        self.cfg.recents.insert(0, id);
        self.cfg.recents.truncate(30);
    }
    /// Covers to look for, those on the screen and just below, once the player stops there.
    pub fn wanted(&self) -> Vec<String> {
        if !self.cfg.covers || self.still < 8 { return vec![]; }
        self.shown.iter().skip(first(self.at, self.shown.len(), COLUMNS) * COLUMNS).take(4 * COLUMNS).map(|&g| self.games[g].entry.name.clone()).collect()
    }

    pub fn update(&mut self, i: &Input) -> Order {
        self.tick = self.tick.wrapping_add(1);
        self.still = self.still.saturating_add(1);
        self.open = self.open.saturating_add(1);
        self.slide += (first(self.at, self.shown.len(), COLUMNS) as f32 - self.slide) * 0.25;
        if i.f1 {
            match self.view { View::List | View::Actions(_) => self.view = View::Settings(Settings::new(true)), View::Settings(_) => self.view = View::List, _ => {} }
            return Order::Nothing;
        }
        match &mut self.view {
            View::Settings(p) => {
                // The launcher adds the folder below the shared settings.
                if p.page == Page::Settings && i.menu { self.browse(false); return Order::Nothing; }
                if p.update(i, &mut self.cfg) { self.view = View::List; return Order::Nothing; }
                if p.page == Page::Folder { self.browse(false); return Order::Nothing; }
                if p.page == Page::Disk { self.under.clear(); self.view = View::Mods { page: mods::disk(&self.mods_dir()), at: 0 }; }
            }
            View::Folder { mods, path, list, at } => {
                let n = list.len();
                if i.back { if *mods { self.view = View::Mods { page: mods::disk(&self.mods_dir()), at: 0 }; return Order::Nothing; } self.view = View::List; if self.games.is_empty() { return Order::Quit; } return Order::Nothing; }
                if i.page_down { *at = (*at + 10).min(n.saturating_sub(1)); } else if i.page_up { *at = at.saturating_sub(10); } else { *at = step(*at, n, i); }
                if i.ok && n > 0 {
                    let drives = path.as_os_str().is_empty();
                    match (*at, drives) {
                        (0, false) if *mods => {
                            // A folder of its own: the player's files are not mixed with the mods.
                            let to = if path.file_name().is_some_and(|n| n == "mk-1601native-mods") { path.clone() } else { path.join("mk-1601native-mods") };
                            match mods::relocate(&self.mods_dir(), &to) { Ok(()) => { self.status = tr("MODS DEPLACES").into(); self.cfg.mods = to; } Err(why) => self.status = why }
                            self.view = View::Mods { page: mods::disk(&self.mods_dir()), at: 0 };
                            return Order::Keep;
                        }
                        (0, false) => { self.cfg.dir = path.clone(); self.view = View::List; return Order::Rescan; }
                        (1, false) => *path = path.parent().map(PathBuf::from).unwrap_or_default(),
                        _ => *path = path.join(&list[*at]),
                    }
                    *list = folders(path);
                    *at = 0;
                }
            }
            View::Mods { page, at } => {
                let (n, old) = (page.list.len(), *at);
                if i.back { self.back(); return Order::Nothing; }
                if i.ok && n > 0 { let pick = page.list[*at].1.clone(); return self.pick(pick); }
                // Suppr, or Tab, erases the mod chosen; a patch beside the game is not ours.
                if i.key == Some(0x2E) || i.menu {
                    if let Some((_, Pick::Play(p, n) | Pick::Erase(p, n))) = page.list.get(*at).cloned() { if mods::holds(&self.mods_dir(), &p) { return self.pick(Pick::Erase(p, n)); } }
                    return Order::Nothing;
                }
                // A long description turns its pages.
                if page.card.is_some() && (i.page_down || i.page_up) { self.read = if i.page_down { self.read + 1 } else { self.read.saturating_sub(1) }; return Order::Nothing; }
                if i.page_down { *at = (*at + 10).min(n.saturating_sub(1)); } else if i.page_up { *at = at.saturating_sub(10); } else { *at = step(*at, n, i); }
                // Half a second on a mod brings its page, without leaving the list.
                self.rest = if *at == old { self.rest.saturating_add(1) } else { 0 };
                match page.list.get(*at).map(|l| l.1.clone()) {
                    Some(Pick::Play(p, _) | Pick::Erase(p, _)) if self.own.as_ref().is_none_or(|o| o.0 != p) => self.own = Some((p.clone(), mods::card(&p).unwrap_or(mods::Card { text: tr("Ce mod n'a ni image ni description : il ne vient pas du lanceur.").into(), ..Default::default() }))),
                    Some(Pick::Ask(Ask::Files(id, title))) if self.rest == 30 && self.peek.is_none() && !self.seen.contains_key(&id) => {
                        let Some(entry) = self.selected().map(|g| g.entry.clone()) else { return Order::Nothing };
                        self.peek = Some(id);
                        return Order::Ask(entry, Ask::Files(id, title));
                    }
                    _ => {}
                }
            }
            View::Actions(k) => {
                let k = *k;
                let Some(g) = self.selected() else { self.view = View::List; return Order::Nothing };
                let list = self.actions(g);
                let (id, entry) = (g.entry.id(), g.entry.clone());
                self.view = if i.back || i.ok { View::List } else { View::Actions(step(k, list.len(), i)) };
                if i.ok {
                    let action = list[k.min(list.len() - 1)].0;
                    match action {
                        Action::Play | Action::Go | Action::Resume => {
                            self.played(id);
                            return Order::Play(entry, match action { Action::Go => From::Left, Action::Resume => From::State, _ => From::Start });
                        }
                        Action::Mods => { self.under.clear(); self.view = View::Mods { page: mods::local(&entry, &self.mods_dir()), at: 0 }; }
                        Action::Star => {
                            if self.cfg.favorites.contains(&id) { self.cfg.favorites.retain(|n| *n != id); } else { self.cfg.favorites.push(id); }
                            self.filter();
                        }
                    }
                }
            }
            View::List => {
                let (at, tab) = (self.at, self.tab);
                let last = self.shown.len().saturating_sub(1);
                if i.menu { self.view = View::Settings(Settings::new(true)); return Order::Nothing; }
                if i.back { if self.search.is_empty() { return Order::Quit; } self.search.clear(); self.filter(); }
                if i.erase { self.search.pop(); self.filter(); }
                if !i.text.is_empty() { self.search += &i.text; self.at = 0; self.filter(); }
                if i.page_down { self.tab = (self.tab + 1) % TABS.len(); } else if i.page_up { self.tab = (self.tab + TABS.len() - 1) % TABS.len(); }
                if self.tab != tab { (self.at, self.slide, self.open) = (0, 0.0, 0); self.filter(); return Order::Nothing; }
                self.at = walk(self.at, last + 1, COLUMNS, i);
                if self.at != at { self.still = 0; }
                if i.ok && !self.shown.is_empty() { self.status.clear(); self.view = View::Actions(0); }
            }
        }
        Order::Nothing
    }

    /// `preview`: the selected game being played, or why it cannot be. `art`: covers.
    pub fn draw(&mut self, s: &mut Screen, preview: Result<&Source, &str>, art: &Pictures) {
        let w = W as i32;
        let kind = self.selected().map_or(0, |g| g.entry.kind);
        let color = REGION[kind as usize];
        let picture_of = |g: &Game| art.get(&g.entry.name).and_then(|p| p.as_ref());
        // The room takes the colours of the game.
        let cover = self.selected().and_then(picture_of);
        for (m, to) in self.mood.iter_mut().flatten().zip(mood(cover, color).iter().flatten()) { *m += (to - *m) * 0.08; }
        wash(s, &self.mood, 0, PH);
        // The selected one last: it covers its neighbours.
        let from = self.slide.floor() as usize * COLUMNS;
        let near = |k: &usize| *k != self.at;
        for k in (from..(from + 4 * COLUMNS).min(self.shown.len())).filter(near).chain((!self.shown.is_empty()).then_some(self.at)) {
            let g = &self.games[self.shown[k]];
            let on = k == self.at;
            let (cx, cy) = ((8 + (k % COLUMNS) as i32 * 74 + 36) * D, 56 * D + (((k / COLUMNS) as f32 - self.slide) * 92.0 * D as f32) as i32 + 46 * D);
            let grow = if on { 1.0 + 0.13 * slow(self.still, 12) } else { 1.0 } * if matches!(self.view, View::List) { pop(self.open, k.saturating_sub(from)) } else { 1.0 };
            let (tw, th) = ((62.0 * D as f32 * grow) as i32, (86.0 * D as f32 * grow) as i32);
            if th < 24 { continue; }
            let place = [cx - tw / 2, cy - th / 2, tw, th];
            // Its edge breathes.
            let own = REGION[g.entry.kind as usize];
            let edge = on.then(|| blend(own, WHITE, (64.0 + 64.0 * (self.tick as f32 * 0.08).sin()) as u32));
            match picture_of(g) {
                Some(p) => framed(s, place, p, edge),
                None => {
                    if let Some(c) = edge { curved(s, [place[0] - 4, place[1] - 4, tw + 8, th + 8], 8, c); }
                    boxed(s, place, &g.entry.name, own);
                }
            }
            if self.cfg.favorites.contains(&g.entry.id()) { curved(s, [cx + tw / 2 - 22, cy - th / 2 - 4, 26, 26], 13, BLACK); letter(s, PW, cx + tw / 2 - 17, cy - th / 2 + 1, STAR, GOLD, 2); }
        }
        if self.shown.is_empty() { middle(s, 155, 180, tr("AUCUN JEU ICI"), PALE); }
        // Where the list is.
        let lines = self.shown.len().div_ceil(COLUMNS);
        if lines > 3 { let h = (270 * 3 / lines as i32).max(10); round(s, 308, 60, 3, 270, 1, BLACK); round(s, 308, 60 + ((270 - h) as f32 * self.slide / (lines - 3) as f32) as i32, 3, h, 1, color); }
        // Covers go under both ends of the screen.
        wash(s, &self.mood, 0, 54 * DOTS);
        shade(s, [0, 0, PW as i32, 30 * D], 150);
        rect(s, 0, 30, w, 1, color);
        for (k, c) in "MK-1601NATIVE".chars().enumerate() { glyph(s, 12 + k as i32 * 17, 8, c as u8, if k < 7 { color } else { WHITE }, 2); }
        let count = say!("{} JEUX", self.shown.len());
        text(s, w - 12 - count.len() as i32 * 8, 12, &count, PALE);
        let mut x = 8;
        for (k, &(t, c)) in TABS.iter().enumerate() {
            let t = tr(t);
            let width = t.len() as i32 * 8 + 10;
            if k == self.tab { round(s, x, 37, width, 14, 7, c); }
            text(s, x + 5, 40, t, if k == self.tab { BLACK } else { PALE });
            x += width + 3;
        }
        let (px, py, pw, ph) = television(s, preview.is_ok());
        match preview {
            Ok(p) => picture(s, p, (px, py, pw, ph), false),
            Err(why) => for (k, l) in why.lines().enumerate() { middle(s, (px + pw / 2) as i32, (py + ph / 2) as i32 - 4 + k as i32 * 12, l, GREY); },
        }
        wash(s, &self.mood, 332 * DOTS, PH);
        if let Some(g) = self.selected() {
            let label = tr(KINDS[kind as usize]);
            text(s, 312, 324, &fitted(&g.entry.name, 32.min(38 - label.len()), Some(self.still)), WHITE);
            round(s, 632 - label.len() as i32 * 8 - 8, 321, label.len() as i32 * 8 + 8, 14, 4, color);
            text(s, 628 - label.len() as i32 * 8, 324, label, BLACK);
        }
        shade(s, [0, 338 * D, PW as i32, 22 * D], 150);
        let help = match &self.view {
            View::Settings(Settings { page: Page::Settings, .. }) => tr("ENTREE:CHOISIR  ECHAP:RETOUR  F1:FERMER"), View::Settings(_) => tr("GAUCHE DROITE:CHANGER  ECHAP:RETOUR  F1:FERMER"),
            View::Mods { page, .. } if page.card.is_some() => tr("ENTREE:INSTALLER  PAGE SUIV:LIRE  ECHAP:RETOUR"), View::Mods { .. } => tr("ENTREE:CHOISIR  SUPPR:EFFACER  ECHAP:RETOUR"),
            View::Actions(_) | View::Folder { .. } => tr("ENTREE:CHOISIR  ECHAP:RETOUR"),
            View::List if !self.search.is_empty() => tr("ENTREE:JOUER  ECHAP:EFFACER"),
            View::List => tr("ENTREE:JOUER  PAGE:ONGLETS  F1:REGLAGES  LETTRES:CHERCHER") };
        if self.status.is_empty() { hints(s, 12, 346, help); } else { text(s, 12, 346, &fitted(&self.status, 48, Some(self.tick)), GOLD); }
        let find = format!("{}{}", fitted(&self.search, 18, None), if self.tick / 20 % 2 == 0 { "_" } else { " " });
        if !self.search.is_empty() { text(s, w - 12 - (find.chars().count() as i32 + 10) * 8, 346, &say!("CHERCHER: {}", find), WHITE); }
        if !matches!(self.view, View::List) { shade(s, [0, 31 * D, PW as i32, 307 * D], 130); }
        match &self.view {
            View::List => {}
            View::Settings(p) => p.draw(s, &self.cfg, color, self.tick),
            View::Actions(k) => {
                let Some(g) = self.selected() else { return };
                let list = self.actions(g);
                let y = 92 + ((1.0 - slow(self.still, 10)) * 16.0) as i32;
                panel(s, 110, y, 420, if list.len() > 4 { 190 } else { 170 }, color);
                let place = [130, y + 14, 102, 142].map(|v| v * D);
                match cover { Some(p) => framed(s, place, p, None), None => boxed(s, place, &g.entry.name, color) }
                for (k, l) in wrapped(&g.entry.name, 32).iter().take(3).enumerate() { text(s, 254, y + 16 + k as i32 * 12, l, WHITE); }
                for (n, (_, l)) in list.iter().enumerate() {
                    let (by, on) = (y + 60 + n as i32 * 25, n == *k);
                    round(s, 254, by, 262, 21, 6, if on { color } else { EDGE });
                    text(s, 264, by + 7, l, if on { BLACK } else { WHITE });
                }
            }
            View::Mods { page, at } if page.card.is_some() => self.card(s, page, *at),
            View::Mods { page, at } if page.list.is_empty() => menu(s, &page.title, &[(tr("UN INSTANT...").into(), String::new())], *at, self.tick),
            View::Mods { page, at } if page.list.iter().any(|l| matches!(l.1, Pick::Play(..) | Pick::Erase(..) | Pick::Ask(Ask::Files(..)))) => self.shelf(s, page, *at),
            View::Mods { page, at } => {
                let from = at.saturating_sub(6).min(page.list.len().saturating_sub(14));
                let lines: Vec<_> = page.list.iter().enumerate().skip(from).take(14).map(|(k, l)| {
                    let n = match l.1 { Pick::Play(_, n) | Pick::Erase(_, n) => mods::size(n), _ => String::new() };
                    (fitted(&l.0, 36 - n.len(), (k == *at).then_some(self.tick)), n)
                }).collect();
                menu(s, &page.title, &lines, at - from, self.tick);
            }
            View::Folder { mods, path, list, at } => {
                let from = at.saturating_sub(6).min(list.len().saturating_sub(14));
                let lines: Vec<_> = list.iter().skip(from).take(14).map(|l| (fitted(l, 36, None), String::new())).collect();
                let title = if path.as_os_str().is_empty() { if *mods { tr("SUR QUEL DISQUE ?") } else { tr("OU SONT VOS JEUX ?") }.into() } else { path.to_string_lossy() };
                menu(s, &title, &lines, at - from, self.tick);
            }
        }
    }
}

/// The picture of a mod in its frame, or why there is none.
fn portrait(s: &mut Screen, x: i32, y: i32, image: Option<&(usize, Vec<u32>)>, none: &str) {
    rect(s, x, y, 268, 178, BLACK);
    let Some((w, dots)) = image else { return middle(s, x + 134, y + 85, none, GREY) };
    let (iw, ih) = (*w as i32, (dots.len() / w) as i32);
    let (pw, ph) = if iw * 178 > ih * 268 { (268, (ih * 268 / iw).max(1)) } else { ((iw * 178 / ih).max(1), 178) };
    paste(s, PW, [x + (268 - pw) / 2, y + (178 - ph) / 2, pw, ph].map(|v| v * D), dots, *w);
}
impl Launcher {
    /// Mods on the left; what the chosen one is on the right.
    fn shelf(&self, s: &mut Screen, page: &Mods, at: usize) {
        panel(s, 14, 34, 612, 300, GREY);
        middle(s, 320, 44, &fitted(&page.title, 72, Some(self.tick)), GOLD);
        const ROWS: usize = 16;
        let from = at.saturating_sub(ROWS / 2).min(page.list.len().saturating_sub(ROWS));
        for (k, l) in page.list.iter().enumerate().skip(from).take(ROWS) {
            let (y, on) = (66 + (k - from) as i32 * 16, k == at);
            let n = match l.1 { Pick::Play(_, n) | Pick::Erase(_, n) => mods::size(n), _ => String::new() };
            let c = if on { WHITE } else { PALE };
            if on { rect(s, 20, y - 4, 314, 16, EDGE); glyph(s, 24, y, ARROW, GOLD, 1); }
            text(s, 36, y, &fitted(&l.0, 36 - n.len(), on.then_some(self.rest)), c);
            text(s, 330 - n.len() as i32 * 8, y, &n, c);
        }
        let c = match page.list.get(at).map(|l| &l.1) {
            Some(Pick::Play(p, _) | Pick::Erase(p, _)) => self.own.as_ref().filter(|o| o.0 == *p).map(|o| &o.1),
            Some(Pick::Ask(Ask::Files(id, _))) => match self.seen.get(id) { Some(p) => p.card.as_ref(), None => { portrait(s, 342, 62, None, tr("UN INSTANT...")); return; } },
            _ => return,
        };
        let Some(c) = c else { return };
        portrait(s, 342, 62, c.image.as_ref(), tr("PAS D'IMAGE"));
        text(s, 342, 246, &fitted(&c.by, 33, Some(self.rest)), GREY);
        let words = mods::wrap(&c.text, 33);
        for (k, l) in words.iter().take(6).enumerate() { text(s, 342, 260 + k as i32 * 11, &if k == 5 && words.len() > 6 { format!("{}...", l.chars().take(30).collect::<String>()) } else { l.clone() }, PALE); }
    }
    /// The page of a mod: its picture, what it says, and what can be downloaded.
    fn card(&self, s: &mut Screen, page: &Mods, at: usize) {
        let Some(c) = &page.card else { return };
        panel(s, 14, 34, 612, 300, GREY);
        middle(s, 320, 44, &fitted(&page.title, 72, Some(self.tick)), GOLD);
        middle(s, 320, 58, &fitted(&c.by, 72, None), GREY);
        portrait(s, 26, 74, c.image.as_ref(), tr("PAS D'IMAGE"));
        const ROWS: usize = 16;
        let words = mods::wrap(&c.text, 39);
        let pages = words.len().div_ceil(ROWS).max(1);
        // Past the end, it starts again.
        let read = self.read % pages;
        for (k, l) in words.iter().skip(read * ROWS).take(ROWS).enumerate() { text(s, 304, 74 + k as i32 * 11, l, PALE); }
        if pages > 1 { middle(s, 460, 253, &say!("PAGE {}/{}", read + 1, pages), GREY); }
        if page.list.is_empty() { middle(s, 320, 290, tr("RIEN A INSTALLER ICI (AUCUN PATCH, OU NON VERIFIE)"), PALE); }
        let from = at.saturating_sub(2).min(page.list.len().saturating_sub(4));
        for (k, l) in page.list.iter().enumerate().skip(from).take(4) {
            let (y, on) = (268 + (k - from) as i32 * 16, k == at);
            if on { rect(s, 22, y - 4, 596, 16, EDGE); glyph(s, 28, y, ARROW, GOLD, 1); }
            text(s, 42, y, &fitted(&say!("INSTALLER {}", l.0), 70, on.then_some(self.tick)), if on { WHITE } else { PALE });
        }
    }
}
/// The answer of the site is awaited.
fn waits(page: &Mods) -> bool { page.list.is_empty() && page.card.is_none() }

#[cfg(test)]
mod tests {
    use super::*;
    fn press(l: &mut Launcher, f: impl Fn(&mut Input)) -> Order { let mut i = Input::default(); f(&mut i); l.update(&i) }
    fn entry(n: &str, kind: u8) -> Entry { Entry { name: n.into(), kind, place: crate::zip::Place::File(n.into()), patch: None } }
    fn launcher() -> Launcher {
        let g = |n: &str, k: u8| Game { entry: entry(n, k), state: false, left: false };
        Launcher::new(Config::default(), vec![g("Kirby", 0), g("Metroid Fusion", 2), g("Metroid II", 0), g("Zelda", 1)])
    }
    fn book() -> Book {
        let t = |n: u32, got| crate::ra::Trophy { id: n, title: format!("Succès {n}"), text: "Une description plutôt longue, qui dépasse la largeur prévue".into(), points: 5, badge: "1".into(), got, trigger: None };
        Book { game: 1, list: (0..30).map(|n| t(n, n % 3 == 0)).collect() }
    }

    #[test]
    fn search_then_play() {
        let mut l = launcher();
        press(&mut l, |i| i.text = "oid met".into());
        assert_eq!(l.shown, [1, 2]);
        press(&mut l, |i| i.right = true);
        press(&mut l, |i| i.ok = true);
        assert_eq!(press(&mut l, |i| i.ok = true), Order::Play(entry("Metroid II", 0), From::Start));
        assert_eq!(l.cfg.recents, ["Metroid II"]);
        // A saved state adds a line below.
        l.selected_mut().unwrap().state = true;
        press(&mut l, |i| i.ok = true); press(&mut l, |i| i.down = true);
        assert_eq!(press(&mut l, |i| i.ok = true), Order::Play(entry("Metroid II", 0), From::State));
        // Escape clears the search before leaving.
        assert_eq!(press(&mut l, |i| i.back = true), Order::Nothing);
        assert_eq!((l.shown.len(), press(&mut l, |i| i.back = true)), (4, Order::Quit));
    }

    #[test]
    fn tabs_and_favorites() {
        let mut l = launcher();
        press(&mut l, |i| i.ok = true); press(&mut l, |i| i.down = true); press(&mut l, |i| i.ok = true);
        assert_eq!(l.cfg.favorites, ["Kirby"]);
        for shown in [&[0, 2][..], &[3], &[1], &[], &[0], &[]] { press(&mut l, |i| i.page_down = true); assert_eq!(l.shown, shown); }
    }

    #[test]
    fn a_mod_is_found_then_played() {
        let mut l = launcher();
        let open = |l: &mut Launcher| { press(l, |i| i.ok = true); press(l, |i| i.up = true); press(l, |i| i.ok = true); };
        open(&mut l);
        assert_eq!(press(&mut l, |i| i.ok = true), Order::Ask(entry("Kirby", 0), Ask::Mods));
        // Nothing to choose until the answer comes.
        assert_eq!(press(&mut l, |i| i.ok = true), Order::Nothing);
        // The page of a mod, then back to the ones of the game.
        let play = |n: &str| Pick::Play(n.into(), 5);
        l.found(Ok(Mods { title: "t".into(), list: vec![("a".into(), play("Autre.ips")), ("b".into(), play("Kirby - Bleu.ips")), ("c".into(), Pick::Ask(Ask::Files(1, "c".into())))], card: None }));
        press(&mut l, |i| i.up = true);
        assert_eq!(press(&mut l, |i| i.ok = true), Order::Ask(entry("Kirby", 0), Ask::Files(1, "c".into())));
        l.found(Ok(Mods { title: "c".into(), list: vec![], card: Some(mods::Card { by: "PAR Moi".into(), text: "mot ".repeat(300), image: Some((2, vec![0xABCDEF; 6])) }) }));
        let mut s = blank();
        for _ in 0..9 { press(&mut l, |i| i.page_down = true); l.draw(&mut s, Err(""), &Pictures::new()); }
        assert!(s.contains(&0xABCDEF));
        press(&mut l, |i| i.back = true);
        // A patch beside the game is not ours to erase.
        press(&mut l, |i| i.down = true); press(&mut l, |i| i.key = Some(0x2E));
        press(&mut l, |i| i.down = true);
        let Order::Play(e, From::Start) = press(&mut l, |i| i.ok = true) else { panic!() };
        assert_eq!((e.id().as_str(), &l.cfg.recents[..]), ("Kirby + Kirby - Bleu", &["Kirby".to_string()][..]));
        // An answer that comes too late, then a refusal.
        l.found(Err("tard".into()));
        assert!(l.status.is_empty());
        open(&mut l); press(&mut l, |i| i.ok = true); l.found(Err("non".into()));
        assert_eq!(l.status, "non");
        assert_eq!(press(&mut l, |i| i.back = true), Order::Nothing); // to the page of mods, still open
        assert_eq!(press(&mut l, |i| i.back = true), Order::Quit);
    }

    #[test]
    fn settings_survive_a_restart() {
        let mut c = Config { dir: "C:\\Jeux = MD".into(), ..Config::default() };
        let mut p = Pause::new(false, Default::default(), 0, Cheats::default(), 0);
        let b = Book::default();
        let mut press = |c: &mut Config, f: fn(&mut Input)| { let mut i = Input::default(); f(&mut i); p.update(&i, c, &b) };
        fn go(press: &mut impl FnMut(&mut Config, fn(&mut Input)) -> Choice, c: &mut Config, down: usize) { for _ in 0..down { press(c, |i| i.down = true); } press(c, |i| i.ok = true); }
        for _ in 0..4 { press(&mut c, |i| i.up = true); } press(&mut c, |i| i.ok = true); // settings
        go(&mut press, &mut c, 2); press(&mut c, |i| i.left = true); press(&mut c, |i| i.back = true); // volume
        go(&mut press, &mut c, 2); go(&mut press, &mut c, 1); // controls, keys
        press(&mut c, |i| i.ok = true); press(&mut c, |i| i.key = Some(0x51)); // A = Q
        press(&mut c, |i| i.back = true);
        // On the pad, A takes the button of B, which gets the one of A; then it fires by itself.
        press(&mut c, |i| i.up = true); press(&mut c, |i| i.ok = true); press(&mut c, |i| i.ok = true);
        press(&mut c, |i| (i.pad, i.ok) = (Some((0, 12)), true)); press(&mut c, |i| i.right = true);
        press(&mut c, |i| i.back = true); press(&mut c, |i| i.back = true);
        assert!(c.volume == 9 && c.keys[0] == 0x51 && c.keys[1..] == [0; 11] && c.pads == [[13, 15, 0, 0, 0, 0, 0, 0], [0; 8]] && c.auto == 1);
        go(&mut press, &mut c, 1); press(&mut c, |i| i.ok = true); press(&mut c, |i| i.back = true); // full screen, on at first
        assert!(!c.full);
        // For one game: the others keep theirs.
        for _ in 0..5 { press(&mut c, |i| i.up = true); } press(&mut c, |i| i.ok = true);
        go(&mut press, &mut c, 1); press(&mut c, |i| i.right = true); press(&mut c, |i| i.back = true);
        assert!(c.filter == 1 && Config::read(&c.write()).filter == 0);
        let own = c.write_own().unwrap();
        c.leave();
        assert!(c.filter == 0 && c.write_own().is_none() && Config::read(&c.write()).keys == c.keys);
        c.enter(&own);
        assert!(c.filter == 1);
        c.leave();
        for _ in 0..4 { press(&mut c, |i| i.down = true); }
        // Connecting: the password goes to the server only.
        press(&mut c, |i| i.down = true); press(&mut c, |i| i.ok = true);
        press(&mut c, |i| i.text = "Moi".into()); press(&mut c, |i| i.ok = true); press(&mut c, |i| i.text = "secret".into()); press(&mut c, |i| i.ok = true); press(&mut c, |i| i.ok = true);
        assert!(c.ask == Some(("Moi".into(), "secret".into())) && !c.write().contains("secret"));
        press(&mut c, |i| i.back = true); press(&mut c, |i| i.back = true);
        assert_eq!(press(&mut c, |i| i.back = true), Choice::Resume);
        (c.ask, c.said) = (None, String::new());
        (c.user, c.token) = ("Moi".into(), "abc".into());
        c.waiting.push(Waiting { user: "Moi".into(), id: 5, hash: "ff".into(), when: 9 });
        assert!(Config::read(&c.write()) == c);
    }

    #[test]
    fn codes_are_typed() {
        let (mut p, b) = (Pause::new(false, Default::default(), 0, Cheats::default(), 0), Book::default());
        let dots = vec![0x123456u32; 64 * 48]; let now = Source { dots: &dots, stride: 64, sub: 0, left: 0, w: 64, h: 48, scale: &[(1, 1); 48] };
        let (mut c, mut s) = (Config::default(), blank());
        let mut press = |f: &dyn Fn(&mut Input)| { let mut i = Input::default(); f(&mut i); p.update(&i, &mut c, &b); p.draw(&mut s, &c, "JEU", &now, (320, 224), (&b, &Badges::new()), 0); p.codes.write() };
        for _ in 0..4 { press(&|i| i.down = true); }
        press(&|i| i.ok = true);
        press(&|i| i.text = "bonjour é".into());
        assert_eq!(press(&|i| i.ok = true), "");
        for _ in 0..9 { press(&|i| i.erase = true); }
        press(&|i| i.text = "gj6a-ca7a + FFFE12:0009".into());
        assert_eq!(press(&|i| i.ok = true), "GJ6A-CA7A\nFFFE12:0009\n");
        press(&|i| i.up = true);
        assert_eq!(press(&|i| i.ok = true), "GJ6A-CA7A\n-FFFE12:0009\n");
        press(&|i| i.up = true);
        assert_eq!(press(&|i| i.key = Some(0x2E)), "-FFFE12:0009\n");
        // Never more than the screen holds.
        for _ in 0..40 { press(&|i| i.text = "FFFE12:0009".into()); press(&|i| i.ok = true); press(&|i| i.down = true); }
        assert!(press(&|_| {}).lines().count() <= Codes::MOST);
    }

    #[test]
    fn a_state_goes_to_its_place() {
        let slot = || Some(Slot { shot: vec![0x123456; 160 * 144], wide: 160, age: 90 });
        let mut c = Config::default();
        let dots = vec![0x123456u32; 64 * 48]; let now = Source { dots: &dots, stride: 64, sub: 0, left: 0, w: 64, h: 48, scale: &[(1, 1); 48] };
        let mut p = Pause::new(false, [slot(), None, slot(), None, None, None], 0, Cheats::default(), 0);
        let mut s = blank();
        let b = book();
        let mut press = |f: fn(&mut Input)| { let mut i = Input::default(); f(&mut i); let r = p.update(&i, &mut c, &b); p.draw(&mut s, &c, "JEU", &now, (160, 144), (&b, &Badges::new()), 0); r };
        press(|i| i.down = true); press(|i| i.down = true); press(|i| i.ok = true);
        for _ in 0..40 { press(|_| {}); }
        // Nothing to load in the second place.
        press(|i| i.right = true);
        assert_eq!(press(|i| i.ok = true), Choice::Stay);
        press(|i| i.right = true);
        assert_eq!(press(|i| i.ok = true), Choice::Load(2));
        for _ in 0..40 { press(|_| {}); }
        press(|i| i.back = true); press(|i| i.up = true); press(|i| i.ok = true);
        press(|i| i.right = true);
        assert_eq!(press(|i| i.ok = true), Choice::Save(1));
        press(|i| i.back = true); press(|i| i.down = true); press(|i| i.down = true); press(|i| i.ok = true);
        for _ in 0..40 { press(|i| i.down = true); }
        assert_eq!(p.badge(&b), Some("1"));
        assert!(s.contains(&GOLD));
    }

    #[test]
    fn effects_end_on_the_game() {
        // Small, usual and large windows, then one resized in the middle.
        for (w, h) in [(1, 1), (160, 144), (1080, 720), (2160, 1440)] {
            let (old, new) = (vec![0x202020; w * h], (0..(w * h) as u32).collect::<Vec<_>>());
            let mut e = Effect::loaded(1, (old.clone(), w), (new.clone(), w));
            let mut last = vec![];
            while e.holds() { last = old.clone(); assert!(e.draw(&mut last, w)); }
            // Nearly full when the game goes on, and no trace once it is over.
            assert!(last.iter().zip(&new).filter(|(a, b)| a == b).count() * 10 >= w * h * 8 || w < 200, "{w}");
            let mut n = 0;
            while e.draw(&mut vec![0; 64 * 48], 64) { n += 1; assert!(n < 200); }
            let mut e = Effect::saved(0, (new, w));
            assert!(!e.holds());
            while e.draw(&mut last, w) {}
            let mut t = Toast::new("Bravo".into(), "Un succès".into(), String::new());
            let mut n = 0;
            while t.draw(&mut old.clone(), w, &Badges::new()) { n += 1; assert!(n < 400); }
        }
        let c = chime(true, 48000);
        assert!(c.len() == 9600 && c.iter().any(|s| s[0] > 2000) && c[9599][0].abs() < 700);
    }

    #[test]
    fn f1_opens_and_closes_from_anywhere() {
        let (mut c, b) = (Config::default(), Book::default());
        let mut p = Pause::new(true, Default::default(), 0, Cheats::default(), 0);
        let mut press = |f: fn(&mut Input)| { let mut i = Input::default(); f(&mut i); p.update(&i, &mut c, &b) };
        // The controls, then a key being chosen: F1 is never one of the game.
        for _ in 0..6 { press(|i| i.down = true); }
        press(|i| i.ok = true); press(|i| i.down = true); press(|i| i.ok = true);
        assert_eq!(press(|i| i.ok = true), Choice::Stay);
        assert_eq!(press(|i| (i.key, i.f1) = (Some(0x70), true)), Choice::Resume);
        assert!(c.keys == [0; 12] && Config::read(&Config { keys: [0x70; 12], ..Config::default() }.write()).keys == [0; 12]);
        // Starting again is asked twice, in a row.
        let mut p = Pause::new(true, Default::default(), 0, Cheats::default(), 0);
        let mut press = |f: fn(&mut Input)| { let mut i = Input::default(); f(&mut i); p.update(&i, &mut c, &b) };
        press(|i| i.up = true); press(|i| i.up = true);
        assert_eq!(press(|i| i.ok = true), Choice::Stay);
        press(|i| i.up = true); press(|i| i.down = true);
        assert_eq!([press(|i| i.ok = true), press(|i| i.ok = true)], [Choice::Stay, Choice::Reset]);
        let mut l = launcher();
        l.update(&Input { f1: true, ..Default::default() }); assert!(matches!(l.view, View::Settings(_)));
        l.update(&Input { f1: true, ..Default::default() }); assert!(matches!(l.view, View::List));
    }

    #[test]
    fn every_screen_can_be_drawn() {
        let mut s = blank();
        let mut l = launcher();
        let art: Pictures = [("Zelda".to_string(), Some((3, vec![0xABCDE; 12]))), ("Kirby".into(), None)].into();
        l.games[0].entry.name = "Une très longue ligne ~ qui dépasse largement la place prévue [!] 日本".into();
        for k in 0..600 {
            let i = Input { ok: k % 7 == 0, down: k % 3 == 0, menu: k % 41 == 0, back: k % 23 == 0, right: k % 11 == 0, page_down: k % 97 == 0, ..Default::default() };
            l.update(&i);
            l.draw(&mut s, Err("PAS\nD'APERCU"), &art);
        }
        // Every line of the pause, and the pages of the settings behind.
        let dots = vec![0x123456u32; 64 * 48]; let now = Source { dots: &dots, stride: 64, sub: 0, left: 0, w: 64, h: 48, scale: &[(1, 1); 48] };
        let (mut c, b) = (Config::default(), Book::default());
        let mut p = Pause::new(true, Default::default(), 0, Cheats::default(), 1);
        for k in 0..900 {
            let i = Input { ok: k % 5 == 0, down: k % 2 == 0, back: k % 37 == 0, right: k % 11 == 0, ..Default::default() };
            p.update(&i, &mut c, &b);
            p.draw(&mut s, &c, "Une très longue ligne ~ qui dépasse largement la place prévue", &now, (64, 48), (&b, &Badges::new()), k);
        }
        assert!(s.contains(&WHITE) && s.contains(&PANEL));
    }
}
