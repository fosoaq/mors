// Movement modules, the game side: Inventory Move, Sprint, Auto Walk, Sneak, Safe Walk, Parkour, Step
// (keys); Air Jump, High Jump, Spider, Step, Speed, Flight (speeds and attributes, each tick).
// Added as `game::mors_movement`.
use crate::game::{Game, Screen};
use ::mors::core::modules::{
    air_jump, anti_levitation, anti_void, auto_jump, auto_run, auto_walk, elytra_boost, elytra_fly, fast_climb, flight,
    high_jump, inventory_move, jesus, long_jump, no_jump_delay, no_slow, parkour, reach, reverse_step, rotation,
    safe_walk, snap_tap, sneak, speed, spider, sprint, step, strafe,
};
use ::mors::core::moves::{self, Footprint};
use ::mors::core::runtime;
use horizon_client::actions::Action;
use horizon_client::sprint::Keys;

/// The movement keys as they leave the input, for this tick.
pub(in crate::game) fn keys(game: &Game<'_>, mut keys: Keys) -> Keys {
    if game.player.is_none() {
        return keys;
    }
    // Freecam: the keys move the camera, not the player.
    if crate::game::mors_camera::keys(&mut keys) {
        return keys;
    }
    // Burrow: its automatic jump.
    if runtime::with(|rt| rt.modules.burrow_jump) {
        keys.jump = true;
    }
    // Inventory Move: the game holds the keys behind a screen but gives the player none.
    if behind_screen(game) {
        let (jump, sneak, sprint) = runtime::with(|rt| {
            let r = &rt.registry;
            (
                r.bool(inventory_move::ID, "jump"),
                r.bool(inventory_move::ID, "sneak"),
                r.bool(inventory_move::ID, "sprint"),
            )
        });
        let held = |a: Action| game.keys.held(a);
        keys.forward = held(Action::Forward);
        keys.backward = held(Action::Back);
        keys.left = held(Action::Left);
        keys.right = held(Action::Right);
        keys.jump = jump && held(Action::Jump);
        keys.shift = sneak && held(Action::Sneak);
        keys.sprint |= sprint && held(Action::Sprint) && keys.forward;
        keys.analog = None;
    }
    snap(&mut keys);
    auto_walk(game, &mut keys);
    // Highway Builder walks while the road ahead is built.
    if runtime::with(|rt| rt.modules.highway.walk && rt.registry.is_on(::mors::core::modules::highway_builder::ID))
        && game.playing()
    {
        (keys.forward, keys.backward, keys.left, keys.right) = (true, false, false, false);
        keys.analog = None;
    }
    // Stealth Tunnel owns the movement keys while it runs (so Auto Walk, Auto Run and Sprint
    // don't push against it).
    let mut tunnel_active = false;
    if game.playing() {
        use ::mors::core::modules::stealth_tunnel as st;
        let tunnel_move = runtime::with(|rt| {
            let t = &rt.modules.stealth_tunnel;
            let active = rt.registry.is_on(st::ID) && !matches!(t.phase, st::Phase::Paused | st::Phase::Idle);
            active.then_some(t.keys)
        });
        if let Some(k) = tunnel_move {
            tunnel_active = true;
            (keys.forward, keys.backward, keys.left, keys.right) = (k.forward, k.backward, k.left, k.right);
            keys.analog = None;
            keys.jump = k.jump;
            keys.shift = k.sneak;
            keys.sprint = k.sprint;
            if k.sprint {
                keys.sprint_suppressed = false;
            }
        }
    }
    // Auto Run: holds forward, sprint (optional), float-swim, and requests auto-jump climb.
    if !tunnel_active
        && let Some((sprint_ar, smooth_climb, stop_keys, swim)) = runtime::with(|rt| {
            let r = &rt.registry;
            r.is_on(auto_run::ID).then(|| {
                (
                    r.bool(auto_run::ID, "sprint"),
                    r.bool(auto_run::ID, "smooth_climb"),
                    r.bool(auto_run::ID, "stop_keys"),
                    r.bool(auto_run::ID, "swim"),
                )
            })
        })
        && game.player.is_some()
    {
        let stop_held = game.playing() && (game.keys.held(Action::Forward) != game.keys.held(Action::Back));
        let had_forward = keys.forward || keys.backward;
        let stop_now = stop_keys && runtime::with(|rt| rt.modules.auto_run.settle_stop(stop_held, had_forward));
        if stop_now {
            runtime::with(|rt| {
                if let Some(i) = rt.registry.index(auto_run::ID) {
                    rt.registry.set_on(i, false);
                }
            });
        } else {
            keys.forward = true;
            keys.backward = false;
            keys.analog = None;
            if sprint_ar {
                keys.sprint = true;
                keys.sprint_suppressed = false;
            }
            if smooth_climb {
                runtime::with(|rt| rt.modules.auto_run.request_climb());
            }
            if swim && let Some(p) = game.player.as_ref() {
                let in_fluid = p.fluids.was_touching_water || p.is_in_lava();
                let diving = game.playing() && game.keys.held(Action::Sneak);
                keys.jump |= auto_run::swim_jump(in_fluid, diving);
            }
        }
    }
    if game.playing() && game.settings.sprint_window > 0 && runtime::with(|rt| rt.modules.sprint_tap.take_trigger()) {
        if keys.forward && !keys.backward && !keys.shift {
            keys.sprint = true;
        }
    }
    let (on, omni, water) = runtime::with(|rt| {
        (rt.registry.is_on(sprint::ID), rt.registry.bool(sprint::ID, "omni"), rt.registry.bool(sprint::ID, "water"))
    });
    let wet = game.player.as_ref().is_some_and(|p| p.fluids.was_touching_water);
    if on && !tunnel_active && (water || !wet) {
        let seen = sprint::Keys {
            forward: keys.forward,
            backward: keys.backward,
            left: keys.left,
            right: keys.right,
            sneak: keys.shift,
        };
        if sprint::sprint(seen, omni) {
            keys.sprint = true;
            keys.sprint_suppressed = false;
        }
    }
    edges(game, &mut keys);
    if runtime::with(|rt| {
        rt.registry.is_on(::mors::core::modules::anchor::ID)
            && rt.registry.bool(::mors::core::modules::anchor::ID, "cancel_jump")
    }) && hole_under(game, 1).is_some_and(|(_, d)| d == 0)
    {
        keys.jump = false;
    }
    // Twerk: the sneak key up and down.
    let twerk = runtime::with(|rt| {
        rt.registry.is_on(::mors::core::modules::twerk::ID).then(|| {
            ::mors::core::modules::twerk::down(
                rt.modules.server_ticks,
                rt.registry.int(::mors::core::modules::twerk::ID, "every") as u64,
            )
        })
    });
    if let Some(down) = twerk {
        keys.shift = down;
    }
    // Anti AFK: the player's own keys end it; else its keys for this tick.
    crate::game::mors_afk::keys(&mut keys);
    // Kill Aura's critical hits: the jump, and the sprint held off as it falls (last of all).
    crate::game::remote::mors_combat::leap(&mut keys);
    // Clutch's push, a held key's worth: the movement is one the server's physics expects.
    if let Some([dx, dz]) = runtime::with(|rt| rt.modules.clutch_move) {
        let (sin, cos) = f64::from(game.yaw).to_radians().sin_cos();
        // Digital, the way the server's own replay of the input has it: a key's worth or none.
        let (left, forward) = (dx * cos + dz * sin, -dx * sin + dz * cos);
        keys.analog = None;
        (keys.left, keys.right, keys.forward, keys.backward) = (left > 0.3, left < -0.3, forward > 0.3, forward < -0.3);
        keys.sprint = false;
        keys.jump = false;
    }
    // No Jump Delay (last of all: every module's jump goes through it).
    no_delay(game, &mut keys);
    keys
}

