//! Villager Roller: replaces a villager's workstation until they offer a wanted enchantment
//! or trade item (buy or sell). Supports all 13 vanilla job-site workstations with automatic
//! detection and Block-ESP-style searchable pickers for enchantments and items.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "villager_roller";

/// The enchantments a librarian can sell, with each one's highest level.
pub const ENCHANTMENTS: &[(&str, u32)] = &[
    ("mending", 1),
    ("unbreaking", 3),
    ("efficiency", 5),
    ("fortune", 3),
    ("silk_touch", 1),
    ("sharpness", 5),
    ("smite", 5),
    ("bane_of_arthropods", 5),
    ("looting", 3),
    ("sweeping_edge", 3),
    ("fire_aspect", 2),
    ("knockback", 2),
    ("protection", 4),
    ("fire_protection", 4),
    ("blast_protection", 4),
    ("projectile_protection", 4),
    ("feather_falling", 4),
    ("respiration", 3),
    ("aqua_affinity", 1),
    ("depth_strider", 3),
    ("frost_walker", 2),
    ("thorns", 3),
    ("power", 5),
    ("punch", 2),
    ("flame", 1),
    ("infinity", 1),
    ("quick_charge", 3),
    ("multishot", 1),
    ("piercing", 4),
    ("loyalty", 3),
    ("riptide", 3),
    ("channeling", 1),
    ("impaling", 5),
    ("luck_of_the_sea", 3),
    ("lure", 3),
    ("density", 5),
    ("breach", 4),
    ("binding_curse", 1),
    ("vanishing_curse", 1),
];

/// The enchantment IDs in `ENCHANTMENTS` order, offered in the searchable enchantment picker.
pub const NAMES: &[&str] = &[
    "mending",
    "unbreaking",
    "efficiency",
    "fortune",
    "silk_touch",
    "sharpness",
    "smite",
    "bane_of_arthropods",
    "looting",
    "sweeping_edge",
    "fire_aspect",
    "knockback",
    "protection",
    "fire_protection",
    "blast_protection",
    "projectile_protection",
    "feather_falling",
    "respiration",
    "aqua_affinity",
    "depth_strider",
    "frost_walker",
    "thorns",
    "power",
    "punch",
    "flame",
    "infinity",
    "quick_charge",
    "multishot",
    "piercing",
    "loyalty",
    "riptide",
    "channeling",
    "impaling",
    "luck_of_the_sea",
    "lure",
    "density",
    "breach",
    "binding_curse",
    "vanishing_curse",
];

/// A vanilla villager workstation block paired with its profession and optimal breaking tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Workstation {
    pub label: &'static str,
    pub block: &'static str,
    pub profession: &'static str,
    pub tool_suffix: &'static str,
}

pub const WORKSTATIONS: &[Workstation] = &[
    Workstation {
        label: "Lectern",
        block: "minecraft:lectern",
        profession: "minecraft:librarian",
        tool_suffix: "_axe",
    },
    Workstation {
        label: "Composter",
        block: "minecraft:composter",
        profession: "minecraft:farmer",
        tool_suffix: "_axe",
    },
    Workstation {
        label: "Fletching Table",
        block: "minecraft:fletching_table",
        profession: "minecraft:fletcher",
        tool_suffix: "_axe",
    },
    Workstation {
        label: "Blast Furnace",
        block: "minecraft:blast_furnace",
        profession: "minecraft:armorer",
        tool_suffix: "_pickaxe",
    },
    Workstation {
        label: "Grindstone",
        block: "minecraft:grindstone",
        profession: "minecraft:weaponsmith",
        tool_suffix: "_pickaxe",
    },
    Workstation {
        label: "Smithing Table",
        block: "minecraft:smithing_table",
        profession: "minecraft:toolsmith",
        tool_suffix: "_axe",
    },
    Workstation {
        label: "Brewing Stand",
        block: "minecraft:brewing_stand",
        profession: "minecraft:cleric",
        tool_suffix: "_pickaxe",
    },
    Workstation {
        label: "Cartography Table",
        block: "minecraft:cartography_table",
        profession: "minecraft:cartographer",
        tool_suffix: "_axe",
    },
    Workstation {
        label: "Smoker",
        block: "minecraft:smoker",
        profession: "minecraft:butcher",
        tool_suffix: "_pickaxe",
    },
    Workstation { label: "Barrel", block: "minecraft:barrel", profession: "minecraft:fisherman", tool_suffix: "_axe" },
    Workstation {
        label: "Cauldron",
        block: "minecraft:cauldron",
        profession: "minecraft:leatherworker",
        tool_suffix: "_pickaxe",
    },
    Workstation {
        label: "Stonecutter",
        block: "minecraft:stonecutter",
        profession: "minecraft:mason",
        tool_suffix: "_pickaxe",
    },
    Workstation { label: "Loom", block: "minecraft:loom", profession: "minecraft:shepherd", tool_suffix: "_axe" },
];

