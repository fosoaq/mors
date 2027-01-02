// Render modules, the game side: Fullbright, Zoom, X-Ray. Added as `game::mors_render`.
use crate::game::Game;
use ::mors::core::modules::{fullbright, xray, zoom};
use ::mors::core::runtime;
use horizon_world::registry::BlockStateId;
use std::sync::{Arc, RwLock};

/// After the game set the renderer's fullbright (each tick): held on while the module is.
pub(in crate::game) fn fullbright(game: &mut Game<'_>) {
    // X-Ray's ghost terrain in the Blocks look: the marked quads' alpha.
    let fade = match ::mors::core::live::ghost() {
        Some(::mors::core::live::Ghost::Blocks { opacity }) => f32::from(opacity) / 100.0,
        _ => 1.0,
    };
    if let Some(r) = game.renderer.as_mut() {
        r.terrain_fade = fade;
    }
    let lit = runtime::with(|rt| {
        let r = &rt.registry;
        r.is_on(fullbright::ID) || (r.is_on(xray::ID) && r.bool(xray::ID, "fullbright"))
    });
    if lit && let Some(r) = game.renderer.as_mut() {
        r.fullbright = true;
    }
}

/// The zoom asked while playing: the module's, unless another mod asked first.
pub(in crate::game) fn zoom(zoom: &mut Option<mod_api::Zoom>) {
    if zoom.is_some() {
        return;
    }
    let ask = runtime::with(|rt| {
        let r = &rt.registry;
        r.is_on(zoom::ID)
            .then(|| zoom::request(r.float(zoom::ID, "factor"), r.bool(zoom::ID, "smooth"), r.float(zoom::ID, "turn")))
    });
    if let Some((factor, smooth, turn)) = ask {
        *zoom = Some(mod_api::Zoom { factor, smooth, turn });
    }
}

/// X-Ray's table, by block state id: whether that state is hidden (none while X-Ray is off). The
/// game asks it state by state while it rebuilds its own table of hidden states.
static HIDDEN: RwLock<Option<Arc<[bool]>>> = RwLock::new(None);

/// Once a tick: when X-Ray's view changes (on, off, blocks, fluids), the game's table of hidden
/// states is built again and every section meshed again.
pub(in crate::game) fn xray_tick(game: &mut Game<'_>) {
    let (wanted, built, exposed, was_exposed, ghost, was_ghost) = runtime::with(|rt| {
        let r = &rt.registry;
        let on = r.is_on(xray::ID);
        let wanted = on.then(|| xray::View::new(r.list(xray::ID, "blocks"), r.choice(xray::ID, "fluids")));
        use ::mors::core::live::Ghost;
        let ghost = (on && r.bool(xray::ID, "ghost")).then(|| match r.choice(xray::ID, "ghost_look") {
            "glass" => Ghost::Glass { rgb: r.color(xray::ID, "ghost_color") >> 8 },
            _ => Ghost::Blocks { opacity: r.int(xray::ID, "ghost_opacity").clamp(5, 100) as u8 },
        });
        (
            wanted,
            rt.modules.xray.built.clone(),
            on && r.bool(xray::ID, "exposed_only"),
            rt.modules.xray.exposed,
            ghost,
            rt.modules.xray.ghost,
        )
    });
    if wanted == built && exposed == was_exposed && ghost == was_ghost {
        return;
    }
    // The Blocks look: each state's sprite, found once (the mesh workers read the table).
    let layers = matches!(ghost, Some(::mors::core::live::Ghost::Blocks { .. })).then(|| {
        let registry = &game.pack.assets.registry;
        let sprites = &game.pack.render.sprite_layers;
        Arc::<[u32]>::from(
            (0..registry.len())
                .map(|i| {
                    let Some(s) = registry.state(BlockStateId(i as u32)) else { return u32::MAX };
                    ::mors::core::live::ghost_sprites(&s.name)
                        .iter()
                        .find_map(|n| sprites.get(n).copied())
                        .unwrap_or(u32::MAX)
                })
                .collect::<Vec<u32>>(),
        )
    });
    ::mors::core::live::set_ghost(ghost, layers);
    let registry = &game.pack.assets.registry;
    let names: Vec<&str> =
        (0..registry.len()).map(|i| registry.state(BlockStateId(i as u32)).map_or("", |s| s.name.as_str())).collect();
    let table = wanted.as_ref().map(|view| Arc::<[bool]>::from(view.hidden(names.iter().copied())));
    // Exposed only: the shown blocks (not the fluids) checked for air around them while meshing.
    let checked = match (&wanted, exposed) {
        (Some(view), true) => Some(Arc::<[bool]>::from(
            names
                .iter()
                .enumerate()
                .map(|(i, n)| i != 0 && !matches!(*n, "minecraft:water" | "minecraft:lava") && view.shows(n))
                .collect::<Vec<bool>>(),
        )),
        _ => None,
    };
    ::mors::core::live::set_exposed(checked);
    *HIDDEN.write().unwrap_or_else(|e| e.into_inner()) = table;
    if wanted == built {
        // Only exposed-only or the ghost terrain changed: the hidden table is the same, so the
        // sections are meshed again by hand.
        let context = game.worker_context();
        game.streaming.reload_resources(&mut game.world, context);
    } else {
        game.refresh_render_visibility();
    }
    runtime::with(|rt| {
        rt.modules.xray.built = wanted;
        rt.modules.xray.exposed = exposed;
        rt.modules.xray.ghost = ghost;
    });
}

/// Whether the game asks every state now: while X-Ray hides any.
pub(in crate::game) fn xray_asked() -> bool {
    HIDDEN.read().map(|t| t.is_some()).unwrap_or(false)
}

/// Whether X-Ray hides `state`.
pub(in crate::game) fn xray_hides(state: BlockStateId) -> bool {
    HIDDEN
        .read()
        .ok()
        .and_then(|t| t.as_ref().map(|t| t.get(state.0 as usize).copied().unwrap_or(true)))
        .unwrap_or(false)
}
