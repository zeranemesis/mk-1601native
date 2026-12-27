//! What the player can do and change, as lines of the menu: over a game with F1, and in the launcher.
use crate::{cheats::{Cheats, Code}, filter::NAMES, lang::{self, say, tr}, menu::{Act, Clock, Info, Is, Keys, Menu, Page, Prize, Row, Shot}, ra::Book,
    ui::{key_name, Badges, Buttons, Config, Input, Pictures, Slots, AHEAD, BUTTONS, CHIP, CPU, DEAD, FAST, FORCE, PLACE, PLACES, PLAYERS, USUAL, XBOX}};

/// A setting.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Set { Full, Volume, Filter, Force, Curve, Melt, Exact, Sync, Tint, All, Chip, Fm, Psg, Dac, Quick, Cpu, Ahead, Fast, Rest, Place, Resume, Six, Second, Mouse, Dead, Covers, Language, Reset, Own }
impl Set {
    fn name(self) -> &'static str {
        match self {
            Set::Full => tr("Plein écran"), Set::Volume => tr("Volume"), Set::Filter => tr("Filtre"), Set::Force => tr("Lissage"), Set::Curve => tr("Tube bombé"), Set::Melt => tr("Fondre les trames"), Set::Exact => tr("Pixels entiers"),
            Set::Sync => tr("Image calée sur l'écran"), Set::Tint => tr("Couleurs de la console"), Set::All => tr("Sprites sans clignoter"), Set::Chip => tr("Modèle de console"), Set::Fm => tr("Synthèse FM"), Set::Psg => tr("Sons simples (PSG)"), Set::Dac => tr("Voix et batterie"),
            Set::Quick => tr("Son sans retard"), Set::Cpu => tr("Processeur"), Set::Ahead => tr("Réponse des boutons"), Set::Fast => tr("Avance rapide"), Set::Rest => tr("Pause hors fenêtre"), Set::Place => tr("Région"), Set::Resume => tr("Reprendre où j'ai quitté"), Set::Six => tr("Manette à 6 boutons"),
            Set::Second => tr("Clavier pour"), Set::Mouse => tr("Souris ou pistolet"), Set::Dead => tr("Zone morte du stick"), Set::Covers => tr("Jaquettes (Internet)"), Set::Language => "Langue / Language", Set::Reset => tr("Réglages d'origine"), Set::Own => tr("Réglages à part pour ce jeu"),
        }
    }
    /// What it does.
    fn about(self, c: &Config) -> &'static str {
        match self {
            Set::Full => tr("Un jeu s'ouvre toujours en plein écran. F11 change aussi."),
            Set::Volume => tr("Le son de tout le jeu."),
            // The menu is mixed by the processor, which has only the flat television.
            Set::Filter if c.filter == crate::filter::GLOW => tr("L'aspect de l'image. L'arrondi et le halo se voient en revenant au jeu."),
            Set::Filter => tr("L'aspect de l'image. Le jeu à droite montre le résultat."),
            Set::Force => tr("Pour le filtre lissé."),
            Set::Curve => tr("Pour le filtre « Télé à tube, halo ». Se voit en revenant au jeu."),
            Set::Melt => tr("Les damiers de points deviennent de vraies transparences."),
            Set::Exact => tr("Image plus petite, mais tous les pixels ont la même taille."),
            Set::Sync => tr("Défilements réguliers. Sans ce réglage, la carte graphique ne sert pas."),
            Set::Tint => tr("Sans ce réglage, elles sont plus vives."),
            Set::All => tr("Montre tous les personnages. La console en cache quand il y en a trop."),
            Set::Chip => tr("Le son change selon le modèle."),
            Set::Fm => tr("Musique et bruitages de synthèse."),
            Set::Psg => tr("Petits sons électroniques et bruits."),
            Set::Dac => tr("Sons enregistrés."),
            Set::Quick => tr("À couper si le son craque."),
            Set::Cpu => tr("Contre les ralentissements. Quelques jeux peuvent mal le supporter."),
            Set::Ahead => tr("Montre plus tôt l'effet des boutons. Demande un PC plus rapide."),
            Set::Fast => tr("Vitesse quand on tient Tab ou la gâchette droite."),
            Set::Rest => tr("Le jeu s'arrête quand vous passez à une autre fenêtre."),
            Set::Place => tr("Certains jeux changent selon le pays. 60 Hz est plus rapide que 50."),
            Set::Resume => tr("Garde la partie quand vous quittez, et propose de la reprendre."),
            Set::Six => tr("À couper si un jeu refuse les 6 boutons."),
            Set::Second => tr("Le joueur qui se sert du clavier."),
            Set::Mouse => tr("La souris du PC sert dans les jeux à la souris ou au pistolet."),
            Set::Dead => tr("Augmentez si le personnage avance tout seul."),
            Set::Covers => tr("Cherche les jaquettes sur Internet d'après le nom du jeu."),
            Set::Language => tr("Langue des menus."),
            Set::Reset => tr("Remet tout comme au départ, sauf les touches, le dossier et le compte."),
            Set::Own => tr("Les réglages d'image, de console et de commandes ne valent plus que pour ce jeu."),
        }
    }
    fn switch(self, c: &mut Config) -> Option<&mut bool> {
        Some(match self {
            Set::Full => &mut c.full, Set::Curve => &mut c.curve, Set::Melt => &mut c.melt, Set::Exact => &mut c.exact, Set::Sync => &mut c.sync, Set::Tint => &mut c.tint, Set::All => &mut c.all, Set::Quick => &mut c.quick,
            Set::Resume => &mut c.resume, Set::Rest => &mut c.rest, Set::Six => &mut c.six, Set::Mouse => &mut c.mouse, Set::Covers => &mut c.covers, _ => return None,
        })
    }
    fn level(self, c: &mut Config) -> Option<&mut u8> { Some(match self { Set::Volume => &mut c.volume, Set::Fm => &mut c.fm, Set::Psg => &mut c.psg, Set::Dac => &mut c.dac, _ => return None }) }
    /// Where a choice is kept, and what it can be.
    fn choice(self, c: &mut Config) -> Option<(&mut u8, Vec<String>)> {
        let words = |l: &[&'static str]| l.iter().map(|w| tr(w).to_string()).collect();
        Some(match self {
            Set::Filter => (&mut c.filter, words(&NAMES)), Set::Force => (&mut c.force, words(&FORCE)), Set::Chip => (&mut c.chip, words(&CHIP)), Set::Cpu => (&mut c.cpu, words(&CPU.map(|c| c.0))), Set::Ahead => (&mut c.ahead, words(&AHEAD)),
            Set::Fast => (&mut c.fast, FAST.map(|n| format!("×{n}")).into()), Set::Place => (&mut c.place, words(&PLACE)), Set::Second => (&mut c.second, words(&PLAYERS)), Set::Dead => (&mut c.dead, words(&DEAD.map(|d| d.0))), Set::Language => (&mut c.lang, words(&lang::NAMES)), _ => return None,
        })
    }
    fn is(self, c: &Config) -> Is {
        if self == Set::Own { return Is::Switch(c.all_games.is_some()); }
        let (mut c, mut usual) = (c.clone(), Config::default());
        if let Some(&mut on) = self.switch(&mut c) { return Is::Switch(on); }
        if let Some(&mut v) = self.level(&mut c) { return Is::Level(v); }
        if let (Some((&mut at, words)), Some((&mut first, _))) = (self.choice(&mut c), self.choice(&mut usual)) { return Is::Choice(words[at as usize].clone(), at != first); }
        Is::Button(String::new())
    }
    fn change(self, c: &mut Config, back: bool) {
        if let Some(on) = self.switch(c) { *on = !*on; }
        else if let Some((at, words)) = self.choice(c) { let n = words.len(); *at = ((*at as usize + if back { n - 1 } else { 1 }) % n) as u8; lang::set(c.lang); }
        else if self == Set::Own { if c.all_games.is_some() { c.leave(); } else { c.enter(""); } }
        // The keys stay: they have their own line for that.
        else if self == Set::Reset { c.reset(); }
    }
}

