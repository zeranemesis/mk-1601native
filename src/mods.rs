//! Mods: patches laid over a game in memory, never on its file, or whole games that take its place, as most mods of the Mega Drive are.
//! Beside the game, in the folder of the mods, or from GameBanana.
use crate::{cart::straight, delta, lang::{say, tr}, ra::Json, zip::{self, Entry}};
use std::{fs, path::{Path, PathBuf}};

// ---- Patches ----
const KINDS: [&str; 5] = ["ips", "bps", "ups", "xdelta", "vcdiff"];
/// Larger than any game.
const MOST: u64 = 64 << 20;
fn is_patch(name: &str) -> bool { name.trim_end().rsplit_once('.').is_some_and(|e| KINDS.contains(&e.1.to_ascii_lowercase().as_str())) }

/// Mods that are a whole game.
fn is_game(name: &str) -> bool { name.trim_end().rsplit_once('.').is_some_and(|e| ["bin", "md", "gen", "smd"].contains(&e.1.to_ascii_lowercase().as_str())) }
/// Whether it is one: neither a page of text, nor a disc, nor data for the tools of the author.
fn cartridge(d: &[u8]) -> bool { !zip::disc(d) && straight(d.to_vec()).get(0x100..0x104) == Some(b"SEGA") }
fn known(d: &[u8]) -> bool { [&b"PATCH"[..], b"BPS1", b"UPS1", DELTA].iter().any(|h| d.starts_with(h)) || cartridge(d) }

/// The game to play with this mod.
pub fn play(rom: &[u8], with: Vec<u8>) -> Result<Vec<u8>, String> {
    if cartridge(&with) { return Ok(straight(with)); }
    let mut out = apply(rom, &with)?;
    // Many games stop on a red screen when their sum is wrong, and many patches leave it so.
    if let Some(end) = out.get(0x1A4..0x1A8).map(|b| b.iter().fold(0, |v, &b| v << 8 | b as usize)) {
        let sum = out.get(0x200..out.len().min(end.saturating_add(1))).unwrap_or(&[]).chunks_exact(2).fold(0u16, |s, w| s.wrapping_add(u16::from_be_bytes([w[0], w[1]])));
        out[0x18E..0x190].copy_from_slice(&sum.to_be_bytes());
    }
    Ok(out)
}

fn crc(d: &[u8]) -> u32 {
    const TABLE: [u32; 256] = { let mut t = [0; 256]; let mut i = 0; while i < 256 { let (mut v, mut k) = (i as u32, 0); while k < 8 { v = v >> 1 ^ if v & 1 != 0 { 0xEDB8_8320 } else { 0 }; k += 1; } t[i] = v; i += 1; } t };
    !d.iter().fold(!0, |c, &b| c >> 8 ^ TABLE[(c as u8 ^ b) as usize])
}

