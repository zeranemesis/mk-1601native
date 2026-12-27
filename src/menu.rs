//! The menu opened over a game with F1, and the settings of the launcher.
//! The same file in nes-recomp, snes-recomp, mk-1601native and segamark3native, with the look of Decompii, the launcher (its src/ui.rs):
//! change it everywhere at once. What is particular to a console comes in as `Row`s.
//! Sizes are in 640ths of the height of the picture.
use crate::{font::{self, Face::{self, Bold, Regular}, Mask}, lang::column};
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc, time::{Duration, Instant}};

// The night of Decompii: ground and plates from top to bottom, then its colours. `ACCENT` and `SECOND` make the cursor.
const GROUND: [u32; 2] = [0x1E182C, 0x0D0A16]; const PLATE: [u32; 2] = [0x3E3654, 0x2C263E]; const ACCENT: u32 = 0xF27694; const SECOND: u32 = 0x46D0BE; const BUTTON: [u32; 2] = [0xF489A3, ACCENT];
const INK: u32 = 0x261A2C; const TEXT: u32 = 0xF5F0FA; const SOFT: u32 = 0xD9D1E4; const MUTED: u32 = 0xB8AEC8; const AMBER: u32 = 0xF0B44C; const IRIS: u32 = 0x8A88EE; const GREEN: u32 = 0x54CC88;

/// In the order of the menu, which leaves out those it has no use for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page { Resume, States, Picture, Smooth, Sound, Controls, Codes, Success, General, Restart, Quit }
impl Page {
    fn color(self) -> u32 { [GREEN, 0x60ACF6, SECOND, IRIS, ACCENT, 0x54DEDC, 0xD6D65C, AMBER, 0xB0B8CC, 0xFA8E78, 0xF87470][self as usize] }
    fn name(self) -> [&'static str; 5] {
        match self {
            Page::Resume => RESUME, Page::States => ["Sauvegardes", "Saved states", "Partidas guardadas", "Spielstände", "Salvataggi"], Page::Picture => ["Affichage", "Display", "Pantalla", "Anzeige", "Schermo"],
            Page::Smooth => ["Fluidité", "Smoothness", "Fluidez", "Bildlauf", "Fluidità"], Page::Sound => ["Son", "Sound", "Sonido", "Ton", "Suono"], Page::Controls => ["Commandes", "Controls", "Controles", "Steuerung", "Comandi"],
            Page::Codes => ["Codes", "Cheat codes", "Códigos", "Cheats", "Codici"], Page::Success => ["Succès", "Achievements", "Logros", "Erfolge", "Obiettivi"], Page::General => ["Général", "General", "General", "Allgemein", "Generale"],
            Page::Restart => ["Redémarrer", "Restart", "Reiniciar", "Neu starten", "Riavvia"], Page::Quit => ["Quitter le jeu", "Quit the game", "Salir del juego", "Spiel beenden", "Esci dal gioco"],
        }
    }
    /// Those that act at once, instead of opening beside the menu.
    fn acts(self) -> bool { matches!(self, Page::Resume | Page::Restart | Page::Quit) }
}
const RESUME: [&str; 5] = ["Reprendre", "Resume", "Reanudar", "Fortsetzen", "Riprendi"];
const CLOSE: [&str; 5] = ["Fermer", "Close", "Cerrar", "Schließen", "Chiudi"];
fn t(words: [&'static str; 5]) -> &'static str { words[column().min(4)] }

/// A line of a page.
pub struct Row { pub name: String, pub is: Is, /** What it does, under the list. */ pub about: String, /** Counts from the next start of the game. */ pub later: bool }
pub enum Is {
    /// Words over the lines that follow.
    Title,
    Switch(bool),
    /// What is chosen, and whether it is something else than usual.
    Choice(String, bool),
    /// 0 to 10.
    Level(u8),
    Button(String),
    /// Three pictures to choose from: name, two lines below, and the chosen one if any.
    Cards([[String; 3]; 3], Option<usize>),
    /// Keys or buttons to change, one for each column; then those only to be read, and the names of the columns.
    Cells(Vec<String>), Show(Vec<String>), Heads(Vec<String>),
    Field(String),
}
impl Row {
    pub fn new(name: impl Into<String>, is: Is, about: impl Into<String>) -> Row { Row { name: name.into(), is, about: about.into(), later: false } }
    /// Not every console has some.
    #[allow(dead_code)]
    pub fn later(self) -> Row { Row { later: true, ..self } }
    fn tall(&self) -> f32 { match self.is { Is::Title => 40.0, Is::Cards(..) => 96.0, Is::Cells(_) | Is::Show(_) => 34.0, Is::Heads(_) => 28.0, _ => 44.0 } }
    fn chosen(&self) -> bool { !matches!(self.is, Is::Title | Is::Heads(_)) }
}
/// A saved state: its picture, the width of it, and the seconds since then.
pub struct Shot<'a> { pub dots: &'a [u32], pub wide: usize, pub age: u64 }
/// An achievement. `far`: how much of it is done, if it says. `known`: the program can tell when it is won.
pub struct Prize<'a> { pub title: &'a str, pub text: &'a str, pub points: u32, pub got: bool, pub badge: Option<&'a (usize, Vec<u32>)>, pub far: Option<(u64, u64)>, pub known: bool }

#[derive(Default)]
pub struct Info<'a> {
    pub title: &'a str, pub cover: Option<&'a (usize, Vec<u32>)>,
    /// Time played and pictures a second; none in the launcher.
    pub played: Option<(Duration, f32)>,
    pub rows: Vec<Row>, pub shots: Vec<Option<Shot<'a>>>, pub prizes: Vec<Prize<'a>>,
    /// Achievements won, and how many there are.
    pub won: Option<(usize, usize)>,
    /// The program keeps the game when the player quits.
    pub kept: bool,
}

/// What the player did since the last picture. The mouse is there when it moves or clicks, from the left and the top of the picture.
#[derive(Default, Clone)]
pub struct Keys { pub up: bool, pub down: bool, pub left: bool, pub right: bool, pub ok: bool, pub back: bool, pub page_up: bool, pub page_down: bool, pub erase: bool, pub delete: bool, pub tab: bool, pub text: String, /** A key, or a button of a pad, was pressed. */ pub key: bool, pub pad: bool, pub mouse: Option<(f32, f32)>, pub click: bool }

