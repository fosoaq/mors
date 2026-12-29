//! The HUD as elements the player places: what each shows, where it stands (anchored to the
//! nearest third of the screen, so it keeps to its edge when the window changes), how large its
//! text is, and the editor that moves, joins, adds and removes them, over the open chat or on its
//! own.
//!
//! An element is one component, or several small ones ("fields": FPS, ping, name...) joined in
//! one panel, side by side or one under another. Dropping one field on another joins them;
//! dragging one out of a panel parts them.
//!
//! Everything is in the kit's design pixels.

mod content;
mod editor;
#[cfg(test)]
mod tests;

pub use editor::{Editor, Mode};

use crate::{
    kit::{Ctx, Draw, Rect, Spring},
    registry::NoticeKind,
};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
};

/// Between an element and the screen's edge.
pub const MARGIN: f32 = 10.0;
/// Between two elements snapped side by side.
pub const GAP: f32 = 6.0;
pub const DEFAULT_SIZE: u8 = 16;
/// The text sizes to choose from.
pub const SIZES: std::ops::RangeInclusive<u8> = 10..=32;

/// The kinds of component, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Watermark,
    Fps,
    Ping,
    Name,
    Server,
    Coords,
    Speed,
    Facing,
    Rotation,
    Biome,
    Weather,
    Clock,
    WorldTime,
    Session,
    Tps,
    Players,
    Brand,
    GameMode,
    Cps,
    Durability,
    Totems,
    Counter,
    LookingAt,
    Breaking,
    Lag,
    Music,
    Memory,
    ModuleList,
    Notices,
    Vanished,
    Radar,
    Compass,
    Potions,
    Armor,
    Keystrokes,
    Target,
    Inventory,
    FpsGraph,
    StealthTunnel,
}

/// One setting of a component or of an element: the key it is saved under, its words, and its
/// values as saved and as shown. The first value is the default and is not saved.
#[derive(Debug, PartialEq)]
pub struct Choice {
    pub key: &'static str,
    pub label: &'static str,
    pub values: &'static [(&'static str, &'static str)],
}

const ON_OFF: &[(&str, &str)] = &[("on", "On"), ("off", "Off")];
const OFF_ON: &[(&str, &str)] = &[("off", "Off"), ("on", "On")];

pub const COLOR: Choice = Choice {
    key: "color",
    label: "Text colour",
    values: &[("white", "White"), ("accent", "Accent"), ("rainbow", "Rainbow")],
};
pub const LABELS: Choice = Choice { key: "labels", label: "Units", values: ON_OFF };
pub const FILL: Choice = Choice {
    key: "fill",
    label: "Fill",
    values: &[("normal", "Normal|fill"), ("solid", "Solid|fill"), ("light", "Light|fill")],
};
pub const BORDER: Choice = Choice { key: "border", label: "Border", values: ON_OFF };
pub const PADDING: Choice = Choice {
    key: "padding",
    label: "Padding",
    values: &[("normal", "Normal|padding"), ("compact", "Compact"), ("roomy", "Roomy")],
};
pub const LAYOUT: Choice = Choice { key: "layout", label: "Layout", values: &[("row", "Row"), ("column", "Column")] };

impl Kind {
    pub const ALL: [Kind; 39] = [
        Kind::Watermark,
        Kind::Fps,
        Kind::Ping,
        Kind::Name,
        Kind::Server,
        Kind::Coords,
        Kind::Speed,
        Kind::Facing,
        Kind::Rotation,
        Kind::Biome,
        Kind::Weather,
        Kind::Clock,
        Kind::WorldTime,
        Kind::Session,
        Kind::Tps,
        Kind::Players,
        Kind::Brand,
        Kind::GameMode,
        Kind::Cps,
        Kind::Durability,
        Kind::Totems,
        Kind::Counter,
        Kind::LookingAt,
        Kind::Breaking,
        Kind::Lag,
        Kind::Music,
        Kind::Memory,
        Kind::ModuleList,
        Kind::Notices,
        Kind::Vanished,
        Kind::Radar,
        Kind::Compass,
        Kind::Potions,
        Kind::Armor,
        Kind::Keystrokes,
        Kind::Target,
        Kind::Inventory,
        Kind::FpsGraph,
        Kind::StealthTunnel,
    ];