/// How the patches of xdelta start.
const DELTA: &[u8] = b"\xD6\xC3\xC4";
/// The game once changed by a patch.
pub fn apply(rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    if let Some(p) = patch.strip_prefix(b"PATCH") { return ips(rom, p).ok_or(tr("PATCH ILLISIBLE").into()); }
    // It does not say which game it is for: a wrong one gives a wrong sum.
    if patch.starts_with(DELTA) { return delta::apply(rom, patch, MOST as usize).ok_or(tr("PATCH ILLISIBLE, OU POUR UN AUTRE JEU").into()); }
    let beat = patch.starts_with(b"BPS1");
    if !beat && !patch.starts_with(b"UPS1") || patch.len() < 16 { return Err(tr("PATCH ILLISIBLE").into()); }
    // Both end with the sums of the game before, the game after, and the patch itself.
    let end = patch.len() - 12;
    let sum = |k: usize| patch[end + k * 4..].iter().take(4).rev().fold(0, |v, &b| v << 8 | b as u32);
    if sum(2) != crc(&patch[..end + 8]) { return Err(tr("PATCH ILLISIBLE").into()); }
    if sum(0) != crc(rom) { return Err(tr("CE PATCH EST POUR UNE AUTRE VERSION DU JEU").into()); }
    let p = &patch[4..end];
    if beat { bps(rom, p) } else { ups(rom, p) }.filter(|o| crc(o) == sum(1)).ok_or(tr("PATCH ILLISIBLE").into())
}
/// Places and what goes there; no sum to tell whether it is the right game.
fn ips(rom: &[u8], mut p: &[u8]) -> Option<Vec<u8>> {
    let mut out = rom.to_vec();
    let mut take = |n: usize| { let (a, b) = p.split_at_checked(n)?; p = b; Some(a) };
    let big = |b: &[u8]| b.iter().fold(0, |v, &b| v << 8 | b as usize);
    loop {
        let at = take(3)?;
        if at == b"EOF" {
            // The game may be cut there.
            if let Some(n) = take(3) { out.truncate(big(n)); }
            return Some(out);
        }
        let at = big(at);
        let n = big(take(2)?);
        let (n, d) = if n == 0 { (big(take(2)?), take(1)?) } else { (n, take(n)?) };
        if out.len() < at + n { out.resize(at + n, 0); }
        for (o, v) in out[at..at + n].iter_mut().zip(d.iter().cycle()) { *o = *v; }
    }
}
/// A number of BPS and UPS.
fn number(p: &mut &[u8]) -> Option<u64> {
    let (mut v, mut unit) = (0u64, 1u64);
    loop {
        let (&b, rest) = p.split_first()?;
        *p = rest;
        v = v.checked_add((b as u64 & 127).checked_mul(unit)?)?;
        if b & 128 != 0 { return Some(v); }
        unit = unit.checked_mul(128)?;
        v = v.checked_add(unit)?;
    }
}
fn bps(rom: &[u8], mut p: &[u8]) -> Option<Vec<u8>> {
    let p = &mut p;
    let (from, to, note) = (number(p)?, number(p)?, number(p)?);
    if from != rom.len() as u64 || to > MOST { return None; }
    *p = p.get(note as usize..)?;
    let mut out = Vec::with_capacity(to as usize);
    // Where the last copies from the game and from the result ended.
    let mut at = [0i64; 2];
    while !p.is_empty() {
        let v = number(p)?;
        let n = (v >> 2) as usize + 1;
        if n as u64 > to - out.len() as u64 { return None; }
        match v & 3 {
            0 => out.extend(rom.get(out.len()..out.len() + n)?),
            1 => { out.extend(p.get(..n)?); *p = &p[n..]; }
            k => {
                let (d, a) = (number(p)?, &mut at[k as usize - 2]);
                *a = a.checked_add(if d & 1 != 0 { -((d >> 1) as i64) } else { (d >> 1) as i64 })?;
                let start = usize::try_from(*a).ok()?;
                if k == 2 { out.extend(rom.get(start..start.checked_add(n)?)?); }
                // It may read what it has just written.
                else { for i in start..start.checked_add(n)? { out.push(*out.get(i)?); } }
                *a += n as i64;
            }
        }
    }
    (out.len() as u64 == to).then_some(out)
}
fn ups(rom: &[u8], mut p: &[u8]) -> Option<Vec<u8>> {
    let p = &mut p;
    let (from, to) = (number(p)?, number(p)?);
    if from != rom.len() as u64 || to > MOST { return None; }
    let mut out = rom.to_vec();
    out.resize(to as usize, 0);
    let mut at = 0usize;
    while !p.is_empty() {
        at = at.checked_add(number(p)? as usize)?;
        loop {
            let (&x, rest) = p.split_first()?;
            *p = rest;
            // Past the end, only what the game had there.
            if let Some(o) = out.get_mut(at) { *o ^= x; }
            at += 1;
            if x == 0 { break; }
        }
    }
    Some(out)
}

// ---- Choosing ----
/// What a line of the menu does.
#[derive(Clone, PartialEq, Debug)]
pub enum Pick {
    /// With this mod, of this size.
    Play(PathBuf, u64), Ask(Ask),
    /// What the mods take on the disk; another folder for them; to erase one, and once it is sure; back to the page before.
    Disk, Folder, Erase(PathBuf, u64), Remove(PathBuf), Back,
}
/// To GameBanana: the mods of the game, the files of a mod, one of them (number, of its mod, name of the mod, name of the file).
#[derive(Clone, PartialEq, Debug)]
pub enum Ask { Mods, Files(u32, String), Install(u32, u32, String, String) }
#[derive(Clone, PartialEq, Debug)]
pub struct Page { pub title: String, pub list: Vec<(String, Pick)>, pub card: Option<Card> }
/// What a mod is: by whom and how liked, its description, and a picture with its width.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Card { pub by: String, pub text: String, pub image: Option<(usize, Vec<u32>)> }

/// Beside an installed mod: what its page said, then its picture as the site gave it.
fn sheet(mod_: &Path) -> PathBuf { let mut p = mod_.as_os_str().to_owned(); p.push(".fiche"); p.into() }
pub fn card(mod_: &Path) -> Option<Card> {
    let d = fs::read(sheet(mod_)).ok()?;
    let end = d.iter().position(|&b| b == 0)?;
    let words = String::from_utf8_lossy(&d[..end]);
    let (by, text) = words.split_once('\n')?;
    Some(Card { by: by.into(), text: text.into(), image: crate::net::picture(&d[end + 1..]) })
}

