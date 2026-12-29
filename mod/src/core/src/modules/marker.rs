//! Marker: boxes and spheres you mark in the world, drawn through walls, for building and
//! digging out (cuboids and spheres, colours, through walls). `.marker box <name> x1 y1 z1 x2 y2
//! z2`, `.marker sphere <name> x y z radius`, `.marker remove <name>`, `.marker list`. Kept in
//! the data folder's `markers.txt`, a line each.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "marker";

pub fn info() -> Info {
    Info::new(ID, "Marker", Category::Render, "Draws the boxes and spheres you mark: .marker.")
        .setting(Setting::color("color", "Colour", 0x55c8ffff))
        .setting(Setting::bool("fill", "Fill", false))
        .setting(Setting::bool("through_walls", "Through walls", true))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape3 {
    /// Two corners, both inside.
    Box([i32; 3], [i32; 3]),
    /// Centre block and radius.
    Sphere([i32; 3], f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub name: String,
    pub dim: String,
    pub shape: Shape3,
}

/// All the marks; most at a time.
pub const MAX: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub list: Vec<Mark>,
    /// Changed since the file was written.
    pub dirty: bool,
}

fn nums<T: std::str::FromStr>(w: &[&str]) -> Option<Vec<T>> {
    w.iter().map(|s| s.parse().ok()).collect()
}

impl Marks {
    /// A `.marker` command (without the verb) in dimension `dim`; the lines to show.
    pub fn command(&mut self, rest: &[&str], dim: &str) -> Vec<String> {
        match rest {
            ["box", name, c @ ..] if c.len() == 6 => match nums::<i32>(c) {
                Some(v) => self.add(name, dim, Shape3::Box([v[0], v[1], v[2]], [v[3], v[4], v[5]])),
                None => vec![crate::lang::tr("Use .marker box <name> x1 y1 z1 x2 y2 z2").into_owned()],
            },
            ["sphere", name, c @ ..] if c.len() == 4 => match (nums::<i32>(&c[..3]), c[3].parse::<f64>()) {
                (Some(v), Ok(r)) if r > 0.0 && r <= 64.0 => self.add(name, dim, Shape3::Sphere([v[0], v[1], v[2]], r)),
                _ => vec![crate::lang::tr("Use .marker sphere <name> x y z radius (up to 64)").into_owned()],
            },
            ["remove" | "delete", name] => {
                let before = self.list.len();
                self.list.retain(|m| !m.name.eq_ignore_ascii_case(name));
                self.dirty |= self.list.len() != before;
                vec![if self.list.len() != before {
                    crate::lang::trf("Marker {name} removed", &[("name", name)])
                } else {
                    crate::lang::trf("No marker {name}", &[("name", name)])
                }]
            }
            ["list"] | [] => {
                if self.list.is_empty() {
                    vec![crate::lang::tr("No markers").into_owned()]
                } else {
                    self.list
                        .iter()
                        .map(|m| {
                            format!("{} ({}): {}", m.name, m.dim.trim_start_matches("minecraft:"), describe(&m.shape))
                        })
                        .collect()
                }
            }
            _ => vec![crate::lang::trf("Use {usage}", &[("usage", ".marker box|sphere|remove|list")])],
        }
    }

    fn add(&mut self, name: &str, dim: &str, shape: Shape3) -> Vec<String> {
        self.list.retain(|m| !m.name.eq_ignore_ascii_case(name));
        if self.list.len() >= MAX {
            return vec![crate::lang::trf("At most {max} markers", &[("max", &MAX.to_string())])];
        }
        let line = crate::lang::trf("Marker {name}: {shape}", &[("name", name), ("shape", &describe(&shape))]);
        self.list.push(Mark { name: name.to_string(), dim: dim.to_string(), shape });
        self.dirty = true;
        vec![line]
    }

    /// The file's text.
    pub fn save(&self) -> String {
        self.list
            .iter()
            .map(|m| match &m.shape {
                Shape3::Box(a, b) => {
                    format!("{} {} box {} {} {} {} {} {}", m.name, m.dim, a[0], a[1], a[2], b[0], b[1], b[2])
                }
                Shape3::Sphere(c, r) => format!("{} {} sphere {} {} {} {r}", m.name, m.dim, c[0], c[1], c[2]),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn load(text: &str) -> Marks {
        let mut list = Vec::new();
        for line in text.lines().take(MAX) {
            let w: Vec<&str> = line.split_whitespace().collect();
            let shape = match w.as_slice() {
                [_, _, "box", c @ ..] if c.len() == 6 => {
                    nums::<i32>(c).map(|v| Shape3::Box([v[0], v[1], v[2]], [v[3], v[4], v[5]]))
                }
                [_, _, "sphere", c @ ..] if c.len() == 4 => nums::<i32>(&c[..3])
                    .zip(c[3].parse::<f64>().ok())
                    .map(|(v, r)| Shape3::Sphere([v[0], v[1], v[2]], r.clamp(0.5, 64.0))),
                _ => None,
            };
            if let Some(shape) = shape {
                list.push(Mark { name: w[0].to_string(), dim: w[1].to_string(), shape });
            }
        }
        Marks { list, dirty: false }
    }
}

fn describe(s: &Shape3) -> String {
    match s {
        Shape3::Box(a, b) => crate::lang::trf(
            "box {x1} {y1} {z1} to {x2} {y2} {z2}",
            &[
                ("x1", &a[0].to_string()),
                ("y1", &a[1].to_string()),
                ("z1", &a[2].to_string()),
                ("x2", &b[0].to_string()),
                ("y2", &b[1].to_string()),
                ("z2", &b[2].to_string()),
            ],
        ),
        Shape3::Sphere(c, r) => crate::lang::trf(
            "sphere at {x} {y} {z}, radius {r}",
            &[("x", &c[0].to_string()), ("y", &c[1].to_string()), ("z", &c[2].to_string()), ("r", &r.to_string())],
        ),
    }
}

pub fn draw(r: &Registry, marks: &Marks, dim: &str, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let c = r.color(ID, "color");
    let (fill, walls) = (r.bool(ID, "fill"), r.bool(ID, "through_walls"));
    for m in marks.list.iter().filter(|m| m.dim == dim) {
        match &m.shape {
            Shape3::Box(a, b) => {
                let min = [f64::from(a[0].min(b[0])), f64::from(a[1].min(b[1])), f64::from(a[2].min(b[2]))];
                let max =
                    [f64::from(a[0].max(b[0])) + 1.0, f64::from(a[1].max(b[1])) + 1.0, f64::from(a[2].max(b[2])) + 1.0];
                scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 2.0 }, walls);
                if fill {
                    scene.add(Shape::Fill { min, max, color: argb(c, Some(40)) }, walls);
                }
            }
            Shape3::Sphere(centre, radius) => {
                let o = [f64::from(centre[0]) + 0.5, f64::from(centre[1]) + 0.5, f64::from(centre[2]) + 0.5];
                for (from, to) in sphere_lines(o, *radius) {
                    scene.add(Shape::Line { from, to, color: argb(c, Some(0xff)), width: 1.5 }, walls);
                }
            }
        }
    }
}

/// A wire sphere: 8 meridians and 7 parallels, 24 segments each.
pub fn sphere_lines(o: [f64; 3], r: f64) -> Vec<([f64; 3], [f64; 3])> {
    use std::f64::consts::PI;
    let at =
        |lat: f64, lon: f64| [o[0] + r * lat.cos() * lon.cos(), o[1] + r * lat.sin(), o[2] + r * lat.cos() * lon.sin()];
    let mut out = Vec::new();
    const SEG: usize = 24;
    for k in 0..8 {
        let lon = k as f64 * PI / 8.0;
        for i in 0..SEG {
            let (a, b) = (-PI / 2.0 + PI * i as f64 / SEG as f64, -PI / 2.0 + PI * (i + 1) as f64 / SEG as f64);
            out.push((at(a, lon), at(b, lon)));
            out.push((at(a, lon + PI), at(b, lon + PI)));
        }
    }
    for k in 1..8 {
        let lat = -PI / 2.0 + PI * k as f64 / 8.0;
        for i in 0..SEG {
            let (a, b) = (2.0 * PI * i as f64 / SEG as f64, 2.0 * PI * (i + 1) as f64 / SEG as f64);
            out.push((at(lat, a), at(lat, b)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_file() {
        let mut m = Marks::default();
        m.command(&["box", "base", "0", "60", "0", "10", "70", "10"], "minecraft:overworld");
        m.command(&["sphere", "dome", "5", "64", "5", "8"], "minecraft:overworld");
        assert_eq!(m.list.len(), 2);
        let back = Marks::load(&m.save());
        assert_eq!(back.list, m.list);
        m.command(&["remove", "BASE"], "x");
        assert_eq!(m.list.len(), 1);
        assert!(
            sphere_lines([0.0; 3], 2.0)
                .iter()
                .all(|(a, _)| ((a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt() - 2.0).abs() < 1e-9)
        );
    }
}
