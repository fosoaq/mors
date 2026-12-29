// The HUD, the game side: what its components show, read from the game; drawn while playing; moved
// in the chat or the full editor (core `hud_layout`). Added as `game::mors_hud`.
use crate::game::Game;
use ::mors::core::hud_layout::{Drawn, Facts, Kind, Layout, Mode, Target, TunnelHud};
use ::mors::core::kit::{Ctx, Draw};
use ::mors::core::modules::hud;
use ::mors::core::runtime;
use horizon_client::hud::HudBatch;

/// The memory the game takes, asked once a second while the HUD shows it.
fn memory() -> Option<u64> {
    thread_local!(static LAST: std::cell::Cell<(u64, Option<u64>)> = const { std::cell::Cell::new((0, None)) });
    let (at, used) = LAST.get();
    let now = crate::game::mors_gui::now_ms();
    if now.saturating_sub(at) < 1000 && used.is_some() {
        return used;
    }
    let used = ::mors::core::memory::used();
    LAST.set((now, used));
    used
}

/// The game's own name for a biome, block, effect, entity or item when the game's language matches Mors'.
fn game_name(prefix: &str, id: &str) -> String {
    let game_ru = horizon_client_core::lang::code().to_ascii_lowercase().starts_with("ru");
    if game_ru == ::mors::core::lang::is_russian() {
        let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let key = format!("{prefix}.{ns}.{path}");
        if horizon_client_core::lang::has(&key) {
            return horizon_client_core::lang::get(&key);
        }
    }
    id.to_owned()
}

fn item_name(id: &str) -> String {
    let item = game_name("item", id);
    if item != id {
        return item;
    }
    game_name("block", id)
}

