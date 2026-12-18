//! Criticals: every blow struck from the ground lands as a critical hit.
//!
//! Modes Packet, Jump and Mini jump, only with Kill Aura, only with a weapon; a hop spread over
//! ticks, the sprint stopped for the blow, the blow held until the server has counted the fall.
//!
//! `Player.canCriticalAttack` on the server: falling (a fall counted, not on the ground), not in
//! water, not on a ladder, not riding, not blind, not sprinting, the charge past 0.9. A server
//! judges it with the moves it has heard, so the blow is held back and the moves around it are
//! rewritten, one position a tick (Horizon's own server kicks a client sending two between two
//! tick ends): Packet goes up `height`, comes down half of it, the blow goes a server tick later
//! (a server counts a fall after the tick it came in) while the moves keep going down (Horizon's
//! server forgets a fall on a move that doesn't), and lands a server tick after the blow.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "criticals";
pub const MODES: &[&str] = &["packet", "jump", "mini_jump"];

pub fn info() -> Info {
    Info::new(ID, "Criticals", Category::Combat, "Makes your hits from the ground critical.")
        .setting(Setting::choice("mode", "Mode", MODES, "packet").help(
            "Packet: a tiny hop the server hears, the camera stays. Jump: a real jump, the blow on the way down. Mini jump: a lower one.",
        ))
        .setting(Setting::float("height", "Hop height", 0.0625, 0.01, 0.5, 0.01).unit("blocks").shown_when("mode", &["packet"]))
        .setting(Setting::bool("weapon", "Only with a weapon", false))
        .setting(Setting::bool("aura", "Only with Kill Aura", false))
}

/// Ticks a hop may take before its blow goes anyway (a world gone quiet, a teleport).
pub const PATIENCE: u32 = 12;
/// Milliseconds from the move down to the blow, and from the blow to the landing: two server
/// ticks in between, whatever the client's ticks (they come in bursts when frames are slow) and
/// a server's (one a little late). One was not enough on Horizon's own server.
pub const GAP_MS: u64 = 110;
/// Jump, Mini jump: from the first move of the fall to the blow. A real jump's fall is short
/// (Mini jump's three ticks): one server tick.
pub const FALL_GAP_MS: u64 = 60;
/// Jump: the jump's speed (`LivingEntity.getJumpPower`); Mini jump: 0.25.
pub const JUMP: f64 = 0.42;
pub const MINI_JUMP: f64 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Idle,
    /// Packet: the next move goes up.
    Rise,
    /// Packet: the next move comes down half way (the server counts a fall).
    Fall,
    /// Packet: the blow goes once a server tick has passed since the move down.
    Strike,
    /// Packet: after the blow, until a server tick has passed.
    Hold,
    /// Packet: the next move is back on the ground.
    Land,
    /// Jump, Mini jump: waiting for the fall the server has counted.
    Wait,
}

/// One critical blow under way: the stages of its hop, a tick at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hop {
    stage: Stage,
    /// Ticks since the blow was held.
    ticks: u32,
    /// A positioned move went this tick.
    moved: bool,
    /// What this tick's first positioned move got: the same for another one this tick.
    last: Option<(f64, bool)>,
    height: f64,
    /// How high the last move of the hop was.
    offset: f64,
    /// When the move down went (Strike), or the blow (Hold), in milliseconds.
    at: u64,
    /// How high the move down ends (half the hop when none).
    fall_to: Option<f64>,
}

impl Hop {
    /// A blow is held: `packet` mode hops `height`, the jumps wait for the fall.
    pub fn start(&mut self, packet: bool, height: f64) {
        *self = Hop {
            stage: if packet { Stage::Rise } else { Stage::Wait },
            height,
            moved: self.moved,
            last: self.last,
            ..Hop::default()
        };
    }

    /// A packet hop of `height` whose move down ends `fall_to` over the ground: the blow goes from
    /// within reach after a fall of nearly the whole height (Mace Kill).
    pub fn start_deep(&mut self, height: f64, fall_to: f64) {
        self.start(true, height);
        self.fall_to = Some(fall_to);
    }

    /// A blow is held, or the hop after it still has to land.
    pub fn busy(&self) -> bool {
        self.stage != Stage::Idle
    }

    /// The server sees the player off the ground now (moves without a position go off the
    /// ground too).
    pub fn airborne(&self) -> bool {
        matches!(self.stage, Stage::Fall | Stage::Strike | Stage::Hold)
    }

    /// A positioned move goes at `now`: the height to add to it and its on-ground flag, or
    /// `None` to leave it as it is. The stage moves on with the first positioned move of a tick;
    /// while the blow waits, each tick's move goes down a little more (Horizon's server forgets
    /// a fall on a move that doesn't).
    pub fn on_move(&mut self, now: u64) -> Option<(f64, bool)> {
        if self.moved {
            return self.last;
        }
        self.moved = true;
        let out = match self.stage {
            Stage::Rise => {
                self.stage = Stage::Fall;
                self.offset = self.height;
                Some((self.offset, false))
            }
            Stage::Fall => {
                self.stage = Stage::Strike;
                self.offset = self.fall_to.unwrap_or(self.height / 2.0);
                self.at = now;
                Some((self.offset, false))
            }
            Stage::Strike | Stage::Hold => {
                self.offset /= 2.0;
                Some((self.offset, false))
            }
            Stage::Land => {
                self.stage = Stage::Idle;
                Some((0.0, true))
            }
            _ => None,
        };
        self.last = out;
        out
    }

