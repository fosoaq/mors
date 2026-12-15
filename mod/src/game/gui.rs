// The click GUI and the HUD, the game side: Mors' own screen (`mod_screen_open`) showing the menu or
// the HUD editor, drawn from the core's lists of draws, its input passed to the core, the game's
// menu blur behind the menu; the HUD's components drawn while playing. Added as `game::mors_gui`.
use crate::game::Game;
use ::mors::core::gui::{Draw, Outcome};
use ::mors::core::modules::{click_gui, hud};
use ::mors::core::runtime;
use horizon_client::hud::HudBatch;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub(in crate::game) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub(in crate::game) fn data_file(game: &Game<'_>, name: &str) -> std::path::PathBuf {
    game.native_data_dir(::mors::ID).join(name)
}

pub(in crate::game) fn write(game: &Game<'_>, name: &str, text: &str) {
    let path = data_file(game, name);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &path)).is_err() {
        log::warn!("Mors: {} not saved", path.display());
    }
}

/// Whether the open screen is Mors'.
pub(in crate::game) fn ours(game: &Game<'_>) -> bool {
    game.mod_screen() == Some(::mors::ID)
}

/// The menu (or the HUD editor) set up to show: its places read, the HUD's layout loaded.
pub(in crate::game) fn prepare(game: &Game<'_>, editing: bool) {
    let places = std::fs::read_to_string(data_file(game, "gui.txt")).ok();
    crate::game::mors_hud::ensure_layout(game);
    runtime::with(|rt| {
        rt.modules.hud_editor.reset();
        if let Some(text) = places {
            rt.modules.gui.load(&text);
        }
        rt.modules.gui.opened_now();
        rt.modules.gui.editing = editing;
    });
}

fn open(game: &mut Game<'_>, editing: bool) {
    prepare(game, editing);
    game.mod_screen_open(::mors::ID);
}

/// The menu hosted by the title screen (the game opens no mod screen over the title).
pub(in crate::game) fn title_overlay(game: &Game<'_>) -> bool {
    game.title.is_some() && game.mod_screen().is_none() && runtime::try_with(|rt| rt.modules.title.overlay.is_some()) == Some(true)
}

/// Whether one of the list sheets is open over the title.
pub(in crate::game) fn sheet_open(game: &Game<'_>) -> bool {
    title_overlay(game) && runtime::try_with(|rt| rt.modules.sheet.is_some()) == Some(true)
}

/// The title's menu closed: its places saved.
pub(in crate::game) fn close_overlay(game: &Game<'_>) {
    close_title_overlay(game);
}

fn close_title_overlay(game: &Game<'_>) {
    let text = runtime::with(|rt| {
        rt.modules.title.overlay = None;
        rt.modules.sheet = None;
        rt.modules.gui.editing = false;
        std::mem::take(&mut rt.modules.gui.moved).then(|| rt.modules.gui.save())
    });
    if let Some(text) = text {
        write(game, "gui.txt", &text);
    }
}

/// Whether the menu takes input now: on Mors' own screen or over the title.
fn active(game: &Game<'_>) -> bool {
    ours(game) || title_overlay(game)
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
        open(game, false);
    }
    if !ours(game) {
        let text = runtime::with(|rt| std::mem::take(&mut rt.modules.gui.moved).then(|| rt.modules.gui.save()));
        if let Some(text) = text {
            write(game, "gui.txt", &text);
        }
    }
}

/// Each frame: the menu's bind pressed again closes it; `.hud` opens the editor once the chat has
/// gone; the HUD's layout saved after an edit.
pub(in crate::game) fn frame(game: &mut Game<'_>) {
    if runtime::with(|rt| std::mem::take(&mut rt.modules.gui.close_asked)) && ours(game) {
        game.mod_screen_close(::mors::ID);
    }
    if runtime::with(|rt| rt.modules.open_editor) && game.playing() {
        runtime::with(|rt| rt.modules.open_editor = false);
        open(game, true);
    }
    crate::game::mors_hud::save(game);
}