    /// The fields of the panel offered first.
    pub const INFO: [Kind; 4] = [Kind::Fps, Kind::Ping, Kind::Name, Kind::Server];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Watermark => "watermark",
            Kind::Fps => "fps",
            Kind::Ping => "ping",
            Kind::Name => "name",
            Kind::Server => "server",
            Kind::Coords => "coords",
            Kind::Speed => "speed",
            Kind::Facing => "facing",
            Kind::Rotation => "rotation",
            Kind::Biome => "biome",
            Kind::Weather => "weather",
            Kind::Clock => "clock",
            Kind::WorldTime => "worldtime",
            Kind::Session => "session",
            Kind::Tps => "tps",
            Kind::Players => "players",
            Kind::Brand => "brand",
            Kind::GameMode => "gamemode",
            Kind::Cps => "cps",
            Kind::Durability => "durability",
            Kind::Totems => "totems",
            Kind::Counter => "counter",
            Kind::LookingAt => "looking",
            Kind::Breaking => "breaking",
            Kind::Lag => "lag",
            Kind::Music => "music",
            Kind::Memory => "memory",
            Kind::ModuleList => "modules",
            Kind::Notices => "notices",
            Kind::Vanished => "vanished",
            Kind::Radar => "radar",
            Kind::Compass => "compass",
            Kind::Potions => "potions",
            Kind::Armor => "armor",
            Kind::Keystrokes => "keystrokes",
            Kind::Target => "target",
            Kind::Inventory => "inventory",
            Kind::FpsGraph => "fpsgraph",
            Kind::StealthTunnel => "stealth_tunnel",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Watermark => "Watermark",
            Kind::Fps => "FPS",
            Kind::Ping => "Ping",
            Kind::Name => "Name",
            Kind::Server => "Server",
            Kind::Coords => "Coordinates",
            Kind::Speed => "Speed",
            Kind::Facing => "Facing",
            Kind::Rotation => "Rotation",
            Kind::Biome => "Biome",
            Kind::Weather => "Weather",
            Kind::Clock => "Clock",
            Kind::WorldTime => "World time",
            Kind::Session => "Play time",
            Kind::Tps => "TPS",
            Kind::Players => "Players online",
            Kind::Brand => "Server brand",
            Kind::GameMode => "Game mode",
            Kind::Cps => "CPS",
            Kind::Durability => "Held durability",
            Kind::Totems => "Totems",
            Kind::Counter => "Item counter",
            Kind::LookingAt => "Looking at",
            Kind::Breaking => "Breaking",
            Kind::Lag => "Lag notifier",
            Kind::Music => "Now playing",
            Kind::Memory => "Memory",
            Kind::ModuleList => "Module list",
            Kind::Notices => "Notices",
            Kind::Vanished => "Vanished players",
            Kind::Radar => "Radar",
            Kind::Compass => "Compass",
            Kind::Potions => "Potions",
            Kind::Armor => "Armor",
            Kind::Keystrokes => "Keystrokes",
            Kind::Target => "Target info",
            Kind::Inventory => "Inventory",
            Kind::FpsGraph => "FPS graph",
            Kind::StealthTunnel => "Stealth Tunnel",
        }
    }

    /// A line of text that can share a panel with others.
    pub fn field(self) -> bool {
        !matches!(
            self,
            Kind::ModuleList
                | Kind::Notices
                | Kind::Vanished
                | Kind::Radar
                | Kind::Compass
                | Kind::Potions
                | Kind::Armor
                | Kind::Keystrokes
                | Kind::Target
                | Kind::Inventory
                | Kind::FpsGraph
                | Kind::StealthTunnel
        )
    }

    /// Its own settings.
    pub fn choices(self) -> &'static [Choice] {
        const fn choice(
            key: &'static str,
            label: &'static str,
            values: &'static [(&'static str, &'static str)],
        ) -> Choice {
            Choice { key, label, values }
        }
        match self {
            Kind::Ping => const { &[choice("ping.colors", "Ping colours", ON_OFF)] },
            Kind::Tps => const { &[choice("tps.colors", "TPS colours", ON_OFF)] },
            Kind::Coords => const { &[choice("coords.other", "Other dimension", ON_OFF)] },
            Kind::Server => const { &[choice("server.port", "Port", ON_OFF)] },
            Kind::Speed => const { &[choice("speed.unit", "Speed in", &[("bps", "Blocks/s"), ("kmh", "km/h")])] },
            Kind::Clock => const { &[choice("clock.hours", "Clock", &[("24", "24 h"), ("12", "12 h")])] },
            Kind::WorldTime => const { &[choice("worldtime.as", "World time", &[("clock", "Clock"), ("day", "Day")])] },
            Kind::Durability => const { &[choice("durability.name", "Item name", ON_OFF)] },
            Kind::Counter => {
                const {
                    &[choice(
                        "counter.item",
                        "Counts",
                        &[
                            ("held", "Held item"),
                            ("golden_apple", "Golden apples"),
                            ("ender_pearl", "Ender pearls"),
                            ("end_crystal", "Crystals"),
                            ("obsidian", "Obsidian"),
                            ("arrow", "Arrows|item"),
                            ("firework_rocket", "Rockets"),
                            ("experience_bottle", "XP bottles"),
                        ],
                    )]
                }
            }
            Kind::LookingAt => const { &[choice("looking.distance", "Distance", ON_OFF)] },
            Kind::ModuleList => {
                const {
                    &[
                        choice("modules.sort", "Order", &[("length", "Length"), ("name", "Name")]),
                        choice("modules.bar", "Accent bar", ON_OFF),
                    ]
                }
            }
            Kind::Radar => const { &[choice("radar.range", "Range", &[("32", "32"), ("64", "64"), ("16", "16")])] },
            Kind::Armor => {
                const { &[choice("armor.wear", "Wear as", &[("percent", "Percent"), ("left", "Uses left")])] }
            }
            Kind::Keystrokes => {
                const {
                    &[
                        choice("keys.space", "Space", ON_OFF),
                        choice("keys.mouse", "Mouse buttons", ON_OFF),
                        choice("keys.cps", "Clicks a second", OFF_ON),
                    ]
                }
            }
            Kind::StealthTunnel => {
                const {
                    &[
                        choice("tunnel.target", "Target & distance", ON_OFF),
                        choice("tunnel.overworld", "Overworld equiv", ON_OFF),
                        choice("tunnel.y", "Locked Y", ON_OFF),
                        choice("tunnel.progress", "Segment & sealed", ON_OFF),
                        choice("tunnel.pick", "Pickaxe durability", ON_OFF),
                        choice("tunnel.shulkers", "Shulker boxes", ON_OFF),
                    ]
                }
            }
            _ => &[],
        }
    }

    fn of(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// One element on the screen: what it shows, and where it is kept from its anchor. `ax`/`ay` are
/// 0, 0.5 or 1 (left, centre, right; top, middle, bottom): `x = ax * (screen_w - w) + dx`. A
/// component is on the screen once.
#[derive(Clone, Debug)]
pub struct Element {
    /// Told apart by this while the game runs; not saved.
    uid: u32,
    /// Never empty; more than one only for fields.
    pub items: Vec<Kind>,
    pub ax: f32,
    pub ay: f32,
    pub dx: f32,
    pub dy: f32,
    /// Its text's; everything else in it grows along.
    pub size: u8,
    pub background: bool,
    /// The settings that are not at their default.
    pub options: Vec<(String, String)>,
}

impl PartialEq for Element {
    fn eq(&self, o: &Self) -> bool {
        (&self.items, self.ax, self.ay, self.dx, self.dy, self.size, self.background, &self.options)
            == (&o.items, o.ax, o.ay, o.dx, o.dy, o.size, o.background, &o.options)
    }
}

impl Element {
    pub fn new(items: impl Into<Vec<Kind>>, [ax, ay]: [f32; 2], [dx, dy]: [f32; 2]) -> Element {
        let items = items.into();
        // The logo stands on its own, without a plate.
        let background = items != [Kind::Watermark];
        Element { uid: 0, items, ax, ay, dx, dy, size: DEFAULT_SIZE, background, options: Vec::new() }
    }

    /// A new one of these where such things stand: the module list in the top right corner,
    /// notices in the bottom right one, the rest at `[dx, dy]` from the screen's middle.
    fn placed_as(items: Vec<Kind>, by: [f32; 2]) -> Element {
        match items[..] {
            [Kind::ModuleList] => Element::new(items, [1.0, 0.0], [0.0, 0.0]),
            [Kind::Notices] => Element::new(items, [1.0, 1.0], [-MARGIN, -MARGIN]),
            [Kind::StealthTunnel] => stealth_tunnel_home(),
            _ => Element::new(items, [0.5, 0.5], by),
        }
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.items.contains(&kind)
    }

    /// Only fields: others can join it.
    pub fn joins(&self) -> bool {
        self.items.iter().all(|k| k.field())
    }

    /// The setting's saved value, or its default.
    pub fn get(&self, choice: &Choice) -> &str {
        self.options.iter().find(|(k, _)| k == choice.key).map_or(choice.values[0].0, |(_, v)| v.as_str())
    }

    fn opt<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.options.iter().find(|(k, _)| k == key).map_or(default, |(_, v)| v.as_str())
    }

    pub fn set(&mut self, choice: &Choice, value: &str) {
        self.options.retain(|(k, _)| k != choice.key);
        if value != choice.values[0].0 && choice.values.iter().any(|(v, _)| *v == value) {
            self.options.push((choice.key.to_owned(), value.to_owned()));
        }
    }

    /// The setting's next value.
    pub fn cycle(&mut self, choice: &Choice) {
        let now = self.get(choice);
        let n = choice.values.iter().position(|(v, _)| *v == now).unwrap_or(0);
        self.set(choice, choice.values[(n + 1) % choice.values.len()].0);
    }

    fn at(&self, screen: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        [self.ax * (screen[0] - size[0]) + self.dx, self.ay * (screen[1] - size[1]) + self.dy]
    }

    /// Kept to the third of the screen its centre is in, wherever it was put.
    fn put(&mut self, at: [f32; 2], screen: [f32; 2], size: [f32; 2]) {
        let third = |c: f32, s: f32| {
            if c < s / 3.0 {
                0.0
            } else if c > s * 2.0 / 3.0 {
                1.0
            } else {
                0.5
            }
        };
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

/// Live Stealth Tunnel status shown by `Kind::StealthTunnel`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TunnelHud {
    pub phase: &'static str,
    /// 0=normal (cyan), 1=sealing/shulker (violet), 2=repair (yellow), 3=paused (red).
    pub tone: u8,
    pub strict: bool,
    pub target: String,
    pub dist: Option<f64>,
    pub in_nether: bool,
    pub locked_y: Option<i32>,
    /// Steps of the stretch dug, and how long it is to be.
    pub segment: (usize, usize),
    /// Blocks dug out and not yet put back.
    pub queued: usize,
    pub sealed: u64,
    pub dug: u64,
    pub tool_dur: Option<(u32, u32)>,
    pub shulkers: usize,
    pub pause_reason: Option<String>,
}

/// What the components show this frame, read by the game side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub version: &'static str,
    /// Turned off by their module's settings: not shown.
    pub hidden: Vec<Kind>,
    /// The names of the modules that are on.
    pub modules: Vec<&'static str>,
    /// Text, kind and opacity (0..1).
    pub notices: Vec<(String, NoticeKind, f32)>,
    pub fps: u32,
    /// Milliseconds; none only without a connection (a world of one's own is one too).
    pub ping: Option<u32>,
    pub name: String,
    pub pos: Option<[f64; 3]>,
    /// `minecraft:the_nether`...
    pub dim: String,
    pub biome: String,
    /// Clear, rain or thunder; none without a sky.
    pub weather: Option<u8>,
    pub game_mode: &'static str,
    /// The world's clock in ticks.
    pub day_time: Option<i64>,
    /// Seconds in this world.
    pub session: u64,
    /// The server's player list.
    pub players: Option<usize>,
    pub brand: Option<String>,
    /// Blocks a second, across the ground.
    pub speed: f64,
    /// Degrees, the game's (0 south, 90 west).
    pub yaw: f32,
    pub pitch: f32,
    /// `HH:MM`.
    pub clock: String,
    /// Radar: the others around, relative to the view (x right, y ahead, blocks) and their kind
    /// (0 player, 1 hostile, 2 other).
    pub radar: Vec<([f32; 2], u8)>,
    /// Active effects: name, seconds left (none: infinite), level.
    pub potions: Vec<(String, Option<u32>, u32)>,
    /// Armor head to feet: item, durability left as a share and in uses (none: no wear).
    pub armor: Vec<(String, Option<(f32, u32)>)>,
    /// The held item and its durability left in uses, and as a share.
    pub held: Option<(String, Option<(f32, u32)>)>,
    /// Localized display name for the held item, when the game's language matches Mors'.
    pub held_name: Option<String>,
    pub totems: u32,
    /// How many of each item the inventory and the off hand hold.
    pub stacks: Vec<(String, u32)>,
    pub server: Option<String>,
    /// The server's ticks a second, as its time updates come.
    pub tps: Option<f32>,
    /// Held now: forward, left, back, right, jump, attack, use.
    pub keys: [bool; 7],
    /// Who is fought or looked at.
    pub target: Option<Target>,
    /// The block the crosshair is on, and how far it is.
    pub looking: Option<(String, f64)>,
    /// The block being broken, and how far along (0..1).
    pub breaking: Option<(String, f32)>,
    /// The inventory's slots 9..36: how many each holds (none: empty).
    pub bag: Vec<Option<u32>>,
    /// Seconds the server has said nothing, once that is long.
    pub lag: Option<f32>,
    /// The track the system's player plays.
    pub music: Option<String>,
    /// The elements are being moved: what is only for that is shown.
    pub editing: bool,
    /// Full HUD editor preview: conditional fields (such as Breaking) render sample values.
    pub preview: bool,
    /// Bytes of memory the game takes.
    pub memory: Option<u64>,
    /// Who is watching out of sight: name, gone from the player list (else a spectator), and for
    /// how many seconds.
    pub vanished: Vec<(String, bool, Option<u64>)>,
    /// Live Stealth Tunnel telemetry when the module is active.
    pub stealth_tunnel: Option<TunnelHud>,
}

