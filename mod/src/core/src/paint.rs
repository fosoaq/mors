//! Smooth rounded shapes as triangles: a solid inside and a rim one screen pixel wide that fades
//! out. The game has no anti-aliasing of its own, so a curve built of its rects and arcs is a
//! staircase.
//!
//! Every outline here runs clockwise on the screen (y down) and is crossed by a level line in one
//! stretch only: a rounded rect, or rows stacked on one another.

use crate::kit::Rect;

type Point = [f32; 2];

/// A corner of a triangle: where, and how much of the colour's alpha it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub at: Point,
    pub alpha: f32,
}

pub type Triangle = [Vertex; 3];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(a: Point, d: Point, t: f32) -> Point {
    [a[0] + d[0] * t, a[1] + d[1] * t]
}

fn length(d: Point) -> f32 {
    d[0].hypot(d[1])
}

fn unit(d: Point) -> Point {
    let n = length(d);
    if n > 0.0 { [d[0] / n, d[1] / n] } else { [0.0, 0.0] }
}

/// The points without the doubled ones and the ones in the middle of a straight side.
fn corners(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_none_or(|q| length(sub(*p, *q)) > 1e-3) {
            out.push(*p);
        }
    }
    while out.len() > 1 && length(sub(out[0], out[out.len() - 1])) <= 1e-3 {
        out.pop();
    }
    let mut i = 0;
    while out.len() > 2 && i < out.len() {
        let n = out.len();
        let (a, b) = (unit(sub(out[i], out[(i + n - 1) % n])), unit(sub(out[(i + 1) % n], out[i])));
        if (a[0] * b[1] - a[1] * b[0]).abs() < 1e-4 && a[0] * b[0] + a[1] * b[1] > 0.0 {
            out.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    out
}

/// How many straight pieces a quarter circle of `radius` needs to look round.
fn pieces(radius: f32, px: f32) -> usize {
    (((radius / px.max(1e-3)).sqrt() * 1.8).ceil() as usize).clamp(2, 20)
}

/// A right-angled outline with its corners rounded, each by what `radius` answers for it (never
/// more than half of either side that meets there). Corners turning inwards are rounded too.
pub fn round(points: &[Point], radius: impl Fn(Point) -> f32, px: f32) -> Vec<Point> {
    let points = corners(points);
    let n = points.len();
    if n < 3 {
        return points;
    }
    let mut out = Vec::with_capacity(n * 8);
    for i in 0..n {
        let (before, p, after) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        let (into, from) = (sub(p, before), sub(after, p));
        let r = radius(p).min(length(into) / 2.0).min(length(from) / 2.0);
        if r <= px / 2.0 {
            out.push(p);
            continue;
        }
        let (into, from) = (unit(into), unit(from));
        let start = along(p, into, -r);
        let end = along(p, from, r);
        let middle = along(start, from, r);
        let a = (start[1] - middle[1]).atan2(start[0] - middle[0]);
        let mut turn = (end[1] - middle[1]).atan2(end[0] - middle[0]) - a;
        // The short way round.
        if turn > std::f32::consts::PI {
            turn -= std::f32::consts::TAU;
        } else if turn < -std::f32::consts::PI {
            turn += std::f32::consts::TAU;
        }
        let count = pieces(r, px);
        for k in 0..=count {
            let t = a + turn * k as f32 / count as f32;
            out.push([middle[0] + r * t.cos(), middle[1] + r * t.sin()]);
        }
    }
    corners(&out)
}

/// A rect's outline with all corners of `radius`.
pub fn rect([x, y, w, h]: Rect, radius: f32, px: f32) -> Vec<Point> {
    round(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], |_| radius, px)
}

