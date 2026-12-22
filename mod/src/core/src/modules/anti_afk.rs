//! Anti AFK: once the player has left the keys and the mouse alone for a while (a random start
//! delay), the module plays a little now and then, so a server's idle check sees someone at the
//! keyboard. Wander: small eased turns and short walks within a block, at random moments. Routine:
//! a spinning view, jumps, sneaks, strafes. Either swings the arm and sends chat lines from its
//! list, and can switch hotbar slots. Any key or mouse move of the player's own ends it.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "anti_afk";

pub fn info() -> Info {
    Info::new(
        ID,
        "Anti AFK",
        Category::Player,
        "Plays a little while you are away, so the server sees you at the keyboard.",
    )
    .setting(
        Setting::choice("mode", "Mode", &["wander", "routine"], "wander")
            .help("Wander: small turns and steps. Routine: spin, jumps, sneaks, strafes."),
    )
    .setting(Setting::int("delay_min", "Start after min", 30, 1, 300).unit(" s"))
    .setting(Setting::int("delay_max", "Start after max", 40, 1, 300).unit(" s"))
    .setting(
        Setting::bool("screens", "Behind screens", true)
            .help("Also behind any open screen (menus, chests, chat, pause)."),
    )
    .setting(Setting::bool("fights", "Wait for fights", false).help("Keeps still while Kill Aura fights."))
    .setting(Setting::int("pause", "Longest pause", 5, 1, 30).unit(" s").group("Wander"))
    .setting(Setting::bool("turn", "Turn", true).group("Wander"))
    .setting(Setting::int("yaw", "Largest yaw turn", 20, 1, 180).unit("°").group("Wander"))
    .setting(Setting::int("pitch", "Largest pitch turn", 8, 1, 90).unit("°").group("Wander"))
    .setting(Setting::bool("walk", "Walk", true).group("Wander"))
    .setting(
        Setting::bool("keep_close", "Keep close", true)
            .group("Wander")
            .help("Walks and turns back to where the wait ended."),
    )
    .setting(
        Setting::bool("careful", "Careful", false).group("Wander").help("Walks sneaking, so no edge is walked off."),
    )
    .setting(Setting::bool("jump", "Jump", true))
    .setting(Setting::bool("swing", "Swing", false))
    .setting(Setting::bool("sneak", "Sneak", false).group("Routine"))
    .setting(Setting::int("sneak_ticks", "Sneak time", 5, 1, 100).unit(" ticks").group("Routine"))
    .setting(Setting::bool("strafe", "Strafe", false).group("Routine"))
    .setting(Setting::bool("spin", "Spin", true).group("Routine"))
    .setting(Setting::int("spin_speed", "Spin speed", 7, 1, 30).unit("°/tick").group("Routine"))
    .setting(Setting::int("spin_pitch", "Spin pitch", 0, -90, 90).unit("°").group("Routine"))
    .setting(
        Setting::bool("hotbar", "Switch hotbar", false)
            .group("Hotbar")
            .help("Selects another hotbar slot now and then."),
    )
    .setting(Setting::int("hotbar_every", "Switch every", 5, 1, 120).unit(" s").group("Hotbar"))
    .setting(Setting::bool("hotbar_random", "Random slot", true).group("Hotbar"))
    .setting(Setting::bool("messages", "Send messages", false).group("Chat").help("Mind the server's spam rules."))
    .setting(Setting::bool("random", "Random message", false).group("Chat"))
    .setting(Setting::int("every", "Message every", 60, 5, 600).unit(" s").group("Chat"))
    .setting(Setting::list("lines", "Messages", &[]).group("Chat"))
}