/// An element as it is this frame: its place on the screen, where each of its components is in it,
/// and its draws (none when it has nothing to show now).
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub uid: u32,
    pub r: Rect,
    pub chips: Vec<(Kind, Rect)>,
    pub draws: Vec<Draw>,
    /// How wide the place of the dots a panel is moved by is now, at its left.
    pub grip: f32,
}

/// A field in the pointer's hand, inside its panel.
#[derive(Clone, Copy, Debug)]
struct Held {
    uid: u32,
    kind: Kind,
    pointer: [f32; 2],
    /// Where in the field it was taken hold of.
    grab: [f32; 2],
}

/// What moves by itself between frames.
#[derive(Debug, Default)]
struct Motion {
    last: Option<u64>,
    dt: f32,
    /// How far the panels' dots are out, 0 to 1.
    grip: Spring,
    /// Where each field of a panel is, from the panel's corner.
    fields: HashMap<(u32, Kind), [Spring; 2]>,
}

impl Motion {
    fn tick(&mut self, now: u64, editing: bool) {
        let out = f32::from(u8::from(editing));
        match self.last {
            Some(last) => {
                self.dt = now.saturating_sub(last) as f32 / 1000.0;
                self.grip.step(out, 22.0, self.dt);
            }
            None => (self.dt, self.grip) = (0.0, Spring::still(out)),
        }
        self.last = Some(now);
    }
}

