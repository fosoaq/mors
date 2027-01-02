//! Kill Aura: the nearest mob or player within reach attacked each time the attack charge is full,
//! as the left mouse button would on an entity under the crosshair (the Attack packet, the swing).
//! Friends are never hit. Options: priority, walls range, max targets, auto switch and swap back,
//! only on click / on look, pause on use, ignore named, babies and tamed, rotate never / on hit /
//! always, ignore open inventory, ignore shields.

pub const PRIORITIES: &[&str] = &["angle", "distance", "health"];
pub const ROTATIONS: &[&str] = &["none", "hit", "always"];

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "kill_aura";

pub fn info() -> Info {
    Info::new(ID, "Kill Aura", Category::Combat, "Hits the nearest target in reach at full charge.")
        .bind("r")
        .setting(
            Setting::float("range", "Range", f64::from(RANGE_DEFAULT), f64::from(RANGE_MIN), f64::from(RANGE_MAX), 0.1)
                .unit(" m"),
        )
        .setting(
            Setting::float("walls_range", "Walls range", 3.5, 0.0, f64::from(RANGE_MAX), 0.1)
                .unit(" m")
                .help("Reach for targets behind blocks.")
                .shown_when("walls", &["on"]),
        )
        .setting(
            Setting::choice("priority", "Priority", PRIORITIES, "angle")
                .help("Which target first: nearest to the crosshair, nearest, or weakest."),
        )
        .setting(
            Setting::int("max_targets", "Max targets", 1, 1, 5)
                .help("Targets hit at each full charge (the others at a weaker charge)."),
        )
        .setting(Setting::bool("players", "Players", true).group("Targets"))
        .setting(Setting::bool("hostile", "Hostile", true).group("Targets"))
        .setting(Setting::bool("passive", "Passive", false).group("Targets").help("Animals, villagers, golems."))
        .setting(Setting::bool("bullets", "Shulker bullets", true).group("Targets"))
        .setting(Setting::bool("ignore_named", "Ignore named", false).group("Targets").help("Mobs with a name tag."))
        .setting(
            Setting::bool("ignore_babies", "Ignore babies", true)
                .group("Targets")
                .help("Young animals and villagers. A baby zombie or any other hostile baby is still hit."),
        )
        .setting(Setting::bool("ignore_tamed", "Ignore tamed", true).group("Targets"))
        .setting(
            Setting::bool("ignore_shield", "Ignore shields", true)
                .group("Targets")
                .help("Not a player blocking with a shield, unless an axe is held or Break shields swaps to one."),
        )
        .setting(
            Setting::bool("break_shield", "Break shields", true)
                .group("Targets")
                .help("Swap to a hotbar axe against a shield-blocking player."),
        )
        .setting(Setting::bool("walls", "Through walls", false))
        .setting(
            Setting::bool("weapon_only", "Weapon only", false).help("Only with a sword, an axe, a mace or a trident."),
        )
        .setting(
            Setting::bool("auto_switch", "Auto switch", false).help("Takes the hotbar's best weapon for the fight."),
        )
        .setting(
            Setting::bool("swap_back", "Swap back", true)
                .help("The slot held before comes back after the fight.")
                .shown_when("auto_switch", &["on"]),
        )
        .setting(
            Setting::choice("rotate", "Rotate", ROTATIONS, "none")
                .help("Turn the view to the target: never, for each blow, or all the fight."),
        )
        .setting(
            Setting::bool("silent", "Silent", true)
                .help("Only the server sees the turn; your view stays.")
                .shown_when("rotate", &["hit", "always"]),
        )
        .setting(
            Setting::float("jitter", "Aim jitter", 0.0, 0.0, 5.0, 0.25)
                .unit(" deg")
                .help("Small angular variation applied on each turn.")
                .shown_when("rotate", &["hit", "always"]),
        )
        .setting(
            Setting::float("cooldown_min", "Min charge", 1.0, 0.5, 1.0, 0.05)
                .help("Minimum attack cooldown fraction required before swinging."),
        )
        .setting(Setting::bool("only_click", "Only on click", false).help("Only while the attack button is held."))
        .setting(Setting::bool("only_look", "Only on look", false).help("Only the target under the crosshair."))
        .setting(Setting::bool("pause_use", "Pause on use", false).help("Not while eating, drinking or blocking."))
        .setting(
            Setting::bool("pause_mining", "Pause while mining", true)
                .help("Pause attacks while actively breaking a block."),
        )
        .setting(
            Setting::bool("pause_inventory", "Pause in inventory", true)
                .help("Not while a container or the inventory is open."),
        )
        .setting(Setting::bool("crits", "Only critical hits", false).help("Jumps and strikes on the way down."))
        .setting(Setting::bool("afk", "Behind the pause menu", true))
        .setting(
            Setting::int("group", "Wait for a pile", i64::from(GROUP_MIN), i64::from(GROUP_MIN), i64::from(GROUP_MAX))
                .help("Blows start once this many targets are in reach."),
        )
}

