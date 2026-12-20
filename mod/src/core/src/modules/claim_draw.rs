//! Draws Claim ESP's borders in one of three looks: walls with a grid (by Mors' grid shader, so a
//! line keeps its width at any distance and lines too close to tell apart fade out evenly), plain
//! lines as the game's chunk borders, or a low fence on the ground.

use crate::{
    modules::{
        claim_esp::{Cell, ID, State, Wall},
        claim_ground::{Edge, Profile},
    },
    registry::Registry,
    scene::{Panel, Scene, Shape, argb},
};

/// Lines and quads at most a frame: the game takes 4096 of each for all modules together.
const MAX_LINES: usize = 2400;
const MAX_QUADS: usize = 2000;
/// Lines and walls stand this much off the block faces they would fight with.
const LIFT: f64 = 0.005;
/// And the lines on the ground this much above it.
const SKIN: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Wall,
    Lines,
    Fence,
}

/// How high walls and lines are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Height {
    World,
    Around,
    Ground,
}

/// What shows of the borders behind blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    Faint,
    Hidden,
    Clear,
}

/// Which ground the fence and the ground line stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    /// The surface, or the floor around the player while under a roof.
    Auto,
    Surface,
    Player,
}

/// The module's settings as drawing needs them.
#[derive(Clone, Debug)]
pub struct Config {
    pub style: Style,
    pub height: Height,
    pub through: Through,
    pub follow: Follow,
    /// Blocks between upright and between level lines, when there are any.
    pub upright: Option<i64>,
    pub level: Option<i64>,
    line_width: i64,
    chunk_width: i64,
    frame_width: f32,
    opacity: f64,
    fill: f64,
    pub ground_line: bool,
    blocks: f64,
    fence_height: f64,
    posts: bool,
    pub inner: bool,
    /// Borders farther than this many blocks are left out; 0 is no limit.
    distance: f64,
    yours: Option<u32>,
    trusted: Option<u32>,
    others: Option<u32>,
}

impl Config {
    pub fn read(r: &Registry) -> Config {
        let step = |id| r.choice(ID, id).parse::<i64>().ok();
        let percent = |id| r.int(ID, id) as f64 / 100.0;
        let shown = |show, color| r.bool(ID, show).then(|| argb(r.color(ID, color), None));
        Config {
            style: match r.choice(ID, "style") {
                "Lines" => Style::Lines,
                "Fence" => Style::Fence,
                _ => Style::Wall,
            },
            height: match r.choice(ID, "height") {
                "Around" => Height::Around,
                "Ground" => Height::Ground,
                _ => Height::World,
            },
            through: match r.choice(ID, "through") {
                "Hidden" => Through::Hidden,
                "Clear" => Through::Clear,
                _ => Through::Faint,
            },
            follow: match r.choice(ID, "follow") {
                "Surface" => Follow::Surface,
                "Player" => Follow::Player,
                _ => Follow::Auto,
            },
            upright: step("upright"),
            level: step("level"),
            line_width: r.int(ID, "line_width"),
            chunk_width: r.int(ID, "chunk_width"),
            frame_width: r.int(ID, "frame_width") as f32,
            opacity: percent("opacity"),
            fill: percent("fill_opacity"),
            ground_line: r.bool(ID, "ground_line"),
            blocks: r.int(ID, "blocks") as f64,
            fence_height: r.int(ID, "fence_height") as f64,
            posts: r.bool(ID, "posts"),
            inner: r.bool(ID, "inner"),
            distance: r.int(ID, "distance") as f64,
            yours: shown("show_yours", "yours"),
            trusted: shown("show_trusted", "trusted"),
            others: shown("show_others", "others"),
        }
    }

    /// The colour of a kind of land, or none when it is not shown.
    pub fn color(&self, whose: Cell) -> Option<u32> {
        match whose {
            Cell::Trusted => self.trusted,
            Cell::Others => self.others,
            _ => self.yours,
        }
    }