#[derive(Debug, PartialEq, Clone)]
pub enum Act {
    Stay, Close, Save(usize), Load(usize), Restart, Quit,
    /// A switch or a choice goes one further, or back; a button is pressed.
    Change(usize, bool),
    Pick(usize, usize), Level(usize, u8),
    /// The key of a line and column is to be chosen again.
    Cell(usize, usize),
    /// Letters for a field, after the last one goes if it is to be erased.
    Type(usize, String, bool),
    /// The line and column to clear.
    Delete(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot { Page(usize), Row(usize), Less(usize), Cell(usize, usize), Card(usize, usize), Bar(usize), Shot(usize), Way(usize) }

/// The small sound of the menu as it opens over a game: two soft notes, `rate` samples a second. dolnative has the same.
pub fn opening(rate: u32) -> Vec<[i16; 2]> { notes(rate, 587.33, 880.0) }
/// A state is saved: higher, and up. It comes back: the same notes down.
pub fn saved(rate: u32) -> Vec<[i16; 2]> { notes(rate, 880.0, 1318.51) }
pub fn loaded(rate: u32) -> Vec<[i16; 2]> { notes(rate, 1318.51, 880.0) }
/// A little silence comes first: what waited for the sound card may run out while the first picture of the menu is made.
/// Some more comes last: a card that runs dry may keep the end, and play it once the game goes on.
fn notes(rate: u32, first: f32, second: f32) -> Vec<[i16; 2]> {
    const LONG: f32 = 0.26;
    let lead = (rate / 50) as usize;
    vec![[0; 2]; lead].into_iter().chain((0..(LONG * rate as f32) as u32).map(|k| {
        let t = k as f32 / rate as f32;
        let note = |f: f32, from: f32| {
            let u = t - from;
            let turn = std::f32::consts::TAU * f * u;
            if u > 0.0 { (turn.sin() + 0.2 * (2.0 * turn).sin()) * (u / 0.004).min(1.0) * (-u / 0.05).exp() } else { 0.0 }
        };
        [((note(first, 0.0) + note(second, 0.06)) * 0.16 * ((LONG - t) / 0.02).min(1.0) * 32767.0) as i16; 2]
    })).chain(vec![[0; 2]; 5 * lead]).collect()
}

/// The time played, and the pictures shown a second.
#[derive(Default)]
pub struct Clock { played: Duration, rate: f32, count: u32, since: Duration, last: Option<Instant> }
impl Clock {
    /// A picture of the game was shown.
    pub fn beat(&mut self) {
        let now = Instant::now();
        if let Some(l) = self.last { self.add(now - l); }
        self.last = Some(now);
    }
    fn add(&mut self, d: Duration) {
        let d = d.min(Duration::from_secs(1));
        self.played += d;
        self.since += d;
        self.count += 1;
        if self.since >= Duration::from_millis(500) { (self.rate, self.count, self.since) = (self.count as f32 / self.since.as_secs_f32(), 0, Duration::ZERO); }
    }
    /// The menu is open: this time does not count.
    pub fn rest(&mut self) { (self.last, self.count, self.since) = (None, 0, Duration::ZERO); }
    pub fn told(&self) -> (Duration, f32) { (self.played, self.rate) }
}

const LEFT: f32 = 278.0; const WIDE: f32 = 500.0; const FOOT: f32 = 44.0; const HIGH: f32 = 640.0; const TOP: f32 = 176.0;
/// The two panels: how far from the edges, where they end, and how round they are.
const EDGE: f32 = 12.0; const END: f32 = HIGH - FOOT - 8.0; const ROUND: f32 = 26.0;
/// Of the list of a page, and of the box that explains.
const LIST: f32 = 82.0; const BOX: f32 = END - 104.0;
/// The lines of a page, and their width.
const X: f32 = LEFT + 28.0; const ACROSS: f32 = WIDE - 56.0;
const PRIZE: f32 = 58.0;

pub struct Menu {
    pages: Vec<Page>, at: usize, row: usize, cell: usize,
    /// In the lines of the page; asked once before the game is lost; a saved state is chosen, to be loaded or replaced.
    inside: bool, sure: bool, way: Option<usize>,
    /// A pad was used last: its buttons are told instead of the keys.
    pad: bool, game: bool,
    /// What slides.
    shown: f32, bar: f32, dim: f32, turn: f32, scroll: f32, knobs: HashMap<usize, f32>, tick: u32,
    /// The ring around what is chosen, and where it goes: a place, and how round it is.
    ring: [f32; 5], aim: Cell<[f32; 5]>,
    spots: RefCell<Vec<([f32; 4], Spot)>>,
    /// Pictures since something last happened.
    still: u32,
    /// Where the saved states open: the last place used.
    pub last: usize,
}
impl Menu {
    /// `game`: over a game, and not in the launcher.
    pub fn new(pages: &[Page], game: bool, pad: bool) -> Menu {
        Menu { pages: pages.to_vec(), at: 0, row: 0, cell: 0, inside: false, sure: false, way: None, pad, game, shown: 0.0, bar: -1.0, dim: 0.0, turn: 0.0, scroll: 0.0, knobs: HashMap::new(), tick: 0, ring: [0.0; 5], aim: Cell::default(), spots: RefCell::default(), still: 0, last: 0 }
    }
    pub fn page(&self) -> Page { self.pages[self.at] }
    /// The line of the page that is chosen.
    #[cfg(test)]
    pub fn row(&self) -> usize { self.row }
    /// The saved state being looked at.
    pub fn shot(&self) -> Option<usize> { (self.page() == Page::States && self.inside).then_some(self.row) }
    /// The achievements in sight, when the page has `rows` lines before them.
    pub fn seen(&self, rows: &[Row]) -> std::ops::Range<usize> {
        if self.page() != Page::Success { return 0..0; }
        let from = ((self.scroll - rows.iter().map(Row::tall).sum::<f32>()) / PRIZE).max(0.0) as usize;
        from..from + 10
    }
    fn turned(&mut self, to: usize) { if to != self.at { self.turn = 0.0; } (self.at, self.row, self.cell, self.scroll, self.sure, self.way) = (to, 0, 0, 0.0, false, None); self.knobs.clear(); }

    /// Where each line starts, and the end of the last one.
    fn places(rows: &[Row], prizes: usize) -> Vec<f32> {
        let mut y = 0.0;
        let mut l = vec![0.0];
        for tall in rows.iter().map(Row::tall).chain((0..prizes).map(|_| PRIZE)) { y += tall; l.push(y); }
        l
    }
    /// The chosen line, brought back to one that can be: a setting or an answer from the Internet may have changed the page since.
    fn held(&self, info: &Info) -> usize {
        let count = if self.page() == Page::States { info.shots.len() } else { info.rows.len() + info.prizes.len() };
        let k = self.row.min(count.saturating_sub(1));
        let good = |k: &usize| self.page() == Page::States || info.rows.get(*k).is_none_or(Row::chosen);
        (k..count).find(good).or_else(|| (0..k).rev().find(good)).unwrap_or(0)
    }
    pub fn update(&mut self, i: &Keys, info: &Info) -> Act {
        self.tick = self.tick.wrapping_add(1);
        if i.pad { self.pad = true; } else if i.key || i.click { self.pad = false; }
        let used = i.key || i.pad || i.click || i.mouse.is_some() || i.up || i.down || i.left || i.right || i.ok || i.back || i.erase || !i.text.is_empty();
        self.still = if used { 0 } else { self.still.saturating_add(1) };
        let at = self.at;
        let act = self.act(i, info);
        // After a turn, the lines given are still those of the page before.
        if self.at == at { self.slide(info); }
        act
    }
    /// Whether it has to be drawn again: at each picture while something slides, then less often, for the ring and the ribbons.
    pub fn moves(&self) -> bool { self.still < 40 || self.still % 3 == 0 || self.shot().is_some() }
    /// Everything that moves goes a part of its way.
    fn slide(&mut self, info: &Info) {
        fn go(at: &mut f32, to: f32, speed: f32) { *at = if *at < 0.0 || (to - *at).abs() < 0.4 { to } else { *at + (to - *at) * (speed / 60.0).min(1.0) }; }
        self.shown += (1.0 - self.shown) * 16.0 / 60.0;
        self.turn += (1.0 - self.turn) * 14.0 / 60.0;
        let (_, tall) = self.list();
        // Straight to its place the first time.
        let aim = self.aim.get();
        if self.ring[2] == 0.0 { self.ring = aim; }
        for (a, to) in self.ring.iter_mut().zip(aim) { *a += (to - *a) * 0.33; }
        go(&mut self.bar, TOP + self.at as f32 * tall, 22.0);
        let bright = self.game && self.inside && self.page() == Page::Picture;
        go(&mut self.dim, if bright { 1.0 } else { 60.0 }, 12.0);
        let l = Self::places(&info.rows, info.prizes.len());
        if self.page() == Page::States || l.len() < 2 { return; }
        let k = self.row.min(l.len() - 2);
        // The chosen line stays in sight, with a part of its neighbours.
        let most = (l[l.len() - 1] - (BOX - LIST - 8.0)).max(0.0);
        let to = if k == 0 || !self.inside { 0.0 } else { self.scroll.clamp((l[k + 1] + 30.0 - (BOX - LIST - 8.0)).max(0.0), (l[k] - 30.0).max(0.0).max((l[k + 1] + 30.0 - (BOX - LIST - 8.0)).max(0.0))).min(most) };
        go(&mut self.scroll, to, 20.0);
        for (k, r) in info.rows.iter().enumerate() { if let Is::Switch(on) = r.is { let to = on as u8 as f32; let a = self.knobs.entry(k).or_insert(to); *a += (to - *a) * 0.3; } }
    }
    fn act(&mut self, i: &Keys, info: &Info) -> Act {
        let rows = &info.rows;
        let count = if self.page() == Page::States { info.shots.len() } else { rows.len() + info.prizes.len() };
        self.row = self.held(info);
        let good = |k: usize| k < count && rows.get(k).is_none_or(Row::chosen);
        let (mut ok, mut left, right) = (i.ok, i.left, i.right);
        let (mut open, was) = (None, self.at);
        if let Some((x, y)) = i.mouse {
            // The last one drawn is on top.
            let over = self.spots.borrow().iter().rev().find(|(p, _)| x >= p[0] && x < p[0] + p[2] && y >= p[1] && y < p[1] + p[3]).copied();
            if let Some((place, spot)) = over {
                match spot {
                    Spot::Page(k) => if i.click { let sure = self.sure && self.at == k; self.turned(k); (self.inside, self.sure, open) = (false, sure, Some(k)); } else if !self.inside && k != self.at { self.turned(k); },
                    Spot::Way(k) => { self.way = Some(k); ok |= i.click; }
                    Spot::Shot(k) => if i.click { if self.row != k || !self.inside { self.way = None; } (self.inside, self.row, ok) = (true, k, self.way.is_none()); } else if self.inside && self.way.is_none() { self.row = k; },
                    Spot::Row(k) | Spot::Less(k) | Spot::Cell(k, _) | Spot::Card(k, _) | Spot::Bar(k) if good(k) && (i.click || self.inside) => {
                        self.row = k;
                        if let Spot::Cell(_, c) = spot { self.cell = c; }
                        if i.click {
                            self.inside = true;
                            match spot {
                                Spot::Less(_) => left = true,
                                Spot::Card(_, c) => return Act::Pick(k, c),
                                Spot::Bar(_) => return Act::Level(k, (((x - place[0] - 10.0) / (place[2] - 20.0)).clamp(0.0, 1.0) * 10.0).round() as u8),
                                // A field takes letters: a click only chooses it.
                                _ => ok |= !matches!(rows.get(k).map(|r| &r.is), Some(Is::Field(_) | Is::Level(_))),
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if i.back {
            if self.way.take().is_some() {} else if self.inside { self.inside = false; } else if self.sure { self.sure = false; } else { return Act::Close; }
            return Act::Stay;
        }
        if !self.inside {
            let n = self.pages.len();
            if i.down || i.up { self.turned(if i.down { self.at + 1 } else { self.at + n - 1 } % n); return Act::Stay; }
            if ok && open.is_none() || right && !self.page().acts() { open = Some(self.at); }
            if open.is_none() { return Act::Stay; }
            match self.page() {
                Page::Resume => return Act::Close,
                p if p.acts() => { if self.sure { return if p == Page::Quit { Act::Quit } else { Act::Restart }; } self.sure = true; }
                // The lines of a page just turned to are not known yet: `held` chooses among them.
                p => if count > 0 || self.at != was { (self.inside, self.row) = (true, if p == Page::States { self.last } else { 0 }); if self.at == was { self.row = self.held(info); } },
            }
            return Act::Stay;
        }
        if count == 0 { self.inside = false; return Act::Stay; }
        if self.page() == Page::States {
            if let Some(w) = self.way {
                if left || right { self.way = Some(1 - w); } else if ok { return if w == 0 { Act::Load(self.row) } else { Act::Save(self.row) }; }
                return Act::Stay;
            }
            if ok { if info.shots[self.row].is_some() { self.way = Some(0); } else { return Act::Save(self.row); } return Act::Stay; }
            if right && self.row + 1 < count { self.row += 1; } else if left { self.row = self.row.saturating_sub(1); }
            if i.down && self.row + 2 < count { self.row += 2; } else if i.up && self.row >= 2 { self.row -= 2; }
            return Act::Stay;
        }
        let k = self.row;
        let field = matches!(rows.get(k).map(|r| &r.is), Some(Is::Field(_)));
        if field && (i.erase || !i.text.is_empty()) { return Act::Type(k, i.text.clone(), i.erase); }
        let ways = |down: bool, times: usize| { let mut at = k; for _ in 0..times { let next = if down { (at + 1..count).find(|&k| good(k)) } else { (0..at).rev().find(|&k| good(k)) }; match next { Some(n) => at = n, None => break } } at };
        if i.down || i.tab && field || ok && field { self.row = ways(true, 1); if i.down && self.row == k { self.row = (0..count).find(|&k| good(k)).unwrap_or(0); } return Act::Stay; }
        if i.up { self.row = ways(false, 1); if self.row == k { self.row = count - 1; } return Act::Stay; }
        if i.page_down || i.page_up { self.row = ways(i.page_down, 6); return Act::Stay; }
        let Some(r) = rows.get(k) else { return Act::Stay };
        if i.delete || i.erase { return Act::Delete(k, self.cell); }
        if !(ok || left || right) { return Act::Stay; }
        match &r.is {
            Is::Switch(_) | Is::Choice(..) => Act::Change(k, left),
            Is::Button(_) if ok => Act::Change(k, false),
            Is::Level(v) => Act::Level(k, if left { v.saturating_sub(1) } else { (v + 1).min(10) }),
            Is::Cards(_, at) => Act::Pick(k, match at { None => 0, Some(c) if left => (c + 2) % 3, Some(c) => (c + 1) % 3 }),
            Is::Cells(_) if ok => Act::Cell(k, self.cell),
            Is::Cells(l) => { self.cell = if left { self.cell.saturating_sub(1) } else { (self.cell + 1).min(l.len() - 1) }; Act::Stay }
            _ => Act::Stay,
        }
    }

    /// Top of the box about the game under the list, and the height of a line of it.
    fn list(&self) -> (f32, f32) {
        let n = self.pages.len() as f32;
        let tall = ((END - TOP - 138.0) / n).clamp(40.0, 48.0);
        (TOP + n * tall, tall)
    }
    /// Over a finished picture, `wide` dots wide.
    pub fn draw(&self, dots: &mut [u32], wide: usize, info: &Info) {
        let c = &mut Canvas::new(dots, wide);
        self.spots.borrow_mut().clear();
        let spot = |place: [f32; 4], s: Spot| self.spots.borrow_mut().push((place, s));
        let (page, away, time) = (self.page(), (1.0 - self.shown) * -60.0, self.tick as f32 / 60.0);
        let (paged, tint) = (!page.acts(), page.color());
        // The game darkens, but not under the middle of the panels, which hide it.
        let (veil, right, beside) = (self.dim / 100.0 * self.shown, c.w as f32 / c.u, if paged { LEFT + WIDE } else { LEFT - EDGE } - ROUND + away);
        for p in [[0.0, 0.0, right, EDGE + ROUND], [0.0, END - ROUND, right, HIGH - END + ROUND], [0.0, EDGE + ROUND, beside.min(LEFT + ROUND + away), END - EDGE - 2.0 * ROUND], [beside, EDGE + ROUND, right - beside, END - EDGE - 2.0 * ROUND]] {
            // To whole dots, so that no line shows where they meet.
            let (at, to) = ([p[0], p[1]].map(|v| (v * c.u).round() / c.u), [p[0] + p[2], p[1] + p[3]].map(|v| (v * c.u).round() / c.u));
            c.rect([at[0], at[1], to[0] - at[0], to[1] - at[1]], 0.0, 0, veil);
        }
        let panel = |c: &mut Canvas, x: f32, w: f32, colors: [u32; 2]| {
            let p = [x, EDGE, w, END - EDGE];
            c.shadow(p, ROUND, 18.0);
            c.plate(p, ROUND, colors, 0.97);
            c.waves(p, ROUND, time, tint);
            c.frame(p, ROUND, 1.0, TEXT, 0.15);
        };
        if paged { panel(c, LEFT + away, WIDE, [mix(PLATE[1], tint, 34), GROUND[0]]); }
        panel(c, EDGE + away, LEFT - 2.0 * EDGE, [PLATE[1], GROUND[1]]);

        // On the left: the game, then the pages.
        let (x, inner) = (30.0 + away, LEFT - 60.0);
        c.text(Bold, 13.0, x, 25.0, ACCENT, &if self.game { "Pause" } else { t(["Réglages", "Settings", "Ajustes", "Einstellungen", "Impostazioni"]) }.to_uppercase());
        let beside = match info.cover {
            Some((w, d)) if *w > 0 && !d.is_empty() => {
                // As large as its place allows, whatever its shape.
                let (cw, ch) = (*w as f32, (d.len() / w) as f32);
                let k = (100.0 / cw).min(110.0 / ch);
                let (cw, ch) = (cw * k, ch * k);
                c.shadow([x, 52.0, cw, ch], 12.0, 10.0);
                c.image([x, 52.0, cw, ch], 12.0, d, *w, false, 1.0);
                c.frame([x, 52.0, cw, ch], 12.0, 1.0, TEXT, 0.2);
                cw + 14.0
            }
            _ => 0.0,
        };
        let (size, line) = if beside > 0.0 { (17.0, 20.0) } else if wrap(Bold, 24.0, info.title, inner).len() < 3 { (24.0, 28.0) } else { (17.0, 20.0) };
        let most = (112.0 / line) as usize;
        let l = wrap(Bold, size, info.title, inner - beside);
        for (k, words) in l.iter().take(most).enumerate() {
            let words = if k + 1 == most && l.len() > most { format!("{words}…") } else { words.clone() };
            c.fitted(Bold, size, x + beside, 50.0 + k as f32 * line, TEXT, &words, inner - beside);
        }
        let (under, tall) = self.list();
        let pill = |y: f32| [EDGE + 10.0 + away, y, LEFT - 2.0 * EDGE - 20.0, tall - 6.0];
        c.tile(pill(self.bar), 40.0, if self.inside { PLATE.map(|p| mix(p, tint, 50)) } else { BUTTON });
        for (k, &p) in self.pages.iter().enumerate() {
            let (y, here) = (TOP + k as f32 * tall, k == self.at);
            let (on, mid) = (here && !self.inside, y + (tall - 6.0) / 2.0);
            spot([0.0, y, LEFT, tall], Spot::Page(k));
            if on { let [a, b, w, h] = pill(y); self.aim.set([a, b, w, h, h / 2.0]); }
            c.rect([28.0 + away, mid - 13.0, 26.0, 26.0], 13.0, if on { INK } else { p.color() }, if on { 0.14 } else { 0.22 });
            c.icon(p as u8, 41.0 + away, mid, 6.8, if on { INK } else { p.color() });
            let words = match p {
                Page::Quit if on && self.sure => ["Vraiment quitter ?", "Really quit?", "¿Salir de verdad?", "Wirklich beenden?", "Uscire davvero?"],
                Page::Restart if on && self.sure => ["Vraiment ?", "Really?", "¿De verdad?", "Wirklich?", "Davvero?"],
                Page::Resume if !self.game => CLOSE, p => p.name(),
            };
            c.fitted(Bold, 17.0, 64.0 + away, mid - 9.8, if on { INK } else if here { TEXT } else { SOFT }, t(words), LEFT - 96.0 + if p == Page::Resume { -24.0 } else { 0.0 });
            if p == Page::Resume && !self.pad { c.ends(Bold, 13.0, LEFT - 36.0 + away, mid - 8.0, if on { INK } else { MUTED }, "F1"); }
        }
        if self.sure {
            let words = if page == Page::Quit && info.kept { ["La partie reprendra ici la prochaine fois.", "The game will go on from here next time.", "La partida seguirá aquí la próxima vez.", "Beim nächsten Mal geht es hier weiter.", "La partita riprenderà da qui."] }
                else { ["Ce qui n'est pas sauvegardé sera perdu.", "What is not saved will be lost.", "Lo que no esté guardado se perderá.", "Nicht Gespeichertes geht verloren.", "Ciò che non è salvato andrà perso."] };
            // Under the list, or over the game when the list goes down to the keys.
            let l = wrap(Regular, 15.0, t(words), inner);
            if under + 48.0 <= END { for (k, w) in l.iter().enumerate() { c.text(Regular, 15.0, x, under + 6.0 + k as f32 * 18.0, AMBER, w); } }
            else {
                let (w, y) = (font::width(Regular, 15.0 * c.u, t(words)) / c.u, TOP + self.at as f32 * tall + (tall - 6.0) / 2.0);
                let p = [LEFT + 6.0 + away, y - 19.0, w + 36.0, 38.0];
                c.shadow(p, 19.0, 10.0);
                c.tile(p, 19.0, PLATE);
                c.text(Regular, 15.0, LEFT + 24.0 + away, y - 9.0, AMBER, t(words));
            }
        } else if let Some((time, rate)) = info.played {
            let (y, high) = (under + 6.0, if info.won.is_some() { 116.0 } else { 78.0 });
            if y + high <= END - 8.0 {
                c.tile([EDGE + 10.0 + away, y, LEFT - 2.0 * EDGE - 20.0, high], 18.0, PLATE);
                let min = time.as_secs() / 60;
                let mut l = vec![(["Cette partie", "This session", "Esta partida", "Diese Partie", "Questa partita"], if min < 60 { format!("{min} min") } else { format!("{} h {} min", min / 60, min % 60) }),
                    (["Vitesse", "Speed", "Velocidad", "Tempo", "Velocità"], format!("{} {}", rate.round(), t(RATE)))];
                if let Some((won, all)) = info.won { l.push((Page::Success.name(), format!("{won} / {all}"))); }
                for (k, (what, value)) in l.iter().enumerate() {
                    let y = y + 13.0 + k as f32 * 29.0;
                    c.text(Regular, 15.0, x + 6.0, y, MUTED, t(*what));
                    c.ends(Bold, 16.0, x + inner - 6.0, y - 1.0, TEXT, value);
                }
                if let Some((won, all)) = info.won { c.part([x + 6.0, y + 98.0, inner - 12.0, 7.0], won as f32 / all.max(1) as f32, AMBER, GROUND[0]); }
            }
        }

        if paged {
            let px = X + away + (1.0 - self.turn) * 22.0;
            c.alpha = self.turn;
            c.rect([px - 12.0, 28.0, 38.0, 38.0], 19.0, tint, 0.22);
            c.icon(page as u8, px + 7.0, 47.0, 10.0, tint);
            c.text(Bold, 28.0, px + 38.0, 31.0, TEXT, t(page.name()));
            if page == Page::States { self.states(c, px, info, &spot); } else { self.lines(c, px, tint, info, &spot); }
            c.alpha = 1.0;
        }
        if self.ring[2] > 0.0 { c.alpha = self.shown; c.ring(self.ring, time); c.alpha = 1.0; }

        // Below: the keys.
        let is = if self.inside { info.rows.get(self.held(info)).map(|r| &r.is) } else { None };
        let (enter, change, choose) = (if self.pad { "A" } else { t(["Entrée", "Enter", "Intro", "Enter", "Invio"]) }, ["Changer", "Change", "Cambiar", "Ändern", "Cambia"], ["Choisir", "Choose", "Elegir", "Wählen", "Scegli"]);
        let leave = if self.game { RESUME } else { CLOSE };
        let mut l = vec![(if self.pad { "Select + Start" } else { "F1" }, leave)];
        match is {
            _ if self.inside && page == Page::States => { l.push(("← →", choose)); l.push((enter, ["Valider", "Confirm", "Aceptar", "Bestätigen", "Conferma"])); }
            Some(Is::Switch(_)) if page == Page::Codes => { l.push((enter, change)); if !self.pad { l.push((t(["Suppr", "Del", "Supr", "Entf", "Canc"]), ["Effacer", "Delete", "Borrar", "Löschen", "Elimina"])); } }
            Some(Is::Cells(_)) => { l.push(("← →", ["Colonne", "Column", "Columna", "Spalte", "Colonna"])); l.push((enter, change)); }
            Some(Is::Switch(_) | Is::Choice(..) | Is::Level(_) | Is::Cards(..)) => l.push(("← →", change)),
            Some(Is::Field(_)) => l.push((enter, ["Suivant", "Next", "Siguiente", "Weiter", "Avanti"])),
            Some(Is::Button(_)) => l.push((enter, choose)),
            _ if self.inside => {}
            _ => l.push((enter, choose)),
        }
        l.push((if self.pad { "B" } else { t(["Échap", "Esc", "Esc", "Esc", "Esc"]) }, if self.inside || self.sure { ["Retour", "Back", "Volver", "Zurück", "Indietro"] } else { leave }));
        let sizes: Vec<_> = l.iter().map(|(cap, says)| (c.width(Bold, 13.0, cap) + 18.0, c.width(Regular, 14.0, t(*says)))).collect();
        let bar = [EDGE, HIGH - FOOT + 4.0, sizes.iter().map(|(a, b)| a + b + 26.0).sum::<f32>() + 2.0, 32.0];
        c.alpha = self.shown;
        c.plate(bar, 16.0, GROUND, 0.88);
        c.frame(bar, 16.0, 1.0, TEXT, 0.15);
        let mut kx = EDGE + 5.0;
        for ((cap, says), (w, long)) in l.into_iter().zip(sizes) {
            c.tile([kx, bar[1] + 5.0, w, 22.0], 11.0, PLATE);
            c.text(Bold, 13.0, kx + 9.0, bar[1] + 8.5, TEXT, cap);
            c.text(Regular, 14.0, kx + w + 7.0, bar[1] + 8.0, SOFT, t(says));
            kx += w + long + 26.0;
        }
        c.alpha = 1.0;
    }

    fn states(&self, c: &mut Canvas, px: f32, info: &Info, spot: &dyn Fn([f32; 4], Spot)) {
        let keys = t(["F5 sauve et F7 charge pendant le jeu", "F5 saves and F7 loads during the game", "F5 guarda y F7 carga durante el juego", "F5 speichert und F7 lädt im Spiel", "F5 salva e F7 carica durante il gioco"]);
        let from = px + 52.0 + c.width(Bold, 28.0, t(Page::States.name()));
        let w = c.width(Regular, 14.0, keys).min(px + ACROSS + 6.0 - from);
        c.fitted(Regular, 14.0, px + ACROSS + 6.0 - w, 40.0, MUTED, keys, w + 0.5);
        let lines = info.shots.len().div_ceil(2).max(1) as f32;
        let (gap, w) = (14.0, (ACROSS + 28.0 - 14.0) / 2.0);
        let h = ((END - 16.0 - LIST) - (lines - 1.0) * gap) / lines;
        let h = h.min(210.0);
        for (k, shot) in info.shots.iter().enumerate() {
            let (x, y) = (px - 14.0 + (k % 2) as f32 * (w + gap), LIST + (k / 2) as f32 * (h + gap));
            let on = self.inside && k == self.held(info);
            spot([x, y, w, h], Spot::Shot(k));
            c.tile([x, y, w, h], 16.0, PLATE);
            let pic = [x + 5.0, y + 5.0, w - 10.0, h - 37.0];
            match shot { Some(s) => c.image(pic, 12.0, s.dots, s.wide, true, if on || !self.inside { 1.0 } else { 0.75 }), None => { c.rect(pic, 12.0, GROUND[1], 0.45); c.middle(Regular, 15.0, x + w / 2.0, y + (h - 32.0) / 2.0 - 8.0, MUTED, t(["Vide", "Empty", "Vacío", "Leer", "Vuoto"])); } }
            c.text(Bold, 15.0, x + 14.0, y + h - 25.0, TEXT, &format!("{} {}", t(["Place", "Slot", "Hueco", "Platz", "Posto"]), k + 1));
            if let Some(s) = shot { c.ends(Regular, 14.0, x + w - 14.0, y + h - 24.5, MUTED, &ago(s.age)); }
            if on { self.aim.set([x, y, w, h, 16.0]); }
            if let (true, Some(way)) = (on, self.way) {
                let bw = (w - 38.0) / 2.0;
                c.rect(pic, 12.0, GROUND[1], 0.5);
                for (j, words) in [["Charger", "Load", "Cargar", "Laden", "Carica"], ["Remplacer", "Replace", "Reemplazar", "Ersetzen", "Sostituisci"]].into_iter().enumerate() {
                    let b = [x + 14.0 + j as f32 * (bw + 10.0), y + (h - 32.0) / 2.0 - 17.0, bw, 34.0];
                    spot(b, Spot::Way(j));
                    c.tile(b, 17.0, if way == j { BUTTON } else { PLATE });
                    if way == j { self.aim.set([b[0], b[1], b[2], b[3], 17.0]); }
                    let words = t(words);
                    let room = c.width(Bold, 15.0, words).min(bw - 16.0);
                    c.fitted(Bold, 15.0, b[0] + (bw - room) / 2.0, b[1] + 8.5, if way == j { INK } else { TEXT }, words, room + 0.5);
                }
            }
        }
    }

    /// The lines of a page and what the chosen one does.
    fn lines(&self, c: &mut Canvas, px: f32, tint: u32, info: &Info, spot: &dyn Fn([f32; 4], Spot)) {
        let (rows, places) = (&info.rows, Self::places(&info.rows, info.prizes.len()));
        let (end, room) = (places[places.len() - 1], BOX - LIST - 8.0);
        let here = |y: f32| LIST + y - self.scroll;
        // The ring stays in the list, even around a line that slides out of it.
        let aim = |[x, y, w, h]: [f32; 4], r: f32| { let (from, to) = (y.max(LIST), (y + h).min(BOX - 8.0)); if to > from { self.aim.set([x, from, w, to - from, r]); } };
        c.clip(LIST - 6.0, BOX - 7.0);
        let row = self.held(info);
        let mut band = 0;
        for (k, r) in rows.iter().enumerate() {
            let (y, tall) = (here(places[k]), r.tall());
            band = if matches!(r.is, Is::Cells(_) | Is::Show(_)) { band + 1 } else { 0 };
            if y + tall < LIST - 6.0 || y > BOX { continue; }
            // Only what is in sight can be pointed at.
            let (from, to) = (y.max(LIST), (y + tall).min(BOX - 8.0));
            let seen = |x: f32, w: f32| [x, from, w, to - from];
            let (on, right) = (self.inside && k == row, px + ACROSS);
            // The plate of the usual lines, and its middle.
            let (whole, mid) = ([px - 14.0, y, ACROSS + 28.0, tall - 6.0], y + (tall - 6.0) / 2.0);
            if r.chosen() { spot(seen(px - 14.0, ACROSS + 28.0), Spot::Row(k)); }
            if matches!(r.is, Is::Switch(_) | Is::Choice(..) | Is::Level(_) | Is::Button(_) | Is::Field(_)) {
                c.tile(whole, 14.0, if on { PLATE.map(|p| mix(p, TEXT, 18)) } else { PLATE });
                if on { aim(whole, 14.0); }
            }
            let name = |c: &mut Canvas, room: f32| {
                let w = c.fitted(if on { Bold } else { Regular }, 17.0, px, mid - 9.0, TEXT, &r.name, room);
                if r.later { c.rect([px + w + 8.0, mid - 7.0, 6.0, 6.0], 3.0, AMBER, 1.0); }
            };
            match &r.is {
                Is::Title => { c.text(Bold, 13.0, px, y + 16.0, tint, &r.name.to_uppercase()); }
                Is::Switch(v) => {
                    name(c, ACROSS - 70.0);
                    let a = self.knobs.get(&k).copied().unwrap_or(*v as u8 as f32);
                    let n = (a * 256.0) as u32;
                    c.plate([right - 44.0, mid - 12.0, 44.0, 24.0], 12.0, [mix(GROUND[0], BUTTON[0], n), mix(GROUND[0], BUTTON[1], n)], 1.0);
                    c.rect([right - 41.0 + a * 20.0, mid - 9.0, 18.0, 18.0], 9.0, mix(MUTED, 0xFFFFFF, n), 1.0);
                }
                Is::Choice(v, other) => {
                    let (pad, vw) = (if on { 18.0 } else { 0.0 }, c.width(Bold, 16.0, v).min(270.0));
                    name(c, ACROSS - vw - 56.0);
                    c.fitted(Bold, 16.0, right - pad - vw, mid - 8.5, if *other { tint } else { SOFT }, v, 270.0);
                    if on {
                        let l = right - pad - vw - 10.0;
                        c.point(l, mid, -7.0, ACCENT);
                        c.point(right - 8.0, mid, 7.0, ACCENT);
                        spot(seen(l - 24.0, 40.0), Spot::Less(k));
                    }
                }
                Is::Level(v) => {
                    let (w, l) = (170.0, right - 232.0);
                    name(c, ACROSS - 250.0);
                    c.ends(Bold, 16.0, right, mid - 8.5, if *v > 0 { tint } else { SOFT }, &format!("{} %", *v as u32 * 10));
                    c.part([l, mid - 4.0, w, 8.0], *v as f32 / 10.0, tint, GROUND[0]);
                    c.rect([l + w * *v as f32 / 10.0 - 8.0, mid - 8.0, 16.0, 16.0], 8.0, 0xFFFFFF, 1.0);
                    spot(seen(l - 10.0, w + 20.0), Spot::Bar(k));
                }
                Is::Button(v) => {
                    let w = if v.is_empty() { 0.0 } else { c.width(Bold, 16.0, v).min(240.0) };
                    name(c, ACROSS - w - 40.0);
                    c.fitted(Bold, 16.0, right - 16.0 - w, mid - 8.5, SOFT, v, 240.0);
                    c.point(right - 8.0, mid, 7.0, if on { ACCENT } else { MUTED });
                }
                Is::Field(v) => {
                    name(c, 150.0);
                    let (x, w) = (px + 160.0, ACROSS - 152.0);
                    c.rect([x, y + 5.0, w, tall - 16.0], 10.0, GROUND[1], if on { 0.75 } else { 0.45 });
                    // The end of a long text is what matters.
                    let mut from = 0;
                    while c.width(Regular, 16.0, &v[from..]) > w - 24.0 { from += v[from..].chars().next().map_or(1, char::len_utf8); }
                    let used = c.text(Regular, 16.0, x + 12.0, mid - 8.5, TEXT, &v[from..]);
                    if on && self.tick / 25 % 2 == 0 { c.rect([x + 13.0 + used, mid - 9.0, 2.0, 18.0], 1.0, ACCENT, 1.0); }
                }
                Is::Heads(l) | Is::Cells(l) | Is::Show(l) => {
                    let (head, still) = (matches!(r.is, Is::Heads(_)), matches!(r.is, Is::Show(_)));
                    // One line in two on a lighter band.
                    if !head && band % 2 == 1 { c.rect([px - 14.0, y, ACROSS + 28.0, tall], 12.0, TEXT, 0.05); }
                    if on && still { aim([px - 10.0, y + 2.0, ACROSS + 20.0, tall - 4.0], 12.0); }
                    if head { c.text(Bold, 14.0, px, y + 3.0, MUTED, &r.name); } else { c.fitted(Bold, 16.0, px, y + 7.5, TEXT, &r.name, if l.len() > 2 { 142.0 } else { 200.0 }); }
                    let first = if l.len() > 2 { 150.0 } else { 206.0 };
                    let w = (ACROSS + 6.0 - first) / l.len().max(1) as f32;
                    for (j, v) in l.iter().enumerate() {
                        let x = px + first + j as f32 * w;
                        // The last column is the pad: what the player holds is brighter.
                        let mine = l.len() < 2 || l.len() == 2 && !still || (j + 1 == l.len()) == self.pad;
                        if head { c.fitted(Bold, 14.0, x, y + 3.0, if mine { tint } else { MUTED }, v, w - 10.0); continue; }
                        let lit = on && !still && j == self.cell;
                        if lit { let b = [x - 9.0, y + 4.0, w - 4.0, tall - 8.0]; c.tile(b, 13.0, BUTTON); aim(b, 13.0); }
                        if !still { spot(seen(x - 8.0, w), Spot::Cell(k, j)); }
                        c.fitted(if mine || lit { Bold } else { Regular }, 16.0, x, y + 7.5, if lit { INK } else if mine { TEXT } else { MUTED }, v, w - 18.0);
                    }
                }
                Is::Cards(l, at) => {
                    let (gap, ch) = (10.0, 84.0);
                    let cw = (ACROSS + 28.0 - 2.0 * gap) / 3.0;
                    for (j, [name, a, b]) in l.iter().enumerate() {
                        let (x, used) = (px - 14.0 + j as f32 * (cw + gap), *at == Some(j));
                        spot([x, from, cw, (ch - (from - y)).max(0.0)], Spot::Card(k, j));
                        c.tile([x, y, cw, ch], 18.0, if used { BUTTON } else { PLATE });
                        if on && at.unwrap_or(0) == j { aim([x, y, cw, ch], 18.0); }
                        c.icon(20 + j as u8, x + cw - 23.0, y + 23.0, 8.0, if used { INK } else { tint });
                        c.fitted(Bold, 17.0, x + 14.0, y + 13.0, if used { INK } else { TEXT }, name, cw - 54.0);
                        c.fitted(Regular, 14.0, x + 14.0, y + 38.0, if used { INK } else { SOFT }, a, cw - 26.0);
                        c.fitted(Regular, 13.0, x + 14.0, y + 57.0, if used { INK } else { MUTED }, b, cw - 26.0);
                    }
                }
            }
        }
        for (j, p) in info.prizes.iter().enumerate() {
            let k = rows.len() + j;
            let y = here(places[k]);
            if y + PRIZE < LIST - 6.0 || y > BOX { continue; }
            let on = self.inside && k == row;
            spot([px - 14.0, y.max(LIST), ACROSS + 28.0, (y + PRIZE).min(BOX - 8.0) - y.max(LIST)], Spot::Row(k));
            let whole = [px - 14.0, y, ACROSS + 28.0, PRIZE - 6.0];
            c.tile(whole, 16.0, if p.got { [mix(PLATE[0], AMBER, 56), mix(PLATE[1], AMBER, 16)] } else { PLATE });
            if on { aim(whole, 16.0); }
            let badge = [px - 6.0, y + 6.0, 40.0, 40.0];
            match p.badge { Some((w, d)) if *w > 0 => c.image(badge, 10.0, d, *w, true, if p.got { 1.0 } else { -0.6 }), _ => { c.rect(badge, 10.0, GROUND[1], 0.5); c.icon(Page::Success as u8, px + 14.0, y + 26.0, 10.0, if p.got { AMBER } else { MUTED }); } }
            if p.got { c.frame(badge, 10.0, 2.0, AMBER, 1.0); }
            let points = p.points.to_string();
            c.fitted(Bold, 16.0, px + 46.0, y + 7.5, if p.got || on { TEXT } else { SOFT }, p.title, ACROSS - 96.0);
            c.fitted(Regular, 14.0, px + 46.0, y + 28.0, MUTED, p.text, ACROSS - 96.0);
            c.ends(Bold, 16.0, px + ACROSS, y + 17.0, if p.got { AMBER } else { MUTED }, &points);
        }
        c.whole();
        // How far down the list is.
        if end > room + 7.0 {
            let (h, x) = (room - 8.0, px + ACROSS + 18.5);
            c.rect([x, LIST + 4.0, 4.0, h], 2.0, GROUND[1], 0.6);
            c.rect([x, LIST + 4.0 + h * self.scroll / end, 4.0, h * room / end], 2.0, tint, 1.0);
        }
        // What the pictures a second were before the menu came.
        if let (Page::Smooth, Some((_, rate)), true) = (self.page(), info.played, end + 96.0 < room) {
            let (y, rate) = (LIST + end + 12.0, rate.round());
            let w = c.text(Bold, 46.0, px, y, TEXT, &rate.to_string());
            c.text(Regular, 15.0, px + w + 10.0, y + 25.0, MUTED, t(["images par seconde avant la pause", "pictures a second before the pause", "imágenes por segundo antes de la pausa", "Bilder pro Sekunde vor der Pause", "immagini al secondo prima della pausa"]));
            c.part([px, y + 66.0, ACROSS, 8.0], rate / 60.0, tint, GROUND[1]);
        }
        let whole = [px - 14.0, BOX, ACROSS + 28.0, 90.0];
        c.rect(whole, 18.0, GROUND[1], 0.5);
        c.frame(whole, 18.0, 1.0, TEXT, 0.1);
        let k = if self.inside { self.held(info) } else { (0..rows.len()).find(|&k| rows[k].chosen()).unwrap_or(0) };
        if let Some(r) = rows.get(k) {
            let l = wrap(Regular, 15.0, &r.about, ACROSS);
            for (j, w) in l.iter().take(4).enumerate() { c.text(Regular, 15.0, px, BOX + 9.0 + j as f32 * 18.5, SOFT, w); }
            if r.later && l.len() < 4 {
                let y = BOX + 65.0;
                c.rect([px + 1.0, y + 6.0, 6.0, 6.0], 3.0, AMBER, 1.0);
                c.text(Regular, 14.0, px + 15.0, y, MUTED, t(["Au prochain lancement du jeu", "From the next start of the game", "En el próximo inicio del juego", "Ab dem nächsten Start des Spiels", "Dal prossimo avvio del gioco"]));
            }
        } else if let Some(p) = info.prizes.get(k - rows.len()) {
            for (j, w) in wrap(Regular, 15.0, p.text, ACROSS).iter().take(3).enumerate() { c.text(Regular, 15.0, px, BOX + 9.0 + j as f32 * 18.5, SOFT, w); }
            let far = p.far.filter(|f| f.1 > 0 && !p.got);
            let said = match far { _ if p.got => t(["Gagné", "Won", "Conseguido", "Gewonnen", "Ottenuto"]).into(), Some((n, of)) => format!("{} / {of}", n.min(of)), None if !p.known => t(["Non pris en charge", "Not supported", "No compatible", "Nicht unterstützt", "Non supportato"]).into(), None => t(["À gagner", "To win", "Por conseguir", "Noch offen", "Da ottenere"]).to_string() };
            let w = c.text(Bold, 14.0, px, BOX + 66.0, if p.got { AMBER } else { MUTED }, &said);
            if let Some((n, of)) = far { c.part([px + w + 14.0, BOX + 72.0, ACROSS - w - 14.0, 7.0], n as f32 / of as f32, GREEN, GROUND[0]); }
        }
    }
}
const RATE: [&str; 5] = ["i/s", "fps", "fps", "B/s", "fps"];
fn ago(age: u64) -> String {
    let (n, unit) = match age { 0..60 => return t(["À l'instant", "Just now", "Ahora mismo", "Gerade eben", "Proprio ora"]).into(), a @ 60..3600 => (a / 60, "min"), a @ 3600..86400 => (a / 3600, "h"), a => (a / 86400, t(["j", "d", "d", "T", "g"])) };
    let [before, after] = [["Il y a ", ""], ["", " ago"], ["Hace ", ""], ["Vor ", ""], ["", " fa"]][column().min(4)];
    format!("{before}{n} {unit}{after}")
}

/// `n` 256ths of the way from a colour to another.
fn mix(a: u32, b: u32, n: u32) -> u32 {
    let (n, m) = (n.min(256), 256 - n.min(256));
    ((a & 0xFF00FF) * m + (b & 0xFF00FF) * n >> 8 & 0xFF00FF) | ((a & 0xFF00) * m + (b & 0xFF00) * n >> 8 & 0xFF00)
}
/// The same for a whole line, two dots at a time: each part of a dot has sixteen bits to itself.
fn blend(row: &mut [u32], c: u32, n: u32) {
    if n >= 256 { return row.fill(c); }
    const ODD: u64 = 0x00FF_00FF_00FF_00FF;
    let (m, both) = (256 - n as u64, c as u64 | (c as u64) << 32);
    let (low, high) = ((both & ODD) * n as u64, (both >> 8 & ODD) * n as u64);
    let mut l = row.chunks_exact_mut(2);
    for d in &mut l {
        let v = d[0] as u64 | (d[1] as u64) << 32;
        let v = ((v & ODD) * m + low) >> 8 & ODD | ((v >> 8 & ODD) * m + high) & !ODD;
        (d[0], d[1]) = (v as u32, (v >> 32) as u32);
    }
    for d in l.into_remainder() { *d = mix(*d, c, n); }
}
/// Words on lines that are not too long.
fn wrap(f: Face, size: f32, t: &str, wide: f32) -> Vec<String> {
    let mut l = vec![String::new()];
    for w in t.split_whitespace() {
        let last = l.last_mut().unwrap();
        let longer = if last.is_empty() { w.to_string() } else { format!("{last} {w}") };
        if last.is_empty() || font::width(f, size, &longer) <= wide { *last = longer; } else { l.push(w.into()); }
    }
    l
}

thread_local! { static DRAWINGS: RefCell<HashMap<(u8, u32), Rc<Mask>>> = RefCell::default(); }
/// Whether a point is in a small drawing, which goes from -1 to 1 both ways: those of the pages, then of the cards from 20 on.
fn within(what: u8, x: f32, y: f32) -> bool {
    let rect = |l: f32, t: f32, r: f32, b: f32| x >= l && x < r && y >= t && y < b;
    let far = |a: f32, b: f32| (x - a).hypot(y - b);
    let ring = |a: f32, b: f32, r: f32, w: f32| (far(a, b) - r).abs() < w / 2.0;
    // The edge of a rectangle with rounded corners.
    let frame = |l: f32, t: f32, r: f32, b: f32, c: f32, w: f32| { let (dx, dy) = ((x - (l + r) / 2.0).abs() - (r - l) / 2.0 + c, (y - (t + b) / 2.0).abs() - (b - t) / 2.0 + c); (dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - c).abs() < w / 2.0 };
    let angle = y.atan2(x);
    match what {
        0 => x > -0.7 && y.abs() < (0.95 - x) * 0.576,
        // A diskette.
        1 => frame(-0.95, -0.95, 0.95, 0.95, 0.2, 0.24) || rect(-0.45, -0.95, 0.45, -0.3) || rect(-0.55, 0.2, 0.55, 0.9),
        2 => frame(-1.1, -0.85, 1.1, 0.55, 0.2, 0.24) || rect(-0.55, 0.83, 0.55, 1.07),
        3 => (0..3).any(|i| { let i = i as f32; rect(-1.0 + i * 0.75, 0.3 - i * 0.6, -0.5 + i * 0.75, 0.95) }),
        4 => rect(-1.0, -0.35, -0.5, 0.35) || x >= -0.55 && x < 0.0 && y.abs() < 0.35 + (x + 0.55) || (y.atan2(x - 0.1).abs() < 0.8 && (ring(0.1, 0.0, 0.45, 0.19) || ring(0.1, 0.0, 0.9, 0.19))),
        5 => frame(-1.15, -0.6, 1.15, 0.65, 0.55, 0.19) || rect(-0.75, -0.1, -0.2, 0.1) || rect(-0.57, -0.28, -0.37, 0.28) || far(0.3, 0.18) < 0.15 || far(0.7, -0.15) < 0.15,
        // A star.
        6 => { let a = (angle + std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU / 5.0) - std::f32::consts::PI / 5.0; let r = x.hypot(y - 0.05) / 1.25; let (p, q) = (r * a.abs().cos(), r * a.abs().sin()); p * 0.951 + q * -0.309 < 0.44 && p < 0.86 && { let edge = 0.42 + (q / 0.62) * 0.42; p < edge.max(0.42) } }
        7 => rect(-0.6, -0.95, 0.6, -0.25) || far(0.0, -0.3) < 0.6 && y > -0.3 || ring(-0.62, -0.5, 0.34, 0.19) || ring(0.62, -0.5, 0.34, 0.19) || rect(-0.12, 0.1, 0.12, 0.75) || rect(-0.55, 0.7, 0.55, 0.98),
        // A toothed wheel.
        8 => { let r = x.hypot(y); r > 0.36 && r < 0.74 || r >= 0.7 && r < 1.02 && (angle * 8.0 / std::f32::consts::TAU).rem_euclid(1.0) < 0.5 }
        // An arrow that goes round.
        9 => ring(0.0, 0.05, 0.75, 0.26) && !(angle > -1.35 && angle < -0.2) || { let (u, v) = (x - 0.12, y + 0.7); u > 0.0 && u < 0.6 && v.abs() < (0.6 - u) * 0.75 },
        10 => (x - y).abs() < 0.17 && x.abs() < 0.75 || (x + y).abs() < 0.17 && x.abs() < 0.75,
        // Dots, a disc, lines.
        20 => rect(-0.9, -0.9, -0.3, -0.3) || rect(-0.3, -0.3, 0.3, 0.3) || rect(0.3, 0.3, 0.9, 0.9) || rect(0.3, -0.9, 0.9, -0.3) || rect(-0.9, 0.3, -0.3, 0.9),
        21 => far(0.0, 0.0) < 0.85,
        _ => rect(-0.9, -0.9, 0.9, 0.9) && (y + 0.9).rem_euclid(0.5) < 0.28,
    }
}
fn drawing(what: u8, r: f32) -> Rc<Mask> {
    DRAWINGS.with_borrow_mut(|l| {
        if l.len() > 200 { l.clear(); }
        l.entry((what, (r * 16.0) as u32)).or_insert_with(|| {
            let half = (r * 1.25).ceil() as i32;
            let w = 2 * half as usize;
            // Sixteen points for each dot.
            let cover = (0..w * w).map(|k| { let n = (0..16).filter(|s| within(what, ((k % w) as f32 + (s % 4) as f32 / 4.0 + 0.125 - half as f32) / r, ((k / w) as f32 + (s / 4) as f32 / 4.0 + 0.125 - half as f32) / r)).count(); (n * 255 / 16) as u8 }).collect();
            Rc::new(Mask { left: -half, top: -half, w, cover, step: 0.0 })
        }).clone()
    })
}

/// A picture to draw on. `u`: dots for each unit; `alpha`: of all that is drawn; lines from `top` to `end` only.
struct Canvas<'a> { dots: &'a mut [u32], w: i32, u: f32, alpha: f32, top: i32, end: i32 }
impl Canvas<'_> {
    fn new(dots: &mut [u32], w: usize) -> Canvas<'_> { let h = (dots.len() / w) as i32; Canvas { dots, w: w as i32, u: h as f32 / HIGH, alpha: 1.0, top: 0, end: h } }
    fn clip(&mut self, top: f32, end: f32) { (self.top, self.end) = ((top * self.u) as i32, (end * self.u) as i32); }
    fn whole(&mut self) { (self.top, self.end) = (0, self.dots.len() as i32 / self.w); }
    /// Each dot around a place takes the colour that `paint` gives from its middle, in dots.
    fn paint(&mut self, [x, y, w, h]: [f32; 4], paint: impl Fn(f32, f32) -> (u32, f32)) {
        let (l, r) = ((x.floor() as i32).clamp(0, self.w), ((x + w).ceil() as i32).clamp(0, self.w));
        for j in (y.floor() as i32).max(self.top)..((y + h).ceil() as i32).min(self.end) {
            let row = &mut self.dots[(j * self.w + l) as usize..(j * self.w + r) as usize];
            for (k, d) in row.iter_mut().enumerate() { let (c, a) = paint((l + k as i32) as f32 + 0.5, j as f32 + 0.5); if a > 0.0 { *d = mix(*d, c, (a * self.alpha * 256.0) as u32); } }
        }
    }
    fn sized(&self, p: [f32; 4]) -> [f32; 4] { p.map(|v| v * self.u) }
    /// A rectangle with rounded corners.
    fn rect(&mut self, place: [f32; 4], r: f32, c: u32, a: f32) { self.plate(place, r, [c, c], a); }
    /// The same, from a colour at the top to another at the bottom.
    fn plate(&mut self, place: [f32; 4], r: f32, [top, bottom]: [u32; 2], a: f32) {
        let p = self.sized(place);
        let r = (r * self.u).min(p[2] / 2.0).min(p[3] / 2.0);
        let (l, e) = ((p[0].floor() as i32).clamp(0, self.w), ((p[0] + p[2]).ceil() as i32).clamp(0, self.w));
        // Between the corners a line is all alike.
        let (from, to) = (((p[0] + r + 1.0).ceil() as i32).clamp(l, e), ((p[0] + p[2] - r - 1.0).floor() as i32).clamp(l, e));
        let to = to.max(from);
        let a = a * self.alpha * 256.0;
        for j in (p[1].floor() as i32).max(self.top)..((p[1] + p[3]).ceil() as i32).min(self.end) {
            let y = j as f32 + 0.5;
            let c = if top == bottom { top } else { mix(top, bottom, ((y - p[1]) / p[3] * 256.0).clamp(0.0, 256.0) as u32) };
            let row = &mut self.dots[(j * self.w) as usize..][..self.w as usize];
            for x in (l..from).chain(to..e) { let n = (inside(p, r, x as f32 + 0.5, y) * a) as u32; if n > 0 { let d = &mut row[x as usize]; *d = mix(*d, c, n); } }
            blend(&mut row[from as usize..to as usize], c, (inside(p, r, p[0] + p[2] / 2.0, y) * a) as u32);
        }
    }
    /// Around the edge of a place, in dots, from `out` outside it to `deep` inside: `paint` gets how far it is, and the point.
    /// `even`: the colour depends only on how far it is, so that a line is all alike between the corners.
    fn edge(&mut self, p: [f32; 4], r: f32, out: f32, deep: f32, even: bool, paint: impl Fn(f32, f32, f32) -> (u32, f32)) {
        let r = r.min(p[2] / 2.0).min(p[3] / 2.0).max(deep);
        let at = |v: f32| (v.floor() as i32).clamp(0, self.w);
        let (from, l, e, to) = (at(p[0] - out), at(p[0] + r + 1.0), at(p[0] + p[2] - r), at(p[0] + p[2] + out + 1.0));
        let (l, e) = (l.min(e), e);
        // Beside the straight part, only what is near the edge.
        let (near, last) = (at(p[0] + deep + 1.0).min(l), at(p[0] + p[2] - deep).max(e));
        for j in ((p[1] - out).floor() as i32).max(self.top)..((p[1] + p[3] + out).ceil() as i32).min(self.end) {
            let y = j as f32 + 0.5;
            let dy = (y - p[1] - p[3] / 2.0).abs() - p[3] / 2.0;
            let row = &mut self.dots[(j * self.w) as usize..][..self.w as usize];
            let mut dot = |x: i32| { let v = x as f32 + 0.5; let (c, a) = paint(far(p, r, v, y), v, y); let n = (a * self.alpha * 256.0) as u32; if n > 0 { let d = &mut row[x as usize]; *d = mix(*d, c, n); } };
            if dy <= -r - 1.0 { (from..near).chain(last..to).for_each(dot); continue; }
            (from..l).chain(e..to).for_each(&mut dot);
            if dy < -deep { continue; }
            if !even { (l..e).for_each(dot); continue; }
            let (c, a) = paint(dy, 0.0, 0.0);
            blend(&mut row[l as usize..e as usize], c, (a * self.alpha * 256.0) as u32);
        }
    }
    fn frame(&mut self, place: [f32; 4], r: f32, w: f32, c: u32, a: f32) {
        let (p, w) = (self.sized(place), w * self.u);
        self.edge(p, r * self.u, 1.0, w + 1.0, true, |d, _, _| (c, ((0.5 - d).clamp(0.0, 1.0) - (0.5 - d - w).clamp(0.0, 1.0)) * a));
    }
    /// A plate with a light edge, like the buttons and the tiles of Decompii.
    fn tile(&mut self, place: [f32; 4], r: f32, colors: [u32; 2]) { self.plate(place, r, colors, 1.0); self.frame(place, r, 0.8, TEXT, 0.13); }
    /// What a panel leaves in the dark around it.
    fn shadow(&mut self, place: [f32; 4], r: f32, blur: f32) {
        let (p, r, b) = (self.sized([place[0], place[1] + blur / 5.0, place[2], place[3]]), r * self.u, blur * self.u);
        self.edge(p, r, b, blur / 5.0 * self.u + 1.0, true, |d, _, _| { let k = 1.0 - (d / b).clamp(0.0, 1.0); (0, 0.5 * k * k) });
    }
    /// The cursor of Decompii: a ring of two colours that turn, and its glow. It stays off what it surrounds.
    fn ring(&mut self, [x, y, w, h, r]: [f32; 5], time: f32) {
        let grow = 2.5;
        let (p, r) = (self.sized([x - grow, y - grow, w + 2.0 * grow, h + 2.0 * grow]), (r.min(w / 2.0).min(h / 2.0) + grow) * self.u);
        let (thick, glow) = (3.0 * self.u, 9.0 * self.u);
        let (mx, my) = (p[0] + p[2] / 2.0, p[1] + p[3] / 2.0);
        self.edge(p, r, glow, 1.0, false, |d, x, y| {
            if d < -0.5 || d > glow { return (0, 0.0); }
            let line = (d + 0.5).min(thick + 0.5 - d).clamp(0.0, 1.0);
            let k = 1.0 - d / glow;
            let halo = 0.42 * k * k * (d + 0.5).clamp(0.0, 1.0);
            if line == 0.0 { return (ACCENT, halo); }
            let two = (0.5 + 0.5 * ((y - my).atan2(x - mx) + time * 1.4).sin()) * 256.0;
            (mix(ACCENT, mix(ACCENT, SECOND, two as u32), (line * 256.0) as u32), line.max(halo))
        });
    }
    /// The ribbons that sway at the bottom of Decompii, within a panel.
    fn waves(&mut self, place: [f32; 4], r: f32, time: f32, tint: u32) {
        use std::f32::consts::TAU;
        let (p, r) = (self.sized(place), r * self.u);
        // For each column: where each ribbon starts, and where the round corner of the panel ends them.
        let first = (p[0].ceil() as i32).clamp(0, self.w);
        let columns: Vec<([f32; 3], i32)> = (first..((p[0] + p[2]).floor() as i32).clamp(first, self.w)).map(|i| {
            let at = i as f32 + 0.5 - p[0];
            let (x, c) = (at / p[2], (r - at.min(p[2] - at)).max(0.0));
            ([(0.30, 0.16, 0.8), (0.20, -0.22, 1.1), (0.11, 0.30, 1.4)].map(|(high, speed, turns): (f32, f32, f32)| p[1] + p[3] * (1.0 - high - ((x * TAU * turns + time * speed * TAU).sin() * 0.035 + (x * 9.0 - time * speed).cos() * 0.012))),
                (p[1] + p[3] - r + (r * r - c * c).sqrt()) as i32)
        }).collect();
        // Each hides a little of what is under it.
        let much = |n: f32| (n * self.alpha * 256.0) as u32;
        let steps = [0.0, 0.05, 0.112, 0.183].map(much);
        for y in ((p[1] + p[3] * 0.64) as i32).max(self.top)..((p[1] + p[3]).ceil() as i32).min(self.end) {
            let row = &mut self.dots[(y * self.w + first) as usize..];
            for (d, (tops, end)) in row.iter_mut().zip(&columns) {
                if y >= *end { continue; }
                let n = tops.iter().filter(|&&t| y as f32 + 0.5 > t).count();
                if n > 0 { *d = mix(*d, tint, steps[n]); }
            }
        }
    }
    /// A bar, a part of it done.
    fn part(&mut self, [x, y, w, h]: [f32; 4], done: f32, c: u32, under: u32) {
        self.rect([x, y, w, h], h / 2.0, under, 1.0);
        if done > 0.0 { self.rect([x, y, (w * done.min(1.0)).max(h), h], h / 2.0, c, 1.0); }
    }
    /// A small triangle, `long` to the right, or to the left below zero.
    fn point(&mut self, x: f32, y: f32, long: f32, c: u32) {
        let (x, y, long, half) = (x * self.u, y * self.u, long * self.u, 5.0 * self.u);
        self.paint([x.min(x + long), y - half, long.abs(), 2.0 * half], |a, b| { let t = (a - x) / long; (c, ((1.0 - t) * half - (b - y).abs() + 0.5).clamp(0.0, 1.0)) });
    }
    fn stamp(&mut self, m: &Mask, x: i32, y: i32, c: u32) {
        if m.w == 0 { return; }
        let a = (self.alpha * 256.0) as u32;
        for (j, row) in m.cover.chunks(m.w).enumerate() {
            let y = y + m.top + j as i32;
            if y < self.top || y >= self.end { continue; }
            for (k, &v) in row.iter().enumerate() {
                let x = x + m.left + k as i32;
                if v > 0 && x >= 0 && x < self.w { let d = &mut self.dots[(y * self.w + x) as usize]; *d = mix(*d, c, (v as u32 + (v >> 7) as u32) * a >> 8); }
            }
        }
    }
    fn icon(&mut self, what: u8, x: f32, y: f32, r: f32, c: u32) { let m = drawing(what, r * self.u); self.stamp(&m, (x * self.u).round() as i32, (y * self.u).round() as i32, c); }
    fn width(&self, f: Face, size: f32, t: &str) -> f32 { t.chars().map(|c| if matches!(c, '←' | '→') { size * 1.05 } else { font::letter(f, c, size * self.u).step / self.u }).sum() }
    /// Returns its width.
    fn text(&mut self, f: Face, size: f32, x: f32, y: f32, c: u32, t: &str) -> f32 {
        let (mut at, y) = ((x * self.u).floor(), (y * self.u).floor());
        let from = at;
        for ch in t.chars() {
            // Not in every font.
            if matches!(ch, '←' | '→') {
                let (w, way) = (size * 0.9 * self.u, if ch == '→' { 1.0 } else { -1.0 });
                let (mx, my, thick) = (at + w / 2.0, y + size * 0.52 * self.u, size * 0.05 * self.u);
                let line = |x: f32, y: f32, a: (f32, f32), b: (f32, f32)| { let (dx, dy) = (b.0 - a.0, b.1 - a.1); let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0); (thick + 0.5 - (x - a.0 - t * dx).hypot(y - a.1 - t * dy)).clamp(0.0, 1.0) };
                let (tip, h) = ((mx + way * w * 0.4, my), w * 0.27);
                self.paint([at, my - h - 2.0, w, 2.0 * h + 4.0], |x, y| (c, line(x, y, (mx - way * w * 0.4, my), tip).max(line(x, y, (tip.0 - way * h, my - h), tip)).max(line(x, y, (tip.0 - way * h, my + h), tip))));
                at += size * 1.05 * self.u;
                continue;
            }
            let m = font::letter(f, ch, size * self.u);
            self.stamp(&m, at.round() as i32, y as i32, c);
            at += m.step;
        }
        (at - from) / self.u
    }
    fn ends(&mut self, f: Face, size: f32, x: f32, y: f32, c: u32, t: &str) { let w = self.width(f, size, t); self.text(f, size, x - w, y, c, t); }
    fn middle(&mut self, f: Face, size: f32, x: f32, y: f32, c: u32, t: &str) { let w = self.width(f, size, t); self.text(f, size, x - w / 2.0, y, c, t); }
    /// A little smaller if it is too long, then cut. Returns its width.
    fn fitted(&mut self, f: Face, size: f32, x: f32, y: f32, c: u32, t: &str, room: f32) -> f32 {
        let w = self.width(f, size, t);
        if w <= room { return self.text(f, size, x, y, c, t); }
        let small = (size * room / w).max(size * 0.8);
        let y = y + (size - small) / 2.0;
        if self.width(f, small, t) <= room { return self.text(f, small, x, y, c, t); }
        let mut cut: String = t.into();
        while !cut.is_empty() && self.width(f, small, &cut) + self.width(f, small, "…") > room { cut.pop(); }
        self.text(f, small, x, y, c, &format!("{}…", cut.trim_end()))
    }
    /// A picture `wide` dots wide. `fill`: its sides are cut so that it fills the place. `light`: 1 as it is; below zero, in grey.
    fn image(&mut self, place: [f32; 4], r: f32, from: &[u32], wide: usize, fill: bool, light: f32) {
        let high = from.len() / wide.max(1);
        if high == 0 { return; }
        let (p, r) = (self.sized(place), r * self.u);
        let (fw, fh) = (wide as f32, high as f32);
        let (kx, ky) = if fill { let k = (fw / p[2]).min(fh / p[3]); (k, k) } else { (fw / p[2], fh / p[3]) };
        let (ox, oy) = ((fw - p[2] * kx) / 2.0, (fh - p[3] * ky) / 2.0);
        let n = (light.abs() * 256.0) as u32;
        let half = |a: u32, b: u32| (a & b) + ((a ^ b) >> 1 & 0x7F7F7F);
        // Four points for each dot: smooth enough when it shrinks.
        let two = |v: i32, start: f32, o: f32, k: f32, most: usize| [0.25, 0.75].map(|q| ((o + (v as f32 + q - start) * k).max(0.0) as usize).min(most - 1));
        let (l, e) = ((p[0].floor() as i32).clamp(0, self.w), ((p[0] + p[2]).ceil() as i32).clamp(0, self.w));
        let columns: Vec<_> = (l..e).map(|x| two(x, p[0], ox, kx, wide)).collect();
        for y in (p[1].floor() as i32).max(self.top)..((p[1] + p[3]).ceil() as i32).min(self.end) {
            let [a, b] = two(y, p[1], oy, ky, high).map(|r| &from[r * wide..][..wide]);
            // The corners and the sides are the only dots covered in part.
            let mid = y as f32 + 0.5;
            let straight = mid > p[1] + r + 1.0 && mid < p[1] + p[3] - r - 1.0;
            let row = &mut self.dots[(y * self.w + l) as usize..(y * self.w + e) as usize];
            for (k, (d, &[i, j])) in row.iter_mut().zip(&columns).enumerate() {
                let c = half(half(a[i], a[j]), half(b[i], b[j]));
                let c = if light < 0.0 { ((c >> 16 & 255) * 2 + (c >> 8 & 255) * 5 + (c & 255)) / 8 * 0x010101 } else { c };
                let c = if n < 256 { mix(0, c, n) } else { c & 0xFFFFFF };
                let much = if straight && k > 1 && k + 2 < columns.len() { self.alpha } else { inside(p, r, (l + k as i32) as f32 + 0.5, mid) * self.alpha };
                *d = if much >= 0.999 { c } else { mix(*d, c, (much * 256.0) as u32) };
            }
        }
    }
}
/// How far a point is from a rectangle with rounded corners; below zero inside.
fn far(p: [f32; 4], r: f32, x: f32, y: f32) -> f32 {
    let (dx, dy) = ((x - p[0] - p[2] / 2.0).abs() - p[2] / 2.0 + r, (y - p[1] - p[3] / 2.0).abs() - p[3] / 2.0 + r);
    (if dx > 0.0 && dy > 0.0 { dx.hypot(dy) } else { dx.max(dy) }) - r
}
/// How much of the dot around a point is in it.
fn inside(p: [f32; 4], r: f32, x: f32, y: f32) -> f32 { (0.5 - far(p, r, x, y)).clamp(0.0, 1.0) }

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [Page; 10] = [Page::Resume, Page::States, Page::Picture, Page::Smooth, Page::Sound, Page::Controls, Page::Codes, Page::Success, Page::Restart, Page::Quit];
    fn cards() -> Is { Is::Cards(std::array::from_fn(|k| [format!("Carte {k}"), "Une ligne".into(), "Une autre ligne".into()]), Some(1)) }
    fn rows(page: Page) -> Vec<Row> {
        let r = |n: &str, is| Row::new(n, is, "Ce que fait ce réglage, en une phrase assez longue pour passer à la ligne suivante.");
        match page {
            Page::Picture => [cards()].into_iter().chain((0..12).map(|k| if k % 2 == 0 { Is::Switch(k == 4) } else { Is::Choice("Pixels nets".into(), k == 3) })).enumerate().map(|(k, is)| r(&format!("Réglage {k}"), is)).collect(),
            Page::Smooth => vec![r("Calée", Is::Switch(true)), r("Vitesse", Is::Choice("×4".into(), true)).later()],
            Page::Sound => vec![r("Volume", Is::Level(8)), r("Stéréo", Is::Switch(false))],
            Page::Controls => { let mut l = vec![r("", Is::Heads(["Joueur 1", "Joueur 2", "Manette"].map(String::from).into()))]; l.extend((0..8).map(|k| r(&format!("Bouton {k}"), Is::Cells(["X", "Retour arrière", "A / N2"].map(String::from).into())))); l.extend([r("Raccourcis", Is::Title), r("Menu", Is::Show(vec!["F1".into(), "Select + Start".into()]))]); l }
            Page::Codes => vec![r("Vies infinies", Is::Switch(true)), r("Nouveau code", Is::Title), r("Code", Is::Field("SXIOPO".into())), r("Nom", Is::Field(String::new())), r("Ajouter", Is::Button(String::new()))],
            Page::Success => vec![r("Compte", Is::Button("Moi".into()))],
            _ => vec![],
        }
    }
    fn info<'a>(page: Page, shot: &'a [u32]) -> Info<'a> {
        Info { title: "Un jeu", played: Some((Duration::from_secs(2520), 60.0)), rows: rows(page), won: Some((12, 48)), shots: (0..6).map(|k| (k % 3 != 1).then_some(Shot { dots: shot, wide: 64, age: 40 * 60 * k })).collect(),
            prizes: if page == Page::Success { (0..30).map(|k| Prize { title: "Un titre", text: "Finir le premier niveau", points: 10, got: k < 12, badge: None, far: Some((k, 40)), known: true }).collect() } else { vec![] }, ..Info::default() }
    }
    struct Player { m: Menu, shot: Vec<u32>, dots: Vec<u32> }
    impl Player {
        fn new() -> Player { Player { m: Menu::new(&ALL, true, false), shot: vec![0x3366AA; 64 * 48], dots: vec![0x204060; 1280 * 720] } }
        fn act(&mut self, f: impl Fn(&mut Keys)) -> Act { let mut i = Keys { key: true, ..Keys::default() }; f(&mut i); let info = info(self.m.page(), &self.shot); let a = self.m.update(&i, &info); self.look(); a }
        fn look(&mut self) { let info = info(self.m.page(), &self.shot); self.m.draw(&mut self.dots, 1280, &info); }
        fn settle(&mut self) { let info = info(self.m.page(), &self.shot); for k in 0..60 { self.m.update(&Keys::default(), &info); if k == 30 { self.m.draw(&mut self.dots, 1280, &info); } } self.m.draw(&mut self.dots, 1280, &info); }
        fn to(&mut self, page: Page) { while self.m.page() != page { self.act(|i| i.down = true); } self.act(|i| i.ok = true); }
        fn at(&self, s: Spot) -> (f32, f32) { let l = self.m.spots.borrow(); let p = l.iter().find(|p| p.1 == s).unwrap().0; (p[0] + p[2] / 2.0, p[1] + p[3] / 2.0) }
    }

    #[test]
    fn keys_lead_through_the_pages() {
        let mut p = Player::new();
        assert_eq!(p.act(|i| i.ok = true), Act::Close);
        assert_eq!(p.act(|i| i.back = true), Act::Close);
        p.to(Page::Picture);
        assert_eq!(p.act(|i| i.right = true), Act::Pick(0, 2));
        p.act(|i| i.down = true);
        assert_eq!(p.act(|i| i.left = true), Act::Change(1, true));
        assert_eq!(p.act(|i| i.back = true), Act::Stay);
        p.to(Page::Sound);
        assert_eq!((p.act(|i| i.right = true), p.act(|i| i.left = true)), (Act::Level(0, 9), Act::Level(0, 7)));
        p.act(|i| i.back = true);
        // The names of the columns are not a line to choose.
        p.to(Page::Controls);
        p.act(|i| i.right = true);
        assert_eq!(p.act(|i| i.ok = true), Act::Cell(1, 1));
        p.act(|i| i.up = true);
        assert_eq!(p.m.row, 10);
        p.act(|i| i.up = true);
        assert_eq!(p.m.row, 8);
        p.act(|i| i.back = true);
        p.to(Page::Codes);
        assert_eq!(p.act(|i| i.delete = true), Act::Delete(0, 0));
        p.act(|i| i.down = true);
        assert_eq!(p.act(|i| i.text = "A".into()), Act::Type(2, "A".into(), false));
        assert_eq!(p.act(|i| i.erase = true), Act::Type(2, String::new(), true));
        p.act(|i| i.ok = true); p.act(|i| i.tab = true);
        assert_eq!(p.act(|i| i.ok = true), Act::Change(4, false));
        p.act(|i| i.back = true);
        // The game is lost: asked twice, and forgotten when something else is chosen.
        p.to(Page::Quit);
        p.act(|i| i.up = true);
        assert_eq!(p.act(|i| i.ok = true), Act::Stay);
        assert_eq!(p.act(|i| i.ok = true), Act::Restart);
        p.act(|i| i.down = true);
        assert_eq!((p.act(|i| i.ok = true), p.act(|i| i.ok = true)), (Act::Stay, Act::Quit));
    }

    #[test]
    fn a_state_is_loaded_or_replaced() {
        let mut p = Player::new();
        p.to(Page::States);
        assert_eq!((p.m.shot(), p.act(|i| i.ok = true), p.act(|i| i.ok = true)), (Some(0), Act::Stay, Act::Load(0)));
        p.act(|i| i.right = true);
        assert_eq!(p.act(|i| i.ok = true), Act::Save(0));
        p.act(|i| i.back = true);
        // An empty place has nothing to load.
        p.act(|i| i.right = true);
        assert_eq!(p.act(|i| i.ok = true), Act::Save(1));
        p.act(|i| i.down = true);
        assert_eq!(p.m.shot(), Some(3));
        p.act(|i| i.back = true);
        assert_eq!(p.m.shot(), None);
    }

    #[test]
    fn the_mouse_does_the_same() {
        let mut p = Player::new();
        p.settle();
        let at = p.at(Spot::Page(4));
        p.act(|i| i.mouse = Some(at));
        assert!(p.m.page() == Page::Sound && !p.m.inside);
        p.act(|i| (i.mouse, i.click) = (Some(at), true));
        p.settle();
        assert!(p.m.inside);
        let (x, y) = p.at(Spot::Bar(0));
        assert_eq!(p.act(|i| (i.mouse, i.click) = (Some((x, y)), true)), Act::Level(0, 5));
        assert_eq!(p.act(|i| (i.mouse, i.click) = (Some((x + 500.0, y)), true)), Act::Stay);
        let at = p.at(Spot::Page(1));
        p.act(|i| (i.mouse, i.click) = (Some(at), true));
        p.settle();
        let at = p.at(Spot::Shot(2));
        assert_eq!(p.act(|i| (i.mouse, i.click) = (Some(at), true)), Act::Stay);
        let at = p.at(Spot::Way(1));
        assert_eq!(p.act(|i| (i.mouse, i.click) = (Some(at), true)), Act::Save(2));
        let at = p.at(Spot::Page(9));
        assert_eq!((p.act(|i| (i.mouse, i.click) = (Some(at), true)), p.act(|i| (i.mouse, i.click) = (Some(at), true))), (Act::Stay, Act::Quit));
    }

    /// The lines of a page change between two pictures: fewer of them, or another page under a click.
    #[test]
    fn a_page_can_change_under_the_choice() {
        let mut p = Player::new();
        p.to(Page::Picture);
        for _ in 0..12 { p.act(|i| i.down = true); }
        p.settle();
        for n in [5, 1, 0] {
            let mut less = info(Page::Picture, &p.shot);
            less.rows.truncate(n);
            p.m.draw(&mut p.dots, 1280, &less);
            p.m.update(&Keys::default(), &less);
            p.m.draw(&mut p.dots, 1280, &less);
            assert!(p.m.row < n.max(1));
        }
        // From a page that begins with a title to one with a single line.
        for from in ALL {
            for (k, page) in ALL.into_iter().enumerate().skip(1).filter(|p| !p.1.acts()) {
                let mut p = Player::new();
                if from != Page::Resume { p.to(from); }
                p.settle();
                let at = p.at(Spot::Page(k));
                let before = info(p.m.page(), &p.shot);
                p.m.update(&Keys { mouse: Some(at), click: true, ..Keys::default() }, &before);
                let mut one = info(page, &p.shot);
                one.prizes.clear();
                one.rows.truncate(if page == Page::Controls { 2 } else { 1 });
                p.m.draw(&mut p.dots, 1280, &one);
                p.m.update(&Keys::default(), &one);
                p.m.draw(&mut p.dots, 1280, &one);
                assert!(p.m.inside && p.m.page() == page && p.m.row == (page == Page::Controls) as usize, "{from:?} {page:?}");
            }
        }
    }

    #[test]
    fn the_chosen_line_stays_in_sight() {
        let mut p = Player::new();
        for page in [Page::Picture, Page::Success] {
            p.to(page);
            let n = rows(page).len() + if page == Page::Success { 30 } else { 0 };
            for k in 0..n + 3 {
                p.settle();
                let l = Menu::places(&rows(page), 30);
                let (y, end) = (l[p.m.row] - p.m.scroll, l[p.m.row + 1] - p.m.scroll);
                assert!(p.m.row == k % n && y > -1.0 && end <= BOX - LIST, "{page:?} {k} {y} {end}");
                p.act(|i| i.down = true);
            }
            p.act(|i| i.back = true);
        }
        assert!(p.m.seen(&rows(Page::Success)).contains(&0));
    }

    #[test]
    fn the_game_darkens_evenly() {
        let mut p = Player::new();
        for page in [Page::Resume, Page::Sound] {
            if page != Page::Resume { p.to(page); }
            p.settle();
            let mut dots = vec![0x204060; 1280 * 720];
            p.m.draw(&mut dots, 1280, &info(page, &p.shot));
            // Far enough from the panels, their shadow and the keys below.
            let from = if page == Page::Resume { 350 } else { 920 };
            assert!(dots.chunks(1280).take(640).all(|r| r[from..].iter().all(|&c| c == dots[1279])), "{page:?}");
        }
    }

    #[test]
    fn time_is_counted_without_the_menu() {
        let mut c = Clock::default();
        for _ in 0..600 { c.add(Duration::from_micros(16667)); }
        let (played, rate) = c.told();
        assert!(played.as_secs() == 10 && (rate - 60.0).abs() < 0.5);
        c.rest();
        c.beat();
        assert_eq!(c.told().0, played);
    }

    #[test]
    fn small_sounds_open_save_and_load() {
        for (rate, sound) in [32000, 44100, 48000].into_iter().flat_map(|r| [opening, saved, loaded].map(|s| (r, s))) {
            let l = sound(rate);
            let most = l.iter().map(|s| s[0].unsigned_abs()).max().unwrap();
            assert!((370..390).contains(&(l.len() as u32 * 1000 / rate)));
            // Heard, but under the game; it starts and ends without a click.
            assert!((3000..9000).contains(&most), "{most}");
            assert!(l[0] == [0; 2] && l[l.len() - 1][0].abs() < 50);
        }
        assert!(opening(48000) != saved(48000) && saved(48000) != loaded(48000));
    }

    /// `MENU_IMAGES=folder`: every page, to be looked at.
    #[test]
    fn every_page_is_drawn_at_any_size() {
        for (w, h) in [(1, 1), (160, 144), (1284, 720), (1920, 1080), (1000, 1200)] {
            for game in [true, false] {
                let mut p = Player::new();
                p.m.game = game;
                for page in ALL {
                    if page != Page::Resume { p.to(page); }
                    p.settle();
                    let mut dots = vec![0x204060; w * h];
                    p.m.draw(&mut dots, w, &info(page, &p.shot));
                    if w == 1920 && game { if let Some(d) = std::env::var_os("MENU_IMAGES") {
                        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
                        out.extend(dots.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
                        std::fs::write(std::path::Path::new(&d).join(format!("{page:?}.ppm")), out).unwrap();
                    } }
                    p.act(|i| i.back = true);
                }
            }
        }
    }
}
