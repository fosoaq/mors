//! The HUD as components the player places: what each shows, where it stands (anchored to the
//! nearest third of the screen, so it keeps to its edge when the window changes), and the editor
//! that moves, adds and removes them.
//!
//! The editor's dragging: a component snaps to the screen's centre, its margins and edges, caught
//! within 6 px and let go past 10 px, with thin accent guides where it snapped. It snaps to the
//! other components too (their edges and centres, and flush beside them), Shift drags freely,
//! components are added from a palette and removed with a right click.

use crate::{
    gui::{Argb, Draw, Outcome},
    registry::NoticeKind,
};

/// The kinds of component, in the palette's order.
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

    fn of(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// One component on the screen: where it is kept from its anchor. `ax`/`ay` are 0, 0.5 or 1 (left,
/// centre, right; top, middle, bottom): `x = ax * (screen_w - w) + dx`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub kind: Kind,
    pub ax: f32,
    pub ay: f32,
    pub dx: f32,
    pub dy: f32,
}

impl Placed {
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
    /// Milliseconds; none in single player.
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
    /// Who is fought or looked at: name, health, distance in blocks.
    pub target: Option<(String, f32, f32)>,
    /// The inventory's slots 9..36: how many each holds (none: empty).
    pub bag: Vec<Option<u32>>,
    /// Seconds the server has said nothing, once that is long.
    pub lag: Option<f32>,
}

const LINE: f32 = 10.0;
const MARGIN: f32 = 4.0;
const CAPTURE: f32 = 6.0;
const RELEASE: f32 = 10.0;
/// Flush beside another component.
const BESIDE: f32 = 2.0;

const TEXT: Argb = 0xFFEC_EEF4;
const GRAY: Argb = 0xFFB8_BCCB;
const GOOD: Argb = 0xFF7F_E0A0;
const WARN: Argb = 0xFFFF_C870;
const BAD: Argb = 0xFFFF_6B7A;
const PLATE: Argb = 0x8800_0000;

fn alpha(c: Argb, a: f32) -> Argb {
    ((((c >> 24) as f32) * a.clamp(0.0, 1.0)) as u32) << 24 | (c & 0x00FF_FFFF)
}

