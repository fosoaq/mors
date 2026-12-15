//! The HUD as components the player places: what each shows, where it stands (anchored to the
//! nearest third of the screen, so it keeps to its edge when the window changes), how large its
//! text is, and the editor that moves, adds and removes them, over the open chat or on its own.
//!
//! Everything is in the kit's design pixels.

mod content;
mod editor;
#[cfg(test)]
mod tests;

pub use editor::{Editor, Mode};

use crate::{
    kit::{Ctx, Draw, Rect},
    registry::NoticeKind,
};

/// Between a component and the screen's edge.
const MARGIN: f32 = 8.0;
pub const DEFAULT_SIZE: u8 = 14;
/// The text sizes to choose from.
pub const SIZES: std::ops::RangeInclusive<u8> = 10..=32;

/// The kinds of component, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Watermark,
    ModuleList,
    Notices,
    Coords,
    Fps,
    Ping,
    Speed,
    Facing,
    Clock,
    Radar,
    Potions,
    Armor,
    Durability,
    Totems,
    Server,
    Tps,
    Keystrokes,
    Target,
    Inventory,
    Lag,
}

impl Kind {
    pub const ALL: [Kind; 20] =
        [Kind::Watermark, Kind::ModuleList, Kind::Notices, Kind::Coords, Kind::Fps, Kind::Ping, Kind::Speed, Kind::Facing, Kind::Clock, Kind::Radar, Kind::Potions, Kind::Armor, Kind::Durability, Kind::Totems, Kind::Server, Kind::Tps, Kind::Keystrokes, Kind::Target, Kind::Inventory, Kind::Lag];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Watermark => "watermark",
            Kind::ModuleList => "modules",
            Kind::Notices => "notices",
            Kind::Coords => "coords",
            Kind::Fps => "fps",
            Kind::Ping => "ping",
            Kind::Speed => "speed",
            Kind::Facing => "facing",
            Kind::Clock => "clock",
            Kind::Radar => "radar",
            Kind::Potions => "potions",
            Kind::Armor => "armor",
            Kind::Durability => "durability",
            Kind::Totems => "totems",
            Kind::Server => "server",
            Kind::Tps => "tps",
            Kind::Keystrokes => "keystrokes",
            Kind::Target => "target",
            Kind::Inventory => "inventory",
            Kind::Lag => "lag",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Watermark => "Watermark",
            Kind::ModuleList => "Module list",
            Kind::Notices => "Notices",
            Kind::Coords => "Coordinates",
            Kind::Fps => "FPS",
            Kind::Ping => "Ping",
            Kind::Speed => "Speed",
            Kind::Facing => "Facing",
            Kind::Clock => "Clock",
            Kind::Radar => "Radar",
            Kind::Potions => "Potions",
            Kind::Armor => "Armor",
            Kind::Durability => "Held durability",
            Kind::Totems => "Totems",
            Kind::Server => "Server",
            Kind::Tps => "TPS",
            Kind::Keystrokes => "Keystrokes",
            Kind::Target => "Target info",
            Kind::Inventory => "Inventory",
            Kind::Lag => "Lag notifier",
        }
    }

    /// Whether its plate is there until the player says otherwise: what is more than a line of
    /// text needs one to be read.
    fn backed(self) -> bool {
        matches!(self, Kind::ModuleList | Kind::Notices | Kind::Radar | Kind::Keystrokes | Kind::Target | Kind::Inventory)
    }

    fn of(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// One component on the screen: where it is kept from its anchor. `ax`/`ay` are 0, 0.5 or 1 (left,
/// centre, right; top, middle, bottom): `x = ax * (screen_w - w) + dx`. There is one of a kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub kind: Kind,
    pub ax: f32,
    pub ay: f32,
    pub dx: f32,
    pub dy: f32,
    /// Its text's; everything else in it grows along.
    pub size: u8,
    pub background: bool,
}

impl Placed {
    pub fn new(kind: Kind, [ax, ay]: [f32; 2], [dx, dy]: [f32; 2]) -> Placed {
        Placed { kind, ax, ay, dx, dy, size: DEFAULT_SIZE, background: kind.backed() }
    }

    fn at(&self, screen: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        [self.ax * (screen[0] - size[0]) + self.dx, self.ay * (screen[1] - size[1]) + self.dy]
    }

    /// Kept to the third of the screen its centre is in, wherever it was put.
    fn put(&mut self, at: [f32; 2], screen: [f32; 2], size: [f32; 2]) {
        let third = |c: f32, s: f32| if c < s / 3.0 { 0.0 } else if c > s * 2.0 / 3.0 { 1.0 } else { 0.5 };
        self.ax = third(at[0] + size[0] / 2.0, screen[0]);
        self.ay = third(at[1] + size[1] / 2.0, screen[1]);
        self.dx = at[0] - self.ax * (screen[0] - size[0]);
        self.dy = at[1] - self.ay * (screen[1] - size[1]);
    }

    /// Whether it stands in the screen's right half: its lines keep to that side.
    fn right(&self) -> bool {
        self.ax > 0.5 || self.ax == 0.5 && self.dx > 0.0
    }
}

/// Who the target info shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub name: String,
    pub health: f32,
    /// A player's name or UUID, for the face; none for a mob.
    pub face: Option<String>,
}

