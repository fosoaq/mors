// Camera modules, the game side: Freecam, Free Look. Added as `game::mors_camera`. They move only
// this client's picture; Freecam's Interact also turns the player so what the camera looks at can
// be reached.
use crate::game::{Game, Screen};
use ::mors::core::modules::{free_look, freecam};
use ::mors::core::runtime;
use ::mors::core::{NoticeKind, Value};
use horizon_client::actions::Action;
use horizon_client::camera::CameraType;
use std::sync::Mutex;

/// The camera type the player had before Freecam or Free Look changed it: it comes back after.
static CAMERA: Mutex<Option<CameraType>> = Mutex::new(None);

fn flying() -> bool {
    runtime::with(|rt| rt.modules.freecam.cam.is_some())
}

fn turn_off(id: &str) {
    runtime::with(|rt| {
        if let Some(i) = rt.registry.index(id) {
            rt.registry.set_on(i, false);
        }
    });
}

fn health(game: &Game<'_>) -> f32 {
    game.player.as_ref().map_or(0.0, |p| p.health.health())
}

fn position(game: &Game<'_>) -> [f64; 3] {
    game.player.as_ref().map_or([0.0; 3], |p| [p.position.x, p.position.y, p.position.z])
}

/// Sets the camera type, keeping the player's own to give back (once).
fn take_camera(game: &mut Game<'_>, camera: CameraType) {
    let mut kept = CAMERA.lock().unwrap_or_else(|e| e.into_inner());
    if kept.is_none() {
        *kept = Some(game.camera_type);
    }
    drop(kept);
    game.apply_camera_type(camera);
}

fn give_camera_back(game: &mut Game<'_>) {
    if let Some(camera) = CAMERA.lock().unwrap_or_else(|e| e.into_inner()).take() {
        game.apply_camera_type(camera);
    }
}

/// Each frame, before the game's: Freecam's flight starts and ends, Free Look's perspective
/// comes and goes, and the player turns to what the flying camera looks at.
pub(in crate::game) fn frame(game: &mut Game<'_>) {
    smooth_and_f5(game);
    freecam_frame(game);
    if !flying() {
        free_look_frame(game);
    }
}

fn freecam_frame(game: &mut Game<'_>) {
    let (on, cam, dimension, was, origin, teleported, cancel_on, interact, look_at) = runtime::with(|rt| {
        let r = &rt.registry;
        let f = &rt.modules.freecam;
        let cancel_on: Vec<&'static str> =
            freecam::CANCEL_ON.iter().copied().filter(|o| r.has(freecam::ID, "cancel_on", o)).collect();
        (
            r.is_on(freecam::ID),
            f.cam,
            f.dimension.clone(),
            f.health,
            f.origin,
            f.teleported,
            cancel_on,
            r.bool(freecam::ID, "interact"),
            r.bool(freecam::ID, "look_at"),
        )
    });
    let here = game.dim.id();
    let dead = game.player.is_none() || game.screen == Screen::Dead;
    let Some(cam) = cam else {
        if on && !dead {
            start(game);
        }
        return;
    };
    if !on || dimension != here {
        stop(game);
        return;
    }
    let now = position(game);
    let moved = ((now[0] - origin[0]).powi(2) + (now[2] - origin[2]).powi(2)).sqrt();
    if let Some(why) = freecam::leave(&cancel_on, health(game), was, dead, teleported, moved) {
        stop(game);
        // Death ends the flight; Freecam stays on for the next life unless "death" is chosen.
        if why != "death" || cancel_on.contains(&"death") {
            turn_off(freecam::ID);
        }
        return;
    }
    if interact && look_at && game.playing() {
        aim(game, &cam);
    }
}

/// The player turns to the block the camera looks at, when it is within reach.
fn aim(game: &mut Game<'_>, cam: &freecam::Cam) {
    let dir = freecam::forward(cam.yaw, cam.pitch);
    let Some(hit) = game.clip_ray(cam.position, dir, 64.0) else {
        return;
    };
    let at = freecam::aim_point(hit.point, dir);
    let eye = game.view.eye;
    let reach = game.block_interaction_range();
    let d2: f64 = (0..3).map(|i| (at[i] - eye[i]).powi(2)).sum();
    if d2 > reach * reach {
        return;
    }
    let (yaw, pitch) = freecam::look_at(eye, at);
    game.yaw = yaw;
    game.pitch = pitch.clamp(-90.0, 90.0);
}