fn facing(yaw: f32) -> &'static str {
    const NAMES: [&str; 8] = ["South", "South-west", "West", "North-west", "North", "North-east", "East", "South-east"];
    NAMES[((yaw.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

/// A label and its value on a plate: `FPS 144`.
fn pair(label: &str, value: &str, accent: Argb, measure: &dyn Fn(&str) -> f32) -> ([f32; 2], Vec<Draw>) {
    let lw = measure(label);
    let vw = measure(value);
    let w = lw + 4.0 + vw + 8.0;
    let out = vec![
        Draw::Rect { r: [0.0, 0.0, w, LINE + 2.0], radius: 2.0, color: PLATE },
        Draw::Label { at: [4.0, 2.0], text: label.to_owned(), color: accent, scale: 1.0, shadow: true },
        Draw::Label { at: [4.0 + lw + 4.0, 2.0], text: value.to_owned(), color: TEXT, scale: 1.0, shadow: true },
    ];
    ([w, LINE + 2.0], out)
}

/// An item or effect id as words: `minecraft:diamond_helmet` → `Diamond Helmet`.
fn pretty(id: &str) -> String {
    id.rsplit(':')
        .next()
        .unwrap_or(id)
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Green to red as durability goes.
fn wear(left: f32) -> Argb {
    if left > 0.5 {
        GOOD
    } else if left > 0.2 {
        WARN
    } else {
        BAD
    }
}

/// Lines of text on plates, aligned to the right edge when kept there.
fn lines(rows: &[(String, Argb)], right: bool, measure: &dyn Fn(&str) -> f32) -> ([f32; 2], Vec<Draw>) {
    let widest = rows.iter().map(|(t, _)| measure(t)).fold(30.0f32, f32::max) + 8.0;
    let mut out = Vec::new();
    for (row, (text, color)) in rows.iter().enumerate() {
        let y = row as f32 * LINE;
        let w = measure(text) + 8.0;
        let x = if right { widest - w } else { 0.0 };
        out.push(Draw::Rect { r: [x, y, w, LINE], radius: 0.0, color: PLATE });
        out.push(Draw::Label { at: [x + 4.0, y + 1.0], text: text.clone(), color: *color, scale: 1.0, shadow: true });
    }
    ([widest, (rows.len().max(1) as f32) * LINE], out)
}

/// A component's size and its draws, from its own top left. `right`: kept to the right edge (lists
/// align to it).
pub fn content(kind: Kind, facts: &Facts, accent: u32, right: bool, measure: &dyn Fn(&str) -> f32) -> ([f32; 2], Vec<Draw>) {
    let accent = (accent & 0xff) << 24 | accent >> 8 | 0xFF00_0000;
    match kind {
        Kind::Watermark => {
            // The logo alone (the version is on the title screen): the title screen's logo
            // (Unbounded Bold) as tall as a line of text, tinted, over a soft shadow.
            let h = 8.0;
            let nw = (h / crate::title::LOGO_RATIO).round();
            let out = vec![
                crate::title::picture(crate::title::LOGO_SMALL, [1.0, 1.0, nw, h], 0x6000_0000),
                crate::title::picture(crate::title::LOGO_SMALL, [0.0, 0.0, nw, h], accent),
            ];
            ([nw + 1.0, h + 1.0], out)
        }
        Kind::ModuleList => {
            // Widest first, a plate per name, the accent bar on the outer side.
            let mut names: Vec<(&str, f32)> = facts.modules.iter().map(|n| (*n, measure(n))).collect();
            names.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
            let widest = names.first().map_or(40.0, |n| n.1) + 8.0;
            let mut out = Vec::new();
            for (row, (name, w)) in names.iter().enumerate() {
                let y = row as f32 * LINE;
                let plate = w + 6.0;
                let x = if right { widest - plate } else { 0.0 };
                out.push(Draw::Rect { r: [x, y, plate, LINE], radius: 0.0, color: PLATE });
                let bar = if right { widest - 1.0 } else { 0.0 };
                out.push(Draw::Rect { r: [bar, y, 1.0, LINE], radius: 0.0, color: accent });
                let tx = if right { widest - w - 4.0 } else { 3.0 };
                out.push(Draw::Label { at: [tx, y + 1.0], text: (*name).to_owned(), color: TEXT, scale: 1.0, shadow: true });
            }
            ([widest, (names.len().max(1) as f32) * LINE], out)
        }
        Kind::Notices => {
            let widest = facts.notices.iter().map(|(t, ..)| measure(t)).fold(60.0f32, f32::max) + 13.0;
            let mut out = Vec::new();
            for (row, (text, kind, a)) in facts.notices.iter().enumerate() {
                let color = match kind {
                    NoticeKind::Info => GRAY,
                    NoticeKind::Good => GOOD,
                    NoticeKind::Warn => WARN,
                    NoticeKind::Bad => BAD,
                };
                let y = row as f32 * (LINE + 2.0);
                let mid = y + (LINE + 1.0) / 2.0;
                out.push(Draw::Rect { r: [0.0, y, widest, LINE + 1.0], radius: 2.0, color: alpha(0xAA00_0000, *a) });
                // A Morse sign instead of a bar: a dash for what is quiet (a module off), a dot for the
                // rest, amber for what turned on.
                out.push(match kind {
                    NoticeKind::Info => Draw::Rect { r: [3.0, mid - 0.5, 4.0, 1.0], radius: 0.0, color: alpha(GRAY, *a) },
                    NoticeKind::Good => Draw::Rect { r: [4.0, mid - 1.0, 2.0, 2.0], radius: 0.0, color: alpha(accent, *a) },
                    _ => Draw::Rect { r: [4.0, mid - 1.0, 2.0, 2.0], radius: 0.0, color: alpha(color, *a) },
                });
                out.push(Draw::Label { at: [10.0, y + 1.5], text: text.clone(), color: alpha(color, *a), scale: 1.0, shadow: true });
            }
            ([widest, (facts.notices.len().max(1) as f32) * (LINE + 2.0)], out)
        }
        Kind::Coords => {
            let value = match facts.pos {
                Some(p) => {
                    let here = format!("{:.0} {:.0} {:.0}", p[0].floor(), p[1].floor(), p[2].floor());
                    // The other side of a portal: an eighth or eight times.
                    match facts.dim.as_str() {
                        "minecraft:overworld" => format!("{here}  ({:.0} {:.0})", (p[0] / 8.0).floor(), (p[2] / 8.0).floor()),
                        "minecraft:the_nether" => format!("{here}  ({:.0} {:.0})", (p[0] * 8.0).floor(), (p[2] * 8.0).floor()),
                        _ => here,
                    }
                }
                None => "-".into(),
            };
            pair("XYZ", &value, accent, measure)
        }
        Kind::Fps => pair("FPS", &facts.fps.to_string(), accent, measure),
        Kind::Ping => pair("Ping", &facts.ping.map_or("-".into(), |p| format!("{p} ms")), accent, measure),
        Kind::Speed => pair("Speed", &format!("{:.1} b/s", facts.speed), accent, measure),
        Kind::Facing => pair("Facing", facing(facts.yaw), accent, measure),
        Kind::Clock => pair("Time", &facts.clock, accent, measure),
        Kind::Radar => {
            // A radar: a round plate, you in the middle, ahead up.
            const SIZE: f32 = 64.0;
            const RANGE: f32 = 32.0;
            let half = SIZE / 2.0;
            let mut out = vec![
                Draw::Rect { r: [0.0, 0.0, SIZE, SIZE], radius: half, color: PLATE },
                Draw::Rect { r: [half - 0.5, 4.0, 1.0, SIZE - 8.0], radius: 0.0, color: 0x40FF_FFFF },
                Draw::Rect { r: [4.0, half - 0.5, SIZE - 8.0, 1.0], radius: 0.0, color: 0x40FF_FFFF },
            ];
            for (p, kind) in &facts.radar {
                let (x, y) = (p[0] / RANGE * (half - 3.0), -p[1] / RANGE * (half - 3.0));
                if (x * x + y * y).sqrt() > half - 3.0 {
                    continue;
                }
                let color = match kind {
                    0 => BAD,
                    1 => WARN,
                    _ => GOOD,
                };
                out.push(Draw::Rect { r: [half + x - 1.5, half + y - 1.5, 3.0, 3.0], radius: 1.5, color });
            }
            out.push(Draw::Rect { r: [half - 2.0, half - 2.0, 4.0, 4.0], radius: 2.0, color: accent });
            ([SIZE, SIZE], out)
        }
        Kind::Potions => {
            let rows: Vec<(String, Argb)> = facts
                .potions
                .iter()
                .map(|(name, secs, level)| {
                    let lv = if *level > 1 { format!(" {level}") } else { String::new() };
                    let time = secs.map_or("∞".to_owned(), |s| format!("{}:{:02}", s / 60, s % 60));
                    (format!("{}{lv} {time}", pretty(name)), if secs.is_some_and(|s| s < 10) { WARN } else { TEXT })
                })
                .collect();
            lines(&rows, right, measure)
        }
        Kind::Armor => {
            let rows: Vec<(String, Argb)> = facts
                .armor
                .iter()
                .map(|(item, left)| match left {
                    Some(l) => (format!("{} {:.0}%", pretty(item), l * 100.0), wear(*l)),
                    None => (pretty(item), TEXT),
                })
                .collect();
            lines(&rows, right, measure)
        }
        Kind::Durability => match &facts.held {
            Some((item, Some(left))) => pair(&pretty(item), &left.to_string(), accent, measure),
            Some((item, None)) => pair(&pretty(item), "-", accent, measure),
            None => pair("Hand", "-", accent, measure),
        },
        Kind::Totems => pair("Totems", &facts.totems.to_string(), accent, measure),
        Kind::Server => pair("Server", facts.server.as_deref().unwrap_or("single player"), accent, measure),
        Kind::Tps => pair("TPS", &facts.tps.map_or("-".to_owned(), |t| format!("{t:.1}")), accent, measure),
        Kind::Keystrokes => keystrokes(facts.keys, accent, measure),
        Kind::Target => {
            // Target info: name, distance and a health bar.
            const W: f32 = 110.0;
            let Some((name, health, distance)) = &facts.target else { return ([W, 26.0], Vec::new()) };
            // A mob's most health isn't told: the bar is full at 20, or at what it has if more.
            let share = (health / health.max(20.0)).clamp(0.0, 1.0);
            let out = vec![
                Draw::Rect { r: [0.0, 0.0, W, 26.0], radius: 3.0, color: PLATE },
                Draw::Label { at: [5.0, 4.0], text: name.chars().take(16).collect(), color: TEXT, scale: 1.0, shadow: true },
                Draw::Label { at: [5.0, 14.0], text: format!("{health:.1} HP  {distance:.1} m"), color: GRAY, scale: 1.0, shadow: true },
                Draw::Rect { r: [5.0, 23.0, W - 10.0, 2.0], radius: 0.0, color: 0x40FF_FFFF },
                Draw::Rect { r: [5.0, 23.0, (W - 10.0) * share, 2.0], radius: 0.0, color: wear(share) },
            ];
            ([W, 26.0], out)
        }
        Kind::Inventory => {
            // The inventory: the 27 slots as the inventory screen lays them.
            const CELL: f32 = 18.0;
            let size = [CELL * 9.0 + 4.0, CELL * 3.0 + 4.0];
            let mut out = vec![Draw::Rect { r: [0.0, 0.0, size[0], size[1]], radius: 3.0, color: PLATE }];
            for (i, count) in facts.bag.iter().take(27).enumerate() {
                let Some(count) = count else { continue };
                let at = [2.0 + (i % 9) as f32 * CELL + 1.0, 2.0 + (i / 9) as f32 * CELL + 1.0];
                out.push(Draw::Item { at, slot: 9 + i, scale: 1.0 });
                if *count > 1 {
                    let text = count.to_string();
                    let x = at[0] + 17.0 - measure(&text);
                    out.push(Draw::Label { at: [x, at[1] + 9.0], text, color: TEXT, scale: 1.0, shadow: true });
                }
            }
            (size, out)
        }
        Kind::Lag => match facts.lag {
            Some(secs) => pair("Server silent for", &format!("{secs:.1} s"), BAD, measure),
            None => ([90.0, LINE + 2.0], Vec::new()),
        },
    }
}

/// Keystrokes: W over A S D, space under them, the mouse's two last; a held one in the accent.
fn keystrokes(keys: [bool; 7], accent: u32, measure: &dyn Fn(&str) -> f32) -> ([f32; 2], Vec<Draw>) {
    // (label, key, x, y, width), three keys of 18 across.
    let caps: [(&str, usize, f32, f32, f32); 7] = [
        ("W", 0, 20.0, 0.0, 18.0),
        ("A", 1, 0.0, 20.0, 18.0),
        ("S", 2, 20.0, 20.0, 18.0),
        ("D", 3, 40.0, 20.0, 18.0),
        ("Space", 4, 0.0, 40.0, 58.0),
        ("LMB", 5, 0.0, 60.0, 28.0),
        ("RMB", 6, 30.0, 60.0, 28.0),
    ];
    let mut out = Vec::new();
    for (label, key, x, y, w) in caps {
        let held = keys[key];
        out.push(Draw::Rect { r: [x, y, w, 18.0], radius: 2.0, color: if held { alpha(accent, 0.8) } else { PLATE } });
        out.push(Draw::Label { at: [x + (w - measure(label)) / 2.0, y + 5.0], text: label.to_owned(), color: TEXT, scale: 1.0, shadow: true });
    }
    ([58.0, 78.0], out)
}

/// The components placed, saved in the data folder (`hud.txt`).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub placed: Vec<Placed>,
}

impl Default for Layout {
    /// The watermark top left, the module list top right, notices bottom right.
    fn default() -> Self {
        let at = |kind, ax, ay, dx, dy| Placed { kind, ax, ay, dx, dy };
        Layout {
            placed: vec![
                at(Kind::Watermark, 0.0, 0.0, MARGIN, MARGIN),
                at(Kind::ModuleList, 1.0, 0.0, -MARGIN, MARGIN),
                at(Kind::Notices, 1.0, 1.0, -MARGIN, -MARGIN),
            ],
        }
    }
}

impl Layout {
    pub fn save(&self) -> String {
        let mut out = String::from("# mors-hud 1\n");
        if self.placed.is_empty() {
            out.push_str("# empty\n");
        }
        for p in &self.placed {
            out.push_str(&format!("{} {} {} {} {}\n", p.kind.id(), p.ax, p.ay, p.dx.round(), p.dy.round()));
        }
        out
    }

    /// The layout from its file; the default when it says nothing usable.
    pub fn load(text: &str) -> Layout {
        let placed: Vec<Placed> = text
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                let [id, ax, ay, dx, dy] = f.as_slice() else { return None };
                Some(Placed { kind: Kind::of(id)?, ax: ax.parse().ok()?, ay: ay.parse().ok()?, dx: dx.parse().ok()?, dy: dy.parse().ok()? })
            })
            .collect();
        if placed.is_empty() && !text.lines().any(|l| l.trim() == "# empty") {
            return Layout::default();
        }
        Layout { placed }
    }

    /// Every component's size and draws placed on the screen: `(index, rect, draws)`.
    pub fn frame(&self, facts: &Facts, accent: u32, screen: [f32; 2], measure: &dyn Fn(&str) -> f32) -> Vec<(usize, [f32; 4], Vec<Draw>)> {
        self.placed
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let (size, draws) = content(p.kind, facts, accent, p.ax >= 1.0, measure);
                let [x, y] = p.at(screen, size);
                let [x, y] = [x.clamp(0.0, (screen[0] - size[0]).max(0.0)), y.clamp(0.0, (screen[1] - size[1]).max(0.0))];
                (n, [x, y, size[0], size[1]], draws.into_iter().map(|d| d.moved([x, y])).collect())
            })
            .collect()
    }
}