impl Settings {
    pub fn from(r: &Registry) -> Settings {
        Settings {
            enabled: r.is_on(ID),
            players: r.bool(ID, "players"),
            hostile: r.bool(ID, "hostile"),
            passive: r.bool(ID, "passive"),
            bullets: r.bool(ID, "bullets"),
            walls: r.bool(ID, "walls"),
            walls_range: r.float(ID, "walls_range") as f32,
            priority: match r.choice(ID, "priority") {
                "distance" => Priority::Distance,
                "health" => Priority::Health,
                _ => Priority::Angle,
            },
            max_targets: r.int(ID, "max_targets").clamp(1, 5) as u32,
            ignore_named: r.bool(ID, "ignore_named"),
            ignore_babies: r.bool(ID, "ignore_babies"),
            ignore_tamed: r.bool(ID, "ignore_tamed"),
            ignore_shield: r.bool(ID, "ignore_shield"),
            break_shield: r.bool(ID, "break_shield"),
            auto_switch: r.bool(ID, "auto_switch"),
            swap_back: r.bool(ID, "swap_back"),
            rotate: match r.choice(ID, "rotate") {
                "hit" => Rotate::Hit,
                "always" => Rotate::Always,
                _ => Rotate::None,
            },
            silent: r.bool(ID, "silent"),
            jitter: r.float(ID, "jitter") as f32,
            cooldown_min: r.float(ID, "cooldown_min").clamp(0.5, 1.0) as f32,
            only_click: r.bool(ID, "only_click"),
            only_look: r.bool(ID, "only_look"),
            pause_use: r.bool(ID, "pause_use"),
            pause_mining: r.bool(ID, "pause_mining"),
            pause_inventory: r.bool(ID, "pause_inventory"),
            weapon_only: r.bool(ID, "weapon_only"),
            afk: r.bool(ID, "afk"),
            crits: r.bool(ID, "crits"),
            range: r.float(ID, "range") as f32,
            group: r.int(ID, "group").clamp(i64::from(GROUP_MIN), i64::from(GROUP_MAX)) as u32,
        }
    }
}

/// The reach a player may set, in blocks from the eyes to the target's box.
/// Vanilla's own is 3 (survival); a server accepts up to its range plus 3.
pub const RANGE_MIN: f32 = 1.0;
pub const RANGE_MAX: f32 = 6.0;
pub const RANGE_DEFAULT: f32 = 3.0;

/// Ticks between a full charge and the blow: a player's reaction, spread a
/// little so no two blows are alike.
const STRIKE_DELAY: [u32; 5] = [1, 3, 2, 0, 2];
/// The fewest ticks between two blows, for a weapon that charges at once.
const MIN_GAP: u32 = 2;

/// What the player keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The mod attacks at all (the key flips it).
    pub enabled: bool,
    pub players: bool,
    pub hostile: bool,
    /// Animals, villagers, golems: every mob not hostile. Tamed ones never.
    pub passive: bool,
    /// Shulkers' bullets, before any mob: one blow of any charge destroys one.
    pub bullets: bool,
    /// Targets behind blocks count too.
    pub walls: bool,
    /// Only with a sword, an axe, a mace or a trident in the main hand.
    pub weapon_only: bool,
    /// Reach for a target behind blocks (with `walls`).
    pub walls_range: f32,
    pub priority: Priority,
    /// Targets struck at each full charge.
    pub max_targets: u32,
    pub ignore_named: bool,
    pub ignore_babies: bool,
    pub ignore_tamed: bool,
    /// A player blocking with a shield is left alone unless the hand holds an axe.
    pub ignore_shield: bool,
    pub break_shield: bool,
    pub auto_switch: bool,
    pub swap_back: bool,
    pub rotate: Rotate,
    /// The turn is told to the server only (the camera stays).
    pub silent: bool,
    pub jitter: f32,
    pub cooldown_min: f32,
    pub only_click: bool,
    pub only_look: bool,
    pub pause_use: bool,
    pub pause_mining: bool,
    pub pause_inventory: bool,
    /// Keeps hitting behind the pause menu and with the window in the
    /// background; in single player the world then does not pause either.
    pub afk: bool,
    /// Only critical hits: the mod jumps and strikes mobs on the way down.
    pub crits: bool,
    /// Reach in blocks, `RANGE_MIN..=RANGE_MAX`.
    pub range: f32,
    /// Blows start once this many targets are within reach (a farm's mobs
    /// gathered, killed together by a sweep), and go on until none is left.
    /// 1: at once. `GROUP_MIN..=GROUP_MAX`.
    pub group: u32,
}

pub const GROUP_MIN: u32 = 1;
pub const GROUP_MAX: u32 = 16;

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            players: true,
            hostile: true,
            passive: false,
            bullets: true,
            walls: false,
            walls_range: 3.5,
            priority: Priority::Distance,
            max_targets: 1,
            ignore_named: false,
            ignore_babies: false,
            ignore_tamed: true,
            ignore_shield: false,
            break_shield: true,
            auto_switch: false,
            swap_back: true,
            rotate: Rotate::None,
            silent: true,
            jitter: 0.0,
            cooldown_min: 1.0,
            only_click: false,
            only_look: false,
            pause_use: false,
            pause_mining: true,
            pause_inventory: false,
            weapon_only: false,
            afk: true,
            crits: false,
            range: RANGE_DEFAULT,
            group: GROUP_MIN,
        }
    }
}

impl Settings {
    /// Whether an entity of `kind` is one the player wants hit.
    pub fn wants(&self, kind: Kind) -> bool {
        match kind {
            Kind::Player => self.players,
            Kind::Hostile => self.hostile,
            Kind::Passive => self.passive,
        }
    }
}