fn no_delay(game: &Game<'_>, keys: &mut Keys) {
    let (on, before) = runtime::with(|rt| {
        (rt.registry.is_on(no_jump_delay::ID), std::mem::replace(&mut rt.modules.jump_wanted, keys.jump))
    });
    let Some(p) = game.player.as_ref().filter(|_| on) else { return };
    // Holding jump still does something off the ground in liquids, on ladders and in powder snow, and a
    // ridden mount charges with it. Where flight is allowed, pressing twice toggles it.
    let airborne = !p.ground.on_ground
        && !p.may_fly
        && !p.is_passenger
        && !p.on_climbable
        && !p.in_powder_snow
        && !p.fluids.was_touching_water
        && !p.is_in_lava();
    keys.jump = no_jump_delay::jump(keys.jump, before, airborne);
}

/// Inventory Move: a screen it walks behind is open (no text field taking the keys).
fn behind_screen(game: &Game<'_>) -> bool {
    let (on, screens) =
        runtime::with(|rt| (rt.registry.is_on(inventory_move::ID), rt.registry.choice(inventory_move::ID, "screens")));
    if !on || game.title.is_some() || game.dialog_open() || game.sign_edit.is_some() || game.book.is_some() {
        return false;
    }
    let inventory = matches!(game.screen, Screen::Inventory | Screen::Creative);
    let container = game.station.is_some();
    match screens {
        "inventory" => inventory,
        "containers" => inventory || container,
        _ => {
            inventory
                || container
                || !matches!(game.screen, Screen::Playing | Screen::Chat | Screen::Dead | Screen::Win)
        }
    }
}

/// Each tick behind a screen Inventory Move walks behind: the arrow keys turn the view.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    runtime::with(|rt| {
        if std::mem::take(&mut rt.modules.long_jumped)
            && let Some(i) = rt.registry.index(long_jump::ID)
        {
            rt.registry.set_on(i, false);
        }
    });
    rotation_tick(game);
    if game.player.is_none() || !behind_screen(game) {
        return;
    }
    let (arrows, speed) = runtime::with(|rt| {
        (rt.registry.bool(inventory_move::ID, "arrows"), rt.registry.float(inventory_move::ID, "arrow_speed") as f32)
    });
    if !arrows {
        return;
    }
    use winit::keyboard::KeyCode;
    let held = |k: KeyCode| f32::from(u8::from(game.physical_keys.contains(&k)));
    let yaw = held(KeyCode::ArrowRight) - held(KeyCode::ArrowLeft);
    let pitch = held(KeyCode::ArrowDown) - held(KeyCode::ArrowUp);
    if yaw != 0.0 || pitch != 0.0 {
        game.yaw += yaw * speed;
        game.pitch = (game.pitch + pitch * speed).clamp(-90.0, 90.0);
    }
}

/// Auto Walk: its key held (before Sprint, which then sees it).
fn auto_walk(game: &Game<'_>, keys: &mut Keys) {
    let (on, direction, stop, jump) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(auto_walk::ID),
            r.choice(auto_walk::ID, "direction"),
            r.bool(auto_walk::ID, "stop_on_input"),
            r.bool(auto_walk::ID, "jump"),
        )
    });
    if !on || !game.playing() {
        return;
    }
    let held = auto_walk::held(direction);
    let own = [keys.forward, keys.backward, keys.left, keys.right];
    if stop && own.iter().zip(held).any(|(&k, h)| k && !h) {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(auto_walk::ID) {
                rt.registry.set_on(i, false);
            }
        });
        return;
    }
    keys.forward |= held[0];
    keys.backward |= held[1];
    keys.left |= held[2];
    keys.right |= held[3];
    keys.jump |= jump;
    keys.analog = None;
}

/// Rotation: the view held to a direction.
fn rotation_tick(game: &mut Game<'_>) {
    let (on, yaw, yaw_angle, pitch, pitch_angle) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(rotation::ID),
            r.choice(rotation::ID, "yaw"),
            r.float(rotation::ID, "yaw_angle") as f32,
            r.bool(rotation::ID, "pitch"),
            r.float(rotation::ID, "pitch_angle") as f32,
        )
    });
    if !on || game.player.is_none() {
        return;
    }
    match yaw {
        "snap" => game.yaw = rotation::snap(game.yaw),
        // The set angle, the turn nearest to the current yaw (no spin).
        "angle" => game.yaw = yaw_angle + 360.0 * ((game.yaw - yaw_angle) / 360.0).round(),
        _ => {}
    }
    if pitch {
        game.pitch = pitch_angle;
    }
}

/// Snap Tap: of two opposite keys held, the last pressed.
fn snap(keys: &mut Keys) {
    if !runtime::with(|rt| rt.registry.is_on(snap_tap::ID)) {
        return;
    }
    runtime::with(|rt| {
        let (fb, lr) = &mut rt.modules.snap;
        (keys.forward, keys.backward) = fb.step(keys.forward, keys.backward);
        (keys.left, keys.right) = lr.step(keys.left, keys.right);
    });
    keys.analog = None;
}

/// Whether a block at `(x, y, z)` has any collision box (holds a player standing on it).
fn solid(game: &Game<'_>, x: i32, y: i32, z: i32) -> bool {
    !game.mob_world_base(&[]).block_collision_boxes(x, y, z).is_empty()
}