/// What the HUD's components show now; `editing`: they are being moved.
fn facts(game: &Game<'_>, editing: bool) -> Facts {
    let hud = runtime::with(|rt| rt.hud(crate::game::mors_gui::now_ms()));
    let player = game.player.as_ref();
    let at = player.map(|p| [p.position.x, p.position.y, p.position.z]);
    let dim = game.dim.id().to_owned();
    let shows = |kind| runtime::with(|rt| rt.modules.hud_layout.as_ref().is_some_and(|l| l.shows(kind)));
    let music = shows(Kind::Music);
    let held = game.held().map(|s| (s.item.to_string(), wear(game, s).map(|(l, m)| (l as f32 / m as f32, l))));
    let held_name = game.held().map(|s| item_name(&s.item));
    let mut stacks: Vec<(String, u32)> = Vec::new();
    for s in (0..36).filter_map(|i| game.stack_in(i)).chain(game.offhand.as_ref()) {
        match stacks.iter_mut().find(|(id, _)| *id == *s.item) {
            Some((_, n)) => *n += s.count,
            None => stacks.push((s.item.to_string(), s.count)),
        }
    }
    let totems = stacks.iter().find(|(id, _)| id == "minecraft:totem_of_undying").map_or(0, |(_, n)| *n);
    let (stealth_tunnel_hud, hide_tunnel_hud) = runtime::with(|rt| {
        use ::mors::core::modules::stealth_tunnel as st;
        let on = rt.registry.is_on(st::ID) && !rt.registry.panicked();
        let show = rt.registry.bool(st::ID, "hud_status");
        if !show {
            return (None, true);
        }
        if !on {
            return (None, false);
        }
        let s = &rt.modules.stealth_tunnel;
        let tone = match s.phase {
            st::Phase::Paused => 3,
            st::Phase::Repairing => 2,
            st::Phase::Returning | st::Phase::Sealing | st::Phase::Shulker => 1,
            _ => 0,
        };
        let shulkers =
            (0..36).filter(|&i| game.stack_in(i).is_some_and(|st_i| st_i.item.ends_with("shulker_box"))).count();
        (
            Some(TunnelHud {
                phase: s.phase.label(),
                tone,
                strict: rt.registry.bool(st::ID, "strict_stealth"),
                target: s.hud_target_label.clone(),
                dist: s.hud_dist_blocks,
                in_nether: dim == "minecraft:the_nether",
                locked_y: s.locked_y,
                segment: s.hud_segment,
                queued: s.backfill.entries.len(),
                sealed: s.blocks_backfilled,
                dug: s.blocks_dug,
                tool_dur: s.hud_tool_dur,
                shulkers,
                pause_reason: s.pause_reason.clone(),
            }),
            false,
        )
    });
    let mut hidden = Vec::new();
    if hide_tunnel_hud {
        hidden.push(Kind::StealthTunnel);
    }
    Facts {
        version: runtime::VERSION,
        hidden,
        modules: hud.modules,
        notices: hud.notices,
        fps: game.fps.round().max(0.0) as u32,
        // The own entry in the server's player list, and until it is filled what was measured
        // here; a world of one's own answers at once.
        ping: match &game.remote {
            Some(r) => crate::game::remote::mors_watch::tab(game, r.profile)
                .and_then(|t| u32::try_from(t.0).ok())
                .filter(|ms| *ms > 0)
                .or_else(|| {
                    runtime::with(|rt| rt.modules.own_ping.filter(|(of, _)| *of == r.profile).map(|(_, ms)| ms))
                }),
            None => game.player.is_some().then_some(0),
        },
        name: own_name(game),
        pos: at.map(::mors::fake_place),
        biome: at.map(|p| game_name("biome", game.biome_at(p))).unwrap_or_default(),
        weather: (player.is_some() && dim == "minecraft:overworld").then(|| {
            let (rain, thunder) = game.view_weather(1.0);
            if thunder > 0.5 { 2 } else { u8::from(rain > 0.2) }
        }),
        game_mode: player.map_or("", |_| {
            ["Survival", "Creative", "Adventure", "Spectator"]
                .get(game.mode_id().max(0) as usize)
                .copied()
                .unwrap_or("")
        }),
        day_time: player.map(|_| game.view_day_time()),
        session: session(game),
        players: game.remote.as_ref().map(|r| r.listed_player_count()),
        brand: game
            .remote
            .as_ref()
            .filter(|_| game.last_server.address().is_some())
            .map(|r| r.brand.clone())
            .filter(|b| !b.is_empty()),
        dim,
        speed: player.map_or(0.0, |p| (p.velocity.x * p.velocity.x + p.velocity.z * p.velocity.z).sqrt() * 20.0),
        yaw: game.yaw,
        pitch: game.pitch,
        clock: crate::game::item_draw::local_time("HH:mm"),
        radar: radar(game),
        potions: game
            .potions
            .effects
            .list
            .iter()
            .filter(|e| e.show_icon)
            .map(|e| {
                (
                    game_name("effect", &e.id),
                    (e.duration >= 0).then(|| e.duration as u32 / 20),
                    e.amplifier.max(0) as u32 + 1,
                )
            })
            .collect(),
        armor: game
            .armor
            .iter()
            .flatten()
            .map(|s| (s.item.to_string(), wear(game, s).map(|(l, m)| (l as f32 / m as f32, l))))
            .collect(),
        held,
        held_name,
        totems,
        stacks,
        server: game.last_server.address().map(str::to_owned),
        tps: if game.remote.is_some() && game.last_server.address().is_some() {
            let now = crate::game::remote::mors_misc::mono_ms();
            runtime::with(|rt| rt.modules.tps.tps(now))
        } else {
            None
        },
        keys: keys(game),
        target: target(game),
        looking: looking(game),
        breaking: game.mining.as_ref().map(|m| (block_name(game, m.pos), m.progress)),
        bag: (9..36).map(|i| game.stack_in(i).map(|s| s.count)).collect(),
        // A server sends the time every second: three without anything is lag.
        lag: crate::game::remote::mors_misc::silence(game).filter(|s| *s >= 3.0),
        music: if music { crate::game::mors_title::track() } else { None },
        editing,
        preview: false,
        memory: if shows(Kind::Memory) { memory() } else { None },
        vanished: if shows(Kind::Vanished) { crate::game::remote::mors_watch::watching(game) } else { Vec::new() },
        stealth_tunnel: if shows(Kind::StealthTunnel) { stealth_tunnel_hud } else { None },
    }
}

fn own_name(game: &Game<'_>) -> String {
    let name = match &game.remote {
        Some(r) => r.session.name.clone(),
        None => horizon_client::auth::current()
            .map(|s| s.name.clone())
            .or_else(horizon_client::auth::offline_name)
            .unwrap_or_else(|| "Player".into()),
    };
    ::mors::protected().and_then(|p| ::mors::core::modules::name_protect::replace(&name, &p)).unwrap_or(name)
}

