//! Target ESP: three droplets of light circle the entity being fought, each on its own tilted
//! orbit, trailing a tail (colour, speed, orbit radius, droplet size, tail length, glow); the
//! drawing is Mors' own (`glow.wgsl`, `spark.wgsl`: light added to the picture, hidden by walls).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Look, Scene, Sprite, argb},
    setting::Setting,
};
use std::f64::consts::TAU;

pub const ID: &str = "target_esp";

/// The droplets' orbits, tilted from level.
const TILTS: [f64; 3] = [0.0, std::f64::consts::FRAC_PI_6, -std::f64::consts::FRAC_PI_6];
/// Sprites along a tail.
const TAIL: usize = 14;
/// A target fades in and out over this long.
const FADE_MS: f64 = 220.0;

pub fn info() -> Info {
    Info::new(ID, "Target ESP", Category::Render, "Droplets of light circle what you fight.")
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::float("speed", "Speed", 1.0, 0.0, 4.0, 0.05).unit("×"))
        .setting(Setting::float("orbit", "Orbit radius", 1.0, 0.6, 1.6, 0.05).unit("×"))
        .setting(Setting::float("size", "Droplet size", 0.12, 0.04, 0.4, 0.01).unit(" m"))
        .setting(Setting::float("tail", "Tail length", 2.0, 0.0, 6.0, 0.1).unit("×"))
        .setting(Setting::float("glow", "Glow", 1.0, 0.0, 3.0, 0.05).unit("×"))
        .setting(
            Setting::float("remember", "Last hit for", 3.0, 0.0, 10.0, 0.5)
                .unit(" s")
                .help("Without an aura, what you hit stays the target this long."),
        )
}

/// The target this frame: its box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: u32,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Default)]
pub struct State {
    /// The entity hit last and when (ms).
    pub hit: Option<(u32, u64)>,
    /// The target shown and since when; the last one, fading out, and when it went.
    shown: Option<(Target, u64)>,
    gone: Option<(Target, u64)>,
}

impl State {
    /// What the player hit (each Attack).
    pub fn attacked(&mut self, id: u32, now_ms: u64) {
        self.hit = Some((id, now_ms));
    }

    /// The last hit, if still within `remember_ms`.
    pub fn recent(&self, now_ms: u64, remember_ms: u64) -> Option<u32> {
        self.hit.filter(|&(_, at)| now_ms.saturating_sub(at) <= remember_ms).map(|(id, _)| id)
    }

    /// This frame's target (or none): the one shown follows it, fading in and out.
    pub fn follow(&mut self, target: Option<Target>, now_ms: u64) {
        match (target, self.shown) {
            (Some(t), Some((s, since))) if t.id == s.id => self.shown = Some((t, since)),
            (Some(t), was) => {
                if let Some((s, _)) = was {
                    self.gone = Some((s, now_ms));
                }
                self.shown = Some((t, now_ms));
            }
            (None, Some((s, _))) => {
                self.gone = Some((s, now_ms));
                self.shown = None;
            }
            (None, None) => {}
        }
    }
}

/// Settings read once a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: u32,
    pub speed: f64,
    pub orbit: f64,
    pub size: f64,
    pub tail: f64,
    pub glow: f64,
}

impl Style {
    pub fn from(r: &Registry) -> Style {
        Style {
            color: r.color(ID, "color"),
            speed: r.float(ID, "speed"),
            orbit: r.float(ID, "orbit"),
            size: r.float(ID, "size"),
            tail: r.float(ID, "tail"),
            glow: r.float(ID, "glow"),
        }
    }
}

/// Where the three droplets' heads are, `seconds` into the show: around the box's middle
/// (a little above half its height), out of its way.
pub fn heads(t: &Target, look: &Style, seconds: f64) -> [[f64; 3]; 3] {
    let o = shown_orbit(t, look, seconds);
    std::array::from_fn(|i| o.at(i, o.angle(i, seconds)))
}

struct Orbit {
    centre: [f64; 3],
    radius: f64,
    node: f64,
    turn: f64,
}

fn orbit(t: &Target, look: &Style) -> Orbit {
    let width = (t.max[0] - t.min[0]).max(t.max[2] - t.min[2]).clamp(0.0, 16.0);
    let height = (t.max[1] - t.min[1]).clamp(0.0, 32.0);
    let centre = [(t.min[0] + t.max[0]) / 2.0, t.min[1] + height * 0.55, (t.min[2] + t.max[2]) / 2.0];
    // Clear of the box's corners, with room for the droplet; a tall target gets a little more.
    let radius = (width * 0.5 * std::f64::consts::SQRT_2 + look.size * 1.5 + 0.12 + height * 0.04) * look.orbit;
    Orbit { centre, radius: radius.max(0.25), node: 0.0, turn: 0.0 }
}

impl Orbit {
    fn angle(&self, i: usize, seconds: f64) -> f64 {
        seconds * self.turn + TAU * i as f64 / 3.0
    }