pub const WORKSTATION_CHOICES: &[&str] = &[
    "Auto",
    "Lectern",
    "Composter",
    "Fletching Table",
    "Blast Furnace",
    "Grindstone",
    "Smithing Table",
    "Brewing Stand",
    "Cartography Table",
    "Smoker",
    "Barrel",
    "Cauldron",
    "Stonecutter",
    "Loom",
];

pub const TRADE_SIDES: &[&str] = &["Any", "Villager sells", "Villager buys"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeSide {
    Any,
    Sells,
    Buys,
}

impl TradeSide {
    pub fn from_choice(choice: &str) -> Self {
        match choice {
            "Villager sells" => Self::Sells,
            "Villager buys" => Self::Buys,
            _ => Self::Any,
        }
    }
}

pub fn workstation_by_choice(choice: &str) -> Option<&'static Workstation> {
    WORKSTATIONS.iter().find(|w| w.label == choice)
}

pub fn workstation_by_profession(profession: &str) -> Option<&'static Workstation> {
    let p = short_id(profession);
    WORKSTATIONS.iter().find(|w| short_id(w.profession) == p)
}

pub fn workstation_by_block(block: &str) -> Option<&'static Workstation> {
    let b = short_id(block);
    if matches!(b, "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron") {
        return WORKSTATIONS.iter().find(|w| w.block == "minecraft:cauldron");
    }
    WORKSTATIONS.iter().find(|w| short_id(w.block) == b)
}

pub fn max_enchant_level(id: &str) -> Option<u32> {
    let s = short_id(id);
    ENCHANTMENTS.iter().find(|(name, _)| *name == s).map(|(_, max)| *max)
}

pub fn roman(n: u32) -> &'static str {
    match n {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "",
    }
}

pub fn info() -> Info {
    Info::new(
        ID,
        "Villager Roller",
        Category::World,
        "Replaces a villager's workstation until they offer a wanted enchantment or trade item.",
    )
    .setting(
        Setting::list("enchantments", "Enchantments", &["mending"])
            .of(crate::setting::Ids::Enchantments)
            .help("Enchanted books or enchanted gear to stop on."),
    )
    .setting(
        Setting::list("items", "Trade items", &[])
            .of(crate::setting::Ids::Items)
            .help("Any item the villager sells or buys to stop on."),
    )
    .setting(
        Setting::choice("workstation", "Workstation", WORKSTATION_CHOICES, "Auto")
            .help("Job block to replace; Auto detects from the villager, crosshair, or hotbar."),
    )
    .setting(
        Setting::choice("side", "Trade side", TRADE_SIDES, "Any")
            .help("Whether Trade items match what the villager sells, buys, or either."),
    )
    .setting(Setting::bool("max_level", "Highest level only", true).help("Efficiency V, not Efficiency III."))
    .setting(
        Setting::int("price", "Max cost", 64, 1, 64).help("Max emeralds to pay, or max items the villager asks for."),
    )
    .setting(Setting::int("delay", "Delay", 4, 1, 20).unit("ticks"))
}

pub fn short_id(id: &str) -> &str {
    id.trim().strip_prefix("minecraft:").unwrap_or(id.trim())
}

fn list_has(list: &[String], id: &str) -> bool {
    let needle = short_id(id);
    list.iter().any(|entry| short_id(entry).eq_ignore_ascii_case(needle))
}

/// Pure view of a single villager trade offer for matching.
#[derive(Clone, Debug)]
pub struct OfferView<'a> {
    pub cost_a_item: &'a str,
    pub cost_a_count: u32,
    pub cost_b_item: Option<&'a str>,
    pub cost_b_count: u32,
    pub result_item: &'a str,
    pub result_count: u32,
    pub enchants: &'a [(&'a str, u32)],
}

/// What matched an offer, formatted for the stop notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Matched {
    Enchantment { name: String, level: u32, price: u32, result_item: String },
    Sells { item: String, count: u32, price: u32, price_item: String },
    Buys { item: String, count: u32, result_item: String, result_count: u32 },
}

