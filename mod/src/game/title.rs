// The title screen, the game side: Mors' main menu (core `title`) drawn over the cancelled `title`
// screen, its clicks, and the track playing (asked of the system on a thread while the menu shows);
// with Mors' menu off, only its corner buttons over the game's own menu; before the game exists,
// the splash drawn over the loading phase's own title (`startup`). Added as `game::mors_title`.
use crate::game::Game;
use ::mors::core::gui::Draw;
use ::mors::core::modules::{hud, title_screen};
use ::mors::core::runtime;
use ::mors::core::title::{Choice, Facts};
use horizon_client::hud::{HudAtlas, HudBatch};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The profile read before the first world tick (which would read it otherwise), and kept
/// saved: the menu, and the click GUI over it, follow and change the player's own settings.
fn early_tick() {
    runtime::try_with(|rt| rt.tick(::mors::shared(), now_ms()));
}

/// Whether Mors draws its own title (not after Panic: then the game's own shows).
fn ours() -> bool {
    runtime::try_with(|rt| rt.registry.is_on(title_screen::ID) && !rt.registry.panicked()) == Some(true)
}

/// Whether Mors draws this screen as its main menu.
pub(in crate::game) fn is_title(id: &str) -> bool {
    id == "title" && ours()
}

/// Whether Mors has anything on this screen: the main menu, its own or the game's with Mors'
/// buttons in the corner. Nothing after Panic.
pub(in crate::game) fn on_title(id: &str) -> bool {
    id == "title" && runtime::try_with(|rt| !rt.registry.panicked()) == Some(true)
}

/// The HUD's accent as ARGB (RGBA in the setting).
fn accent() -> u32 {
    runtime::try_with(|rt| rt.registry.color(hud::ID, "accent").rotate_right(8) | 0xFF00_0000).unwrap_or(0xFFFF_9A4D)
}

static SPLASHING: AtomicBool = AtomicBool::new(false);

/// Whether the last early frame was Mors' splash (its input is swallowed meanwhile).
pub(in crate::game) fn splashing() -> bool {
    SPLASHING.load(Ordering::Acquire)
}

/// While the game still loads, its early title (no mods' hooks yet) shows instead of the game's:
/// Mors' splash over it, true when drawn (the early title's own drawing is then skipped).
/// `boot`: before the title's pictures exist at all (the game's boot screen): black under the
/// Morse line alone, in the place it keeps once the logo comes.
pub(in crate::game) fn startup(batch: &mut HudBatch, atlas: &HudAtlas, spin: f32, boot: bool) -> bool {
    early_tick();
    let on = ours();
    if on && !SPLASHING.swap(true, Ordering::AcqRel) {
        log::info!("Mors: the splash is up while the game loads");
    }
    SPLASHING.store(on, Ordering::Release);
    if !on {
        return false;
    }
    let size = [batch.width, batch.height];
    let accent = accent();
    let fit = ::mors::core::kit::fit(size, batch.scale, 100.0);
    let Some(draws) = runtime::try_with(|rt| rt.modules.title.splash(fit.size, accent, now_ms(), spin)) else {
        return false;
    };
    if boot {
        batch.fill(atlas, 0.0, 0.0, size[0], size[1], horizon_client::hud::rgba(0, 0, 0, 255));
    }
    for d in draws.into_iter().map(|d| d.scaled(fit.k)) {
        match d {
            Draw::Rect { r, color, .. } => {
                let [a, red, green, blue] = color.to_be_bytes();
                batch.fill(atlas, r[0], r[1], r[2], r[3], horizon_client::hud::rgba(red, green, blue, a));
            }
            // The boot screen's atlas has no pictures: they draw nothing there.
            Draw::Picture { name, quad, uv, tint } if !boot => {
                crate::game::mors_gui::picture(atlas, batch, name, quad, uv, tint)
            }
            _ => {}
        }
    }
    true
}

static TRACK: Mutex<Option<String>> = Mutex::new(None);
static TRACK_WANTED: AtomicU64 = AtomicU64::new(0);
static TRACK_RUNNING: AtomicBool = AtomicBool::new(false);