/// The outline of rows lying on one another, top first, each ending where the next begins.
pub fn stack(rows: &[Rect]) -> Vec<Point> {
    let mut right = Vec::with_capacity(rows.len() * 2);
    let mut left = Vec::with_capacity(rows.len() * 2);
    for &[x, y, w, h] in rows {
        right.extend([[x + w, y], [x + w, y + h]]);
        left.extend([[x, y], [x, y + h]]);
    }
    right.extend(left.into_iter().rev());
    corners(&right)
}

/// For every point, the way out of the outline, long enough that both sides meeting there move by
/// one when it moves by it.
fn normals(points: &[Point]) -> Vec<Point> {
    let n = points.len();
    (0..n)
        .map(|i| {
            let out = |a: Point, b: Point| {
                let d = unit(sub(b, a));
                [d[1], -d[0]]
            };
            let (p, q) = (out(points[(i + n - 1) % n], points[i]), out(points[i], points[(i + 1) % n]));
            let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
            let k = 1.0 / (m[0] * m[0] + m[1] * m[1]).max(0.25);
            [m[0] * k, m[1] * k]
        })
        .collect()
}

fn moved(points: &[Point], normals: &[Point], by: f32) -> Vec<Point> {
    points.iter().zip(normals).map(|(p, n)| along(*p, *n, by)).collect()
}

/// The band between two outlines of as many points.
fn band(out: &mut Vec<Triangle>, a: &[Point], a_alpha: f32, b: &[Point], b_alpha: f32) {
    let n = a.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let v = |at: Point, alpha: f32| Vertex { at, alpha };
        out.push([v(a[i], a_alpha), v(a[j], a_alpha), v(b[j], b_alpha)]);
        out.push([v(a[i], a_alpha), v(b[j], b_alpha), v(b[i], b_alpha)]);
    }
}

/// The inside of an outline, cut into level slices.
fn inside(out: &mut Vec<Triangle>, points: &[Point]) {
    let mut levels: Vec<f32> = points.iter().map(|p| p[1]).collect();
    levels.sort_by(f32::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let n = points.len();
    for pair in levels.windows(2) {
        let (top, bottom) = (pair[0], pair[1]);
        let middle = (top + bottom) / 2.0;
        // The sides this slice lies between, as (x at the middle, x at the top, x at the bottom).
        let mut sides: Vec<[f32; 3]> = (0..n)
            .filter_map(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                if a[1].min(b[1]) > middle || a[1].max(b[1]) <= middle {
                    return None;
                }
                let at = |y: f32| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
                Some([at(middle), at(top), at(bottom)])
            })
            .collect();
        sides.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for two in sides.as_chunks::<2>().0 {
            let (l, r) = (two[0], two[1]);
            let v = |x: f32, y: f32| Vertex { at: [x, y], alpha: 1.0 };
            out.push([v(l[1], top), v(r[1], top), v(r[2], bottom)]);
            out.push([v(l[1], top), v(r[2], bottom), v(l[2], bottom)]);
        }
    }
}

/// The outline filled, its edge faded across one screen pixel (`px` in the outline's units).
pub fn fill(outline: &[Point], px: f32) -> Vec<Triangle> {
    if outline.len() < 3 {
        return Vec::new();
    }
    let normals = normals(outline);
    let (core, rim) = (moved(outline, &normals, -px / 2.0), moved(outline, &normals, px / 2.0));
    let mut out = Vec::with_capacity(outline.len() * 4);
    inside(&mut out, &core);
    band(&mut out, &rim, 0.0, &core, 1.0);
    out
}