/// A reach to a tenth of a block, inside the range a player may set.
pub fn clamp_range(r: f32) -> f32 {
    ((r * 10.0).round() / 10.0).clamp(RANGE_MIN, RANGE_MAX)
}
/// The reach for a slider at `t` (0 to 1).
pub fn range_at(t: f32) -> f32 {
    clamp_range(RANGE_MIN + t.clamp(0.0, 1.0) * (RANGE_MAX - RANGE_MIN))
}
/// The group size for a slider at `t` (0 to 1).
pub fn group_at(t: f32) -> u32 {
    let span = (GROUP_MAX - GROUP_MIN) as f32;
    GROUP_MIN + (t.clamp(0.0, 1.0) * span).round() as u32
}
/// The slider's place for a group size.
pub fn group_slider(n: u32) -> f32 {
    (n.clamp(GROUP_MIN, GROUP_MAX) - GROUP_MIN) as f32 / (GROUP_MAX - GROUP_MIN) as f32
}

/// The slider's place for a reach.
pub fn range_slider(r: f32) -> f32 {
    (r - RANGE_MIN) / (RANGE_MAX - RANGE_MIN)
}

/// Which target comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    /// Nearest to the crosshair (the smallest angle).
    Angle,
    Distance,
    /// The least health left.
    Health,
}

/// When the view turns to the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotate {
    None,
    Hit,
    Always,
}

/// What an entity is to the mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Player,
    Hostile,
    Passive,
}

/// An entity around the player, as the game sees it this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The entity's id on the server.
    pub id: u32,
    pub kind: Kind,
    /// From the eyes to the nearest point of its box, in blocks.
    pub distance: f64,
    /// A clear line from the eyes to it.
    pub visible: bool,
    /// Hurt in the last 10 ticks (its `hurt_time`): still invulnerable on the
    /// server, so a blow now would be wasted.
    pub hurt: bool,
    /// Degrees between the view and the direction to it.
    pub angle: f32,
    pub health: f32,
    /// Has a custom name (a name tag).
    pub named: bool,
    pub baby: bool,
    pub tamed: bool,
    /// Blocking with a shield while the hand holds no axe.
    pub shielded: bool,
    /// Under the crosshair.
    pub looked_at: bool,
}

impl Target {
    /// A plain target: seen, unhurt, straight ahead.
    pub fn new(id: u32, kind: Kind, distance: f64) -> Target {
        Target {
            id,
            kind,
            distance,
            visible: true,
            hurt: false,
            angle: 0.0,
            health: 20.0,
            named: false,
            baby: false,
            tamed: false,
            shielded: false,
            looked_at: true,
        }
    }
}

/// The entity to hit: the one hit last while it still counts (a fight is not
/// split between two mobs), else the nearest that counts, players first on a tie.
/// A target still invulnerable from its last hurt (a fall, say) does not count
/// unless `hurt_too`: a blow weaker than that hurt would deal nothing.
pub fn choose(s: &Settings, last: Option<u32>, targets: &[Target], hurt_too: bool) -> Option<u32> {
    let counts = |t: &&Target| counts(s, t) && (hurt_too || !t.hurt);
    if let Some(id) = last
        && targets.iter().filter(counts).any(|t| t.id == id)
    {
        return Some(id);
    }
    targets.iter().filter(counts).min_by(|a, b| rank(s, a, b)).map(|t| t.id)
}

/// Whether target `t` may be hit at all (hurt or not).
pub fn counts(s: &Settings, t: &Target) -> bool {
    let reach = if t.visible { s.range } else { s.range.min(s.walls_range) };
    s.wants(t.kind)
        && t.distance <= f64::from(reach)
        && (t.visible || s.walls)
        && !(s.ignore_named && t.named && t.kind != Kind::Player)
        && !(s.ignore_babies && t.baby && t.kind != Kind::Hostile)
        && !(s.ignore_tamed && t.tamed)
        && !(s.ignore_shield && t.shielded)
        && (!s.only_look || t.looked_at)
}

/// The order targets are taken in: by the priority, then players first, then nearer.
fn rank(s: &Settings, a: &Target, b: &Target) -> std::cmp::Ordering {
    let key = |t: &Target| match s.priority {
        Priority::Angle => f64::from(t.angle),
        Priority::Distance => t.distance,
        Priority::Health => f64::from(t.health),
    };
    key(a)
        .total_cmp(&key(b))
        .then_with(|| (b.kind == Kind::Player).cmp(&(a.kind == Kind::Player)))
        .then_with(|| a.distance.total_cmp(&b.distance))
}

/// Besides `main`, the targets also struck this charge (up to `max_targets` in all), in order.
pub fn others(s: &Settings, main: u32, targets: &[Target]) -> Vec<u32> {
    let mut rest: Vec<&Target> = targets.iter().filter(|t| t.id != main && counts(s, t)).collect();
    rest.sort_by(|a, b| rank(s, a, b));
    rest.into_iter().take(s.max_targets.saturating_sub(1) as usize).map(|t| t.id).collect()
}

/// The hotbar slot of the best weapon (`items`: the hotbar's item ids), if one beats what is held.
pub fn best_weapon(items: &[Option<String>]) -> Option<usize> {
    let score = |i: &str| {
        let tier = ["wooden", "golden", "stone", "copper", "iron", "diamond", "netherite"]
            .iter()
            .position(|t| i.starts_with(&format!("minecraft:{t}_")))
            .map_or(0, |p| p + 1);
        if i.ends_with("_sword") {
            Some(20 + tier)
        } else if i == "minecraft:mace" {
            Some(19)
        } else if i.ends_with("_axe") {
            Some(10 + tier)
        } else if i == "minecraft:trident" {
            Some(9)
        } else {
            None
        }
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(slot, i)| i.as_deref().and_then(score).map(|sc| (sc, std::cmp::Reverse(slot), slot)))
        .max()
        .map(|(_, _, slot)| slot)
}