impl Settings {
    pub fn from(r: &Registry) -> Settings {
        let int = |id: &str| r.int(ID, id) as i32;
        Settings {
            enabled: r.is_on(ID),
            mode: if r.choice(ID, "mode") == "routine" { Mode::Routine } else { Mode::Wander },
            delay_min: int("delay_min"),
            delay_max: int("delay_max"),
            screens: r.bool(ID, "screens"),
            fights: r.bool(ID, "fights"),
            pause: int("pause"),
            turn: r.bool(ID, "turn"),
            yaw: int("yaw"),
            pitch: int("pitch"),
            walk: r.bool(ID, "walk"),
            keep_close: r.bool(ID, "keep_close"),
            careful: r.bool(ID, "careful"),
            jump: r.bool(ID, "jump"),
            swing: r.bool(ID, "swing"),
            sneak: r.bool(ID, "sneak"),
            sneak_ticks: int("sneak_ticks"),
            strafe: r.bool(ID, "strafe"),
            spin: r.bool(ID, "spin"),
            spin_speed: int("spin_speed"),
            spin_pitch: int("spin_pitch"),
            messages: r.bool(ID, "messages"),
            random: r.bool(ID, "random"),
            every: int("every"),
            lines: r
                .list(ID, "lines")
                .iter()
                .map(|l| l.chars().take(LONGEST_LINE).collect())
                .take(MOST_LINES)
                .collect(),
        }
    }
}

/// How the mod keeps the player busy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Small turns and steps at random moments, as someone shifting in their chair.
    #[default]
    Wander,
    /// A spinning view, jumps, sneaks, strafes.
    Routine,
}

/// A number setting: its line, range, step and slider.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub min: i32,
    pub max: i32,
    pub step: i32,
}

impl Range {
    pub fn clamp(self, n: i32) -> i32 {
        let n = n.clamp(self.min, self.max);
        self.min + (n - self.min + self.step / 2) / self.step * self.step
    }
    /// The value for a slider at `t` (0 to 1).
    pub fn at(self, t: f32) -> i32 {
        self.clamp(self.min + (t.clamp(0.0, 1.0) * (self.max - self.min) as f32).round() as i32)
    }
    /// The slider's place for a value.
    pub fn slider(self, n: i32) -> f32 {
        (self.clamp(n) - self.min) as f32 / (self.max - self.min).max(1) as f32
    }
}

/// Seconds without input before the mod starts (the shortest and the longest wait).
pub const DELAY: Range = Range { min: 1, max: 300, step: 1 };
/// Wander: the longest pause between two moves, in seconds (each pause is 1 s to 1 s plus this).
pub const PAUSE: Range = Range { min: 1, max: 30, step: 1 };
/// Wander: the largest turn of one move, degrees.
pub const YAW: Range = Range { min: 1, max: 180, step: 1 };
pub const PITCH: Range = Range { min: 1, max: 90, step: 1 };
/// Routine: ticks a sneak is held.
pub const SNEAK: Range = Range { min: 1, max: 100, step: 1 };
/// Routine: the spin's speed in degrees a tick, and the pitch it looks at.
pub const SPIN: Range = Range { min: 1, max: 30, step: 1 };
pub const SPIN_PITCH: Range = Range { min: -90, max: 90, step: 5 };
/// Seconds between two chat lines.
pub const EVERY: Range = Range { min: 5, max: 600, step: 5 };

