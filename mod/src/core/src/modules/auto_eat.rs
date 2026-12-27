//! Auto Eat: the food in the off hand or the hotbar eaten once as much hunger is gone as it
//! restores; a hotbar food is selected, eaten, and the slot held before comes back. When to eat:
//! hunger and health thresholds (any of them, both, or one), saturation or hunger first, a
//! blacklist.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "auto_eat";
pub const WHEN: &[&str] = &["smart", "any", "both", "hunger", "health"];
pub const PRIORITY: &[&str] = &["worth", "best_fit", "saturation", "hunger"];
/// The default blacklist: golden apples kept for fights, foods with a bad effect or a jump.
pub const BLACKLIST: &[&str] = &[
    "golden_apple",
    "enchanted_golden_apple",
    "chorus_fruit",
    "poisonous_potato",
    "pufferfish",
    "chicken",
    "rotten_flesh",
    "spider_eye",
    "suspicious_stew",
];

pub fn info() -> Info {
    Info::new(ID, "Auto Eat", Category::Player, "Eats when hungry: the off hand's food, else the best of the hotbar.")
        .setting(Setting::bool("hotbar", "Hotbar", true).help("Also the hotbar's foods, not only the off hand's."))
        .setting(Setting::bool("peace", "Not in fights", true).help("Waits while Kill Aura fights."))
        .setting(Setting::choice("when", "When", WHEN, "smart").help(
            "Smart: once as much hunger is gone as the food gives. Any / both / hunger / health: by the thresholds.",
        ))
        .setting(
            Setting::int("hunger", "Hunger at", 16, 1, 19)
                .help("Eat at or below this hunger (20 = full).")
                .shown_when("when", &["any", "both", "hunger"]),
        )
        .setting(
            Setting::int("health", "Health at", 10, 1, 19)
                .help("Eat at or below this health.")
                .shown_when("when", &["any", "both", "health"]),
        )
        .setting(
            Setting::choice("priority", "Priority", PRIORITY, "worth")
                .help("Worth: nutrition + saturation. Best fit: minimizes hunger waste. Saturation / hunger."),
        )
        .setting(Setting::list("blacklist", "Never eat", BLACKLIST).of(crate::setting::Ids::Items))
}

impl Settings {
    /// The module's settings as the logic takes them.
    pub fn from(r: &Registry) -> Settings {
        Settings {
            enabled: r.is_on(ID),
            hotbar: r.bool(ID, "hotbar"),
            peace: r.bool(ID, "peace"),
            when: r.choice(ID, "when").to_owned(),
            hunger: r.int(ID, "hunger") as i32,
            health: r.int(ID, "health") as f32,
            priority: r.choice(ID, "priority").to_owned(),
            blacklist: r.list(ID, "blacklist").iter().map(|b| crate::modules::xray::full_id(b)).collect(),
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
    /// `WHEN`: what makes the player hungry enough.
    pub when: String,
    /// Hunger threshold (at or below).
    pub hunger: i32,
    /// Health threshold (at or below).
    pub health: f32,
    /// Priority choice: `worth`, `best_fit`, `saturation`, or `hunger`.
    pub priority: String,
    /// Full item ids never eaten.
    pub blacklist: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            hotbar: true,
            peace: true,
            when: "smart".into(),
            hunger: 16,
            health: 10.0,
            priority: "worth".into(),
            blacklist: BLACKLIST.iter().map(|b| format!("minecraft:{b}")).collect(),
        }
    }
}

impl Settings {
    /// Whether a food by this id is one the mod may eat.
    pub fn allows(&self, item: &str) -> bool {
        !self.blacklist.iter().any(|b| b == item)
    }