/// Best axe slot in `items` for breaking shields (`break_shield`).
pub fn best_axe(items: &[Option<String>]) -> Option<usize> {
    let score = |i: &str| {
        if !i.ends_with("_axe") {
            return None;
        }
        let tier = ["wooden", "golden", "stone", "copper", "iron", "diamond", "netherite"]
            .iter()
            .position(|t| i.starts_with(&format!("minecraft:{t}_")))
            .map_or(0, |p| p + 1);
        Some(tier + 1)
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(slot, i)| i.as_deref().and_then(score).map(|sc| (sc, std::cmp::Reverse(slot), slot)))
        .max()
        .map(|(_, _, slot)| slot)
}

/// A shulker's bullet around the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bullet {
    pub id: u32,
    /// From the eyes to the nearest point of its box (`bullet_distance`), in blocks.
    pub distance: f64,
    pub visible: bool,
}

/// Ticks a bullet's flight is looked ahead: the server has it that much
/// further on than the client shows it, once the blow arrives.
const BULLET_LEAD: u32 = 3;
/// The fastest a bullet flies along an axis, in blocks a tick (`ShulkerBullet`'s
/// own clamp): a server saying more is not believed.
const BULLET_SPEED: f64 = 1.0;

/// From `eye` to the box `min..max` flying at `velocity` a tick: the nearest
/// it comes now and in the next `BULLET_LEAD` ticks, so a fast one is struck
/// before it is inside the player.
pub fn bullet_distance(eye: [f64; 3], min: [f64; 3], max: [f64; 3], velocity: [f64; 3]) -> f64 {
    let far = f64::from(RANGE_MAX) + (f64::from(BULLET_LEAD) * BULLET_SPEED) * 2.0;
    // Too far off to come within reach by then (or no box at all).
    if box_distance(eye, min, max) > far || !velocity.iter().all(|v| v.is_finite()) {
        return f64::INFINITY;
    }
    let velocity = velocity.map(|v| v.clamp(-BULLET_SPEED, BULLET_SPEED));
    let at = |t: u32| {
        let by = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|a| p[a] + velocity[a] * f64::from(t)) };
        box_distance(eye, by(min), by(max))
    };
    (0..=BULLET_LEAD).map(at).fold(f64::INFINITY, f64::min)
}

/// Ticks a bullet struck is left alone: the server's news that it is gone
/// takes the ping; one still there after that was missed.
const BULLET_AGAIN: u32 = 5;

/// The bullets struck, until their end is told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bullets {
    /// Each with the ticks left before it may be struck again.
    struck: Vec<(u32, u32)>,
}

impl Bullets {
    /// One step a tick: the bullets to strike now, all at once, nearest first.
    pub fn step(&mut self, s: &Settings, around: &[Bullet]) -> Vec<u32> {
        self.struck.retain_mut(|(_, left)| {
            *left -= 1;
            *left > 0
        });
        let mut out: Vec<&Bullet> = around
            .iter()
            .filter(|b| s.bullets && b.distance <= f64::from(s.range) && (b.visible || s.walls))
            .filter(|b| self.struck.iter().all(|(id, _)| *id != b.id))
            .collect();
        out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        out.into_iter().map(|b| b.id).collect()
    }
    /// The blow on bullet `id` was sent.
    pub fn hit(&mut self, id: u32) {
        self.struck.push((id, BULLET_AGAIN));
    }
}

/// How many targets could be hit now (hurt ones too: they are in the pile).
pub fn in_reach(s: &Settings, targets: &[Target]) -> u32 {
    targets.iter().filter(|t| counts(s, t)).count() as u32
}

/// Waiting for a pile: blows go once `group` targets are within reach, and on
/// until none is left, so the last few of a pile are not left standing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gather {
    clearing: bool,
}

impl Gather {
    /// `around`: targets within reach now. True while blows may go.
    pub fn step(&mut self, group: u32, around: u32) -> bool {
        if around == 0 {
            self.clearing = false;
        } else if around >= group.max(1) {
            self.clearing = true;
        }
        self.clearing
    }
}

/// Ticks the charge waits for a target to come out of its invulnerability (10
/// ticks on the server, and the news of the hurt comes a little late). A mob
/// hurt all the time (crammed in a crowd) is hit after that anyway: a blow
/// stronger than that hurt still deals the difference.
const HURT_PATIENCE: u32 = 12;

/// `choose`, waiting for hurt targets at most `HURT_PATIENCE` ticks in a row.
pub fn choose_patient(s: &Settings, last: Option<u32>, targets: &[Target], waited: &mut u32) -> Option<u32> {
    if let Some(id) = choose(s, last, targets, false) {
        *waited = 0;
        return Some(id);
    }
    let hurt = choose(s, last, targets, true);
    if hurt.is_none() {
        *waited = 0;
        return None;
    }
    *waited += 1;
    if *waited > HURT_PATIENCE { hurt } else { None }
}

/// Ticks from a jump to the first tick of the fall (the sixth tick of a jump
/// still rises a little): a jump this long before the charge is full has it
/// full as the fall starts.
pub const JUMP_LEAD: f32 = 6.0;
/// Ticks before the charge is full that the sprint is held off in the air: a
/// sprinting blow is never critical, and the server hears of a sprint's end
/// with the move before the blow.
pub const SPRINT_LEAD: f32 = 2.0;