/// Mods at hand: `Game.ips` or `Game - Name.bps` beside the game, or anything in its own folder below `dir`.
pub fn local(e: &Entry, dir: &Path) -> Page {
    let look = |d: &Path| { let mut l: Vec<PathBuf> = fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).collect(); l.sort(); l };
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut all: Vec<_> = look(&dir.join(e.id())).into_iter().filter(|p| { let n = p.to_string_lossy(); is_patch(&n) || is_game(&n) }).collect();
    all.extend(look(e.file().parent().unwrap_or(Path::new(""))).into_iter().filter(|p| is_patch(&p.to_string_lossy()) && stem(p).strip_prefix(e.name.as_str()).is_some_and(|r| r.is_empty() || r.starts_with(" - "))));
    let mut list: Vec<_> = all.into_iter().map(|p| { let n = weight(&p); (stem(&p), Pick::Play(p, n)) }).collect();
    list.push((tr("CHERCHER SUR GAMEBANANA").into(), Pick::Ask(Ask::Mods)));
    list.push((tr("ESPACE DISQUE DES MODS").into(), Pick::Disk));
    Page { title: tr("JOUER AVEC UN MOD").into(), list, card: None }
}

// ---- Room on the disk ----
/// Of a mod, with its sheet.
fn weight(p: &Path) -> u64 { [p.into(), sheet(p)].iter().map(|p| fs::metadata(p).map_or(0, |m| m.len())).sum() }
pub fn size(n: u64) -> String {
    let tenth = |unit: u64| { let t = n * 10 / unit; if t < 100 { format!("{},{}", t / 10, t % 10) } else { (t / 10).to_string() } };
    if n >= 1 << 30 { say!("{} GO", tenth(1 << 30)) } else if n >= 1 << 20 { say!("{} MO", tenth(1 << 20)) } else { say!("{} KO", n.div_ceil(1024)) }
}
/// Room left on the disk of a folder, which may not be there yet.
fn room(dir: &Path) -> Option<u64> {
    #[cfg_attr(windows, link(name = "kernel32"))]
    extern "system" { fn GetDiskFreeSpaceExW(dir: *const u16, mine: *mut u64, all: *mut u64, free: *mut u64) -> i32; }
    let there: Vec<u16> = dir.ancestors().find(|d| d.is_dir())?.to_string_lossy().encode_utf16().chain([0]).collect();
    let (mut mine, mut all, mut free) = (0, 0, 0);
    (unsafe { GetDiskFreeSpaceExW(there.as_ptr(), &mut mine, &mut all, &mut free) } != 0).then_some(mine)
}
/// Every mod kept in `dir`: its place, below the folder of its game, and its size. The heaviest first.
fn kept(dir: &Path) -> Vec<(PathBuf, u64)> {
    let inside = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).collect::<Vec<_>>();
    let mut l: Vec<_> = inside(dir).iter().filter(|d| d.is_dir()).flat_map(|d| inside(d)).filter(|p| p.is_file() && wanted(&p.to_string_lossy())).map(|p| { let n = weight(&p); (p, n) }).collect();
    l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    l
}
/// What the mods take, and what can be done about it.
pub fn disk(dir: &Path) -> Page {
    let all = kept(dir);
    let mut list = vec![(say!("DOSSIER: {}", dir.display()), Pick::Folder)];
    let title = say!("{} DE MODS, {} LIBRES", size(all.iter().map(|m| m.1).sum()), room(dir).map_or("?".into(), size));
    list.extend(all.into_iter().map(|(p, n)| (format!("{} ({})", p.file_stem().unwrap_or_default().to_string_lossy(), p.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy()), Pick::Erase(p, n))));
    Page { title, list, card: None }
}
/// Erases a mod, and the folder of its game once empty. Only what `dir` holds: a patch beside a game belongs to the player.
pub fn remove(dir: &Path, mod_: &Path) -> Result<(), String> {
    if !holds(dir, mod_) { return Err(tr("CE MOD N'EST PAS DANS LE DOSSIER DES MODS").into()); }
    fs::remove_file(mod_).map_err(|e| say!("SUPPRESSION IMPOSSIBLE: {}", e))?;
    let _ = fs::remove_file(sheet(mod_)); // most have one, not all
    let _ = fs::remove_dir(mod_.parent().unwrap_or(dir)); // refused by Windows while something is left there
    Ok(())
}
pub fn holds(dir: &Path, mod_: &Path) -> bool { mod_.parent().and_then(Path::parent) == Some(dir) }
/// Takes the mods to another folder, maybe on another disk. Nothing is erased before everything is there.
pub fn relocate(from: &Path, to: &Path) -> Result<(), String> {
    if from == to { return Ok(()); }
    let all = kept(from);
    if room(to).is_some_and(|r| r < all.iter().map(|m| m.1).sum::<u64>() + SPARE) { return Err(tr("PAS ASSEZ DE PLACE SUR CE DISQUE").into()); }
    let bad = |e: std::io::Error| say!("DEPLACEMENT IMPOSSIBLE: {}", e);
    fs::create_dir_all(to).map_err(bad)?;
    for p in all.iter().flat_map(|(p, _)| [p.clone(), sheet(p)]).filter(|p| p.is_file()) {
        let p = &p;
        let (data, there) = (fs::read(p).map_err(bad)?, to.join(p.strip_prefix(from).unwrap_or(p)));
        match fs::read(&there) { Ok(d) if d == data => continue, Ok(_) => return Err(tr("UN AUTRE MOD DU MEME NOM Y EST DEJA").into()), Err(_) => {} }
        crate::win::write_whole(&there, &data).map_err(bad)?;
        if fs::read(&there).map_err(bad)? != data { return Err(tr("DEPLACEMENT IMPOSSIBLE: COPIE DIFFERENTE").into()); }
    }
    for (p, _) in &all { let _ = remove(from, p); }
    Ok(())
}
/// Never fill a disk to the last byte.
const SPARE: u64 = 64 << 20;