/// Where a box may snap on one axis: the box's start there, and where the guide is drawn.
fn targets(len: f32, size: f32, others: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut t = vec![
        ((len - size) / 2.0, len / 2.0),
        (MARGIN, MARGIN),
        (len - MARGIN - size, len - MARGIN),
        (0.0, 0.0),
        (len - size, len),
    ];
    for &(start, other) in others {
        let end = start + other;
        t.push((start, start)); // starts aligned
        t.push((end - size, end)); // ends aligned
        t.push((start + other / 2.0 - size / 2.0, start + other / 2.0)); // centres aligned
        t.push((end + BESIDE, end)); // just after it
        t.push((start - size - BESIDE, start)); // just before it
    }
    t
}

/// The snapped start on one axis and its guide, keeping the target held until past `RELEASE`.
fn snap_axis(raw: f32, targets: &[(f32, f32)], held: &mut Option<usize>) -> (f32, Option<f32>) {
    if let Some(h) = *held
        && targets.get(h).is_none_or(|t| (raw - t.0).abs() > RELEASE)
    {
        *held = None;
    }
    if held.is_none() {
        *held = targets
            .iter()
            .enumerate()
            .filter(|(_, t)| (raw - t.0).abs() <= CAPTURE)
            .min_by(|a, b| (raw - a.1 .0).abs().total_cmp(&(raw - b.1 .0).abs()))
            .map(|(i, _)| i);
    }
    match held.and_then(|h| targets.get(h)) {
        Some(&(at, guide)) => (at, Some(guide)),
        None => (raw, None),
    }
}

