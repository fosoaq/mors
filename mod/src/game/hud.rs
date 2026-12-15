// The HUD, the game side: what its components show, read from the game; drawn while playing; moved
// in the chat or the full editor (core `hud_layout`). Added as `game::mors_hud`.
use crate::game::Game;
use ::mors::core::hud_layout::{Drawn, Facts, Kind, Layout, Mode, Target};
use ::mors::core::kit::{Ctx, Draw};
use ::mors::core::modules::hud;
use ::mors::core::runtime;
use horizon_client::hud::HudBatch;

/// What the HUD's components show now.
fn facts(game: &Game<'_>) -> Facts {
    let hud = runtime::with(|rt| rt.hud(crate::game::mors_gui::now_ms()));
    let player = game.player.as_ref();
    Facts {
        version: runtime::VERSION,
        modules: hud.modules,
        notices: hud.notices,
        fps: game.fps.round().max(0.0) as u32,
        // The own entry in the server's player list; a world of one's own answers at once.
        ping: match &game.remote {
            Some(r) => crate::game::remote::mors_watch::tab(game, r.profile).map(|t| t.0.max(0) as u32),
            None => game.player.is_some().then_some(0),
        },
        pos: player.map(|p| ::mors::fake_place([p.position.x, p.position.y, p.position.z])),
        dim: game.dim.id().to_owned(),
        speed: player.map_or(0.0, |p| (p.velocity.x * p.velocity.x + p.velocity.z * p.velocity.z).sqrt() * 20.0),
        yaw: game.yaw,
        clock: crate::game::item_draw::local_time("HH:mm"),
        radar: radar(game),
        potions: game
            .potions
            .effects
            .list
            .iter()
            .filter(|e| e.show_icon)
            .map(|e| (e.id.to_owned(), (e.duration >= 0).then(|| e.duration as u32 / 20), e.amplifier.max(0) as u32 + 1))
            .collect(),
        armor: game.armor.iter().flatten().map(|s| (s.item.to_string(), wear(game, s).map(|(l, m)| l as f32 / m as f32))).collect(),
        held: game.held().map(|s| (s.item.to_string(), wear(game, s).map(|(l, _)| l))),
        totems: (0..36).filter_map(|i| game.stack_in(i)).chain(game.offhand.as_ref()).filter(|s| &*s.item == "minecraft:totem_of_undying").map(|s| s.count).sum(),
        server: game.server_address().map(str::to_owned),
        tps: if game.remote.is_some() && game.server_address().is_some() { runtime::with(|rt| rt.modules.tps) } else { None },
        keys: keys(game),
        target: target(game),
        bag: (9..36).map(|i| game.stack_in(i).map(|s| s.count)).collect(),
        // A server sends the time every second: three without anything is lag.
        lag: crate::game::remote::mors_misc::silence(game).filter(|s| *s >= 3.0),
    }
}

fn keys(game: &Game<'_>) -> [bool; 7] {
    use horizon_client::actions::Action;
    let held = |a| game.keys.held(a);
    // A real mouse button is in its key mapping, not in `keys`; a pad's and an agent's are apart.
    let mouse = |n: usize, name: &str| game.agent_mouse_holds[n] || game.input_holds(name) || game.mapping(name).ok().flatten().is_some_and(|m| m.down);
    [held(Action::Forward), held(Action::Left), held(Action::Back), held(Action::Right), held(Action::Jump), mouse(0, "key.attack"), mouse(1, "key.use")]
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
        Some(n) => ::mors::protected().and_then(|p| ::mors::core::modules::name_protect::replace(n, &p)).unwrap_or_else(|| n.to_owned()),
        None => m.kind.id.trim_start_matches("minecraft:").replace('_', " "),
    };
    Some(Target { name, health: m.health, face })
}

/// Durability left and the most, of an item that wears.
fn wear(game: &Game<'_>, s: &horizon_client::items::ItemStack) -> Option<(u32, u32)> {
    let max = horizon_items::durability::stack_max_damage(game.items(), s);
    (max > 0).then(|| (max.saturating_sub(s.damage), max))
}