/// What is counted over time: clicks and frame rates.
#[derive(Debug, Default)]
struct Stats {
    /// When each mouse button went down, the last second's.
    clicks: [VecDeque<u64>; 2],
    held: [bool; 2],
    /// The frame rate, a sample every quarter second.
    fps: VecDeque<u32>,
    sampled: u64,
}

const SAMPLES: usize = 60;

impl Stats {
    fn take(&mut self, facts: &Facts, now: u64) {
        for i in 0..2 {
            let down = facts.keys[5 + i];
            if down && !self.held[i] {
                self.clicks[i].push_back(now);
            }
            self.held[i] = down;
            while self.clicks[i].front().is_some_and(|at| now.saturating_sub(*at) >= 1000) {
                self.clicks[i].pop_front();
            }
        }
        if now.saturating_sub(self.sampled) >= 250 {
            self.sampled = now;
            self.fps.push_back(facts.fps);
            while self.fps.len() > SAMPLES {
                self.fps.pop_front();
            }
        }
    }
}

/// Where the list of who is watching out of sight stands until it is moved: under the info panel.
fn vanished_home() -> Element {
    Element::new([Kind::Vanished], [0.0, 0.0], [MARGIN, MARGIN + 2.0 * (30.0 + GAP)])
}

/// Where the Stealth Tunnel status card stands until moved: top left under the watermark & info bar.
fn stealth_tunnel_home() -> Element {
    Element::new([Kind::StealthTunnel], [0.0, 0.0], [MARGIN, MARGIN + 2.0 * (30.0 + GAP)])
}