/// What the player keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub mode: Mode,
    pub delay_min: i32,
    pub delay_max: i32,
    /// Behind any open screen too (menus, containers, the chat, the pause
    /// menu), not only with nothing open.
    pub screens: bool,
    /// Waits while Kill Aura fights.
    pub fights: bool,
    // Wander.
    pub pause: i32,
    pub turn: bool,
    pub yaw: i32,
    pub pitch: i32,
    pub walk: bool,
    /// The walk and the view come back to where the wait ended.
    pub keep_close: bool,
    /// Walks sneaking, so no edge is walked off.
    pub careful: bool,
    // Both.
    pub jump: bool,
    pub swing: bool,
    // Routine.
    pub sneak: bool,
    pub sneak_ticks: i32,
    pub strafe: bool,
    pub spin: bool,
    pub spin_speed: i32,
    pub spin_pitch: i32,
    // Chat.
    pub messages: bool,
    /// A line at random instead of one after another.
    pub random: bool,
    pub every: i32,
    pub lines: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: Mode::Wander,
            delay_min: 30,
            delay_max: 40,
            screens: true,
            fights: false,
            pause: 5,
            turn: true,
            yaw: 20,
            pitch: 8,
            walk: true,
            keep_close: true,
            careful: false,
            jump: true,
            swing: false,
            sneak: false,
            sneak_ticks: 5,
            strafe: false,
            spin: true,
            spin_speed: 7,
            spin_pitch: 0,
            messages: false,
            random: false,
            every: 60,
            lines: Vec::new(),
        }
    }
}

impl Settings {
    /// The start delay's range in ticks, the shorter first whichever slider holds it.
    fn delay_ticks(&self) -> (u64, u64) {
        let (a, b) = (self.delay_min.min(self.delay_max), self.delay_min.max(self.delay_max));
        (a.max(1) as u64 * 20, b.max(1) as u64 * 20)
    }
}

/// The most chat lines kept, and the longest (a chat message's own limit).
pub const MOST_LINES: usize = 32;
const LONGEST_LINE: usize = 256;

/// Chat lines from text: one a line, or split by `|`; blank ones dropped.
pub fn split_lines(text: &str) -> Vec<String> {
    text.split(['\n', '\r', '|'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| l.chars().take(LONGEST_LINE).collect())
        .take(MOST_LINES)
        .collect()
}

/// A small random generator (xorshift), seeded from the clock.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// 0 to `n - 1` (0 for `n` 0).
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
    /// 0 to 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// One time in `n`.
    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}

impl Default for Rng {
    fn default() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        Self::new(t ^ 0x9e37_79b9_7f4a_7c15)
    }
}

/// An angle in -180..180.
pub fn wrap180(a: f32) -> f32 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// What the player did and where they are, this tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// The mod may play now: on, in a world, alive, no screen it waits for.
    pub allowed: bool,
    /// A key or mouse move of the player's own since the last tick.
    pub touched: bool,
    /// Feet, x and z.
    pub at: [f64; 2],
    pub yaw: f32,
    pub pitch: f32,
    /// On a mount: no walking, and never a sneak (it would get off).
    pub riding: bool,
}

/// The movement input of the next tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    /// -1 to 1 (back to forward).
    pub forward: f32,
    /// -1 to 1 (right to left).
    pub strafe: f32,
    pub jump: bool,
    pub sneak: bool,
}

/// What the mod does this tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    /// The next tick's movement keys.
    pub push: Option<Push>,
    pub swing: bool,
    pub say: Option<String>,
}

/// The view's turn under way, drawn frame by frame: from one look to another
/// in `time` seconds, eased in and out (smoothstep), `took` seconds of it done.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    from: (f32, f32),
    to: (f32, f32),
    time: f32,
    took: f32,
}

/// Routine's spin: degrees a second, and the pitch it settles at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spin {
    speed: f32,
    pitch: f32,
}

/// A turn's speed, degrees a second: a calm hand on the mouse.
const TURN_SPEED: (f32, f32) = (80.0, 300.0);
/// The shortest a turn takes, seconds.
const TURN_LEAST: f32 = 0.12;

/// The walk under way: the point it goes to and the ticks left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Walk {
    to: [f64; 2],
    left: u32,
    jump: bool,
}

/// Where the player stood and looked as the wait ended.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Origin {
    at: [f64; 2],
    yaw: f32,
    pitch: f32,
}

/// Farther than this from where it began, "keep close" walks back (blocks).
const DRIFT: f64 = 0.75;
/// Nearer than this, a walk is there.
const THERE: f64 = 0.1;
/// Routine: the strafe changes sides this often (ticks).
const STRAFE_TICKS: u32 = 20;