/// Seconds since this world or server was entered.
fn session(game: &Game<'_>) -> u64 {
    thread_local!(static SINCE: std::cell::RefCell<Option<(Option<String>, std::time::Instant)>> = const { std::cell::RefCell::new(None) });
    SINCE.with_borrow_mut(|since| {
        if game.player.is_none() || game.title.is_some() {
            *since = None;
            return 0;
        }
        let here = game.last_server.address().map(str::to_owned);
        match since {
            Some((at, from)) if *at == here => from.elapsed().as_secs(),
            _ => {
                *since = Some((here, std::time::Instant::now()));
                0
            }
        }
    })
}

fn block_name(game: &Game<'_>, [x, y, z]: [i32; 3]) -> String {
    game.pack.assets.registry.state(game.world.block(x, y, z)).map(|s| game_name("block", &s.name)).unwrap_or_default()
}

/// The block the crosshair is on and how far away.
fn looking(game: &Game<'_>) -> Option<(String, f64)> {
    let hit = game.pick()?;
    let (from, _) = game.aim()?;
    let far = (0..3).map(|i| (hit.point[i] - from[i]).powi(2)).sum::<f64>().sqrt();
    Some((block_name(game, hit.pos), far))
}

fn keys(game: &Game<'_>) -> [bool; 7] {
    use horizon_client::actions::Action;
    let held = |a| game.keys.held(a);
    [
        held(Action::Forward),
        held(Action::Left),
        held(Action::Back),
        held(Action::Right),
        held(Action::Jump),
        crate::game::mors_bus::attack_held(game),
        crate::game::mors_bus::use_held(game),
    ]
}

/// Whom Kill Aura or TP Aura fights, else whom the crosshair is on.
fn target(game: &Game<'_>) -> Option<Target> {
    let fought = runtime::with(|rt| {
        use ::mors::core::modules::{kill_aura, tp_aura};
        let aura = rt.registry.is_on(kill_aura::ID).then(|| rt.modules.kill_aura.striker.last).flatten();
        aura.or_else(|| rt.modules.tp_aura.away().then_some(rt.modules.tp_aura.target))
    });
    let looked = || {
        game.crosshair_entity(true).and_then(|p| match p.kind {
            crate::game::remote_vehicles::PickKind::Mob(i) => game.mobs.get(i).map(|m| m.id),
            _ => None,
        })
    };
    let id = fought.or_else(looked)?;
    let m = game.mobs.iter().find(|m| m.id == id && !m.removed && m.alive())?;
    // The face goes by UUID; a protected name must not be given away by it.
    let hidden = ::mors::protected().is_some();
    let face = (!hidden).then(|| game.remote_player_uuid(id).map(|u| format!("{u:032x}"))).flatten();
    let name = match game.remote_player_name(id) {
        Some(n) => ::mors::protected()
            .and_then(|p| ::mors::core::modules::name_protect::replace(n, &p))
            .unwrap_or_else(|| n.to_owned()),
        None => {
            let localized = game_name("entity", &m.kind.id);
            if localized != *m.kind.id {
                localized
            } else {
                m.kind.id.trim_start_matches("minecraft:").replace('_', " ")
            }
        }
    };
    Some(Target { name, health: m.health, face })
}

/// Durability left and the most, of an item that wears.
fn wear(game: &Game<'_>, s: &horizon_client::items::ItemStack) -> Option<(u32, u32)> {
    let max = horizon_items::durability::stack_max_damage(game.items(), s);
    (max > 0).then(|| (max.saturating_sub(s.damage), max))
}

/// The radar's dots: the others within 64 blocks, turned so ahead is up.
fn radar(game: &Game<'_>) -> Vec<([f32; 2], u8)> {
    let Some(p) = game.player.as_ref() else { return Vec::new() };
    let me = p.entity_id as i64;
    let (sin, cos) = (game.yaw.to_radians().sin() as f64, game.yaw.to_radians().cos() as f64);
    game.mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.id as i64 != me)
        .filter_map(|m| {
            let (dx, dz) = (m.position.x - p.position.x, m.position.z - p.position.z);
            if dx * dx + dz * dz > 64.0 * 64.0 {
                return None;
            }
            // Ahead is (-sin, cos) in the world; right is (-cos, -sin).
            let ahead = -dx * sin + dz * cos;
            let right = -dx * cos - dz * sin;
            let kind = if &*m.kind.id == "minecraft:player" {
                0
            } else if m.is_enemy() {
                1
            } else {
                2
            };
            Some(([right as f32, ahead as f32], kind))
        })
        .collect()
}