/// A line `width` thick just inside the outline, both its edges faded.
pub fn stroke(outline: &[Point], width: f32, px: f32) -> Vec<Triangle> {
    if outline.len() < 3 {
        return Vec::new();
    }
    let normals = normals(outline);
    let at = |by: f32| moved(outline, &normals, by);
    // A line thinner than a pixel is a fainter line a pixel wide.
    let (wide, strength) = if width < px { (px, width / px) } else { (width, 1.0) };
    let (a, b, c, d) = (at(px / 2.0), at(-px / 2.0), at(px / 2.0 - wide), at(-px / 2.0 - wide));
    let mut out = Vec::with_capacity(outline.len() * 6);
    band(&mut out, &a, 0.0, &b, strength);
    band(&mut out, &b, strength, &c, strength);
    band(&mut out, &c, strength, &d, 0.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area covered, each triangle weighted by its corners' alpha (a fading edge counts half).
    fn area(t: &[Triangle]) -> f32 {
        t.iter()
            .map(|[a, b, c]| {
                let (p, q) = (sub(b.at, a.at), sub(c.at, a.at));
                (p[0] * q[1] - p[1] * q[0]).abs() / 2.0 * (a.alpha + b.alpha + c.alpha) / 3.0
            })
            .sum()
    }

    #[test]
    fn a_square_and_a_rounded_one_cover_their_areas() {
        let square = rect([10.0, 10.0, 40.0, 20.0], 0.0, 1.0);
        assert_eq!(square.len(), 4);
        assert!((area(&fill(&square, 1.0)) - 800.0).abs() < 2.0);
        let round = rect([10.0, 10.0, 40.0, 20.0], 6.0, 0.25);
        let want = 800.0 - (4.0 - std::f32::consts::PI) * 36.0;
        assert!((area(&fill(&round, 0.25)) - want).abs() < 1.0, "{}", area(&fill(&round, 0.25)));
        // Nothing outside the rect but the half pixel of fade.
        assert!(
            fill(&round, 0.25)
                .iter()
                .flatten()
                .all(|v| v.at[0] >= 9.87 && v.at[0] <= 50.13 && v.at[1] >= 9.87 && v.at[1] <= 30.13)
        );
    }

    #[test]
    fn a_pill_has_no_doubled_points() {
        let pill = rect([0.0, 0.0, 40.0, 12.0], 6.0, 0.25);
        for (i, p) in pill.iter().enumerate() {
            assert!(length(sub(*p, pill[(i + 1) % pill.len()])) > 1e-3);
        }
    }

    #[test]
    fn a_border_is_as_big_as_its_line() {
        let outline = rect([0.0, 0.0, 100.0, 50.0], 8.0, 0.25);
        let round_length = 2.0 * (100.0 + 50.0) - (8.0 - std::f32::consts::TAU) * 8.0;
        let got = area(&stroke(&outline, 1.0, 0.25));
        assert!((got - round_length).abs() < 8.0, "{got} against {round_length}");
    }

    #[test]
    fn stacked_rows_make_one_outline() {
        // Right-aligned rows, the upper the wider.
        let rows = [[0.0, 0.0, 100.0, 16.0], [30.0, 16.0, 70.0, 16.0], [50.0, 32.0, 50.0, 16.0]];
        let outline = stack(&rows);
        assert_eq!(
            outline,
            vec![
                [100.0, 0.0],
                [100.0, 48.0],
                [50.0, 48.0],
                [50.0, 32.0],
                [30.0, 32.0],
                [30.0, 16.0],
                [0.0, 16.0],
                [0.0, 0.0]
            ]
        );
        let want = 1600.0 + 1120.0 + 800.0;
        assert!((area(&fill(&outline, 0.25)) - want).abs() < 1.0);
        // Rounded: the corners turning outwards lose area, the ones turning inwards gain it.
        let soft = round(&outline, |_| 4.0, 0.25);
        let turns = (1.0 - std::f32::consts::FRAC_PI_4) * 16.0;
        let want = want - 6.0 * turns + 2.0 * turns;
        assert!((area(&fill(&soft, 0.25)) - want).abs() < 1.5, "{} against {want}", area(&fill(&soft, 0.25)));
    }

    #[test]
    fn rows_as_wide_as_each_other_have_no_step() {
        assert_eq!(stack(&[[0.0, 0.0, 10.0, 5.0], [0.0, 5.0, 10.0, 5.0]]).len(), 4);
    }
}