    /// Whether anything shown stands on the ground.
    pub fn needs_ground(&self) -> bool {
        self.style == Style::Fence || self.ground_line || self.height == Height::Ground || self.inner
    }
}

/// Where the player sees from and how far the world goes.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub camera: [f64; 3],
    /// The height of the player's feet.
    pub feet: f64,
    /// What is farther than this is drawn nearer, in the same place on the screen: the far plane
    /// would cut it off. Past the loaded world.
    pub reach: f64,
    /// The bottom and the top of the world: a claim is all of them.
    pub heights: [f64; 2],
}

/// How far the camera is from the nearest point of a box.
fn nearest(camera: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (camera[i] - camera[i].clamp(a[i].min(b[i]), a[i].max(b[i]))).powi(2)).sum::<f64>().sqrt()
}

/// A colour with its alpha times `by`.
fn faded(color: u32, by: f64) -> u32 {
    let a = (f64::from(color >> 24) * by.clamp(0.0, 1.0)).round() as u32;
    a << 24 | (color & 0x00ff_ffff)
}

/// What shows of a line through the blocks in front of it: darker and faint.
fn hidden(color: u32) -> u32 {
    let [a, r, g, b] = color.to_be_bytes();
    let [r, g, b] = [r, g, b].map(|c| (u16::from(c) * 3 / 4) as u8);
    u32::from_be_bytes([a / 4, r, g, b])
}

struct Pen<'a> {
    eye: Eye,
    through: Through,
    scene: &'a mut Scene,
    lines: usize,
    quads: usize,
}

impl Pen<'_> {
    /// Points out of reach moved toward the camera together, which keeps them where they are on the
    /// screen.
    fn pull<const N: usize>(&self, points: [[f64; 3]; N]) -> [[f64; 3]; N] {
        let camera = self.eye.camera;
        let low = std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min));
        let high = std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max));
        if nearest(camera, low, high) <= self.eye.reach {
            return points;
        }
        let far = points.iter().map(|p| nearest(camera, *p, *p)).fold(0.0, f64::max);
        points.map(|p| std::array::from_fn(|i| camera[i] + (p[i] - camera[i]) * self.eye.reach / far))
    }

    /// A line; `faint` shows it through blocks too, when the settings let anything.
    fn line(&mut self, from: [f64; 3], to: [f64; 3], color: u32, width: f32, faint: bool) {
        if color >> 24 == 0 || self.lines >= MAX_LINES {
            return;
        }
        let [from, to] = self.pull([from, to]);
        let shape = |color| Shape::Line { from, to, color, width };
        match self.through {
            Through::Clear => self.scene.add(shape(color), true),
            Through::Faint if faint => {
                self.scene.add(shape(hidden(color)), true);
                self.scene.add(shape(color), false);
                self.lines += 1;
            }
            _ => self.scene.add(shape(color), false),
        }
        self.lines += 1;
    }

    fn fill(&mut self, corners: [[f64; 3]; 4], color: u32) {
        if color >> 24 == 0 || self.quads >= MAX_QUADS {
            return;
        }
        let corners = self.pull(corners);
        self.scene.add(Shape::Quad { corners, color }, self.through == Through::Clear);
        self.quads += 1;
    }

    fn grid(&mut self, corners: [[f64; 3]; 4], uv: [[f32; 2]; 4], rgb: u32, width: i64, opacity: f64, faint: bool) {
        if opacity <= 0.0 || self.quads >= MAX_QUADS {
            return;
        }
        let corners = self.pull(corners);
        let color = Panel::color(rgb, width, opacity);
        match self.through {
            Through::Clear => self.scene.panels.push(Panel { corners, uv, color, through_walls: true }),
            through => {
                if faint && through == Through::Faint {
                    let color = Panel::color(rgb, width, opacity / 4.0);
                    self.scene.panels.push(Panel { corners, uv, color, through_walls: true });
                    self.quads += 1;
                }
                self.scene.panels.push(Panel { corners, uv, color, through_walls: false });
            }
        }
        self.quads += 1;
    }
}

