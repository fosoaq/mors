//! Auto Eat: the food in the off hand or the hotbar eaten once as much hunger is gone as it
//! restores; a hotbar food is selected, eaten, and the slot held before comes back.

use crate::{module::{Category, Info}, registry::Registry, setting::Setting};

pub const ID: &str = "auto_eat";

pub fn info() -> Info {
    Info::new(ID, "Auto Eat", Category::Player, "Eats when hungry: the off hand's food, else the best of the hotbar.")
        .setting(Setting::bool("hotbar", "Hotbar", true).help("Also the hotbar's foods, not only the off hand's."))
        .setting(Setting::bool("peace", "Not in fights", true).help("Waits while Kill Aura fights."))
        .setting(Setting::bool("golden", "Golden apples", false))
        .setting(Setting::bool("harmful", "Harmful food", false).help("Rotten flesh, spider eyes, chorus fruit…"))
}

impl Settings {
    /// The module's settings as the logic takes them.
    pub fn from(r: &Registry) -> Settings {
        Settings {
            enabled: r.is_on(ID),
            hotbar: r.bool(ID, "hotbar"),
            peace: r.bool(ID, "peace"),
            golden: r.bool(ID, "golden"),
            harmful: r.bool(ID, "harmful"),
        }
    }
}



/// The off hand's slot, as the game numbers it.
pub const OFFHAND: usize = 40;
/// The hotbar's slots.
pub const HOTBAR: usize = 9;

/// What the player keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The mod eats at all (the key flips it).
    pub enabled: bool,
    /// The hotbar's foods too, not only the off hand's.
    pub hotbar: bool,
    /// Not while Kill Aura fights.
    pub peace: bool,
    /// Golden apples, plain and enchanted: kept for a fight unless on.
    pub golden: bool,
    /// Foods that harm or may (`HARMFUL`).
    pub harmful: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            hotbar: true,
            peace: true,
            golden: false,
            harmful: false,
        }
    }
}

impl Settings {
    /// Whether a food by this id is one the mod may eat.
    pub fn allows(&self, item: &str) -> bool {
        (self.golden || !GOLDEN.contains(&item)) && (self.harmful || !HARMFUL.contains(&item))
    }
}

const GOLDEN: [&str; 2] = ["minecraft:golden_apple", "minecraft:enchanted_golden_apple"];
/// Foods with a bad effect, or an unknown one, or that move the player.
const HARMFUL: [&str; 7] = [
    "minecraft:rotten_flesh",
    "minecraft:spider_eye",
    "minecraft:poisonous_potato",
    "minecraft:pufferfish",
    "minecraft:chicken",
    "minecraft:suspicious_stew",
    "minecraft:chorus_fruit",
];

/// A full hunger bar.
pub const FOOD_MAX: i32 = 20;
/// At or below this the player can no longer sprint: eat whatever the food.
const FOOD_LOW: i32 = 6;

/// Whether to eat a food restoring `nutrition` with the hunger bar at `food`:
/// once as much is gone as it gives back, so none of it is wasted.
pub fn wants_food(food: i32, nutrition: u32) -> bool {
    nutrition > 0 && food < FOOD_MAX && (FOOD_MAX - food >= nutrition as i32 || food <= FOOD_LOW)
}

/// A food at hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Food {
    /// `0..HOTBAR`, or `OFFHAND`.
    pub slot: usize,
    pub item: String,
    pub nutrition: u32,
    pub saturation: f32,
}

/// The slot of the food to eat with the hunger bar at `food`: the off hand's
/// if it is wanted (no slot changes for it), else the most filling wanted one
/// of the hotbar, the held slot first on a tie.
pub fn pick(s: &Settings, food: i32, held: usize, foods: &[Food]) -> Option<usize> {
    let wanted = |f: &&Food| s.allows(&f.item) && wants_food(food, f.nutrition) && (f.slot == OFFHAND || s.hotbar);
    if foods.iter().filter(wanted).any(|f| f.slot == OFFHAND) {
        return Some(OFFHAND);
    }
    let worth = |f: &Food| f.nutrition as f32 + f.saturation;
    foods
        .iter()
        .filter(wanted)
        .max_by(|a, b| worth(a).total_cmp(&worth(b)).then((a.slot == held).cmp(&(b.slot == held))))
        .map(|f| f.slot)
}

/// Ticks between two tries to start eating (a bite the server refused, a
/// food just eaten whose news has not come yet).
const EAT_RETRY: u32 = 20;
/// Ticks past the food's own use time the bite is held for the server's
/// word that it is eaten, before it is let go.
pub const EAT_SLACK: u32 = 40;

/// The eater: one step a tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Eater {
    /// The slot being eaten from: its use is held though the button is up.
    holding: Option<usize>,
    /// Ticks before another try.
    retry: u32,
    /// The hotbar slot selected for the food, and the one held before.
    switched: Option<(usize, usize)>,
}