/// What the components show this frame, read by the game side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub version: &'static str,
    /// The names of the modules that are on.
    pub modules: Vec<&'static str>,
    /// Text, kind and opacity (0..1).
    pub notices: Vec<(String, NoticeKind, f32)>,
    pub fps: u32,
    /// Milliseconds; none only without a connection (a world of one's own is one too).
    pub ping: Option<u32>,
    pub pos: Option<[f64; 3]>,
    /// `minecraft:the_nether`...
    pub dim: String,
    /// Blocks a second, across the ground.
    pub speed: f64,
    /// Degrees, the game's (0 south, 90 west).
    pub yaw: f32,
    /// `HH:MM`.
    pub clock: String,
    /// Radar: the others around, relative to the view (x right, y ahead, blocks) and their kind
    /// (0 player, 1 hostile, 2 other).
    pub radar: Vec<([f32; 2], u8)>,
    /// Active effects: name, seconds left (none: infinite), level.
    pub potions: Vec<(String, Option<u32>, u32)>,
    /// Armor head to feet: item and durability left (none: no wear).
    pub armor: Vec<(String, Option<f32>)>,
    /// The held item and its durability left in uses.
    pub held: Option<(String, Option<u32>)>,
    pub totems: u32,
    pub server: Option<String>,
    /// The server's ticks a second, as its time updates come.
    pub tps: Option<f32>,
    /// Held now: forward, left, back, right, jump, attack, use.
    pub keys: [bool; 7],
    /// Who is fought or looked at.
    pub target: Option<Target>,
    /// The inventory's slots 9..36: how many each holds (none: empty).
    pub bag: Vec<Option<u32>>,
    /// Seconds the server has said nothing, once that is long.
    pub lag: Option<f32>,
}

/// A component as it is this frame: its index in [`Layout::placed`], its place on the screen and its
/// draws (none when it has nothing to show now).
pub type Drawn = (usize, Rect, Vec<Draw>);

/// The components placed, saved in the data folder (`hud.txt`).
#[derive(Debug)]
pub struct Layout {
    pub placed: Vec<Placed>,
    widths: content::Widths,
}

impl Clone for Layout {
    fn clone(&self) -> Self {
        Layout::new(self.placed.clone())
    }
}

impl PartialEq for Layout {
    fn eq(&self, other: &Self) -> bool {
        self.placed == other.placed
    }
}

impl Default for Layout {
    /// The watermark top left, the module list top right, notices bottom right.
    fn default() -> Self {
        Layout::new(vec![
            Placed::new(Kind::Watermark, [0.0, 0.0], [MARGIN, MARGIN]),
            Placed::new(Kind::ModuleList, [1.0, 0.0], [-MARGIN, MARGIN]),
            Placed::new(Kind::Notices, [1.0, 1.0], [-MARGIN, -MARGIN]),
        ])
    }
}

impl Layout {
    pub fn new(placed: Vec<Placed>) -> Layout {
        Layout { placed, widths: content::Widths::default() }
    }

    fn of(&mut self, kind: Kind) -> Option<&mut Placed> {
        self.placed.iter_mut().find(|p| p.kind == kind)
    }

    pub fn save(&self) -> String {
        let mut out = String::from("# mors-hud 2\n");
        if self.placed.is_empty() {
            out.push_str("# empty\n");
        }
        for p in &self.placed {
            out.push_str(&format!("{} {} {} {} {} {} {}\n", p.kind.id(), p.ax, p.ay, p.dx.round(), p.dy.round(), p.size, if p.background { "on" } else { "off" }));
        }
        out
    }

    /// The layout from its file; the default when it says nothing usable. The first version's
    /// places were in the game's GUI pixels, two design pixels each at the usual scale, and it
    /// knew no sizes.
    pub fn load(text: &str) -> Layout {
        let version = text.lines().find_map(|l| l.strip_prefix("# mors-hud ")?.trim().parse::<u32>().ok()).unwrap_or(1);
        let unit = if version < 2 { 2.0 } else { 1.0 };
        let mut placed: Vec<Placed> = Vec::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(kind) = words.next().and_then(Kind::of) else { continue };
            let mut number = || words.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
            let (Some(ax), Some(ay), Some(dx), Some(dy)) = (number(), number(), number(), number()) else { continue };
            if placed.iter().any(|p| p.kind == kind) {
                continue;
            }
            let anchor = |a: f32| (a.clamp(0.0, 1.0) * 2.0).round() / 2.0;
            let mut p = Placed::new(kind, [anchor(ax), anchor(ay)], [dx * unit, dy * unit]);
            if version >= 2 {
                if let Some(size) = words.next().and_then(|w| w.parse::<u8>().ok()) {
                    p.size = size.clamp(*SIZES.start(), *SIZES.end());
                }
                match words.next() {
                    Some("on") => p.background = true,
                    Some("off") => p.background = false,
                    _ => {}
                }
            }
            placed.push(p);
        }
        if placed.is_empty() && !text.lines().any(|l| l.trim() == "# empty") {
            return Layout::default();
        }
        Layout::new(placed)
    }

    /// Every component laid out on the screen, on whole pixels.
    pub fn frame(&self, facts: &Facts, cx: &Ctx) -> Vec<Drawn> {
        self.widths.check(cx);
        self.placed
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let (size, draws) = content::content(p, facts, cx, &self.widths);
                let at = p.at(cx.size, size);
                let [x, y] = [0, 1].map(|i| at[i].clamp(0.0, (cx.size[i] - size[i]).max(0.0)).round());
                (n, [x, y, size[0], size[1]], draws.into_iter().map(|d| d.moved([x, y])).collect())
            })
            .collect()
    }
}