/// The camera flies from the eye, the way the player looks; the player is seen from outside.
fn start(game: &mut Game<'_>) {
    let cam = freecam::Cam::new(game.view.eye, game.yaw, game.pitch);
    let here = game.dim.id();
    let (hp, origin) = (health(game), position(game));
    let sneaking = game.keys.held(Action::Sneak);
    runtime::with(|rt| {
        let f = &mut rt.modules.freecam;
        f.start(cam, here);
        f.health = hp;
        f.origin = origin;
        f.sneaking = sneaking;
    });
    take_camera(game, CameraType::ThirdPersonBack);
}

/// The camera comes back to the player, as it was.
fn stop(game: &mut Game<'_>) {
    if runtime::with(|rt| rt.modules.freecam.stop()) {
        give_camera_back(game);
    }
}

/// Free Look's perspective: taken while the head is turned or held, given back after.
fn free_look_frame(game: &mut Game<'_>) {
    let (active, perspective, arrows, speed, opts) = runtime::with(|rt| {
        let look = &rt.modules.free_look;
        (
            look.held || look.turned(),
            rt.registry.choice(free_look::ID, "perspective"),
            rt.registry.bool(free_look::ID, "arrows"),
            rt.registry.float(free_look::ID, "arrow_speed") as f32,
            free_look::TurnOpts::from(&rt.registry),
        )
    });
    if arrows && active && game.playing() && game.focused {
        use winit::keyboard::KeyCode;
        let held = |k: KeyCode| f32::from(u8::from(game.physical_keys.contains(&k)));
        let dyaw = (held(KeyCode::ArrowRight) - held(KeyCode::ArrowLeft)) * speed / 60.0;
        let dpitch = (held(KeyCode::ArrowDown) - held(KeyCode::ArrowUp)) * speed / 60.0;
        if dyaw != 0.0 || dpitch != 0.0 {
            let body_pitch = game.pitch;
            runtime::with(|rt| rt.modules.free_look.nudge_deg(dyaw, dpitch, body_pitch, opts));
        }
    }
    let wanted = match perspective {
        "first" => Some(CameraType::FirstPerson),
        "back" => Some(CameraType::ThirdPersonBack),
        "front" => Some(CameraType::ThirdPersonFront),
        _ => None,
    };
    let kept = CAMERA.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    match (active, wanted) {
        (true, Some(camera)) if game.camera_type != camera => take_camera(game, camera),
        (false, _) if kept => give_camera_back(game),
        _ => {}
    }
}

/// A turn of the mouse or a controller: true when a camera module took it and the player does
/// not turn.
pub(in crate::game) fn turn(game: &Game<'_>, x: f64, y: f64) -> bool {
    let playing = game.playing() && game.player.is_some();
    runtime::with(|rt| {
        if let Some(cam) = rt.modules.freecam.cam.as_mut() {
            cam.turn(x, y);
            return true;
        }
        let on = playing && rt.registry.is_on(free_look::ID);
        let opts = free_look::TurnOpts::from(&rt.registry);
        let sensitivity = rt.registry.float(free_look::ID, "sensitivity") as f32;
        let look = &mut rt.modules.free_look;
        look.held = on;
        look.sensitivity = sensitivity;
        look.turn_opts(x, y, game.pitch, opts)
    })
}

/// No Pitch Limit: the turn `Entity.turn` makes (0.15° a unit), the pitch left unclamped.
pub(in crate::game) fn unlimited_turn(game: &mut Game<'_>, x: f64, y: f64) -> bool {
    use ::mors::core::modules::no_pitch_limit as npl;
    let on = runtime::try_with(|rt| rt.registry.is_on(npl::ID) && !rt.registry.panicked()) == Some(true);
    if !on || !game.playing() || game.player.is_none() || game.riding.is_some() {
        return false;
    }
    game.yaw += (x * 0.15) as f32;
    game.pitch = (game.pitch + (y * 0.15) as f32).clamp(-270.0, 270.0);
    true
}

