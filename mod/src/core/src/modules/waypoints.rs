//! Waypoints: named points per world or server, a beam and a label with the distance over each,
//! a point left where the player died, `.wp` to add, remove, show, hide and list them.
//!
//! Options: death points kept (max death waypoints), the Overworld's points shown in the Nether
//! at an eighth and the other way round, labels with the distance, a range they are drawn within.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene, Shape, argb},
    setting::Setting,
    world::View,
};

pub const ID: &str = "waypoints";

pub fn info() -> Info {
    Info::new(ID, "Waypoints", Category::Render, "Named points with a beam and the distance; .wp to manage them.")
        .safe()
        .on()
        .setting(Setting::bool("beams", "Beams", true))
        .setting(Setting::bool("labels", "Labels", true).help("The name and the distance over each point."))
        .setting(Setting::float("range", "Range", 10000.0, 64.0, 100000.0, 64.0).unit(" m"))
        .setting(
            Setting::bool("other", "Other dimension", true)
                .help("Overworld points in the Nether at an eighth, and back."),
        )
        .setting(Setting::int("deaths", "Death points", 3, 0, 10).help("Points left where you died; the oldest go."))
        .setting(Setting::color("color", "Colour", 0x40c8ffff).help("For new points."))
}

/// The prefix of the points left on dying.
pub const DEATH: &str = "death";

#[derive(Clone, Debug, PartialEq)]
pub struct Waypoint {
    pub name: String,
    pub pos: [i32; 3],
    /// `minecraft:overworld`...
    pub dim: String,
    /// RGBA.
    pub color: u32,
    pub shown: bool,
}

/// One world's points, and whether they changed since they were saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub points: Vec<Waypoint>,
    pub dirty: bool,
}

/// What the game keeps: the world the book is of (its file) and the book.
#[derive(Default)]
pub struct State {
    pub world: Option<String>,
    pub book: Book,
    /// The player was dead last tick.
    pub was_dead: bool,
}

/// Where the player is, for the commands.
pub struct Here<'a> {
    pub pos: [i32; 3],
    pub dim: &'a str,
}

const HEADER: &str = "# mors-waypoints 1";

