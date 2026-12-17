//! Per-source filters ("where to search") for Seed ESP Items and Enchanted Books.

use std::collections::BTreeSet;

/// Where Seed ESP searches for items: dropped items in loaded chunks, or structure/feature loot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemSource {
    Dropped,
    Village,
    PillagerOutpost,
    Mansion,
    Stronghold,
    DesertPyramid,
    JunglePyramid,
    Igloo,
    Shipwreck,
    OceanRuin,
    BuriedTreasure,
    RuinedPortal,
    AncientCity,
    TrialChambers,
    TrailRuins,
    AbandonedCamp,
    Mineshaft,
    Dungeon,
    DesertWell,
    OminousVault,
    TrialSpawner,
    Fortress,
    Bastion,
    EndCity,
}

impl ItemSource {
    pub const ALL: [ItemSource; 24] = [
        ItemSource::Dropped,
        ItemSource::Village,
        ItemSource::PillagerOutpost,
        ItemSource::Mansion,
        ItemSource::Stronghold,
        ItemSource::DesertPyramid,
        ItemSource::JunglePyramid,
        ItemSource::Igloo,
        ItemSource::Shipwreck,
        ItemSource::OceanRuin,
        ItemSource::BuriedTreasure,
        ItemSource::RuinedPortal,
        ItemSource::AncientCity,
        ItemSource::TrialChambers,
        ItemSource::TrailRuins,
        ItemSource::AbandonedCamp,
        ItemSource::Mineshaft,
        ItemSource::Dungeon,
        ItemSource::DesertWell,
        ItemSource::OminousVault,
        ItemSource::TrialSpawner,
        ItemSource::Fortress,
        ItemSource::Bastion,
        ItemSource::EndCity,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Dropped => "dropped",
            Self::Village => "village",
            Self::PillagerOutpost => "pillager_outpost",
            Self::Mansion => "mansion",
            Self::Stronghold => "stronghold",
            Self::DesertPyramid => "desert_pyramid",
            Self::JunglePyramid => "jungle_pyramid",
            Self::Igloo => "igloo",
            Self::Shipwreck => "shipwreck",
            Self::OceanRuin => "ocean_ruin",
            Self::BuriedTreasure => "buried_treasure",
            Self::RuinedPortal => "ruined_portal",
            Self::AncientCity => "ancient_city",
            Self::TrialChambers => "trial_chambers",
            Self::TrailRuins => "trail_ruins",
            Self::AbandonedCamp => "abandoned_camp",
            Self::Mineshaft => "mineshaft",
            Self::Dungeon => "dungeon",
            Self::DesertWell => "desert_well",
            Self::OminousVault => "ominous_vault",
            Self::TrialSpawner => "trial_spawner",
            Self::Fortress => "fortress",
            Self::Bastion => "bastion",
            Self::EndCity => "end_city",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dropped => "Ground",
            Self::Village => "Village",
            Self::PillagerOutpost => "Outpost",
            Self::Mansion => "Mansion",
            Self::Stronghold => "Stronghold",
            Self::DesertPyramid => "Pyramid",
            Self::JunglePyramid => "Jungle",
            Self::Igloo => "Igloo",
            Self::Shipwreck => "Shipwreck",
            Self::OceanRuin => "Ocean Ruin",
            Self::BuriedTreasure => "Treasure",
            Self::RuinedPortal => "Portal",
            Self::AncientCity => "Ancient City",
            Self::TrialChambers => "Trials",
            Self::TrailRuins => "Trail Ruins",
            Self::AbandonedCamp => "Camp",
            Self::Mineshaft => "Mineshaft",
            Self::Dungeon => "Dungeon",
            Self::DesertWell => "Desert Well",
            Self::OminousVault => "Vault",
            Self::TrialSpawner => "Spawner",
            Self::Fortress => "Fortress",
            Self::Bastion => "Bastion",
            Self::EndCity => "End City",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let key = key.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn from_structure_key(key: &str) -> Option<Self> {
        Some(match key {
            "items_village" => Self::Village,
            "items_pillager_outpost" => Self::PillagerOutpost,
            "items_mansion" => Self::Mansion,
            "items_stronghold" => Self::Stronghold,
            "items_desert_pyramid" => Self::DesertPyramid,
            "items_jungle_pyramid" => Self::JunglePyramid,
            "items_igloo" => Self::Igloo,
            "items_shipwreck" => Self::Shipwreck,
            "items_ocean_ruin" => Self::OceanRuin,
            "items_buried_treasure" => Self::BuriedTreasure,
            "items_ruined_portal" | "items_nether_ruined_portal" => Self::RuinedPortal,
            "items_ancient_city" => Self::AncientCity,
            "items_trial_chambers" => Self::TrialChambers,
            "items_trail_ruins" => Self::TrailRuins,
            "items_abandoned_camp" => Self::AbandonedCamp,
            "items_mineshaft" => Self::Mineshaft,
            "items_dungeon" => Self::Dungeon,
            "items_desert_well" => Self::DesertWell,
            "items_ominous_vault" => Self::OminousVault,
            "items_trial_spawner" => Self::TrialSpawner,
            "items_fortress" => Self::Fortress,
            "items_bastion_remnant" => Self::Bastion,
            "items_end_city" => Self::EndCity,
            _ => return None,
        })
    }
}

/// Selected item search sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemSources(pub BTreeSet<ItemSource>);

impl Default for ItemSources {
    fn default() -> Self {
        Self::all()
    }
}

impl ItemSources {
    pub fn all() -> Self {
        Self(ItemSource::ALL.into_iter().collect())
    }

