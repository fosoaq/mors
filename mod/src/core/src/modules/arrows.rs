//! Arrows: arrows around the crosshair point at the players nearby, wherever they are (outline,
//! solid or chevron, distance, size, two colours blended along the arrow, a friend colour,
//! opacity, glow, range).

use crate::{
    gui::{Argb, Draw},
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "arrows";

pub fn info() -> Info {
    Info::new(ID, "Arrows", Category::Render, "Arrows around the crosshair point at the players nearby.")
        .setting(Setting::choice("design", "Design", &["Solid", "Outline", "Chevron"], "Solid"))
        .setting(Setting::int("distance", "Distance", 44, 16, 150).unit(" px").help("From the crosshair."))
        .setting(Setting::int("size", "Size", 9, 4, 30).unit(" px"))
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::color("second", "Second colour", 0xffd2a8ff).help("The arrow's tip blends into it."))
        .setting(Setting::color("friend", "Friend colour", 0x5ee08aff))
        .setting(Setting::int("opacity", "Opacity", 85, 5, 100).unit(" %"))
        .setting(Setting::int("glow", "Glow", 100, 0, 250).unit(" %"))
        .setting(Setting::int("range", "Range", 128, 8, 256).unit(" m"))
}

/// A player around: right and ahead of the view (blocks), and whether a friend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Other {
    pub right: f64,
    pub ahead: f64,
    pub friend: bool,
}

/// RGBA setting → ARGB with alpha scaled by `k`.
fn with_alpha(rgba: u32, k: f64) -> Argb {
    let a = ((rgba & 0xff) as f64 * k.clamp(0.0, 1.0)).round() as u32;
    (rgba >> 8) | a << 24
}

/// Each channel of two ARGB colours mixed, `t` toward `b`.
fn mix(a: Argb, b: Argb, t: f32) -> Argb {
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 0xff) as f32, (b >> s & 0xff) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// The arrows of a frame around `centre` (GUI px).
pub fn draw(r: &Registry, others: &[Other], centre: [f32; 2]) -> Vec<Draw> {
    if !r.is_on(ID) {
        return Vec::new();
    }
    let range = r.int(ID, "range") as f64;
    let opacity = r.int(ID, "opacity") as f64 / 100.0;
    let glow = r.int(ID, "glow") as f32 / 100.0;
    let distance = r.int(ID, "distance") as f32;
    let size = r.int(ID, "size") as f32;
    let design = r.choice(ID, "design");
    let mut out = Vec::new();
    for o in others {
        let far = (o.right * o.right + o.ahead * o.ahead).sqrt();
        if far > range || far < 1e-3 {
            continue;
        }
        // Full near, a third as strong at the range's edge.
        let fade = 1.0 - 0.65 * (far / range).powf(1.5);
        let k = opacity * fade;
        let (from, to) = if o.friend {
            let f = with_alpha(r.color(ID, "friend"), k);
            (f, mix(f, 0xffffffff & (f | 0x00ffffff), 0.35))
        } else {
            (with_alpha(r.color(ID, "color"), k), with_alpha(r.color(ID, "second"), k))
        };
        // Radians clockwise from up: up on the screen is ahead.
        let angle = o.right.atan2(o.ahead) as f32;
        let at = [centre[0] + angle.sin() * distance, centre[1] - angle.cos() * distance];
        if glow > 0.0 {
            let halo = size * (1.0 + 0.5 * glow.min(2.0));
            let faint = 0.22 * glow.min(1.5);
            let dim = |c: Argb| ((((c >> 24) as f32 * faint).round() as u32).min(255) << 24) | (c & 0x00ff_ffff);
            out.extend(shape("Solid", at, angle, halo, dim(from), dim(to)));
        }
        out.extend(shape(design, at, angle, size, from, to));
    }
    out
}