impl Book {
    /// `name\tx\ty\tz\tdim\tRRGGBBAA\tshown` lines.
    pub fn parse(text: &str) -> Book {
        let points = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let [name, x, y, z, dim, color, shown] = f.as_slice() else { return None };
                Some(Waypoint {
                    name: (*name).to_owned(),
                    pos: [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?],
                    dim: (*dim).to_owned(),
                    color: u32::from_str_radix(color, 16).ok()?,
                    shown: *shown != "0",
                })
            })
            .collect();
        Book { points, dirty: false }
    }

    pub fn format(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for w in &self.points {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{:08x}\t{}\n",
                w.name,
                w.pos[0],
                w.pos[1],
                w.pos[2],
                w.dim,
                w.color,
                u8::from(w.shown)
            ));
        }
        out
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.points.iter().position(|w| w.name.eq_ignore_ascii_case(name))
    }

    /// A death point where the player died; only the newest `keep` stay.
    /// `color`: RGBA (the game passes red).
    pub fn died(&mut self, pos: [i32; 3], dim: &str, keep: usize, color: u32) {
        let n = (1..).find(|n| self.find(&format!("{DEATH}{n}")).is_none()).unwrap_or(1);
        if keep > 0 {
            self.points.push(Waypoint { name: format!("{DEATH}{n}"), pos, dim: dim.to_owned(), color, shown: true });
        }
        let deaths: Vec<usize> = (0..self.points.len()).filter(|&i| self.points[i].name.starts_with(DEATH)).collect();
        let extra = deaths.len().saturating_sub(keep);
        for &i in deaths[..extra].iter().rev() {
            self.points.remove(i);
        }
        self.dirty = true;
    }

    /// `.wp ...` (`rest` without `wp`); the lines to show.
    pub fn command(&mut self, rest: &[&str], here: &Here<'_>, color: u32) -> Result<Vec<String>, String> {
        let verb = rest.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "list".into());
        let name = rest.get(1).copied();
        match verb.as_str() {
            "add" | "set" => {
                let name = name.ok_or_else(|| crate::lang::tr("Use .wp add <name> [x y z]").into_owned())?;
                if name.contains('\t') {
                    return Err(crate::lang::tr("A name without tabs.").into_owned());
                }
                let pos = match &rest[2..] {
                    [] => here.pos,
                    [x, y, z] => [num(x)?, num(y)?, num(z)?],
                    [x, z] => [num(x)?, here.pos[1], num(z)?],
                    _ => return Err(crate::lang::tr("Use .wp add <name> [x y z]").into_owned()),
                };
                let w = Waypoint { name: name.to_owned(), pos, dim: here.dim.to_owned(), color, shown: true };
                let moved = match self.find(name) {
                    Some(i) => {
                        self.points[i] = w;
                        true
                    }
                    None => {
                        self.points.push(w);
                        false
                    }
                };
                self.dirty = true;
                Ok(vec![crate::lang::trf(
                    if moved { "Moved {name} at {x} {y} {z}." } else { "Added {name} at {x} {y} {z}." },
                    &[
                        ("name", name),
                        ("x", &pos[0].to_string()),
                        ("y", &pos[1].to_string()),
                        ("z", &pos[2].to_string()),
                    ],
                )])
            }
            "remove" | "del" | "delete" | "rm" => {
                let name =
                    name.ok_or_else(|| crate::lang::trf("Use {usage}", &[("usage", ".wp remove <name|deaths|all>")]))?;
                let before = self.points.len();
                match name {
                    "all" => self.points.clear(),
                    "deaths" => self.points.retain(|w| !w.name.starts_with(DEATH)),
                    _ => {
                        let i =
                            self.find(name).ok_or_else(|| crate::lang::trf("No point {name}.", &[("name", name)]))?;
                        self.points.remove(i);
                    }
                }
                self.dirty = true;
                Ok(vec![crate::lang::trf("Removed {n}.", &[("n", &(before - self.points.len()).to_string())])])
            }
            "show" | "hide" => {
                let name =
                    name.ok_or_else(|| crate::lang::trf("Use {usage}", &[("usage", ".wp show|hide <name|all>")]))?;
                let shown = verb == "show";
                if name == "all" {
                    self.points.iter_mut().for_each(|w| w.shown = shown);
                } else {
                    let i = self.find(name).ok_or_else(|| crate::lang::trf("No point {name}.", &[("name", name)]))?;
                    self.points[i].shown = shown;
                }
                self.dirty = true;
                Ok(vec![crate::lang::trf(if shown { "{name} shown." } else { "{name} hidden." }, &[("name", name)])])
            }
            "list" | "l" => {
                if self.points.is_empty() {
                    return Ok(vec![crate::lang::tr("No points here. .wp add <name> [x y z]").into_owned()]);
                }
                Ok(self
                    .points
                    .iter()
                    .map(|w| {
                        let d = if w.dim == here.dim {
                            crate::lang::trf("{d} m", &[("d", &distance(here.pos, w.pos).round().to_string())])
                        } else {
                            short(&w.dim).to_owned()
                        };
                        format!(
                            "{}{}  {} {} {}  ({d})",
                            w.name,
                            if w.shown { String::new() } else { format!(" ({})", crate::lang::tr("hidden")) },
                            w.pos[0],
                            w.pos[1],
                            w.pos[2]
                        )
                    })
                    .collect())
            }
            _ => Err(crate::lang::trf("Use {usage}", &[("usage", ".wp add|remove|show|hide|list")])),
        }
    }
}

fn num(s: &str) -> Result<i32, String> {
    s.parse::<f64>().map(|v| v.floor() as i32).map_err(|_| crate::lang::trf("{s} is not a number.", &[("s", s)]))
}

fn short(dim: &str) -> &str {
    dim.strip_prefix("minecraft:").unwrap_or(dim)
}

