//! Covers of the games, those of the libretro project: fetched away from the window, and kept small on the disk.
use crate::{net::{ask, code, picture}, ra::Json, ui::Pictures};
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::{mpsc::{channel, Receiver}, Arc, Condvar, Mutex}, time::Duration};

const SHELF: &str = "Sega_-_Mega_Drive_-_Genesis";
/// Dots of the longest side.
const MOST: usize = 224;

/// "Sonic Spinball (USA) (Rev 1)": what games are compared by, then what is between brackets.
fn title(name: &str) -> String { name[..name.find(" (").or(name.find(" [")).unwrap_or(name.len())].chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
fn tags(name: &str) -> HashSet<&str> { name.split_once('(').map_or(Default::default(), |t| t.1.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect()) }
/// The cover of a game, or of the same one sold elsewhere.
fn best<'a>(shelf: &'a HashMap<String, Vec<String>>, game: &str) -> Option<&'a str> {
    let mine = tags(game);
    shelf.get(&title(game))?.iter().max_by_key(|n| { let t = tags(n); (n.as_str() == game, t.intersection(&mine).count(), usize::MAX - t.len()) }).map(String::as_str)
}
/// A name as the project writes it: what a file cannot hold becomes a line.
fn filed(name: &str) -> String { name.replace(['&', '*', '/', ':', '`', '<', '>', '?', '\\', '|', '"'], "_") }
/// Each dot is the mean of those it stands for.
fn shrink((w, d): (usize, Vec<u32>), most: usize) -> (usize, Vec<u32>) {
    let h = d.len() / w;
    let long = w.max(h);
    if long <= most { return (w, d); }
    let (nw, nh) = ((w * most / long).max(1), (h * most / long).max(1));
    let mut out = Vec::with_capacity(nw * nh);
    for y in 0..nh { for x in 0..nw {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for row in d.chunks_exact(w).take((y + 1) * h / nh).skip(y * h / nh) { for c in &row[x * w / nw..(x + 1) * w / nw] { for k in 0..3 { sum[k] += c >> (k * 8) & 255; } n += 1; } }
        out.push((0..3).fold(0, |v, k| v | sum[k] / n << (k * 8)));
    } }
    (nw, out)
}
/// Two bytes for the width, then three for each dot.
fn packed((w, d): &(usize, Vec<u32>)) -> Vec<u8> { (*w as u16).to_le_bytes().into_iter().chain(d.iter().flat_map(|c| { let b = c.to_le_bytes(); [b[0], b[1], b[2]] })).collect() }
fn unpacked(d: &[u8]) -> Option<(usize, Vec<u32>)> {
    let (w, d) = d.split_first_chunk()?;
    let w = u16::from_le_bytes(*w) as usize;
    (w > 0 && !d.is_empty() && d.len() % (w * 3) == 0).then(|| (w, d.chunks_exact(3).map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0])).collect()))
}

type Shelf = Mutex<Option<HashMap<String, Vec<String>>>>;
/// Names of all the covers: asked once a month.
fn shelf(dir: &Path) -> HashMap<String, Vec<String>> {
    let kept = dir.join("liste.txt");
    let old = fs::metadata(&kept).and_then(|m| m.modified()).map_or(true, |t| t.elapsed().is_ok_and(|e| e > Duration::from_secs(30 * 86400)));
    let fresh = || {
        let j = Json::read(&String::from_utf8_lossy(&ask("api.github.com", &format!("/repos/libretro-thumbnails/{SHELF}/git/trees/master:Named_Boxarts"), None)?))?;
        let l: Vec<&str> = j.at("tree").list().iter().filter_map(|f| f.at("path").text().strip_suffix(".png")).collect();
        (!l.is_empty()).then(|| l.join("\n"))
    };
    let new = if old { fresh() } else { None };
    if let Some(t) = &new { let _ = crate::win::write_whole(&kept, t.as_bytes()); }
    let mut all: HashMap<String, Vec<String>> = HashMap::new();
    for n in new.or_else(|| fs::read_to_string(&kept).ok()).unwrap_or_default().lines() { all.entry(title(n)).or_default().push(n.into()); }
    all
}
fn fetch(dir: &Path, names: &Shelf, game: &str) -> Option<(usize, Vec<u32>)> {
    let kept = dir.join(format!("{game}.img"));
    if let Some(p) = fs::read(&kept).ok().and_then(|d| unpacked(&d)) { return Some(p); }
    let get = |n: &str| ask("raw.githubusercontent.com", &format!("/libretro-thumbnails/{SHELF}/master/Named_Boxarts/{}", code(n)), None);
    let own = filed(game);
    // Without the list, a game may still have the very name of its cover.
    let name = { let mut s = names.lock().ok()?; let s = s.get_or_insert_with(|| shelf(dir)); if s.is_empty() { own } else { best(s, &own)?.to_string() } };
    let mut d = get(&format!("{name}.png"))?;
    // Some only hold the name of another one.
    if d.len() < 300 { if let Some(n) = std::str::from_utf8(&d).ok().filter(|n| n.ends_with(".png")) { d = get(n)?; } }
    let p = shrink(picture(&d)?, MOST);
    let _ = crate::win::write_whole(&kept, &packed(&p));
    Some(p)
}

