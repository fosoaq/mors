//! Structure and feature loot item lists used to determine which generated containers can roll
//! a chosen item.

pub const VILLAGE: [&str; 89] = [
    "minecraft:acacia_sapling", "minecraft:apple", "minecraft:arrow", "minecraft:barrel", "minecraft:beef",
    "minecraft:beetroot_seeds", "minecraft:beetroot_soup", "minecraft:black_wool", "minecraft:blue_ice",
    "minecraft:book", "minecraft:bread", "minecraft:brown_wool", "minecraft:bucket", "minecraft:bundle",
    "minecraft:cactus", "minecraft:clay_ball", "minecraft:coal", "minecraft:cod", "minecraft:compass",
    "minecraft:copper_horse_armor", "minecraft:copper_spear", "minecraft:dandelion", "minecraft:dead_bush",
    "minecraft:diamond", "minecraft:diamond_horse_armor", "minecraft:egg", "minecraft:emerald", "minecraft:feather",
    "minecraft:fern", "minecraft:flint", "minecraft:flower_pot", "minecraft:furnace", "minecraft:gold_ingot",
    "minecraft:gold_nugget", "minecraft:golden_horse_armor", "minecraft:gray_wool", "minecraft:green_dye",
    "minecraft:iron_boots", "minecraft:iron_chestplate", "minecraft:iron_helmet", "minecraft:iron_horse_armor",
    "minecraft:iron_ingot", "minecraft:iron_leggings", "minecraft:iron_nugget", "minecraft:iron_pickaxe",
    "minecraft:iron_shovel", "minecraft:iron_spear", "minecraft:iron_sword", "minecraft:lapis_lazuli",
    "minecraft:large_fern", "minecraft:leather", "minecraft:leather_boots", "minecraft:leather_chestplate",
    "minecraft:leather_helmet", "minecraft:leather_leggings", "minecraft:light_gray_wool", "minecraft:map",
    "minecraft:mutton", "minecraft:oak_sapling", "minecraft:obsidian", "minecraft:paper", "minecraft:poppy",
    "minecraft:porkchop", "minecraft:potato", "minecraft:pumpkin_pie", "minecraft:pumpkin_seeds", "minecraft:redstone",
    "minecraft:rotten_flesh", "minecraft:saddle", "minecraft:salmon", "minecraft:shears", "minecraft:short_grass",
    "minecraft:smooth_stone", "minecraft:snow_block", "minecraft:snowball", "minecraft:spruce_log",
    "minecraft:spruce_sapling", "minecraft:spruce_sign", "minecraft:stick", "minecraft:stone", "minecraft:stone_bricks",
    "minecraft:sweet_berries", "minecraft:tall_grass", "minecraft:torch", "minecraft:water_bucket", "minecraft:wheat",
    "minecraft:wheat_seeds", "minecraft:white_wool", "minecraft:yellow_dye",
];

pub const PILLAGER_OUTPOST: [&str; 12] = [
    "minecraft:arrow", "minecraft:carrot", "minecraft:crossbow", "minecraft:dark_oak_log",
    "minecraft:experience_bottle", "minecraft:goat_horn", "minecraft:iron_ingot", "minecraft:potato",
    "minecraft:sentry_armor_trim_smithing_template", "minecraft:string", "minecraft:tripwire_hook", "minecraft:wheat",
];

pub const MANSION: [&str; 24] = [
    "minecraft:beetroot_seeds", "minecraft:bone", "minecraft:bread", "minecraft:bucket",
    "minecraft:chainmail_chestplate", "minecraft:coal", "minecraft:diamond_chestplate", "minecraft:diamond_hoe",
    "minecraft:enchanted_golden_apple", "minecraft:gold_ingot", "minecraft:golden_apple", "minecraft:gunpowder",
    "minecraft:iron_ingot", "minecraft:lead", "minecraft:melon_seeds", "minecraft:music_disc_13",
    "minecraft:music_disc_cat", "minecraft:pumpkin_seeds", "minecraft:redstone", "minecraft:resin_clump",
    "minecraft:rotten_flesh", "minecraft:string", "minecraft:vex_armor_trim_smithing_template", "minecraft:wheat",
];