fn distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// Where a point of `from` stands in `to`: the same place, an eighth or eight times it between
/// the Overworld and the Nether, none otherwise.
pub fn placed(w: &Waypoint, to: &str, other: bool) -> Option<[f64; 3]> {
    let p = w.pos.map(f64::from);
    let centre = [p[0] + 0.5, p[1], p[2] + 0.5];
    if w.dim == to {
        return Some(centre);
    }
    if !other {
        return None;
    }
    let scale = match (w.dim.as_str(), to) {
        ("minecraft:overworld", "minecraft:the_nether") => 1.0 / 8.0,
        ("minecraft:the_nether", "minecraft:overworld") => 8.0,
        _ => return None,
    };
    Some([p[0] * scale + 0.5, p[1], p[2] * scale + 0.5])
}

/// The beams and labels of `book`'s shown points in `dim`.
pub fn draw(r: &Registry, book: &Book, dim: &str, view: &View, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let range = r.float(ID, "range");
    let (beams, labels, other) = (r.bool(ID, "beams"), r.bool(ID, "labels"), r.bool(ID, "other"));
    for w in book.points.iter().filter(|w| w.shown) {
        let Some(at) = placed(w, dim, other) else { continue };
        let d = (0..3).map(|i| (at[i] - view.camera[i]).powi(2)).sum::<f64>().sqrt();
        if d > range {
            continue;
        }
        let elsewhere = w.dim != dim;
        let alpha = if elsewhere { 0x60 } else { 0xb0 };
        if beams {
            scene.add(
                Shape::Beam { base: [at[0], at[1], at[2]], height: 256.0, color: argb(w.color, Some(alpha)) },
                true,
            );
        }
        if labels {
            // Far points are labelled a little ahead of the camera, toward them, so the label stays.
            let toward = if d > 64.0 {
                let k = 64.0 / d;
                std::array::from_fn(|i| view.camera[i] + (at[i] + if i == 1 { 1.5 } else { 0.0 } - view.camera[i]) * k)
            } else {
                [at[0], at[1] + 1.5, at[2]]
            };
            let name = if elsewhere { format!("{} ({})", w.name, short(&w.dim)) } else { w.name.clone() };
            scene.labels.push(Label {
                at: toward,
                lines: vec![(format!("{name} "), argb(w.color, Some(0xff))), (format!("{} m", d.round()), 0xffb8bccb)],
                background: true,
                scale: 1.0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Here<'static> = Here { pos: [10, 64, -5], dim: "minecraft:overworld" };

    #[test]
    fn commands_and_the_file() {
        let mut b = Book::default();
        assert!(b.command(&["add", "base"], &HOME, 0x40c8ffff).unwrap()[0].starts_with("Added base"));
        b.command(&["add", "farm", "100", "70", "200"], &HOME, 0x40c8ffff).unwrap();
        b.command(&["add", "BASE", "1", "2"], &HOME, 0x40c8ffff).unwrap();
        assert_eq!(b.points.len(), 2, "a name is replaced, not doubled");
        assert_eq!(b.points[0].pos, [1, 64, 2]);
        b.command(&["hide", "farm"], &HOME, 0).unwrap();
        let again = Book::parse(&b.format());
        assert_eq!(again.points, b.points);
        assert!(b.command(&["remove", "nope"], &HOME, 0).is_err());
        b.command(&["remove", "farm"], &HOME, 0).unwrap();
        assert_eq!(b.points.len(), 1);
    }

    #[test]
    fn deaths_keep_the_newest() {
        let mut b = Book::default();
        for i in 0..4 {
            b.died([i, 0, 0], "minecraft:overworld", 3, 0);
        }
        let names: Vec<&str> = b.points.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names.len(), 3);
        assert_eq!(b.points[0].pos, [1, 0, 0], "the oldest went");
        b.died([9, 9, 9], "minecraft:overworld", 0, 0);
        assert!(b.points.is_empty());
    }

    #[test]
    fn other_dimension() {
        let w = Waypoint {
            name: "x".into(),
            pos: [800, 70, -160],
            dim: "minecraft:overworld".into(),
            color: 0,
            shown: true,
        };
        assert_eq!(placed(&w, "minecraft:the_nether", true), Some([100.5, 70.0, -19.5]));
        assert_eq!(placed(&w, "minecraft:the_nether", false), None);
        assert_eq!(placed(&w, "minecraft:the_end", true), None);
    }
}