/// The HUD's elements for this frame, the ones turned off left out, in design pixels. Under the
/// menu (`menu`) the watermark is left out too: the menu has the logo of its own.
fn components(facts: &mut Facts, cx: &Ctx<'_>, menu: bool) -> Vec<Drawn> {
    runtime::with(|rt| {
        facts.hidden.clear();
        if menu || !rt.registry.bool(hud::ID, "watermark") {
            facts.hidden.push(Kind::Watermark);
        }
        if !rt.registry.bool(hud::ID, "module_list") {
            facts.hidden.push(Kind::ModuleList);
        }
        let Some(layout) = rt.modules.hud_layout.as_ref() else { return Vec::new() };
        layout.frame(facts, cx)
    })
}

fn shown(rt: &mut runtime::Runtime) -> bool {
    rt.registry.is_on(hud::ID) && !rt.registry.panicked() && !rt.registry.is_on(::mors::core::modules::hide::ID)
}

/// Screens the HUD stays on, over everything they draw.
fn over_screen(game: &Game<'_>) -> bool {
    game.screen == crate::game::Screen::Chat && game.player.is_some() && game.title.is_none()
}

/// The inventory and every container show nothing of the HUD.
fn covered(game: &Game<'_>) -> bool {
    use crate::game::Screen;
    matches!(game.screen, Screen::Inventory | Screen::Creative) || game.station.is_some() || game.container.is_some()
}

/// The HUD while playing: under the game's screens, except those it is drawn over (see [`screen`]).
pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch) {
    let editing = crate::game::mors_gui::ours(game) && runtime::with(|rt| rt.modules.gui.editing);
    if editing || over_screen(game) || covered(game) || !runtime::with(shown) {
        return;
    }
    draw(game, batch, false);
    let arrows = arrows(game, [batch.width / 2.0, batch.height / 2.0]);
    crate::game::mors_gui::draw_all(game, batch, arrows);
}

/// Over an open chat, once the screen has drawn itself: the HUD on top of it, and what moves it.
pub(in crate::game) fn screen(game: &Game<'_>, batch: &mut HudBatch, mouse: [f32; 2]) {
    let chat = in_chat(game);
    if game.ui.hide_gui || !over_screen(game) || !runtime::with(shown) {
        return;
    }
    if chat {
        follow(game, mouse.map(|v| v / crate::game::mors_gui::kit_k()));
    }
    draw(game, batch, chat);
    if chat {
        edit(game, batch, mouse, Mode::Chat);
    }
}

fn draw(game: &Game<'_>, batch: &mut HudBatch, editing: bool) {
    crate::game::mors_gui::apply_language();
    ensure_layout();
    let mut facts = facts(game, editing);
    let menu = crate::game::mors_gui::ours(game);
    crate::game::mors_gui::with_kit(game, batch, [-1.0, -1.0], |cx, _| {
        components(&mut facts, cx, menu).into_iter().flat_map(|d| d.draws).collect()
    });
}

/// What is held follows the pointer every frame, not only when the pointer's own event comes.
fn follow(game: &Game<'_>, at: [f32; 2]) {
    let free = game.modifiers.shift_key();
    runtime::with(|rt| {
        if rt.modules.hud_editor.dragging()
            && let Some(layout) = rt.modules.hud_layout.as_mut()
        {
            rt.modules.hud_editor.drag(layout, at, free);
        }
    });
}

/// The editor: the whole one with the elements it moves, or, over the chat, only what it adds
/// to the HUD already drawn.
pub(in crate::game) fn edit(game: &Game<'_>, batch: &mut HudBatch, mouse: [f32; 2], mode: Mode) {
    crate::game::mors_gui::apply_language();
    ensure_layout();
    let mut facts = facts(game, true);
    facts.preview = mode == Mode::Full;
    crate::game::mors_gui::with_kit(game, batch, mouse, |cx, _| {
        if mode == Mode::Full {
            follow(game, cx.mouse);
        }
        let drawn = components(&mut facts, cx, false);
        let mut out: Vec<Draw> = Vec::new();
        runtime::with(|rt| {
            let Some(layout) = rt.modules.hud_layout.as_ref() else { return };
            rt.modules.hud_editor.look(layout, &drawn);
            if mode == Mode::Full {
                out.extend(drawn.into_iter().flat_map(|d| d.draws));
            }
            out.extend(rt.modules.hud_editor.frame(layout, cx, mode));
        });
        out
    });
}