    /// The point `angle` round droplet `i`'s orbit.
    fn at(&self, i: usize, angle: f64) -> [f64; 3] {
        let (cn, sn) = (self.node.cos(), self.node.sin());
        let (ct, st) = (TILTS[i].cos(), TILTS[i].sin());
        let e1 = [cn, 0.0, sn];
        let e2 = [-sn * ct, st, cn * ct];
        let (c, s) = (angle.cos() * self.radius, angle.sin() * self.radius);
        [0, 1, 2].map(|k| self.centre[k] + e1[k] * c + e2[k] * s)
    }
}

fn shown_orbit(t: &Target, look: &Style, seconds: f64) -> Orbit {
    let mut o = orbit(t, look);
    // About one round in 2.9 s at speed 1; the orbits' axis turns once in 40 s.
    o.turn = TAU * 0.35 * look.speed;
    o.node = TAU * seconds * look.speed / 40.0;
    o
}

/// The droplets of one target at `strength` (0..1).
fn droplets(t: &Target, look: &Style, eye: [f64; 3], seconds: f64, strength: f64, scene: &mut Scene) {
    let o = shown_orbit(t, look, seconds);
    let far = (0..3).map(|k| (o.centre[k] - eye[k]).powi(2)).sum::<f64>().sqrt();
    // Fading out between 40 and 56 blocks.
    let strength = strength * (1.0 - ((far - 40.0) / 16.0).clamp(0.0, 1.0));
    if strength <= 0.01 {
        return;
    }
    let size = look.size;
    // The tail's arc: its length in droplets over the orbit, at most about 100°.
    let arc = (look.tail * size * 3.0 / o.radius).min(1.7);
    for i in 0..3 {
        let head = o.angle(i, seconds);
        let at = o.at(i, head);
        if look.glow > 0.0 {
            let a = (0.22 * look.glow).min(0.7) * strength;
            scene.sprites.push(Sprite::facing(
                Look::Glow,
                eye,
                at,
                size * 5.0,
                argb(look.color, Some((a * 255.0) as u8)),
            ));
        }
        if arc > 0.0 {
            for j in (1..=TAIL).rev() {
                let f = j as f64 / TAIL as f64;
                let p = o.at(i, head - arc * f);
                let a = (1.0 - f).powf(1.5) * 0.55 * strength;
                let half = size * (1.0 - 0.65 * f) * 1.6;
                scene.sprites.push(Sprite::facing(Look::Glow, eye, p, half, argb(look.color, Some((a * 255.0) as u8))));
            }
        }
        scene.sprites.push(Sprite::facing(
            Look::Spark,
            eye,
            at,
            size * 1.8,
            argb(look.color, Some((strength * 255.0) as u8)),
        ));
    }
}

pub fn draw(r: &Registry, state: &State, eye: [f64; 3], now_ms: u64, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let look = Style::from(r);
    let seconds = (now_ms % 3_600_000) as f64 / 1000.0;
    if let Some((t, since)) = state.shown {
        let s = (now_ms.saturating_sub(since) as f64 / FADE_MS).min(1.0);
        droplets(&t, &look, eye, seconds, s * s * (3.0 - 2.0 * s), scene);
    }
    if let Some((t, went)) = state.gone {
        let s = 1.0 - (now_ms.saturating_sub(went) as f64 / FADE_MS).min(1.0);
        if s > 0.0 {
            droplets(&t, &look, eye, seconds, s * s * (3.0 - 2.0 * s), scene);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zombie() -> Target {
        Target { id: 7, min: [-0.3, 64.0, -0.3], max: [0.3, 65.95, 0.3] }
    }

    fn style() -> Style {
        Style { color: 0xff9a4dff, speed: 1.0, orbit: 1.0, size: 0.12, tail: 2.0, glow: 1.0 }
    }

    #[test]
    fn droplets_circle_clear_of_the_box() {
        let t = zombie();
        // The box's corners are 0.42 from its axis; a droplet is 0.12 across.
        for second in [0.0, 0.7, 3.3, 11.0, 29.0] {
            for (i, h) in heads(&t, &style(), second).iter().enumerate() {
                let out = (h[0] * h[0] + h[2] * h[2]).sqrt();
                assert!(out > 0.42 + 0.12, "droplet {i} at {second} s is {out} from the axis");
                assert!(h[1] > t.min[1] && h[1] < t.max[1], "beside the body, not above or under it");
            }
        }
        let [a, b, _] = heads(&t, &style(), 0.0);
        assert!((0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>() > 0.25, "spread round the orbit");
    }

    #[test]
    fn a_new_target_fades_in_and_the_old_one_out() {
        let mut s = State::default();
        let z = zombie();
        s.follow(Some(z), 0);
        let other = Target { id: 8, ..z };
        s.follow(Some(other), 100);
        assert_eq!(s.shown.map(|(t, at)| (t.id, at)), Some((8, 100)));
        assert_eq!(s.gone.map(|(t, at)| (t.id, at)), Some((7, 100)));
        s.follow(None, 200);
        assert!(s.shown.is_none());
        assert_eq!(s.gone.map(|(t, _)| t.id), Some(8));
    }

    #[test]
    fn the_last_hit_is_kept_for_a_while() {
        let mut s = State::default();
        s.attacked(5, 1000);
        assert_eq!(s.recent(3000, 3000), Some(5));
        assert_eq!(s.recent(4500, 3000), None);
    }
}