/// The elements placed, saved in the data folder (`hud.txt`).
#[derive(Debug)]
pub struct Layout {
    pub placed: Vec<Element>,
    next: u32,
    widths: content::Widths,
    stats: RefCell<Stats>,
    motion: RefCell<Motion>,
    held: Option<Held>,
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
    /// The watermark top left with the info panel under it, the module list in the top right
    /// corner, notices bottom right.
    fn default() -> Self {
        Layout::new(vec![
            Element::new([Kind::Watermark], [0.0, 0.0], [MARGIN, MARGIN]),
            Element::new(Kind::INFO, [0.0, 0.0], [MARGIN, MARGIN + 30.0 + GAP]),
            Element::new([Kind::ModuleList], [1.0, 0.0], [0.0, 0.0]),
            Element::new([Kind::Notices], [1.0, 1.0], [-MARGIN, -MARGIN]),
            vanished_home(),
            stealth_tunnel_home(),
        ])
    }
}

impl Layout {
    pub fn new(placed: Vec<Element>) -> Layout {
        let mut layout = Layout {
            placed: Vec::new(),
            next: 1,
            widths: content::Widths::default(),
            stats: RefCell::default(),
            motion: RefCell::default(),
            held: None,
        };
        for e in placed {
            layout.add(e);
        }
        layout
    }