pub struct Art { jobs: Arc<(Mutex<Vec<String>>, Condvar)>, from: Receiver<(String, Option<(usize, Vec<u32>)>)>, pub map: Pictures }
impl Art {
    /// `dir`: where they are kept.
    pub fn start(dir: PathBuf) -> Art {
        let ((to, from), jobs) = (channel(), Arc::new((Mutex::new(Vec::<String>::new()), Condvar::new())));
        let names: Arc<Shelf> = Default::default();
        for _ in 0..3 {
            let (to, jobs, names, dir) = (to.clone(), jobs.clone(), names.clone(), dir.clone());
            std::thread::spawn(move || loop {
                // The last one asked is the one being looked at.
                let game = { let Ok(mut l) = jobs.1.wait_while(jobs.0.lock().unwrap(), |l| l.is_empty()) else { return }; l.pop().unwrap() };
                let p = fetch(&dir, &names, &game);
                if to.send((game, p)).is_err() { return; }
            });
        }
        Art { jobs, from, map: Pictures::new() }
    }
    /// Once for each picture shown: takes what came, asks what is missing.
    pub fn poll(&mut self, wanted: Vec<String>) {
        self.map.extend(self.from.try_iter());
        // shortcut: everything goes at once when there is too much, to be sorted by age if it is ever seen.
        if self.map.len() > 400 { self.map.clear(); }
        for game in wanted.into_iter().rev() {
            if self.map.contains_key(&game) { continue; }
            self.map.insert(game.clone(), None);
            if let Ok(mut l) = self.jobs.0.lock() { l.push(game); self.jobs.1.notify_one(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn covers_are_found() {
        let mut s: HashMap<String, Vec<String>> = HashMap::new();
        for n in ["Ristar (USA, Europe)", "Ristar (Japan, Korea)", "Sonic _ Knuckles (World)"] { s.entry(title(n)).or_default().push(n.into()); }
        assert_eq!(best(&s, "Ristar (Japan) (Rev 1)"), Some("Ristar (Japan, Korea)"));
        assert_eq!(best(&s, "Ristar (Europe) (Virtual Console)"), Some("Ristar (USA, Europe)"));
        assert_eq!(best(&s, &filed("Sonic & Knuckles (USA)")), Some("Sonic _ Knuckles (World)"));
        assert_eq!(best(&s, "Sonic (USA)"), None);
    }
    #[test]
    fn small_pictures() {
        assert_eq!(shrink((4, vec![0x100000, 0x300000, 2, 4, 0x100000, 0x300000, 2, 4]), 2), (2, vec![0x200000, 3]));
        let p = shrink((500, vec![0x123456; 500 * 300]), 100);
        assert!(p.0 == 100 && p.1 == vec![0x123456; 100 * 60]);
        assert_eq!(unpacked(&packed(&p)), Some(p));
        assert!(unpacked(&[]).is_none() && unpacked(&[0, 0, 1]).is_none() && unpacked(&[2, 0, 1, 2, 3]).is_none());
    }
}