/// The mod, one step a tick.
#[derive(Clone, Debug, Default)]
pub struct Afk {
    rng: Rng,
    /// Ticks without input, and how many the wait is this time.
    idle: u64,
    delay: Option<u64>,
    origin: Option<Origin>,
    /// Wander: ticks to the next turn and the next walk.
    next_turn: u64,
    next_walk: u64,
    turn: Option<Turn>,
    spin: Option<Spin>,
    walk: Option<Walk>,
    /// Routine.
    jumped: bool,
    sneak_held: u32,
    strafe_left: u32,
    strafe_right: bool,
    /// Ticks to the next chat line, and the last line said.
    say_in: u64,
    said: Option<usize>,
}

impl Afk {
    pub fn with_rng(rng: Rng) -> Self {
        Self { rng, ..Self::default() }
    }
    /// Whether the mod is playing (the wait is over).
    pub fn playing(&self) -> bool {
        self.origin.is_some()
    }
    /// One frame, `dt` seconds after the last: the look the view turns to, while a
    /// turn or a spin is under way.
    pub fn frame(&mut self, yaw: f32, pitch: f32, dt: f32) -> Option<(f32, f32)> {
        let dt = dt.clamp(0.0, 0.1);
        if let Some(sp) = self.spin {
            let step = sp.speed * dt;
            return Some((yaw + step, (pitch + (sp.pitch - pitch).clamp(-step, step)).clamp(-90.0, 90.0)));
        }
        let t = self.turn.as_mut()?;
        t.took += dt;
        let p = (t.took / t.time.max(1e-3)).min(1.0);
        let e = p * p * (3.0 - 2.0 * p);
        let look = (t.from.0 + wrap180(t.to.0 - t.from.0) * e, (t.from.1 + (t.to.1 - t.from.1) * e).clamp(-90.0, 90.0));
        if p >= 1.0 {
            self.turn = None;
        }
        Some(look)
    }
    /// The player took the mouse: the turn under way stops at once.
    pub fn let_go(&mut self) {
        self.turn = None;
        self.spin = None;
    }
    /// The wait starts again.
    fn reset(&mut self) {
        *self = Self { rng: self.rng.clone(), said: self.said, ..Self::default() };
    }
    /// One tick.
    pub fn step(&mut self, s: &Settings, seen: Seen) -> Doing {
        if !seen.allowed || seen.touched {
            self.reset();
            return Doing::default();
        }
        let (lo, hi) = s.delay_ticks();
        let delay = *self.delay.get_or_insert_with(|| lo + self.rng.below(hi - lo + 1));
        if self.idle < delay {
            self.idle += 1;
            return Doing::default();
        }
        let origin = *self.origin.get_or_insert(Origin { at: seen.at, yaw: seen.yaw, pitch: seen.pitch });
        let mut doing = match s.mode {
            Mode::Wander => self.wander(s, seen, origin),
            Mode::Routine => self.routine(s, seen, origin),
        };
        if seen.riding
            && let Some(p) = doing.push.as_mut()
        {
            *p = Push { jump: p.jump, ..Push::default() };
        }
        doing.say = self.chat(s);
        doing
    }

    /// The next chat line, when one is due.
    fn chat(&mut self, s: &Settings) -> Option<String> {
        if !s.messages || s.lines.is_empty() {
            return None;
        }
        if self.say_in > 0 {
            self.say_in -= 1;
            return None;
        }
        self.say_in = s.every.max(1) as u64 * 20;
        let n = s.lines.len();
        let i = if s.random && n > 1 {
            // Never the same line twice in a row.
            let pick = self.rng.below(n as u64 - 1) as usize;
            match self.said {
                Some(last) if pick >= last => pick + 1,
                _ => pick,
            }
        } else {
            self.said.map_or(0, |last| (last + 1) % n)
        };
        self.said = Some(i);
        Some(s.lines[i].clone())
    }

