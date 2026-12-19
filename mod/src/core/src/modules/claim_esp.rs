//! Claim ESP: draws the borders of the land claims on HorizonSMP, which the server never sends to the
//! client: the module asks `/claims map` now and then, reads the 11 by 11 chunks the answer shows
//! (`O` where you stand, `#` yours, `+` an owner who trusts you, `X` someone else's, `-` free) and draws
//! a wall where the land changes hands. The server's mod is native/smp (horizon-rust/horizon-mods).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "claim_esp";
/// The map reaches this many chunks each way, so it has `2 * RADIUS + 1` rows of as many chunks.
pub const RADIUS: i32 = 5;
const SIDE: usize = 2 * RADIUS as usize + 1;
/// Ticks the answer has to come in: only its own lines are hidden meanwhile, and a late one would show.
const WAIT: u32 = 200;
/// How the line over the map starts; the chunk in its middle follows.
const TITLE: &str = "Claims around chunk ";

pub fn info() -> Info {
    Info::new(
        ID,
        "Claim ESP",
        Category::Render,
        "Draws the borders of the land claims around you (HorizonSMP's /claims map).",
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
    .setting(
        Setting::int("height", "Height", 24, 4, 96).unit(" m").help("The walls reach this far above and below you."),
    )
    .setting(Setting::bool("fill", "Fill the walls", true))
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

#[derive(Clone, Debug, Default)]
pub struct State {
    pub grid: Option<Grid>,
    /// The chunk in the middle of the answer being read, once its title has come.
    centre: Option<(i32, i32)>,
    rows: Vec<Vec<Cell>>,
    /// Ticks the answer is still waited for; 0: not asking.
    waiting: u32,
    /// Ticks to the next question.
    wait: u32,
    asked: Option<(String, (i32, i32))>,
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
fn title(text: &str) -> Option<(i32, i32)> {
    let mut words = text.strip_prefix(TITLE)?.split([' ', ',']);
    Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?))
}

impl State {
    pub fn reset(&mut self) {
        *self = State::default();
    }

    /// Once a tick while in a world: whether to ask for the map now, standing in chunk `at` of `dim`.
    pub fn due(&mut self, dim: &str, at: (i32, i32), refresh_s: i64) -> bool {
        if self.waiting > 0 {
            self.waiting -= 1;
            return false;
        }
        self.wait = self.wait.saturating_sub(1);
        let moved = self.asked.as_ref().is_none_or(|(d, c)| d != dim || *c != at);
        if self.wait > 0 && !moved {
            return false;
        }
        // A new chunk asks at once, but not faster than every two seconds.
        if moved && self.wait > (refresh_s.max(1) * 20 - 40) as u32 && self.asked.is_some() {
            return false;
        }
        self.wait = (refresh_s.max(1) * 20) as u32;
        self.waiting = WAIT;
        self.centre = None;
        self.rows.clear();
        self.asked = Some((dim.to_owned(), at));
        true
    }

    /// A system message while the answer is waited for: true when it belongs to it and is not shown.
    pub fn feed(&mut self, text: &str) -> bool {
        if self.waiting == 0 {
            return false;
        }
        // The title first: rows are read only under it.
        let Some(centre) = self.centre else {
            self.centre = title(text);
            return self.centre.is_some();
        };
        let Some(r) = row(text) else { return false };
        self.rows.push(r);
        if self.rows.len() == SIDE {
            if let Some((dim, _)) = self.asked.clone() {
                self.grid = Some(Grid { dim, centre, cells: std::mem::take(&mut self.rows) });
            }
            self.waiting = 0;
        }
        true
    }

    /// The server has no such command.
    pub fn unknown(&mut self, text: &str, key: Option<&str>) -> bool {
        let l = text.to_lowercase();
        self.waiting > 0
            && self.centre.is_none()
            && (key == Some("command.unknown.command")
                || l.contains("unknown or incomplete")
                || l.contains("unknown command"))
    }
}

pub fn draw(r: &Registry, s: &State, dim: &str, player: [f64; 3], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let Some(g) = s.grid.as_ref().filter(|g| g.dim == dim) else { return };
    let colour = |c: Cell| match c {
        Cell::Yours => Some(r.color(ID, "yours")),
        Cell::Trusted => Some(r.color(ID, "trusted")),
        Cell::Others => Some(r.color(ID, "others")),
        Cell::Here | Cell::Free => None,
    };
    let h = f64::from(r.int(ID, "height") as i32);
    let (y0, y1) = ((player[1] - h).floor(), (player[1] + h).ceil());
    let fill = r.bool(ID, "fill");
    let at = |i: usize, j: usize| g.cells.get(j).and_then(|row| row.get(i)).copied();
    // Where the land changes hands: the chunk on one side is claimed and the other is not the same
    // (the chunk the player stood in, and what lies past the map, are not told).
    let differs = |a: Cell, b: Option<Cell>| match b {
        None | Some(Cell::Here) => false,
        Some(b) => a != b,
    };
    for j in 0..SIDE {
        for i in 0..SIDE {
            let Some(cell) = at(i, j) else { continue };
            let Some(c) = colour(cell) else { continue };
            let (x, z) =
                (f64::from((g.centre.0 - RADIUS + i as i32) * 16), f64::from((g.centre.1 - RADIUS + j as i32) * 16));
            // (neighbour, the wall's ends)
            let sides = [
                (i.checked_sub(1).and_then(|k| at(k, j)), [x, z], [x, z + 16.0]),
                (at(i + 1, j), [x + 16.0, z], [x + 16.0, z + 16.0]),
                (j.checked_sub(1).and_then(|k| at(i, k)), [x, z], [x + 16.0, z]),
                (at(i, j + 1), [x, z + 16.0], [x + 16.0, z + 16.0]),
            ];
            for (neighbour, a, b) in sides {
                if !differs(cell, neighbour) {
                    continue;
                }
                if fill {
                    scene.add(
                        Shape::Quad {
                            corners: [[a[0], y0, a[1]], [b[0], y0, b[1]], [b[0], y1, b[1]], [a[0], y1, a[1]]],
                            color: argb(c, Some(40)),
                        },
                        true,
                    );
                }
                let mut y = y0;
                while y <= y1 {
                    scene.add(
                        Shape::Line {
                            from: [a[0], y, a[1]],
                            to: [b[0], y, b[1]],
                            color: argb(c, Some(140)),
                            width: 1.0,
                        },
                        true,
                    );
                    y += 4.0;
                }
                for p in [a, b] {
                    scene.add(
                        Shape::Line {
                            from: [p[0], y0, p[1]],
                            to: [p[0], y1, p[1]],
                            color: argb(c, Some(200)),
                            width: 1.5,
                        },
                        true,
                    );
                }
            }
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

    #[test]
    fn the_answer_is_collected_and_hidden() {
        let mut s = State::default();
        assert!(s.due("minecraft:overworld", (3, -2), 20));
        assert!(!s.feed("-----------"), "not the map without its title");
        assert!(!s.feed("Your claims: 37 chunks in 2 areas (may hold 45)."));
        assert!(s.feed("Claims around chunk 4 -2, north up (O you, # yours, + trusts you, X someone else's, - free):"));
        for _ in 0..SIDE {
            assert!(s.feed("-----O#+X--"));
        }
        let g = s.grid.as_ref().unwrap();
        assert_eq!(g.centre, (4, -2), "the server's chunk, not the one asked from");
        assert_eq!(g.cells.len(), SIDE);
        assert!(!s.feed("-----O#+X--"), "no longer asking");
        assert!(!s.feed("hello"));
    }

    #[test]
    fn it_asks_again_after_a_while_or_in_a_new_chunk() {
        let mut s = State::default();
        assert!(s.due("d", (0, 0), 20));
        for _ in 0..WAIT {
            assert!(!s.due("d", (0, 0), 20));
        }
        s.waiting = 0;
        for _ in 0..100 {
            assert!(!s.due("d", (0, 0), 20));
        }
        assert!(s.due("d", (1, 0), 20), "a new chunk asks once two seconds are past");
    }

    #[test]
    fn a_server_without_the_command_is_told() {
        let mut s = State::default();
        s.due("d", (0, 0), 20);
        assert!(s.unknown("Неизвестная команда", Some("command.unknown.command")));
        assert!(!s.unknown("hello", None));
    }

    #[test]
    fn walls_stand_where_the_land_changes_hands() {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let mut cells = vec![vec![Cell::Free; SIDE]; SIDE];
        cells[0][0] = Cell::Others;
        let s = State { grid: Some(Grid { dim: "d".into(), centre: (0, 0), cells }), ..State::default() };
        let mut scene = Scene::default();
        draw(&r, &s, "d", [0.0, 64.0, 0.0], &mut scene);
        assert!(!scene.shapes.is_empty());
        let mut none = Scene::default();
        draw(&r, &s, "other", [0.0, 64.0, 0.0], &mut none);
        assert!(none.shapes.is_empty());
    }
}