/// The HUD editor: Mors' screen with every component outlined, dragged with snapping, a palette
/// to add more, a right click to remove one.
#[derive(Default)]
pub struct Editor {
    drag: Option<(usize, [f32; 2])>,
    held: [Option<usize>; 2],
    guides: [Option<f32>; 2],
    /// Last frame's component rects (index into the layout) and palette rows.
    boxes: Vec<(usize, [f32; 4])>,
    palette: Vec<(Kind, [f32; 4])>,
    /// The layout changed: save it.
    pub dirty: bool,
}

const PALETTE_W: f32 = 96.0;

impl Editor {
    /// Draws the editor over the HUD's components (`frame` from [`Layout::frame`]).
    pub fn frame(
        &mut self,
        layout: &Layout,
        drawn: Vec<(usize, [f32; 4], Vec<Draw>)>,
        screen: [f32; 2],
        mouse: [f32; 2],
        accent: u32,
        measure: &dyn Fn(&str) -> f32,
    ) -> Vec<Draw> {
        let accent = (accent & 0xff) << 24 | accent >> 8 | 0xFF00_0000;
        let mut out = vec![Draw::Rect { r: [0.0, 0.0, screen[0], screen[1]], radius: 0.0, color: 0x6000_0000 }];
        self.boxes.clear();
        for (n, r, draws) in drawn {
            let hovered = self.drag.map(|d| d.0) == Some(n) || (self.drag.is_none() && contains(r, mouse));
            out.push(Draw::Rect { r: [r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], radius: 0.0, color: if hovered { 0x30FF_FFFF } else { 0x14FF_FFFF } });
            out.extend(draws);
            outline(&mut out, [r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], if hovered { accent } else { 0x60FF_FFFF });
            self.boxes.push((n, r));
        }
        // Where the dragged one snapped.
        if let Some(x) = self.guides[0] {
            out.push(Draw::Rect { r: [x.min(screen[0] - 1.0), 0.0, 1.0, screen[1]], radius: 0.0, color: alpha(accent, 0.55) });
        }
        if let Some(y) = self.guides[1] {
            out.push(Draw::Rect { r: [0.0, y.min(screen[1] - 1.0), screen[0], 1.0], radius: 0.0, color: alpha(accent, 0.55) });
        }

        // The palette: components not on the screen yet, left middle, in as many columns as
        // the screen's height asks for.
        self.palette.clear();
        let missing: Vec<Kind> = Kind::ALL.into_iter().filter(|k| !layout.placed.iter().any(|p| p.kind == *k)).collect();
        let fit = (((screen[1] - 40.0) / 13.0) as usize).max(1);
        let columns = missing.len().div_ceil(fit).max(1);
        let rows = missing.len().div_ceil(columns).max(1);
        let ph = 18.0 + rows as f32 * 13.0;
        let (px, py) = (6.0, ((screen[1] - ph) / 2.0).max(4.0));
        let pw = PALETTE_W * columns as f32;
        out.push(Draw::Rect { r: [px, py, pw, ph], radius: 4.0, color: 0xEE05_0507 });
        out.push(Draw::Text { at: [px + 6.0, py + 5.0], text: "Add".into(), color: TEXT });
        out.push(Draw::Rect { r: [px, py + 15.0, pw, 1.0], radius: 0.0, color: accent });
        if missing.is_empty() {
            out.push(Draw::Text { at: [px + 6.0, py + 19.0], text: "All are shown".into(), color: GRAY });
        }
        for (k, kind) in missing.into_iter().enumerate() {
            let x = px + (k / rows) as f32 * PALETTE_W;
            let rr = [x, py + 17.0 + (k % rows) as f32 * 13.0, PALETTE_W, 13.0];
            if contains(rr, mouse) {
                out.push(Draw::Rect { r: rr, radius: 0.0, color: 0x18FF_FFFF });
            }
            out.push(Draw::Text { at: [x + 6.0, rr[1] + 2.5], text: format!("+ {}", kind.name()), color: GRAY });
            self.palette.push((kind, rr));
        }
        let hint = "Drag to move (Shift: no snapping), right click to remove, Esc to leave";
        let hw = measure(hint);
        out.push(Draw::Text { at: [(screen[0] - hw) / 2.0, screen[1] - 14.0], text: hint.into(), color: GRAY });
        out
    }

