// The click GUI and the HUD, the game side: Mors' own screen (`mod_screen_open`) showing the menu or
// the HUD editor, drawn from the core's lists of draws, its input passed to the core, the game's
// menu blur behind the menu; the HUD's components drawn while playing. Added as `game::mors_gui`.
use crate::game::Game;
use ::mors::core::gui::{Draw, Outcome};
use ::mors::core::hud_layout::{Layout, Mode};
use ::mors::core::modules::{click_gui, hud};
use ::mors::core::paint;
use ::mors::core::runtime;
use horizon_client::hud::HudBatch;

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

thread_local! {
    /// The HUD editor was opened by itself (the title's button, `.hud`), not from the menu: closed,
    /// it goes back where it came from.
    static EDITOR_ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A Seed/ESP/Tunnel sub-window was opened from ClickGUI: closing it returns to ClickGUI.
    static SUB_FROM_MENU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What the open window asked for, done by the next frame.
    static ACTS: std::cell::RefCell<Vec<::mors::core::windows::Act>> = const { std::cell::RefCell::new(Vec::new()) };
    static SEED_ACTS: std::cell::RefCell<Vec<::mors::core::seed::SeedAct>> = const { std::cell::RefCell::new(Vec::new()) };
    static ESP_ACTS: std::cell::RefCell<Vec<::mors::core::seed_esp::EspAct>> = const { std::cell::RefCell::new(Vec::new()) };
    static TUNNEL_ACTS: std::cell::RefCell<Vec<::mors::core::modules::stealth_tunnel::TunnelAct>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The menu (or the HUD editor) set up to show: its places read, the HUD's layout loaded.
pub(in crate::game) fn prepare(game: &Game<'_>, editing: bool) {
    let places = std::fs::read_to_string(data_file(game, "gui.txt")).ok();
    let blocks = game.block_names();
    let mut items: Vec<String> = game.res.items().items.keys().map(ToString::to_string).collect();
    items.sort();
    let mut mobs: Vec<String> = game.res.mob_types().keys().cloned().collect();
    mobs.sort();
    let sounds = game.audio.event_names();
    crate::game::mors_hud::ensure_layout();
    EDITOR_ALONE.set(editing);
    let profiles = ::mors::shared().profiles().unwrap_or_default();
    runtime::with(|rt| {
        rt.modules.hud_editor.reset();
        let on = rt.profile().unwrap_or_default().to_owned();
        let gui = &mut rt.modules.gui;
        if let Some(text) = places {
            gui.load(&text);
        }
        gui.known_blocks = blocks;
        gui.known_items = items;
        gui.known_mobs = mobs;
        gui.known_sounds = sounds;
        gui.profiles = profiles.into_iter().map(|p| p.name).collect();
        gui.profile = on;
        gui.opened_now();
        gui.editing = editing;
    });
}

fn open(game: &mut Game<'_>, editing: bool) {
    prepare(game, editing);
    game.mod_screen_open(::mors::ID);
}

/// The menu, the editor or a window hosted by the title screen (the game opens no mod screen
/// over the title).
pub(in crate::game) fn title_overlay(game: &Game<'_>) -> bool {
    game.title.is_some()
        && game.mod_screen().is_none()
        && runtime::try_with(|rt| rt.modules.title.overlay.is_some()) == Some(true)
}

/// Whether the Accounts, Proxies or Profiles window is open.
fn window_open(game: &Game<'_>) -> bool {
    title_overlay(game) && runtime::try_with(|rt| rt.modules.window.is_some()) == Some(true)
}

/// What the title hosted closed: the menu's places saved.
pub(in crate::game) fn close_overlay(game: &Game<'_>) {
    let text = runtime::with(|rt| {
        rt.modules.title.overlay = None;
        rt.modules.window = None;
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
        SUB_FROM_MENU.set(false);
        let text = runtime::with(|rt| {
            rt.modules.seed_window = None;
            rt.modules.seed_esp_picker = None;
            rt.modules.tunnel_picker = None;
            std::mem::take(&mut rt.modules.gui.moved).then(|| rt.modules.gui.save())
        });
        if let Some(text) = text {
            write(game, "gui.txt", &text);
        }
    }
}

/// Each frame, on the title too: the menu's bind pressed again closes it; `.hud` opens the editor
/// once the chat has gone; what windows asked for is done; a profile picked in the menu comes on;
/// the HUD's layout is saved after an edit; a new font goes to the game's own screens.
pub(in crate::game) fn frame(game: &mut Game<'_>) {
    // Under Mors' look and font no text of the game's has a shadow: in its own screens and its HUD alike. The
    // game's own font keeps its shadow: it is drawn for it.
    let plain = runtime::with(|rt| ::mors::game_font(&rt.registry).is_some());
    horizon_client::hud::set_text_shadows(!plain);
    if runtime::with(|rt| std::mem::take(&mut rt.modules.gui.close_asked)) {
        if ours(game) {
            game.mod_screen_close(::mors::ID);
        } else if title_overlay(game) {
            close_overlay(game);
        }
    }
    if let Some((module, setting)) = runtime::with(|rt| rt.modules.gui.action_asked.take()) {
        match (module, setting) {
            ("seed_cracker", "open_gui") => crate::game::remote::mors_seed::ask_window(),
            ("seed_esp" | "hunt", "open_picker") => crate::game::remote::mors_seed_esp::ask_window(),
            ("stealth_tunnel", "browse_waypoints") => crate::game::remote::mors_tunnel::ask_window(),
            _ => {}
        }
    }
    if runtime::with(|rt| rt.modules.open_editor) && game.playing() {
        runtime::with(|rt| rt.modules.open_editor = false);
        open(game, true);
    }
    if crate::game::remote::mors_seed::take_window_ask() && (game.playing() || ours(game)) {
        let from_menu = ours(game);
        SUB_FROM_MENU.set(from_menu);
        runtime::with(|rt| rt.modules.seed_window = Some(::mors::core::seed::SeedWindow::new()));
        if !from_menu {
            open(game, false);
        }
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_esp_picker.is_some()) {
        crate::game::remote::mors_seed_esp::refresh_open_picker_skins(game);
    }
    if crate::game::remote::mors_seed_esp::take_window_ask() && (game.playing() || ours(game)) {
        let from_menu = ours(game);
        SUB_FROM_MENU.set(from_menu);
        crate::game::remote::mors_seed_esp::populate_catalogs(game);
        runtime::with(|rt| rt.modules.seed_esp_picker = Some(::mors::core::seed_esp::SeedEspPicker::new()));
        if !from_menu {
            open(game, false);
        }
    }
    if crate::game::remote::mors_tunnel::take_window_ask() && (game.playing() || ours(game)) {
        let from_menu = ours(game);
        SUB_FROM_MENU.set(from_menu);
        let picker = crate::game::remote::mors_tunnel::build_picker(game);
        runtime::with(|rt| rt.modules.tunnel_picker = Some(picker));
        if !from_menu {
            open(game, false);
        }
    }
    let acts = ACTS.take();
    if !acts.is_empty() {
        crate::game::mors_windows::act(game, acts);
    }
    let seed_acts = SEED_ACTS.take();
    if !seed_acts.is_empty() && crate::game::remote::mors_seed::apply_acts(game, seed_acts) {
        runtime::with(|rt| rt.modules.seed_window = None);
        if ours(game) && !SUB_FROM_MENU.replace(false) {
            game.mod_screen_close(::mors::ID);
        }
    }
    let esp_acts = ESP_ACTS.take();
    if !esp_acts.is_empty() && crate::game::remote::mors_seed_esp::apply_acts(game, esp_acts) {
        runtime::with(|rt| rt.modules.seed_esp_picker = None);
        if ours(game) && !SUB_FROM_MENU.replace(false) {
            game.mod_screen_close(::mors::ID);
        }
    }
    let tunnel_acts = TUNNEL_ACTS.take();
    if !tunnel_acts.is_empty() && crate::game::remote::mors_tunnel::apply_acts(game, tunnel_acts) {
        runtime::with(|rt| rt.modules.tunnel_picker = None);
        if ours(game) && !SUB_FROM_MENU.replace(false) {
            game.mod_screen_close(::mors::ID);
        }
    }
    crate::game::mors_windows::frame();
    if let Some(name) = runtime::with(|rt| rt.modules.gui.profile_asked.take())
        && ::mors::shared().use_profile(&name).is_ok()
    {
        runtime::with(|rt| rt.modules.gui.profile = name);
    }
    crate::game::mors_hud::save();
    font(game);
}

/// The look of the game's own screens changed: the built-in pack goes on anew with a resource reload. The font is
/// no pack: it stands for the game's own right away (a reload makes a new `Font`, so it is set each frame).
fn font(game: &mut Game<'_>) {
    thread_local!(static LAST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) });
    let look = ::mors::look();
    if LAST.replace(Some(look)).is_some_and(|last| last != look) {
        game.pending_pack_reload = true;
    }
    let alias = runtime::with(|rt| ::mors::game_font(&rt.registry));
    game.gui.atlas.font.set_default_alias(alias.as_deref());
}