impl Matched {
    pub fn describe(&self, tries: u32) -> String {
        let tries = tries.to_string();
        match self {
            Matched::Enchantment { name, level, price, result_item } => {
                let lvl = roman(*level);
                let lvl_txt = if lvl.is_empty() { level.to_string() } else { lvl.to_owned() };
                let item_note = if short_id(result_item) == "enchanted_book" {
                    String::new()
                } else {
                    format!(" ({})", pretty_name(result_item))
                };
                crate::lang::trf(
                    "{name} {lvl}{note} for {price} emeralds, try {tries}. Trade once to keep it",
                    &[
                        ("name", &pretty_name(name)),
                        ("lvl", &lvl_txt),
                        ("note", &item_note),
                        ("price", &price.to_string()),
                        ("tries", &tries),
                    ],
                )
            }
            Matched::Sells { item, count, price, price_item } => {
                let qty = if *count > 1 { format!("{count}x ") } else { String::new() };
                crate::lang::trf(
                    "{qty}{item} for {price} {price_item}, try {tries}. Trade once to keep it",
                    &[
                        ("qty", &qty),
                        ("item", &pretty_name(item)),
                        ("price", &price.to_string()),
                        ("price_item", &pretty_name(price_item)),
                        ("tries", &tries),
                    ],
                )
            }
            Matched::Buys { item, count, result_item, result_count } => crate::lang::trf(
                "{count} {item} -> {result_count} {result}, try {tries}. Trade once to keep it",
                &[
                    ("count", &count.to_string()),
                    ("item", &pretty_name(item)),
                    ("result_count", &result_count.to_string()),
                    ("result", &pretty_name(result_item)),
                    ("tries", &tries),
                ],
            ),
        }
    }
}

fn pretty_name(id: &str) -> String {
    short_id(id).replace('_', " ")
}

/// Matches a single offer against wanted enchantments and/or wanted trade items.
pub fn match_offer(
    offer: &OfferView<'_>,
    enchantments: &[String],
    items: &[String],
    side: TradeSide,
    max_level: bool,
    max_cost: u32,
) -> Option<Matched> {
    if !enchantments.is_empty() && offer.cost_a_count <= max_cost {
        for &(id, level) in offer.enchants {
            let short = short_id(id);
            if list_has(enchantments, short) {
                let required = max_enchant_level(short).unwrap_or(1);
                if !max_level || level >= required {
                    return Some(Matched::Enchantment {
                        name: short.to_owned(),
                        level,
                        price: offer.cost_a_count,
                        result_item: short_id(offer.result_item).to_owned(),
                    });
                }
            }
        }
    }

    if !items.is_empty() {
        let check_sells = matches!(side, TradeSide::Any | TradeSide::Sells);
        let check_buys = matches!(side, TradeSide::Any | TradeSide::Buys);

        if check_sells && offer.cost_a_count <= max_cost && list_has(items, offer.result_item) {
            return Some(Matched::Sells {
                item: short_id(offer.result_item).to_owned(),
                count: offer.result_count.max(1),
                price: offer.cost_a_count,
                price_item: short_id(offer.cost_a_item).to_owned(),
            });
        }
        if check_buys {
            if offer.cost_a_count <= max_cost && list_has(items, offer.cost_a_item) {
                return Some(Matched::Buys {
                    item: short_id(offer.cost_a_item).to_owned(),
                    count: offer.cost_a_count,
                    result_item: short_id(offer.result_item).to_owned(),
                    result_count: offer.result_count.max(1),
                });
            }
            if let Some(cost_b) = offer.cost_b_item
                && offer.cost_b_count <= max_cost
                && list_has(items, cost_b)
            {
                return Some(Matched::Buys {
                    item: short_id(cost_b).to_owned(),
                    count: offer.cost_b_count,
                    result_item: short_id(offer.result_item).to_owned(),
                    result_count: offer.result_count.max(1),
                });
            }
        }
    }

    None
}

/// Legacy helper kept for direct enchantment matching.
pub fn matching<'a>(
    book: impl IntoIterator<Item = (&'a str, u32)>,
    wanted: &[&str],
    max_level: bool,
    price: u32,
    most: u32,
) -> Option<(&'static str, u32)> {
    if price > most {
        return None;
    }
    book.into_iter().find_map(|(id, level)| {
        let short = short_id(id);
        let &(name, max) = ENCHANTMENTS.iter().find(|e| e.0 == short)?;
        (wanted.contains(&name) && (!max_level || level >= max)).then_some((name, level))
    })
}

