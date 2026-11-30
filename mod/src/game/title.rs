// The title screen, the game side: Mors' main menu (core `title`) drawn over the cancelled `title`
// screen, its clicks, the server joined last (kept in `last_server.txt`, its name read from the
// server list and its players pinged on a thread) and the track playing (asked of the system on a
// thread while the menu shows). Added as `game::mors_title`.
use crate::game::Game;
use ::mors::core::modules::{hud, title_screen};
use ::mors::core::runtime;
use ::mors::core::title::{Choice, Facts};
use horizon_client::hud::HudBatch;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Whether Mors draws this screen as its main menu (not after Panic: then the game's own shows).
pub(in crate::game) fn is_title(id: &str) -> bool {
    id == "title" && runtime::try_with(|rt| rt.registry.is_on(title_screen::ID) && !rt.registry.panicked()) == Some(true)
}

fn last_server_file(game: &Game<'_>) -> std::path::PathBuf {
    game.native_data_dir(::mors::ID).join("last_server.txt")
}

/// A server was joined: it is the last one now.
pub(in crate::game) fn joined(game: &Game<'_>) {
    let Some(address) = game.server_address().map(str::to_owned) else { return };
    let path = last_server_file(game);
    if std::fs::read_to_string(&path).is_ok_and(|t| t.trim() == address) {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, &address);
    *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The last server as the menu shows it: address, name, players online, when asked.
struct Server {
    address: String,
    name: String,
    online: Option<String>,
    asked: Instant,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
static PINGING: AtomicBool = AtomicBool::new(false);
/// How often the menu asks the server again.
const PING_EVERY: Duration = Duration::from_secs(45);

/// The server list's name for `address` (with or without the default port), else the address.
fn list_name(saves: &std::path::Path, address: &str) -> String {
    let bare = |a: &str| a.trim().trim_end_matches(":25565").to_ascii_lowercase();
    let want = bare(address);
    horizon_protocol::servers::load(&horizon_client::multiplayer::servers_file(saves))
        .into_iter()
        .find(|s| bare(&s.ip) == want)
        .map(|s| s.name)
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| address.to_owned())
}

/// The last server's name and players, asking again on a thread when it is due.
fn server(game: &Game<'_>) -> Option<(String, Option<String>)> {
    let address = std::fs::read_to_string(last_server_file(game)).ok()?.trim().to_owned();
    if address.is_empty() {
        return None;
    }
    let saves = game.title.as_ref().map(|t| t.saves.clone());
    let mut slot = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    let stale = slot.as_ref().is_none_or(|s| s.address != address || s.asked.elapsed() > PING_EVERY);
    if stale && !PINGING.swap(true, Ordering::AcqRel) {
        let name = saves.as_deref().map_or_else(|| address.clone(), |s| list_name(s, &address));
        let kept = slot.as_ref().filter(|s| s.address == address).and_then(|s| s.online.clone());
        *slot = Some(Server { address: address.clone(), name, online: kept, asked: Instant::now() });
        std::thread::spawn(move || {
            let online = horizon_client::net::ping(&address, Duration::from_secs(4))
                .ok()
                .and_then(|(status, _)| status.get("players")?.get("online")?.as_i64())
                .map(|n| n.to_string());
            if let Some(s) = SERVER.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|s| s.address == address) {
                s.online = online;
            }
            PINGING.store(false, Ordering::Release);
        });
    }
    slot.as_ref().map(|s| (s.name.clone(), s.online.clone()))
}

static TRACK: Mutex<Option<String>> = Mutex::new(None);
static TRACK_WANTED: AtomicU64 = AtomicU64::new(0);
static TRACK_RUNNING: AtomicBool = AtomicBool::new(false);

/// What plays now, asked of the system every few seconds while the menu wants it.
fn track() -> Option<String> {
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
    let running = |name: &str| std::process::Command::new("pgrep").args(["-xq", name]).status().is_ok_and(|s| s.success());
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
    output("playerctl", &["metadata", "--format", "{{artist}} — {{title}}"]).map(|t| t.trim_start_matches(" — ").to_owned())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn playing() -> Option<String> {
    None
}

/// The main menu over the game's (whose own drawing `lib.rs` cancels).
pub(in crate::game) fn render(game: &Game<'_>, batch: &mut HudBatch, screen: &mod_api::ScreenView<'_>) {
    let size = [batch.width, batch.height];
    let wants_track = runtime::with(|rt| rt.registry.bool(title_screen::ID, "track"));
    let facts = Facts {
        version: runtime::VERSION.to_string(),
        server: server(game),
        spin: game.settings.file.double("panoramaScrollSpeed") as f32,
        track: if wants_track { track() } else { None },
        russian: horizon_client_core::lang::code().starts_with("ru"),
    };
    let overlay = crate::game::mors_gui::title_overlay(game);
    // Under the menu the page doesn't follow the pointer.
    let mouse = if overlay { [-1.0, -1.0] } else { screen.mouse };
    let address = SERVER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.address.clone());
    let (draws, sound) = {
        let measure = |s: &str| game.native_text_width(batch, s);
        runtime::with(|rt| {
            rt.modules.title.address = address;
            // The HUD's accent, RGBA there.
            let accent = rt.registry.color(hud::ID, "accent").rotate_right(8) | 0xFF00_0000;
            let draws = rt.modules.title.frame(size, mouse, accent, now_ms(), &facts, &measure);
            let due = std::mem::take(&mut rt.modules.title.sound_due);
            (draws, due && rt.registry.bool(title_screen::ID, "morse"))
        })
    };
    if sound {
        let host: &dyn mod_api::ClientHost = game;
        host.play_local_sound(&mod_api::SoundPlay::ui("mors:gui.morse"), 0);
    }
    crate::game::mors_gui::draw_all(game, batch, draws);
    if overlay {
        game.native_fill(batch, [0.0, 0.0, size[0], size[1]], 0x8800_0000);
        crate::game::mors_gui::menu(game, batch, screen.mouse);
    }
}

/// A press anywhere: the game's own buttons are under ours, unseen, so every press is ours.
pub(in crate::game) fn pressed(game: &Game<'_>, screen: &mod_api::ScreenView<'_>, button: i32, canceled: &mut bool) {
    *canceled = true;
    if button != 0 {
        return;
    }
    let Some(choice) = runtime::with(|rt| rt.modules.title.press(screen.mouse)) else { return };
    if choice.request() {
        // Done by the title on its next frame (`lib.rs` `render_frame_post`).
        runtime::with(|rt| rt.modules.title_asked = Some(choice));
        return;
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