    /// Whether hunger `food` and `health` call for a food restoring `nutrition`.
    pub fn hungry(&self, food: i32, health: f32, nutrition: u32) -> bool {
        if nutrition == 0 || food >= FOOD_MAX {
            return false;
        }
        let (h, l) = (food <= self.hunger, health <= self.health);
        match self.when.as_str() {
            "any" => h || l,
            "both" => h && l,
            "hunger" => h,
            "health" => l,
            _ => wants_food(food, nutrition),
        }
    }
}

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
pub fn pick(s: &Settings, food: i32, health: f32, held: usize, foods: &[Food]) -> Option<usize> {
    let wanted =
        |f: &&Food| s.allows(&f.item) && s.hungry(food, health, f.nutrition) && (f.slot == OFFHAND || s.hotbar);
    if foods.iter().filter(wanted).any(|f| f.slot == OFFHAND) {
        return Some(OFFHAND);
    }
    let missing = (FOOD_MAX - food).max(0) as u32;
    let cmp_food = |a: &&Food, b: &&Food| -> std::cmp::Ordering {
        let ord = match s.priority.as_str() {
            "best_fit" => {
                let a_fits = a.nutrition <= missing;
                let b_fits = b.nutrition <= missing;
                a_fits.cmp(&b_fits).then_with(|| {
                    if a_fits {
                        (a.nutrition as f32 + a.saturation).total_cmp(&(b.nutrition as f32 + b.saturation))
                    } else {
                        let a_waste = a.nutrition.saturating_sub(missing);
                        let b_waste = b.nutrition.saturating_sub(missing);
                        b_waste.cmp(&a_waste).then_with(|| {
                            (a.nutrition as f32 + a.saturation).total_cmp(&(b.nutrition as f32 + b.saturation))
                        })
                    }
                })
            }
            "saturation" => a.saturation.total_cmp(&b.saturation).then(a.nutrition.cmp(&b.nutrition)),
            "hunger" => a.nutrition.cmp(&b.nutrition).then_with(|| a.saturation.total_cmp(&b.saturation)),
            _ => (a.nutrition as f32 + a.saturation).total_cmp(&(b.nutrition as f32 + b.saturation)),
        };
        ord.then((a.slot == held).cmp(&(b.slot == held)))
    };
    foods.iter().filter(wanted).max_by(cmp_food).map(|f| f.slot)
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
    pub fn step(
        &mut self,
        on: bool,
        food: Option<usize>,
        free: bool,
        using: Option<(usize, u32)>,
        limit: u32,
    ) -> Option<usize> {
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
        assert_eq!(pick(&s, 10, 20.0, 0, &foods), Some(OFFHAND));
        assert_eq!(pick(&s, 10, 20.0, 0, &foods[..2]), Some(5));
        assert_eq!(pick(&s, 15, 20.0, 0, &foods[..2]), Some(2), "a steak would be wasted");
        assert_eq!(pick(&s, 16, 20.0, 0, &foods[..2]), None);
        let two = [food(1, "bread", 5, 6.0), food(7, "bread", 5, 6.0)];
        assert_eq!(pick(&s, 10, 20.0, 7, &two), Some(7));
        assert_eq!(pick(&s, 10, 20.0, 1, &two), Some(1), "the held one");
        let off_only = Settings { hotbar: false, ..s };
        assert_eq!(pick(&off_only, 10, 20.0, 0, &foods[..2]), None);
        assert_eq!(pick(&off_only, 10, 20.0, 0, &foods), Some(OFFHAND));
    }

    #[test]
    fn the_blacklist_is_never_eaten() {
        let s = Settings::default();
        let foods = [food(0, "rotten_flesh", 4, 0.8), food(OFFHAND, "golden_apple", 4, 9.6)];
        assert_eq!(pick(&s, 3, 20.0, 0, &foods), None);
        let golden = Settings { blacklist: vec!["minecraft:rotten_flesh".into()], ..s.clone() };
        assert_eq!(pick(&golden, 3, 20.0, 0, &foods), Some(OFFHAND));
        let flesh = Settings { blacklist: vec![], ..s };
        assert_eq!(pick(&flesh, 3, 20.0, 0, &foods), Some(OFFHAND), "the off hand first");
    }

    #[test]
    fn thresholds_and_priority() {
        let foods = [food(1, "bread", 5, 6.0), food(2, "cooked_beef", 8, 12.8), food(3, "melon_slice", 2, 1.2)];
        let s = Settings { when: "any".into(), ..Settings::default() };
        assert_eq!(pick(&s, 17, 20.0, 0, &foods), None, "not hungry, healthy");
        assert_eq!(pick(&s, 17, 8.0, 0, &foods), Some(2), "hurt: eat anyway");
        assert_eq!(pick(&Settings { when: "both".into(), ..s.clone() }, 17, 8.0, 0, &foods), None);
        assert_eq!(pick(&s, 16, 20.0, 0, &foods), Some(2));
        let sat = Settings { priority: "saturation".into(), ..s.clone() };
        assert_eq!(pick(&sat, 16, 20.0, 0, &foods), Some(2));
        let fit = Settings { when: "smart".into(), priority: "best_fit".into(), ..s };
        // At 15 hunger (5 missing): steak(8) needs 12 or lower, bread(5) fits with zero waste.
        assert_eq!(pick(&fit, 15, 20.0, 0, &foods), Some(1));
        // At 18 hunger (2 missing): melon(2) fits best.
        assert_eq!(pick(&fit, 18, 20.0, 0, &foods), Some(3));
        // At 14 hunger (6 missing): in smart mode both bread(5) and melon(2) fit without waste; best_fit prefers bread(5) over melon(2).
        assert_eq!(pick(&fit, 14, 20.0, 0, &foods), Some(1));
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