    /// Ticks to the next Wander move: one second to one plus the longest pause.
    fn pause(&mut self, s: &Settings) -> u64 {
        20 + self.rng.below(s.pause.max(1) as u64 * 20)
    }

    fn wander(&mut self, s: &Settings, seen: Seen, origin: Origin) -> Doing {
        let mut doing = Doing::default();
        let (yaw, pitch) = (seen.yaw, seen.pitch);
        if s.turn {
            if self.next_turn == 0 {
                self.next_turn = self.pause(s);
                let (most_yaw, most_pitch) = (s.yaw as f32, s.pitch as f32);
                let drifted = wrap180(yaw - origin.yaw).hypot(pitch - origin.pitch) >= most_yaw.hypot(most_pitch);
                let target = if s.keep_close && drifted {
                    (yaw + wrap180(origin.yaw - yaw), origin.pitch)
                } else {
                    let mut dy = self.rng.unit() as f32 * most_yaw;
                    let mut dp = self.rng.unit() as f32 * most_pitch;
                    if self.rng.one_in(2) {
                        dy = -dy;
                    }
                    if self.rng.one_in(2) {
                        dp = -dp;
                    }
                    (yaw + dy, (pitch + dp).clamp(-90.0, 90.0))
                };
                let angle = wrap180(target.0 - yaw).hypot(target.1 - pitch);
                let speed = TURN_SPEED.0 + self.rng.unit() as f32 * (TURN_SPEED.1 - TURN_SPEED.0);
                let time = TURN_LEAST + angle / speed;
                self.turn = Some(Turn { from: (yaw, pitch), to: target, time, took: 0.0 });
                doing.swing = s.swing && self.rng.one_in(3);
            } else {
                self.next_turn -= 1;
            }
        }
        if s.walk {
            if self.walk.is_none() {
                if self.next_walk == 0 {
                    self.next_walk = self.pause(s);
                    let far = distance(origin.at, seen.at) >= DRIFT;
                    let to = if s.keep_close && far {
                        origin.at
                    } else {
                        [seen.at[0] + self.rng.unit() * 2.0 - 1.0, seen.at[1] + self.rng.unit() * 2.0 - 1.0]
                    };
                    let jump = s.jump && self.rng.one_in(4);
                    self.walk = Some(Walk { to, left: 2 + self.rng.below(3) as u32, jump });
                    if !s.turn {
                        doing.swing = s.swing && self.rng.one_in(3);
                    }
                } else {
                    self.next_walk -= 1;
                }
            }
            if let Some(w) = self.walk.as_mut() {
                let [strafe, forward] = towards(seen.at, yaw, w.to);
                doing.push = Some(Push { forward, strafe, jump: w.jump, sneak: s.careful });
                w.jump = false;
                w.left = w.left.saturating_sub(1);
                if w.left == 0 || distance(seen.at, w.to) < THERE {
                    self.walk = None;
                }
            }
        } else if s.jump && self.rng.one_in(100) && !self.jumped {
            doing.push = Some(Push { jump: true, ..Push::default() });
        }
        self.jumped = doing.push.is_some_and(|p| p.jump);
        doing
    }

