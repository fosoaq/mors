//! Auto Totem: a totem back in the off hand as soon as one is used, or always. The server tells of
//! a used totem by entity event 35 and only later (with a container open, never) of the off hand
//! now empty, so the swap goes out with the event. Modes: Smart puts a totem in the off hand only
//! in danger (low health, gliding, a deadly fall), Strict always, Used only replaces a used one.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_totem";
pub const MODES: &[&str] = &["used", "smart", "strict"];

/// Smart mode's danger: health at or under `limit`, gliding, or a fall that would kill.
pub fn danger(health: f32, limit: f32, gliding: bool, elytra: bool, fall_distance: f64, fall: bool) -> bool {
    health <= limit || (elytra && gliding) || (fall && fall_distance - 3.0 >= f64::from(health))
}

pub fn info() -> Info {
    Info::new(ID, "Auto Totem", Category::Combat, "Keeps a totem in the off hand.")
        .setting(
            Setting::choice("mode", "Mode", MODES, "smart")
                .help("Used: only a used totem is replaced. Smart: a totem goes there in danger. Strict: always."),
        )
        .setting(
            Setting::int("health", "Health", 10, 1, 36)
                .help("Smart: at or below this health (2 = a heart).")
                .shown_when("mode", &["smart"]),
        )
        .setting(
            Setting::bool("elytra", "Gliding", true)
                .help("Smart: while gliding with an elytra.")
                .shown_when("mode", &["smart"]),
        )
        .setting(
            Setting::bool("fall", "Deadly fall", true)
                .help("Smart: when the fall so far would kill.")
                .shown_when("mode", &["smart"]),
        )
        .setting(Setting::bool("report", "Report", true).help("Says how many totems are left after one is used."))
}

/// Inventory slots: 0..9 the hotbar, 9..36 the rest.
pub const SLOTS: usize = 36;
const HOTBAR: usize = 9;
/// Ticks after a use during which an empty off hand is the totem's doing.
pub const WATCH: u32 = 40;
/// Ticks before a swap is tried again.
pub const AGAIN: u32 = 10;

/// The slot to take a totem from: the inventory first, then the hotbar, the held slot last.
pub fn spare(totems: &[bool], selected: usize) -> Option<usize> {
    (HOTBAR..SLOTS)
        .chain((0..HOTBAR).filter(|&i| i != selected))
        .chain(std::iter::once(selected))
        .find(|&i| totems.get(i).copied().unwrap_or(false))
}

/// What the game tells each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The module is on and the player in a world, alive.
    pub on: bool,
    pub always: bool,
    /// The off hand holds a totem.
    pub guarded: bool,
    /// The off hand holds nothing.
    pub empty: bool,
    /// Another totem is in the inventory.
    pub spare: bool,
}

/// The off hand's keeper.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keeper {
    watch: u32,
    wait: u32,
}

impl Keeper {
    /// The off hand's totem was used: the next goes there at once.
    pub fn popped(&mut self) {
        self.watch = WATCH;
        self.wait = 0;
    }

    /// Whether a totem should go to the off hand now.
    pub fn wants(&self, seen: Seen) -> bool {
        seen.on && seen.spare && !seen.guarded && self.wait == 0 && (seen.always || (seen.empty && self.watch > 0))
    }

    /// One tick; `wants` after it.
    pub fn step(&mut self, seen: Seen) -> bool {
        self.wait = self.wait.saturating_sub(1);
        if !seen.on || !seen.spare || !(seen.guarded || seen.empty) {
            self.watch = 0;
        } else if seen.guarded {
            self.watch = self.watch.saturating_sub(1);
        }
        self.wants(seen)
    }

    /// The swap was sent.
    pub fn moved(&mut self) {
        self.wait = AGAIN;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUARDED: Seen = Seen { on: true, always: false, guarded: true, empty: false, spare: true };
    const EMPTY: Seen = Seen { guarded: false, empty: true, ..GUARDED };
    const SHIELD: Seen = Seen { guarded: false, empty: false, ..GUARDED };

    #[test]
    fn the_inventory_goes_first_and_the_hand_last() {
        let at = |slots: &[usize]| -> Vec<bool> { (0..SLOTS).map(|i| slots.contains(&i)).collect() };
        assert_eq!(spare(&at(&[0, 4, 20]), 0), Some(20));
        assert_eq!(spare(&at(&[0, 4]), 0), Some(4));
        assert_eq!(spare(&at(&[0]), 0), Some(0));
        assert_eq!(spare(&at(&[]), 0), None);
    }

    #[test]
    fn a_used_totem_is_replaced_at_once_each_time() {
        let mut k = Keeper::default();
        assert!(!k.step(EMPTY), "the player emptied the hand");
        for _ in 0..3 {
            k.popped();
            assert!(k.wants(EMPTY));
            k.moved();
            assert!(!k.wants(EMPTY), "sent already");
            assert!(!k.step(GUARDED));
        }
        k.popped();
        let last = Seen { spare: false, ..EMPTY };
        assert!(!k.wants(last) && !k.step(last));
        assert!(!k.step(EMPTY), "the last was used: over");
    }

    #[test]
    fn a_swap_taken_back_is_done_again_but_not_for_ever() {
        let mut k = Keeper::default();
        k.popped();
        k.moved();
        let tries = (0..AGAIN).filter(|_| k.step(EMPTY)).count();
        assert_eq!(tries, 1);
        for _ in 0..WATCH {
            k.step(GUARDED);
        }
        assert!(!k.step(EMPTY));
        k.popped();
        assert!(!k.step(SHIELD) && !k.step(EMPTY));
    }

    #[test]
    fn danger_is_low_health_gliding_or_a_deadly_fall() {
        assert!(danger(8.0, 10.0, false, true, 0.0, true));
        assert!(!danger(20.0, 10.0, false, true, 5.0, true));
        assert!(danger(20.0, 10.0, true, true, 0.0, true));
        assert!(!danger(20.0, 10.0, true, false, 0.0, true));
        assert!(danger(12.0, 10.0, false, true, 16.0, true));
    }

    #[test]
    fn always_fills_the_hand_whatever_is_in_it() {
        let mut k = Keeper::default();
        assert!(k.step(Seen { always: true, ..SHIELD }));
        assert!(k.step(Seen { always: true, ..EMPTY }));
        assert!(!k.step(Seen { always: true, ..GUARDED }));
        assert!(!k.step(Seen { always: true, on: false, ..EMPTY }));
        k.moved();
        assert!(!k.step(Seen { always: true, ..EMPTY }));
    }
}