/// `.hud`: the editor, once the chat screen it was typed in has closed.
pub(in crate::game) fn ask_editor() {
    runtime::with(|rt| rt.modules.open_editor = true);
}

/// Smooth triangles (`paint`) in one colour, each corner's alpha a share of the colour's.
fn smooth(game: &Game<'_>, batch: &mut HudBatch, triangles: &[paint::Triangle], color: u32) {
    let [a, red, green, blue] = color.to_be_bytes();
    if a == 0 {
        return;
    }
    for t in triangles {
        let start = batch.vertices.len();
        batch.fill_triangle(&game.gui.atlas, t.map(|v| v.at), 0);
        // The batch's own colours are ABGR (`hud::rgba`), unlike `native_fill`'s ARGB.
        let [a, b, c] = t.map(|v| horizon_client::hud::rgba(red, green, blue, (f32::from(a) * v.alpha).round() as u8));
        // `fill_triangle` writes a, b, c, a, c, c.
        for (v, color) in batch.vertices[start..].iter_mut().zip([a, b, c, a, c, c]) {
            v.color = color;
        }
    }
}

/// `r` with its sides on whole screen pixels (`px` GUI pixels each), so they stay sharp.
fn on_pixels([x, y, w, h]: [f32; 4], px: f32) -> [f32; 4] {
    let at = |v: f32| (v / px).round() * px;
    let (left, top) = (at(x), at(y));
    [left, top, at(x + w) - left, at(y + h) - top]
}