/// A stretch of a wall with one height of ground, in blocks along it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    from: f64,
    to: f64,
    ground: f64,
}

/// A stretch of a wall as it stands: from `bottom` to `top`, level lines counted from `base`.
#[derive(Clone, Copy, Debug)]
struct Strip {
    from: f64,
    to: f64,
    bottom: f64,
    top: f64,
    base: f64,
}

/// A wall's place in the world.
#[derive(Clone, Copy)]
struct Line {
    along_x: bool,
    at: f64,
}

impl Line {
    fn of(w: &Wall) -> Line {
        Line { along_x: w.along_x, at: f64::from(w.line) * 16.0 + LIFT }
    }

    fn point(self, along: f64, y: f64) -> [f64; 3] {
        if self.along_x { [along, y, self.at] } else { [self.at, y, along] }
    }

    /// How far the camera is, level with the ground, from the point at `along`.
    fn level_distance(self, camera: [f64; 3], along: f64) -> f64 {
        let p = self.point(along, 0.0);
        (p[0] - camera[0]).hypot(p[2] - camera[2])
    }
}

fn ends(w: &Wall) -> [f64; 2] {
    [f64::from(w.from) * 16.0, f64::from(w.to) * 16.0]
}

/// How far the camera is from a wall, level with the ground.
fn wall_distance(camera: [f64; 3], w: &Wall) -> f64 {
    let line = Line::of(w);
    let [from, to] = ends(w);
    let along = if w.along_x { camera[0] } else { camera[2] };
    line.level_distance(camera, along.clamp(from, to))
}

/// The ground along a wall, block by block near the camera and in longer steps far away, and
/// whether any of it is known. Where it is not, as next to it, else at the player's feet.
fn runs(s: &State, dim: &str, w: &Wall, follow: Follow, eye: &Eye) -> (Vec<Run>, bool) {
    let sides: Vec<(Edge, Option<Profile>)> = (w.from..w.to)
        .map(|at| {
            let edge = Edge { along_x: w.along_x, line: w.line, at };
            (edge, s.heights(dim, edge, follow))
        })
        .collect();
    let first = sides.iter().find_map(|(_, p)| p.map(|p| f64::from(p[0])));
    let mut last = first.unwrap_or(eye.feet.floor());
    let mut out: Vec<Run> = Vec::new();
    for (edge, profile) in sides {
        let distance = edge.distance(eye.camera[0], eye.camera[2]);
        let step = if distance < 64.0 {
            1
        } else if distance < 144.0 {
            4
        } else {
            16
        };
        for i in (0..16).step_by(step) {
            if let Some(p) = profile {
                last = f64::from(p[i..i + step].iter().copied().max().unwrap_or(p[i]));
            }
            let from = f64::from(edge.at) * 16.0 + i as f64;
            let to = from + step as f64;
            match out.last_mut() {
                Some(r) if r.ground == last && r.to == from => r.to = to,
                _ => out.push(Run { from, to, ground: last }),
            }
        }
    }
    (out, first.is_some())
}

fn strips(c: &Config, eye: &Eye, w: &Wall, runs: &[Run]) -> Vec<Strip> {
    let [from, to] = ends(w);
    let [low, high] = eye.heights;
    let above = |height: f64| {
        runs.iter()
            .map(|r| Strip { from: r.from, to: r.to, bottom: r.ground, top: r.ground + height, base: r.ground })
            .collect()
    };
    match (c.style, c.height) {
        (Style::Fence, _) => above(c.fence_height),
        (_, Height::Ground) => above(c.blocks),
        (_, Height::World) => vec![Strip { from, to, bottom: low, top: high, base: 0.0 }],
        (_, Height::Around) => {
            let feet = eye.feet.floor();
            let (bottom, top) = ((feet - c.blocks).max(low), (feet + c.blocks).min(high));
            if bottom < top { vec![Strip { from, to, bottom, top, base: 0.0 }] } else { Vec::new() }
        }
    }
}