    fn routine(&mut self, s: &Settings, seen: Seen, origin: Origin) -> Doing {
        let mut doing = Doing::default();
        self.spin = s.spin.then_some(Spin { speed: s.spin_speed as f32 * 20.0, pitch: s.spin_pitch as f32 });
        let mut push = Push::default();
        if s.jump {
            push.jump = !self.jumped && self.rng.one_in(100);
            self.jumped = push.jump;
        }
        if s.sneak {
            if (self.sneak_held as i32) < s.sneak_ticks {
                self.sneak_held += 1;
                push.sneak = true;
            } else if self.rng.one_in(100) {
                self.sneak_held = 0;
            }
        }
        if s.strafe {
            if self.strafe_left == 0 {
                self.strafe_right = !self.strafe_right;
                self.strafe_left = STRAFE_TICKS;
            }
            self.strafe_left -= 1;
            push.strafe = if self.strafe_right { -1.0 } else { 1.0 };
        }
        // Pushed off by something, back where it began.
        if s.keep_close && distance(origin.at, seen.at) >= DRIFT * 2.0 {
            [push.strafe, push.forward] = towards(seen.at, seen.yaw, origin.at);
        }
        doing.swing = s.swing && self.rng.one_in(100);
        if push != Push::default() {
            doing.push = Some(push);
        }
        doing
    }
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The movement axes `[strafe, forward]` (each -1, 0 or 1) from `at` toward
/// `to` for a view at `yaw`: the game's forward is (-sin yaw, cos yaw) in x
/// and z, its left (cos yaw, sin yaw). An axis counts once the point lies more
/// than a third of the way along it.
pub fn towards(at: [f64; 2], yaw: f32, to: [f64; 2]) -> [f32; 2] {
    let (dx, dz) = (to[0] - at[0], to[1] - at[1]);
    let len = dx.hypot(dz);
    if len < THERE {
        return [0.0, 0.0];
    }
    let r = f64::from(yaw).to_radians();
    let forward = (-r.sin() * dx + r.cos() * dz) / len;
    let left = (r.cos() * dx + r.sin() * dz) / len;
    let axis = |v: f64| {
        if v > 0.33 {
            1.0
        } else if v < -0.33 {
            -1.0
        } else {
            0.0
        }
    };
    [axis(left), axis(forward)]
}

/// What the module keeps between ticks.
#[derive(Default)]
pub struct State {
    pub afk: Afk,
    /// The keys the next movement input gets.
    pub push: Option<Push>,
    /// The player's own movement keys were down this tick (the movement hook says).
    pub touched: bool,
    /// The sneak key as the movement hook last saw it.
    pub shift_was: Option<bool>,
    /// The view as the module left it after the last tick: any other change is the mouse.
    pub left_look: Option<(f32, f32)>,
    /// Ticks to the next hotbar switch.
    pub hotbar_wait: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(at: [f64; 2], yaw: f32, pitch: f32) -> Seen {
        Seen { allowed: true, touched: false, at, yaw, pitch, riding: false }
    }

    /// Runs `ticks` ticks, moving the player as the pushes would (a fifth of a
    /// block a tick) and turning the view as asked.
    /// The most a frame may turn the view: a Wander turn at its fastest
    /// (smoothstep peaks at 1.5 times the mean), or Routine's default spin.
    const MOST_STEP: f32 = 1.5 * TURN_SPEED.1 / 60.0 + 0.01;

    #[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
    fn run(afk: &mut Afk, s: &Settings, ticks: usize) -> (Vec<Doing>, Vec<Option<(f32, f32)>>, [f64; 2], (f32, f32)) {
        let (mut at, mut look) = ([0.0, 0.0], (0.0f32, 0.0f32));
        let mut out = Vec::new();
        let mut looks = Vec::new();
        for _ in 0..ticks {
            let d = afk.step(s, seen(at, look.0, look.1));
            // Three frames a tick, at 60 frames a second.
            let mut turned = false;
            for _ in 0..3 {
                if let Some(l) = afk.frame(look.0, look.1, 1.0 / 60.0) {
                    let step = wrap180(l.0 - look.0).hypot(l.1 - look.1);
                    assert!(step < MOST_STEP, "a frame turned {step}°");
                    look = l;
                    turned = true;
                }
            }
            looks.push(turned.then_some(look));
            if let Some(p) = d.push {
                let r = f64::from(look.0).to_radians();
                let (f, l) = (f64::from(p.forward) * 0.2, f64::from(p.strafe) * 0.2);
                at[0] += -r.sin() * f + r.cos() * l;
                at[1] += r.cos() * f + r.sin() * l;
            }
            out.push(d);
        }
        (out, looks, at, look)
    }

