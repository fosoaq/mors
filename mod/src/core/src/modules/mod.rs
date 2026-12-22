//! Every module: its description (settings, bind) and its decisions, free of game types. The
//! game side (`mod/src/game/`) reads the game for them and carries out what they decide.

pub mod abort_breaking;
pub mod admin_tools;
pub mod aim_assist;
pub mod air_jump;
pub mod air_place;
pub mod ambience;
pub mod anchor;
pub mod anchor_aura;
pub mod anti_afk;
pub mod anti_anvil;
pub mod anti_bed;
pub mod anti_blind;
pub mod anti_bot;
pub mod anti_bounce;
pub mod anti_drop;
pub mod anti_exploit;
pub mod anti_hunger;
pub mod anti_levitation;
pub mod anti_reduced_debug_info;
pub mod anti_vanish;
pub mod anti_void;
pub mod anticheat_detect;
pub mod arrow_dodge;
pub mod arrows;
pub mod aspect;
pub mod attribute_swap;
pub mod auto_armor;
pub mod auto_bow;
pub mod auto_break;
pub mod auto_breed;
pub mod auto_brewer;
pub mod auto_build;
pub mod auto_chat_game;
pub mod auto_city;
pub mod auto_clicker;
pub mod auto_crafter;
pub mod auto_disable;
pub mod auto_eat;
pub mod auto_f5;
pub mod auto_farm;
pub mod auto_fish;
pub mod auto_gap;
pub mod auto_jump;
pub mod auto_log;
pub mod auto_login;
pub mod auto_mend;
pub mod auto_mount;
pub mod auto_nametag;
pub mod auto_reconnect;
pub mod auto_replenish;
pub mod auto_respawn;
pub mod auto_rod;
pub mod auto_run;
pub mod auto_shearer;
pub mod auto_shoot;
pub mod auto_sign;
pub mod auto_smelter;
pub mod auto_tool;
pub mod auto_totem;
pub mod auto_trap;
pub mod auto_walk;
pub mod auto_wasp;
pub mod auto_weapon;
pub mod auto_web;
pub mod auto_wind_charge;
pub mod avoid_hazards;
pub mod backtrack;
pub mod base_guard;
pub mod bed_aura;
pub mod bed_defender;
pub mod bed_plates;
pub mod better_chat;
pub mod better_inventory;
pub mod better_tab;
pub mod better_tooltips;
pub mod blink;
pub mod block_bounce;
pub mod block_esp;
pub mod block_outline;
pub mod block_walk;
pub mod blur;
pub mod boat_fly;
pub mod book_bot;
pub mod boss_stack;
pub mod bow_aimbot;
pub mod breadcrumbs;
pub mod break_indicators;
pub mod build_height;
pub mod burrow;
pub mod camera_clip;
pub mod camera_tweaks;
pub mod chams;
pub mod chat_log;
pub mod chest_stealer;
pub mod chest_swap;
pub mod city_esp;
pub mod claim_book;
pub mod claim_draw;
pub mod claim_esp;
pub mod claim_ground;
pub mod click_gui;
pub mod click_tp;
pub mod clutch;
pub mod collisions;
pub mod combine_mobs;
pub mod criticals;
pub mod crosshair;
pub mod crystal_aura;
pub mod crystal_view;
pub mod damage;
pub mod damage_particles;
pub mod dank_bobbing;
pub mod derp;
pub mod discord_presence;
pub mod echest_farmer;
pub mod elytra_boost;
pub mod elytra_fly;
pub mod elytra_recast;
pub mod enchant_reveal;
pub mod enderman_look;
pub mod entity_control;
pub mod esp;
pub mod exp_thrower;
pub mod extended_firework;
pub mod extinguish;
pub mod fake_coords;
pub mod fake_player;
pub mod fast_break;
pub mod fast_climb;
pub mod fast_use;
pub mod flag_check;
pub mod flamethrower;
pub mod flight;
pub mod fog;
pub mod free_look;
pub mod freecam;
pub mod freeze;
pub mod fullbright;
pub mod ghost_block;
pub mod ghost_hand;
pub mod hand_view;
pub mod hearing_ranges;
pub mod hide;
pub mod high_jump;
pub mod highway_builder;
pub mod hit_particles;
pub mod hit_sound;
pub mod hitboxes;
pub mod hole_esp;
pub mod hole_filler;
pub mod hud;
pub mod infinity_miner;
pub mod instant_rebreak;
pub mod inventory_move;
pub mod inventory_sort;
pub mod inventory_sweep;
pub mod inventory_tracker;
pub mod inventory_tweaks;
pub mod item_chams;
pub mod item_esp;
pub mod item_highlight;
pub mod item_physics;
pub mod item_scroller;
pub mod jesus;
pub mod jump_circles;
pub mod keep_sprint;
pub mod kick;
pub mod kill_aura;
pub mod light_overlay;
pub mod liquid_filler;
pub mod liquid_interact;
pub mod logout_spots;
pub mod long_jump;
pub mod mace_kill;
pub mod macros;
pub mod marker;
pub mod message_aura;
pub mod middle_click;
pub mod mob_owners;
pub mod multitask;
pub mod name_collector;
pub mod name_protect;
pub mod nametags;
pub mod new_chunks;
pub mod no_bob;
pub mod no_clip;
pub mod no_fall;
pub mod no_fov;
pub mod no_ghost_blocks;
pub mod no_interact;
pub mod no_interpolation;
pub mod no_jump_delay;
pub mod no_mining_trace;
pub mod no_miss_cooldown;
pub mod no_pitch_limit;
pub mod no_pose;
pub mod no_push;
pub mod no_render;
pub mod no_rotate;
pub mod no_slot_set;
pub mod no_slow;
pub mod no_status_effects;
pub mod no_swing;
pub mod no_web;
pub mod notebot;
pub mod notifier;
pub mod nuker;
pub mod offhand;
pub mod offhand_interact;
pub mod packet_canceller;
pub mod packet_logger;
pub mod packet_mine;
pub mod parkour;
pub mod pay_all;
pub mod phase;
pub mod ping_spoof;
pub mod plugin_scan;
pub mod pop_chams;
pub mod portals;
pub mod potion_spoof;
pub mod quiver;
pub mod reach;
pub mod reverse_step;
pub mod rotation;
pub mod safe_walk;
pub mod scaffold;
pub mod seed_cracker;
pub mod seed_esp;
pub mod self_anvil;
pub mod self_trap;
pub mod self_web;
pub mod server_spoof;
pub mod shapes;
pub mod silent_hotbar;
pub mod silent_sneak;
pub mod skin_changer;
pub mod skin_derp;
pub mod skybox;
pub mod sleep_walker;
pub mod slippy;
pub mod smooth_camera;
pub mod snap_tap;
pub mod sneak;
pub mod sound_blocker;
pub mod spammer;
pub mod spawn_proofer;
pub mod spear_kill;
pub mod speed;
pub mod speed_mine;
pub mod spider;
pub mod sprint;
pub mod staff;
pub mod stash_finder;
pub mod stealth_tunnel;
pub mod step;
pub mod storage_esp;
pub mod strafe;
pub mod super_knockback;
pub mod surround;
pub mod swarm;
pub mod sword_block;
pub mod target_esp;
pub mod target_lock;
pub mod target_strafe;
pub mod teams;
pub mod terrain_speed;
pub mod text_field_protect;
pub mod timer;
pub mod title_screen;
pub mod tnt_timer;
pub mod totem_effect;
pub mod tp_aura;
pub mod tracers;
pub mod trajectories;
pub mod trident_boost;
pub mod trigger_bot;
pub mod true_sight;
pub mod tunnel_esp;
pub mod twerk;
pub mod vehicle_one_hit;
pub mod vein_miner;
pub mod velocity;
pub mod villager_roller;
pub mod void_esp;
pub mod waypoints;
pub mod wings;
pub mod xray;
pub mod zoom;

