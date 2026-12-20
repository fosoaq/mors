//! Claim ESP: draws the borders of the land claims on HorizonSMP, which the server never sends to the
//! client. The module asks `/claims` (the player's areas, however far) and `/claims map` (the 11 by 11
//! chunks around: `O` where you stand, `#` yours, `+` an owner who trusts you, `X` someone else's, `-`
//! free) now and then, keeps what it learns of the player's own land (`claim_book`) and of the
//! ground under its borders (`claim_ground`); `claim_draw` draws the borders where the land changes
//! hands. The server's mod is native/smp (horizon-rust/horizon-mods).

use crate::{
    module::{Category, Info},
    modules::{
        claim_book::{Area, Book, Chunk, in_world},
        claim_draw::{Config, Follow},
        claim_ground::{Edge, Ground, Profile},
    },
    registry::Registry,
    setting::Setting,
};
use std::collections::{BTreeMap, BTreeSet};

pub const ID: &str = "claim_esp";
/// The map reaches this many chunks each way, so it has `2 * RADIUS + 1` rows of as many chunks.
pub const RADIUS: i32 = 5;
const SIDE: usize = 2 * RADIUS as usize + 1;
/// Ticks the answer has to come in: only its own lines are hidden meanwhile, and a late one would show.
const WAIT: u32 = 200;
/// How the line over the map starts; the chunk in its middle follows.
const TITLE: &str = "Claims around chunk ";
/// Ticks between two questions for the list of the player's areas.
const LIST_EVERY: u32 = 1200;
/// How far from the player, in blocks, the ground under borders is looked at.
const GROUND_REACH: f64 = 192.0;
const STYLES: &[&str] = &["Wall", "Lines", "Fence"];
const HEIGHTS: &[&str] = &["World", "Around", "Ground"];
const THROUGH: &[&str] = &["Faint", "Hidden", "Clear"];
const FOLLOW: &[&str] = &["Auto", "Surface", "Player"];
const STEPS: &[&str] = &["Off", "2", "4", "8", "16"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Claim ESP",
        Category::Render,
        "Draws the borders of the land claims around you and of your own however far (HorizonSMP's /claims).",
    )
    .safe()
    .setting(Setting::choice("style", "Style", STYLES, "Wall").help(
        "Wall: see-through walls with a grid. Lines: lines alone, as the chunk borders of F3+G. Fence: a low fence \
         on the ground.",
    ))
    .setting(
        Setting::choice("through", "Through blocks", THROUGH, "Faint").help("What shows of the borders behind blocks."),
    )
    .setting(
        Setting::int("distance", "Distance", 0, 0, 4096)
            .step(64.0)
            .unit(" blocks")
            .help("Borders farther than this are left out. 0 shows them however far."),
    )
    .setting(
        Setting::int("refresh", "Refresh", 20, 5, 120)
            .unit(" s")
            .help("How often the map is asked for, and when the chunk you stand in changes."),
    )
    .setting(Setting::bool("show_yours", "Show yours", true).group("Land"))
    .setting(Setting::color("yours", "Yours", 0x4dff88ff).group("Land"))
    .setting(Setting::bool("show_trusted", "Show trusting you", true).group("Land"))
    .setting(Setting::color("trusted", "Trusting you", 0xf0d34aff).group("Land"))
    .setting(Setting::bool("show_others", "Show someone else's", true).group("Land"))
    .setting(Setting::color("others", "Someone else's", 0xff4d4dff).group("Land"))
    .setting(
        Setting::bool("inner", "Between your chunks", false)
            .group("Land")
            .help("Dim lines where your own chunks meet."),
    )
    .setting(
        Setting::choice("upright", "Upright lines", STEPS, "4")
            .group("Lines")
            .help("Blocks between upright lines. Every 16th block, the chunk's side, is bolder."),
    )
    .setting(Setting::choice("level", "Level lines", STEPS, "8").group("Lines").help("Blocks between level lines."))
    .setting(Setting::int("line_width", "Line width", 1, 1, 4).unit(" px").group("Lines"))
    .setting(Setting::int("chunk_width", "Chunk line width", 2, 1, 4).unit(" px").group("Lines"))
    .setting(Setting::int("frame_width", "Frame width", 2, 1, 4).unit(" px").group("Lines"))
    .setting(Setting::int("opacity", "Opacity", 80, 10, 100).unit("%").group("Lines"))
    .setting(Setting::int("fill_opacity", "Fill", 8, 0, 50).unit("%").group("Lines"))
    .setting(
        Setting::bool("ground_line", "Ground line", true)
            .group("Lines")
            .help("A line where walls and lines meet the ground.")
            .shown_when("style", &["Wall", "Lines"]),
    )
    .setting(
        Setting::choice("height", "Height", HEIGHTS, "World")
            .group("Height")
            .help("World: as high as the world, as a claim is. Around: around your height. Ground: up from the ground.")
            .shown_when("style", &["Wall", "Lines"]),
    )
    .setting(
        Setting::int("blocks", "Blocks", 24, 4, 128)
            .group("Height")
            .help("How far up and down from you, or up from the ground.")
            .shown_when("height", &["Around", "Ground"]),
    )
    .setting(Setting::int("fence_height", "Fence height", 3, 1, 16).group("Height").shown_when("style", &["Fence"]))
    .setting(
        Setting::bool("posts", "Corner posts", true)
            .group("Height")
            .help("A line up to the sky where the fence turns.")
            .shown_when("style", &["Fence"]),
    )
    .setting(Setting::choice("follow", "Ground is", FOLLOW, "Auto").group("Height").help(
        "Surface: the top of the land, remembered where you have been. Player: the floor at your height. Auto: \
         the surface, and the floor around you while you are under a roof.",
    ))
}