/// What a line of the menu does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Line { Words, Set(Set), Looks, /** By its number, on the keyboard and on both kinds of pads. */ Button(usize), /** It fires by itself. */ Auto(usize), Keys, Folder, Disk, Cheat(usize), Code, Add, User, Pass, Connect, Leave }
/// Filters of the three pictures.
const LOOKS: [u8; 3] = [0, 1, 4];
/// The other keys, on the keyboard and on the pad.
fn help() -> [[&'static str; 3]; 10] {
    [[tr("Menu"), tr("F1 ou Échap"), "Mode + Start"], [tr("Plein écran"), "F11", ""], [tr("Sauver l'état"), "F5", ""], [tr("Charger l'état"), "F7", ""], [tr("Changer de place"), "F6", ""], [tr("Avance rapide"), tr("Tenir Tab"), tr("Gâchette droite")],
    [tr("Revenir en arrière"), tr("Tenir Retour"), tr("Gâchette gauche")], [tr("Ralenti"), "F8", ""], [tr("Image par image"), "F9", ""], [tr("Photo de l'écran"), "F12", ""]]
}

/// The menu and what is being typed in it.
pub struct Board {
    menu: Menu,
    /// The key of this line is about to be pressed, for a player.
    waiting: Option<(Line, usize)>,
    /// Name and password of the account; a code and its name.
    user: String, pass: String, code: String, wrong: bool,
    playing: bool,
}
/// What the launcher has to do.
#[derive(PartialEq, Debug)]
pub enum Wish { Nothing, Close, Folder, Disk }
impl Board {
    fn new(pages: &[Page], game: bool, c: &Config, pad: bool) -> Board { Board { menu: Menu::new(pages, game, pad), waiting: None, user: c.user.clone(), pass: String::new(), code: String::new(), wrong: false, playing: game } }
    /// The settings of the launcher.
    pub fn launcher(c: &Config, pad: bool) -> Board { Board::new(&[Page::Resume, Page::General, Page::Picture, Page::Smooth, Page::Sound, Page::Controls, Page::Success], false, c, pad) }

    /// The lines of the page.
    fn lines(&self, c: &Config, l: &Cheats) -> Vec<(Line, Row)> {
        let set = |s: Set| (Line::Set(s), Row::new(s.name(), s.is(c), s.about(c)));
        let title = |t: &str| (Line::Words, Row::new(t, Is::Title, ""));
        let texts = |l: &[&str]| l.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        use Set::*;
        match self.menu.page() {
            Page::Picture => {
                let cards = [[tr("Pixels nets"), tr("Comme les données"), tr("du jeu")], [tr("Lissé"), tr("Contours arrondis"), "xBR"], [tr("Télé"), tr("Lignes et halo"), tr("d'un tube")]];
                let mut l = vec![(Line::Looks, Row::new("", Is::Cards(cards.map(|c| c.map(String::from)), LOOKS.iter().position(|&f| f == c.filter)), Filter.about(c)))];
                l.extend([Filter, Force, Curve, Melt, Full, Exact, Tint, All].map(set));
                if self.playing { l.extend([Own, Reset, Language].map(set)); }
                l
            }
            Page::Smooth => [Sync, Ahead, Cpu, Fast, Rest, Resume].map(set).into_iter().chain([(Line::Set(Place), Row::new(Place.name(), Place.is(c), Place.about(c)).later())]).collect(),
            Page::Sound => [Volume, Fm, Psg, Dac, Chip, Quick].map(set).into(),
            Page::Controls => {
                let press = |line: Line, who: usize, name: String| if self.waiting == Some((line, who)) { tr("Appuyez…").into() } else { name };
                let mut l = vec![(Line::Words, Row::new("", Is::Heads(texts(&[tr("Clavier"), tr("Manette Xbox"), tr("Autre manette")])), ""))];
                l.extend([10, 11, 9, 8].into_iter().chain(0..8).map(|b| {
                    let line = Line::Button(b);
                    let mut cells = vec![press(line, 0, key_name(if c.keys[b] != 0 { c.keys[b] } else { crate::win::usual(PLACES[b]) }))];
                    // A pad has its arrows.
                    if b > 7 { cells.extend(["–".into(), "–".into()]); } else { for kind in 0..2 { let n = given(&c.pads[kind], kind, b) - 1; cells.push(press(line, kind + 1, if kind == 0 { tr(XBOX[n as usize & 15]).into() } else { say!("Bouton {}", n + 1) })); } }
                    (line, Row::new(tr(BUTTONS[b]), Is::Cells(cells), tr("Entrée, puis la touche ou le bouton voulu. Échap annule, Retour arrière remet celui d'origine.")))
                }));
                l.push(title(tr("Tir automatique")));
                l.extend((0..6).map(|b| (Line::Auto(b), Row::new(BUTTONS[b], Is::Switch(c.auto >> b & 1 != 0), tr("Répète le bouton tant qu'il est tenu.")))));
                l.push(title(tr("Manette")));
                l.extend([Six, Dead, Second, Mouse].map(set));
                l.push((Line::Keys, Row::new(tr("Remettre les touches d'origine"), Is::Button(String::new()), tr("Celles du clavier et des manettes."))));
                l.push(title(tr("Pendant le jeu")));
                l.push((Line::Words, Row::new("", Is::Heads(texts(&[tr("Clavier"), tr("Manette")])), "")));
                l.extend(help().map(|[name, key, pad]| (Line::Words, Row::new(name, Is::Show(texts(&[key, pad])), ""))));
                l
            }
            Page::Codes => {
                let mut rows: Vec<_> = l.0.iter().enumerate().map(|(k, c)| (Line::Cheat(k), Row::new(&*c.text, Is::Switch(c.on), tr("Pas de succès tant qu'un code est actif.")))).collect();
                rows.push(title(if self.wrong { tr("Ce code n'est pas valable") } else { tr("Nouveau code") }));
                rows.push((Line::Code, Row::new(tr("Code"), Is::Field(self.code.clone()), tr("Game Genie : ABCD-EFGH. Action Replay : FFFE12:0009. Plusieurs ensemble : ABCD-EFGH+FFFE12:0009."))));
                rows.push((Line::Add, Row::new(tr("Ajouter ce code"), Is::Button(String::new()), tr("Il sert tout de suite, et reste d'une partie à l'autre."))));
                rows
            }
            Page::Success => {
                let about = tr("Les succès de RetroAchievements se gagnent en mode normal (softcore). Le mot de passe n'est pas conservé.");
                let mut l = if c.token.is_empty() { vec![title(tr("Votre compte RetroAchievements")), (Line::User, Row::new(tr("Nom"), Is::Field(self.user.clone()), about)), (Line::Pass, Row::new(tr("Mot de passe"), Is::Field("•".repeat(self.pass.chars().count())), about)), (Line::Connect, Row::new(tr("Se connecter"), Is::Button(String::new()), about))] }
                    else { vec![(Line::Leave, Row::new(tr("Se déconnecter"), Is::Button(c.user.clone()), about))] };
                if !c.said.is_empty() { l.push(title(&c.said)); }
                l
            }
            Page::General => {
                let mut l = vec![(Line::Folder, Row::new(tr("Dossier des jeux"), Is::Button(c.dir.file_name().unwrap_or(c.dir.as_os_str()).to_string_lossy().into()), c.dir.to_string_lossy()))];
                l.extend([Language, Covers].map(set));
                l.push((Line::Disk, Row::new(tr("Place prise par les mods"), Is::Button(String::new()), tr("Mods à effacer, ou à déplacer sur un autre disque."))));
                l.push(set(Reset));
                l
            }
            _ => vec![],
        }
    }
    /// True if the key or the button that was waited for came, or anything else was done with it.
    fn wait(&mut self, i: &Input, c: &mut Config) -> bool {
        let Some((line, who)) = self.waiting else { return false };
        let Line::Button(b) = line else { return true };
        match (i.key, i.pad) {
            (Some(0x1B), _) => self.waiting = None,
            // F1 stays the key of the menu.
            (Some(k), _) if who == 0 && k != 0x70 => { c.keys[b] = k; self.waiting = None; }
            // Whatever the column, it is the kind of the pad that counts. The button that had it takes the other: none does two things.
            (_, Some((kind, n))) if who > 0 => {
                let kind = kind as usize & 1;
                let l = &mut c.pads[kind];
                if let Some(o) = (0..8).find(|&k| k != b && given(l, kind, k) == n + 1) { l[o] = given(l, kind, b); }
                l[b] = n + 1;
                self.waiting = None;
            }
            _ => {}
        }
        true
    }
    /// Does what the menu asks for, unless it is not for the settings; something for the launcher, now and then.
    fn apply(&mut self, act: Act, what: &[Line], c: &mut Config, l: &mut Cheats) -> Wish {
        let line = |k: usize| what.get(k).copied().unwrap_or(Line::Words);
        match act {
            Act::Change(k, back) => match line(k) {
                Line::Set(s) => s.change(c, back),
                Line::Keys => (c.keys, c.pads, c.auto, c.dead) = ([0; 12], [[0; 8]; 2], 0, 1),
                Line::Auto(b) => c.auto ^= 1 << b,
                Line::Cheat(k) => l.0[k].on ^= true,
                Line::Add => {
                    // Some codes come in several parts.
                    let new: Option<Vec<_>> = self.code.split([' ', '+', ',']).filter(|t| !t.is_empty()).map(Code::new).collect();
                    match new { Some(n) if !n.is_empty() => { l.0.extend(n); self.code.clear(); self.wrong = false; } _ => self.wrong = true }
                }
                Line::Connect => c.said = if self.user.trim().is_empty() || self.pass.is_empty() { tr("Nom et mot de passe, s'il vous plaît") } else { c.ask = Some((self.user.trim().into(), std::mem::take(&mut self.pass))); tr("Connexion…") }.into(),
                Line::Leave => { c.token.clear(); c.said.clear(); }
                Line::Folder => return Wish::Folder,
                Line::Disk => return Wish::Disk,
                _ => {}
            },
            Act::Pick(_, k) => c.filter = LOOKS[k],
            Act::Level(k, v) => if let Line::Set(s) = line(k) { if let Some(to) = s.level(c) { *to = v; } },
            Act::Cell(k, who) => if who == 0 || matches!(line(k), Line::Button(..8)) { self.waiting = Some((line(k), who)); },
            Act::Type(k, text, erase) => {
                let (field, most) = match line(k) { Line::Code => (&mut self.code, 200), Line::User => (&mut self.user, 64), Line::Pass => (&mut self.pass, 64), _ => return Wish::Nothing };
                if erase { field.pop(); }
                let room = most - field.chars().count().min(most);
                field.extend(text.chars().take(room));
            }
            Act::Delete(k, who) => match line(k) { Line::Cheat(k) => { l.0.remove(k); } Line::Button(b) if who == 0 => c.keys[b] = 0, Line::Button(b @ ..8) => c.pads[who - 1][b] = 0, _ => {} },
            _ => {}
        }
        Wish::Nothing
    }
    /// One picture of the settings of the launcher.
    pub fn update(&mut self, i: &Input, c: &mut Config) -> Wish {
        let waited = self.wait(i, c);
        if i.f1 { return Wish::Close; }
        let (what, rows): (Vec<_>, _) = self.lines(c, &Cheats::default()).into_iter().unzip();
        let act = self.menu.update(&keys(i, waited), &Info { rows, ..Info::default() });
        if act == Act::Close { Wish::Close } else { self.apply(act, &what, c, &mut Cheats::default()) }
    }
    pub fn moves(&self) -> bool { self.waiting.is_some() || self.menu.moves() }
    pub fn draw(&self, dots: &mut [u32], wide: usize, c: &Config) {
        let rows = self.lines(c, &Cheats::default()).into_iter().map(|l| l.1).collect();
        self.menu.draw(dots, wide, &Info { title: "MK-1601native", rows, ..Info::default() });
    }
}
/// The button of a pad that plays the button `k`, 1 more than its number.
fn given(l: &Buttons, kind: usize, k: usize) -> u8 { if l[k] == 0 { USUAL[kind][k] + 1 } else { l[k] } }
/// For the menu. `waited`: they were for a button to choose.
fn keys(i: &Input, waited: bool) -> Keys {
    if waited { return Keys { key: i.key.is_some(), pad: i.pad.is_some(), ..Keys::default() }; }
    let delete = i.key == Some(0x2E);
    // Letters are typed with the arrows still free; the mouse comes in 640ths of the height of the picture.
    Keys { up: i.up, down: i.down, left: i.left, right: i.right, ok: i.ok, back: i.back || i.away, page_up: i.page_up, page_down: i.page_down, erase: i.erase, delete, tab: i.menu, text: i.text.clone(), key: i.key.is_some(), pad: i.pad.is_some(), mouse: i.mouse, click: i.click }
}

#[derive(PartialEq, Debug)]
pub enum Choice { Stay, Resume, Save(usize), Load(usize), Reset, Quit }
/// Menu shown over a paused game.
pub struct Pause { board: Board, game: Game, /** Cheat codes of the game. */ pub cheats: Cheats }
/// Its saved states, its name, and its cover among the pictures.
struct Game { slots: Slots, title: String, cover: String }
impl Game {
    fn info<'a>(&'a self, page: Page, rows: Vec<Row>, c: &Config, (book, badges, art): (&'a Book, &'a Badges, &'a Pictures), clock: &Clock) -> Info<'a> {
        let badge = |name: &str| badges.get(name).and_then(|p| p.as_ref());
        let shots = self.slots.iter().map(|s| s.as_ref().map(|s| Shot { dots: &s.shot, wide: s.wide, age: s.age })).collect();
        let prizes = if page != Page::Success || c.token.is_empty() { vec![] } else {
            book.list.iter().map(|t| Prize { title: &t.title, text: &t.text, points: t.points, got: t.got, badge: badge(&t.badge), known: t.trigger.is_some(), far: t.trigger.as_ref().and_then(|t| t.measured).map(|(n, of)| (n as u64, of as u64)) }).collect()
        };
        Info { title: &self.title, cover: art.get(&self.cover).and_then(|p| p.as_ref()), played: Some(clock.told()), rows, shots, prizes, won: (!book.list.is_empty()).then(|| (book.got(), book.list.len())), kept: c.resume }
    }
}
impl Pause {
    /// `slot`: the last place used. `pad`: opened with one.
    pub fn new(title: String, cover: String, slots: Slots, slot: usize, cheats: Cheats, c: &Config, pad: bool) -> Pause {
        let mut board = Board::new(&[Page::Resume, Page::States, Page::Picture, Page::Smooth, Page::Sound, Page::Controls, Page::Codes, Page::Success, Page::Restart, Page::Quit], true, c, pad);
        board.menu.last = slot;
        Pause { board, game: Game { slots, title, cover }, cheats }
    }
    pub fn update(&mut self, i: &Input, c: &mut Config, seen: (&Book, &Badges, &Pictures), clock: &Clock) -> Choice {
        // From anywhere, straight back to the game.
        if i.f1 { return Choice::Resume; }
        let waited = self.board.wait(i, c);
        let (what, rows): (Vec<_>, _) = self.board.lines(c, &self.cheats).into_iter().unzip();
        let info = self.game.info(self.board.menu.page(), rows, c, seen, clock);
        let act = self.board.menu.update(&keys(i, waited), &info);
        match act {
            Act::Close => Choice::Resume, Act::Save(k) => Choice::Save(k), Act::Load(k) => Choice::Load(k), Act::Restart => Choice::Reset, Act::Quit => Choice::Quit,
            act => { self.board.apply(act, &what, c, &mut self.cheats); Choice::Stay }
        }
    }
    /// Pictures to look for: the badges on the screen and just below.
    pub fn wanted(&self, c: &Config, book: &Book) -> Vec<String> {
        let rows: Vec<Row> = self.board.lines(c, &self.cheats).into_iter().map(|l| l.1).collect();
        let seen = self.board.menu.seen(&rows);
        book.list.iter().skip(seen.start).take(seen.len()).map(|t| t.badge.clone()).filter(|n| !n.is_empty()).collect()
    }
    pub fn moves(&self) -> bool { self.board.moves() }
    /// Over the picture of the game, `wide` dots wide.
    pub fn draw(&self, dots: &mut [u32], wide: usize, c: &Config, seen: (&Book, &Badges, &Pictures), clock: &Clock) {
        let rows = self.board.lines(c, &self.cheats).into_iter().map(|l| l.1).collect();
        self.board.menu.draw(dots, wide, &self.game.info(self.board.menu.page(), rows, c, seen, clock));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ra::Trophy, ui::{Slot, Waiting}};
    struct Player { p: Pause, c: Config, b: Book }
    impl Player {
        fn new(slots: Slots, codes: &str) -> Player { let c = Config::default(); Player { p: Pause::new("Jeu".into(), String::new(), slots, 0, Cheats::read(codes), &c, false), c, b: Book::default() } }
        fn act(&mut self, f: impl Fn(&mut Input)) -> Choice {
            let mut i = Input::default(); f(&mut i);
            let (badges, art, clock) = (Badges::new(), Pictures::new(), Clock::default());
            let r = self.p.update(&i, &mut self.c, (&self.b, &badges, &art), &clock);
            self.p.draw(&mut vec![0; 160 * 90], 160, &self.c, (&self.b, &badges, &art), &clock);
            r
        }
        fn open(&mut self, page: Page) { while self.p.board.menu.page() != page { self.act(|i| i.down = true); } self.act(|i| i.ok = true); }
        fn to(&mut self, line: Line) { let k = self.p.board.lines(&self.c, &self.p.cheats).iter().position(|l| l.0 == line).unwrap(); while self.p.board.menu.row() != k { self.act(|i| i.down = true); } }
        fn pages(&self) -> Vec<Page> { vec![Page::States, Page::Picture, Page::Smooth, Page::Sound, Page::Controls, Page::Codes, Page::Success] }
    }

    #[test]
    fn settings_survive_a_restart() {
        let mut p = Player::new(Default::default(), "");
        p.c.dir = "C:\\Jeux = MD".into();
        p.open(Page::Picture);
        p.act(|i| i.left = true);
        p.to(Line::Set(Set::Full)); p.act(|i| i.ok = true);
        assert!(p.c.filter == 4 && !p.c.full);
        p.act(|i| i.back = true); p.open(Page::Sound); p.act(|i| i.left = true); p.to(Line::Set(Set::Psg)); p.act(|i| i.left = true);
        assert!((p.c.volume, p.c.fm, p.c.psg) == (9, 10, 9));
        p.act(|i| i.back = true); p.open(Page::Controls);
        // A = Q; Escape leaves the key as it was.
        p.to(Line::Button(0)); p.act(|i| i.ok = true); p.act(|i| i.key = Some(0x51));
        p.act(|i| i.ok = true); p.act(|i| (i.key, i.back) = (Some(0x1B), true));
        assert!(p.c.keys[0] == 0x51 && p.c.keys[1..] == [0; 11]);
        // A pad has its own arrows.
        p.to(Line::Button(10)); p.act(|i| i.right = true); p.act(|i| i.ok = true); p.act(|i| i.pad = Some((0, 12))); p.act(|i| i.erase = true); p.act(|i| i.left = true);
        assert!(p.c.pads == [[0; 8]; 2]);
        p.to(Line::Button(0));
        // On the pad, A takes the button of B, which gets the one of A; then it fires by itself.
        p.act(|i| i.right = true); p.act(|i| i.ok = true); p.act(|i| (i.pad, i.ok) = (Some((0, 12)), true));
        p.to(Line::Auto(0)); p.act(|i| i.ok = true);
        assert!(p.c.pads == [[13, 15, 0, 0, 0, 0, 0, 0], [0; 8]] && p.c.auto == 1);
        // For one game: the others keep theirs.
        p.act(|i| i.back = true); p.open(Page::Picture);
        p.to(Line::Set(Set::Own)); p.act(|i| i.ok = true); p.to(Line::Set(Set::Filter)); p.act(|i| i.left = true);
        assert!(p.c.filter == 3 && Config::read(&p.c.write()).filter == 4);
        let own = p.c.write_own().unwrap();
        p.c.leave();
        assert!(p.c.filter == 4 && p.c.write_own().is_none() && Config::read(&p.c.write()).keys == p.c.keys);
        p.c.enter(&own);
        assert!(p.c.filter == 3);
        p.c.leave();
        // The pause in the background is for all games, and old settings have it.
        p.act(|i| i.back = true); p.open(Page::Smooth); p.to(Line::Set(Set::Rest)); p.act(|i| i.ok = true);
        assert!(!p.c.rest && !Config::read(&p.c.write()).rest && !p.c.write_own().is_some_and(|t| t.contains("pause=")) && Config::read("volume=3").rest);
        // Connecting: the password goes to the server only.
        p.act(|i| i.back = true); p.open(Page::Success);
        p.act(|i| i.text = "Moi".into()); p.act(|i| i.ok = true); p.act(|i| i.text = "secrets".into()); p.act(|i| i.erase = true); p.act(|i| i.ok = true); p.act(|i| i.ok = true);
        assert!(p.c.ask == Some(("Moi".into(), "secret".into())) && !p.c.write().contains("secret"));
        p.act(|i| i.back = true);
        assert_eq!(p.act(|i| i.back = true), Choice::Resume);
        let mut c = p.c;
        (c.ask, c.said, c.user, c.token) = (None, String::new(), "Moi".into(), "abc".into());
        c.waiting.push(Waiting { user: "Moi".into(), id: 5, hash: "ff".into(), when: 9 });
        assert!(Config::read(&c.write()) == c);
        // Everything but the keys and the account goes back as it was.
        Set::Reset.change(&mut c, false);
        assert!(c.rest && c.filter == 0 && c.volume == 10 && c.token == "abc" && c.keys[0] == 0x51 && c.pads[0][0] == 13 && c.auto == 1);
    }

    #[test]
    fn every_setting_has_a_line_that_changes_it() {
        let mut p = Player::new(Default::default(), "");
        for page in p.pages() {
            p.act(|i| i.back = true);
            p.open(page);
            for (k, (line, row)) in p.p.board.lines(&p.c, &Cheats::default()).into_iter().enumerate() {
                if let Line::Set(s) = line {
                    assert!(!row.name.is_empty() && !row.about.is_empty());
                    let first = Config { volume: 5, ..p.c.clone() };
                    let mut c = first.clone();
                    // The language is the same for all the tests.
                    if s == Set::Language { continue; }
                    let act = if let Is::Level(v) = row.is { Act::Level(k, v / 3) } else { Act::Change(k, false) };
                    p.p.board.apply(act, &vec![line; k + 1], &mut c, &mut Cheats::default());
                    assert!(c != first, "{s:?}");
                }
            }
        }
    }

    #[test]
    fn f1_leaves_from_any_page_and_the_game_is_not_lost_at_once() {
        let mut p = Player::new(Default::default(), "");
        for page in p.pages() { p.open(page); assert_eq!(p.act(|i| i.f1 = true), Choice::Resume); p.act(|i| i.back = true); }
        // Even while a key is chosen: F1 is never one of the game.
        p.open(Page::Controls); p.act(|i| i.ok = true);
        assert_eq!(p.act(|i| (i.key, i.f1) = (Some(0x70), true)), Choice::Resume);
        assert!(p.c.keys == [0; 12]);
        let mut p = Player::new(Default::default(), "");
        p.open(Page::Restart);
        assert_eq!(p.act(|i| i.ok = true), Choice::Reset);
        p.open(Page::Quit);
        assert_eq!(p.act(|i| i.ok = true), Choice::Quit);
        // In the launcher, the folder and the disk are for the launcher.
        let mut b = Board::launcher(&p.c, false);
        let mut act = |f: fn(&mut Input)| { let mut i = Input::default(); f(&mut i); b.update(&i, &mut p.c) };
        act(|i| i.down = true); act(|i| i.ok = true);
        assert_eq!(act(|i| i.ok = true), Wish::Folder);
        for _ in 0..3 { act(|i| i.down = true); }
        assert_eq!((act(|i| i.ok = true), act(|i| i.f1 = true)), (Wish::Disk, Wish::Close));
    }

    #[test]
    fn a_state_goes_to_its_place() {
        let slot = || Some(Slot { shot: vec![0x123456; 160 * 144], wide: 160, age: 90 });
        let mut p = Player::new([slot(), None, slot(), None, None, None], "");
        p.open(Page::States);
        assert_eq!(p.p.board.menu.shot(), Some(0));
        p.act(|i| i.right = true);
        // Nothing to load in the second place: it can only be filled.
        assert_eq!((p.p.board.menu.shot(), p.act(|i| i.ok = true)), (Some(1), Choice::Save(1)));
        p.act(|i| i.right = true); p.act(|i| i.ok = true);
        assert_eq!(p.act(|i| i.ok = true), Choice::Load(2));
        p.act(|i| i.right = true);
        assert_eq!(p.act(|i| i.ok = true), Choice::Save(2));
        // The badges in sight.
        p.c.token = "abc".into();
        p.b = Book { game: 1, list: (0..30).map(|n| Trophy { id: n, title: format!("Succès {n}"), text: "Une description plutôt longue".into(), points: 5, badge: "1".into(), got: n % 3 == 0, trigger: None }).collect() };
        p.act(|i| i.back = true); p.act(|i| i.back = true);
        p.open(Page::Success);
        for _ in 0..40 { p.act(|i| i.down = true); }
        assert_eq!(p.p.wanted(&p.c, &p.b)[0], "1");
    }

    #[test]
    fn a_minimized_window_still_has_a_menu() {
        // The pause opens by itself when the player leaves, even for the desktop: one dot is all the room there is then.
        let p = Player::new(Default::default(), "");
        let (book, badges, art) = (Book::default(), Badges::new(), Pictures::new());
        let mut dots = vec![0; 1];
        crate::ui::behind(&mut dots, 1, [0, 0, 1, 1], &(vec![0xFF; 1], 1));
        p.p.draw(&mut dots, 1, &p.c, (&book, &badges, &art), &Clock::default());
    }

    #[test]
    fn codes_are_typed() {
        let mut p = Player::new(Default::default(), "");
        p.open(Page::Codes);
        p.act(|i| i.text = "bonjour é".into()); p.to(Line::Add); p.act(|i| i.ok = true);
        assert!(p.p.cheats.0.is_empty());
        p.to(Line::Code); for _ in 0..9 { p.act(|i| i.erase = true); }
        p.act(|i| i.text = "gj6a-ca7a + FFFE12:0009".into()); p.act(|i| i.ok = true); p.act(|i| i.ok = true);
        assert_eq!(p.p.cheats.write(), "GJ6A-CA7A\nFFFE12:0009\n");
        p.to(Line::Cheat(1)); p.act(|i| i.ok = true);
        assert_eq!(p.p.cheats.write(), "GJ6A-CA7A\n-FFFE12:0009\n");
        p.to(Line::Cheat(0)); p.act(|i| i.key = Some(0x2E));
        assert_eq!(p.p.cheats.write(), "-FFFE12:0009\n");
    }
}
