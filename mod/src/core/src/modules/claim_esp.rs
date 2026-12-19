//! Claim ESP: draws the borders of the land claims on HorizonSMP, which the server never sends to the
//! client. The module asks `/claims` (the player's areas, however far) and `/claims map` (the 11 by 11
//! chunks around: `O` where you stand, `#` yours, `+` an owner who trusts you, `X` someone else's, `-`
//! free) now and then, keeps what it learns of the player's own land (`claim_book`), and draws a
//! frame with a grid where the land changes hands. The server's mod is native/smp
//! (horizon-rust/horizon-mods).

use crate::{
    module::{Category, Info},
    modules::claim_book::{Area, Book, Chunk, in_world},
    registry::Registry,
    scene::{Scene, Shape, argb},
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
/// Lines wholly farther from the camera than this are drawn nearer to it, in the same place on the
/// screen: the far plane would cut them off.
const PULL: f64 = 100.0;
/// Long edges are cut into pieces no longer than this, so that each is near or far as a whole.
const PIECE: f64 = 64.0;
/// The grid around the camera, band by band: out to this far, lines this wide and this opaque. A line's
/// width is in screen pixels and does not shrink with distance, so far cells would fill up with line.
const BANDS: [(f64, f32, u32); 3] = [(16.0, 3.0, 0xcc), (28.0, 2.0, 0xa0), (48.0, 1.0, 0x60)];
/// The grid reaches as far as its last band.
const GRID: f64 = BANDS[BANDS.len() - 1].0;
/// At most this many strokes of grid, the nearest ones, each drawn twice: the game takes 4096 lines a frame.
const GRID_LINES: usize = 1400;
/// The width of a near line, in pixels.
const WIDTH: f32 = 3.0;
/// An edge is that wide out to here, then thinner, down to `THIN`.
const BOLD: f64 = 24.0;
const THIN: f32 = 1.5;
/// Lines stand this much off the block faces they would fight with.
const LIFT: f64 = 0.002;

pub fn info() -> Info {
    Info::new(
        ID,
        "Claim ESP",
        Category::Render,
        "Draws the borders of the land claims around you and of your own however far (HorizonSMP's /claims).",
    )
    .safe()
    .setting(
        Setting::int("refresh", "Refresh", 20, 5, 120)
            .unit(" s")
            .help("How often the map is asked for, and when the chunk you stand in changes."),
    )
    .setting(Setting::color("yours", "Yours", 0x4dff88ff))
    .setting(Setting::color("trusted", "Trusting you", 0xf0d34aff))
    .setting(Setting::color("others", "Someone else's", 0xff4d4dff))
    .setting(Setting::bool("fill", "Fill the walls", false))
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
    /// The borders in the dimension last built, and the areas whose shape is not known.
    walls: Vec<Wall>,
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
    let mut out: Vec<Wall> = Vec::new();
    for ((along_x, line), at) in sides {
        for i in at {
            match out.last_mut() {
                Some(w) if w.along_x == along_x && w.line == line && w.to == i => w.to += 1,
                _ => out.push(Wall { whose, along_x, line, from: i, to: i + 1 }),
            }
        }
    }
    out
}

impl State {
    pub fn reset(&mut self) {
        *self = State::default();
    }

    /// The book of another server or account: what was asked and drawn for the last one is dropped.
    pub fn open(&mut self, book: Book) {
        self.reset();
        self.book = book;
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
        self.unsure = land.unsure;
    }
}

/// How far the camera is from the nearest point of a box.
fn nearest(camera: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (camera[i] - camera[i].clamp(a[i].min(b[i]), a[i].max(b[i]))).powi(2)).sum::<f64>().sqrt()
}

/// Points moved toward the camera together, which keeps them where they are on the screen.
fn pull<const N: usize>(camera: [f64; 3], points: [[f64; 3]; N]) -> [[f64; 3]; N] {
    let far = points.iter().map(|p| (0..3).map(|i| (p[i] - camera[i]).powi(2)).sum::<f64>().sqrt()).fold(0.0, f64::max);
    if far <= PULL {
        return points;
    }
    points.map(|p| std::array::from_fn(|i| camera[i] + (p[i] - camera[i]) * PULL / far))
}

/// The grid's colour: a little paler than the edges.
fn paler(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let top = r.max(g).max(b);
    let [r, g, b] = [r, g, b].map(|c| c + (top - c) / 6);
    u32::from_be_bytes([0, r, g, b])
}

