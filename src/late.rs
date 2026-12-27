//! The buttons are read as late as they can be. A picture made as soon as the screen took the last one would wait for its turn, already old:
//! the program waits first, then reads the buttons, and makes the picture just before the screen wants it.
use std::time::{Duration, Instant};

/// Seconds kept free at the end, for the graphics card and the surprises of Windows; and what each picture that came too late adds.
const SPARE: f64 = 0.004; const MORE: f64 = 0.002;
/// Pictures: one that comes late alone in as many is a hiccup of Windows, that reading earlier would not avoid.
const ALONE: u32 = 600;

pub struct Late {
    /// Seconds that a picture takes, near the worst of the last ones; those kept free.
    work: f64, spare: f64,
    /// Pictures on time in a row, and how many it takes before a little less is kept free again.
    calm: u32, trust: u32,
    /// Pictures since the last late one.
    since: u32,
    /// The last picture took very long.
    long: bool,
    /// When the buttons of the picture being made were read; those of the last one; and whether they had waited.
    from: Option<Instant>, read: Option<Instant>, held: bool,
    /// To measure: seconds from the buttons to the screen, in all, and how many pictures.
    pub sum: (f64, u32), pub missed: u32,
    /// To compare: the buttons are read at once, as they used to be.
    pub off: bool,
    /// To compare: late pictures do not change the time kept free.
    pub still: bool,
}
impl std::fmt::Display for Late {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let ms = 1000.0;
        // Only known when the screen keeps the time.
        match self.sum { (_, 0) => write!(f, "touches_ecran=inconnu")?, (sum, n) => write!(f, "touches_ecran={:.1}", sum * ms / n as f64)? }
        write!(f, " travail={:.1} marge={:.1} manquees={}", self.work * ms, self.spare * ms, self.missed)
    }
}
impl Late {
    pub fn new() -> Late { Late { work: 0.004, spare: SPARE, calm: 0, trust: 1800, since: ALONE, long: false, from: None, read: None, held: false, sum: (0.0, 0), missed: 0, off: false, still: false } }
    /// How long to wait, once the screen took a picture that it shows for `period` seconds.
    pub fn rest(&self, period: f64) -> Duration { if self.off { Duration::ZERO } else { Duration::from_secs_f64((period - self.work - self.spare).max(0.0)) } }
    /// The buttons are read now, `held`: after that wait.
    pub fn reads(&mut self, held: bool) { (self.from, self.held) = (Some(Instant::now()), held); }
    /// The picture was ready for the screen `at` that moment.
    pub fn made(&mut self, at: Instant) {
        let Some(from) = self.from.take() else { return };
        self.read = Some(from);
        self.took(at.saturating_duration_since(from).as_secs_f64());
    }
    fn took(&mut self, t: f64) {
        // Longer, once: the program was stopped or was starting, and the next pictures will not take as much. Twice in a row, the PC is that slow.
        if !std::mem::replace(&mut self.long, t > 0.050) && t > 0.050 { return; }
        let t = t.min(0.020);
        self.work = t.max(self.work + (t - self.work) / 128.0);
    }
    /// The screen took it, `periods` after the one before; it shows each one `every` times.
    pub fn came(&mut self, periods: f64, every: u32) {
        let Some(read) = self.read.take() else { return };
        if self.sum.1 < u32::MAX { self.sum = (self.sum.0 + read.elapsed().as_secs_f64(), self.sum.1 + 1); }
        if std::mem::take(&mut self.held) { self.judge(periods, every); }
    }
    fn judge(&mut self, periods: f64, every: u32) {
        // Late by one refresh at least. Longer still, the program was stopped: that says nothing.
        if (1.0 + 0.5 / every.max(1) as f64..4.0).contains(&periods) {
            self.missed += 1;
            if std::mem::take(&mut self.since) < ALONE && !self.still { (self.spare, self.calm, self.trust) = ((self.spare + MORE).min(0.030), 0, (self.trust * 2).min(7200)); }
            return;
        }
        self.since = self.since.saturating_add(1);
        self.calm += 1;
        if self.calm >= self.trust { (self.spare, self.calm) = ((self.spare - MORE / 2.0).max(SPARE), 0); }
    }
}

#[test]
fn buttons_wait_no_longer_than_they_can() {
    let (mut l, period) = (Late::new(), 1.0 / 60.0);
    let rest = |l: &Late| l.rest(period).as_secs_f64();
    for _ in 0..2000 { l.took(0.001); l.judge(1.0, 1); }
    assert!((0.0115..0.0118).contains(&rest(&l)), "{}", rest(&l));
    // One slow picture is remembered for a while, and a very slow PC does not wait at all.
    l.took(0.006);
    for _ in 0..30 { l.took(0.001); }
    assert!(rest(&l) < 0.008);
    let was = rest(&l);
    l.took(0.300);
    assert_eq!(rest(&l), was);
    l.took(0.300);
    assert_eq!(rest(&l), 0.0);
    l.took(0.020);
    assert_eq!(rest(&l), 0.0);
    assert!(l.to_string().starts_with("touches_ecran=inconnu "));
    // Pictures too late: less and less wait, then more again, but slower each time.
    let mut l = Late::new();
    for _ in 0..4 { l.judge(2.0, 1); }
    let few = rest(&l);
    for _ in 0..5000 { l.judge(1.0, 1); }
    assert_eq!(rest(&l), few);
    for _ in 0..200_000 { l.judge(1.0, 1); }
    assert!(rest(&l) > few + 0.005);
    // A screen of 120 pictures: late by one of them.
    let was = rest(&l);
    l.judge(1.5, 2);
    assert_eq!(rest(&l), was);
    // Alone, it changed nothing.
    l.judge(1.5, 2);
    assert!(rest(&l) < was);
    // A pause says nothing.
    let was = rest(&l);
    l.judge(100.0, 1);
    assert_eq!(rest(&l), was);
}