/// `.hud`: the editor, once the chat screen it was typed in has closed.
pub(in crate::game) fn ask_editor() {
    runtime::with(|rt| rt.modules.open_editor = true);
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

/// An item's icon, `scale` times its 16 GUI pixels.
fn item(game: &Game<'_>, batch: &mut HudBatch, stack: &horizon_client::items::ItemStack, at: [f32; 2], scale: f32) {
    let start = batch.vertices.len();
    game.draw_item(batch, stack, at[0], at[1]);
    if (scale - 1.0).abs() > f32::EPSILON {
        batch.scale_since(start, at[0], at[1], scale, scale);
    }
}

/// The sizes Onest comes in (`assets/mors/font/onest_*.json`), in screen pixels: at one of them
/// a glyph's pixels are the screen's own, so text is as sharp as it can be at any GUI scale.
const FACES: std::ops::RangeInclusive<u32> = 10..=40;

/// `text` in Onest's face for `px` screen pixels, and the face's size.
fn face(text: &str, px: f32, weight: ::mors::core::kit::Weight) -> (horizon_client::text::Text, f32) {
    use horizon_client::text::{Style, Text};
    let px = (px.round().max(1.0) as u32).clamp(*FACES.start(), *FACES.end());
    let kind = match weight {
        ::mors::core::kit::Weight::Medium => "medium",
        ::mors::core::kit::Weight::Bold => "bold",
    };
    (Text::styled(text, Style { font: Some(format!("mors:onest_{kind}_{px}")), ..Style::default() }), px as f32)
}

/// A line of Onest, `size` GUI pixels high, from its line's top left.
#[allow(clippy::too_many_arguments)]
fn onest(game: &Game<'_>, batch: &mut HudBatch, text: &str, at: [f32; 2], size: f32, weight: ::mors::core::kit::Weight, color: u32, shadow: bool) {
    if color >> 24 == 0 || text.is_empty() {
        return;
    }
    let scale = batch.scale.max(1.0);
    let (t, px) = face(text, size * scale, weight);
    let [a, r, g, b] = color.to_be_bytes();
    // On the screen's own pixels, or the glyphs blur.
    let [x, y] = at.map(|v| (v * scale).round() / scale);
    let start = batch.vertices.len();
    // The game puts a line's baseline 7 pixels under its top; Onest's is 0.97 of its size under its.
    batch.text_styled(&game.gui.atlas, &t, x, y, horizon_client::hud::rgba(r, g, b, a), shadow);
    let k = size / px;
    batch.scale_since(start, x, y, k, k);
    batch.translate_since(start, 0.0, ((size * 0.97 - 7.0 * k) * scale).round() / scale);
}

/// Lays a screen out in the kit's design pixels (`f` gets the outside of the frame) and draws it.
pub(in crate::game) fn with_kit(game: &Game<'_>, batch: &mut HudBatch, mouse: [f32; 2], f: impl FnOnce(&::mors::core::kit::Ctx<'_>, f32) -> Vec<Draw>) {
    use ::mors::core::kit::{Ctx, Font};
    let scale = batch.scale.max(1.0);
    let fit = kit_fit([batch.width, batch.height], scale);
    KIT_K.set(fit.k);
    let width = |text: &str, font: Font| {
        let size = f32::from(font.size);
        let (t, px) = face(text, size * fit.k * scale, font.weight);
        game.gui.atlas.font.width_text(&t) * size / px
    };
    let accent = runtime::with(|rt| ::mors::core::kit::argb(rt.registry.color(hud::ID, "accent"))) | 0xFF00_0000;
    let cx = Ctx { size: fit.size, mouse: mouse.map(|v| v / fit.k), now_ms: now_ms(), accent, width: &width };
    let draws = f(&cx, 1.0 / fit.k);
    draw_all(game, batch, draws.into_iter().map(|d| d.scaled(fit.k)).collect());
}

thread_local! {
    /// GUI pixels in a design pixel at the last frame drawn, for the input hooks.
    static KIT_K: std::cell::Cell<f32> = const { std::cell::Cell::new(0.25) };
}

/// GUI pixels in one design pixel, as last drawn.
pub(in crate::game) fn kit_k() -> f32 {
    KIT_K.get()
}

/// How design pixels lie on this screen, by the player's size setting.
pub(in crate::game) fn kit_fit(gui: [f32; 2], scale: f32) -> ::mors::core::kit::Fit {
    let percent = runtime::with(|rt| {
        let r = &rt.registry;
        r.index(click_gui::ID).and_then(|i| r.info(i).index_of("size")).map_or(100.0, |_| r.float(click_gui::ID, "size") as f32)
    });
    ::mors::core::kit::fit(gui, scale, if percent > 0.0 { percent } else { 100.0 })
}