/// The text of a page: what a tag or an entity stands for.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(k) = rest.find(['<', '&']) {
        out += &rest[..k];
        let tag = rest[k..].starts_with('<');
        let Some(end) = rest[k..].find(if tag { '>' } else { ';' }).filter(|&e| tag || e < 10) else { out += &rest[k..k + 1]; rest = &rest[k + 1..]; continue };
        let name = rest[k + 1..k + end].to_ascii_lowercase();
        if tag {
            if ["br", "/p", "/li", "/h", "/div", "/ul"].iter().any(|t| name.starts_with(t)) { out.push('\n'); } else if name.starts_with("li") { out += "- "; }
        } else {
            let code = name.strip_prefix('#').and_then(|n| n.strip_prefix('x').map_or(n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32);
            match name.as_str() { "amp" => out.push('&'), "lt" => out.push('<'), "gt" => out.push('>'), "quot" => out.push('"'), "apos" => out.push('\''), _ => out.push(code.unwrap_or(' ')) }
        }
        rest = &rest[k + end + 1..];
    }
    out + rest
}
/// Lines of at most `n` characters, cut between words; never two empty ones in a row.
pub fn wrap(text: &str, n: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.lines() {
        let mut line = String::new();
        for w in l.split_whitespace() {
            for part in w.chars().collect::<Vec<_>>().chunks(n) {
                if !line.is_empty() && line.chars().count() + 1 + part.len() > n { out.push(std::mem::take(&mut line)); }
                if !line.is_empty() { line.push(' '); }
                line.extend(part);
            }
        }
        if !line.is_empty() || out.last().is_some_and(|l| !l.is_empty()) { out.push(line); }
    }
    out
}

/// "Legend of Zelda, The - The Minish Cap (USA)" and "The Legend of Zelda: The Minish Cap" are the same game.
fn words(title: &str) -> Vec<String> {
    // Both cartridges together: "Sonic & Knuckles + Sonic The Hedgehog 3" is the "Sonic 3 & Knuckles" of everyone.
    if let Some(other) = title.strip_prefix("Sonic & Knuckles + ") { let mut w = words(other); w.push("knuckles".into()); return w; }
    let end = title.find(" (").or(title.find(" [")).unwrap_or(title.len());
    title[..end].to_lowercase().replace('é', "e").replace('\'', "").split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "" | "the" | "and" | "version")).map(|w| if w == "six" { "6" } else { w }.to_string()).collect()
}
/// Whether a page of the site is about the game of these words. "Pokemon Red and Blue" stands for two games.
fn about(page: &str, game: &[String]) -> bool {
    // The same title on another machine, or a new game that took it again.
    if let Some((_, more)) = page.split_once('(') { if !["1988", "1989", "199", "genesis", "mega drive", "sega genesis"].iter().any(|y| more.to_lowercase().starts_with(y)) { return false; } }
    if words(page) == game { return true; }
    let Some((a, b)) = page.split_once(" and ").or(page.split_once(" & ")) else { return false };
    let mut a = words(a);
    if a == game { return true; }
    a.pop();
    a.extend(words(b));
    a == game
}
fn wanted(name: &str) -> bool { is_patch(name) || is_game(name) }
/// Names from the site become names of files: nothing that leads elsewhere.
pub fn safe(name: &str, n: usize) -> String { let t: String = name.chars().filter(|c| c.is_alphanumeric() || " -_()".contains(*c)).take(n).collect(); t.trim().into() }
/// By whom, what it says, and the picture as the site keeps it.
fn told(page: &Json, get: &dyn Fn(&str) -> Option<Vec<u8>>) -> (String, String, Option<Vec<u8>>) {
    // The page may do without a picture, and only the server of the site is asked for it.
    let image = page.at("_aPreviewMedia").at("_aImages").list().first().and_then(|i| {
        let name = [i.at("_sFile530").text(), i.at("_sFile").text()].into_iter().find(|n| !n.is_empty())?;
        let path = format!("{}/{name}", i.at("_sBaseUrl").text().strip_prefix("https://images.gamebanana.com")?);
        if !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b)) { return None; }
        get(&path)
    });
    let text = [page.at("_sDescription"), page.at("_sText")].map(|t| plain(t.text())).join("\n\n").replace('\0', "");
    (say!("PAR {}   {} TELECHARGEMENTS   {} J'AIME", page.at("_aSubmitter").at("_sName").text(), page.at("_nDownloadCount").num(), page.at("_nLikeCount").num()), text, image)
}