pub const STRONGHOLD: [&str; 26] = [
    "minecraft:apple", "minecraft:book", "minecraft:bread", "minecraft:coal", "minecraft:compass",
    "minecraft:copper_horse_armor", "minecraft:diamond", "minecraft:diamond_horse_armor", "minecraft:ender_pearl",
    "minecraft:eye_armor_trim_smithing_template", "minecraft:gold_ingot", "minecraft:golden_apple",
    "minecraft:golden_horse_armor", "minecraft:iron_boots", "minecraft:iron_chestplate", "minecraft:iron_helmet",
    "minecraft:iron_horse_armor", "minecraft:iron_ingot", "minecraft:iron_leggings", "minecraft:iron_pickaxe",
    "minecraft:iron_sword", "minecraft:leather", "minecraft:map", "minecraft:music_disc_otherside", "minecraft:paper",
    "minecraft:redstone",
];

pub const DESERT_PYRAMID: [&str; 23] = [
    "minecraft:archer_pottery_sherd", "minecraft:bone", "minecraft:copper_horse_armor", "minecraft:diamond",
    "minecraft:diamond_horse_armor", "minecraft:dune_armor_trim_smithing_template", "minecraft:emerald",
    "minecraft:enchanted_golden_apple", "minecraft:gold_ingot", "minecraft:golden_apple",
    "minecraft:golden_horse_armor", "minecraft:gunpowder", "minecraft:iron_horse_armor", "minecraft:iron_ingot",
    "minecraft:leather", "minecraft:miner_pottery_sherd", "minecraft:prize_pottery_sherd", "minecraft:rotten_flesh",
    "minecraft:sand", "minecraft:skull_pottery_sherd", "minecraft:spider_eye", "minecraft:string", "minecraft:tnt",
];

pub const JUNGLE_PYRAMID: [&str; 13] = [
    "minecraft:bamboo", "minecraft:bone", "minecraft:copper_horse_armor", "minecraft:diamond",
    "minecraft:diamond_horse_armor", "minecraft:emerald", "minecraft:gold_ingot", "minecraft:golden_horse_armor",
    "minecraft:iron_horse_armor", "minecraft:iron_ingot", "minecraft:leather", "minecraft:rotten_flesh",
    "minecraft:wild_armor_trim_smithing_template",
];

pub const IGLOO: [&str; 8] = [
    "minecraft:apple", "minecraft:coal", "minecraft:emerald", "minecraft:gold_nugget", "minecraft:golden_apple",
    "minecraft:rotten_flesh", "minecraft:stone_axe", "minecraft:wheat",
];

pub const SHIPWRECK: [&str; 36] = [
    "minecraft:bamboo", "minecraft:book", "minecraft:buried_treasure_map", "minecraft:carrot", "minecraft:clock",
    "minecraft:coal", "minecraft:coast_armor_trim_smithing_template", "minecraft:compass",
    "minecraft:copper_nautilus_armor", "minecraft:diamond", "minecraft:diamond_nautilus_armor", "minecraft:emerald",
    "minecraft:experience_bottle", "minecraft:feather", "minecraft:gold_ingot", "minecraft:gold_nugget",
    "minecraft:golden_nautilus_armor", "minecraft:gunpowder", "minecraft:iron_ingot", "minecraft:iron_nautilus_armor",
    "minecraft:iron_nugget", "minecraft:lapis_lazuli", "minecraft:leather_boots", "minecraft:leather_chestplate",
    "minecraft:leather_helmet", "minecraft:leather_leggings", "minecraft:map", "minecraft:moss_block",
    "minecraft:paper", "minecraft:poisonous_potato", "minecraft:potato", "minecraft:pumpkin", "minecraft:rotten_flesh",
    "minecraft:suspicious_stew", "minecraft:tnt", "minecraft:wheat",
];

pub const OCEAN_RUIN: [&str; 26] = [
    "minecraft:angler_pottery_sherd", "minecraft:blade_pottery_sherd", "minecraft:buried_treasure_map",
    "minecraft:coal", "minecraft:copper_nautilus_armor", "minecraft:diamond_nautilus_armor", "minecraft:emerald",
    "minecraft:explorer_pottery_sherd", "minecraft:fishing_rod", "minecraft:gold_nugget", "minecraft:golden_apple",
    "minecraft:golden_helmet", "minecraft:golden_nautilus_armor", "minecraft:iron_axe", "minecraft:iron_nautilus_armor",
    "minecraft:leather_chestplate", "minecraft:mourner_pottery_sherd", "minecraft:plenty_pottery_sherd",
    "minecraft:rotten_flesh", "minecraft:shelter_pottery_sherd", "minecraft:sniffer_egg",
    "minecraft:snort_pottery_sherd", "minecraft:stone_axe", "minecraft:stone_spear", "minecraft:wheat",
    "minecraft:wooden_hoe",
];