/// Whose a chunk of the map is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Where the player stood: not told.
    Here,
    Free,
    Yours,
    Trusted,
    Others,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub dim: String,
    /// The chunk in the middle.
    pub centre: (i32, i32),
    /// Rows from north (low z) to south, each from west to east.
    pub cells: Vec<Vec<Cell>>,
}

/// A question to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    List,
    Map,
}

impl Ask {
    pub fn command(self) -> &'static str {
        match self {
            Ask::List => "/claims",
            Ask::Map => "/claims map",
        }
    }
}

/// The answer of `/claims` as far as it has come.
#[derive(Clone, Debug, Default)]
struct Listing {
    /// How many areas the title promised.
    count: usize,
    /// The dimension under whose heading the lines are.
    dim: String,
    areas: Vec<Area>,
}

/// A straight stretch of border, in chunks: along x (at `z = line`) or along z (at `x = line`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub whose: Cell,
    pub along_x: bool,
    pub line: i32,
    pub from: i32,
    pub to: i32,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub grid: Option<Grid>,
    /// The player's own land, remembered; the game side loads and saves it.
    pub book: Book,
    /// The ground under borders as last seen; the game side scans it, loads and saves it.
    pub ground: Ground,
    /// The floor at the player's height under the sides near them.
    pub level: BTreeMap<Edge, Profile>,
    /// The player is under a roof or in a dimension that has one: the surface is over their head.
    pub underground: bool,
    /// The borders in the dimension last built, the sides between the player's own chunks and the
    /// areas whose shape is not known.
    walls: Vec<Wall>,
    inner: Vec<Wall>,
    unsure: Vec<Area>,
    built: Option<String>,
    /// The chunk in the middle of the answer being read, once its title has come.
    centre: Option<Chunk>,
    rows: Vec<Vec<Cell>>,
    listing: Option<Listing>,
    /// The question waited for and the ticks it is still waited for.
    waiting: Option<(Ask, u32)>,
    /// Ticks to the next question for the map and for the list.
    wait: u32,
    list_wait: u32,
    asked: Option<(String, Chunk)>,
}