/// One arrow's triangles: centred on `at`, its tip toward `angle`, `size` from tail to tip,
/// `from` at the tail blending to `to` at the tip.
fn shape(design: &str, at: [f32; 2], angle: f32, size: f32, from: Argb, to: Argb) -> Vec<Draw> {
    let (s, c) = angle.sin_cos();
    // Arrow space: x across (right), y along (toward the tip), centred; to the screen.
    let p = |x: f32, y: f32| [at[0] + x * c + y * s, at[1] + x * s - y * c];
    let h = size / 2.0;
    let colour = |y: f32| mix(from, to, ((y + h) / size).clamp(0.0, 1.0));
    let tri = |a: (f32, f32), b: (f32, f32), d: (f32, f32)| Draw::Triangle {
        points: [p(a.0, a.1), p(b.0, b.1), p(d.0, d.1)],
        colors: [colour(a.1), colour(b.1), colour(d.1)],
    };
    let w = size * 0.42;
    let (tip, left, right, notch) = ((0.0, h), (-w, -h), (w, -h), (0.0, -h * 0.4));
    match design {
        "Outline" => {
            let t = (size * 0.13).max(1.0);
            // The same arrowhead's edges as strips: each pair an outer and an inner point.
            let inner = |(x, y): (f32, f32), dx: f32, dy: f32| (x + dx, y + dy);
            let rim = [
                (tip, inner(tip, 0.0, -t * 2.2)),
                (right, inner(right, -t * 1.6, t * 0.8)),
                (notch, inner(notch, 0.0, t * 1.1)),
                (left, inner(left, t * 1.6, t * 0.8)),
            ];
            let mut out = Vec::new();
            for i in 0..4 {
                let (a, ai) = rim[i];
                let (b, bi) = rim[(i + 1) % 4];
                out.push(tri(a, b, bi));
                out.push(tri(a, bi, ai));
            }
            out
        }
        "Chevron" => {
            let t = (size * 0.24).max(1.5);
            let arm = |side: f32| {
                let back = (side * w, -h + t * 0.3);
                let back_in = (side * (w - t * 0.9), -h + t * 0.3 - t * 0.2 + t);
                let fore = (0.0, h);
                let fore_in = (0.0, h - t * 1.6);
                vec![tri(back, fore, fore_in), tri(back, fore_in, back_in)]
            };
            let mut out = arm(-1.0);
            out.extend(arm(1.0));
            out
        }
        _ => vec![tri(tip, right, notch), tri(tip, notch, left)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> Registry {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        r
    }

    fn tips(d: &[Draw]) -> Vec<[f32; 2]> {
        d.iter().filter_map(|d| if let Draw::Triangle { points, .. } = d { Some(points[0]) } else { None }).collect()
    }

    #[test]
    fn arrows_point_where_the_players_are() {
        let mut r = on();
        let glow = info().settings.iter().position(|s| s.id == "glow").unwrap();
        r.set_value(0, glow, crate::setting::Value::Int(0)).unwrap();
        let ahead = draw(&r, &[Other { right: 0.0, ahead: 10.0, friend: false }], [100.0, 100.0]);
        let [x, y] = tips(&ahead)[0];
        assert!((x - 100.0).abs() < 1e-3 && y < 100.0 - 44.0, "above the crosshair, tip outward: {x} {y}");
        let right = draw(&r, &[Other { right: 10.0, ahead: 0.0, friend: false }], [100.0, 100.0]);
        let [x, y] = tips(&right)[0];
        assert!(x > 144.0 && (y - 100.0).abs() < 1e-3, "{x} {y}");
        assert!(draw(&r, &[Other { right: 0.0, ahead: 500.0, friend: false }], [0.0; 2]).is_empty(), "out of range");
        r.set_on(0, false);
        assert!(draw(&r, &[Other { right: 0.0, ahead: 10.0, friend: false }], [0.0; 2]).is_empty());
    }

    #[test]
    fn colours_blend_and_fade() {
        assert_eq!(mix(0xff000000, 0xff0000ff, 0.5), 0xff000080);
        assert_eq!(with_alpha(0x11223380, 0.5), 0x40112233);
        let r = on();
        let near = draw(&r, &[Other { right: 0.0, ahead: 2.0, friend: false }], [0.0; 2]);
        let far = draw(&r, &[Other { right: 0.0, ahead: 120.0, friend: false }], [0.0; 2]);
        let alpha =
            |d: &[Draw]| if let Draw::Triangle { colors, .. } = d.last().unwrap() { colors[0] >> 24 } else { 0 };
        assert!(alpha(&near) > alpha(&far) * 2, "{} {}", alpha(&near), alpha(&far));
        for design in ["Solid", "Outline", "Chevron"] {
            assert!(!shape(design, [0.0; 2], 1.0, 9.0, 0xffffffff, 0xff000000).is_empty());
        }
    }
}
