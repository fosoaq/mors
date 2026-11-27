// Camera modules, the game side: Freecam, Free Look. Added as `game::mors_camera`. They move only
// this client's picture: the player's position, yaw and pitch, which the server sees, stay.
use crate::game::{Game, Screen};
use ::mors::core::modules::{free_look, freecam};
use ::mors::core::runtime;
use ::mors::core::{NoticeKind, Value};
use horizon_client::actions::Action;
use horizon_client::camera::CameraType;
use std::sync::Mutex;

/// The camera type the player had before the camera flew: it comes back after.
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

/// Each frame, before the game's: the flight starts when Freecam goes on and ends when it goes
/// off, the player dies, leaves the world or changes dimension.
pub(in crate::game) fn frame(game: &mut Game<'_>) {
    let (on, cam, dimension) = runtime::with(|rt| {
        let f = &rt.modules.freecam;
        (rt.registry.is_on(freecam::ID), f.cam.is_some(), f.dimension.clone())
    });
    let here = game.dim.id();
    if cam {
        let gone = !on || game.player.is_none() || game.screen == Screen::Dead || dimension != here;
        if gone {
            stop(game);
            if on {
                turn_off(freecam::ID);
            }
        }
    } else if on {
        if game.player.is_none() || game.screen == Screen::Dead {
            turn_off(freecam::ID);
        } else {
            start(game);
        }
    }
}

/// The camera flies from the eye, the way the player looks; the player is seen from outside.
fn start(game: &mut Game<'_>) {
    let cam = freecam::Cam::new(game.view.eye, game.yaw, game.pitch);
    let here = game.dim.id();
    runtime::with(|rt| rt.modules.freecam.start(cam, here));
    *CAMERA.lock().unwrap_or_else(|e| e.into_inner()) = Some(game.camera_type);
    game.apply_camera_type(CameraType::ThirdPersonBack);
}

/// The camera comes back to the player, as it was.
fn stop(game: &mut Game<'_>) {
    if !runtime::with(|rt| rt.modules.freecam.stop()) {
        return;
    }
    if let Some(camera) = CAMERA.lock().unwrap_or_else(|e| e.into_inner()).take() {
        game.apply_camera_type(camera);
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
        let limit: f32 = rt.registry.choice(free_look::ID, "limit").parse().unwrap_or(135.0);
        let look = &mut rt.modules.free_look;
        look.held = on;
        look.turn(x, y, game.pitch, limit)
    })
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
        let (speed, fast) = (r.float(freecam::ID, "speed"), r.float(freecam::ID, "fast"));
        let look_on = playing && r.is_on(free_look::ID);
        let back = r.choice(free_look::ID, "back");
        let f = &mut rt.modules.freecam;
        if f.cam.is_some() {
            let seconds = f.frame();
            if let Some(cam) = f.cam.as_mut() {
                cam.step(input, speed, fast, seconds);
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
    });
}

/// Attack, use and pick block: none while the camera flies (the player would hit what they
/// face, not what the camera sees).
pub(in crate::game) fn interaction(swing_hand: &mut bool, canceled: &mut bool) {
    if flying() {
        *canceled = true;
        *swing_hand = false;
    }
}

/// The wheel while the camera flies sets its speed (up faster), not the hotbar slot.
pub(in crate::game) fn wheel(scroll: [f64; 2], canceled: &mut bool) {
    let steps = scroll[1];
    if steps == 0.0 || !flying() {
        return;
    }
    runtime::with(|rt| {
        let r = &mut rt.registry;
        if !r.bool(freecam::ID, "wheel") {
            return;
        }
        *canceled = true;
        let speed = freecam::wheel(r.float(freecam::ID, "speed"), steps);
        if let Some(i) = r.index(freecam::ID)
            && let Some(j) = r.info(i).index_of("speed")
        {
            let _ = r.set_value(i, j, Value::Float((speed * 2.0).round() / 2.0));
            r.notify(NoticeKind::Info, format!("Freecam speed {speed:.1}"));
        }
    });
}

/// The player's movement keys: none while the camera flies (the keys move the camera).
pub(in crate::game) fn keys(keys: &mut horizon_client::sprint::Keys) -> bool {
    if !flying() {
        return false;
    }
    keys.forward = false;
    keys.backward = false;
    keys.left = false;
    keys.right = false;
    keys.jump = false;
    keys.shift = false;
    keys.sprint = false;
    keys.analog = Some([0.0, 0.0]);
    true
}