/// A rectangle with rounded corners, its curves smoothed.
fn rounded(game: &Game<'_>, batch: &mut HudBatch, r: [f32; 4], radius: f32, color: u32) {
    let radius = radius.min(r[2] / 2.0).min(r[3] / 2.0).max(0.0);
    if radius < 0.5 {
        game.native_fill(batch, r, color);
        return;
    }
    let px = 1.0 / batch.scale.max(1.0);
    smooth(game, batch, &paint::fill(&paint::rect(on_pixels(r, px), radius, px), px), color);
}

/// The rim of a rounded rect, `width` thick, inside it.
fn rim(game: &Game<'_>, batch: &mut HudBatch, r: [f32; 4], radius: f32, width: f32, color: u32) {
    let px = 1.0 / batch.scale.max(1.0);
    let r = on_pixels(r, px);
    let width = (width / px).round().max(1.0) * px;
    let radius = radius.min(r[2] / 2.0).min(r[3] / 2.0).max(0.0);
    smooth(game, batch, &paint::stroke(&paint::rect(r, radius, px), width, px), color);
}

/// An item's icon, `scale` times its 16 GUI pixels.
fn item(game: &Game<'_>, batch: &mut HudBatch, stack: &horizon_client::items::ItemStack, at: [f32; 2], scale: f32) {
    let start = batch.vertices.len();
    game.draw_item(batch, stack, at[0], at[1]);
    if (scale - 1.0).abs() > f32::EPSILON {
        batch.scale_since(start, at[0], at[1], scale, scale);
    }
}

/// The sizes the fonts come in (`assets/mors/font/*.json`), in screen pixels: at one of them
/// a glyph's pixels are the screen's own, so text is as sharp as it can be at any GUI scale.
const FACES: std::ops::RangeInclusive<u32> = 10..=56;

/// `text` in the font's face for `px` screen pixels, and the face's size.
fn face(text: &str, px: f32, weight: ::mors::core::kit::Weight) -> (horizon_client::text::Text, f32) {
    use horizon_client::text::{Style, Text};
    let px = (px.round().max(1.0) as u32).clamp(*FACES.start(), *FACES.end());
    let kind = match weight {
        ::mors::core::kit::Weight::Medium => "medium",
        ::mors::core::kit::Weight::Bold => "bold",
    };
    (
        Text::styled(
            text,
            Style { font: Some(format!("mors:{}_{kind}_{px}", ::mors::core::kit::FONT)), ..Style::default() },
        ),
        px as f32,
    )
}

/// How much a face's own pixels are scaled to stand `size` GUI pixels high. A face asked for at
/// its own size is drawn one pixel to one screen pixel: the atlas is sampled to the nearest
/// pixel, so any other factor, however close to one, drops or doubles rows of the letters.
fn face_scale(size: f32, px: f32, scale: f32) -> f32 {
    if (size * scale - px).abs() <= 0.5 { 1.0 / scale } else { size / px }
}

/// A line of it, `size` GUI pixels high, from its line's top left.
#[allow(clippy::too_many_arguments)]
fn type_line(
    game: &Game<'_>,
    batch: &mut HudBatch,
    text: &str,
    at: [f32; 2],
    size: f32,
    weight: ::mors::core::kit::Weight,
    color: u32,
) {
    if color >> 24 == 0 || text.is_empty() {
        return;
    }
    let scale = batch.scale.max(1.0);
    let (t, px) = face(text, size * scale, weight);
    let [a, r, g, b] = color.to_be_bytes();
    // On the screen's own pixels, or the glyphs blur.
    let [x, y] = at.map(|v| (v * scale).round() / scale);
    let start = batch.vertices.len();
    batch.text_styled(&game.gui.atlas, &t, x, y, horizon_client::hud::rgba(r, g, b, a), false);
    let k = face_scale(size, px, scale);
    batch.scale_since(start, x, y, k, k);
    // The game puts a line's baseline 7 pixels under its top; the menus' is 0.97 of the size under.
    batch.translate_since(start, 0.0, ((size * 0.97 - 7.0 * k) * scale).round() / scale);
}