/// Sneak, Safe Walk, Parkour and Step's jump mode: the keys that depend on where the player stands.
fn edges(game: &Game<'_>, keys: &mut Keys) {
    let Some(p) = game.player.as_ref() else { return };
    let r = runtime::with(|rt| {
        let r = &rt.registry;
        (
            (r.is_on(sneak::ID), r.bool(sneak::ID, "only_ground")),
            (
                r.is_on(safe_walk::ID),
                r.int(safe_walk::ID, "fall") as i32,
                r.float(safe_walk::ID, "edge"),
                r.bool(safe_walk::ID, "sprinting"),
            ),
            (r.is_on(parkour::ID), r.float(parkour::ID, "edge"), r.bool(parkour::ID, "sprint_only")),
            (r.is_on(step::ID) && r.choice(step::ID, "mode") == "jump", r.choice(step::ID, "when")),
        )
    });
    let (
        (sneak_on, sneak_ground),
        (safe_on, fall, safe_edge, safe_sprint),
        (parkour_on, parkour_edge, parkour_sprint),
        (step_jump, step_when),
    ) = r;
    let grounded = p.ground.on_ground && !p.flying && !p.fluids.was_touching_water && !p.fall_flying && !p.is_passenger;
    if sneak_on && (!sneak_ground || grounded) {
        keys.shift = true;
    }
    let moving = keys.forward || keys.backward || keys.left || keys.right;
    if grounded
        && runtime::with(|rt| rt.registry.is_on(auto_jump::ID) && rt.registry.choice(auto_jump::ID, "when") == "always")
        && !keys.shift
    {
        keys.jump = true;
    }
    if !grounded || !moving {
        return;
    }
    let sprinting = keys.sprint || p.sprinting;
    // Where the feet will be: this tick's speed, looked ahead twice (the keys still speed it up).
    let foot = Footprint::around(p.position.x, p.position.z, 0.3).moved(p.velocity.x * 2.0, p.velocity.z * 2.0);
    let solid = |x, y, z| solid(game, x, y, z);
    if safe_on
        && (safe_sprint || !sprinting)
        && !keys.jump
        && safe_walk::drops(foot, p.position.y, safe_edge, fall, solid)
    {
        keys.shift = true;
    }
    if parkour_on && !keys.shift && (!parkour_sprint || sprinting) {
        let next = Footprint::around(p.position.x, p.position.z, 0.3).moved(p.velocity.x, p.velocity.z);
        if safe_walk::drops(next, p.position.y, parkour_edge, 1, solid) {
            keys.jump = true;
        }
    }
    if step_jump && step::active(step_when, keys.shift) && p.ground.horizontal_collision && keys.forward {
        keys.jump = true;
    }
    if runtime::with(|rt| rt.registry.is_on(auto_jump::ID)) && !keys.shift {
        keys.jump = true;
    }
}

/// After the client's tick, also after Panic (it takes back what the modules gave): Air Jump,
/// High Jump, Spider, Step, Speed, Flight.
/// Anchor: the hole (1×1, walled on four sides) under the player's block column within `depth`
/// blocks of the feet: its cell, and how many blocks down its floor's top is from the feet.
fn hole_under(game: &Game<'_>, depth: i32) -> Option<([i32; 3], i32)> {
    let p = game.player.as_ref()?;
    let (x, z) = (p.position.x.floor() as i32, p.position.z.floor() as i32);
    let feet = (p.position.y + 1e-3).floor() as i32;
    let floor = (1..=depth + 1).map(|d| feet - d).find(|&y| solid(game, x, y, z))?;
    let y = floor + 1;
    let walled = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(dx, dz)| solid(game, x + dx, y, z + dz));
    (walled && !solid(game, x, y, z) && !solid(game, x, y + 1, z)).then_some(([x, y, z], feet - y))
}

/// Anchor: over a hole, the player is centred over it and pulled down.
fn anchor(game: &mut Game<'_>) {
    use ::mors::core::modules::anchor as an;
    let (on, depth, min_pitch, pull, pull_speed) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(an::ID),
            r.int(an::ID, "max_height") as i32,
            r.float(an::ID, "min_pitch") as f32,
            r.bool(an::ID, "pull"),
            r.float(an::ID, "pull_speed"),
        )
    });
    if !on || game.pitch < min_pitch || game.player.as_ref().is_none_or(|p| p.flying || p.fall_flying) {
        return;
    }
    let Some(([x, _, z], d)) = hole_under(game, depth) else { return };
    let Some(p) = game.player.as_mut() else { return };
    let [vx, vz] = an::centre(p.position.x, p.position.z, x, z);
    p.velocity.x = vx;
    p.velocity.z = vz;
    if pull && d > 0 && p.velocity.y > -pull_speed {
        p.velocity.y = -pull_speed;
    }
}

/// Terrain Speed: the slowdown of soul sand or honey under the feet taken back off the speed.
fn terrain(game: &mut Game<'_>) {
    use ::mors::core::modules::terrain_speed as ts;
    let (on, soul, honey) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ts::ID), r.bool(ts::ID, "soul_sand"), r.bool(ts::ID, "honey"))
    });
    let Some(p) = game.player.as_ref().filter(|p| on && p.ground.on_ground) else { return };
    let (x, y, z) = (p.position.x.floor() as i32, (p.position.y - 0.5).floor() as i32, p.position.z.floor() as i32);
    let block =
        game.pack.assets.registry.state(game.world.block(x, y, z)).map(|s| s.name.to_string()).unwrap_or_default();
    let Some(f) = ts::factor(&block, soul, honey) else { return };
    let Some(p) = game.player.as_mut() else { return };
    p.velocity.x /= f;
    p.velocity.z /= f;
}

/// Trident Boost: the tick a riptide spin starts, its launch speed multiplied.
fn trident_boost(game: &mut Game<'_>) {
    use ::mors::core::modules::trident_boost as tb;
    let (on, multiplier, was) = runtime::with(|rt| {
        (
            rt.registry.is_on(tb::ID) && !rt.registry.panicked(),
            rt.registry.float(tb::ID, "multiplier"),
            rt.modules.spin_was,
        )
    });
    let Some(p) = game.player.as_mut() else { return };
    let spin = p.auto_spin_attack_ticks;
    runtime::with(|rt| rt.modules.spin_was = spin);
    if on && spin > was && spin >= 18 {
        p.velocity.x *= multiplier;
        p.velocity.y *= multiplier;
        p.velocity.z *= multiplier;
    }
}

