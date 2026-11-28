// Mors' event bus, the game side: every hook the core needs arrives here once and goes to the
// runtime in the `mors` crate. Added to the game as `game::mors_bus` (a child of `game`, so it
// reaches `Game`'s private fields and its modules' `pub(super)` methods).
use crate::game::{Game, Screen};
use ::mors::core::command::{typed, Typed};
use ::mors::core::runtime::{self, FsStore};
use ::mors::core::NoticeKind;
use horizon_client::chat::ChatSource;
use horizon_client::extras::Corner;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::HudBatch;
use horizon_client::text::Text;
use std::ops::ControlFlow;

const GRAY: u32 = 0xB8BCCB;
const GOOD: u32 = 0x7FE0A0;
const WARN: u32 = 0xFFC870;
const BAD: u32 = 0xFF6B7A;
/// Line height of the HUD's lists, in GUI pixels.
const LINE: f32 = 10.0;

fn store(game: &Game<'_>) -> FsStore {
    FsStore::new(&game.native_data_dir(::mors::ID))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// After the client's tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let mut store = store(game);
    runtime::with(|rt| rt.tick(&mut store, now_ms()));
    // Also after Panic: X-Ray gives the terrain back.
    crate::game::mors_render::xray_tick(game);
    if runtime::with(|rt| rt.registry.panicked()) {
        return;
    }
    crate::game::mors_player::tick(game);
    crate::game::mors_movement::tick(game);
    crate::game::remote::mors_combat::tick(game);
    crate::game::remote::mors_fish::tick(game);
    crate::game::mors_afk::tick(game);
    crate::game::mors_world::tick(game);
    crate::game::mors_gui::tick(game);
    crate::game::remote::mors_watch::tick(game);
    crate::game::remote::mors_server::tick(game);
}

/// A play packet from the server, before the game handles it.
pub(in crate::game) fn packet(game: &mut Game<'_>, packet: &horizon_protocol::packets::play::Clientbound) {
    if runtime::with(|rt| rt.registry.panicked()) {
        return;
    }
    crate::game::mors_camera::packet(packet);
    crate::game::remote::mors_watch::packet(game, packet);
    crate::game::remote::mors_server::packet(game, packet);
}

/// A key went down or up (before any screen handles it).
pub(in crate::game) fn key(game: &mut Game<'_>, key: &str, action: mod_api::KeyAction) {
    let pressed = match action {
        mod_api::KeyAction::Press => true,
        mod_api::KeyAction::Release => false,
        mod_api::KeyAction::Repeat => return,
    };
    // A release always gets through (a hold bind must end), a press only with nothing open.
    if pressed && !game.playing() {
        return;
    }
    runtime::with(|rt| rt.registry.key(key, pressed));
}

/// A line the player sent from the chat screen. A Mors command never leaves the client.
pub(in crate::game) fn chat(game: &mut Game<'_>, message: &str) -> ControlFlow<()> {
    if runtime::with(|rt| rt.passthrough() || rt.registry.panicked()) {
        return ControlFlow::Continue(());
    }
    match typed(message) {
        Typed::Chat => ControlFlow::Continue(()),
        Typed::Command(line) => {
            game.ui.chat.add_recent(message.trim());
            let mut words = line.split_whitespace();
            let lines = if matches!(words.next().map(str::to_ascii_lowercase).as_deref(), Some("wp" | "waypoint" | "waypoints")) {
                crate::game::mors_world::waypoint_command(game, &words.collect::<Vec<_>>())
            } else {
                let mut store = store(game);
                runtime::with(|rt| rt.command(&mut store, line))
            };
            for text in lines {
                say(game, &text, GRAY);
            }
            ControlFlow::Break(())
        }
        Typed::Send(text) => {
            runtime::with(|rt| rt.set_passthrough(true));
            game.handle_chat_input(&text);
            runtime::with(|rt| rt.set_passthrough(false));
            ControlFlow::Break(())
        }
    }
}

/// A line in chat on this screen only.
fn say(game: &mut Game<'_>, text: &str, color: u32) {
    let line = Text::literal(format!("Mors › {text}")).with_color(color);
    if game.remote.is_some() {
        game.add_chat_line(line, ChatSource::Client);
    } else {
        let ticks = game.visual_ticks();
        let focused = game.screen == Screen::Chat;
        game.ui.chat.add(&game.gui.atlas, line, None, ChatSource::Client, ticks, focused);
    }
}

/// The HUD: the watermark top left, the module list top right, notices bottom right.
pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut Corners) {
    if !runtime::with(|rt| rt.registry.panicked()) {
        crate::game::mors_world::labels(game, batch);
        crate::game::remote::mors_watch::hud(game, batch, corners);
        crate::game::remote::mors_server::hud(game, batch, corners);
    }
    let hud = runtime::with(|rt| rt.hud(now_ms()));
    let accent = 0xFF00_0000 | (hud.accent >> 8);

    if hud.watermark && game.native_corner_shown(Corner::TopLeft) {
        let name = "Mors";
        let version = runtime::VERSION;
        let w = game.native_text_width(batch, name) + 4.0 + game.native_text_width(batch, version);
        let (x, y) = corners.place(Corner::TopLeft, w, LINE);
        game.native_text(batch, name, [x, y], accent, true);
        let vx = x + game.native_text_width(batch, name) + 4.0;
        game.native_text(batch, version, [vx, y], 0xFF00_0000 | GRAY, true);
    }

    if !hud.modules.is_empty() && game.native_corner_shown(Corner::TopRight) {
        let mut names: Vec<(&str, f32)> =
            hud.modules.iter().map(|n| (*n, game.native_text_width(batch, n))).collect();
        names.sort_by(|a, b| b.1.total_cmp(&a.1));
        let widest = names[0].1 + 6.0;
        let (x, y) = corners.place(Corner::TopRight, widest, names.len() as f32 * LINE);
        for (row, (name, w)) in names.iter().enumerate() {
            let top = y + row as f32 * LINE;
            let left = x + widest - w - 4.0;
            game.native_fill(batch, [left - 2.0, top, w + 4.0, LINE], 0x8800_0000);
            game.native_fill(batch, [x + widest - 1.0, top, 1.0, LINE], accent);
            game.native_text(batch, name, [left, top + 1.0], 0xFFEC_EEF4, true);
        }
    }

    if !hud.notices.is_empty() && game.native_corner_shown(Corner::BottomRight) {
        let widest = hud
            .notices
            .iter()
            .map(|(t, ..)| game.native_text_width(batch, t))
            .fold(0.0f32, f32::max)
            + 10.0;
        let (x, y) = corners.place(Corner::BottomRight, widest, hud.notices.len() as f32 * (LINE + 2.0));
        for (row, (text, kind, alpha)) in hud.notices.iter().enumerate() {
            let a = ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24;
            let color = match kind {
                NoticeKind::Info => GRAY,
                NoticeKind::Good => GOOD,
                NoticeKind::Warn => WARN,
                NoticeKind::Bad => BAD,
            };
            let top = y + row as f32 * (LINE + 2.0);
            let bg = ((alpha.clamp(0.0, 1.0) * 0xAA as f32) as u32) << 24;
            game.native_fill(batch, [x, top, widest, LINE + 1.0], bg);
            game.native_fill(batch, [x, top, 1.0, LINE + 1.0], a | (accent & 0xFF_FFFF));
            game.native_text(batch, text, [x + 5.0, top + 1.5], a | color, true);
        }
    }
}