/// The `tar` of Windows, by its full path: no other program of that name, and no console window.
#[cfg(windows)]
fn tar_of_the_system() -> Option<std::process::Command> {
    let mut c = std::process::Command::new(std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("tar.exe"));
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    Some(c)
}
#[cfg(not(windows))]
fn tar_of_the_system() -> Option<std::process::Command> { Some(crate::linux::tar()) }
/// What an archive holds. Zips are read here; the program `tar` of Windows reads the 7z and rar, one file at a time, into memory.
fn unpacked(data: Vec<u8>, dir: &Path) -> Vec<(String, Vec<u8>)> {
    if data.starts_with(b"PK") { return zip::files(data, wanted).unwrap_or_default(); }
    use std::{io::Read, process::Stdio};
    let file = dir.join(format!("{}.tmp", std::process::id()));
    if crate::win::write_whole(&file, &data).is_err() { return vec![]; }
    let tar = |args: &[&str]| -> Option<Vec<u8>> {
        let mut run = tar_of_the_system()?.arg(args[0]).arg(&file).args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut d = vec![];
        let read = run.stdout.take()?.take(MOST).read_to_end(&mut d);
        let _ = run.kill();
        let _ = run.wait();
        read.ok().map(|_| d)
    };
    let names = tar(&["-tf"]).unwrap_or_default();
    // Names are patterns there: what could mean something else stands for any letter.
    let list = String::from_utf8_lossy(&names).lines().filter(|n| wanted(n)).take(40).filter_map(|n| { let p: String = n.chars().map(|c| if c.is_ascii_alphanumeric() || " /._-()".contains(c) { c } else { '?' }).collect(); Some((n.to_string(), tar(&["-xOf", "--", &p])?)) }).collect();
    let _ = fs::remove_file(&file);
    list
}