/// Lays a screen out in the kit's design pixels (`f` gets the outside of the frame) and draws it.
pub(in crate::game) fn with_kit(
    game: &Game<'_>,
    batch: &mut HudBatch,
    mouse: [f32; 2],
    f: impl FnOnce(&::mors::core::kit::Ctx<'_>, f32) -> Vec<Draw>,
) {
    with_kit_sized(game, batch, mouse, false, f);
}

/// `with_kit`; `by_gui`: the screen follows the game's GUI scale, as the game's own screens do
/// (the main menu), not the 1080 lines.
pub(in crate::game) fn with_kit_sized(
    game: &Game<'_>,
    batch: &mut HudBatch,
    mouse: [f32; 2],
    by_gui: bool,
    f: impl FnOnce(&::mors::core::kit::Ctx<'_>, f32) -> Vec<Draw>,
) {
    use ::mors::core::kit::{Ctx, Font};
    let scale = batch.scale.max(1.0);
    let fit = kit_fit([batch.width, batch.height], scale, by_gui);
    KIT_K.set(fit.k);
    let width = |text: &str, font: Font| {
        let size = f32::from(font.size);
        let (t, px) = face(text, size * fit.k * scale, font.weight);
        game.gui.atlas.font.width_text(&t) * face_scale(size * fit.k, px, scale) / fit.k
    };
    let accent = runtime::with(|rt| ::mors::core::kit::argb(rt.registry.color(hud::ID, "accent"))) | 0xFF00_0000;
    apply_language();
    let cx = Ctx { size: fit.size, mouse: mouse.map(|v| v / fit.k), now_ms: now_ms(), accent, width: &width };
    let draws = f(&cx, 1.0 / fit.k);
    draw_all(game, batch, draws.into_iter().map(|d| d.scaled(fit.k)).collect());
}

/// The words of Mors' screens: the Language setting, whose Auto follows the game's own language.
pub(in crate::game) fn apply_language() {
    let choice = runtime::with(|rt| {
        let r = &rt.registry;
        let option = r
            .index(click_gui::ID)
            .and_then(|i| r.info(i).index_of("language"))
            .map(|_| r.choice(click_gui::ID, "language"));
        ::mors::core::lang::CHOICES.iter().position(|c| Some(*c) == option).unwrap_or(0)
    });
    ::mors::core::lang::set_russian(::mors::core::lang::resolve(choice, &horizon_client_core::lang::code()));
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
pub(in crate::game) fn kit_fit(gui: [f32; 2], scale: f32, by_gui: bool) -> ::mors::core::kit::Fit {
    let percent = runtime::with(|rt| {
        let r = &rt.registry;
        r.index(click_gui::ID)
            .and_then(|i| r.info(i).index_of("size"))
            .map_or(100.0, |_| r.float(click_gui::ID, "size") as f32)
    });
    let percent = if percent > 0.0 { percent } else { 100.0 };
    if by_gui {
        ::mors::core::kit::fit_by_gui(gui, scale, percent)
    } else {
        ::mors::core::kit::fit(gui, scale, percent)
    }
}

/// The core's draws, in order.
pub(in crate::game) fn draw_all(game: &Game<'_>, batch: &mut HudBatch, draws: Vec<Draw>) {
    let mut clip: Option<(usize, [f32; 4])> = None;
    for d in draws {
        match d {
            Draw::Rect { r, radius, color } => rounded(game, batch, r, radius, color),
            Draw::Outline { r, radius, width, color } => rim(game, batch, r, radius, width, color),
            Draw::Shape { points, color } => {
                let px = 1.0 / batch.scale.max(1.0);
                smooth(game, batch, &paint::fill(&points, px), color);
            }
            Draw::Frost { r, radius, alpha } => {
                // The blur has no clip of its own.
                let [x, y, w, h] = clip.map_or(r, |(_, c)| {
                    let (x, y) = (r[0].max(c[0]), r[1].max(c[1]));
                    [x, y, (r[0] + r[2]).min(c[0] + c[2]) - x, (r[1] + r[3]).min(c[1] + c[3]) - y]
                });
                if w > 0.5 && h > 0.5 && alpha > 0.01 {
                    batch.frost.push(horizon_client::hud::Frost { rect: [x, y, w, h], radius, alpha });
                }
            }
            Draw::Text { at, text, color } => game.native_text(batch, &text, at, color, false),
            Draw::Label { at, text, color, scale, shadow } => {
                let start = batch.vertices.len();
                game.native_text(batch, &text, at, color, shadow);
                if (scale - 1.0).abs() > f32::EPSILON {
                    batch.scale_since(start, at[0], at[1], scale, scale);
                }
            }
            Draw::Type { at, text, size, weight, color } => type_line(game, batch, &text, at, size, weight, color),
            Draw::Icon { name, at: [x, y], size, color } => {
                let quad = [[x, y], [x + size, y], [x + size, y + size], [x, y + size]];
                picture(
                    &game.gui.atlas,
                    batch,
                    &format!("mors:gui/icon/{name}"),
                    quad,
                    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    color,
                );
            }
            Draw::Item { at, slot, scale } => {
                if let Some(stack) = game.stack_in(slot) {
                    item(game, batch, stack, at, scale);
                }
            }
            Draw::Stack { id, at, size } => {
                item(game, batch, &horizon_client::items::ItemStack::new(&id, 1), at, size / 16.0)
            }
            Draw::Head { who, at, size } => crate::game::mors_windows::head(game, batch, &who, at, size),
            Draw::Skin { who, r, yaw, pitch } => crate::game::mors_windows::figure(game, batch, &who, r, yaw, pitch),
            Draw::Picture { name, quad, uv, tint } => picture(&game.gui.atlas, batch, name, quad, uv, tint),
            Draw::Triangle { points, colors } => {
                let abgr = colors.map(|c| {
                    let [a, red, green, blue] = c.to_be_bytes();
                    horizon_client::hud::rgba(red, green, blue, a)
                });
                // `fill_triangle` writes a, b, c, a, c, c in one colour; each corner gets its own.
                let start = batch.vertices.len();
                batch.fill_triangle(&game.gui.atlas, points, abgr[0]);
                for (v, c) in
                    batch.vertices[start..].iter_mut().zip([abgr[0], abgr[1], abgr[2], abgr[0], abgr[2], abgr[2]])
                {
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
pub(in crate::game) fn picture(
    atlas: &horizon_client::hud::HudAtlas,
    batch: &mut HudBatch,
    name: &str,
    quad: [[f32; 2]; 4],
    uv: [[f32; 2]; 4],
    tint: u32,
) {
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

/// The screen has drawn itself: what Mors has over it.
pub(in crate::game) fn render(game: &Game<'_>, batch: &mut HudBatch, screen: &mod_api::ScreenView<'_>) {
    crate::game::remote::mors_inventory::scroller_hover(game, batch, screen.mouse);
    if crate::game::mors_title::on_title(screen.id) {
        crate::game::mors_title::render(game, batch, screen);
    } else if game.title.is_some() {
        if screen.id == SERVERS && !runtime::with(|rt| rt.registry.panicked()) {
            let facts = crate::game::mors_windows::status();
            let mouse = if title_overlay(game) { [-1.0, -1.0] } else { screen.mouse };
            with_kit(game, batch, mouse, |cx, _| runtime::with(|rt| rt.modules.status.frame(cx, &facts)));
        }
        if title_overlay(game) {
            let size = [batch.width, batch.height];
            game.native_fill(batch, [0.0, 0.0, size[0], size[1]], 0xA000_0000);
            menu(game, batch, screen.mouse);
        }
    } else if ours(game) {
        menu(game, batch, screen.mouse);
    } else {
        crate::game::mors_hud::screen(game, batch, screen.mouse);
    }
    crate::game::mors_enchant::draw(game, batch);
}

/// The title's server list.
const SERVERS: &str = "multiplayer";

/// A window, the menu or the HUD editor, over whatever was drawn.
pub(in crate::game) fn menu(game: &Game<'_>, batch: &mut HudBatch, mouse: [f32; 2]) {
    if window_open(game) {
        with_kit(game, batch, mouse, |cx, _| {
            runtime::with(|rt| {
                let Some(w) = rt.modules.window.as_mut() else { return Vec::new() };
                w.set_now(cx.now_ms / 1000);
                w.frame(cx)
            })
        });
    } else if ours(game) && runtime::with(|rt| rt.modules.seed_window.is_some()) {
        with_kit(game, batch, mouse, |cx, _| {
            runtime::with(|rt| {
                let seed = &rt.modules.seed;
                rt.modules.seed_window.as_mut().map(|w| w.frame(cx, seed)).unwrap_or_default()
            })
        });
    } else if ours(game) && runtime::with(|rt| rt.modules.seed_esp_picker.is_some()) {
        with_kit(game, batch, mouse, |cx, _| {
            ::mors::core::seed_esp::state(|st| {
                runtime::with(|rt| rt.modules.seed_esp_picker.as_mut().map(|w| w.frame(cx, st)).unwrap_or_default())
            })
        });
    } else if ours(game) && runtime::with(|rt| rt.modules.tunnel_picker.is_some()) {
        with_kit(game, batch, mouse, |cx, _| {
            runtime::with(|rt| rt.modules.tunnel_picker.as_mut().map(|w| w.frame(cx)).unwrap_or_default())
        });
    } else if runtime::with(|rt| rt.modules.gui.editing) {
        crate::game::mors_hud::edit(game, batch, mouse, Mode::Full);
    } else {
        let shift = game.modifiers.shift_key();
        with_kit(game, batch, mouse, |cx, _| {
            runtime::with(|rt| {
                // What is held follows the pointer every frame, not only when its event comes.
                if rt.modules.gui.held() {
                    rt.modules.gui.shift = shift;
                    rt.modules.gui.drag(&mut rt.registry, cx.mouse);
                }
                rt.modules.gui.frame(&rt.registry, cx)
            })
        });
    }
}

/// Runs an input on the menu or the editor, and what its outcome asks for.
fn act(game: &Game<'_>, canceled: &mut bool, f: impl FnOnce(&mut runtime::Runtime) -> Outcome) {
    if !active(game) {
        return;
    }
    let was = runtime::with(|rt| rt.modules.gui.editing);
    let mut out = runtime::with(f);
    let done = runtime::with(|rt| {
        if !was && rt.modules.gui.editing {
            // "Edit HUD" in the menu.
            EDITOR_ALONE.set(false);
            rt.modules.hud_editor.reset();
        }
        std::mem::take(&mut rt.modules.hud_editor.done)
    });
    if was && (out.close || done) {
        if EDITOR_ALONE.get() {
            // The whole screen goes; on Mors' own one the game's Esc does it.
            if done {
                runtime::with(|rt| rt.modules.gui.close_asked = true);
            }
            out.close = !done;
        } else {
            runtime::with(|rt| rt.modules.gui.editing = false);
            out = Outcome { used: true, close: false };
        }
    }
    if title_overlay(game) {
        // Over the title everything is the menu's.
        *canceled = true;
        if out.close {
            close_overlay(game);
        }
    } else if out.used && !out.close {
        // Closing (Esc) is left to the game: not cancelled, its Esc closes the screen.
        *canceled = true;
    }
}

/// Runs an input on the open window; what it asks for waits for the next frame.
fn in_window(
    canceled: &mut bool,
    f: impl FnOnce(&mut ::mors::core::windows::Window) -> Vec<::mors::core::windows::Act>,
) {
    *canceled = true;
    let acts = runtime::with(|rt| rt.modules.window.as_mut().map(f).unwrap_or_default());
    ACTS.with_borrow_mut(|a| a.extend(acts));
}

/// The HUD's editor over the chat: the input is the chat's unless the editor used it.
fn in_chat(canceled: &mut bool, f: impl FnOnce(&mut ::mors::core::hud_layout::Editor, &mut Layout) -> Outcome) {
    *canceled |= runtime::with(|rt| {
        let Some(layout) = rt.modules.hud_layout.as_mut() else { return false };
        f(&mut rt.modules.hud_editor, layout).used
    });
}

/// The pointer in design pixels.
fn kit_mouse(screen: &mod_api::ScreenView<'_>) -> [f32; 2] {
    screen.mouse.map(|v| v / kit_k())
}

pub(in crate::game) fn pressed(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, canceled: &mut bool) {
    let at = kit_mouse(screen);
    let which = button.clamp(0, 255) as u8;
    if window_open(game) {
        in_window(canceled, |w| w.press(at, which));
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_window.is_some()) {
        *canceled = true;
        let acts = runtime::with(|rt| {
            let seed = &mut rt.modules.seed;
            rt.modules.seed_window.as_mut().map(|w| w.press(at, which, seed)).unwrap_or_default()
        });
        SEED_ACTS.with_borrow_mut(|a| a.extend(acts));
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_esp_picker.is_some()) {
        *canceled = true;
        let acts = ::mors::core::seed_esp::state(|st| {
            runtime::with(|rt| rt.modules.seed_esp_picker.as_mut().map(|w| w.press(at, which, st)).unwrap_or_default())
        });
        ESP_ACTS.with_borrow_mut(|a| a.extend(acts));
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.tunnel_picker.is_some()) {
        *canceled = true;
        let acts =
            runtime::with(|rt| rt.modules.tunnel_picker.as_mut().map(|w| w.press(at, which)).unwrap_or_default());
        TUNNEL_ACTS.with_borrow_mut(|a| a.extend(acts));
        return;
    }
    if !title_overlay(game) {
        if crate::game::mors_title::on_title(screen.id) {
            crate::game::mors_title::pressed(game, screen, button, canceled);
            return;
        }
        if game.title.is_some() {
            let asked = (screen.id == SERVERS && button == 0)
                .then(|| runtime::with(|rt| rt.modules.status.press(at)))
                .flatten();
            if let Some(choice) = asked {
                use crate::game::mors_windows::Kind;
                use ::mors::core::status::Choice;
                *canceled = true;
                crate::game::mors_windows::open(
                    game,
                    if choice == Choice::Accounts { Kind::Accounts } else { Kind::Proxies },
                );
            }
            return;
        }
    }
    if crate::game::mors_hud::in_chat(game) {
        in_chat(canceled, |ed, layout| ed.press(layout, at, which));
        return;
    }
    crate::game::remote::mors_inventory::middle_click(game, button);
    if button == 0 {
        runtime::with(|rt| rt.modules.item_scroller.press());
        // The slot pressed on is the sweep's first (the game's own shift-click moves it).
        crate::game::remote::mors_inventory::scroller_drag(game, screen.mouse, 0);
    }
    let shift = game.modifiers.shift_key();
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            let layout = rt.modules.hud_layout.get_or_insert_with(Layout::default);
            rt.modules.hud_editor.press(layout, at, which)
        } else {
            rt.modules.gui.shift = shift;
            rt.modules.gui.press(&mut rt.registry, at, which)
        }
    });
}

pub(in crate::game) fn released(game: &Game<'_>, canceled: &mut bool) {
    if window_open(game) {
        in_window(canceled, |w| {
            w.release();
            Vec::new()
        });
        return;
    }
    if crate::game::mors_hud::in_chat(game) {
        in_chat(canceled, |ed, layout| ed.release(layout));
        return;
    }
    runtime::with(|rt| rt.modules.item_scroller.release());
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            let layout = rt.modules.hud_layout.get_or_insert_with(Layout::default);
            rt.modules.hud_editor.release(layout)
        } else {
            rt.modules.gui.release(&mut rt.registry)
        }
    });
}

pub(in crate::game) fn dragged(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, modifiers: u32, canceled: &mut bool) {
    let at = kit_mouse(screen);
    // Shift (bit 1) drags without snapping.
    let free = modifiers & 1 != 0;
    if window_open(game) {
        in_window(canceled, |w| {
            w.drag(at);
            Vec::new()
        });
        return;
    }
    if crate::game::mors_hud::in_chat(game) {
        in_chat(canceled, |ed, layout| ed.drag(layout, at, free));
        return;
    }
    crate::game::remote::mors_inventory::scroller_drag(game, screen.mouse, modifiers);
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            let layout = rt.modules.hud_layout.get_or_insert_with(Layout::default);
            rt.modules.hud_editor.drag(layout, at, free)
        } else {
            rt.modules.gui.shift = free;
            rt.modules.gui.drag(&mut rt.registry, at)
        }
    });
}