/// The camera of this frame: the flying one, moved by the keys held since the last frame; or
/// the head turned from the body (circling the player in third person).
pub(in crate::game) fn pose(game: &Game<'_>, position: &mut [f64; 3], yaw: &mut f32, pitch: &mut f32) {
    let playing = game.playing() && game.focused;
    // Behind a screen or with the window away, the keys are not the camera's.
    let input = if playing {
        let held = |a: Action| f32::from(u8::from(game.keys.held(a)));
        freecam::Input {
            forward: held(Action::Forward) - held(Action::Back),
            strafe: held(Action::Left) - held(Action::Right),
            up: held(Action::Jump) - held(Action::Sneak),
            fast: game.keys.held(Action::Sprint),
        }
    } else {
        freecam::Input::default()
    };
    let eye = game.view.eye;
    runtime::with(|rt| {
        let r = &rt.registry;
        let (speed, vspeed, fast) =
            (r.float(freecam::ID, "speed"), r.float(freecam::ID, "vspeed"), r.float(freecam::ID, "fast"));
        let look_on = playing && r.is_on(free_look::ID);
        let back = r.choice(free_look::ID, "back");
        let f = &mut rt.modules.freecam;
        if f.cam.is_some() {
            let seconds = f.frame();
            if let Some(cam) = f.cam.as_mut() {
                cam.step(input, speed, vspeed, fast, seconds);
                *position = cam.position;
                *yaw = cam.yaw;
                *pitch = cam.pitch;
            }
            return;
        }
        let look = &mut rt.modules.free_look;
        look.held = look_on;
        look.frame(back);
        if look.turned() {
            let (p, y, x) = free_look::posed(eye, *position, *yaw, *pitch, look);
            *position = p;
            *yaw = y;
            *pitch = x;
        }
        // Auto Run: smooth vertical eye interpolation while climbing a 1-block ledge.
        if r.is_on(::mors::core::modules::auto_run::ID) && r.bool(::mors::core::modules::auto_run::ID, "smooth_climb") {
            let auto_jump = game.player.as_ref().is_some_and(|p| p.auto_jump_time > 0 || p.was_auto_jump);
            let smooth_y = rt.modules.auto_run.climb_frame(eye[1], auto_jump);
            position[1] += smooth_y - eye[1];
        }
        // Silent Sneak: visual crouch in 1st-person so user clearly sees server crouch is active.
        if r.is_on(::mors::core::modules::silent_sneak::ID)
            && r.bool(::mors::core::modules::silent_sneak::ID, "visual_crouch")
            && rt.modules.silent_sneak.visual_active
            && game.camera_type == CameraType::FirstPerson
            && game.player.as_ref().is_some_and(|p| p.pose != horizon_client::pose::Pose::Crouching)
        {
            position[1] -= 0.35;
        }
    });
}

/// Attack, use and pick block while the camera flies: with Interact they go on (the player
/// faces what the camera looks at); on Use, Seed ESP's Freecam peek may preview chest loot.
pub(in crate::game) fn interaction(
    game: &mut Game<'_>,
    key: mod_api::InteractionKey,
    swing_hand: &mut bool,
    canceled: &mut bool,
) {
    if !flying() {
        return;
    }
    if key == mod_api::InteractionKey::Use && crate::game::remote::mors_seed_esp::freecam_peek(game) {
        *canceled = true;
        *swing_hand = false;
        return;
    }
    if !runtime::with(|rt| rt.registry.bool(freecam::ID, "interact")) {
        *canceled = true;
        *swing_hand = false;
    }
}

/// A teleport from the server (for Freecam's Leave on).
pub(in crate::game) fn packet(packet: &horizon_protocol::packets::play::Clientbound) {
    if matches!(packet, horizon_protocol::packets::play::Clientbound::PlayerPosition(_)) {
        runtime::with(|rt| {
            if rt.modules.freecam.cam.is_some() {
                rt.modules.freecam.teleported = true;
            }
        });
    }
}