/// A line along a wall that steps with what `y` gives for each stretch.
fn stepped<T: Copy>(
    pen: &mut Pen<'_>,
    line: Line,
    stretches: &[T],
    of: impl Fn(T) -> (f64, f64, f64),
    color: u32,
    width: f32,
    faint: bool,
) {
    for (i, &s) in stretches.iter().enumerate() {
        let (from, to, y) = of(s);
        pen.line(line.point(from, y), line.point(to, y), color, width, faint);
        if let Some(&next) = stretches.get(i + 1) {
            let (_, _, up) = of(next);
            if up != y {
                pen.line(line.point(to, y), line.point(to, up), color, width, faint);
            }
        }
    }
}

/// The corners of a flat piece of a wall, as a panel's run.
fn corners(line: Line, s: &Strip) -> [[f64; 3]; 4] {
    [line.point(s.from, s.top), line.point(s.from, s.bottom), line.point(s.to, s.bottom), line.point(s.to, s.top)]
}

/// The grid's steps at those corners: a line every `upright` blocks from `start` and every `level`
/// from the strip's base; halfway between lines where there are none.
fn uv(s: &Strip, start: f64, upright: Option<i64>, level: Option<i64>) -> [[f32; 2]; 4] {
    let u = |along: f64| upright.map_or(0.5, |step| ((along - start) / step as f64) as f32);
    let v = |y: f64| level.map_or(0.5, |step| ((y - s.base) / step as f64) as f32);
    [[u(s.from), v(s.top)], [u(s.from), v(s.bottom)], [u(s.to), v(s.bottom)], [u(s.to), v(s.top)]]
}

/// How much of a fine line shows that far away, its neighbours `step` blocks from it: lines the eye
/// cannot tell apart would fill the wall.
fn fine(distance: f64, step: i64) -> f64 {
    (2.0 - distance / (24.0 * step as f64)).clamp(0.0, 1.0)
}

/// Walls with their grid.
fn wall(pen: &mut Pen<'_>, c: &Config, line: Line, start: f64, strips: &[Strip], color: u32) {
    let rgb = color & 0x00ff_ffff;
    let fill = faded(rgb | 0xff00_0000, c.fill * f64::from(color >> 24) / 255.0);
    let opacity = c.opacity * f64::from(color >> 24) / 255.0;
    // Steps under a chunk are the fine grid; the chunks' own lines are drawn over it, bolder.
    let small = |step: Option<i64>| step.filter(|&s| s < 16);
    let (upright, level) = (small(c.upright), small(c.level));
    for s in strips {
        let corners = corners(line, s);
        pen.fill(corners, fill);
        if upright.is_some() || level.is_some() {
            pen.grid(corners, uv(s, start, upright, level), rgb, c.line_width, opacity * 0.55, false);
        }
        if c.upright.is_some() || c.level.is_some() {
            let chunk = uv(s, start, c.upright.map(|_| 16), c.level.map(|_| 16));
            pen.grid(corners, chunk, rgb, c.chunk_width, opacity, true);
        }
    }
}