/// Arrow Dodge: a projectile whose flight meets the player's box steps the player across it.
fn arrow_dodge(game: &mut Game<'_>) {
    use ::mors::core::modules::arrow_dodge as ad;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ad::ID) && !r.panicked()).then(|| {
            (
                r.float(ad::ID, "speed"),
                r.float(ad::ID, "distance"),
                r.bool(ad::ID, "ground"),
                r.bool(ad::ID, "all"),
                r.int(ad::ID, "steps") as u32,
            )
        })
    });
    let Some((speed, margin, ground, all, steps)) = o else { return };
    let Some(p) = game.player.as_ref() else { return };
    let (lo, hi) = (p.bounds().min_position(), p.bounds().max_position());
    let (min, max) = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
    let centre = [p.position.x, p.position.y + 0.9, p.position.z];
    let threat = game
        .creatures
        .projectiles
        .iter()
        .filter(|s| s.id != 0 && (all || matches!(s.kind, horizon_client::projectiles::ProjectileKind::Arrow { .. })))
        .map(|s| ad::Shot {
            position: [s.position.x, s.position.y, s.position.z],
            velocity: [s.velocity.x, s.velocity.y, s.velocity.z],
        })
        .filter(|s| s.velocity.iter().map(|v| v * v).sum::<f64>() > 0.01)
        .filter_map(|s| ad::hits(s, min, max, margin, steps).map(|t| (t, s)))
        .min_by_key(|(t, _)| *t);
    let Some((_, shot)) = threat else { return };
    let feet = p.position;
    let safe = |d: [f64; 2]| {
        !ground || {
            let (x, z) = ((feet.x + d[0] * 1.0).floor() as i32, (feet.z + d[1] * 1.0).floor() as i32);
            let y = (feet.y - 0.5).floor() as i32;
            (0..3).any(|k| solid(game, x, y - k, z))
        }
    };
    let Some(dir) = ad::sides(shot, centre).into_iter().find(|d| safe(*d)) else { return };
    if let Some(p) = game.player.as_mut() {
        p.velocity.x = dir[0] * speed;
        p.velocity.z = dir[1] * speed;
    }
}

/// Anti Bounce: the upward throw a slime block gives on landing taken away (a jump keeps its own).
fn anti_bounce(game: &mut Game<'_>) {
    use ::mors::core::modules::anti_bounce as ab;
    if runtime::with(|rt| !rt.registry.is_on(ab::ID) || rt.registry.panicked()) {
        return;
    }
    let jumping = game.playing() && game.keys.held(Action::Jump);
    let Some(p) = game.player.as_ref() else { return };
    if jumping || p.velocity.y <= 0.0 {
        return;
    }
    let (x, z) = (p.position.x.floor() as i32, p.position.z.floor() as i32);
    let under = (p.position.y - 0.2).floor() as i32;
    let slime = game
        .pack
        .assets
        .registry
        .state(game.world.block(x, under, z))
        .is_some_and(|s| &*s.name == "minecraft:slime_block");
    if slime && let Some(p) = game.player.as_mut() {
        p.velocity.y = 0.0;
    }
}

/// Slippy: the friction its hook gives the player (`mixins/slippy.rs`), and the block states it
/// slides on, built again when the lists change.
fn slippy(game: &mut Game<'_>) {
    use ::mors::core::modules::slippy as sl;
    let (on, friction, mode, list) = runtime::with(|rt| {
        let r = &rt.registry;
        let mode = r.choice(sl::ID, "list_mode").to_string();
        let list = r.list(sl::ID, if mode == "whitelist" { "allowed" } else { "ignored" }).to_vec();
        (r.is_on(sl::ID) && !r.panicked(), r.float(sl::ID, "friction") as f32, mode, list)
    });
    let me = game.player.as_ref().map_or(u32::MAX, |p| p.entity_id as u32);
    let key = (mode, list);
    let rebuild = on && runtime::with(|rt| rt.modules.slippy.built.as_ref() != Some(&key));
    let states = rebuild.then(|| {
        let registry = &game.pack.assets.registry;
        (0..registry.len() as u32)
            .map(|i| {
                registry
                    .state(horizon_world::registry::BlockStateId(i))
                    .is_some_and(|s| sl::slides(&key.0, &key.1, &s.name))
            })
            .collect::<Vec<bool>>()
    });
    runtime::with(|rt| {
        let s = &mut rt.modules.slippy;
        s.friction = on.then_some(friction);
        s.me = me;
        if let Some(states) = states {
            s.states = states;
            s.built = Some(key);
        }
    });
}

/// Boat Fly: the ridden boat's speed set from the keys.
fn boat_fly(game: &mut Game<'_>) {
    use ::mors::core::modules::boat_fly as bf;
    let (on, speed, vertical, fall) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(bf::ID), r.float(bf::ID, "speed"), r.float(bf::ID, "vertical"), r.float(bf::ID, "fall"))
    });
    let Some(id) = game.riding.filter(|_| on) else { return };
    let playing = game.playing();
    let held = |a: Action| playing && game.keys.held(a);
    let (fwd, back, left, right, up, down) = (
        held(Action::Forward),
        held(Action::Back),
        held(Action::Left),
        held(Action::Right),
        held(Action::Jump),
        held(Action::Sprint),
    );
    let input =
        [f32::from(u8::from(left)) - f32::from(u8::from(right)), f32::from(u8::from(fwd)) - f32::from(u8::from(back))];
    let dir = moves::heading(game.yaw, input);
    let Some(i) = game.boats.iter().position(|b| b.id == id) else { return };
    let y = if up {
        vertical
    } else if down {
        -vertical
    } else {
        -fall
    };
    game.boats.update(i, |b| {
        b.velocity.x = dir.0 * speed;
        b.velocity.z = dir.1 * speed;
        b.velocity.y = y;
    });
}

/// Block Bounce: the tick a jump leaves a bouncy block, more speed up.
fn block_bounce(game: &mut Game<'_>) {
    use ::mors::core::modules::block_bounce as bb;
    let Some(motion) = runtime::with(|rt| {
        (rt.registry.is_on(bb::ID) && !rt.registry.panicked()).then(|| rt.registry.float(bb::ID, "motion"))
    }) else {
        return;
    };
    let Some((pos, grounded, vy)) = game.player.as_ref().map(|p| (p.position, p.ground.on_ground, p.velocity.y)) else {
        return;
    };
    let under = game.world.block(pos.x.floor() as i32, (pos.y - 0.01).floor() as i32, pos.z.floor() as i32);
    let bouncy = grounded && game.pack.assets.registry.state(under).is_some_and(|s| bb::bouncy(&s.name));
    let was = runtime::with(|rt| std::mem::replace(&mut rt.modules.bounce_from, bouncy));
    if was
        && !grounded
        && vy > 0.3
        && let Some(p) = game.player.as_mut()
    {
        p.velocity.y += motion;
    }
}