/// A line of the map as its cells, or none when it is not one.
pub fn row(text: &str) -> Option<Vec<Cell>> {
    let t: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if t.len() != SIDE {
        return None;
    }
    t.iter()
        .map(|c| match c {
            'O' => Some(Cell::Here),
            '-' => Some(Cell::Free),
            '#' => Some(Cell::Yours),
            '+' => Some(Cell::Trusted),
            'X' => Some(Cell::Others),
            _ => None,
        })
        .collect()
}

/// The chunk in the middle of the map, when the line is its title.
fn title(text: &str) -> Option<Chunk> {
    let mut words = text.strip_prefix(TITLE)?.split([' ', ',']);
    let centre = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    in_world(centre).then_some(centre)
}

/// How many areas `/claims` is about to list, when the line is its title.
fn list_title(text: &str) -> Option<usize> {
    text.strip_prefix("Your claims: ")?.split_whitespace().nth(3)?.parse().ok()
}

/// `The Nether:` as `minecraft:the_nether`.
fn heading(text: &str) -> Option<String> {
    let name = text.strip_suffix(':').filter(|n| !n.is_empty() && !n.starts_with(' '))?;
    let id = name.to_lowercase().replace(' ', "_");
    Some(if id.contains(':') { id } else { format!("minecraft:{id}") })
}

/// `  x 0 to 31, z 0 to 15 (2 chunks)`, under the heading of `dim`.
fn area(text: &str, dim: &str) -> Option<Area> {
    let words: Vec<&str> = text.split([' ', ',', '(']).filter(|w| !w.is_empty()).collect();
    let ["x", x0, "to", x1, "z", z0, "to", z1, chunks, "chunk)" | "chunks)"] = words.as_slice() else {
        return None;
    };
    let chunk = |block: &str| block.parse::<i32>().ok().map(|b| b >> 4);
    let area = Area {
        dim: dim.to_owned(),
        min: (chunk(x0)?, chunk(z0)?),
        max: (chunk(x1)?, chunk(z1)?),
        chunks: chunks.parse().ok()?,
    };
    area.is_possible().then_some(area)
}

/// The borders of `cells`: a side is drawn when the chunk beyond it is surely of another kind.
fn walls(whose: Cell, cells: &BTreeSet<Chunk>, differs: impl Fn(Chunk) -> bool) -> Vec<Wall> {
    // (along x, the line) -> where along it there is a side.
    let mut sides: BTreeMap<(bool, i32), BTreeSet<i32>> = BTreeMap::new();
    for &(x, z) in cells {
        for (n, along_x, line, at) in [
            ((x, z - 1), true, z, x),
            ((x, z + 1), true, z + 1, x),
            ((x - 1, z), false, x, z),
            ((x + 1, z), false, x + 1, z),
        ] {
            if differs(n) {
                sides.entry((along_x, line)).or_default().insert(at);
            }
        }
    }
    sides
        .into_iter()
        .flat_map(|((along_x, line), at)| runs(whose, along_x, at.into_iter().map(|i| (line, i)).collect()))
        .collect()
}

/// Sides as `(line, at)` joined into stretches.
fn runs(whose: Cell, along_x: bool, sides: BTreeSet<(i32, i32)>) -> Vec<Wall> {
    let mut out: Vec<Wall> = Vec::new();
    for (line, i) in sides {
        match out.last_mut() {
            Some(w) if w.line == line && w.to == i => w.to += 1,
            _ => out.push(Wall { whose, along_x, line, from: i, to: i + 1 }),
        }
    }
    out
}

impl State {
    pub fn reset(&mut self) {
        *self = State::default();
    }

    /// The book of another server or account: what was asked and drawn for the last one is dropped.
    pub fn open(&mut self, book: Book, ground: Ground) {
        self.reset();
        self.book = book;
        self.ground = ground;
    }

    pub fn is_built(&self, dim: &str) -> bool {
        self.built.as_deref() == Some(dim)
    }

    pub fn walls(&self) -> &[Wall] {
        &self.walls
    }

    /// The sides between the player's own chunks.
    pub fn inner(&self) -> &[Wall] {
        &self.inner
    }

    pub fn unsure(&self) -> &[Area] {
        &self.unsure
    }