/// What shows of a line through the blocks in front of it: darker and faint.
fn hidden(color: u32) -> u32 {
    let [a, r, g, b] = color.to_be_bytes();
    let [r, g, b] = [r, g, b].map(|c| (u16::from(c) * 3 / 4) as u8);
    u32::from_be_bytes([a / 4, r, g, b])
}

/// Draws the frames as a selection is drawn in an editor: bright where nothing is in front, faint
/// through blocks.
struct Pen<'a> {
    camera: [f64; 3],
    scene: &'a mut Scene,
}

/// A piece of a grid line, all in one band.
struct Stroke {
    /// From the camera to its nearest point.
    distance: f64,
    from: [f64; 3],
    to: [f64; 3],
    color: u32,
    width: f32,
}

/// An edge's width that far from the camera.
fn edge_width(distance: f64) -> f32 {
    (WIDTH * (BOLD / distance.max(BOLD)) as f32).max(THIN)
}

/// Cuts a straight line where the bands around the camera end, and drops what is past the last. The line
/// runs from `lo` to `hi`, passes `aside` (squared) from the camera and is nearest it at `near`; `put` gets
/// each piece's ends, its distance and its band.
fn cut(near: f64, aside: f64, [lo, hi]: [f64; 2], mut put: impl FnMut([f64; 2], f64, (f64, f32, u32))) {
    let half = |reach: f64| (reach * reach > aside).then(|| (reach * reach - aside).sqrt());
    let ends: Vec<f64> = BANDS
        .iter()
        .rev()
        .filter_map(|b| half(b.0).map(|h| near - h))
        .chain(BANDS.iter().filter_map(|b| half(b.0).map(|h| near + h)))
        .collect();
    for pair in ends.windows(2) {
        let (a, b) = (pair[0].max(lo), pair[1].min(hi));
        if b - a < 1e-6 {
            continue;
        }
        let middle = (aside + ((pair[0] + pair[1]) / 2.0 - near).powi(2)).sqrt();
        if let Some(&band) = BANDS.iter().find(|band| middle <= band.0) {
            put([a, b], (aside + (near.clamp(a, b) - near).powi(2)).sqrt(), band);
        }
    }
}

impl Pen<'_> {
    fn line(&mut self, from: [f64; 3], to: [f64; 3], color: u32, width: f32) {
        // Nothing stands in front of a line out of reach, and it has to be moved nearer anyway.
        if nearest(self.camera, from, to) > PULL {
            let [from, to] = pull(self.camera, [from, to]);
            self.scene.add(Shape::Line { from, to, color, width }, true);
            return;
        }
        self.scene.add(Shape::Line { from, to, color: hidden(color), width }, true);
        self.scene.add(Shape::Line { from, to, color, width }, false);
    }

    fn edge(&mut self, from: [f64; 3], to: [f64; 3], rgb: u32) {
        let color = 0xcc00_0000 | (rgb & 0x00ff_ffff);
        let length = (0..3).map(|i| (to[i] - from[i]).powi(2)).sum::<f64>().sqrt();
        let count = (length / PIECE).ceil().max(1.0);
        let at = |t: f64| std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t / count);
        for k in 0..count as u32 {
            let (a, b) = (at(f64::from(k)), at(f64::from(k + 1)));
            self.line(a, b, color, edge_width(nearest(self.camera, a, b)));
        }
    }

    fn dashes(&mut self, from: [f64; 3], to: [f64; 3], color: u32) {
        let length = (0..3).map(|i| (to[i] - from[i]).powi(2)).sum::<f64>().sqrt();
        let count = (length / 8.0).ceil().clamp(1.0, 24.0);
        let at = |t: f64| std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t / count);
        for k in 0..count as u32 {
            let (a, b) = (at(f64::from(k)), at(f64::from(k) + 0.5));
            let width = edge_width(nearest(self.camera, a, b));
            let [a, b] = pull(self.camera, [a, b]);
            self.scene.add(Shape::Line { from: a, to: b, color, width }, true);
        }
    }

    /// The grid of one wall around the camera: a line every block, level and upright.
    fn grid(&self, w: &Wall, [bottom, top]: [f64; 2], rgb: u32, out: &mut Vec<Stroke>) {
        let line = f64::from(w.line) * 16.0 + LIFT;
        let [along, aside] = if w.along_x { [0, 2] } else { [2, 0] }.map(|i| self.camera[i]);
        let eye = self.camera[1];
        let off = (line - aside).powi(2);
        let (from, to) = (f64::from(w.from) * 16.0, f64::from(w.to) * 16.0);
        let (from, to) = (from.max((along - GRID).floor()), to.min((along + GRID).ceil()));
        let (y0, y1) = (bottom.max((eye - GRID).floor()), top.min((eye + GRID).ceil()));
        if from >= to || y0 >= y1 {
            return;
        }
        let at = |t: f64, y: f64| if w.along_x { [t, y, line] } else { [line, y, t] };
        let mut stroke = |a, b, distance, (_, width, alpha): (f64, f32, u32)| {
            let color = (alpha << 24) | (rgb & 0x00ff_ffff);
            out.push(Stroke { distance, from: a, to: b, color, width });
        };
        let mut y = y0;
        while y <= y1 {
            let level = y + LIFT;
            cut(along, off + (level - eye).powi(2), [from, to], |[a, b], distance, band| {
                stroke(at(a, level), at(b, level), distance, band);
            });
            y += 1.0;
        }
        let mut t = from;
        while t <= to {
            cut(eye, off + (t - along).powi(2), [y0, y1], |[a, b], distance, band| {
                stroke(at(t, a), at(t, b), distance, band);
            });
            t += 1.0;
        }
    }
}