/// Lines alone, as the game draws chunk borders.
fn lines(pen: &mut Pen<'_>, c: &Config, line: Line, start: f64, strips: &[Strip], color: u32) {
    let camera = pen.eye.camera;
    let opacity = c.opacity * f64::from(color >> 24) / 255.0;
    let rgb = color | 0xff00_0000;
    let (chunk, small) = (c.chunk_width as f32, c.line_width as f32);
    for (i, s) in strips.iter().enumerate() {
        if let Some(step) = c.upright {
            // The wall's two ends are its frame.
            let mut along = s.from + (step as f64 - (s.from - start).rem_euclid(step as f64)) % step as f64;
            while along < s.to {
                if i > 0 || along > s.from {
                    let major = (along - start).rem_euclid(16.0) == 0.0;
                    let shows = if major { 1.0 } else { 0.7 * fine(line.level_distance(camera, along), step) };
                    let color = faded(rgb, opacity * shows);
                    let width = if major { chunk } else { small };
                    pen.line(line.point(along, s.bottom), line.point(along, s.top), color, width, major);
                }
                along += step as f64;
            }
        }
        if let Some(step) = c.level {
            let step_f = step as f64;
            let first = ((s.bottom - s.base) / step_f).ceil() as i64;
            let last = ((s.top - s.base) / step_f).floor() as i64;
            let mut levels: Vec<f64> = (first..=last).map(|k| s.base + (k * step) as f64).collect();
            // The nearest first: what does not fit is far above or below.
            levels.sort_by(|a, b| (a - camera[1]).abs().total_cmp(&(b - camera[1]).abs()));
            let along = if line.along_x { camera[0] } else { camera[2] };
            let beside = line.level_distance(camera, along.clamp(s.from, s.to));
            for y in levels {
                let major = (y - s.base).rem_euclid(16.0) == 0.0;
                let shows = if major { 0.8 } else { 0.6 * fine(beside.hypot(y - camera[1]), step) };
                let color = faded(rgb, opacity * shows);
                let width = if major { chunk } else { small };
                pen.line(line.point(s.from, y), line.point(s.to, y), color, width, major);
            }
        }
    }
}

/// The edges of walls and lines: along the top, the bottom when it is near the player or the
/// ground, and upright at both ends.
fn frame(pen: &mut Pen<'_>, c: &Config, line: Line, strips: &[Strip], color: u32) {
    let (Some(first), Some(last)) = (strips.first(), strips.last()) else { return };
    let color = faded(color, c.opacity.max(0.5));
    let width = c.frame_width;
    stepped(pen, line, strips, |s| (s.from, s.to, s.top), color, width, true);
    // The bottom of the world is under the ground, and a ground line stands for it.
    if c.height == Height::Around || (c.height == Height::Ground && !c.ground_line) {
        stepped(pen, line, strips, |s| (s.from, s.to, s.bottom), color, width, true);
    }
    for (along, s) in [(first.from, first), (last.to, last)] {
        pen.line(line.point(along, s.bottom), line.point(along, s.top), color, width, true);
    }
}

/// A low fence on the ground, with a taller post at every chunk and, at the ends of a wall, one up
/// to the sky to find it by.
#[allow(clippy::too_many_arguments)]
fn fence(pen: &mut Pen<'_>, c: &Config, line: Line, w: &Wall, strips: &[Strip], runs: &[Run], color: u32) {
    let rgb = color & 0x00ff_ffff;
    let opacity = c.opacity * f64::from(color >> 24) / 255.0;
    let color = faded(color, c.opacity);
    let [start, end] = ends(w);
    let fill = faded(rgb | 0xff00_0000, (c.fill * 3.0).min(0.6));
    for s in strips {
        let corners = corners(line, s);
        pen.fill(corners, fill);
        if let Some(step) = c.upright {
            pen.grid(corners, uv(s, start, Some(step), None), rgb, c.line_width, opacity * 0.7, false);
        }
    }
    stepped(pen, line, strips, |s| (s.from, s.to, s.top), color, c.line_width as f32, false);
    stepped(pen, line, runs, |r| (r.from, r.to, r.ground + SKIN), color, c.frame_width, true);
    let ground =
        |along: f64| runs.iter().find(|r| along <= r.to).or_else(|| runs.last()).map_or(pen.eye.feet, |r| r.ground);
    let posts: Vec<(f64, f64)> = (w.from..=w.to).map(|k| f64::from(k) * 16.0).map(|a| (a, ground(a))).collect();
    for (along, y) in posts {
        if c.posts && (along == start || along == end) {
            pen.line(line.point(along, y), line.point(along, pen.eye.heights[1]), color, c.frame_width, true);
        } else {
            let top = y + c.fence_height + 1.5;
            pen.line(line.point(along, y), line.point(along, top), color, c.chunk_width as f32, false);
        }
    }
}