    #[test]
    fn nothing_happens_before_the_start_delay_and_input_starts_the_wait_again() {
        let s = Settings { delay_min: 2, delay_max: 2, ..Settings::default() };
        let mut afk = Afk::with_rng(Rng::new(7));
        for _ in 0..40 {
            assert_eq!(afk.step(&s, seen([0.0; 2], 0.0, 0.0)), Doing::default());
        }
        assert!(!afk.playing());
        afk.step(&s, seen([0.0; 2], 0.0, 0.0));
        assert!(afk.playing());
        // A key of the player's: back to waiting.
        afk.step(&s, Seen { touched: true, ..seen([0.0; 2], 0.0, 0.0) });
        assert!(!afk.playing());
        assert!((0..40).all(|_| afk.step(&s, seen([0.0; 2], 0.0, 0.0)) == Doing::default()));
        // Not allowed (a screen, dead): nothing either.
        let mut afk = Afk::with_rng(Rng::new(7));
        assert!(
            (0..400).all(|_| afk.step(&s, Seen { allowed: false, ..seen([0.0; 2], 0.0, 0.0) }) == Doing::default())
        );
    }

    #[test]
    fn wander_turns_and_walks_now_and_then_and_keeps_close() {
        let s = Settings { delay_min: 1, delay_max: 1, ..Settings::default() };
        let mut afk = Afk::with_rng(Rng::new(42));
        let (out, looks, at, look) = run(&mut afk, &s, 20 * 120);
        let turns = looks.iter().filter(|l| l.is_some()).count();
        let walks = out.iter().filter(|d| d.push.is_some()).count();
        assert!(turns > 50 && walks > 50, "{turns} {walks}");
        // Not all the time: pauses between the moves.
        assert!(turns < out.len() / 2 && walks < out.len() / 2, "{turns} {walks}");
        // Never far from where it started.
        assert!(distance(at, [0.0, 0.0]) < 2.0, "{at:?}");
        assert!(wrap180(look.0).abs() < 3.0 * s.yaw as f32 && look.1.abs() <= 3.0 * s.pitch as f32, "{look:?}");
        assert!(out.iter().any(|d| d.push.is_some_and(|p| p.jump)));
        assert!(out.iter().all(|d| d.push.is_none_or(|p| !p.sneak)));
    }

    #[test]
    fn wander_without_keeping_close_may_drift_but_each_move_is_small() {
        let s = Settings {
            delay_min: 1,
            delay_max: 1,
            keep_close: false,
            jump: false,
            careful: true,
            ..Settings::default()
        };
        let mut afk = Afk::with_rng(Rng::new(3));
        let (out, looks, _, _) = run(&mut afk, &s, 20 * 60);
        assert!(looks.iter().any(|l| l.is_some()));
        for d in &out {
            if let Some(p) = d.push {
                assert!(p.sneak && !p.jump);
            }
        }
    }

    #[test]
    fn routine_spins_strafes_and_sneaks() {
        let s = Settings {
            mode: Mode::Routine,
            delay_min: 1,
            delay_max: 1,
            sneak: true,
            strafe: true,
            spin_pitch: 30,
            ..Settings::default()
        };
        let mut afk = Afk::with_rng(Rng::new(9));
        let (out, looks, at, look) = run(&mut afk, &s, 20 * 30);
        let playing = &out[20..];
        assert!(looks[20..].iter().all(|l| l.is_some()));
        assert_eq!(look.1, 30.0);
        assert!(playing.iter().any(|d| d.push.is_some_and(|p| p.strafe > 0.0)));
        assert!(playing.iter().any(|d| d.push.is_some_and(|p| p.strafe < 0.0)));
        assert!(playing.iter().take(5).all(|d| d.push.is_some_and(|p| p.sneak)));
        // Jumps now and then, never two ticks in a row.
        let jumps: Vec<bool> = playing.iter().map(|d| d.push.is_some_and(|p| p.jump)).collect();
        assert!(jumps.iter().any(|&j| j));
        assert!(jumps.windows(2).all(|w| !(w[0] && w[1])));
        assert!(distance(at, [0.0, 0.0]) < 3.0, "{at:?}");
    }