    /// Before the client's tick at `now`: whether the held blow goes now, before this tick's
    /// moves. `fell`: Jump and Mini jump, the server has counted a fall the next move doesn't end.
    pub fn tick_pre(&mut self, fell: bool, now: u64) -> bool {
        if !self.busy() {
            return false;
        }
        self.ticks += 1;
        let late = self.ticks > PATIENCE;
        match self.stage {
            Stage::Strike if late || now >= self.at + GAP_MS => {
                self.stage = Stage::Hold;
                self.at = now;
                true
            }
            Stage::Wait if fell || late => {
                self.stage = Stage::Idle;
                true
            }
            Stage::Rise | Stage::Fall if late => {
                self.stage = Stage::Land;
                true
            }
            Stage::Hold | Stage::Land if late => {
                self.stage = Stage::Land;
                false
            }
            _ => false,
        }
    }

    /// The client's tick ends at `now` (its `ClientTickEnd` is about to go): a move of the hop
    /// the game didn't send this tick (none while the player stands still), to send before it.
    pub fn tick_end(&mut self, now: u64) -> Option<(f64, bool)> {
        let own = if !self.moved && matches!(self.stage, Stage::Rise | Stage::Fall | Stage::Land) {
            self.on_move(now)
        } else {
            None
        };
        if self.stage == Stage::Hold && (now >= self.at + GAP_MS || self.ticks > PATIENCE) {
            self.stage = Stage::Land;
        }
        self.moved = false;
        self.last = None;
        own
    }

    /// Panic, a teleport, leaving the world: no hop.
    pub fn clear(&mut self) {
        *self = Hop::default();
    }
}

/// Whether a held blow can be made critical from here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Footing {
    pub on_ground: bool,
    /// In water or lava, on a ladder, riding, flying, gliding, blind, levitating, floating down.
    pub barred: bool,
    /// Blink holds the moves a hop is made of.
    pub blinking: bool,
}

pub fn can(f: Footing) -> bool {
    f.on_ground && !f.barred && !f.blinking
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_hop_rises_falls_strikes_a_server_tick_later_and_lands() {
        let mut h = Hop::default();
        h.start(true, 0.0625);
        assert_eq!(h.on_move(0), Some((0.0625, false)));
        assert_eq!(h.on_move(0), Some((0.0625, false)), "a second move this tick: the same");
        assert_eq!(h.tick_end(1), None);
        assert!(!h.tick_pre(false, 50));
        assert_eq!(h.on_move(50), Some((0.03125, false)));
        assert_eq!(h.tick_end(51), None);
        assert!(!h.tick_pre(false, 52), "a burst of ticks: not yet a server tick since the move down");
        assert_eq!(h.on_move(52), Some((0.015625, false)), "still going down while it waits");
        assert!(h.airborne());
        assert_eq!(h.tick_end(53), None);
        assert!(h.tick_pre(false, 160));
        assert_eq!(h.tick_end(161), None);
        assert!(!h.tick_pre(false, 210));
        assert_eq!(h.tick_end(275), None, "two server ticks after the blow: it lands next");
        assert!(!h.tick_pre(false, 300));
        assert_eq!(h.on_move(300), Some((0.0, true)));
        assert!(!h.busy());
    }

    #[test]
    fn a_still_player_gets_the_hops_moves_at_the_tick_end() {
        let mut h = Hop::default();
        h.start(true, 0.1);
        assert_eq!(h.tick_end(0), Some((0.1, false)));
        assert!(!h.tick_pre(false, 50));
        assert_eq!(h.tick_end(50), Some((0.05, false)));
        assert!(h.tick_pre(false, 160));
        assert_eq!(h.tick_end(160), None, "no move in the blow's tick");
        assert!(!h.tick_pre(false, 210));
        assert_eq!(h.tick_end(275), None);
        assert_eq!(h.tick_end(325), Some((0.0, true)));
        assert!(!h.busy());
        assert_eq!(h.tick_end(375), None);
    }

    #[test]
    fn a_blow_held_after_this_ticks_move_hops_from_the_next_tick() {
        let mut h = Hop::default();
        assert_eq!(h.on_move(0), None, "the game's move, nothing held yet");
        h.start(true, 0.0625);
        assert_eq!(h.tick_end(1), None, "no second position this tick");
        assert!(!h.tick_pre(false, 50));
        assert_eq!(h.on_move(50), Some((0.0625, false)));
    }

    #[test]
    fn a_jump_waits_for_the_fall_or_its_patience() {
        let mut h = Hop::default();
        h.start(false, 0.0);
        assert!(!h.tick_pre(false, 0));
        assert_eq!(h.on_move(0), None);
        assert_eq!(h.tick_end(0), None);
        assert!(h.tick_pre(true, 50));
        assert!(!h.busy());
        h.start(false, 0.0);
        let mut struck = false;
        for t in 0..=u64::from(PATIENCE) {
            struck |= h.tick_pre(false, t * 50);
        }
        assert!(struck);
    }

    #[test]
    fn a_hop_never_hangs() {
        let mut h = Hop::default();
        h.start(true, 0.0625);
        for t in 0..40 {
            h.tick_pre(false, t);
            h.tick_end(t);
        }
        assert!(!h.busy());
    }

    #[test]
    fn no_critical_hop_off_the_ground_or_while_blinking() {
        assert!(can(Footing { on_ground: true, ..Footing::default() }));
        assert!(!can(Footing { on_ground: false, ..Footing::default() }));
        assert!(!can(Footing { on_ground: true, blinking: true, ..Footing::default() }));
        assert!(!can(Footing { on_ground: true, barred: true, ..Footing::default() }));
    }
}