/// What plays now, asked of the system every few seconds while the menu or the HUD wants it.
pub(in crate::game) fn track() -> Option<String> {
    TRACK_WANTED.store(now_ms(), Ordering::Release);
    if !TRACK_RUNNING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(|| {
            loop {
                if now_ms().saturating_sub(TRACK_WANTED.load(Ordering::Acquire)) > 5_000 {
                    *TRACK.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    TRACK_RUNNING.store(false, Ordering::Release);
                    return;
                }
                let now = playing();
                *TRACK.lock().unwrap_or_else(|e| e.into_inner()) = now;
                std::thread::sleep(Duration::from_secs(3));
            }
        });
    }
    TRACK.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program).args(args).stderr(std::process::Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// macOS: Spotify, else Music, only when it is already running (asking a closed app would start
/// it). The first ask makes macOS ask the player to let the game control that app.
#[cfg(target_os = "macos")]
fn playing() -> Option<String> {
    let running =
        |name: &str| std::process::Command::new("pgrep").args(["-xq", name]).status().is_ok_and(|s| s.success());
    let app = ["Spotify", "Music"].into_iter().find(|a| running(a))?;
    let script = format!(
        "tell application \"{app}\" to if player state is playing then return (artist of current track) & \" — \" & (name of current track)"
    );
    output("osascript", &["-e", &script])
}

/// Linux: any MPRIS player, through playerctl when it is installed.
#[cfg(target_os = "linux")]
fn playing() -> Option<String> {
    (output("playerctl", &["status"])? == "Playing").then_some(())?;
    output("playerctl", &["metadata", "--format", "{{artist}} — {{title}}"])
        .map(|t| t.trim_start_matches(" — ").to_owned())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn playing() -> Option<String> {
    None
}

/// The main menu over the game's (whose own drawing `lib.rs` cancels), or, with it off, the
/// corner's buttons over the game's.
pub(in crate::game) fn render(game: &Game<'_>, batch: &mut HudBatch, screen: &mod_api::ScreenView<'_>) {
    early_tick();
    crate::game::mors_gui::apply_language();
    let overlay = crate::game::mors_gui::title_overlay(game);
    // Under the menu the page doesn't follow the pointer.
    let mouse = if overlay { [-1.0, -1.0] } else { screen.mouse };
    if !ours() {
        crate::game::mors_gui::with_kit_sized(game, batch, mouse, true, |cx, gui| {
            runtime::with(|rt| rt.modules.title.original(cx, gui))
        });
        over(game, batch, screen, overlay);
        return;
    }
    let wants_track = runtime::with(|rt| rt.registry.bool(title_screen::ID, "track"));
    let facts = Facts {
        version: runtime::VERSION.to_string(),
        spin: game.settings.file.double("panoramaScrollSpeed") as f32,
        track: if wants_track { track() } else { None },
        russian: ::mors::core::lang::is_russian(),
    };
    let mut sound = false;
    crate::game::mors_gui::with_kit_sized(game, batch, mouse, true, |cx, _| {
        runtime::with(|rt| {
            let draws = rt.modules.title.frame(cx, &facts);
            sound = std::mem::take(&mut rt.modules.title.sound_due) && rt.registry.bool(title_screen::ID, "morse");
            draws
        })
    });
    if sound {
        let host: &dyn mod_api::ClientHost = game;
        host.play_local_sound(&mod_api::SoundPlay::ui("mors:gui.morse"), 0);
    }
    over(game, batch, screen, overlay);
}

/// The click GUI or the HUD editor over the title, while it is open there.
fn over(game: &Game<'_>, batch: &mut HudBatch, screen: &mod_api::ScreenView<'_>, overlay: bool) {
    if overlay {
        let size = [batch.width, batch.height];
        game.native_fill(batch, [0.0, 0.0, size[0], size[1]], 0x8800_0000);
        crate::game::mors_gui::menu(game, batch, screen.mouse);
    }
}

/// A press anywhere. On Mors' menu the game's own buttons are under ours, unseen, so every press
/// is ours; on the game's menu only those on Mors' corner.
pub(in crate::game) fn pressed(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, canceled: &mut bool) {
    let at = screen.mouse.map(|v| v / crate::game::mors_gui::kit_k());
    if !ours() && runtime::with(|rt| !rt.modules.title.covers(at)) {
        return;
    }
    *canceled = true;
    if button != 0 {
        return;
    }
    let Some(choice) = runtime::with(|rt| rt.modules.title.press(at)) else { return };
    if choice.request() {
        // Done by the title on its next frame (`lib.rs` `render_frame_post`).
        runtime::with(|rt| rt.modules.title_asked = Some(choice));
        return;
    }
    match choice {
        // The same switch as the Title Screen module's in the click GUI.
        Choice::Menu => {
            runtime::with(|rt| {
                if let Some(i) = rt.registry.index(title_screen::ID) {
                    rt.registry.toggle(i);
                }
            });
            return;
        }
        Choice::Profiles => {
            crate::game::mors_windows::open(game, crate::game::mors_windows::Kind::Profiles);
            return;
        }
        Choice::Accounts => {
            crate::game::mors_windows::open(game, crate::game::mors_windows::Kind::Accounts);
            return;
        }
        Choice::Proxies => {
            crate::game::mors_windows::open(game, crate::game::mors_windows::Kind::Proxies);
            return;
        }
        _ => {}
    }
    let editing = choice == Choice::Hud;
    crate::game::mors_gui::prepare(game, editing);
    runtime::with(|rt| rt.modules.title.overlay = Some(editing));
}

/// The keys that would reach the hidden buttons under ours do nothing.
pub(in crate::game) fn key(key: &str, canceled: &mut bool) {
    let reaches = ["tab", "enter", "keypad.enter", "space", "up", "down", "left", "right"];
    *canceled |= key.strip_prefix("key.keyboard.").is_some_and(|k| reaches.contains(&k));
}