    /// The ground under a side, as the settings want it. The floor at the player's height is never
    /// filled in from the surface, which is over their head then.
    pub fn heights(&self, dim: &str, edge: Edge, follow: Follow) -> Option<Profile> {
        let floor = match follow {
            Follow::Surface => false,
            Follow::Player => true,
            Follow::Auto => self.underground,
        };
        if floor { self.level.get(&edge).copied() } else { self.ground.get(dim, edge) }
    }

    /// The sides of the shown borders whose ground is worth looking at from `(x, z)`, the nearest
    /// first; none when nothing stands on the ground.
    pub fn edges(&self, r: &Registry, x: f64, z: f64) -> Vec<Edge> {
        let c = Config::read(r);
        if !c.needs_ground() {
            return Vec::new();
        }
        let inner = self.inner.iter().filter(|_| c.inner);
        let mut out: Vec<(f64, Edge)> = self
            .walls
            .iter()
            .chain(inner)
            .filter(|w| c.color(w.whose).is_some())
            .flat_map(|w| (w.from..w.to).map(|at| Edge { along_x: w.along_x, line: w.line, at }))
            .map(|e| (e.distance(x, z), e))
            .filter(|&(d, _)| d <= GROUND_REACH)
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out.dedup_by_key(|&mut (_, e)| e);
        out.into_iter().map(|(_, e)| e).collect()
    }

    /// Once a tick while in a world: what to ask now, standing in chunk `at` of `dim`.
    pub fn due(&mut self, dim: &str, at: Chunk, refresh_s: i64) -> Option<Ask> {
        if self.built.as_deref() != Some(dim) {
            self.build(dim);
        }
        if let Some((_, left)) = &mut self.waiting {
            *left -= 1;
            if *left == 0 {
                self.waiting = None;
            }
            return None;
        }
        self.wait = self.wait.saturating_sub(1);
        self.list_wait = self.list_wait.saturating_sub(1);
        if self.list_wait == 0 {
            self.list_wait = LIST_EVERY;
            self.listing = None;
            self.waiting = Some((Ask::List, WAIT));
            return Some(Ask::List);
        }
        let moved = self.asked.as_ref().is_none_or(|(d, c)| d != dim || *c != at);
        if self.wait > 0 && !moved {
            return None;
        }
        // A new chunk asks at once, but not faster than every two seconds.
        if moved && self.wait > (refresh_s.max(1) * 20 - 40) as u32 && self.asked.is_some() {
            return None;
        }
        self.wait = (refresh_s.max(1) * 20) as u32;
        self.waiting = Some((Ask::Map, WAIT));
        self.centre = None;
        self.rows.clear();
        self.asked = Some((dim.to_owned(), at));
        Some(Ask::Map)
    }

    /// A system message while an answer is waited for: true when it belongs to it and is not shown.
    pub fn feed(&mut self, text: &str) -> bool {
        match self.waiting {
            Some((Ask::List, _)) => self.feed_list(text),
            Some((Ask::Map, _)) => self.feed_map(text),
            None => false,
        }
    }

    fn feed_list(&mut self, text: &str) -> bool {
        // The title first: the other lines are read only under it.
        let Some(listing) = &mut self.listing else {
            self.listing = list_title(text).map(|count| Listing { count, ..Listing::default() });
            return self.listing.is_some();
        };
        if text.starts_with("Trusted: ") {
            if let Some(l) = self.listing.take()
                && l.areas.len() == l.count
            {
                self.book.list(l.areas);
                self.rebuild();
            }
            self.waiting = None;
            return true;
        }
        if listing.areas.len() >= listing.count {
            return false;
        }
        if let Some(dim) = heading(text) {
            listing.dim = dim;
            return true;
        }
        let Some(a) = area(text, &listing.dim) else { return false };
        listing.areas.push(a);
        true
    }