/// The sides between the player's own chunks, dim: a line on the ground and a post at each chunk.
fn inner(pen: &mut Pen<'_>, c: &Config, s: &State, dim: &str, w: &Wall, color: u32) {
    let line = Line::of(w);
    let (runs, known) = runs(s, dim, w, c.follow, &pen.eye);
    let color = faded(color, c.opacity * 0.45);
    if known {
        stepped(pen, line, &runs, |r| (r.from, r.to, r.ground + SKIN), color, 1.0, false);
    }
    let strips = strips(c, &pen.eye, w, &runs);
    for along in (w.from..=w.to).map(|k| f64::from(k) * 16.0) {
        let Some(s) = strips.iter().find(|s| along <= s.to).or_else(|| strips.last()) else { return };
        pen.line(line.point(along, s.bottom), line.point(along, s.top), color, 1.0, false);
    }
}

/// An area whose shape is not known yet: its bounds, dashed and dim.
fn dashes(pen: &mut Pen<'_>, from: [f64; 3], to: [f64; 3], color: u32, width: f32) {
    let length = (0..3).map(|i| (to[i] - from[i]).powi(2)).sum::<f64>().sqrt();
    let count = (length / 8.0).ceil().clamp(1.0, 24.0);
    let at = |t: f64| std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t / count);
    for k in 0..count as u32 {
        pen.line(at(f64::from(k)), at(f64::from(k) + 0.5), color, width, true);
    }
}

pub fn draw(r: &Registry, s: &State, dim: &str, eye: Eye, scene: &mut Scene) {
    if !r.is_on(ID) || !s.is_built(dim) {
        return;
    }
    let c = Config::read(r);
    let mut pen = Pen { eye, through: c.through, scene, lines: 0, quads: 0 };
    // The nearest first: what does not fit a frame is what is farthest.
    let mut walls: Vec<(f64, &Wall, bool)> = s
        .walls()
        .iter()
        .map(|w| (w, false))
        .chain(s.inner().iter().filter(|_| c.inner).map(|w| (w, true)))
        .map(|(w, inside)| (wall_distance(eye.camera, w), w, inside))
        .filter(|&(d, ..)| c.distance == 0.0 || d <= c.distance)
        .collect();
    walls.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, w, inside) in walls {
        let Some(color) = c.color(w.whose) else { continue };
        if inside {
            inner(&mut pen, &c, s, dim, w, color);
            continue;
        }
        let line = Line::of(w);
        let (runs, known) = if c.needs_ground() { runs(s, dim, w, c.follow, &eye) } else { (Vec::new(), false) };
        let strips = strips(&c, &eye, w, &runs);
        let [start, _] = ends(w);
        match c.style {
            Style::Fence => fence(&mut pen, &c, line, w, &strips, &runs, color),
            Style::Wall => wall(&mut pen, &c, line, start, &strips, color),
            Style::Lines => lines(&mut pen, &c, line, start, &strips, color),
        }
        if c.style != Style::Fence {
            frame(&mut pen, &c, line, &strips, color);
            if c.ground_line && known {
                let color = faded(color, c.opacity.max(0.5));
                stepped(&mut pen, line, &runs, |r| (r.from, r.to, r.ground + SKIN), color, c.frame_width, true);
            }
        }
    }
    let Some(color) = c.yours else { return };
    let [low, high] = eye.heights;
    let color = faded(color, c.opacity * 0.6);
    for a in s.unsure() {
        let (x0, z0) = (f64::from(a.min.0) * 16.0, f64::from(a.min.1) * 16.0);
        let (x1, z1) = (f64::from(a.max.0 + 1) * 16.0, f64::from(a.max.1 + 1) * 16.0);
        let corners = [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
        for (k, &[x, z]) in corners.iter().enumerate() {
            let [nx, nz] = corners[(k + 1) % 4];
            for y in [low, high, eye.camera[1].clamp(low, high)] {
                dashes(&mut pen, [x, y, z], [nx, y, nz], color, c.frame_width);
            }
            dashes(&mut pen, [x, low, z], [x, high, z], color, c.frame_width);
        }
    }
}

#[cfg(test)]
#[path = "claim_draw_tests.rs"]
mod tests;