pub(in crate::game) fn scrolled(
    game: &Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    scroll: [f64; 2],
    canceled: &mut bool,
) {
    let (at, notches) = (kit_mouse(screen), scroll[1] as f32);
    if window_open(game) {
        in_window(canceled, |w| {
            w.scroll(at, notches);
            Vec::new()
        });
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_window.is_some()) {
        *canceled = true;
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_esp_picker.is_some()) {
        *canceled = true;
        runtime::with(|rt| {
            if let Some(w) = rt.modules.seed_esp_picker.as_mut() {
                w.scroll(notches);
            }
        });
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.tunnel_picker.is_some()) {
        *canceled = true;
        runtime::with(|rt| {
            if let Some(w) = rt.modules.tunnel_picker.as_mut() {
                w.scroll(notches);
            }
        });
        return;
    }
    let shift = game.modifiers.shift_key();
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            return Outcome::default();
        }
        rt.modules.gui.shift = shift;
        rt.modules.gui.scroll(&mut rt.registry, at, notches)
    });
}

pub(in crate::game) fn key(
    game: &Game<'_>,
    screen: &mod_api::ScreenView<'_>,
    key: &str,
    repeat: bool,
    canceled: &mut bool,
) {
    // Every text field of Mors edits with the system's shortcuts: the modifiers go to the kit, what Copy and Cut
    // left comes back to the clipboard.
    ::mors::core::kit::set_mods(::mors::core::kit::Mods {
        shift: game.modifiers.shift_key(),
        alt: game.modifiers.alt_key(),
        ctrl: game.modifiers.control_key(),
        sup: game.modifiers.super_key(),
    });
    key_in(game, screen, key, repeat, canceled);
    if let Some(text) = ::mors::core::kit::take_copied() {
        game.clipboard.set_text(&text);
    }
}