    /// Puts an element on the screen, and says what it is told apart by.
    fn add(&mut self, mut e: Element) -> u32 {
        e.uid = self.next;
        self.next += 1;
        self.placed.push(e);
        self.next - 1
    }

    fn get(&mut self, uid: u32) -> Option<&mut Element> {
        self.placed.iter_mut().find(|e| e.uid == uid)
    }

    fn find(&self, uid: u32) -> Option<&Element> {
        self.placed.iter().find(|e| e.uid == uid)
    }

    pub fn shows(&self, kind: Kind) -> bool {
        self.placed.iter().any(|e| e.has(kind))
    }

    pub fn save(&self) -> String {
        let mut out = String::from("# mors-hud 5\n");
        if self.placed.is_empty() {
            out.push_str("# empty\n");
        }
        for e in &self.placed {
            let items: Vec<&str> = e.items.iter().map(|k| k.id()).collect();
            out.push_str(&format!(
                "{} {} {} {} {} {} {}",
                items.join(","),
                e.ax,
                e.ay,
                e.dx.round(),
                e.dy.round(),
                e.size,
                if e.background { "on" } else { "off" }
            ));
            for (key, value) in &e.options {
                out.push_str(&format!(" {key}={value}"));
            }
            out.push('\n');
        }
        out
    }