/// Ticks after a blow that the fight is still on.
const FIGHT_TICKS: u32 = 40;

/// Whether the mod is fighting: something to hit in reach, or a blow just struck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fight {
    left: u32,
}

impl Fight {
    /// One step a tick.
    pub fn step(&mut self, active: bool, struck: bool, target: bool) {
        self.left = match (active, struck, target) {
            (false, ..) => 0,
            (_, true, _) => FIGHT_TICKS,
            (_, _, true) => self.left.saturating_sub(1).max(1),
            _ => self.left.saturating_sub(1),
        };
    }
    pub fn on(&self) -> bool {
        self.left > 0
    }
}

/// The player's footing, for critical hits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stance {
    pub on_ground: bool,
    /// No blow from here could be critical: in water, on a ladder, riding,
    /// flying, blind, floating down.
    pub barred: bool,
}

/// What critical hits ask of the next tick's movement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leap {
    pub jump: bool,
    pub no_sprint: bool,
}

/// `target`: a mob to strike is in reach (one still invulnerable too);
/// `charged`: whether the charge is full in this many ticks, the hands free.
pub fn leap(s: &Settings, target: bool, stance: Stance, charged: impl Fn(f32) -> bool) -> Leap {
    if !s.crits || !target || stance.barred {
        return Leap::default();
    }
    Leap { jump: stance.on_ground && charged(JUMP_LEAD), no_sprint: !stance.on_ground && charged(SPRINT_LEAD) }
}

/// What the game tells the striker each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The mod is on, the player in a world, alive, with nothing open.
    pub active: bool,
    /// The hands are free and the attack charge is full.
    pub ready: bool,
    /// Strike without the reaction's delay: the fall a critical hit needs is short.
    pub now: bool,
    /// A shulker's bullet was struck this tick (no blow on a mob in the same one).
    pub parried: bool,
    /// The entity `choose` picked.
    pub target: Option<u32>,
}

/// What the mod asks the game to do this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// Attack this entity.
    Attack(u32),
}

/// The striker: one step a tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Striker {
    /// Ticks left before the blow, once the charge is full.
    wait: Option<u32>,
    /// Ticks since the last blow.
    since: u32,
    /// The entity hit last.
    pub last: Option<u32>,
    /// Blows since the mod was turned on.
    pub blows: u32,
}

impl Striker {
    pub fn step(&mut self, seen: Seen) -> Act {
        self.since = self.since.saturating_add(1);
        // Bullets go before any mob; the mob fought before them stays the one
        // to go on with.
        if seen.parried {
            self.wait = None;
            self.since = 0;
            return Act::Nothing;
        }
        let Some(target) = seen.target.filter(|_| seen.active) else {
            self.wait = None;
            if !seen.active {
                self.last = None;
            }
            return Act::Nothing;
        };
        if !seen.ready || self.since < MIN_GAP {
            self.wait = None;
            return Act::Nothing;
        }
        let left = *self.wait.get_or_insert(STRIKE_DELAY[self.blows as usize % STRIKE_DELAY.len()]);
        if left > 0 && !seen.now {
            self.wait = Some(left - 1);
            return Act::Nothing;
        }
        self.wait = None;
        self.since = 0;
        self.last = Some(target);
        self.blows = self.blows.wrapping_add(1);
        Act::Attack(target)
    }
}

/// From `eye` to the nearest point of the box `min..max`; infinite for a box
/// that is none (a server may send any numbers, and `clamp` panics on those).
pub fn box_distance(eye: [f64; 3], min: [f64; 3], max: [f64; 3]) -> f64 {
    if !(0..3).all(|a| eye[a].is_finite() && min[a].is_finite() && max[a].is_finite() && min[a] <= max[a]) {
        return f64::INFINITY;
    }
    (0..3).map(|a| (eye[a] - eye[a].clamp(min[a], max[a])).powi(2)).sum::<f64>().sqrt()
}

/// Nearest point to `eye` on the axis-aligned bounding box `min..max`.
pub fn closest_point(eye: [f64; 3], min: [f64; 3], max: [f64; 3]) -> [f64; 3] {
    if !(0..3).all(|a| eye[a].is_finite() && min[a].is_finite() && max[a].is_finite() && min[a] <= max[a]) {
        return std::array::from_fn(|a| (min[a] + max[a]) * 0.5);
    }
    std::array::from_fn(|a| eye[a].clamp(min[a], max[a]))
}

/// Deterministic micro-jitter applied to `(yaw, pitch)` when `jitter_deg > 0`.
pub fn with_jitter(yaw: f32, pitch: f32, jitter_deg: f32, salt: u32) -> (f32, f32) {
    if jitter_deg.is_nan() || jitter_deg <= 0.0 {
        return (yaw, pitch);
    }
    let h1 = salt.wrapping_mul(0x9E37_79B1) ^ salt.rotate_right(13);
    let h2 = salt.wrapping_mul(0x85EB_CA6B) ^ salt.rotate_left(7);
    let dy = ((h1 & 0xffff) as f32 / 32767.5 - 1.0) * jitter_deg;
    let dp = ((h2 & 0xffff) as f32 / 32767.5 - 1.0) * jitter_deg;
    (yaw + dy, (pitch + dp).clamp(-90.0, 90.0))
}