/// The chat is open over a world with the HUD on: its components can be moved right there.
pub(in crate::game) fn in_chat(game: &Game<'_>) -> bool {
    let now = game.screen == crate::game::Screen::Chat
        && game.player.is_some()
        && game.title.is_none()
        && runtime::with(shown);
    thread_local!(static WAS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if WAS.replace(now) != now {
        runtime::with(|rt| rt.modules.hud_editor.reset());
    }
    now
}

/// The HUD's layout: the profile's own when it has one, else the one all profiles share. Read
/// again when another profile comes on.
pub(in crate::game) fn ensure_layout() {
    thread_local!(static OF: std::cell::RefCell<Option<(String, u64)>> = const { std::cell::RefCell::new(None) });
    let profile = runtime::with(|rt| rt.profile().unwrap_or_default().to_owned());
    let here = runtime::with(|rt| {
        rt.modules.hud_layout.is_some() && (rt.modules.hud_editor.dragging() || rt.modules.hud_editor.dirty)
    });
    if here {
        return;
    }
    let now = crate::game::mors_gui::now_ms();
    let due = OF.with_borrow(|of| of.as_ref().is_none_or(|(p, at)| *p != profile || now.saturating_sub(*at) > 1000));
    if !due {
        return;
    }
    OF.set(Some((profile.clone(), now)));
    let text = ::mors::shared().hud(&profile).ok().flatten();
    let layout = text.as_deref().map(Layout::load).unwrap_or_default();
    runtime::with(|rt| {
        if rt.modules.hud_layout.as_ref().is_none_or(|l| l.placed != layout.placed) {
            rt.modules.hud_layout = Some(layout);
        }
    });
}

/// Keeps the layout once a change is done.
pub(in crate::game) fn save() {
    let text = runtime::with(|rt| {
        let ed = &mut rt.modules.hud_editor;
        if !ed.dirty || ed.dragging() {
            return None;
        }
        ed.dirty = false;
        let name = rt.profile().unwrap_or_default().to_owned();
        rt.modules.hud_layout.as_ref().map(|l| (name, l.save()))
    });
    if let Some((profile, text)) = text
        && let Err(e) = ::mors::shared().save_hud(&profile, &text)
    {
        log::warn!("Mors: the HUD's layout was not saved: {e}");
    }
}

/// Arrows' arrows: the other players around, in first person only (behind the player the
/// crosshair isn't the middle of what they see).
fn arrows(game: &Game<'_>, centre: [f32; 2]) -> Vec<Draw> {
    use ::mors::core::modules::arrows::{self, Other};
    if !runtime::with(|rt| rt.registry.is_on(arrows::ID))
        || game.camera_type != horizon_client::camera::CameraType::FirstPerson
    {
        return Vec::new();
    }
    let Some(p) = game.player.as_ref() else { return Vec::new() };
    let me = p.entity_id as u32;
    let (sin, cos) = (game.yaw.to_radians().sin() as f64, game.yaw.to_radians().cos() as f64);
    let others: Vec<Other> = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.id != me && &*m.kind.id == "minecraft:player")
        .filter(|m| !crate::game::mors_world::is_bot(game, m.id))
        .map(|m| {
            let (dx, dz) = (m.position.x - p.position.x, m.position.z - p.position.z);
            // As the radar: ahead is (-sin, cos) in the world, right is (-cos, -sin).
            Other { right: -dx * cos - dz * sin, ahead: -dx * sin + dz * cos, friend: friend(game, m.id) }
        })
        .collect();
    runtime::with(|rt| arrows::draw(&rt.registry, &others, centre))
}

fn friend(game: &Game<'_>, id: u32) -> bool {
    let name = game.remote_player_name(id).map(str::to_owned);
    let uuid = game.remote_player_uuid(id).map(|u| format!("{u:032x}"));
    name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())))
}