/// What the rolling remembers between ticks. The rest is read off the world.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The villager's entity id; `None` before the start.
    pub villager: Option<u32>,
    /// The workstation type locked in for this rolling session.
    pub workstation: Option<&'static Workstation>,
    /// Where the workstation goes.
    pub spot: [i32; 3],
    /// The offers seen had nothing wanted: the workstation comes down.
    pub rejected: bool,
    /// The villager was clicked and their window is awaited.
    pub asked: bool,
    /// The dig under way.
    pub dig: Option<([i32; 3], f32)>,
    /// Ticks to the next action.
    pub wait: u32,
    /// Ticks spent waiting on the same thing.
    pub stuck: u32,
    /// Offers looked at so far.
    pub tries: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_workstations_are_consistent() {
        assert!(NAMES.len() == ENCHANTMENTS.len() && NAMES.iter().zip(ENCHANTMENTS).all(|(n, e)| *n == e.0));
        assert_eq!(WORKSTATION_CHOICES.len(), WORKSTATIONS.len() + 1);
        for (i, ws) in WORKSTATIONS.iter().enumerate() {
            assert_eq!(WORKSTATION_CHOICES[i + 1], ws.label);
            assert_eq!(workstation_by_choice(ws.label), Some(ws));
            assert_eq!(workstation_by_profession(ws.profession), Some(ws));
            assert_eq!(workstation_by_block(ws.block), Some(ws));
        }
        assert_eq!(workstation_by_choice("Auto"), None);
        assert_eq!(TradeSide::from_choice("Villager sells"), TradeSide::Sells);
        assert_eq!(TradeSide::from_choice("Villager buys"), TradeSide::Buys);
        assert_eq!(TradeSide::from_choice("Any"), TradeSide::Any);
        assert_eq!(
            workstation_by_block("minecraft:water_cauldron").map(|w| w.profession),
            Some("minecraft:leatherworker")
        );
    }

    #[test]
    fn matches_enchantments_and_any_trade_item() {
        let book_offer = OfferView {
            cost_a_item: "minecraft:emerald",
            cost_a_count: 16,
            cost_b_item: Some("minecraft:book"),
            cost_b_count: 1,
            result_item: "minecraft:enchanted_book",
            result_count: 1,
            enchants: &[("minecraft:efficiency", 3)],
        };
        assert!(match_offer(&book_offer, &["efficiency".into()], &[], TradeSide::Any, true, 64).is_none());
        assert!(matches!(
            match_offer(&book_offer, &["efficiency".into()], &[], TradeSide::Any, false, 64),
            Some(Matched::Enchantment { ref name, level: 3, price: 16, .. }) if name == "efficiency"
        ));
        assert!(match_offer(&book_offer, &["efficiency".into()], &[], TradeSide::Any, false, 12).is_none());

        // Farmer buying carrots for emeralds
        let carrot_offer = OfferView {
            cost_a_item: "minecraft:carrot",
            cost_a_count: 22,
            cost_b_item: None,
            cost_b_count: 0,
            result_item: "minecraft:emerald",
            result_count: 1,
            enchants: &[],
        };
        assert!(match_offer(&carrot_offer, &[], &["carrot".into()], TradeSide::Sells, true, 64).is_none());
        assert!(matches!(
            match_offer(&carrot_offer, &[], &["carrot".into()], TradeSide::Buys, true, 64),
            Some(Matched::Buys { ref item, count: 22, .. }) if item == "carrot"
        ));
        assert!(matches!(
            match_offer(&carrot_offer, &[], &["minecraft:carrot".into()], TradeSide::Any, true, 22),
            Some(Matched::Buys { ref item, count: 22, .. }) if item == "carrot"
        ));
        assert!(match_offer(&carrot_offer, &[], &["carrot".into()], TradeSide::Any, true, 20).is_none());

        // Fletcher selling arrows
        let arrow_offer = OfferView {
            cost_a_item: "minecraft:emerald",
            cost_a_count: 1,
            cost_b_item: None,
            cost_b_count: 0,
            result_item: "minecraft:arrow",
            result_count: 16,
            enchants: &[],
        };
        assert!(matches!(
            match_offer(&arrow_offer, &[], &["arrow".into()], TradeSide::Sells, true, 64),
            Some(Matched::Sells { ref item, count: 16, price: 1, .. }) if item == "arrow"
        ));
        assert!(match_offer(&arrow_offer, &[], &["arrow".into()], TradeSide::Buys, true, 64).is_none());
    }
}