    #[test]
    fn a_turn_eases_in_and_out_frame_by_frame_and_the_mouse_stops_it() {
        let mut afk =
            Afk { turn: Some(Turn { from: (0.0, 0.0), to: (20.0, -8.0), time: 0.3, took: 0.0 }), ..Afk::default() };
        let mut look = (0.0f32, 0.0f32);
        let mut steps = Vec::new();
        while let Some(l) = afk.frame(look.0, look.1, 1.0 / 60.0) {
            steps.push(l.0 - look.0);
            look = l;
        }
        assert_eq!(steps.len(), 18);
        assert!((look.0 - 20.0).abs() < 1e-3 && (look.1 + 8.0).abs() < 1e-3, "{look:?}");
        let middle = steps[steps.len() / 2];
        assert!(steps[0] < middle / 4.0 && steps[steps.len() - 1] < middle / 4.0, "{steps:?}");
        afk.turn = Some(Turn { from: (0.0, 0.0), to: (20.0, 0.0), time: 0.3, took: 0.0 });
        afk.let_go();
        assert_eq!(afk.frame(0.0, 0.0, 1.0 / 60.0), None);
    }

    #[test]
    fn riding_never_walks_or_sneaks() {
        let s = Settings {
            mode: Mode::Routine,
            delay_min: 1,
            delay_max: 1,
            sneak: true,
            strafe: true,
            ..Settings::default()
        };
        let mut afk = Afk::with_rng(Rng::new(5));
        for _ in 0..600 {
            let d = afk.step(&s, Seen { riding: true, ..seen([0.0; 2], 0.0, 0.0) });
            assert!(d.push.is_none_or(|p| !p.sneak && p.forward == 0.0 && p.strafe == 0.0));
        }
    }

    #[test]
    fn chat_lines_come_in_turn_at_the_set_pace() {
        let s = Settings {
            delay_min: 1,
            delay_max: 1,
            messages: true,
            every: 5,
            lines: split_lines("one\ntwo | three\n\n"),
            ..Settings::default()
        };
        assert_eq!(s.lines, ["one", "two", "three"]);
        let mut afk = Afk::with_rng(Rng::new(1));
        let said: Vec<(usize, String)> =
            (0..20 * 17).filter_map(|t| afk.step(&s, seen([0.0; 2], 0.0, 0.0)).say.map(|l| (t, l))).collect();
        let lines: Vec<&str> = said.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(lines, ["one", "two", "three", "one"]);
        assert_eq!(said[1].0 - said[0].0, 101);
        // At random: never the same twice in a row.
        let s = Settings { random: true, every: 5, ..s };
        let mut afk = Afk::with_rng(Rng::new(1));
        let said: Vec<String> = (0..20 * 300).filter_map(|_| afk.step(&s, seen([0.0; 2], 0.0, 0.0)).say).collect();
        assert!(said.len() > 50 && said.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn towards_follows_the_game_axes() {
        // Yaw 0 looks toward +z; its left is +x.
        assert_eq!(towards([0.0; 2], 0.0, [0.0, 1.0]), [0.0, 1.0]);
        assert_eq!(towards([0.0; 2], 0.0, [1.0, 0.0]), [1.0, 0.0]);
        assert_eq!(towards([0.0; 2], 90.0, [-1.0, 0.0]), [0.0, 1.0]);
        assert_eq!(towards([0.0; 2], 0.0, [-1.0, -1.0]), [-1.0, -1.0]);
        assert_eq!(towards([0.0; 2], 0.0, [0.05, 0.0]), [0.0, 0.0]);
    }
}