/// Auto Wasp: while gliding, the velocity set toward the nearest target (or friend).
fn auto_wasp(game: &mut Game<'_>) {
    use ::mors::core::modules::auto_wasp as aw;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(aw::ID) && !r.panicked()).then(|| {
            (
                [
                    r.float(aw::ID, "range"),
                    r.float(aw::ID, "horizontal"),
                    r.float(aw::ID, "vertical"),
                    r.float(aw::ID, "offset"),
                ],
                [
                    r.bool(aw::ID, "avoid_landing"),
                    r.bool(aw::ID, "predict"),
                    r.bool(aw::ID, "friends"),
                    r.bool(aw::ID, "mobs"),
                ],
            )
        })
    });
    let Some(([range, horizontal, vertical, offset], [avoid, predict, friends, mobs])) = o else { return };
    let Some(me) = game
        .player
        .as_ref()
        .filter(|p| p.fall_flying)
        .map(|p| (p.entity_id as i64, [p.position.x, p.position.y, p.position.z]))
    else {
        return;
    };
    let dist = |a: [f64; 3]| ((a[0] - me.1[0]).powi(2) + (a[1] - me.1[1]).powi(2) + (a[2] - me.1[2]).powi(2)).sqrt();
    let target = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.alive() && m.id as i64 != me.0)
        .filter(|m| {
            if m.kind.id == "minecraft:player" {
                let name = game.remote_player_name(m.id).map(str::to_owned);
                let uuid = game.remote_player_uuid(m.id).map(|u| format!("{u:032x}"));
                let friend = name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())));
                friend == friends && !crate::game::mors_world::not_target(game, m.id)
            } else {
                mobs && !friends && m.is_enemy()
            }
        })
        .map(|m| ([m.position.x, m.position.y, m.position.z], [m.velocity.x, m.velocity.y, m.velocity.z], m.on_ground))
        .filter(|t| dist(t.0) <= range)
        .min_by(|a, b| dist(a.0).total_cmp(&dist(b.0)));
    let Some((mut to, v, grounded)) = target else { return };
    if predict {
        to = [to[0] + v[0], to[1] + v[1], to[2] + v[2]];
    }
    to[1] += offset;
    if avoid && grounded {
        to[1] = to[1].max(to[1] - offset + 1.25);
    }
    let vel = aw::toward(me.1, to, horizontal, vertical);
    if let Some(p) = game.player.as_mut() {
        p.velocity.x = vel[0];
        p.velocity.y = vel[1];
        p.velocity.z = vel[2];
    }
}

/// Entity Control: the ridden mount saddled on this client (so it steers), and moved at the
/// speed asked while the movement keys are held; flying with jump and sprint.
fn entity_control(game: &mut Game<'_>) {
    use ::mors::core::modules::entity_control as ec;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(ec::ID) && !r.panicked()).then(|| {
            (
                r.bool(ec::ID, "saddle"),
                r.bool(ec::ID, "speed"),
                r.float(ec::ID, "speed_value") / 20.0,
                r.bool(ec::ID, "ground"),
                r.bool(ec::ID, "water"),
                r.bool(ec::ID, "fly"),
                r.float(ec::ID, "vertical"),
            )
        })
    });
    let riding = game.riding.and_then(|id| game.mobs.iter().position(|m| m.id == id && ec::rideable(&m.kind.id)));
    // Saddles given back: off, or no longer on that mount.
    let keep = o.as_ref().is_some_and(|o| o.0);
    let spoofed = runtime::with(|rt| std::mem::take(&mut rt.modules.spoofed_saddles));
    let mut still = Vec::new();
    for id in spoofed {
        let here = riding.is_some_and(|i| game.mobs[i].id == id);
        if keep && here {
            still.push(id);
        } else if let Some(i) = game.mobs.iter().position(|m| m.id == id) {
            game.mobs.update(i, |m| m.extra.set_saddled(false));
        }
    }
    let Some(((saddle, speed, per_tick, ground, water, fly, vertical), i)) = o.zip(riding) else {
        runtime::with(|rt| rt.modules.spoofed_saddles = still);
        return;
    };
    if saddle && !game.mobs[i].extra.saddled() {
        game.mobs.update(i, |m| m.extra.set_saddled(true));
        still.push(game.mobs[i].id);
    }
    runtime::with(|rt| rt.modules.spoofed_saddles = still);
    let playing = game.playing();
    let held = |a: Action| playing && game.keys.held(a);
    let (fwd, back, left, right, up, down) = (
        held(Action::Forward),
        held(Action::Back),
        held(Action::Left),
        held(Action::Right),
        held(Action::Jump),
        held(Action::Sprint),
    );
    let input =
        [f32::from(u8::from(left)) - f32::from(u8::from(right)), f32::from(u8::from(fwd)) - f32::from(u8::from(back))];
    let m = &game.mobs[i];
    let wet = m.fluids.in_water;
    let fast = speed && (fwd || back || left || right) && (!ground || m.on_ground) && (water || !wet);
    let dir = moves::heading(game.yaw, input);
    game.mobs.update(i, |m| {
        if fast {
            m.velocity.x = dir.0 * per_tick;
            m.velocity.z = dir.1 * per_tick;
        }
        if fly {
            m.velocity.y = if up {
                vertical
            } else if down {
                -vertical
            } else {
                0.0
            };
        }
    });
}

/// Target Strafe: walking forward in a fight circles Kill Aura's target.
fn target_strafe(game: &mut Game<'_>) {
    use ::mors::core::modules::{kill_aura, target_strafe as ts};
    let (on, radius, speed, range, fight, last) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ts::ID) && r.is_on(kill_aura::ID),
            r.float(ts::ID, "radius"),
            r.float(ts::ID, "speed"),
            r.float(ts::ID, "range"),
            rt.modules.kill_aura.fight.on(),
            rt.modules.kill_aura.striker.last,
        )
    });
    let playing = game.playing();
    if !on || !fight || !(playing && game.keys.held(Action::Forward)) {
        return;
    }
    let Some(t) = last
        .and_then(|id| game.mobs.iter().find(|m| m.id == id && !m.removed && m.alive()))
        .map(|m| [m.position.x, m.position.z])
    else {
        return;
    };
    // Right held turns the circle the other way.
    let clockwise = game.keys.held(Action::Right);
    let Some(p) = game.player.as_mut() else { return };
    let me = [p.position.x, p.position.z];
    if (me[0] - t[0]).hypot(me[1] - t[1]) > range {
        return;
    }
    let v = ts::velocity(me, t, radius, speed, clockwise);
    p.velocity.x = v[0];
    p.velocity.z = v[1];
}