    /// The layout from its file; the default when it says nothing usable. The first version's
    /// places were in the game's GUI pixels, two design pixels each at the usual scale, and it
    /// knew no sizes; up to the second the text was smaller and had no plate by default; up to the
    /// third the logo had one.
    pub fn load(text: &str) -> Layout {
        let version = text.lines().find_map(|l| l.strip_prefix("# mors-hud ")?.trim().parse::<u32>().ok()).unwrap_or(1);
        let unit = if version < 2 { 2.0 } else { 1.0 };
        let mut layout = Layout::new(Vec::new());
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut words = line.split_whitespace();
            let Some(first) = words.next() else { continue };
            let mut items: Vec<Kind> = Vec::new();
            for kind in first.split(',').filter_map(Kind::of) {
                // Once on the screen, and only fields share a panel.
                if !layout.shows(kind)
                    && !items.contains(&kind)
                    && (items.is_empty() || kind.field() && items[0].field())
                {
                    items.push(kind);
                }
            }
            let mut number = || words.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
            let (Some(ax), Some(ay), Some(dx), Some(dy)) = (number(), number(), number(), number()) else { continue };
            if items.is_empty() {
                continue;
            }
            let anchor = |a: f32| (a.clamp(0.0, 1.0) * 2.0).round() / 2.0;
            let mut e = Element::new(items, [anchor(ax), anchor(ay)], [dx * unit, dy * unit]);
            if version >= 2 {
                if let Some(size) = words.next().and_then(|w| w.parse::<u8>().ok()) {
                    e.size =
                        if version < 3 && size == 14 { DEFAULT_SIZE } else { size.clamp(*SIZES.start(), *SIZES.end()) };
                }
                let background = words.next();
                if version >= 3 {
                    e.background = background != Some("off") && (version >= 4 || e.items != [Kind::Watermark]);
                    for (key, value) in words.filter_map(|w| w.split_once('=')) {
                        let known = [COLOR, LABELS, FILL, BORDER, PADDING, LAYOUT]
                            .iter()
                            .any(|c| c.key == key && c.values.iter().any(|(v, _)| *v == value))
                            || e.items
                                .iter()
                                .flat_map(|k| k.choices())
                                .any(|c| c.key == key && c.values.iter().any(|(v, _)| *v == value));
                        if known && !e.options.iter().any(|(k, _)| k == key) {
                            e.options.push((key.to_owned(), value.to_owned()));
                        }
                    }
                }
            }
            layout.add(e);
        }
        if layout.placed.is_empty() && !text.lines().any(|l| l.trim() == "# empty") {
            return Layout::default();
        }
        // The vanished had a list of their own until now: it moves onto the HUD.
        if version < 4 && !layout.placed.is_empty() && !layout.shows(Kind::Vanished) {
            layout.add(vanished_home());
        }
        // Stealth Tunnel moved from a fixed overlay into the HUD layout in version 5.
        if version < 5 && !layout.placed.is_empty() && !layout.shows(Kind::StealthTunnel) {
            layout.add(stealth_tunnel_home());
        }
        layout
    }

    /// Every element laid out on the screen, on whole pixels.
    pub fn frame(&self, facts: &Facts, cx: &Ctx) -> Vec<Drawn> {
        self.widths.check(cx);
        let mut stats = self.stats.borrow_mut();
        stats.take(facts, cx.now_ms);
        let mut motion = self.motion.borrow_mut();
        motion.tick(cx.now_ms, facts.editing);
        motion.fields.retain(|(uid, kind), _| self.placed.iter().any(|e| e.uid == *uid && e.has(*kind)));
        self.placed
            .iter()
            .filter_map(|e| {
                let items: Vec<Kind> = e.items.iter().copied().filter(|k| !facts.hidden.contains(k)).collect();
                if items.is_empty() {
                    return None;
                }
                let held = self.held.filter(|h| facts.editing && h.uid == e.uid);
                let made = content::content(e, &items, facts, &stats, cx, &self.widths, &mut motion, held);
                let size = made.size;
                let at = e.at(cx.size, size);
                let [x, y] = [0, 1].map(|i| at[i].clamp(0.0, (cx.size[i] - size[i]).max(0.0)).round());
                Some(Drawn {
                    uid: e.uid,
                    r: [x, y, size[0], size[1]],
                    chips: made.chips.into_iter().map(|(k, r)| (k, [r[0] + x, r[1] + y, r[2], r[3]])).collect(),
                    draws: made.draws.into_iter().map(|d| d.moved([x, y])).collect(),
                    grip: made.grip,
                })
            })
            .collect()
    }
}