/// The wheel while the camera flies sets its speed (up faster), not the hotbar slot.
pub(in crate::game) fn wheel(scroll: [f64; 2], canceled: &mut bool) {
    let steps = scroll[1];
    if steps == 0.0 {
        return;
    }
    if !flying() {
        zoom_wheel(steps, canceled);
        return;
    }
    runtime::with(|rt| {
        let r = &mut rt.registry;
        if !r.bool(freecam::ID, "wheel") {
            return;
        }
        *canceled = true;
        let speed = (freecam::wheel(r.float(freecam::ID, "speed"), steps) * 2.0).round() / 2.0;
        if let Some(i) = r.index(freecam::ID)
            && let Some(j) = r.info(i).index_of("speed")
        {
            let _ = r.set_value(i, j, Value::Float(speed));
            r.notify(
                NoticeKind::Info,
                ::mors::core::lang::trf("Freecam speed {speed}", &[("speed", &format!("{speed:.1}"))]),
            );
        }
    });
}

/// The player's movement keys: none while the camera flies (the keys move the camera); a player
/// who sneaked before stays sneaking with Keep sneaking.
pub(in crate::game) fn keys(keys: &mut horizon_client::sprint::Keys) -> bool {
    let Some(sneak) = runtime::with(|rt| {
        rt.modules
            .freecam
            .cam
            .is_some()
            .then(|| rt.modules.freecam.sneaking && rt.registry.bool(freecam::ID, "keep_sneak"))
    }) else {
        return false;
    };
    keys.forward = false;
    keys.backward = false;
    keys.left = false;
    keys.right = false;
    keys.jump = false;
    keys.shift = sneak;
    keys.sprint = false;
    keys.analog = Some([0.0, 0.0]);
    true
}

/// The wheel while Zoom is on: the factor, up closer.
fn zoom_wheel(steps: f64, canceled: &mut bool) {
    use ::mors::core::modules::zoom;
    runtime::with(|rt| {
        let r = &mut rt.registry;
        if !r.is_on(zoom::ID) || !r.bool(zoom::ID, "wheel") {
            return;
        }
        *canceled = true;
        let factor = (r.float(zoom::ID, "factor") + steps * 0.5).clamp(1.5, 10.0);
        if let Some(i) = r.index(zoom::ID)
            && let Some(j) = r.info(i).index_of("factor")
        {
            let _ = r.set_value(i, j, Value::Float(factor));
        }
    });
}

thread_local! {
    /// Smooth Camera turned the cinematic camera on; Auto F5 switched the view from this one.
    static VIEW_STATE: std::cell::Cell<(bool, Option<CameraType>)> = const { std::cell::Cell::new((false, None)) };
}

/// Smooth Camera (the cinematic camera while on) and Auto F5 (third person while gliding or
/// riding, the view before it given back after).
fn smooth_and_f5(game: &mut Game<'_>) {
    use ::mors::core::modules::{auto_f5, smooth_camera};
    let (smooth, f5, elytra, riding, front) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(smooth_camera::ID),
            r.is_on(auto_f5::ID),
            r.bool(auto_f5::ID, "elytra"),
            r.bool(auto_f5::ID, "riding"),
            r.choice(auto_f5::ID, "view") == "front",
        )
    });
    let (mut smoothed, mut switched) = VIEW_STATE.get();
    if smooth != smoothed {
        game.smooth_camera = smooth;
        smoothed = smooth;
    }
    let want = f5 && game.player.as_ref().is_some_and(|p| (elytra && p.fall_flying) || (riding && p.is_passenger));
    match (want, switched) {
        (true, None) => {
            switched = Some(game.camera_type());
            game.set_camera_type(if front { CameraType::ThirdPersonFront } else { CameraType::ThirdPersonBack });
        }
        (false, Some(before)) => {
            game.set_camera_type(before);
            switched = None;
        }
        _ => {}
    }
    VIEW_STATE.set((smoothed, switched));
}