pub(in crate::game) fn physics(game: &mut Game<'_>) {
    shapes(game);
    no_clip(game);
    phase_clip(game);
    anchor(game);
    target_strafe(game);
    boat_fly(game);
    entity_control(game);
    auto_wasp(game);
    block_bounce(game);
    terrain(game);
    slippy(game);
    anti_bounce(game);
    arrow_dodge(game);
    trident_boost(game);
    let playing = game.playing();
    let jump_held = playing && game.keys.held(Action::Jump);
    let sneak_held = playing && game.keys.held(Action::Sneak);
    let input = [
        f32::from(u8::from(playing && game.keys.held(Action::Left)))
            - f32::from(u8::from(playing && game.keys.held(Action::Right))),
        f32::from(u8::from(playing && game.keys.held(Action::Forward)))
            - f32::from(u8::from(playing && game.keys.held(Action::Back))),
    ];
    let privileged = game.creative || game.spectator();
    let yaw = game.yaw;
    let pitch = game.pitch;
    let bottom = f64::from(game.world.bottom_y());
    let levitating = game.potions.effects.get("levitation").is_some();
    // Reverse Step: how far below the feet the ground is (up to 6 blocks).
    let drop_to = game.player.as_ref().and_then(|p| {
        let foot = Footprint::around(p.position.x, p.position.z, 0.3);
        let top = (p.position.y - 1e-3).floor() as i32;
        (0..6)
            .find(|d| foot.columns().any(|(x, z)| solid(game, x, top - d, z)))
            .map(|d| p.position.y - f64::from(top - d + 1))
    });
    let feet_fluid = game.player.as_ref().map_or(String::new(), |p| {
        let at = (p.position.x.floor() as i32, (p.position.y + 0.1).floor() as i32, p.position.z.floor() as i32);
        game.pack
            .assets
            .registry
            .state(game.world.block(at.0, at.1, at.2))
            .map(|s| s.name.to_string())
            .unwrap_or_default()
    });
    let Some(p) = game.player.as_mut() else { return };
    // Let auto walk and the like count: the move vector the tick used.
    let input = if input == [0.0, 0.0] { p.move_vector } else { input };
    let dir = moves::heading(yaw, input);
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        Opts {
            air: (r.is_on(air_jump::ID), r.bool(air_jump::ID, "hold"), r.bool(air_jump::ID, "maintain")),
            high: (r.is_on(high_jump::ID), r.float(high_jump::ID, "multiplier")),
            spider: (r.is_on(spider::ID), r.float(spider::ID, "speed"), r.bool(spider::ID, "sneak_hold")),
            step: (
                r.is_on(step::ID) && r.choice(step::ID, "mode") == "vanilla",
                r.float(step::ID, "height"),
                r.choice(step::ID, "when"),
            ),
            speed: (
                r.is_on(speed::ID),
                r.choice(speed::ID, "mode"),
                r.float(speed::ID, "multiplier"),
                r.float(speed::ID, "bps"),
                r.bool(speed::ID, "ground_only"),
                r.bool(speed::ID, "liquids"),
                r.bool(speed::ID, "sneaking"),
            ),
            flight: (
                r.is_on(flight::ID),
                r.choice(flight::ID, "mode"),
                r.float(flight::ID, "speed"),
                r.float(flight::ID, "vertical"),
                r.float(flight::ID, "fall"),
                r.bool(flight::ID, "anti_kick"),
                r.int(flight::ID, "kick_every"),
            ),
            sneak_fast: r.is_on(no_slow::ID) && r.bool(no_slow::ID, "sneaking"),
            extra: Extra {
                void: (r.is_on(anti_void::ID), r.choice(anti_void::ID, "mode"), r.int(anti_void::ID, "margin") as f64),
                long: (r.is_on(long_jump::ID), r.float(long_jump::ID, "boost"), r.bool(long_jump::ID, "once")),
                reverse: (
                    r.is_on(reverse_step::ID),
                    r.float(reverse_step::ID, "speed"),
                    r.float(reverse_step::ID, "height"),
                ),
                climb: (r.is_on(fast_climb::ID), r.float(fast_climb::ID, "speed")),
                no_delay: r.is_on(no_jump_delay::ID),
                levitation: (r.is_on(anti_levitation::ID), r.bool(anti_levitation::ID, "fall")),
                strafe: (r.is_on(strafe::ID), r.bool(strafe::ID, "ground")),
                boost: (r.is_on(elytra_boost::ID), r.float(elytra_boost::ID, "push"), r.float(elytra_boost::ID, "max")),
            },
            reach: (r.is_on(reach::ID), r.float(reach::ID, "entity"), r.float(reach::ID, "block")),
            jesus: (
                r.is_on(jesus::ID),
                r.bool(jesus::ID, "water"),
                r.bool(jesus::ID, "lava"),
                r.bool(jesus::ID, "dip_sneak"),
                r.float(jesus::ID, "speed"),
            ),
            elytra: (
                r.is_on(elytra_fly::ID),
                r.float(elytra_fly::ID, "speed"),
                r.float(elytra_fly::ID, "vertical"),
                r.float(elytra_fly::ID, "fall"),
                r.bool(elytra_fly::ID, "stop"),
            ),
            memory: rt.modules.moves,
        }
    });
    let mut m = o.memory;
    let on_ground = p.ground.on_ground;
    let wet = p.fluids.was_touching_water || p.fluids.was_eye_in_water;
    let free = !p.is_passenger && !p.fall_flying && !p.spectator;

    // Flight.
    let (fly_on, mode, fly_speed, vertical, glide_fall, anti_kick, every) = o.flight;
    if fly_on && free {
        m.fly_ticks += 1;
        match mode {
            "abilities" => {
                p.may_fly = true;
                p.flying = true;
                p.flying_speed = (fly_speed * 0.05) as f32;
                m.gave_flight = true;
            }
            "velocity" => {
                let (x, y, z) = flight::velocity(dir, fly_speed, vertical, jump_held, sneak_held);
                p.velocity.x = x;
                p.velocity.y = y;
                p.velocity.z = z;
            }
            _ => {
                if !on_ground && p.velocity.y < -glide_fall {
                    p.velocity.y = -glide_fall;
                }
            }
        }
        if anti_kick
            && !on_ground
            && let Some(drop) = flight::kick_drop(m.fly_ticks, every)
        {
            if mode == "abilities" {
                p.position.y += drop;
                p.needs_sync = true;
            } else {
                p.velocity.y = p.velocity.y.min(0.0) + drop;
            }
        }
    } else {
        m.fly_ticks = 0;
    }
    if m.gave_flight && !(fly_on && mode == "abilities") {
        m.gave_flight = false;
        if !privileged {
            p.may_fly = false;
            p.flying = false;
        }
        p.flying_speed = 0.05;
    }
    let flying_now = fly_on && free;

    // Air Jump and High Jump.
    let pressed = jump_held && !m.jump_was_held;
    let (air_on, hold, maintain) = o.air;
    if air_on
        && free
        && !flying_now
        && !p.flying
        && !wet
        && let Some(vy) = air_jump::lift(on_ground, pressed, jump_held, hold, maintain, p.velocity.y)
    {
        p.velocity.y = vy;
        p.fall_distance = 0.0;
    }
    let (high_on, mult) = o.high;
    if high_on
        && free
        && !flying_now
        && jump_held
        && let Some(vy) = high_jump::boosted(m.was_on_ground, on_ground, p.velocity.y, mult)
    {
        p.velocity.y = vy;
    }

    // Spider.
    let (spider_on, climb, sneak_hold) = o.spider;
    if spider_on && free && !flying_now && p.ground.horizontal_collision && input != [0.0, 0.0] {
        if sneak_hold && sneak_held {
            p.velocity.y = 0.0;
        } else if p.velocity.y < climb {
            p.velocity.y = climb;
        }
        p.fall_distance = 0.0;
    }

    // Step (the step height attribute) and Speed (walking speed, or strafing).
    let (step_on, height, when) = o.step;
    let step_now = step_on && step::active(when, sneak_held);
    if step_now || m.step_modifier {
        let _ = p.set_modifier("minecraft:step_height", "mors:step", step::extra(height), "add_value", step_now);
        m.step_modifier = step_now;
    }
    let (speed_on, speed_mode, mult, bps, ground_only, liquids, sneaking) = o.speed;
    let speed_ok = speed_on && free && !flying_now && !p.flying && (liquids || !wet) && (sneaking || !sneak_held);
    let attr = speed_ok && speed_mode == "attribute";
    if attr || m.speed_modifier {
        let _ = p.set_modifier("minecraft:movement_speed", "mors:speed", mult - 1.0, "add_multiplied_total", attr);
        m.speed_modifier = attr;
    }
    if speed_ok && speed_mode == "strafe" && (on_ground || !ground_only) && dir != (0.0, 0.0) {
        let (x, z) = speed::strafe(dir, bps);
        p.velocity.x = x;
        p.velocity.z = z;
    }

    // Jesus: out of the water or lava and onto its top.
    let (jesus_on, water, lava, dip, rise) = o.jesus;
    let in_water = feet_fluid.ends_with("water") || p.fluids.was_touching_water;
    let in_lava = feet_fluid.ends_with("lava");
    if jesus_on && !p.is_passenger && !p.flying && !(dip && sneak_held) && ((water && in_water) || (lava && in_lava)) {
        p.velocity.y = p.velocity.y.max(rise);
        p.fall_distance = 0.0;
    }

    // Elytra Fly: the glide goes where the keys and the look say, without falling.
    let (elytra_on, e_speed, e_vertical, e_fall, e_stop) = o.elytra;
    if elytra_on && p.fall_flying {
        let now = [p.velocity.x, p.velocity.y, p.velocity.z];
        let v = elytra_fly::steer(
            dir,
            input != [0.0, 0.0],
            jump_held,
            sneak_held,
            e_speed,
            e_vertical,
            e_fall,
            e_stop,
            now,
        );
        p.velocity.x = v[0];
        p.velocity.y = v[1];
        p.velocity.z = v[2];
    }

    // No Slow's sneaking: sneaking speed raised to walking speed.
    if o.sneak_fast || m.sneak_modifier {
        let _ = p.set_modifier(
            "minecraft:sneaking_speed",
            "mors:no_slow",
            1.0 - no_slow::SNEAK_SPEED,
            "add_value",
            o.sneak_fast,
        );
        m.sneak_modifier = o.sneak_fast;
    }

    // Anti Void, Long Jump, Reverse Step, Fast Climb, No Jump Delay, Anti Levitation, Strafe.
    let x = o.extra;
    if x.void.0 && free && p.position.y < bottom - x.void.2 && !p.flying {
        if x.void.1 == "hover" {
            p.velocity.y = 0.0;
        } else {
            p.velocity.y = 1.0;
        }
        p.fall_distance = 0.0;
    }
    if x.long.0 && free && !flying_now && jump_held && m.was_on_ground && !on_ground && p.velocity.y > 0.3 {
        p.velocity.x *= x.long.1;
        p.velocity.z *= x.long.1;
        if x.long.2 {
            runtime::with(|rt| rt.modules.long_jumped = true);
        }
    }
    if x.reverse.0
        && free
        && !flying_now
        && !p.flying
        && !wet
        && m.was_on_ground
        && !on_ground
        && p.velocity.y <= 0.0
        && !jump_held
        && drop_to.is_some_and(|d| d > 0.0 && d <= x.reverse.2)
    {
        p.velocity.y = -x.reverse.1;
    }
    if x.climb.0
        && p.on_climbable
        && (p.ground.horizontal_collision || jump_held)
        && p.velocity.y < x.climb.1
        && !sneak_held
    {
        p.velocity.y = x.climb.1;
    }
    // Where jump can't be let go in the air (see `no_delay`): flight is allowed.
    if x.no_delay && p.may_fly {
        p.no_jump_delay = 0;
    }
    if x.levitation.0 && levitating && !jump_held {
        p.velocity.y = if x.levitation.1 { (p.velocity.y.min(0.0) - 0.08) * 0.98 } else { 0.0 };
    }
    if x.strafe.0 && free && !flying_now && !p.flying && (!on_ground || x.strafe.1) && dir != (0.0, 0.0) {
        let len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
        let (vx, vz) = strafe::turn((p.velocity.x, p.velocity.z), (dir.0 / len, dir.1 / len));
        p.velocity.x = vx;
        p.velocity.z = vz;
    }

    // Elytra Boost (Elytra Fly steers instead when it is on).
    if x.boost.0 && p.fall_flying && !elytra_on && input[1] > 0.0 {
        let look = horizon_client::gizmos::view_vector(pitch, yaw);
        let look = [f64::from(look[0]), f64::from(look[1]), f64::from(look[2])];
        let v = elytra_boost::boost([p.velocity.x, p.velocity.y, p.velocity.z], look, x.boost.1, x.boost.2);
        p.velocity.x = v[0];
        p.velocity.y = v[1];
        p.velocity.z = v[2];
    }

    // Reach: the interaction ranges raised.
    let (reach_on, extra_entity, extra_block) = o.reach;
    if reach_on || m.reach_modifier {
        let _ = p.set_modifier("minecraft:entity_interaction_range", "mors:reach", extra_entity, "add_value", reach_on);
        let _ = p.set_modifier("minecraft:block_interaction_range", "mors:reach", extra_block, "add_value", reach_on);
        m.reach_modifier = reach_on;
    }

    m.was_on_ground = on_ground;
    m.jump_was_held = jump_held;
    runtime::with(|rt| rt.modules.moves = m);
}