fn key_in(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, key: &str, repeat: bool, canceled: &mut bool) {
    if !title_overlay(game) {
        if crate::game::mors_title::is_title(screen.id) {
            crate::game::mors_title::key(key, canceled);
            return;
        }
        if game.title.is_some() {
            return;
        }
    }
    let shift = game.modifiers.shift_key();
    let command = game.modifiers.control_key() || game.modifiers.super_key();
    let paste = command && key == "key.keyboard.v";
    // Held Backspace, Delete and arrows repeat; other keys act once.
    let repeats = ["backspace", "delete", "left", "right", "up", "down"]
        .iter()
        .any(|k| key.strip_prefix("key.keyboard.") == Some(*k));
    if window_open(game) {
        if paste {
            let text = game.clipboard.text();
            in_window(canceled, |w| {
                w.paste(&text);
                Vec::new()
            });
        } else if !repeat || repeats {
            in_window(canceled, |w| w.key(key, shift, command));
        } else {
            *canceled = true;
        }
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_window.is_some()) {
        *canceled = true;
        if !repeat || repeats {
            let acts = runtime::with(|rt| {
                let seed = &mut rt.modules.seed;
                rt.modules.seed_window.as_mut().map(|w| w.key(key, command, seed)).unwrap_or_default()
            });
            SEED_ACTS.with_borrow_mut(|a| a.extend(acts));
        }
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_esp_picker.is_some()) {
        *canceled = true;
        if paste {
            let text = game.clipboard.text();
            runtime::with(|rt| {
                if let Some(w) = rt.modules.seed_esp_picker.as_mut() {
                    w.paste(&text);
                }
            });
        } else if !repeat || repeats {
            let acts = ::mors::core::seed_esp::state(|st| {
                runtime::with(|rt| {
                    rt.modules.seed_esp_picker.as_mut().map(|w| w.key(key, command, st)).unwrap_or_default()
                })
            });
            ESP_ACTS.with_borrow_mut(|a| a.extend(acts));
        }
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.tunnel_picker.is_some()) {
        *canceled = true;
        if paste {
            let text = game.clipboard.text();
            runtime::with(|rt| {
                if let Some(w) = rt.modules.tunnel_picker.as_mut() {
                    w.paste(&text);
                }
            });
        } else if !repeat || repeats {
            let acts =
                runtime::with(|rt| rt.modules.tunnel_picker.as_mut().map(|w| w.key(key, command)).unwrap_or_default());
            TUNNEL_ACTS.with_borrow_mut(|a| a.extend(acts));
        }
        return;
    }
    if crate::game::mors_hud::in_chat(game) {
        // Only an open menu of the editor takes Esc; everything else is typed into the chat.
        in_chat(canceled, |ed, layout| ed.key(layout, key, shift));
        return;
    }
    if repeat && !repeats {
        if active(game) {
            *canceled = true;
        }
        return;
    }
    if paste && active(game) {
        let text = game.clipboard.text();
        act(game, canceled, |rt| {
            if rt.modules.gui.editing { Outcome { used: true, close: false } } else { rt.modules.gui.paste(&text) }
        });
        return;
    }
    act(game, canceled, |rt| {
        if rt.modules.gui.editing {
            let bound = rt.registry.index(click_gui::ID).and_then(|c| rt.registry.state(c).bind.key.clone());
            if bound.as_deref() == Some(key) {
                rt.modules.gui.close_asked = true;
                return Outcome { used: true, close: false };
            }
            let layout = rt.modules.hud_layout.get_or_insert_with(Layout::default);
            let out = rt.modules.hud_editor.key(layout, key, shift);
            Outcome { used: true, ..out }
        } else {
            rt.modules.gui.shift = shift;
            rt.modules.gui.key(&mut rt.registry, key)
        }
    });
}