/// The radar's dots: the others within 32 blocks, turned so ahead is up.
fn radar(game: &Game<'_>) -> Vec<([f32; 2], u8)> {
    let Some(p) = game.player.as_ref() else { return Vec::new() };
    let me = p.entity_id as i64;
    let (sin, cos) = (game.yaw.to_radians().sin() as f64, game.yaw.to_radians().cos() as f64);
    game.mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.id as i64 != me)
        .filter_map(|m| {
            let (dx, dz) = (m.position.x - p.position.x, m.position.z - p.position.z);
            if dx * dx + dz * dz > 32.0 * 32.0 {
                return None;
            }
            // Ahead is (-sin, cos) in the world; right is (-cos, -sin).
            let ahead = -dx * sin + dz * cos;
            let right = -dx * cos - dz * sin;
            let kind = if &*m.kind.id == "minecraft:player" { 0 } else if m.is_enemy() { 1 } else { 2 };
            Some(([right as f32, ahead as f32], kind))
        })
        .collect()
}

/// The HUD's components for this frame, the ones turned off left out, in design pixels.
fn components(facts: &Facts, cx: &Ctx<'_>) -> Vec<Drawn> {
    runtime::with(|rt| {
        let (watermark, list) = (rt.registry.bool(hud::ID, "watermark"), rt.registry.bool(hud::ID, "module_list"));
        let Some(layout) = rt.modules.hud_layout.as_ref() else { return Vec::new() };
        let mut all = layout.frame(facts, cx);
        all.retain(|(n, ..)| match layout.placed[*n].kind {
            Kind::Watermark => watermark,
            Kind::ModuleList => list,
            _ => true,
        });
        all
    })
}

fn shown(rt: &mut runtime::Runtime) -> bool {
    rt.registry.is_on(hud::ID) && !rt.registry.panicked() && !rt.registry.is_on(::mors::core::modules::hide::ID)
}

/// The HUD while playing (not under the editor, which draws its own).
pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch) {
    let editing = crate::game::mors_gui::ours(game) && runtime::with(|rt| rt.modules.gui.editing);
    if editing || !runtime::with(shown) {
        return;
    }
    ensure_layout();
    let facts = facts(game);
    crate::game::mors_gui::with_kit(game, batch, [-1.0, -1.0], |cx, _| components(&facts, cx).into_iter().flat_map(|(_, _, d)| d).collect());
    let arrows = arrows(game, [batch.width / 2.0, batch.height / 2.0]);
    crate::game::mors_gui::draw_all(game, batch, arrows);
}

/// The editor: the whole one with the components it moves, or, over the chat, only what it adds
/// to the HUD already drawn.
pub(in crate::game) fn edit(game: &Game<'_>, batch: &mut HudBatch, mouse: [f32; 2], mode: Mode) {
    ensure_layout();
    let facts = facts(game);
    crate::game::mors_gui::with_kit(game, batch, mouse, |cx, _| {
        let drawn = components(&facts, cx);
        let mut out: Vec<Draw> = Vec::new();
        runtime::with(|rt| {
            let Some(layout) = rt.modules.hud_layout.as_ref() else { return };
            rt.modules.hud_editor.look(layout, &drawn);
            if mode == Mode::Full {
                out.extend(drawn.into_iter().flat_map(|(_, _, d)| d));
            }
            out.extend(rt.modules.hud_editor.frame(layout, cx, mode));
        });
        out
    });
}

/// The chat is open over a world with the HUD on: its components can be moved right there.
pub(in crate::game) fn in_chat(game: &Game<'_>) -> bool {
    let now = game.screen == crate::game::Screen::Chat && game.player.is_some() && game.title.is_none() && runtime::with(shown);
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
    let here = runtime::with(|rt| rt.modules.hud_layout.is_some() && (rt.modules.hud_editor.dragging() || rt.modules.hud_editor.dirty));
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
    if !runtime::with(|rt| rt.registry.is_on(arrows::ID)) || game.camera_type != horizon_client::camera::CameraType::FirstPerson {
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