/// `heights` are the bottom and the top of the world: a claim is all of them.
pub fn draw(r: &Registry, s: &State, dim: &str, camera: [f64; 3], heights: [f64; 2], scene: &mut Scene) {
    if !r.is_on(ID) || s.built.as_deref() != Some(dim) {
        return;
    }
    let [y0, y1] = heights;
    let fill = r.bool(ID, "fill");
    let colour = |whose: Cell| {
        let id = match whose {
            Cell::Trusted => "trusted",
            Cell::Others => "others",
            _ => "yours",
        };
        argb(r.color(ID, id), None)
    };
    let ends = |w: &Wall| {
        let line = f64::from(w.line) * 16.0 + LIFT;
        let (from, to) = (f64::from(w.from) * 16.0, f64::from(w.to) * 16.0);
        if w.along_x { ([from, y0, line], [to, y1, line]) } else { ([line, y0, from], [line, y1, to]) }
    };
    let mut pen = Pen { camera, scene };
    let mut grid = Vec::new();
    for w in &s.walls {
        let c = colour(w.whose);
        let (a, b) = ends(w);
        for y in [y0, y1] {
            pen.edge([a[0], y, a[2]], [b[0], y, b[2]], c);
        }
        for p in [a, b] {
            pen.edge([p[0], y0, p[2]], [p[0], y1, p[2]], c);
        }
        if fill {
            let corners = pull(camera, [a, [b[0], y0, b[2]], b, [a[0], y1, a[2]]]);
            pen.scene.add(Shape::Quad { corners, color: (c & 0x00ff_ffff) | 0x2800_0000 }, true);
        }
        if nearest(camera, a, b) <= GRID {
            pen.grid(w, heights, paler(c), &mut grid);
        }
    }
    // The nearest first: what does not fit is the far and faint rim, never one direction of a wall's lines.
    grid.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    for stroke in grid.into_iter().take(GRID_LINES) {
        pen.line(stroke.from, stroke.to, stroke.color, stroke.width);
    }
    // Areas whose shape is not known yet: their bounds, dashed and dim.
    let color = (colour(Cell::Yours) & 0x00ff_ffff) | 0x7800_0000;
    for a in &s.unsure {
        let (x0, z0) = (f64::from(a.min.0) * 16.0, f64::from(a.min.1) * 16.0);
        let (x1, z1) = (f64::from(a.max.0 + 1) * 16.0, f64::from(a.max.1 + 1) * 16.0);
        let corners = [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
        for (k, &[x, z]) in corners.iter().enumerate() {
            let [nx, nz] = corners[(k + 1) % 4];
            for y in [y0, y1, camera[1].clamp(y0, y1)] {
                pen.dashes([x, y, z], [nx, y, nz], color);
            }
            pen.dashes([x, y0, z], [x, y1, z], color);
        }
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
    fn a_far_rectangle_is_drawn_from_the_list_within_reach() {
        let s = listed(&[
            "Your claims: 4 chunks in 1 area (may hold 45).",
            "Overworld:",
            "  x 16000 to 16031, z 0 to 31 (4 chunks)",
            "Trusted: nobody",
        ]);
        // One frame wall a side, two chunks long.
        assert_eq!(s.walls.len(), 4);
        assert!(s.walls.iter().all(|w| w.to - w.from == 2));
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let camera = [0.0, 65.6, 0.0];
        let mut scene = Scene::default();
        draw(&r, &s, D, camera, [-64.0, 320.0], &mut scene);
        // The frame alone, one line each: no grid that far. Each upright edge is in six pieces.
        assert_eq!(scene.shapes.len(), 4 * (2 + 2 * 6));
        for d in &scene.shapes {
            let Shape::Line { from, to, .. } = &d.shape else { panic!("{d:?}") };
            for p in [from, to] {
                assert!((0..3).map(|i| (p[i] - camera[i]).powi(2)).sum::<f64>().sqrt() <= PULL + 1e-9);
            }
        }
        let mut none = Scene::default();
        draw(&r, &s, "other", camera, [-64.0, 320.0], &mut none);
        assert!(none.shapes.is_empty());
    }

    #[test]
    fn a_near_wall_has_a_grid() {
        let s = listed(&[
            "Your claims: 1 chunk in 1 area (may hold 45).",
            "Overworld:",
            "  x 0 to 15, z 0 to 15 (1 chunk)",
            "Trusted: nobody",
        ]);
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let mut scene = Scene::default();
        draw(&r, &s, D, [8.0, 65.6, 8.0], [-64.0, 320.0], &mut scene);
        // Twice each line, bright and through blocks, and a grid line every block of the walls near.
        let level = |y: f64| {
            scene.shapes.iter().any(|d| {
                matches!(&d.shape, Shape::Line { from, to, .. }
                if (from[1] - y).abs() < 0.01 && (to[1] - y).abs() < 0.01 && !d.through_walls)
            })
        };
        assert!(level(64.0) && level(65.0) && !level(150.0));
        assert!(scene.shapes.len() <= 2 * (GRID_LINES + 4 * 16));
    }

    #[test]
    fn a_crowd_of_walls_keeps_both_directions_of_the_grid() {
        // Nine claims of one chunk, a chunk apart: 36 walls, far more grid than fits.
        let mut lines = vec!["Your claims: 9 chunks in 9 areas (may hold 45).".to_owned(), "Overworld:".to_owned()];
        for x in [-32, 0, 32] {
            for z in [-32, 0, 32] {
                lines.push(format!("  x {x} to {}, z {z} to {} (1 chunk)", x + 15, z + 15));
            }
        }
        lines.push("Trusted: nobody".to_owned());
        let s = listed(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let mut scene = Scene::default();
        let camera = [8.0, 65.6, 8.0];
        draw(&r, &s, D, camera, [-64.0, 320.0], &mut scene);
        // In each of the four walls around: a level line and an upright one through the point ahead.
        let through = |p: [f64; 3], axis: usize| {
            scene.shapes.iter().any(|d| {
                matches!(&d.shape, Shape::Line { from, to, .. } if !d.through_walls
                    && (0..3).all(|i| i == axis || (from[i] - p[i]).abs() < 0.01)
                    && from[axis] <= p[axis] && to[axis] >= p[axis])
            })
        };
        for side in [LIFT, 16.0 + LIFT] {
            assert!(through([8.0, 65.0 + LIFT, side], 0) && through([8.0, 65.5, side], 1));
            assert!(through([side, 65.0 + LIFT, 8.0], 2) && through([side, 65.5, 8.0], 1));
        }
        assert!(scene.shapes.len() < 4096, "{}", scene.shapes.len());
    }

    #[test]
    fn lines_get_thinner_and_fainter_with_distance() {
        let mut pieces = Vec::new();
        cut(0.0, 9.0, [-100.0, 100.0], |[a, b], distance, band| pieces.push((a, b, distance, band.1)));
        let widths: Vec<f32> = pieces.iter().map(|p| p.3).collect();
        assert_eq!(widths, [1.0, 2.0, 3.0, 2.0, 1.0]);
        assert!(pieces.windows(2).all(|p| p[0].1 == p[1].0), "no gaps");
        assert!((pieces[2].2 - 3.0).abs() < 1e-9);
        let past = 50.0 * 50.0;
        cut(0.0, past, [-100.0, 100.0], |_, _, _| panic!("past the last band"));
        assert_eq!([edge_width(3.0), edge_width(36.0), edge_width(500.0)], [3.0, 2.0, 1.5]);
    }

    #[test]
    fn the_editor_s_colours_come_from_the_edge_s() {
        assert_eq!(paler(0xffcc_3333), 0x00cc_4c4c);
        assert_eq!(hidden(0xccc0_4040), 0x3390_3030);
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