    pub fn press(&mut self, layout: &mut Layout, screen: [f32; 2], p: [f32; 2], button: u8) -> Outcome {
        if let Some(&(kind, _)) = self.palette.iter().find(|(_, r)| contains(*r, p)) {
            // In the middle; the player drags it from there.
            layout.placed.push(Placed { kind, ax: 0.5, ay: 0.5, dx: 0.0, dy: 0.0 });
            self.dirty = true;
            return Outcome { used: true, close: false };
        }
        let _ = screen;
        if let Some(&(n, r)) = self.boxes.iter().rev().find(|(_, r)| contains(*r, p)) {
            match button {
                0 => {
                    self.drag = Some((n, [p[0] - r[0], p[1] - r[1]]));
                    self.held = [None, None];
                }
                1 if n < layout.placed.len() => {
                    layout.placed.remove(n);
                    self.dirty = true;
                }
                _ => {}
            }
        }
        Outcome { used: true, close: false }
    }

    /// The dragged component follows the mouse, snapping unless `free` (Shift held).
    pub fn drag(&mut self, layout: &mut Layout, screen: [f32; 2], p: [f32; 2], free: bool) -> Outcome {
        let Some((n, grab)) = self.drag else { return Outcome::default() };
        let Some(&(_, r)) = self.boxes.iter().find(|(m, _)| *m == n) else { return Outcome::default() };
        let size = [r[2], r[3]];
        let raw = [p[0] - grab[0], p[1] - grab[1]];
        let others: Vec<[f32; 4]> = self.boxes.iter().filter(|(m, _)| *m != n).map(|(_, r)| *r).collect();
        let mut at = raw;
        self.guides = [None, None];
        if !free {
            for axis in 0..2 {
                let o: Vec<(f32, f32)> = others.iter().map(|r| (r[axis], r[axis + 2])).collect();
                let t = targets(screen[axis], size[axis], &o);
                let (v, guide) = snap_axis(raw[axis], &t, &mut self.held[axis]);
                at[axis] = v;
                self.guides[axis] = guide;
            }
        }
        at[0] = at[0].clamp(0.0, (screen[0] - size[0]).max(0.0));
        at[1] = at[1].clamp(0.0, (screen[1] - size[1]).max(0.0));
        if let Some(placed) = layout.placed.get_mut(n) {
            placed.put(at, screen, size);
            self.dirty = true;
        }
        Outcome { used: true, close: false }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn release(&mut self) -> Outcome {
        self.guides = [None, None];
        Outcome { used: self.drag.take().is_some(), close: false }
    }
}

fn contains(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

fn outline(out: &mut Vec<Draw>, [x, y, w, h]: [f32; 4], color: Argb) {
    out.push(Draw::Rect { r: [x, y, w, 1.0], radius: 0.0, color });
    out.push(Draw::Rect { r: [x, y + h - 1.0, w, 1.0], radius: 0.0, color });
    out.push(Draw::Rect { r: [x, y, 1.0, h], radius: 0.0, color });
    out.push(Draw::Rect { r: [x + w - 1.0, y, 1.0, h], radius: 0.0, color });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_icons_keys_and_an_idle_lag_notifier() {
        let measure = |t: &str| t.len() as f32 * 6.0;
        let mut bag = vec![None; 27];
        (bag[0], bag[26]) = (Some(12), Some(1));
        let facts = Facts { bag, keys: [true, false, false, false, false, false, false], ..Facts::default() };
        let (_, draws) = content(Kind::Inventory, &facts, 0x9aa8ffff, false, &measure);
        let slots: Vec<usize> = draws.iter().filter_map(|d| match d { Draw::Item { slot, .. } => Some(*slot), _ => None }).collect();
        assert_eq!(slots, vec![9, 35]);
        // A count is written for stacks only.
        assert!(draws.iter().any(|d| matches!(d, Draw::Label { text, .. } if text == "12")));
        assert!(!draws.iter().any(|d| matches!(d, Draw::Label { text, .. } if text == "1")));
        let (size, draws) = content(Kind::Keystrokes, &facts, 0x9aa8ffff, false, &measure);
        let plates: Vec<Argb> = draws.iter().filter_map(|d| match d { Draw::Rect { color, .. } => Some(*color), _ => None }).collect();
        assert_eq!((size, plates.iter().filter(|&&c| c != PLATE).count()), ([58.0, 78.0], 1));
        assert!(content(Kind::Lag, &facts, 0, false, &measure).1.is_empty());
        assert!(content(Kind::Target, &facts, 0, false, &measure).1.is_empty());
    }


    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    const SCREEN: [f32; 2] = [640.0, 360.0];

    #[test]
    fn anchored_to_its_third_and_saved() {
        let mut p = Placed { kind: Kind::Fps, ax: 0.0, ay: 0.0, dx: 0.0, dy: 0.0 };
        p.put([600.0, 340.0], SCREEN, [30.0, 12.0]);
        assert_eq!((p.ax, p.ay), (1.0, 1.0), "bottom right");
        // A wider window keeps it at the same distance from the right and bottom edges.
        assert_eq!(p.at([1280.0, 720.0], [30.0, 12.0]), [1280.0 - 40.0, 720.0 - 20.0]);
        let layout = Layout { placed: vec![p] };
        assert_eq!(Layout::load(&layout.save()), layout);
        assert_eq!(Layout::load(""), Layout::default());
        assert!(Layout::load(&Layout { placed: vec![] }.save()).placed.is_empty(), "everything removed stays removed");
    }

    #[test]
    fn snaps_holds_and_lets_go() {
        // A 40 px box near the centre of a 640 px screen.
        let t = targets(640.0, 40.0, &[]);
        let mut held = None;
        assert_eq!(snap_axis(296.0, &t, &mut held), (300.0, Some(320.0)), "caught within 6 px");
        assert_eq!(snap_axis(308.0, &t, &mut held).0, 300.0, "held until 10 px away");
        assert_eq!(snap_axis(311.0, &t, &mut held), (311.0, None), "let go past it");
        // Beside another box at 100..160: flush after it, or its left edge.
        let t = targets(640.0, 40.0, &[(100.0, 60.0)]);
        let mut held = None;
        assert_eq!(snap_axis(164.0, &t, &mut held).0, 162.0);
        let mut held = None;
        assert_eq!(snap_axis(97.0, &t, &mut held), (100.0, Some(100.0)));
    }

    #[test]
    fn editor_drags_adds_and_removes() {
        let mut layout = Layout::default();
        let facts = Facts { version: "0.3.1", modules: vec!["Sprint", "ESP"], ..Facts::default() };
        let mut ed = Editor::default();
        let drawn = layout.frame(&facts, 0x9aa8ffff, SCREEN, &measure);
        ed.frame(&layout, drawn, SCREEN, [0.0, 0.0], 0x9aa8ffff, &measure);
        // The watermark, dragged to near the screen's centre, snaps there.
        let (_, r) = ed.boxes[0];
        ed.press(&mut layout, SCREEN, [r[0] + 1.0, r[1] + 1.0], 0);
        let target = [(SCREEN[0] - r[2]) / 2.0 + 3.0 + 1.0, 100.0];
        ed.drag(&mut layout, SCREEN, target, false);
        ed.release();
        let drawn = layout.frame(&facts, 0x9aa8ffff, SCREEN, &measure);
        let wr = drawn[0].1;
        assert!((wr[0] - (SCREEN[0] - wr[2]) / 2.0).abs() < 0.01, "centred: {wr:?}");
        assert!(ed.dirty);
        // Add the clock from the palette, remove the module list with a right click.
        ed.frame(&layout, drawn, SCREEN, [0.0, 0.0], 0x9aa8ffff, &measure);
        let (_, clock) = *ed.palette.iter().find(|(k, _)| *k == Kind::Clock).unwrap();
        ed.press(&mut layout, SCREEN, [clock[0] + 2.0, clock[1] + 2.0], 0);
        assert!(layout.placed.iter().any(|p| p.kind == Kind::Clock));
        let drawn = layout.frame(&facts, 0x9aa8ffff, SCREEN, &measure);
        ed.frame(&layout, drawn, SCREEN, [0.0, 0.0], 0x9aa8ffff, &measure);
        let (_, list) = *ed.boxes.iter().find(|(n, _)| layout.placed[*n].kind == Kind::ModuleList).unwrap();
        ed.press(&mut layout, SCREEN, [list[0] + 1.0, list[1] + 1.0], 1);
        assert!(!layout.placed.iter().any(|p| p.kind == Kind::ModuleList));
    }

    #[test]
    fn content_reads_the_facts() {
        let facts = Facts { pos: Some([800.4, 64.0, -16.2]), dim: "minecraft:overworld".into(), yaw: 90.0, ..Facts::default() };
        let (_, d) = content(Kind::Coords, &facts, 0x9aa8ffff, false, &measure);
        assert!(d.iter().any(|d| matches!(d, Draw::Label { text, .. } if text == "800 64 -17  (100 -3)")), "{d:?}");
        assert_eq!(facing(90.0), "West");
        assert_eq!(facing(-170.0), "North");
    }
}