impl Eater {
    /// `on`: the feature works now; `food`: the slot `pick` answered; `free`:
    /// the hands could start a use now; `using`: the slot in use and for how
    /// many ticks; `limit`: how long a bite may last. The slot a bite should
    /// start from now.
    pub fn step(&mut self, on: bool, food: Option<usize>, free: bool, using: Option<(usize, u32)>, limit: u32) -> Option<usize> {
        self.retry = self.retry.saturating_sub(1);
        if let Some(slot) = self.holding {
            if on && using.is_some_and(|(s, t)| s == slot && t <= limit) {
                return None;
            }
            self.holding = None;
            self.retry = EAT_RETRY;
        }
        let slot = food.filter(|_| on && free && self.retry == 0 && self.switched.is_none())?;
        self.retry = EAT_RETRY;
        Some(slot)
    }
    /// Hotbar slot `to` was selected for the food in it, `from` held before.
    pub fn switched(&mut self, to: usize, from: usize) {
        self.switched = Some((to, from));
    }
    /// The bite started: held until eaten.
    pub fn started(&mut self, slot: usize) {
        self.holding = Some(slot);
    }
    /// Once the bite is over, the slot to go back to: none if the player has
    /// chosen another meanwhile (`selected` is no longer the food's), or with
    /// the use still going on (the server's end of it is not in yet).
    pub fn back(&mut self, selected: usize, using: bool) -> Option<usize> {
        if self.holding.is_some() || using {
            return None;
        }
        let (to, from) = self.switched.take()?;
        (selected == to).then_some(from)
    }
    /// Whether `slot`'s use is the mod's, kept though the button is up.
    pub fn holds(&self, slot: usize) -> bool {
        self.holding == Some(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn food(slot: usize, item: &str, nutrition: u32, saturation: f32) -> Food {
        Food { slot, item: format!("minecraft:{item}"), nutrition, saturation }
    }

    #[test]
    fn food_is_eaten_once_as_much_hunger_is_gone_as_it_restores() {
        // A steak (8): at 12, not at 13.
        assert!(!wants_food(13, 8));
        assert!(wants_food(12, 8));
        // Bread (5) at 15, a cookie (2) at 18, never on a full bar.
        assert!(wants_food(15, 5) && !wants_food(16, 5));
        assert!(wants_food(18, 2) && !wants_food(20, 2));
        // No food in the hand, or about to stop sprinting.
        assert!(!wants_food(0, 0));
        assert!(wants_food(6, 20) && !wants_food(7, 20));
    }

    #[test]
    fn the_off_hand_goes_first_then_the_most_filling() {
        let s = Settings::default();
        let foods = [food(2, "bread", 5, 6.0), food(5, "cooked_beef", 8, 12.8), food(OFFHAND, "cookie", 2, 0.4)];
        assert_eq!(pick(&s, 10, 0, &foods), Some(OFFHAND));
        assert_eq!(pick(&s, 10, 0, &foods[..2]), Some(5));
        assert_eq!(pick(&s, 15, 0, &foods[..2]), Some(2), "a steak would be wasted");
        assert_eq!(pick(&s, 16, 0, &foods[..2]), None);
        let two = [food(1, "bread", 5, 6.0), food(7, "bread", 5, 6.0)];
        assert_eq!(pick(&s, 10, 7, &two), Some(7));
        assert_eq!(pick(&s, 10, 1, &two), Some(1), "the held one");
        let off_only = Settings { hotbar: false, ..s };
        assert_eq!(pick(&off_only, 10, 0, &foods[..2]), None);
        assert_eq!(pick(&off_only, 10, 0, &foods), Some(OFFHAND));
    }

    #[test]
    fn golden_apples_and_bad_food_only_when_asked() {
        let s = Settings::default();
        let foods = [food(0, "rotten_flesh", 4, 0.8), food(OFFHAND, "golden_apple", 4, 9.6)];
        assert_eq!(pick(&s, 3, 0, &foods), None);
        assert_eq!(pick(&Settings { golden: true, ..s.clone() }, 3, 0, &foods), Some(OFFHAND));
        assert_eq!(pick(&Settings { harmful: true, ..s }, 3, 0, &foods), Some(0));
    }

    #[test]
    fn a_bite_is_held_until_eaten_then_waits_before_the_next() {
        let mut e = Eater::default();
        assert_eq!(e.step(false, Some(OFFHAND), true, None, 72), None);
        assert_eq!(e.step(true, None, true, None, 72), None);
        assert_eq!(e.step(true, Some(OFFHAND), false, None, 72), None);
        assert_eq!(e.step(true, Some(OFFHAND), true, None, 72), Some(OFFHAND));
        e.started(OFFHAND);
        for t in 0..40 {
            assert_eq!(e.step(true, Some(3), false, Some((OFFHAND, t)), 72), None);
            assert!(e.holds(OFFHAND) && !e.holds(3));
        }
        // Eaten: let go, and a while before the next.
        assert_eq!(e.step(true, Some(3), true, None, 72), None);
        assert!(!e.holds(OFFHAND));
        let next = (0..100).position(|_| e.step(true, Some(3), true, None, 72).is_some()).expect("a next bite");
        assert!(next + 1 >= EAT_RETRY as usize);
        // Turned off, or never eaten in time: let go.
        e.started(3);
        assert!(e.step(false, Some(3), false, Some((3, 3)), 72).is_none() && !e.holds(3));
        e.started(3);
        assert!(e.step(true, Some(3), false, Some((3, 73)), 72).is_none() && !e.holds(3));
    }

    #[test]
    fn the_slot_held_before_comes_back_unless_the_player_chose_another() {
        let mut e = Eater::default();
        assert_eq!(e.step(true, Some(4), true, None, 72), Some(4));
        e.switched(4, 0);
        e.started(4);
        assert_eq!(e.back(4, true), None, "still eating");
        e.step(true, Some(4), false, Some((4, 5)), 72);
        assert_eq!(e.back(4, true), None);
        e.step(true, None, true, None, 72);
        assert_eq!(e.back(4, false), Some(0));
        assert_eq!(e.back(4, false), None, "once");
        e.switched(4, 0);
        assert_eq!(e.back(7, false), None, "the player's own choice stays");
        assert_eq!(e.back(4, false), None);
    }

}