pub const BURIED_TREASURE: [&str; 17] = [
    "minecraft:cooked_cod", "minecraft:cooked_salmon", "minecraft:copper_nautilus_armor", "minecraft:diamond",
    "minecraft:diamond_nautilus_armor", "minecraft:emerald", "minecraft:gold_ingot", "minecraft:golden_nautilus_armor",
    "minecraft:heart_of_the_sea", "minecraft:iron_ingot", "minecraft:iron_nautilus_armor", "minecraft:iron_spear",
    "minecraft:iron_sword", "minecraft:leather_chestplate", "minecraft:potion", "minecraft:prismarine_crystals",
    "minecraft:tnt",
];

pub const RUINED_PORTAL: [&str; 26] = [
    "minecraft:bell", "minecraft:clock", "minecraft:enchanted_golden_apple", "minecraft:fire_charge", "minecraft:flint",
    "minecraft:flint_and_steel", "minecraft:glistering_melon_slice", "minecraft:gold_block", "minecraft:gold_ingot",
    "minecraft:gold_nugget", "minecraft:golden_apple", "minecraft:golden_axe", "minecraft:golden_boots",
    "minecraft:golden_carrot", "minecraft:golden_chestplate", "minecraft:golden_helmet", "minecraft:golden_hoe",
    "minecraft:golden_horse_armor", "minecraft:golden_leggings", "minecraft:golden_pickaxe", "minecraft:golden_shovel",
    "minecraft:golden_sword", "minecraft:iron_nugget", "minecraft:light_weighted_pressure_plate", "minecraft:lodestone",
    "minecraft:obsidian",
];

pub const ANCIENT_CITY: [&str; 32] = [
    "minecraft:amethyst_shard", "minecraft:baked_potato", "minecraft:bone", "minecraft:book", "minecraft:candle",
    "minecraft:coal", "minecraft:compass", "minecraft:diamond_hoe", "minecraft:diamond_horse_armor",
    "minecraft:diamond_leggings", "minecraft:disc_fragment_5", "minecraft:echo_shard",
    "minecraft:enchanted_golden_apple", "minecraft:experience_bottle", "minecraft:glow_berries",
    "minecraft:golden_carrot", "minecraft:iron_leggings", "minecraft:lead", "minecraft:leather",
    "minecraft:music_disc_13", "minecraft:music_disc_cat", "minecraft:music_disc_otherside", "minecraft:packed_ice",
    "minecraft:potion", "minecraft:sculk", "minecraft:sculk_catalyst", "minecraft:sculk_sensor",
    "minecraft:silence_armor_trim_smithing_template", "minecraft:snowball", "minecraft:soul_torch",
    "minecraft:suspicious_stew", "minecraft:ward_armor_trim_smithing_template",
];

pub const TRIAL_CHAMBERS: [&str; 37] = [
    "minecraft:acacia_planks", "minecraft:amethyst_shard", "minecraft:arrow", "minecraft:baked_potato",
    "minecraft:bamboo_hanging_sign", "minecraft:bamboo_planks", "minecraft:bone_meal", "minecraft:bucket",
    "minecraft:cake", "minecraft:compass", "minecraft:diamond", "minecraft:diamond_axe", "minecraft:diamond_block",
    "minecraft:diamond_pickaxe", "minecraft:emerald", "minecraft:emerald_block", "minecraft:ender_pearl",
    "minecraft:glow_berries", "minecraft:golden_axe", "minecraft:golden_pickaxe", "minecraft:honeycomb",
    "minecraft:iron_axe", "minecraft:iron_block", "minecraft:iron_ingot", "minecraft:milk_bucket",
    "minecraft:moss_block", "minecraft:music_disc_creator_music_box", "minecraft:potion", "minecraft:scaffolding",
    "minecraft:stick", "minecraft:stone_axe", "minecraft:stone_pickaxe", "minecraft:tipped_arrow", "minecraft:torch",
    "minecraft:trial_key", "minecraft:tuff", "minecraft:wooden_axe",
];