    fn feed_map(&mut self, text: &str) -> bool {
        // The title first: rows are read only under it.
        let Some(centre) = self.centre else {
            self.centre = title(text);
            return self.centre.is_some();
        };
        let Some(r) = row(text) else { return false };
        self.rows.push(r);
        if self.rows.len() == SIDE {
            if let Some((dim, _)) = self.asked.clone() {
                let cells = std::mem::take(&mut self.rows);
                for (j, row) in cells.iter().enumerate() {
                    for (i, &cell) in row.iter().enumerate() {
                        if cell != Cell::Here {
                            let c = (centre.0 - RADIUS + i as i32, centre.1 - RADIUS + j as i32);
                            self.book.see(&dim, c, cell == Cell::Yours);
                        }
                    }
                }
                self.grid = Some(Grid { dim, centre, cells });
                self.rebuild();
            }
            self.waiting = None;
        }
        true
    }

    /// The server has no such command.
    pub fn unknown(&mut self, text: &str, key: Option<&str>) -> bool {
        let l = text.to_lowercase();
        let nothing_yet = match self.waiting {
            Some((Ask::List, _)) => self.listing.is_none(),
            Some((Ask::Map, _)) => self.centre.is_none(),
            None => false,
        };
        nothing_yet
            && (key == Some("command.unknown.command")
                || l.contains("unknown or incomplete")
                || l.contains("unknown command"))
    }

    fn rebuild(&mut self) {
        if let Some(dim) = self.built.clone() {
            self.build(&dim);
        }
    }