/// Runs away from the window: every step may take a while. `get`: a page of GameBanana.
pub fn answer(e: &Entry, dir: &Path, ask: Ask, get: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Page, String> {
    let api = |path: &str| get(&format!("/apiv11/{path}")).and_then(|d| Json::read(&String::from_utf8_lossy(&d))).ok_or(tr("GAMEBANANA NE REPOND PAS").to_string());
    let records = |j: &Json| -> Vec<(String, u32)> { j.at("_aRecords").list().iter().map(|r| (r.at("_sName").text().to_string(), r.at("_idRow").num())).filter(|r| r.1 != 0).collect() };
    match ask {
        Ask::Mods => {
            let name = words(&e.name);
            let query: String = name.join(" ").bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            let games = api(&format!("Util/Search/Results?_sModelName=Game&_sOrder=best_match&_sSearchString={query}&_nPage=1&_nPerpage=50"))?;
            let mut list = vec![];
            for (_, id) in records(&games).iter().filter(|g| about(&g.0, &name)).take(3) {
                // shortcut: the 200 latest mods of a game, ask for more pages if one ever has more.
                for page in 1..=4 {
                    let l = records(&api(&format!("Mod/Index?_nPerpage=50&_nPage={page}&_aFilters%5BGeneric_Game%5D={id}"))?);
                    let last = l.len() < 50;
                    list.extend(l);
                    if last { break; }
                }
            }
            if list.is_empty() { return Err(tr("AUCUN MOD DE CE JEU SUR GAMEBANANA").into()); }
            Ok(Page { title: tr("MODS DE GAMEBANANA").into(), card: None, list: list.into_iter().map(|(n, id)| (n.clone(), Pick::Ask(Ask::Files(id, n)))).collect() })
        }
        Ask::Files(which, title) => {
            let page = api(&format!("Mod/{which}/ProfilePage"))?;
            // Only what the antivirus of the site found clean and that holds a patch or a game: the contents are known before any download.
            let list: Vec<_> = page.at("_aFiles").list().iter().filter(|f| f.at("_sAvResult").text() == "clean").filter_map(|f| {
                let (name, id) = (f.at("_sFile").text(), f.at("_idRow").num());
                let useful = wanted(name) || [".zip", ".7z", ".rar"].iter().any(|k| name.to_ascii_lowercase().ends_with(k)) && get(&format!("/apiv11/File/{id}/RawFileList")).is_some_and(|l| String::from_utf8_lossy(&l).lines().any(wanted));
                useful.then(|| (say!("{} KO {}", f.at("_nFilesize").num().div_ceil(1024), name), Pick::Ask(Ask::Install(id, which, title.clone(), name.into()))))
            }).collect();
            let (by, text, image) = told(&page, get);
            let image = image.and_then(|d| crate::net::picture(&d));
            Ok(Page { title, list, card: Some(Card { by, text, image }) })
        }
        Ask::Install(id, which, title, name) => {
            let data = get(&format!("/dl/{id}")).ok_or(tr("GAMEBANANA NE REPOND PAS"))?;
            let files = if wanted(&name) { vec![(name, data)] } else { unpacked(data, dir) };
            let to = dir.join(e.id());
            if room(dir).is_some_and(|r| r < files.iter().map(|f| f.1.len() as u64).sum::<u64>() + SPARE) { return Err(tr("PAS ASSEZ DE PLACE SUR LE DISQUE DES MODS").into()); }
            // Without its sheet a mod plays all the same.
            let about = api(&format!("Mod/{which}/ProfilePage")).map(|p| { let (by, text, image) = told(&p, get); [by.replace('\n', " ").as_bytes(), b"\n", text.as_bytes(), &[0], &image.unwrap_or_default()].concat() });
            let mut n = 0;
            for (name, d) in files {
                let name = name.rsplit(['/', '\\']).next().unwrap_or("");
                let Some((stem, kind)) = name.trim_end().rsplit_once('.') else { continue };
                // Not a mod after all: a page of the site, for instance.
                if !known(&d) { continue; }
                let path = to.join(format!("{} - {}.{}", safe(&title, 40), safe(stem, 90), kind.to_ascii_lowercase()));
                crate::win::write_whole(&path, &d).map_err(|e| say!("ECRITURE IMPOSSIBLE: {}", e))?;
                if let Ok(a) = &about { let _ = crate::win::write_whole(&sheet(&path), a); }
                n += 1;
            }
            if n == 0 { return Err(tr("PAS DE MOD MEGA DRIVE DANS CE TELECHARGEMENT").into()); }
            Ok(local(e, dir))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::Place;
    fn sealed(mut p: Vec<u8>, rom: &[u8], out: &[u8]) -> Vec<u8> { p.extend(crc(rom).to_le_bytes()); p.extend(crc(out).to_le_bytes()); p.extend(crc(&p).to_le_bytes()); p }

    #[test]
    fn patches() {
        assert_eq!(crc(b"123456789"), 0xCBF4_3926);
        // Two bytes, a repetition past the end, then a cut.
        let p = b"PATCH\0\0\x01\0\x02XY\0\0\x05\0\0\0\x04ZEOF";
        assert_eq!(apply(b"abcdef", p).as_deref(), Ok(&b"aXYdeZZZZ"[..]));
        assert_eq!(apply(b"abcdef", &[&p[..], b"\0\0\x03"].concat()).as_deref(), Ok(&b"aXY"[..]));
        assert!(apply(b"abcdef", &p[..p.len() - 1]).is_err() && apply(b"abcdef", b"<html>").is_err() && apply(b"", b"BPS1").is_err());
        // From the game "ab", new "X", from the game at 4 "ef", then "ef" again and again.
        let out = b"abXefefef";
        let p = sealed([b"BPS1", &[0x86, 0x89, 0x80, 0x84, 0x81, b'X', 0x86, 0x88, 0x8F, 0x86][..]].concat(), b"abcdef", out);
        assert_eq!(apply(b"abcdef", &p).as_deref(), Ok(&out[..]));
        assert_eq!(apply(b"abcdeg", &p), Err("CE PATCH EST POUR UNE AUTRE VERSION DU JEU".into()));
        for k in 0..p.len() { let mut bad = p.clone(); bad[k] ^= 1; assert!(apply(b"abcdef", &bad).is_err()); assert!(apply(b"abcdef", &p[..k]).is_err()); }
        // Odd contents under a right sum: refused, without a crash.
        for a in 0..=255 { for b in 0..=255 { let _ = apply(b"abcdef", &sealed(vec![b'B', b'P', b'S', b'1', 0x86, 0x89, 0x80, a, b, 0xFF], b"abcdef", out)); let _ = apply(b"abcdef", &sealed(vec![b'U', b'P', b'S', b'1', 0x86, 0x88, a, b, 0], b"abcdef", out)); } }
        let p = sealed([b"UPS1", &[0x86, 0x88, 0x81, b'b' ^ b'B', 0, 0x83, b'!', 0][..]].concat(), b"abcdef", b"aBcdef!\0");
        assert_eq!(apply(b"abcdef", &p).as_deref(), Ok(&b"aBcdef!\0"[..]));
        assert_eq!(number(&mut &[0x00, 0x80][..]), Some(128));
    }

    #[cfg(windows)]
    #[test]
    fn archives_of_windows() {
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe");
        let dir = std::env::temp_dir().join(format!("mk-1601native-7z-{}", std::process::id()));
        fs::create_dir_all(dir.join("sous dossier")).unwrap();
        fs::write(dir.join("sous dossier").join("Bleu [v1].ips"), b"PATCHEOF").unwrap();
        fs::write(dir.join("lis.txt"), b"bonjour").unwrap();
        let made = std::process::Command::new(tar).current_dir(&dir).args(["-a", "-cf", "a.7z", "sous dossier", "lis.txt"]).status();
        // Older versions of Windows, and Wine, do without this program.
        let out = made.is_ok_and(|s| s.success()).then(|| unpacked(fs::read(dir.join("a.7z")).unwrap(), &dir));
        fs::remove_dir_all(&dir).unwrap();
        println!("archive 7z lue : {}", out.is_some());
        assert!(out.is_none_or(|o| o.len() == 1 && o[0].0.ends_with("Bleu [v1].ips") && o[0].1 == b"PATCHEOF"));
    }

    #[test]
    fn texts_and_sizes() {
        assert_eq!(plain("<ul><li>a&#39;b</li></ul>c &lt; d&nbsp;& e<"), "- a'b\n\nc < d & e<");
        assert_eq!(wrap("un deux\n\n\ntroisquatre", 7), ["un deux", "", "troisqu", "atre"]);
        assert_eq!([0, 1, 1 << 20, 15 << 20, 5 << 28].map(size), ["0 KO", "1 KO", "1,0 MO", "15 MO", "1,2 GO"]);
    }

    #[test]
    fn a_whole_game_or_a_patch() {
        let game = crate::console::counts(b"GM 00000001-00");
        let new = crate::console::counts(b"GM 00000002-00");
        assert_eq!(play(&game, new.clone()), Ok(new));
        assert!(play(&game, b"<html>".repeat(99)).is_err() && !known(&[b"SEGADISCSYSTEM  ", &game[16..]].concat()));
        // The sum of the header follows the patch.
        let mut game = game;
        game[0x1A4..0x1A8].copy_from_slice(&0x3FFu32.to_be_bytes());
        let out = play(&game, b"PATCH\0\x03\0\0\x02\x12\x34EOF".to_vec()).unwrap();
        let sum = out[0x200..].chunks(2).fold(0u16, |s, w| s.wrapping_add(u16::from_be_bytes([w[0], w[1]])));
        assert!(out[0x18E..0x190] == sum.to_be_bytes() && out[0x300] == 0x12);
    }

    #[test]
    fn answers_of_the_site() {
        let e = Entry { name: "Pokemon - Emerald Version (USA, Europe)".into(), kind: 0, place: Place::File("x.md".into()), patch: None };
        let get = |p: &str| Some(match p {
            p if p.contains("Search") => { assert!(p.contains("=pokemon%20emerald&")); r#"{"_aRecords":[{"_idRow":1,"_sName":"Pokémon Emerald"},{"_idRow":2,"_sName":"Pokemon Emerald 2"}]}"# }
            p if p.contains("Mod/Index") => { assert!(p.ends_with("=1")); r#"{"_aRecords":[{"_idRow":7,"_sName":"Mon mod"}]}"# }
            "/apiv11/Mod/7/ProfilePage" => r#"{"_sDescription":"Un &amp; deux","_sText":"<b>Trois</b><br>quatre","_aSubmitter":{"_sName":"Moi"},"_nDownloadCount":5,"_nLikeCount":2,"_aPreviewMedia":{"_aImages":[{"_sBaseUrl":"https://ailleurs.example/img","_sFile":"a.jpg"}]},"_aFiles":[{"_idRow":8,"_sFile":"a.zip","_nFilesize":2000,"_sAvResult":"clean"},{"_idRow":9,"_sFile":"b.zip","_nFilesize":1,"_sAvResult":"clean"},{"_idRow":10,"_sFile":"c.ips","_nFilesize":1,"_sAvResult":"infected"},{"_idRow":11,"_sFile":"d.zip","_nFilesize":1024,"_sAvResult":"clean"}]}"#,
            "/apiv11/File/11/RawFileList" => "dossier/sonic.bin",
            "/apiv11/File/8/RawFileList" => "lis.txt\ndossier/a.BPS\n",
            "/apiv11/File/9/RawFileList" => "musique.wav",
            _ => return None,
        }.as_bytes().to_vec());
        let dir = Path::new("absent");
        let p = answer(&e, dir, Ask::Mods, &get).unwrap();
        assert_eq!(p.list, [("Mon mod".to_string(), Pick::Ask(Ask::Files(7, "Mon mod".into())))]);
        let p = answer(&e, dir, Ask::Files(7, "Mon mod".into()), &get).unwrap();
        assert_eq!(p.list, [("2 KO a.zip".to_string(), Pick::Ask(Ask::Install(8, 7, "Mon mod".into(), "a.zip".into()))), ("1 KO d.zip".to_string(), Pick::Ask(Ask::Install(11, 7, "Mon mod".into(), "d.zip".into())))]);
        assert_eq!(p.card, Some(Card { by: "PAR Moi   5 TELECHARGEMENTS   2 J'AIME".into(), text: "Un & deux\n\nTrois\nquatre".into(), image: None }));
        assert!(answer(&e, dir, Ask::Install(8, 7, "Mon mod".into(), "a.zip".into()), &get).is_err());
        assert!(answer(&e, dir, Ask::Install(8, 7, "m".into(), "a.ips".into()), &|_| Some(b"<html>".to_vec())).is_err());
        // Installed, listed, and played in place of the game.
        let dir = std::env::temp_dir().join(format!("mk-1601native-mods-{}", std::process::id()));
        let new = crate::console::counts(b"GM 00000002-00");
        let p = answer(&e, &dir, Ask::Install(12, 7, "Bleu: ../1".into(), "x/sonic bleu.BIN".into()), &|p| if p == "/dl/12" { Some(new.clone()) } else { get(p) });
        let again = local(&e, &dir);
        let Some(Pick::Play(path, weight)) = again.list.first().map(|l| l.1.clone()) else { panic!() };
        let read = Entry { patch: Some(path), place: Place::File(dir.join("jeu")), ..e.clone() };
        fs::write(dir.join("jeu"), crate::console::counts(b"GM 00000001-00")).unwrap();
        let (id, rom) = (read.id(), read.read());
        assert_eq!((p.as_ref(), again.list.len(), again.list[0].0.as_str(), weight > new.len() as u64), (Ok(&again), 3, "Bleu 1 - sonic bleu", true));
        // To another disk, then erased; what is not in the folder of the mods is left alone.
        let other = dir.join("ailleurs");
        relocate(&dir, &other).unwrap();
        assert!(kept(&dir).is_empty() && !dir.join(e.id()).exists());
        let all = kept(&other);
        assert!(all.len() == 1 && disk(&other).title.contains(" KO DE MODS, ") && !disk(&other).title.contains('?'));
        assert!(remove(&other, &dir.join("jeu")).is_err() && dir.join("jeu").exists());
        assert_eq!(card(&all[0].0).unwrap().text, "Un & deux\n\nTrois\nquatre");
        remove(&other, &all[0].0).unwrap();
        assert!(kept(&other).is_empty() && other.read_dir().unwrap().next().is_none());
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!((id, rom), (format!("{} + Bleu 1 - sonic bleu", e.name), Ok(new)));
        assert_eq!(words("Legend of Zelda, The - The Minish Cap (USA)"), words("The Legend of Zelda: The Minish Cap"));
        for (page, game, yes) in [("Pokemon Red and Blue", "Pokemon - Red Version (USA)", true), ("Pokemon Red and Blue", "Pokemon - Blue Version (USA)", true), ("Pokemon FireRed and LeafGreen", "Pokemon - Red Version", false),
            ("Pokemon Omega Ruby and Alpha Sapphire", "Pokemon - Ruby Version (USA)", false), ("Super Mario Land 2: Six Golden Coins", "Super Mario Land 2 - 6 Golden Coins (USA, Europe)", true), ("Super Mario Land", "Super Mario Land 2 (USA)", false)] { assert_eq!(about(page, &words(game)), yes, "{page} / {game}"); }
        for (page, game, yes) in [("Sonic The Hedgehog (1991)", "Sonic The Hedgehog (USA, Europe)", true), ("Sonic the Hedgehog (2006)", "Sonic The Hedgehog (USA, Europe)", false), ("Sonic the Hedgehog 2 (Master System)", "Sonic The Hedgehog 2 (World)", false),
            ("Sonic the Hedgehog 3 & Knuckles", "Sonic & Knuckles + Sonic The Hedgehog 3 (USA) (Lock-on Combination)", true), ("Sonic the Hedgehog 3 & Knuckles", "Sonic The Hedgehog 3 (USA)", true)] { assert_eq!(about(page, &words(game)), yes, "{page} / {game}"); }
        assert_eq!(safe("../..\\C:\\Windows?*", 40), "CWindows");
    }
}