pub const TRAIL_RUINS: [&str; 43] = [
    "minecraft:beetroot_seeds", "minecraft:blue_dye", "minecraft:blue_stained_glass_pane", "minecraft:brick",
    "minecraft:brown_candle", "minecraft:burn_pottery_sherd", "minecraft:clay", "minecraft:coal",
    "minecraft:danger_pottery_sherd", "minecraft:dead_bush", "minecraft:emerald", "minecraft:flower_pot",
    "minecraft:friend_pottery_sherd", "minecraft:gold_nugget", "minecraft:green_candle",
    "minecraft:heart_pottery_sherd", "minecraft:heartbreak_pottery_sherd",
    "minecraft:host_armor_trim_smithing_template", "minecraft:howl_pottery_sherd", "minecraft:lead",
    "minecraft:light_blue_dye", "minecraft:light_blue_stained_glass_pane", "minecraft:magenta_stained_glass_pane",
    "minecraft:music_disc_relic", "minecraft:oak_hanging_sign", "minecraft:orange_dye",
    "minecraft:pink_stained_glass_pane", "minecraft:purple_candle", "minecraft:purple_stained_glass_pane",
    "minecraft:raiser_armor_trim_smithing_template", "minecraft:red_candle", "minecraft:red_stained_glass_pane",
    "minecraft:shaper_armor_trim_smithing_template", "minecraft:sheaf_pottery_sherd", "minecraft:spruce_hanging_sign",
    "minecraft:string", "minecraft:wayfinder_armor_trim_smithing_template", "minecraft:wheat", "minecraft:wheat_seeds",
    "minecraft:white_dye", "minecraft:wooden_hoe", "minecraft:yellow_dye", "minecraft:yellow_stained_glass_pane",
];

pub const ABANDONED_CAMP: [&str; 42] = [
    "minecraft:abandoned_camp_map", "minecraft:arrow", "minecraft:bone", "minecraft:bow", "minecraft:bucket",
    "minecraft:bundle", "minecraft:buried_ancient_city_map", "minecraft:buried_mineshaft_map",
    "minecraft:buried_trial_chambers_map", "minecraft:cobweb", "minecraft:compass", "minecraft:copper_axe",
    "minecraft:copper_boots", "minecraft:copper_chestplate", "minecraft:copper_ingot", "minecraft:copper_leggings",
    "minecraft:copper_spear", "minecraft:copper_sword", "minecraft:desert_pyramid_map", "minecraft:diamond",
    "minecraft:fishing_rod", "minecraft:flint_and_steel", "minecraft:glass_bottle", "minecraft:gold_ingot",
    "minecraft:gunpowder", "minecraft:iron_axe", "minecraft:iron_boots", "minecraft:iron_ingot",
    "minecraft:iron_leggings", "minecraft:iron_spear", "minecraft:jungle_pyramid_map", "minecraft:lead",
    "minecraft:leather", "minecraft:map", "minecraft:potion", "minecraft:rabbit_hide", "minecraft:saddle",
    "minecraft:shears", "minecraft:spyglass", "minecraft:warm_ocean_ruins_map", "minecraft:white_candle",
    "minecraft:woodland_mansion_map",
];

pub const MINESHAFT: [&str; 21] = [
    "minecraft:activator_rail", "minecraft:beetroot_seeds", "minecraft:bread", "minecraft:coal",
    "minecraft:detector_rail", "minecraft:diamond", "minecraft:enchanted_golden_apple", "minecraft:glow_berries",
    "minecraft:gold_ingot", "minecraft:golden_apple", "minecraft:iron_ingot", "minecraft:iron_pickaxe",
    "minecraft:lapis_lazuli", "minecraft:melon_seeds", "minecraft:music_disc_bounce", "minecraft:name_tag",
    "minecraft:powered_rail", "minecraft:pumpkin_seeds", "minecraft:rail", "minecraft:redstone", "minecraft:torch",
];

pub const DUNGEON: [&str; 25] = [
    "minecraft:beetroot_seeds", "minecraft:bone", "minecraft:bread", "minecraft:bucket", "minecraft:coal",
    "minecraft:copper_horse_armor", "minecraft:diamond_horse_armor", "minecraft:enchanted_golden_apple",
    "minecraft:gold_ingot", "minecraft:golden_apple", "minecraft:golden_horse_armor", "minecraft:gunpowder",
    "minecraft:iron_horse_armor", "minecraft:iron_ingot", "minecraft:leather", "minecraft:melon_seeds",
    "minecraft:music_disc_13", "minecraft:music_disc_cat", "minecraft:music_disc_otherside", "minecraft:name_tag",
    "minecraft:pumpkin_seeds", "minecraft:redstone", "minecraft:rotten_flesh", "minecraft:string", "minecraft:wheat",
];