use crate::module::Info;

/// Every module, in menu order.
pub fn all() -> Vec<Info> {
    vec![
        kill_aura::info(),
        criticals::info(),
        keep_sprint::info(),
        super_knockback::info(),
        crystal_aura::info(),
        anchor_aura::info(),
        tp_aura::info(),
        bed_aura::info(),
        hitboxes::info(),
        backtrack::info(),
        surround::info(),
        auto_trap::info(),
        hole_filler::info(),
        auto_city::info(),
        self_trap::info(),
        self_anvil::info(),
        self_anvil::auto_info(),
        anti_anvil::info(),
        anti_bed::info(),
        vehicle_one_hit::info(),
        mace_kill::info(),
        auto_shoot::info(),
        bed_defender::info(),
        auto_build::info(),
        highway_builder::info(),
        stealth_tunnel::info(),
        notebot::info(),
        inventory_tracker::info(),
        ghost_block::info(),
        ghost_hand::info(),
        infinity_miner::info(),
        swarm::info(),
        auto_web::info(),
        self_web::info(),
        no_miss_cooldown::info(),
        auto_totem::info(),
        auto_armor::info(),
        offhand::info(),
        auto_weapon::info(),
        attribute_swap::info(),
        anti_bot::info(),
        target_lock::info(),
        teams::info(),
        trigger_bot::info(),
        aim_assist::info(),
        bow_aimbot::info(),
        auto_clicker::info(),
        auto_bow::info(),
        quiver::info(),
        auto_rod::info(),
        auto_log::info(),
        arrow_dodge::info(),
        sprint::info(),
        inventory_move::info(),
        portals::info(),
        speed::info(),
        velocity::info(),
        no_push::info(),
        no_slow::info(),
        terrain_speed::info(),
        slippy::info(),
        no_web::info(),
        no_pose::info(),
        no_clip::info(),
        phase::info(),
        avoid_hazards::info(),
        block_walk::info(),
        jesus::info(),
        elytra_fly::info(),
        elytra_boost::info(),
        extended_firework::info(),
        auto_wasp::info(),
        block_bounce::info(),
        elytra_recast::info(),
        trident_boost::info(),
        boat_fly::info(),
        entity_control::info(),
        long_jump::info(),
        reverse_step::info(),
        anti_void::info(),
        clutch::info(),
        auto_wind_charge::info(),
        anti_bounce::info(),
        anchor::info(),
        auto_jump::info(),
        fast_climb::info(),
        no_jump_delay::info(),
        anti_levitation::info(),
        strafe::info(),
        target_strafe::info(),
        snap_tap::info(),
        blink::info(),
        freeze::info(),
        flight::info(),
        step::info(),
        spider::info(),
        high_jump::info(),
        air_jump::info(),
        parkour::info(),
        safe_walk::info(),
        sneak::info(),
        auto_walk::info(),
        auto_run::info(),
        silent_sneak::info(),
        auto_mount::info(),
        click_tp::info(),
        auto_respawn::info(),
        auto_eat::info(),
        auto_gap::info(),
        auto_mend::info(),
        extinguish::info(),
        auto_fish::info(),
        anti_afk::info(),
        fast_use::info(),
        reach::info(),
        chest_swap::info(),
        rotation::info(),
        no_fall::info(),
        anti_hunger::info(),
        sleep_walker::info(),
        jump_circles::info(),
        target_esp::info(),
        hit_particles::info(),
        hit_sound::info(),
        skybox::info(),
        arrows::info(),
        fog::info(),
        combine_mobs::info(),
        totem_effect::info(),
        sword_block::info(),
        item_chams::info(),
        skin_changer::info(),
        aspect::info(),
        item_physics::info(),
        crystal_view::info(),
        pop_chams::info(),
        wings::info(),
        damage::info(),
        offhand_interact::info(),
        auto_crafter::info(),
        item_scroller::info(),
        multitask::info(),
        no_swing::info(),
        no_rotate::info(),
        no_slot_set::info(),
        no_interact::info(),
        no_status_effects::info(),
        potion_spoof::info(),
        middle_click::info(),
        twerk::info(),
        derp::info(),
        skin_derp::info(),
        skin_derp::hand_info(),
        exp_thrower::info(),
        anti_drop::info(),
        chest_stealer::info(),
        inventory_tweaks::info(),
        inventory_sort::info(),
        inventory_sweep::info(),
        auto_replenish::info(),
        auto_tool::info(),
        fast_break::info(),
        speed_mine::info(),
        no_mining_trace::info(),
        auto_break::info(),
        nuker::info(),
        collisions::info(),
        packet_mine::info(),
        vein_miner::info(),
        echest_farmer::info(),
        scaffold::info(),
        air_place::info(),
        build_height::info(),
        no_ghost_blocks::info(),
        liquid_interact::info(),
        liquid_filler::info(),
        enderman_look::info(),
        spawn_proofer::info(),
        stash_finder::info(),
        flamethrower::info(),
        auto_breed::info(),
        auto_shearer::info(),
        auto_nametag::info(),
        auto_farm::info(),
        auto_smelter::info(),
        auto_brewer::info(),
        villager_roller::info(),
        instant_rebreak::info(),
        abort_breaking::info(),
        auto_sign::info(),
        book_bot::info(),
        timer::info(),
        xray::info(),
        esp::info(),
        storage_esp::info(),
        block_esp::info(),
        item_esp::info(),
        logout_spots::info(),
        breadcrumbs::info(),
        trajectories::info(),
        tnt_timer::info(),
        damage_particles::info(),
        break_indicators::info(),
        mob_owners::info(),
        hole_esp::info(),
        city_esp::info(),
        bed_plates::info(),
        marker::info(),
        light_overlay::info(),
        chams::info(),
        new_chunks::info(),
        claim_esp::info(),
        seed_cracker::info(),
        seed_esp::info(),
        seed_esp::hunt_info(),
        auto_chat_game::info(),
        spear_kill::info(),
        text_field_protect::info(),
        void_esp::info(),
        tunnel_esp::info(),
        hearing_ranges::info(),
        enchant_reveal::info(),
        block_outline::info(),
        waypoints::info(),
        tracers::info(),
        nametags::info(),
        better_tooltips::info(),
        crosshair::info(),
        silent_hotbar::info(),
        name_protect::info(),
        fake_coords::info(),
        fake_player::info(),
        fullbright::info(),
        no_interpolation::info(),
        no_render::info(),
        anti_blind::info(),
        true_sight::info(),
        no_fov::info(),
        boss_stack::info(),
        item_highlight::info(),
        better_inventory::info(),
        admin_tools::info(),
        burrow::info(),
        no_bob::info(),
        dank_bobbing::info(),
        hand_view::info(),
        blur::info(),
        smooth_camera::info(),
        sound_blocker::info(),
        ambience::info(),
        zoom::info(),
        freecam::info(),
        free_look::info(),
        no_pitch_limit::info(),
        auto_f5::info(),
        camera_tweaks::info(),
        camera_clip::info(),
        anti_vanish::info(),
        staff::info(),
        base_guard::info(),
        plugin_scan::info(),
        anticheat_detect::info(),
        anti_reduced_debug_info::info(),
        kick::info(),
        server_spoof::info(),
        ping_spoof::info(),
        flag_check::info(),
        name_collector::info(),
        message_aura::info(),
        pay_all::info(),
        auto_login::info(),
        auto_reconnect::info(),
        discord_presence::info(),
        auto_disable::info(),
        notifier::info(),
        better_tab::info(),
        better_chat::info(),
        chat_log::info(),
        spammer::info(),
        macros::info(),
        packet_logger::info(),
        packet_canceller::info(),
        anti_exploit::info(),
        hud::info(),
        hide::info(),
        click_gui::info(),
        title_screen::info(),
    ]
}