/// The yaw and pitch (degrees, vanilla's: yaw 0 looks along +z, pitch down
/// is positive) that look from `eye` at `to`.
pub fn look_at(eye: [f64; 3], to: [f64; 3]) -> (f32, f32) {
    let [dx, dy, dz] = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let yaw = (-dx).atan2(dz).to_degrees();
    let pitch = (-dy).atan2(dx.hypot(dz)).to_degrees();
    (yaw as f32, pitch as f32)
}

/// The yaw the view turns to, kept on the same turn as `current` (a view at
/// 710° stays near 710°, not 350°), so the camera does not spin round.
pub fn unwrap_yaw(current: f32, target: f32) -> f32 {
    current + (target - current + 180.0).rem_euclid(360.0) - 180.0
}

/// The mod's state.
#[derive(Default)]
pub struct State {
    pub striker: Striker,
    pub gather: Gather,
    /// What critical hits ask of the movement.
    pub leap: Leap,
    /// A fight going on (Auto Eat keeps out of it).
    pub fight: Fight,
    pub bullets: Bullets,
    /// Ticks the charge has waited for a hurt target (`choose_patient`).
    pub waited: u32,
    /// Auto switch took the weapon from this hotbar slot.
    pub switched_from: Option<usize>,
    /// Jitter counter for deterministic aim variation.
    pub aim_tick: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: u32, kind: Kind, distance: f64) -> Target {
        Target::new(id, kind, distance)
    }

    fn seen(target: Option<u32>, ready: bool) -> Seen {
        Seen { active: true, ready, now: false, parried: false, target }
    }

    #[test]
    fn priority_ignores_and_more_targets() {
        let mut a = target(1, Kind::Hostile, 1.0);
        a.angle = 40.0;
        a.health = 5.0;
        let mut b = target(2, Kind::Hostile, 2.5);
        b.angle = 3.0;
        b.health = 18.0;
        let around = [a, b];
        let s = Settings { priority: Priority::Angle, ..Settings::default() };
        assert_eq!(choose(&s, None, &around, false), Some(2));
        assert_eq!(choose(&Settings { priority: Priority::Distance, ..s.clone() }, None, &around, false), Some(1));
        assert_eq!(choose(&Settings { priority: Priority::Health, ..s.clone() }, None, &around, false), Some(1));
        let shielded = Target { shielded: true, ..target(3, Kind::Player, 1.0) };
        let baby = Target { baby: true, ..target(4, Kind::Passive, 1.0) };
        let named = Target { named: true, ..target(5, Kind::Hostile, 1.0) };
        let s = Settings { ignore_shield: true, ignore_babies: true, ignore_named: true, passive: true, ..s };
        assert_eq!(choose(&s, None, &[shielded, baby, named], false), None);
        let baby_zombie = Target { baby: true, ..target(8, Kind::Hostile, 1.0) };
        assert_eq!(choose(&s, None, &[baby_zombie], false), Some(8), "a hostile baby is still a threat");
        let s = Settings { max_targets: 2, ..s };
        assert_eq!(others(&s, 2, &[a, b, target(6, Kind::Hostile, 2.0)]), vec![6], "by angle: 6 is straight ahead");
        let behind = Target { visible: false, ..target(7, Kind::Hostile, 3.8) };
        let s = Settings { walls: true, range: 4.5, walls_range: 3.5, ..s };
        assert_eq!(choose(&s, None, &[behind], false), None, "past the walls range");
    }

    #[test]
    fn the_best_weapon_in_the_hotbar() {
        let bar: Vec<Option<String>> = [
            None,
            Some("minecraft:iron_axe"),
            Some("minecraft:stone_sword"),
            Some("minecraft:diamond_sword"),
            Some("minecraft:bread"),
        ]
        .into_iter()
        .map(|i| i.map(String::from))
        .collect();
        assert_eq!(best_weapon(&bar), Some(3));
        assert_eq!(best_weapon(&[Some("minecraft:dirt".into())]), None);
    }

    #[test]
    fn the_nearest_wanted_target_within_reach_is_chosen() {
        let s = Settings::default();
        let around = [
            target(1, Kind::Hostile, 2.5),
            target(2, Kind::Hostile, 1.0),
            target(3, Kind::Passive, 0.5),
            target(4, Kind::Hostile, 3.5),
        ];
        assert_eq!(choose(&s, None, &around, false), Some(2));
        let far = [target(4, Kind::Hostile, 3.5), target(5, Kind::Player, 3.1)];
        assert_eq!(choose(&s, None, &far, false), None);
        let s = Settings { range: 4.0, ..s };
        assert_eq!(choose(&s, None, &far, false), Some(5));
    }

    #[test]
    fn unwanted_kinds_and_targets_behind_blocks_are_left_alone() {
        let s = Settings { players: false, ..Settings::default() };
        let hidden = Target { visible: false, ..target(1, Kind::Hostile, 1.0) };
        let around = [hidden, target(2, Kind::Player, 0.5), target(3, Kind::Passive, 1.0)];
        assert_eq!(choose(&s, None, &around, false), None);
        let s = Settings { walls: true, ..s };
        assert_eq!(choose(&s, None, &around, false), Some(1));
        let s = Settings { passive: true, walls: false, ..s };
        assert_eq!(choose(&s, None, &around, false), Some(3));
    }

    #[test]
    fn the_target_hit_last_is_kept_while_it_counts() {
        let s = Settings::default();
        let around = [target(1, Kind::Hostile, 2.0), target(2, Kind::Hostile, 1.0)];
        assert_eq!(choose(&s, Some(1), &around, false), Some(1));
        let gone = [target(1, Kind::Hostile, 3.4), target(2, Kind::Hostile, 1.0)];
        assert_eq!(choose(&s, Some(1), &gone, false), Some(2));
    }

    #[test]
    fn a_target_still_invulnerable_gives_way_or_is_waited_for() {
        let s = Settings::default();
        let hurt = Target { hurt: true, ..target(1, Kind::Hostile, 1.0) };
        let mut waited = 0;
        assert_eq!(choose_patient(&s, Some(1), &[hurt, target(2, Kind::Hostile, 2.0)], &mut waited), Some(2));
        // Alone, it is waited for, but not for ever.
        let waits = (0..30).take_while(|_| choose_patient(&s, Some(1), &[hurt], &mut waited).is_none()).count();
        assert_eq!(waits as u32, HURT_PATIENCE);
        assert_eq!(choose_patient(&s, Some(1), &[hurt], &mut waited), Some(1));
        // Out of its invulnerability, it is hit at once.
        assert_eq!(choose_patient(&s, Some(1), &[target(1, Kind::Hostile, 1.0)], &mut waited), Some(1));
        assert_eq!(waited, 0);
    }

    #[test]
    fn a_pile_is_waited_for_then_cleared_to_the_last() {
        let mut g = Gather::default();
        assert!(!g.step(5, 1));
        assert!(!g.step(5, 4));
        assert!(g.step(5, 5));
        assert!(g.step(5, 2), "the rest of the pile");
        assert!(g.step(5, 1));
        assert!(!g.step(5, 0));
        assert!(!g.step(5, 3), "a new pile is waited for again");
        assert!(Gather::default().step(1, 1));
        let s = Settings::default();
        let hidden = Target { visible: false, ..target(3, Kind::Hostile, 1.0) };
        let around = [target(1, Kind::Hostile, 1.0), Target { hurt: true, ..target(2, Kind::Hostile, 2.0) }, hidden];
        assert_eq!(in_reach(&s, &around), 2);
        assert_eq!(group_at(group_slider(7)), 7);
    }

    #[test]
    fn critical_hits_jump_as_the_charge_fills_and_stop_the_sprint_in_the_air() {
        let s = Settings { crits: true, ..Settings::default() };
        let ground = Stance { on_ground: true, barred: false };
        let air = Stance { on_ground: false, barred: false };
        // The charge is full in `left` ticks.
        let full_in = |left: f32| move |t: f32| t >= left;
        assert_eq!(leap(&s, true, ground, full_in(7.0)), Leap::default());
        assert_eq!(leap(&s, true, ground, full_in(6.0)), Leap { jump: true, no_sprint: false });
        assert_eq!(leap(&s, true, air, full_in(4.0)), Leap::default());
        assert_eq!(leap(&s, true, air, full_in(1.0)), Leap { jump: false, no_sprint: true });
        assert_eq!(leap(&s, false, ground, full_in(0.0)), Leap::default());
        assert_eq!(leap(&s, true, Stance { barred: true, ..ground }, full_in(0.0)), Leap::default());
        assert_eq!(leap(&Settings::default(), true, ground, full_in(0.0)), Leap::default());
    }

    #[test]
    fn a_fight_lasts_while_there_is_a_target_and_a_little_after_the_last_blow() {
        let mut f = Fight::default();
        f.step(true, false, false);
        assert!(!f.on());
        f.step(true, false, true);
        assert!(f.on());
        f.step(true, false, false);
        assert!(!f.on());
        f.step(true, true, true);
        let after = (0..100)
            .take_while(|_| {
                f.step(true, false, false);
                f.on()
            })
            .count();
        assert_eq!(after as u32, FIGHT_TICKS - 1);
        f.step(true, true, true);
        f.step(false, false, false);
        assert!(!f.on());
    }

    #[test]
    fn a_critical_blow_does_not_wait() {
        let mut st = Striker { since: 10, ..Striker::default() };
        assert_eq!(st.step(Seen { now: true, ..seen(Some(7), true) }), Act::Attack(7));
        assert_eq!(st.step(Seen { now: true, ..seen(Some(7), true) }), Act::Nothing, "the gap between blows stays");
    }

    #[test]
    fn a_player_wins_a_tie() {
        let s = Settings::default();
        let around = [target(1, Kind::Hostile, 2.0), target(2, Kind::Player, 2.0)];
        assert_eq!(choose(&s, None, &around, false), Some(2));
    }

    #[test]
    fn a_blow_comes_a_few_ticks_after_the_charge_is_full_and_never_before() {
        let mut st = Striker::default();
        for _ in 0..10 {
            assert_eq!(st.step(seen(Some(7), false)), Act::Nothing);
        }
        let acts: Vec<_> = (0..10).map(|_| st.step(seen(Some(7), true))).collect();
        let first = acts.iter().position(|a| *a == Act::Attack(7)).expect("a blow");
        assert!((1..=4).contains(&first), "after a reaction: {first}");
        assert_eq!(st.last, Some(7));
        // A charge that never runs out still waits between blows.
        let blows = acts.iter().filter(|a| **a != Act::Nothing).count();
        assert!(blows <= 10 / MIN_GAP as usize);
    }

    #[test]
    fn no_target_or_turning_off_stops_the_blow() {
        let mut st = Striker::default();
        st.step(seen(Some(1), true));
        assert_eq!(st.step(seen(None, true)), Act::Nothing);
        st.step(seen(Some(1), true));
        let off = Seen { active: false, ..seen(Some(1), true) };
        assert!((0..20).all(|_| st.step(off) == Act::Nothing));
        assert_eq!(st.last, None);
    }

    #[test]
    fn distance_is_to_the_nearest_point_of_the_box() {
        let eye = [0.0, 1.6, 0.0];
        assert_eq!(box_distance(eye, [2.0, 0.0, -0.3], [2.6, 1.8, 0.3]), 2.0);
        assert_eq!(box_distance(eye, [-1.0, 0.0, -1.0], [1.0, 2.0, 1.0]), 0.0);
        let d = box_distance([0.0, 0.0, 0.0], [3.0, 4.0, -1.0], [5.0, 6.0, 1.0]);
        assert!((d - 5.0).abs() < 1e-9);
    }

    #[test]
    fn the_look_points_at_the_target() {
        let eye = [0.0, 0.0, 0.0];
        let close = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
        assert!(close(look_at(eye, [0.0, 0.0, 5.0]), (0.0, 0.0)));
        assert!(close(look_at(eye, [-5.0, 0.0, 0.0]), (90.0, 0.0)));
        assert!(close(look_at(eye, [5.0, 0.0, 0.0]), (-90.0, 0.0)));
        assert!(close(look_at(eye, [0.0, -5.0, 5.0]), (0.0, 45.0)));
        assert_eq!(unwrap_yaw(710.0, -10.0), 710.0);
        assert_eq!(unwrap_yaw(10.0, 350.0), -10.0);
    }

    #[test]
    fn every_bullet_in_reach_is_struck_at_once() {
        let s = Settings::default();
        let bullet = |id, distance| Bullet { id, distance, visible: true };
        let mut b = Bullets::default();
        assert_eq!(b.step(&s, &[bullet(1, 2.5), bullet(2, 1.0), bullet(3, 3.5)]), [2, 1], "nearest first");
        b.hit(2);
        assert_eq!(b.step(&s, &[bullet(1, 2.5), bullet(2, 1.0)]), [1], "not the one just struck");
        for _ in 0..BULLET_AGAIN - 2 {
            assert!(b.step(&s, &[bullet(2, 1.0)]).is_empty());
        }
        assert_eq!(b.step(&s, &[bullet(2, 1.0)]), [2], "still there: missed");
        let none = |s: &Settings, x: Bullet| Bullets::default().step(s, &[x]).is_empty();
        assert!(none(&s, bullet(1, 3.1)), "out of reach");
        assert!(none(&s, Bullet { visible: false, ..bullet(1, 1.0) }));
        assert!(none(&Settings { bullets: false, ..s.clone() }, bullet(1, 1.0)));
    }

    #[test]
    fn a_fast_bullet_counts_before_it_is_in_reach() {
        let (min, max) = ([5.0, -0.1, -0.1], [5.3, 0.2, 0.2]);
        assert!((bullet_distance([0.0; 3], min, max, [0.0; 3]) - 5.0).abs() < 1e-9);
        assert!(bullet_distance([0.0; 3], min, max, [-0.8, 0.0, 0.0]) < 3.0, "flying here");
        assert!((bullet_distance([0.0; 3], min, max, [0.8, 0.0, 0.0]) - 5.0).abs() < 1e-9, "flying away: as it is now");
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(bullet_distance([0.0; 3], [bad, 0.0, 0.0], [1.0; 3], [0.0; 3]), f64::INFINITY);
            assert_eq!(bullet_distance([0.0; 3], [0.0; 3], [1.0, bad, 1.0], [0.0; 3]), f64::INFINITY);
            assert_eq!(bullet_distance([0.0; 3], min, max, [0.0, bad, 0.0]), f64::INFINITY);
        }
        assert_eq!(box_distance([0.0; 3], [1.0; 3], [0.0; 3]), f64::INFINITY, "inside out");
        assert_eq!(
            bullet_distance([0.0; 3], [1e6, 0.0, 0.0], [1e6 + 0.3, 0.3, 0.3], [-5e5, 0.0, 0.0]),
            f64::INFINITY,
            "a made-up speed"
        );
        assert_eq!(
            bullet_distance([0.0; 3], [1.0, -0.1, -0.1], [1.3, 0.2, 0.2], [-1.0, 0.0, 0.0]),
            0.0,
            "through the eyes"
        );
    }

    #[test]
    fn a_parry_takes_the_mobs_turn_but_not_the_fight() {
        let mut st = Striker { since: 10, last: Some(7), ..Striker::default() };
        assert_eq!(st.step(Seen { parried: true, ..seen(Some(7), true) }), Act::Nothing);
        assert_eq!((st.last, st.since), (Some(7), 0));
    }

    #[test]
    fn closest_aabb_and_axe_break_shield() {
        let p = closest_point([0.0, 1.6, 0.0], [2.0, 0.0, -0.5], [2.6, 1.8, 0.5]);
        assert_eq!(p, [2.0, 1.6, 0.0]);
        let bar = [
            Some("minecraft:diamond_sword".into()),
            Some("minecraft:iron_axe".into()),
            Some("minecraft:netherite_axe".into()),
        ];
        assert_eq!(best_axe(&bar), Some(2));
        let (y, pt) = with_jitter(90.0, 0.0, 2.0, 42);
        assert!((y - 90.0).abs() <= 2.0 && pt.abs() <= 2.0);
    }
}