/// The core's draws, in order.
pub(in crate::game) fn draw_all(game: &Game<'_>, batch: &mut HudBatch, draws: Vec<Draw>) {
    let mut clip: Option<(usize, [f32; 4])> = None;
    for d in draws {
        match d {
            Draw::Rect { r, radius, color } => rounded(game, batch, r, radius, color),
            Draw::Text { at, text, color } => game.native_text(batch, &text, at, color, false),
            Draw::Label { at, text, color, scale, shadow } => {
                let start = batch.vertices.len();
                game.native_text(batch, &text, at, color, shadow);
                if (scale - 1.0).abs() > f32::EPSILON {
                    batch.scale_since(start, at[0], at[1], scale, scale);
                }
            }
            Draw::Type { at, text, size, weight, color, shadow } => onest(game, batch, &text, at, size, weight, color, shadow),
            Draw::Icon { name, at: [x, y], size, color } => {
                let quad = [[x, y], [x + size, y], [x + size, y + size], [x, y + size]];
                picture(&game.gui.atlas, batch, &format!("mors:gui/icon/{name}"), quad, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], color);
            }
            Draw::Item { at, slot, scale } => {
                if let Some(stack) = game.stack_in(slot) {
                    item(game, batch, stack, at, scale);
                }
            }
            Draw::Stack { id, at, size } => item(game, batch, &horizon_client::items::ItemStack::new(&id, 1), at, size / 16.0),
            // Drawn by the windows that show players (`mors_sheets`).
            Draw::Head { .. } | Draw::Skin { .. } => {}
            Draw::Picture { name, quad, uv, tint } => picture(&game.gui.atlas, batch, name, quad, uv, tint),
            Draw::Triangle { points, colors } => {
                let abgr = colors.map(|c| {
                    let [a, red, green, blue] = c.to_be_bytes();
                    horizon_client::hud::rgba(red, green, blue, a)
                });
                // `fill_triangle` writes a, b, c, a, c, c in one colour; each corner gets its own.
                let start = batch.vertices.len();
                batch.fill_triangle(&game.gui.atlas, points, abgr[0]);
                for (v, c) in batch.vertices[start..].iter_mut().zip([abgr[0], abgr[1], abgr[2], abgr[0], abgr[2], abgr[2]]) {
                    v.color = c;
                }
            }
            Draw::Clip(r) => clip = Some((batch.vertices.len(), r)),
            Draw::Unclip => {
                if let Some((start, [x, y, w, h])) = clip.take() {
                    batch.clip_since(start, x, y, x + w, y + h);
                }
            }
        }
    }
}

/// Part of a picture on a quad. `HudBatch::picture` draws a whole one in a rect and binds its
/// texture to that run; an empty rect of it starts the run, and the quad joins the same run.
pub(in crate::game) fn picture(atlas: &horizon_client::hud::HudAtlas, batch: &mut HudBatch, name: &str, quad: [[f32; 2]; 4], uv: [[f32; 2]; 4], tint: u32) {
    let [a, red, green, blue] = tint.to_be_bytes();
    let abgr = horizon_client::hud::rgba(red, green, blue, a);
    let start = batch.vertices.len();
    batch.picture(atlas, name, 0.0, 0.0, 0.0, 0.0, abgr);
    if batch.vertices.len() == start {
        return;
    }
    let Some(&(_, blend)) = batch.blends.last() else { return };
    let at = batch.vertices.len();
    batch.quad(quad, uv, abgr);
    batch.blend_since(at, blend);
}

/// The screen has drawn itself: the menu or the HUD editor over it.
pub(in crate::game) fn render(game: &Game<'_>, batch: &mut HudBatch, screen: &mod_api::ScreenView<'_>) {
    crate::game::remote::mors_inventory::scroller_hover(game, batch, screen.mouse);
    if crate::game::mors_title::on_title(screen.id) {
        crate::game::mors_title::render(game, batch, screen);
        return;
    }
    if !ours(game) {
        return;
    }
    menu(game, batch, screen.mouse);
}