/// What modules remember between ticks.
#[derive(Default)]
pub struct States {
    pub title: crate::title::State,
    /// A title screen button pressed, run on the next tick.
    pub title_asked: Option<crate::title::Choice>,
    /// The Accounts, Proxies or Profiles window over the title, while one is open.
    pub window: Option<crate::windows::Window>,
    /// Who plays and through what, in the server list's corner.
    pub status: crate::status::State,
    pub auto_totem: auto_totem::Keeper,
    pub auto_respawn: auto_respawn::Timer,
    pub auto_eat: auto_eat::Eater,
    pub auto_fish: auto_fish::Fisher,
    pub reconnect: auto_reconnect::Tracker,
    pub anti_afk: anti_afk::State,
    pub auto_tool: auto_tool::State,
    pub nuker: nuker::State,
    pub vein_miner: vein_miner::State,
    pub scaffold: scaffold::State,
    /// The HUD's TPS: rolling window of server time updates.
    pub tps: hud::TpsTracker,
    pub spawn_proofer: spawn_proofer::State,
    pub message_aura: message_aura::State,
    pub pay_all: pay_all::State,
    pub auto_login: auto_login::State,
    /// Speed Mine: the player's state as its hook needs it.
    pub dig_body: speed_mine::Body,
    /// No Rotate: the view before a server teleport, given back after it.
    pub keep_look: Option<(f32, f32)>,
    /// Middle Click: the middle button went down since the last tick.
    pub middle_pressed: bool,
    /// EXP Thrower: ticks to the next bottle.
    pub exp_wait: u32,
    /// Click TP: the use key was down last tick.
    pub click_tp_down: bool,
    /// Auto Disable: the player was alive last tick.
    pub was_alive: bool,
    pub auto_breed: auto_breed::State,
    pub auto_shearer: auto_shearer::State,
    pub auto_nametag: auto_nametag::State,
    pub auto_mount: auto_mount::State,
    pub auto_web: auto_web::State,
    pub liquid_filler: liquid_filler::State,
    pub surround: surround::State,
    pub hole_filler: hole_filler::State,
    pub auto_trap: auto_trap::State,
    /// Air Place: ticks to the next block.
    pub air_place_wait: u32,
    /// Blocks asked for and not yet seen placed, with ticks left (no second packet meanwhile).
    pub placing: Vec<([i32; 3], u32)>,
    pub inventory_tweaks: inventory_tweaks::State,
    pub name_protect: name_protect::State,
    pub auto_farm: auto_farm::State,
    pub kill_aura: kill_aura::State,
    pub moves: crate::moves::Memory,
    pub clicker: auto_clicker::Clicker,
    pub snap: (snap_tap::Pair, snap_tap::Pair),
    /// Spammer: ticks since the last line, lines sent.
    pub spam: (u32, u64),
    /// Long Jump: a jump just boosted (Turn off after a jump).
    pub long_jumped: bool,
    pub stealer: chest_stealer::Stealer,
    pub trail: breadcrumbs::Trail,
    pub logouts: logout_spots::Spots,
    pub notifier: notifier::Watcher,
    pub new_chunks: new_chunks::Found,
    pub claim_esp: claim_esp::State,
    pub auto_chat_game: auto_chat_game::State,
    pub spear_kill: spear_kill::State,
    /// The lines of the last sign the player wrote (Auto Sign's Last).
    pub last_sign: Option<[String; 4]>,
    /// Ticks since Auto Armor, Auto Replenish and Offhand last clicked.
    pub armor_since: u32,
    pub replenish_since: u32,
    pub offhand_since: u32,
    pub mend_since: u32,
    /// The inventory's fingerprint and the ticks it has stayed so: the inventory modules click
    /// only once it is still, so no slot the server is still changing is clicked.
    pub inv_print: u64,
    pub inv_still: u32,
    /// What each hotbar slot held last tick (Auto Replenish refills a stack used up).
    pub hotbar_was: [Option<String>; 9],
    pub anti_vanish: anti_vanish::State,
    /// The server already scanned on joining (On joining).
    pub plugin_scan_done: bool,
    /// Plugin Scan's active probe under way.
    pub plugin_probe: Option<plugin_scan::Probe>,
    pub staff: staff::Tracker,
    pub base_guard: base_guard::Guard,
    pub freecam: freecam::State,
    pub free_look: free_look::Look,
    pub xray: xray::State,
    pub waypoints: waypoints::State,
    /// The click GUI's panels and what is under way in it.
    pub gui: crate::gui::ClickGui,
    /// The HUD's components (read from `hud.txt` once) and their editor.
    pub hud_layout: Option<crate::hud_layout::Layout>,
    pub hud_editor: crate::hud_layout::Editor,
    /// The connection's round trip as measured here: the own player's id and milliseconds.
    pub own_ping: Option<(u128, u32)>,
    /// Last known positive latency per player UUID for Tab and Nametags.
    pub tab_pings: better_tab::TabPings,
    /// `.hud` asked for the editor: opened once the chat has closed.
    pub open_editor: bool,
    pub flag_check: flag_check::State,
    pub extinguish: extinguish::Step,
    pub stash_finder: stash_finder::State,
    pub auto_rod: auto_rod::Step,
    /// Better Chat: the local time as its stamp shows it (the game side sets it each tick).
    pub clock: String,
    pub slippy: slippy::State,
    /// The shapes the player's own moves meet (Phase, Avoid Hazards, Block Walk, Collisions).
    pub shapes: shapes::State,
    pub hitboxes: hitboxes::State,
    pub true_sight: true_sight::State,
    pub combine_mobs: combine_mobs::State,
    pub totem_effect: totem_effect::State,
    pub pop_chams: pop_chams::State,
    /// Skin Derp / Hand Derp sent their own client information (the real one goes back after).
    pub derping: bool,
    /// Auto Anvil: ticks to the next anvil.
    pub anvil_wait: u32,
    /// Auto City queued a block (it turns off once that is dug).
    pub city_dug: bool,
    pub flamethrower: flamethrower::State,
    pub anchor_aura: anchor_aura::Step,
    pub bed_aura: bed_aura::Step,
    pub anti_bed: anti_bed::State,
    pub auto_brewer: auto_brewer::Step,
    pub villager_roller: villager_roller::State,
    /// Auto Shoot: ticks to the next throw.
    pub shoot_wait: u32,
    /// Entity Control: mounts given a saddle on this client only.
    pub spoofed_saddles: Vec<u32>,
    pub ghost_block: ghost_block::State,
    pub infinity_miner: infinity_miner::State,
    pub anticheat: anticheat_detect::State,
    pub fake_coords: fake_coords::State,
    /// Block Bounce: last tick on the ground over a bouncy block.
    pub bounce_from: bool,
    pub inventory_tracker: inventory_tracker::State,
    pub backtrack: backtrack::State,
    pub auto_crafter: auto_crafter::State,
    pub boss_stack: boss_stack::Frame,
    pub item_scroller: item_scroller::State,
    /// Admin Tools: the queued `/summon` commands and the ticks until the next one.
    pub admin_queue: std::collections::VecDeque<String>,
    pub admin_wait: u32,
    pub burrow: Option<burrow::Run>,
    pub tp_aura: tp_aura::State,
    pub silent_hotbar: silent_hotbar::State,
    pub highway: highway_builder::State,
    pub stealth_tunnel: stealth_tunnel::State,
    pub discord: discord_presence::State,
    pub notebot: notebot::State,
    pub fake_player: fake_player::State,
    /// Burrow: the jump key is held for the tick's input.
    pub burrow_jump: bool,
    /// No Jump Delay: jump was wanted on the last tick.
    pub jump_wanted: bool,
    /// Multitask: the attack key was down last tick.
    pub multitask_down: bool,
    pub markers: marker::Marks,
    /// Marker's file was read.
    pub markers_loaded: bool,
    /// Auto Build: the cells to build and the block to light, fixed when it starts.
    #[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
    pub auto_build: Option<(Vec<[i32; 3]>, Option<[i32; 3]>)>,
    pub target_lock: target_lock::State,
    pub instant_rebreak: instant_rebreak::State,
    pub packet_mine: packet_mine::State,
    pub echest: echest_farmer::State,
    /// Book Bot: ticks to the next book, books written.
    pub book: (u32, u32),
    /// Ghost Hand: the use button was down last tick.
    pub ghost_down: bool,
    /// Trident Boost: the spin attack ticks last tick.
    pub spin_was: i32,
    /// Crystal Aura: ticks to the next place and break.
    pub crystal_wait: (u32, u32),
    pub quiver: quiver::Step,
    /// Auto Break holds the attack button.
    pub auto_breaking: bool,
    /// Auto Wind Charge: on the ground last tick.
    pub was_grounded: bool,
    pub clutch: extinguish::Step,
    /// Where Clutch poured: the cell its water is in, to be picked up from.
    pub clutch_at: Option<[i32; 3]>,
    /// The hotbar slot Clutch poured from, and how its water is being taken back.
    pub clutch_slot: usize,
    pub clutch_pickup: clutch::Pickup,
    /// The last sequence the server acknowledged (`BlockChangedAck`): its answer to a use is in.
    pub block_ack: Option<i32>,
    /// Clutch's sideways push this tick, a world direction as long as the share of the air's acceleration wanted.
    pub clutch_move: Option<[f64; 2]>,
    pub damage_particles: damage_particles::State,
    pub jump_circles: jump_circles::State,
    pub target_esp: target_esp::State,
    pub hit_sound: hit_sound::State,
    pub break_indicators: break_indicators::State,
    /// Ticks counted by the server modules' game side.
    pub server_ticks: u64,
    pub seed: crate::seed::SeedState,
    pub seed_window: Option<crate::seed::SeedWindow>,
    pub seed_esp_picker: Option<crate::seed_esp::SeedEspPicker>,
    pub tunnel_picker: Option<stealth_tunnel::WaypointPicker>,
    pub auto_run: auto_run::State,
    pub silent_sneak: silent_sneak::State,
    pub hearing_ranges: hearing_ranges::State,
    pub enchant_reveal: enchant_reveal::State,
    pub inventory_sweep: inventory_sweep::Sweep,
    pub chat_log: chat_log::State,
    pub sprint_tap: sprint::DoubleTap,
}