    pub fn none() -> Self {
        Self(BTreeSet::new())
    }

    pub fn ground_only() -> Self {
        let mut s = BTreeSet::new();
        s.insert(ItemSource::Dropped);
        Self(s)
    }

    pub fn structures_only() -> Self {
        Self(ItemSource::ALL.into_iter().filter(|s| *s != ItemSource::Dropped).collect())
    }

    pub fn toggle(&mut self, source: ItemSource) -> bool {
        if !self.0.remove(&source) {
            self.0.insert(source);
            true
        } else {
            false
        }
    }

    pub fn contains(&self, source: ItemSource) -> bool {
        self.0.contains(&source)
    }

    pub fn allows_dropped(&self) -> bool {
        self.0.contains(&ItemSource::Dropped)
    }

    pub fn allows_kind_key(&self, key: &str) -> bool {
        ItemSource::from_structure_key(key).is_some_and(|s| self.0.contains(&s))
    }

    pub fn line(&self) -> String {
        if self.0.len() == ItemSource::ALL.len() {
            return "*".to_owned();
        }
        self.0.iter().map(|s| s.key()).collect::<Vec<_>>().join(",")
    }

    pub fn read(line: &str) -> Self {
        let trimmed = line.trim();
        if trimmed == "*" {
            return Self::all();
        }
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            return Self::none();
        }
        Self(trimmed.split(',').filter_map(ItemSource::from_key).collect())
    }
}

/// Where Seed ESP searches for enchanted books in world-generated structure loot chests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BookSource {
    AncientCity,
    Bastion,
    Stronghold,
    DesertPyramid,
    JunglePyramid,
    Mansion,
    PillagerOutpost,
    OceanRuin,
    Mineshaft,
    Dungeon,
}

impl BookSource {
    pub const ALL: [BookSource; 10] = [
        BookSource::AncientCity,
        BookSource::Bastion,
        BookSource::Stronghold,
        BookSource::DesertPyramid,
        BookSource::JunglePyramid,
        BookSource::Mansion,
        BookSource::PillagerOutpost,
        BookSource::OceanRuin,
        BookSource::Mineshaft,
        BookSource::Dungeon,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::AncientCity => "ancient_city",
            Self::Bastion => "bastion",
            Self::Stronghold => "stronghold",
            Self::DesertPyramid => "desert_pyramid",
            Self::JunglePyramid => "jungle_pyramid",
            Self::Mansion => "mansion",
            Self::PillagerOutpost => "pillager_outpost",
            Self::OceanRuin => "ocean_ruin",
            Self::Mineshaft => "mineshaft",
            Self::Dungeon => "dungeon",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AncientCity => "Ancient City",
            Self::Bastion => "Bastion",
            Self::Stronghold => "Stronghold",
            Self::DesertPyramid => "Desert Pyramid",
            Self::JunglePyramid => "Jungle Temple",
            Self::Mansion => "Mansion",
            Self::PillagerOutpost => "Outpost",
            Self::OceanRuin => "Ocean Ruin",
            Self::Mineshaft => "Mineshaft",
            Self::Dungeon => "Dungeon",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let key = key.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn from_structure_key(key: &str) -> Option<Self> {
        Some(match key {
            "books_ancient_city" => Self::AncientCity,
            "books_mansion" => Self::Mansion,
            "books_stronghold" => Self::Stronghold,
            "books_desert_pyramid" => Self::DesertPyramid,
            "books_jungle_pyramid" => Self::JunglePyramid,
            "books_pillager_outpost" => Self::PillagerOutpost,
            "books_ocean_ruin" => Self::OceanRuin,
            "books_mineshaft" => Self::Mineshaft,
            "books_dungeon" => Self::Dungeon,
            "books_bastion" => Self::Bastion,
            _ => return None,
        })
    }
}

/// Selected enchanted book search sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookSources(pub BTreeSet<BookSource>);

impl Default for BookSources {
    fn default() -> Self {
        Self::all()
    }
}

impl BookSources {
    pub fn all() -> Self {
        Self(BookSource::ALL.into_iter().collect())
    }

    pub fn none() -> Self {
        Self(BTreeSet::new())
    }

    pub fn toggle(&mut self, source: BookSource) -> bool {
        if !self.0.remove(&source) {
            self.0.insert(source);
            true
        } else {
            false
        }
    }

    pub fn contains(&self, source: BookSource) -> bool {
        self.0.contains(&source)
    }

    pub fn allows_kind_key(&self, key: &str) -> bool {
        BookSource::from_structure_key(key).is_some_and(|s| self.0.contains(&s))
    }

    pub fn line(&self) -> String {
        if self.0.len() == BookSource::ALL.len() {
            return "*".to_owned();
        }
        self.0.iter().map(|s| s.key()).collect::<Vec<_>>().join(",")
    }

    pub fn read(line: &str) -> Self {
        let trimmed = line.trim();
        if trimmed == "*" {
            return Self::all();
        }
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            return Self::none();
        }
        Self(trimmed.split(',').filter_map(BookSource::from_key).collect())
    }
}