/// The menu, or the HUD editor, over whatever was drawn.
pub(in crate::game) fn menu(game: &Game<'_>, batch: &mut HudBatch, mouse: [f32; 2]) {
    let size = [batch.width, batch.height];
    SIZE.set(size);
    if runtime::with(|rt| rt.modules.sheet.is_some()) {
        let measure = |s: &str| game.native_text_width(batch, s);
        let draws = runtime::with(|rt| {
            let accent = rt.registry.color(hud::ID, "accent").rotate_right(8) | 0xFF00_0000;
            rt.modules.sheet.as_mut().map(|s| s.frame(size, mouse, accent, &measure)).unwrap_or_default()
        });
        draw_all(game, batch, draws);
        return;
    }
    let editing = runtime::with(|rt| rt.modules.gui.editing);
    let draws = if editing {
        let drawn = components(game, batch);
        let measure = |s: &str| game.native_text_width(batch, s);
        runtime::with(|rt| {
            let accent = rt.registry.color(hud::ID, "accent");
            let layout = rt.modules.hud_layout.clone().unwrap_or_default();
            rt.modules.hud_editor.frame(&layout, drawn, size, mouse, accent, &measure)
        })
    } else {
        let measure = |s: &str| game.native_text_width(batch, s);
        runtime::with(|rt| {
            let accent = rt.registry.color(hud::ID, "accent");
            let (registry, gui) = (&rt.registry, &mut rt.modules.gui);
            gui.frame(registry, size, mouse, accent, now_ms(), &measure)
        })
    };
    draw_all(game, batch, draws);
}

fn act(game: &Game<'_>, canceled: &mut bool, f: impl FnOnce(&mut runtime::Runtime) -> Outcome) {
    if !active(game) {
        return;
    }
    let out = runtime::with(f);
    if title_overlay(game) {
        // Over the title everything is the menu's; Esc (or the menu's bind) closes it.
        *canceled = true;
        if out.close || runtime::with(|rt| std::mem::take(&mut rt.modules.gui.close_asked)) {
            close_title_overlay(game);
        }
        return;
    }
    // Closing (Esc) is left to the game: not cancelled, its Esc closes the screen.
    if out.used && !out.close {
        *canceled = true;
    }
}

thread_local! {
    /// The GUI's size at the last frame drawn, for the input hooks (which get no batch).
    static SIZE: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([0.0, 0.0]) };
}

fn size(_game: &Game<'_>) -> [f32; 2] {
    SIZE.get()
}

pub(in crate::game) fn pressed(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, canceled: &mut bool) {
    if crate::game::mors_title::on_title(screen.id) && !title_overlay(game) {
        crate::game::mors_title::pressed(game, screen, button, canceled);
        return;
    }
    if sheet_open(game) {
        *canceled = true;
        if button == 0 {
            let act = runtime::with(|rt| rt.modules.sheet.as_mut().map(|s| s.press(screen.mouse)));
            if let Some(act) = act {
                crate::game::mors_sheets::act(game, act);
            }
        }
        return;
    }
    crate::game::remote::mors_inventory::middle_click(game, button);
    if button == 0 {
        runtime::with(|rt| rt.modules.item_scroller.press());
        // The slot pressed on is the sweep's first (the game's own shift-click moves it).
        crate::game::remote::mors_inventory::scroller_drag(game, screen.mouse, 0);
    }
    let button = button.clamp(0, 255) as u8;
    let screen_size = size(game);
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            let layout = rt.modules.hud_layout.get_or_insert_with(Layout::default);
            rt.modules.hud_editor.press(layout, screen_size, screen.mouse, button)
        } else {
            rt.modules.gui.press(&mut rt.registry, screen.mouse, button)
        }
    });
}

pub(in crate::game) fn released(game: &Game<'_>, canceled: &mut bool) {
    if sheet_open(game) {
        *canceled = true;
        return;
    }
    runtime::with(|rt| rt.modules.item_scroller.release());
    act(game, canceled, |rt| if rt.modules.gui.editing { rt.modules.hud_editor.release() } else { rt.modules.gui.release() });
}

pub(in crate::game) fn dragged(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, modifiers: u32, canceled: &mut bool) {
    if sheet_open(game) {
        *canceled = true;
        return;
    }
    crate::game::remote::mors_inventory::scroller_drag(game, screen.mouse, modifiers);
    let screen_size = size(game);
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            let layout = rt.modules.hud_layout.get_or_insert_with(Layout::default);
            // Shift (bit 1) drags without snapping.
            rt.modules.hud_editor.drag(layout, screen_size, screen.mouse, modifiers & 1 != 0)
        } else {
            rt.modules.gui.drag(&mut rt.registry, screen.mouse)
        }
    });
}

