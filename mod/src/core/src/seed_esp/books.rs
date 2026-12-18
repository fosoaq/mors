//! Enchanted books prediction: global librarian sequence streams, villager offer tracking, and
//! step-by-step reroll guide.

use std::collections::BTreeMap;

pub const BOOK_PREFIX: &str = "book:";
pub const BOOK_LEVELS: usize = 4;
pub const ROLLS_MAX: usize = 200_000;
pub const SKIP_MAX: usize = 64;
pub const PLACES_MAX: usize = 4096;
pub const ROLL_SIZE: usize = 2;
pub const BOOK_CHANCE: [f64; BOOK_LEVELS] = [2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.5];
pub const LIBRARIAN: &str = "librarian";
pub const TRADES_HEADER: &str = "# mors-trades 1";

pub fn offer_line(result: &str, enchantments: &[(&str, u32)], a: (&str, u32), b: Option<(&str, u32)>) -> String {
    let mut e: Vec<String> = enchantments.iter().map(|(id, l)| format!("{id}={l}")).collect();
    e.sort();
    let b = b.map_or(String::new(), |(id, n)| format!("{id}*{n}"));
    format!("{result}|{}|{}*{}|{b}", e.join("+"), a.0, a.1)
}

pub fn roll_hash(offers: &[String]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (i, o) in offers.iter().enumerate() {
        if i > 0 {
            h = (h ^ u64::from(b'\n')).wrapping_mul(0x0100_0000_01b3);
        }
        for b in o.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub enchantment: String,
    pub level: u32,
    pub price: u32,
}

pub fn book_of(line: &str) -> Option<Book> {
    let mut f = line.split('|');
    if f.next()? != "minecraft:enchanted_book" {
        return None;
    }
    let (enchantment, level) = f.next()?.split_once('=')?;
    let (item, price) = f.next()?.split_once('*')?;
    (item == "minecraft:emerald" && !level.contains('+')).then_some(())?;
    Some(Book { enchantment: enchantment.to_owned(), level: level.parse().ok()?, price: price.parse().ok()? })
}

pub fn roll_book(offers: &[String]) -> Option<Book> {
    offers.iter().find_map(|o| book_of(o))
}

#[derive(Clone, Debug, Default)]
pub struct Stream {
    pub hashes: Vec<u64>,
    books: Vec<u32>,
    names: Vec<String>,
    pub done: bool,
    pub next: BTreeMap<usize, u32>,
    pub moved_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Synced {
    Wait,
    NoMatch,
    Old,
    Exact { at: usize, skipped: Option<u32> },
    Narrowed(usize),
    Restarted(usize),
}

impl Stream {
    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    pub fn push(&mut self, hash: u64, book: Option<&Book>) {
        let packed = book.map_or(0, |b| {
            let i = self.names.iter().position(|n| *n == b.enchantment).unwrap_or_else(|| {
                self.names.push(b.enchantment.clone());
                self.names.len() - 1
            });
            ((i as u32 + 1) << 16) | (b.level.min(255) << 8) | b.price.min(255)
        });
        self.hashes.push(hash);
        self.books.push(packed);
    }

    pub fn book(&self, i: usize) -> Option<Book> {
        let p = *self.books.get(i)?;
        let name = self.names.get(((p >> 16) as usize).checked_sub(1)?)?;
        Some(Book { enchantment: name.clone(), level: (p >> 8) & 0xFF, price: p & 0xFF })
    }

    pub fn best(&self) -> Option<usize> {
        self.next.iter().min_by_key(|(i, c)| (**c, **i)).map(|(i, _)| *i)
    }

    pub fn find(&self, from: usize, limit: usize, wanted: impl Fn(&Book) -> bool) -> Option<(usize, Book)> {
        (from..self.len().min(from.saturating_add(limit)))
            .find_map(|i| self.book(i).filter(|b| wanted(b)).map(|b| (i, b)))
    }

    pub fn forget(&mut self) {
        self.next.clear();
        self.moved_at = 0;
    }

    pub fn observe(&mut self, hash: u64, fresh: bool, now: u64) -> Synced {
        let found: Vec<usize> = self.hashes.iter().enumerate().filter(|(_, h)| **h == hash).map(|(i, _)| i).collect();
        if found.is_empty() {
            return if self.done { Synced::NoMatch } else { Synced::Wait };
        }
        if !fresh {
            return Synced::Old;
        }
        if self.next.is_empty() {
            if !self.done {
                return Synced::Wait;
            }
            self.place_anew(&found, now);
            return match found.as_slice() {
                [at] => Synced::Exact { at: *at, skipped: None },
                _ => Synced::Restarted(found.len()),
            };
        }
        let mut next: BTreeMap<usize, u32> = BTreeMap::new();
        for &j in &found {
            for (&p, &cost) in self.next.range(j.saturating_sub(SKIP_MAX)..=j) {
                let c = cost + (j - p) as u32;
                let e = next.entry(j + 1).or_insert(c);
                *e = (*e).min(c);
            }
        }
        if next.is_empty() {
            self.place_anew(&found, now);
            return Synced::Restarted(found.len());
        }
        let best = next.values().copied().min().unwrap_or(0);
        let before = self.next.values().copied().min().unwrap_or(0);
        next.retain(|_, c| *c <= best + SKIP_MAX as u32);
        self.next = Self::trimmed(next);
        self.moved_at = now;
        match self.next.len() {
            1 => {
                let at = *self.next.keys().next().expect("one") - 1;
                Synced::Exact { at, skipped: Some(best.saturating_sub(before)) }
            }
            n => Synced::Narrowed(n),
        }
    }

    fn place_anew(&mut self, found: &[usize], now: u64) {
        self.next = Self::trimmed(found.iter().map(|j| (j + 1, 0)).collect());
        self.moved_at = now;
    }

    fn trimmed(next: BTreeMap<usize, u32>) -> BTreeMap<usize, u32> {
        if next.len() <= PLACES_MAX {
            return next;
        }
        let mut v: Vec<(usize, u32)> = next.into_iter().collect();
        v.sort_by_key(|(i, c)| (*c, *i));
        v.truncate(PLACES_MAX);
        v.into_iter().collect()
    }

    pub fn places_line(&self) -> String {
        let mut v: Vec<(&usize, &u32)> = self.next.iter().collect();
        v.sort_by_key(|(i, c)| (**c, **i));
        v.truncate(64);
        v.sort();
        v.iter().map(|(i, c)| format!("{i}:{c}")).collect::<Vec<_>>().join(",")
    }

    pub fn read_places(&mut self, line: &str, moved_at: u64) {
        self.next = line
            .split(',')
            .filter_map(|p| {
                let (i, c) = p.split_once(':')?;
                Some((i.trim().parse().ok()?, c.trim().parse().ok()?))
            })
            .collect();
        self.moved_at = if self.next.is_empty() { 0 } else { moved_at };
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Villager {
    pub uuid: String,
    pub dimension: String,
    pub at: [i32; 3],
    pub profession: String,
    pub level: u32,
    pub seen: u64,
    pub without: [u64; 5],
    pub rolls: Vec<Vec<String>>,
    pub traded: bool,
}

pub fn profession_name(id: &str) -> String {
    let id = id.trim();
    let bare = id.strip_prefix("minecraft:").unwrap_or(id);
    if bare.is_empty() { "none".to_owned() } else { bare.to_owned() }
}

impl Villager {
    pub fn seen_as(&mut self, profession: &str, level: u32, now: u64) {
        if profession != self.profession {
            self.rolls.clear();
            self.traded = false;
        }
        if profession == LIBRARIAN && level > 1 {
            self.traded = true;
        }
        if profession != LIBRARIAN {
            self.without = [now; 5];
        } else {
            for k in (level as usize + 1)..=5 {
                self.without[k - 1] = now;
            }
            self.rolls.truncate(level as usize);
        }
        self.profession = profession.to_owned();
        self.level = level;
        self.seen = now;
    }

    pub fn books(&self) -> Vec<(u32, Book)> {
        self.rolls.iter().enumerate().filter_map(|(i, r)| roll_book(r).map(|b| (i as u32 + 1, b))).collect()
    }

    pub fn line(&self) -> String {
        let without: Vec<String> = self.without.iter().map(u64::to_string).collect();
        let mut f = vec![
            "villager".to_owned(),
            self.uuid.clone(),
            self.dimension.clone(),
            self.at.map(|v| v.to_string()).join(" "),
            self.profession.clone(),
            self.level.to_string(),
            self.seen.to_string(),
            without.join(","),
            u8::from(self.traded).to_string(),
        ];
        f.extend(self.rolls.iter().map(|r| r.join(";")));
        f.join("\t")
    }

    pub fn read(line: &str) -> Option<Self> {
        let mut f = line.split('\t');
        (f.next()? == "villager").then_some(())?;
        let uuid = f.next()?.to_owned();
        let dimension = f.next()?.to_owned();
        let mut at = f.next()?.split(' ').map(|v| v.parse::<i32>());
        let at = [at.next()?.ok()?, at.next()?.ok()?, at.next()?.ok()?];
        let profession = f.next()?.to_owned();
        let level = f.next()?.parse().ok()?;
        let seen = f.next()?.parse().ok()?;
        let mut w = f.next()?.split(',').map(|v| v.parse::<u64>().unwrap_or(0));
        let without = std::array::from_fn(|_| w.next().unwrap_or(0));
        let mut f = f.peekable();
        let traded = match f.peek() {
            Some(&"0") | Some(&"1") => f.next() == Some("1"),
            _ => false,
        };
        let rolls = f.map(|r| r.split(';').filter(|o| !o.is_empty()).map(str::to_owned).collect()).collect();
        Some(Self { uuid, dimension, at, profession, level, seen, without, rolls, traded })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub villagers: BTreeMap<String, Villager>,
    pub places: [(String, u64); BOOK_LEVELS],
}

impl Library {
    pub fn read(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            if let Some(v) = Villager::read(line) {
                out.villagers.insert(v.uuid.clone(), v);
            } else if let Some(rest) = line.strip_prefix("stream\t") {
                let mut f = rest.split('\t');
                let level: usize = f.next().and_then(|l| l.parse().ok()).unwrap_or(0);
                let moved: u64 = f.next().and_then(|l| l.parse().ok()).unwrap_or(0);
                let places = f.next().unwrap_or("").to_owned();
                if (1..=BOOK_LEVELS).contains(&level) {
                    out.places[level - 1] = (places, moved);
                }
            }
        }
        out
    }

    pub fn text(&self) -> String {
        let mut out = vec![TRADES_HEADER.to_owned()];
        for (i, (places, moved)) in self.places.iter().enumerate() {
            out.push(format!("stream\t{}\t{moved}\t{places}", i + 1));
        }
        out.extend(self.villagers.values().map(Villager::line));
        out.join("\n") + "\n"
    }
}

pub fn level_up_chance(level: u32, tradeable: usize) -> f64 {
    if tradeable == 0 {
        return 0.0;
    }
    let miss: f64 = (level as usize + 1..=BOOK_LEVELS).map(|k| 1.0 - BOOK_CHANCE[k - 1] / tradeable as f64).product();
    1.0 - miss
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subject {
    pub librarian: bool,
    pub level: u32,
    pub rolls_known: bool,
    pub traded: bool,
    pub sells: Option<Book>,
    pub lectern: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    FindVillager,
    PlaceLectern { ahead: Option<usize> },
    WaitJob { ahead: Option<usize> },
    OpenTrades,
    Reroll { ahead: Option<usize> },
    Lock(Book),
    Done(Book),
    Traded { level_up: Option<(u32, Book)> },
}

pub fn guide(subject: Option<&Subject>, ahead: Option<usize>, level_up: Option<(u32, Book)>) -> Step {
    let Some(s) = subject else {
        return Step::FindVillager;
    };
    if let Some(book) = &s.sells {
        return if s.traded { Step::Done(book.clone()) } else { Step::Lock(book.clone()) };
    }
    match (s.librarian, s.lectern) {
        (false, false) => Step::PlaceLectern { ahead },
        (false, true) => Step::WaitJob { ahead },
        (true, _) if s.traded => Step::Traded { level_up },
        (true, _) if !s.rolls_known => Step::OpenTrades,
        (true, _) => Step::Reroll { ahead },
    }
}

pub fn roman(n: u32) -> String {
    const R: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    R.get((n as usize).wrapping_sub(1)).map_or_else(|| n.to_string(), |r| (*r).to_owned())
}

pub fn rolls_of(offers: &[String], level: u32) -> Vec<Vec<String>> {
    offers.chunks(ROLL_SIZE).take(level.clamp(1, 5) as usize).map(<[String]>::to_vec).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: u32,
    pub bounds: [[f64; 3]; 2],
    pub label: String,
    pub color: u32,
    pub hunted: bool,
}

#[derive(Default)]
pub struct Books {
    pub seed: Option<i64>,
    pub job: u64,
    pub streams: [Stream; BOOK_LEVELS],
    pub world: Option<i64>,
    pub library: Library,
    pub dirty: bool,
    pub clicked: Option<(u32, u64)>,
    pub waiting: Vec<(usize, u64, bool)>,
    pub marks: Vec<Mark>,
    pub subject: Option<String>,
    pub said: Option<(String, u32, u64)>,
    pub guide: Option<GuideView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuideView {
    pub title: String,
    pub lines: Vec<(String, u32)>,
    pub over: Vec<(String, u32)>,
    pub subject: Option<u32>,
    pub lectern: Option<([i32; 3], String)>,
    pub toward: Option<([f64; 3], String)>,
}

#[cfg(test)]
mod tests {
    use super::super::structures::{OVERWORLD, Tab, normalize};
    use super::*;

    fn roll(e: &str, price: u32) -> Vec<String> {
        vec![
            offer_line(
                "minecraft:enchanted_book",
                &[(e, 1)],
                ("minecraft:emerald", price),
                Some(("minecraft:book", 1)),
            ),
            offer_line("minecraft:bookshelf", &[], ("minecraft:emerald", 9), None),
        ]
    }

    fn plain() -> Vec<String> {
        vec![
            offer_line("minecraft:emerald", &[], ("minecraft:paper", 24), None),
            offer_line("minecraft:bookshelf", &[], ("minecraft:emerald", 9), None),
        ]
    }

    fn stream(rolls: &[Option<(&str, u32)>]) -> Stream {
        let mut s = Stream::default();
        for r in rolls {
            let offers = r.map_or_else(plain, |(e, p)| roll(e, p));
            s.push(roll_hash(&offers), roll_book(&offers).as_ref());
        }
        s.done = true;
        s
    }

    fn hash(r: Option<(&str, u32)>) -> u64 {
        roll_hash(&r.map_or_else(plain, |(e, p)| roll(e, p)))
    }

    #[test]
    fn offer_lines_read_back_as_books() {
        let r = roll("minecraft:mending", 23);
        assert_eq!(r[0], "minecraft:enchanted_book|minecraft:mending=1|minecraft:emerald*23|minecraft:book*1");
        assert_eq!(roll_book(&r), Some(Book { enchantment: "minecraft:mending".into(), level: 1, price: 23 }));
        assert_eq!(roll_book(&plain()), None);
        assert_ne!(roll_hash(&r), roll_hash(&roll("minecraft:mending", 22)));
        let s = stream(&[None, Some(("minecraft:mending", 23))]);
        assert_eq!(s.book(1).map(|b| b.price), Some(23));
        assert_eq!(s.book(0), None);
    }

    #[test]
    fn a_stream_is_placed_then_followed() {
        let m = |p| Some(("minecraft:mending", p));
        let u = |p| Some(("minecraft:unbreaking", p));
        let mut s = stream(&[None, m(20), u(10), None, m(20), u(11), m(30), None]);
        assert_eq!(s.observe(hash(m(20)), true, 1), Synced::Restarted(2));
        assert_eq!(s.observe(hash(u(11)), true, 2), Synced::Exact { at: 5, skipped: Some(0) });
        assert_eq!(s.find(s.best().unwrap(), 10, |b| b.enchantment == "minecraft:mending").map(|(i, _)| i), Some(6));
        assert_eq!(s.observe(hash(u(10)), false, 3), Synced::Old);
        assert_eq!(s.observe(hash(None), true, 4), Synced::Exact { at: 7, skipped: Some(1) });
    }

    #[test]
    fn places_keep_in_the_trades_file_and_guide_works() {
        let mut s = stream(&[None, None, None]);
        s.observe(hash(None), true, 5);
        let mut t = stream(&[None, None, None]);
        t.read_places(&s.places_line(), 5);
        assert_eq!(t.next, s.next);
        let mut v = Villager { uuid: "00ff".into(), dimension: OVERWORLD.into(), ..Villager::default() };
        v.seen_as("none", 1, 10);
        v.seen_as(LIBRARIAN, 1, 20);
        v.rolls = vec![roll("minecraft:mending", 23)];
        let mut lib = Library::default();
        lib.villagers.insert(v.uuid.clone(), v.clone());
        lib.places[0] = (s.places_line(), 5);
        assert_eq!(Library::read(&lib.text()), lib);

        let mending = Book { enchantment: "minecraft:mending".into(), level: 1, price: 20 };
        assert_eq!(guide(None, Some(3), None), Step::FindVillager);
        let mut sub = Subject::default();
        assert_eq!(guide(Some(&sub), Some(3), None), Step::PlaceLectern { ahead: Some(3) });
        sub.lectern = true;
        assert_eq!(guide(Some(&sub), Some(3), None), Step::WaitJob { ahead: Some(3) });
        sub.librarian = true;
        sub.level = 1;
        assert_eq!(guide(Some(&sub), Some(3), None), Step::OpenTrades);
        sub.rolls_known = true;
        assert_eq!(guide(Some(&sub), Some(2), None), Step::Reroll { ahead: Some(2) });
        sub.sells = Some(mending.clone());
        assert_eq!(guide(Some(&sub), None, None), Step::Lock(mending.clone()));
        sub.traded = true;
        assert_eq!(guide(Some(&sub), None, None), Step::Done(mending.clone()));
        assert_eq!(Tab::of("book:minecraft:mending"), Tab::Books);
        assert_eq!(normalize("book:Mending").as_deref(), Some("book:minecraft:mending"));
    }
}