    /// The borders in `dim`: the player's own from the book, the others' from the last map.
    fn build(&mut self, dim: &str) {
        self.built = Some(dim.to_owned());
        let land = self.book.land(dim);
        let mut out = Vec::new();
        if let Some(g) = self.grid.as_ref().filter(|g| g.dim == dim) {
            // A chunk of the map as far as it is told: not where the player stood, unless it is theirs.
            let cell = |(x, z): Chunk| {
                let i = usize::try_from(x - g.centre.0 + RADIUS).ok()?;
                let j = usize::try_from(z - g.centre.1 + RADIUS).ok()?;
                match *g.cells.get(j)?.get(i)? {
                    Cell::Here => land.own.contains(&(x, z)).then_some(Cell::Yours),
                    c => Some(c),
                }
            };
            for whose in [Cell::Others, Cell::Trusted] {
                let cells: BTreeSet<Chunk> = (-RADIUS..=RADIUS)
                    .flat_map(|i| (-RADIUS..=RADIUS).map(move |j| (g.centre.0 + i, g.centre.1 + j)))
                    .filter(|&c| cell(c) == Some(whose))
                    .collect();
                out.extend(walls(whose, &cells, |n| cell(n).is_some_and(|c| c != whose)));
            }
        }
        // The player's last, over the others' where they touch.
        out.extend(walls(Cell::Yours, &land.own, |n| land.is_not_own(n)));
        self.walls = out;
        // Each side between two of their chunks once: from the chunk north or west of it.
        let inner = [(true, (0, 1)), (false, (1, 0))].into_iter().flat_map(|(along_x, (dx, dz))| {
            let sides = land
                .own
                .iter()
                .filter(|&&(x, z)| land.own.contains(&(x + dx, z + dz)))
                .map(|&(x, z)| if along_x { (z + 1, x) } else { (x + 1, z) });
            runs(Cell::Yours, along_x, sides.collect())
        });
        self.inner = inner.collect();
        self.unsure = land.unsure;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_row_is_eleven_cells() {
        assert_eq!(row("-----O#+X--").unwrap()[5], Cell::Here);
        assert_eq!(row("-----O#+X--").unwrap()[6], Cell::Yours);
        assert!(row("----").is_none());
        assert!(row("Claims map (north is up)").is_none());
        assert!(row("-----O#+X-a").is_none());
    }

    const D: &str = "minecraft:overworld";

    /// A state that has had its list answered with `lines` and asks for the map next.
    fn listed(lines: &[&str]) -> State {
        let mut s = State::default();
        assert_eq!(s.due(D, (3, -2), 20), Some(Ask::List));
        for line in lines {
            assert!(s.feed(line), "{line}");
        }
        s
    }

    const NONE: [&str; 2] =
        ["Your claims: 0 chunks in 0 areas (may hold 45): none, /claim where you stand.", "Trusted: nobody"];

    fn answer_map(s: &mut State, centre: Chunk, row: &str) {
        assert_eq!(s.due(D, centre, 20), Some(Ask::Map));
        assert!(!s.feed("-----------"), "not the map without its title");
        assert!(s.feed(&format!(
            "Claims around chunk {} {}, north up (O you, # yours, + trusts you, X someone else's, - free):",
            centre.0, centre.1
        )));
        for _ in 0..SIDE {
            assert!(s.feed(row));
        }
    }

    #[test]
    fn the_map_is_collected_and_hidden() {
        let mut s = listed(&NONE);
        answer_map(&mut s, (4, -2), "-----O#+X--");
        let g = s.grid.as_ref().unwrap();
        assert_eq!(g.centre, (4, -2));
        assert_eq!(g.cells.len(), SIDE);
        assert!(!s.feed("-----O#+X--"), "no longer asking");
        assert!(!s.feed("hello"));
        for whose in [Cell::Yours, Cell::Trusted, Cell::Others] {
            assert!(s.walls.iter().any(|w| w.whose == whose), "{whose:?}");
        }
    }

    #[test]
    fn the_list_is_collected_and_hidden() {
        let s = listed(&[
            "Your claims: 37 chunks in 2 areas (may hold 45).",
            "Overworld:",
            "  x -49968 to -49873, z -49440 to -49329 (35 chunks)",
            "The Nether:",
            "  x -1632 to -1601, z -7344 to -7329 (2 chunks)",
            "Trusted: DictatorMira, Ascetic__, wjvc",
        ]);
        let land = s.book.land(D);
        assert_eq!(land.unsure, [Area { dim: D.into(), min: (-3123, -3090), max: (-3118, -3084), chunks: 35 }]);
        assert_eq!(s.book.land("minecraft:the_nether").own.len(), 2);
        assert_eq!(s.unsure, land.unsure);
    }

    #[test]
    fn a_far_rectangle_has_its_walls_from_the_list_alone() {
        let s = listed(&[
            "Your claims: 4 chunks in 1 area (may hold 45).",
            "Overworld:",
            "  x 16000 to 16031, z 0 to 31 (4 chunks)",
            "Trusted: nobody",
        ]);
        // One wall a side, two chunks long, and four sides between its chunks in two lines.
        assert_eq!(s.walls().len(), 4);
        assert!(s.walls().iter().all(|w| w.to - w.from == 2));
        assert_eq!(s.inner().len(), 2);
        assert!(s.inner().iter().all(|w| w.to - w.from == 2 && w.whose == Cell::Yours));
    }

    #[test]
    fn ground_is_looked_for_under_the_near_sides() {
        let s = listed(&[
            "Your claims: 1 chunk in 1 area (may hold 45).",
            "Overworld:",
            "  x 0 to 15, z 0 to 15 (1 chunk)",
            "Trusted: nobody",
        ]);
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        assert_eq!(s.edges(&r, 8.0, 2.0).len(), 4);
        assert_eq!(s.edges(&r, 8.0, 2.0)[0], Edge { along_x: true, line: 0, at: 0 });
        assert!(s.edges(&r, 4000.0, 0.0).is_empty());
    }

    #[test]
    fn it_asks_for_the_list_then_the_map_and_again_in_a_new_chunk() {
        let mut s = listed(&NONE);
        assert_eq!(s.due(D, (0, 0), 20), Some(Ask::Map));
        for _ in 0..WAIT {
            assert_eq!(s.due(D, (0, 0), 20), None);
        }
        for _ in 0..100 {
            assert_eq!(s.due(D, (0, 0), 20), None);
        }
        assert_eq!(s.due(D, (1, 0), 20), Some(Ask::Map), "a new chunk asks once two seconds are past");
    }

    #[test]
    fn a_server_without_the_command_is_told() {
        let mut s = State::default();
        s.due("d", (0, 0), 20);
        assert!(s.unknown("Неизвестная команда", Some("command.unknown.command")));
        assert!(!s.unknown("hello", None));
    }
}