pub(in crate::game) fn typed(game: &Game<'_>, c: char, canceled: &mut bool) {
    // A shortcut's letter is no text (Cmd+V would paste and then type a "v"); AltGr is Ctrl+Alt and types.
    let shortcut = game.modifiers.super_key() || game.modifiers.control_key() && !game.modifiers.alt_key();
    if window_open(game) {
        in_window(canceled, |w| {
            if !shortcut {
                w.char(c);
            }
            Vec::new()
        });
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_window.is_some()) {
        *canceled = true;
        if !shortcut {
            runtime::with(|rt| {
                let seed = &mut rt.modules.seed;
                if let Some(w) = rt.modules.seed_window.as_mut() {
                    w.char(c, seed);
                }
            });
        }
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.seed_esp_picker.is_some()) {
        *canceled = true;
        if !shortcut {
            runtime::with(|rt| {
                if let Some(w) = rt.modules.seed_esp_picker.as_mut() {
                    w.char(c);
                }
            });
        }
        return;
    }
    if ours(game) && runtime::with(|rt| rt.modules.tunnel_picker.is_some()) {
        *canceled = true;
        if !shortcut {
            runtime::with(|rt| {
                if let Some(w) = rt.modules.tunnel_picker.as_mut() {
                    w.char(c);
                }
            });
        }
        return;
    }
    act(game, canceled, |rt| {
        if rt.modules.gui.editing || shortcut { Outcome { used: true, close: false } } else { rt.modules.gui.char(c) }
    });
}

/// The game's menu blur behind the menu (not behind the HUD editor, which shows the game as it is).
pub(in crate::game) fn blur(game: &Game<'_>, radius: &mut Option<f32>) {
    use ::mors::core::modules::blur as bl;
    if !ours(game) {
        screens_blur(game, radius);
        return;
    }
    let ask = runtime::with(|rt| {
        let r = &rt.registry;
        // The menu's own blur is not the module's to turn on: only to turn off.
        (!rt.modules.gui.editing && !r.panicked() && r.bool(bl::ID, "menu")).then(|| r.float(bl::ID, "radius") as f32)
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
    let kind = if matches!(game.screen, crate::game::Screen::Inventory | crate::game::Screen::Creative)
        || game.station.is_some()
        || game.container.is_some()
    {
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