pub(in crate::game) fn scrolled(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, scroll: [f64; 2], canceled: &mut bool) {
    if sheet_open(game) {
        *canceled = true;
        runtime::with(|rt| rt.modules.sheet.as_mut().map(|s| s.scroll(scroll[1] as f32)));
        return;
    }
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            return Outcome::default();
        }
        rt.modules.gui.scroll(&mut rt.registry, screen.mouse, scroll[1] as f32)
    });
}

pub(in crate::game) fn key(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, key: &str, repeat: bool, canceled: &mut bool) {
    if crate::game::mors_title::is_title(screen.id) && !title_overlay(game) {
        crate::game::mors_title::key(key, canceled);
        return;
    }
    if sheet_open(game) {
        *canceled = true;
        // Proxies are pasted more often than typed.
        if key == "key.keyboard.v" && (game.modifiers.control_key() || game.modifiers.super_key()) {
            let text = game.clipboard.text();
            runtime::with(|rt| rt.modules.sheet.as_mut().map(|s| s.paste(&text)));
            return;
        }
        if !repeat || key == "key.keyboard.backspace" {
            let act = runtime::with(|rt| rt.modules.sheet.as_mut().map(|s| s.key(key)));
            if let Some(act) = act {
                crate::game::mors_sheets::act(game, act);
            }
        }
        return;
    }
    // Held Backspace repeats; other keys act once.
    if repeat && key != "key.keyboard.backspace" {
        if active(game) {
            *canceled = true;
        }
        return;
    }
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            // Esc leaves the editor for the menu; the menu's bind closes both.
            if key == "key.keyboard.escape" {
                rt.modules.gui.editing = false;
                return Outcome { used: true, close: false };
            }
            let bound = rt.registry.index(click_gui::ID).and_then(|c| rt.registry.state(c).bind.key.clone());
            if bound.as_deref() == Some(key) {
                rt.modules.gui.close_asked = true;
            }
            return Outcome { used: true, close: false };
        }
        rt.modules.gui.key(&mut rt.registry, key)
    });
}

pub(in crate::game) fn typed(game: &Game<'_>, c: char, canceled: &mut bool) {
    if sheet_open(game) {
        *canceled = true;
        // A shortcut's letter is no text (Cmd+V would paste and then type a "v"); AltGr is Ctrl+Alt and types.
        if !(game.modifiers.super_key() || game.modifiers.control_key() && !game.modifiers.alt_key()) {
            runtime::with(|rt| rt.modules.sheet.as_mut().map(|s| s.char(c)));
        }
        return;
    }
    act(game, canceled, |rt| if rt.modules.gui.editing { Outcome { used: true, close: false } } else { rt.modules.gui.char(c) });
}

/// The game's menu blur behind the menu (not behind the HUD editor, which shows the game as it is).
pub(in crate::game) fn blur(game: &Game<'_>, radius: &mut Option<f32>) {
    if !ours(game) {
        screens_blur(game, radius);
        return;
    }
    let ask = runtime::with(|rt| {
        (!rt.modules.gui.editing && rt.registry.bool(click_gui::ID, "blur")).then(|| rt.registry.float(click_gui::ID, "blur_radius") as f32)
    });
    if let Some(r) = ask {
        *radius = Some(r.clamp(1.0, 64.0));
    }
}

/// Blur: the game's menu blur behind the other screens it names.
fn screens_blur(game: &Game<'_>, radius: &mut Option<f32>) {
    use ::mors::core::modules::blur as bl;
    if game.player.is_none() || game.title.is_some() || game.screen == crate::game::Screen::Playing {
        return;
    }
    let kind = if matches!(game.screen, crate::game::Screen::Inventory | crate::game::Screen::Creative) || game.station.is_some() || game.container.is_some() {
        bl::Kind::Inventory
    } else if game.screen == crate::game::Screen::Chat {
        bl::Kind::Chat
    } else {
        bl::Kind::Other
    };
    let ask = runtime::try_with(|rt| {
        let r = &rt.registry;
        (r.is_on(bl::ID) && !r.panicked() && r.bool(bl::ID, bl::option(kind))).then(|| r.float(bl::ID, "radius") as f32)
    });
    if let Some(Some(r)) = ask {
        *radius = Some(r.clamp(1.0, 64.0));
    }
}