struct Opts {
    air: (bool, bool, bool),
    high: (bool, f64),
    spider: (bool, f64, bool),
    step: (bool, f64, &'static str),
    speed: (bool, &'static str, f64, f64, bool, bool, bool),
    flight: (bool, &'static str, f64, f64, f64, bool, i64),
    sneak_fast: bool,
    extra: Extra,
    reach: (bool, f64, f64),
    jesus: (bool, bool, bool, bool, f64),
    elytra: (bool, f64, f64, f64, bool),
    memory: moves::Memory,
}

#[derive(Clone, Copy)]
struct Extra {
    void: (bool, &'static str, f64),
    long: (bool, f64, bool),
    reverse: (bool, f64, f64),
    climb: (bool, f64),
    no_delay: bool,
    levitation: (bool, bool),
    strafe: (bool, bool),
    boost: (bool, f64, f64),
}

/// No Slow: right after the game set the body's item-use slowdown for this tick, it is lifted.
pub(in crate::game) fn no_slow(game: &mut Game<'_>) {
    let (items, sprint) = runtime::with(|rt| {
        let r = &rt.registry;
        let on = r.is_on(no_slow::ID);
        (on && r.bool(no_slow::ID, "items"), on && r.bool(no_slow::ID, "sprint"))
    });
    let (climb_ar, smooth_climb) = runtime::with(|rt| {
        (
            rt.registry.is_on(auto_run::ID) && rt.modules.auto_run.take_climb(),
            rt.registry.bool(auto_run::ID, "smooth_climb"),
        )
    });
    let Some(p) = game.player.as_mut() else { return };
    if climb_ar && smooth_climb {
        p.auto_jump_enabled = true;
    }
    if items {
        p.item_use_speed = None;
    }
    if sprint {
        p.item_use_slows_sprint = false;
    }
}

/// Phase, Avoid Hazards, Block Walk, Collisions: what the player's own moves collide with, for
/// the motion hook (`mors::shape`). A table by state, rebuilt when the settings change; the
/// cells over magma each tick.
fn shapes(game: &mut Game<'_>) {
    use ::mors::core::modules::{avoid_hazards as ah, block_walk as bw, collisions as co, phase as ph, shapes as sh};
    let (avoid, walk, collide, magma_full, walls) = runtime::with(|rt| {
        let r = &rt.registry;
        let avoid: Vec<&'static str> = if r.is_on(ah::ID) {
            ah::AVOID.iter().copied().filter(|h| r.has(ah::ID, "avoid", h)).collect()
        } else {
            Vec::new()
        };
        let walk = if r.is_on(bw::ID) { r.list(bw::ID, "blocks").to_vec() } else { Vec::new() };
        let collide = if r.is_on(co::ID) { r.list(co::ID, "blocks").to_vec() } else { Vec::new() };
        let magma_full = r.is_on(co::ID) && r.bool(co::ID, "magma");
        ::mors::core::live::set_ignore_border(r.is_on(co::ID) && r.bool(co::ID, "ignore_border"));
        let walls = (r.is_on(ph::ID) && r.choice(ph::ID, "mode") == "walls")
            .then(|| sh::Walls { sink: r.bool(ph::ID, "sink") });
        (avoid, walk, collide, magma_full, walls)
    });
    let me = game.player.as_ref().map(|p| p.entity_id);
    let key = format!("{avoid:?}|{walk:?}|{collide:?}");
    let rebuild = runtime::with(|rt| rt.modules.shapes.built.as_ref() != Some(&key));
    let states = rebuild.then(|| {
        let registry = &game.pack.assets.registry;
        (0..registry.len() as u32)
            .map(|i| {
                let Some(s) = registry.state(horizon_world::registry::BlockStateId(i)) else { return 0 };
                let name = s.name.as_str();
                if sh::listed(&walk, name) || sh::listed(&collide, name) {
                    return sh::Shape::Full.code();
                }
                match ah::shape(&avoid, name) {
                    Some(true) => sh::Shape::Full.code(),
                    Some(false) => sh::Shape::Cap.code(),
                    None => 0,
                }
            })
            .collect::<Vec<u8>>()
    });
    // The air over magma blocks near the player: a cap (Avoid Hazards) or a full block
    // (Collisions, unless sneaking).
    let avoid_magma = avoid.contains(&"Magma");
    let sneaking = game.player.as_ref().is_some_and(|p| p.shift_key_down);
    let mut cells = std::collections::HashMap::new();
    if (avoid_magma || (magma_full && !sneaking))
        && let Some(p) = game.player.as_ref()
    {
        let code = if magma_full && !sneaking { sh::Shape::Full.code() } else { sh::Shape::Cap.code() };
        let (fx, fy, fz) = (p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32);
        for x in fx - 3..=fx + 3 {
            for z in fz - 3..=fz + 3 {
                for y in fy - 2..=fy + 2 {
                    let below = game.world.block(x, y - 1, z);
                    let is_magma =
                        game.pack.assets.registry.state(below).is_some_and(|s| s.name == "minecraft:magma_block");
                    if is_magma && game.res.facts().is_air(game.world.block(x, y, z)) {
                        cells.insert([x, y, z], code);
                    }
                }
            }
        }
    }
    runtime::with(|rt| {
        let s = &mut rt.modules.shapes;
        s.me = me;
        s.walls = walls;
        s.cells = cells;
        if let Some(states) = states {
            s.states = states;
            s.built = Some(key);
        }
    });
}

/// NoClip: the player flies through blocks (the motion hook turns collisions off), steered by
/// the keys.
fn no_clip(game: &mut Game<'_>) {
    use ::mors::core::modules::no_clip as nc;
    let Some(speed) = runtime::with(|rt| rt.registry.is_on(nc::ID).then(|| rt.registry.float(nc::ID, "speed"))) else {
        return;
    };
    let playing = game.playing();
    let jump = playing && game.keys.held(Action::Jump);
    let sneak = playing && game.keys.held(Action::Sneak);
    let input = [
        f32::from(u8::from(playing && game.keys.held(Action::Left)))
            - f32::from(u8::from(playing && game.keys.held(Action::Right))),
        f32::from(u8::from(playing && game.keys.held(Action::Forward)))
            - f32::from(u8::from(playing && game.keys.held(Action::Back))),
    ];
    let dir = moves::heading(game.yaw, input);
    let Some(p) = game.player.as_mut() else { return };
    if p.is_passenger {
        return;
    }
    let (x, y, z) = flight::velocity(dir, speed, speed, jump, sneak);
    p.velocity.x = x;
    p.velocity.y = y;
    p.velocity.z = z;
    p.fall_distance = 0.0;
    p.ground.on_ground = false;
}

/// Phase in Clip mode: one move to the middle of the player's block, slightly lower, then off.
fn phase_clip(game: &mut Game<'_>) {
    use ::mors::core::modules::phase as ph;
    if !runtime::with(|rt| rt.registry.is_on(ph::ID) && rt.registry.choice(ph::ID, "mode") == "clip") {
        return;
    }
    if let Some(p) = game.player.as_mut() {
        let to = ph::clip_to([p.position.x, p.position.y, p.position.z]);
        p.position.x = to[0];
        p.position.y = to[1];
        p.position.z = to[2];
    }
    runtime::with(|rt| {
        if let Some(i) = rt.registry.index(ph::ID) {
            rt.registry.set_on(i, false);
            rt.registry.notify(::mors::core::registry::NoticeKind::Info, "Phase: clipped".to_string());
        }
    });
}