pub const DESERT_WELL: [&str; 6] = [
    "minecraft:arms_up_pottery_sherd", "minecraft:brewer_pottery_sherd", "minecraft:brick", "minecraft:emerald",
    "minecraft:stick", "minecraft:suspicious_stew",
];

pub const OMINOUS_VAULT: [&str; 1] = ["minecraft:heavy_core"];

pub const TRIAL_SPAWNER: [&str; 2] = ["minecraft:trial_key", "minecraft:ominous_trial_key"];

pub const FORTRESS: [&str; 14] = [
    "minecraft:copper_horse_armor", "minecraft:diamond", "minecraft:diamond_horse_armor", "minecraft:flint_and_steel",
    "minecraft:gold_ingot", "minecraft:golden_chestplate", "minecraft:golden_horse_armor", "minecraft:golden_sword",
    "minecraft:iron_horse_armor", "minecraft:iron_ingot", "minecraft:nether_wart", "minecraft:obsidian",
    "minecraft:rib_armor_trim_smithing_template", "minecraft:saddle",
];

pub const BASTION: [&str; 53] = [
    "minecraft:ancient_debris", "minecraft:arrow", "minecraft:bone_block", "minecraft:cooked_porkchop",
    "minecraft:crimson_fungus", "minecraft:crimson_nylium", "minecraft:crimson_roots", "minecraft:crossbow",
    "minecraft:crying_obsidian", "minecraft:diamond", "minecraft:diamond_boots", "minecraft:diamond_chestplate",
    "minecraft:diamond_helmet", "minecraft:diamond_leggings", "minecraft:diamond_pickaxe", "minecraft:diamond_shovel",
    "minecraft:diamond_spear", "minecraft:diamond_sword", "minecraft:enchanted_golden_apple",
    "minecraft:gilded_blackstone", "minecraft:glowstone", "minecraft:gold_block", "minecraft:gold_ingot",
    "minecraft:gold_nugget", "minecraft:golden_apple", "minecraft:golden_axe", "minecraft:golden_boots",
    "minecraft:golden_carrot", "minecraft:golden_chestplate", "minecraft:golden_helmet", "minecraft:golden_leggings",
    "minecraft:golden_sword", "minecraft:iron_block", "minecraft:iron_chain", "minecraft:iron_ingot",
    "minecraft:iron_nugget", "minecraft:iron_sword", "minecraft:leather", "minecraft:lodestone",
    "minecraft:magma_cream", "minecraft:music_disc_pigstep", "minecraft:netherite_ingot", "minecraft:netherite_scrap",
    "minecraft:netherite_upgrade_smithing_template", "minecraft:obsidian", "minecraft:piglin_banner_pattern",
    "minecraft:porkchop", "minecraft:quartz", "minecraft:saddle", "minecraft:snout_armor_trim_smithing_template",
    "minecraft:soul_sand", "minecraft:spectral_arrow", "minecraft:string",
];

pub const END_CITY: [&str; 26] = [
    "minecraft:beetroot_seeds", "minecraft:copper_horse_armor", "minecraft:diamond", "minecraft:diamond_boots",
    "minecraft:diamond_chestplate", "minecraft:diamond_helmet", "minecraft:diamond_horse_armor",
    "minecraft:diamond_leggings", "minecraft:diamond_pickaxe", "minecraft:diamond_shovel", "minecraft:diamond_spear",
    "minecraft:diamond_sword", "minecraft:emerald", "minecraft:gold_ingot", "minecraft:golden_horse_armor",
    "minecraft:iron_boots", "minecraft:iron_chestplate", "minecraft:iron_helmet", "minecraft:iron_horse_armor",
    "minecraft:iron_ingot", "minecraft:iron_leggings", "minecraft:iron_pickaxe", "minecraft:iron_shovel",
    "minecraft:iron_sword", "minecraft:saddle", "minecraft:spire_armor_trim_smithing_template",
];

/// The item as `'static` when some container or feature loot source may hold it.
pub fn chest_item(id: &str) -> Option<&'static str> {
    super::STRUCTURES.iter().find_map(|k| match k.loot {
        Some(super::Loot::Items(items)) => items.iter().copied().find(|i| *i == id),
        _ => None,
    })
}
