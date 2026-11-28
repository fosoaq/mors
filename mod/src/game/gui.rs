// The click GUI, the game side: Mors' own screen (`mod_screen_open`), drawn from the core's list of
// draws, its input passed to the core, the game's menu blur behind it. Added as `game::mors_gui`.
use crate::game::Game;
use ::mors::core::gui::{Draw, Outcome};
use ::mors::core::modules::{click_gui, hud};
use ::mors::core::runtime;
use horizon_client::hud::HudBatch;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn places_file(game: &Game<'_>) -> std::path::PathBuf {
    game.native_data_dir(::mors::ID).join("gui.txt")
}

/// Whether the open screen is the menu.
pub(in crate::game) fn ours(game: &Game<'_>) -> bool {
    game.mod_screen() == Some(::mors::ID)
}

/// Each tick: the bind turned the module on: the menu opens and the module goes off again; the
/// panels' places are saved once the menu is closed.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let asked = runtime::with(|rt| {
        let r = &mut rt.registry;
        let on = r.is_on(click_gui::ID);
        if on && let Some(i) = r.index(click_gui::ID) {
            r.set_on(i, false);
        }
        on
    });
    if asked && !ours(game) && game.player.is_some() {
        let places = std::fs::read_to_string(places_file(game)).ok();
        runtime::with(|rt| {
            if let Some(text) = places {
                rt.modules.gui.load(&text);
            }
            rt.modules.gui.opened_now();
        });
        game.mod_screen_open(::mors::ID);
    }
    if !ours(game) {
        let text = runtime::with(|rt| std::mem::take(&mut rt.modules.gui.moved).then(|| rt.modules.gui.save()));
        if let Some(text) = text {
            let path = places_file(game);
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, text);
        }
    }
}

/// Each frame: the menu's bind pressed again closes it.
pub(in crate::game) fn frame(game: &mut Game<'_>) {
    if runtime::with(|rt| std::mem::take(&mut rt.modules.gui.close_asked)) && ours(game) {
        game.mod_screen_close(::mors::ID);
    }
}

/// A rectangle with rounded corners: a cross of rects and four quarter discs (no overlap, so
/// translucent colours stay even). Drawn `k` times larger and scaled back (k = the GUI scale): the
/// game snaps arc radii to whole GUI pixels and cuts arcs by GUI length, which at a radius of 3
/// is a staircase; at the screen's own pixels the curve is smooth.
fn rounded(game: &Game<'_>, batch: &mut HudBatch, [x, y, w, h]: [f32; 4], radius: f32, color: u32) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 0.5 {
        game.native_fill(batch, [x, y, w, h], color);
        return;
    }
    let k = batch.scale.max(1.0);
    let start = batch.vertices.len();
    let [x, y, w, h, r] = [x, y, w, h, r].map(|v| v * k);
    game.native_fill(batch, [x + r, y, w - 2.0 * r, h], color);
    game.native_fill(batch, [x, y + r, r, h - 2.0 * r], color);
    game.native_fill(batch, [x + w - r, y + r, r, h - 2.0 * r], color);
    let atlas = &game.gui.atlas;
    // The batch's own colours are ABGR (`hud::rgba`), unlike `native_fill`'s ARGB.
    let [a, red, green, blue] = color.to_be_bytes();
    let abgr = horizon_client::hud::rgba(red, green, blue, a);
    // Radians from up, clockwise.
    batch.fill_arc(atlas, [x + r, y + r], [0.0, r], [3.0 * FRAC_PI_2, TAU], abgr);
    batch.fill_arc(atlas, [x + w - r, y + r], [0.0, r], [0.0, FRAC_PI_2], abgr);
    batch.fill_arc(atlas, [x + w - r, y + h - r], [0.0, r], [FRAC_PI_2, PI], abgr);
    batch.fill_arc(atlas, [x + r, y + h - r], [0.0, r], [PI, 3.0 * FRAC_PI_2], abgr);
    batch.scale_since(start, 0.0, 0.0, 1.0 / k, 1.0 / k);
}

/// The screen has drawn itself: the menu over it.
pub(in crate::game) fn render(game: &Game<'_>, batch: &mut HudBatch, screen: &mod_api::ScreenView<'_>) {
    if !ours(game) {
        return;
    }
    let size = [batch.width, batch.height];
    let draws = {
        let measure = |s: &str| game.native_text_width(batch, s);
        runtime::with(|rt| {
            let accent = rt.registry.color(hud::ID, "accent");
            let (registry, gui) = (&rt.registry, &mut rt.modules.gui);
            gui.frame(registry, size, screen.mouse, accent, now_ms(), &measure)
        })
    };
    let mut clip: Option<(usize, [f32; 4])> = None;
    for d in draws {
        match d {
            Draw::Rect { r, radius, color } => rounded(game, batch, r, radius, color),
            Draw::Text { at, text, color } => game.native_text(batch, &text, at, color, false),
            Draw::Clip(r) => clip = Some((batch.vertices.len(), r)),
            Draw::Unclip => {
                if let Some((start, [x, y, w, h])) = clip.take() {
                    batch.clip_since(start, x, y, x + w, y + h);
                }
            }
        }
    }
}

fn act(game: &Game<'_>, canceled: &mut bool, f: impl FnOnce(&mut ::mors::core::Registry, &mut ::mors::core::gui::ClickGui) -> Outcome) {
    if !ours(game) {
        return;
    }
    let out = runtime::with(|rt| f(&mut rt.registry, &mut rt.modules.gui));
    // Closing (Esc) is left to the game: not cancelled, its Esc closes the screen.
    if out.used && !out.close {
        *canceled = true;
    }
}

pub(in crate::game) fn pressed(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, canceled: &mut bool) {
    act(game, canceled, |r, g| g.press(r, screen.mouse, button.clamp(0, 255) as u8));
}

pub(in crate::game) fn released(game: &Game<'_>, canceled: &mut bool) {
    act(game, canceled, |_, g| g.release());
}

pub(in crate::game) fn dragged(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, canceled: &mut bool) {
    act(game, canceled, |r, g| g.drag(r, screen.mouse));
}

pub(in crate::game) fn scrolled(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, scroll: [f64; 2], canceled: &mut bool) {
    act(game, canceled, |r, g| g.scroll(r, screen.mouse, scroll[1] as f32));
}

pub(in crate::game) fn key(game: &Game<'_>, key: &str, repeat: bool, canceled: &mut bool) {
    // Held Backspace repeats; other keys act once.
    if repeat && key != "key.keyboard.backspace" {
        if ours(game) {
            *canceled = true;
        }
        return;
    }
    act(game, canceled, |r, g| g.key(r, key));
}

pub(in crate::game) fn typed(game: &Game<'_>, c: char, canceled: &mut bool) {
    act(game, canceled, |_, g| g.char(c));
}

/// The game's menu blur behind the menu, when the module asks for it.
pub(in crate::game) fn blur(game: &Game<'_>, radius: &mut Option<f32>) {
    if !ours(game) {
        return;
    }
    let ask = runtime::with(|rt| rt.registry.bool(click_gui::ID, "blur").then(|| rt.registry.float(click_gui::ID, "blur_radius") as f32));
    if let Some(r) = ask {
        *radius = Some(r.clamp(1.0, 64.0));
    }
}
