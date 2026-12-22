// Mors' event bus, the game side: every hook the core needs arrives here once and goes to the
// runtime in the `mors` crate. Added to the game as `game::mors_bus` (a child of `game`, so it
// reaches `Game`'s private fields and its modules' `pub(super)` methods).
use crate::game::{Game, Screen};
use ::mors::core::command::{Typed, typed};
use ::mors::core::runtime;
use horizon_client::chat::ChatSource;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::HudBatch;
use horizon_client::text::Text;
use std::ops::ControlFlow;

const GRAY: u32 = 0xB8BCCB;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

thread_local! {
    /// Silent Hotbar: the slot really held, while the HUD draws another as selected.
    static REAL_SLOT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Silent Hotbar: before the HUD draws, your own slot made the selected one.
pub(in crate::game) fn silent_hotbar_swap(game: &mut Game<'_>) {
    use ::mors::core::modules::silent_hotbar as sh;
    let shown = runtime::try_with(|rt| {
        rt.registry.is_on(sh::ID).then(|| rt.modules.silent_hotbar.shown(game.selected)).flatten()
    })
    .flatten();
    if let Some(slot) = shown {
        REAL_SLOT.set(Some(game.selected));
        game.selected = slot;
    }
}

/// Silent Hotbar: the HUD drawn, the slot really held again.
pub(in crate::game) fn silent_hotbar_restore(game: &mut Game<'_>) {
    if let Some(slot) = REAL_SLOT.take() {
        game.selected = slot;
    }
}

/// After the client's tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let selected = game.selected;
    runtime::with(|rt| rt.modules.silent_hotbar.modules_begin(selected));
    modules_tick(game);
    let selected = game.selected;
    runtime::with(|rt| rt.modules.silent_hotbar.modules_end(selected));
}

/// Whether the attack button is held. A mouse button, or the key bound to it, is in the key mapping;
/// a pad's and an agent's holds are apart.
pub(in crate::game) fn attack_held(game: &Game<'_>) -> bool {
    game.agent_mouse_holds[0] || game.input_holds("key.attack") || mapping_down(game, "key.attack")
}

/// Whether the use button is held, as `attack_held`.
pub(in crate::game) fn use_held(game: &Game<'_>) -> bool {
    game.agent_mouse_holds[1] || game.input_holds("key.use") || mapping_down(game, "key.use")
}

fn mapping_down(game: &Game<'_>, name: &str) -> bool {
    game.mapping(name).ok().flatten().is_some_and(|m| m.down)
}

/// A server joined or left: a profile that names its address comes on there.
fn server_profile(game: &Game<'_>) {
    thread_local!(static AT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
    let now = game.remote.as_ref().and_then(|_| game.last_server.address()).map(str::to_owned);
    if AT.with_borrow(|at| *at == now) {
        return;
    }
    runtime::with(|rt| match &now {
        Some(address) => rt.joined(address),
        None => rt.left(),
    });
    AT.set(now);
}

fn modules_tick(game: &mut Game<'_>) {
    runtime::with(|rt| rt.tick(::mors::shared(), now_ms()));
    server_profile(game);
    // Also after Panic: X-Ray gives the terrain back.
    crate::game::mors_render::xray_tick(game);
    crate::game::mors_movement::physics(game);
    crate::game::remote::mors_net::tick(game);
    crate::game::remote::mors_combat::hitboxes(game);
    // Also after Panic: a trip under way comes back.
    crate::game::remote::mors_tp::tick(game);
    // Also after Panic: the stand-in goes.
    crate::game::remote::mors_misc::fake_player(game);
    crate::game::remote::mors_tune::tick(game);
    // Also after Panic: it tells Baritone to stop.
    crate::game::mors_miner::tick(game);
    // Also after Panic: X-Ray's boxes by seed go.
    crate::game::remote::mors_seed_ores::tick(game);
    // Also after Panic: the connections close.
    crate::game::mors_swarm::tick(game);
    crate::game::mors_claims::tick(game);
    crate::game::mors_chat_game::tick(game);
    crate::game::mors_spear::tick(game);
    // Also after Panic: a dig under way is given up.
    crate::game::remote::mors_villager::tick(game);
    // Also after Panic: it takes the activity down.
    crate::game::remote::mors_misc::discord(game);
    if runtime::with(|rt| rt.registry.panicked()) {
        crate::game::remote::mors_crits::tick_post(game);
        return;
    }
    crate::game::mors_player::tick(game);
    crate::game::mors_movement::tick(game);
    crate::game::remote::mors_combat::tick(game);
    crate::game::remote::mors_hands::tick(game);
    crate::game::remote::mors_dig::tick(game);
    crate::game::remote::mors_build::tick(game);
    crate::game::remote::mors_road::tick(game);
    crate::game::remote::mors_tunnel::tick(game);
    crate::game::remote::mors_stealth::tick(game);
    crate::game::mors_enchant::tick(game);
    crate::game::remote::mors_animals::tick(game);
    crate::game::remote::mors_aim::tick(game);
    crate::game::remote::mors_misc::tick(game);
    for line in crate::game::remote::mors_misc::flag_lines() {
        say(game, &line, 0xFFAA55);
    }
    crate::game::remote::mors_inventory::tick(game);
    crate::game::remote::mors_fish::tick(game);
    crate::game::mors_afk::tick(game);
    crate::game::mors_world::tick(game);
    crate::game::mors_looks::tick(game);
    packet_log_flush(game);
    crate::game::mors_gui::tick(game);
    crate::game::remote::mors_watch::tick(game);
    crate::game::remote::mors_server::tick(game);
    crate::game::remote::mors_seed::tick(game);
    crate::game::remote::mors_seed_esp::tick(game);
    // Last: Kill Aura's blows of this tick are held already.
    crate::game::remote::mors_crits::tick_post(game);
}

/// A play packet from the server, before the game handles it.
pub(in crate::game) fn packet(game: &mut Game<'_>, packet: &horizon_protocol::packets::play::Clientbound) {
    if runtime::with(|rt| rt.registry.panicked()) {
        return;
    }
    if runtime::with(|rt| rt.registry.is_on(::mors::core::modules::packet_logger::ID)) {
        packet_log(false, format!("{packet:?}"));
    }
    crate::game::mors_camera::packet(packet);
    crate::game::remote::mors_net::packet(game, packet);
    crate::game::remote::mors_tp::packet(packet);
    crate::game::remote::mors_aim::packet(game, packet);
    crate::game::remote::mors_misc::packet(game, packet);
    crate::game::mors_world::packet(game, packet);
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
    if !pressed && key == game.settings.keys.get("key.sprint") {
        ::mors::clear_sprint_key_held();
    }
    if game.playing() {
        let now = crate::game::remote::mors_misc::mono_ms();
        let window = game.settings.sprint_window;
        if key == game.settings.keys.get("key.forward") {
            runtime::with(|rt| rt.modules.sprint_tap.on_forward(pressed, now, window));
        } else if pressed && (key == game.settings.keys.get("key.back") || key == game.settings.keys.get("key.sneak")) {
            runtime::with(|rt| rt.modules.sprint_tap.cancel());
        }
    } else if !pressed && key == game.settings.keys.get("key.forward") {
        runtime::with(|rt| rt.modules.sprint_tap.cancel());
    }
    // A release always gets through (a hold bind must end), a press only with nothing open.
    if pressed && !game.playing() {
        return;
    }
    runtime::with(|rt| rt.registry.key(key, pressed));
    if pressed
        && runtime::with(|rt| {
            rt.registry.is_on(::mors::core::modules::auto_run::ID)
                && rt.registry.bool(::mors::core::modules::auto_run::ID, "stop_keys")
        })
        && (key == game.settings.keys.get("key.forward") || key == game.settings.keys.get("key.back"))
    {
        runtime::with(|rt| rt.modules.auto_run.stop_key_down());
    }
    // Macros: the key's chat line or command.
    let line = runtime::with(|rt| {
        let r = &rt.registry;
        if !pressed || !r.is_on(::mors::core::modules::macros::ID) {
            return None;
        }
        ::mors::core::modules::macros::line_for(r.list(::mors::core::modules::macros::ID, "macros"), key)
            .map(str::to_owned)
    });
    if let Some(line) = line
        && let Err(e) = game.send_chat(&line)
    {
        say(game, &format!("Macro not sent: {e}"), GRAY);
    }
    packet_log_flush(game);
}

/// Packet Logger: a line for a packet (in or out), kept until the next flush.
pub(in crate::game) fn packet_log(out: bool, debug: String) {
    use ::mors::core::modules::packet_logger as pl;
    let keep = runtime::with(|rt| {
        let r = &rt.registry;
        r.is_on(pl::ID)
            && r.bool(pl::ID, if out { "outgoing" } else { "incoming" })
            && pl::kept(r.list(pl::ID, "only"), r.list(pl::ID, "skip"), pl::name(&debug))
    });
    if keep {
        let mut line: String = debug.chars().take(400).collect();
        line.insert_str(0, if out { "> " } else { "< " });
        PACKET_LOG.with_borrow_mut(|l| {
            if l.len() < 5000 {
                l.push(format!("{} {line}", now_ms()));
            }
        });
    }
}

/// Packet Logger: the kept lines appended to `packets.log`.
pub(in crate::game) fn packet_log_flush(game: &Game<'_>) {
    let lines = PACKET_LOG.with_borrow_mut(std::mem::take);
    if lines.is_empty() {
        return;
    }
    let path = game.native_data_dir(::mors::ID).join("packets.log");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all((lines.join("\n") + "\n").as_bytes());
    }
}

thread_local! {
    static PACKET_LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A line the player sent from the chat screen. A Mors command never leaves the client.
pub(in crate::game) fn chat(game: &mut Game<'_>, message: &str) -> ControlFlow<()> {
    if runtime::with(|rt| rt.passthrough() || rt.registry.panicked()) {
        return ControlFlow::Continue(());
    }
    match typed(message) {
        Typed::Chat => {
            // Flag Check: a teleport soon after a command of the player's is that command's.
            if message.starts_with('/') {
                runtime::with(|rt| rt.modules.flag_check.ticks = 0);
            }
            // Baritone's `come` heads for the camera, which that mod cannot see: while Freecam flies it goes there as a `goto`.
            let camera = runtime::with(|rt| rt.modules.freecam.cam.as_ref().map(|c| c.position));
            if let Some(line) = ::mors::core::command::come_to_camera(message, camera) {
                game.ui.chat.add_recent(message.trim());
                runtime::with(|rt| rt.set_passthrough(true));
                game.handle_chat_input(&line);
                runtime::with(|rt| rt.set_passthrough(false));
                return ControlFlow::Break(());
            }
            better_chat(game, message)
        }
        Typed::Command(line) => {
            game.ui.chat.add_recent(message.trim());
            let mut words = line.split_whitespace();
            let verb = words.next().map(str::to_ascii_lowercase);
            let lines = if matches!(verb.as_deref(), Some("wp" | "waypoint" | "waypoints")) {
                crate::game::mors_world::waypoint_command(game, &words.collect::<Vec<_>>())
            } else if matches!(verb.as_deref(), Some("marker" | "markers")) {
                let dim = game.dim.id().to_owned();
                let rest: Vec<&str> = words.collect();
                runtime::with(|rt| rt.modules.markers.command(&rest, &dim))
            } else if matches!(verb.as_deref(), Some("inv" | "invsee")) {
                match words.next() {
                    Some(name) => runtime::with(|rt| rt.modules.inventory_tracker.report(name)),
                    None => vec!["Use .inv <player>".to_string()],
                }
            } else if let Some(v @ ("vclip" | "hclip")) = verb.as_deref() {
                vec![clip(game, v == "vclip", words.next())]
            } else if verb.as_deref() == Some("songs") {
                crate::game::remote::mors_tune::songs(game)
            } else if verb.as_deref() == Some("admin") {
                let rest: Vec<&str> = words.collect();
                crate::game::remote::mors_misc::admin_command(game, &rest)
            } else if verb.as_deref() == Some("swarm") {
                let rest = words.collect::<Vec<&str>>().join(" ");
                crate::game::mors_swarm::command(game, &rest)
            } else if matches!(verb.as_deref(), Some("seed" | "seedcracker")) {
                let rest: Vec<&str> = words.collect();
                crate::game::remote::mors_seed::command(game, &rest)
            } else if matches!(verb.as_deref(), Some("esp" | "seed_esp" | "hunt")) {
                let rest: Vec<&str> = words.collect();
                crate::game::remote::mors_seed_esp::command(game, &rest)
            } else if matches!(verb.as_deref(), Some("tunnel" | "stealth_tunnel" | "stealth_miner")) {
                let rest: Vec<&str> = words.collect();
                crate::game::remote::mors_tunnel::command(game, &rest)
            } else if matches!(verb.as_deref(), Some("chatlog" | "chat_log")) {
                let rest: Vec<&str> = words.collect();
                crate::game::mors_chatlog::command(game, &rest)
            } else if verb.as_deref() == Some("hud") && words.next().is_none() {
                crate::game::mors_gui::ask_editor();
                Vec::new()
            } else {
                runtime::with(|rt| rt.command(::mors::shared(), line))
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

/// `.vclip N` / `.hclip N`: the player moved N blocks up (down if negative) or ahead.
fn clip(game: &mut Game<'_>, vertical: bool, by: Option<&str>) -> String {
    let Some(n) = by.and_then(|b| b.parse::<f64>().ok()).filter(|n| n.is_finite() && n.abs() <= 10.0) else {
        return format!("Use .{} <blocks> (up to 10)", if vertical { "vclip" } else { "hclip" });
    };
    let yaw = f64::from(game.yaw).to_radians();
    let Some(p) = game.player.as_mut() else { return "Not in a world.".into() };
    if vertical {
        p.position.y += n;
    } else {
        p.position.x -= yaw.sin() * n;
        p.position.z += yaw.cos() * n;
    }
    format!("Moved {n} blocks {}", if vertical { "up" } else { "ahead" })
}

/// Better Chat on a line going out: refused if it gives the player's coordinates, else sent with
/// the prefix and suffix.
fn better_chat(game: &mut Game<'_>, message: &str) -> ControlFlow<()> {
    use ::mors::core::modules::better_chat as bc;
    let (on, coords, prefix, suffix) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(bc::ID),
            r.bool(bc::ID, "coords"),
            r.text(bc::ID, "prefix").to_owned(),
            r.text(bc::ID, "suffix").to_owned(),
        )
    });
    if !on {
        return ControlFlow::Continue(());
    }
    let at = game
        .player
        .as_ref()
        .map(|p| [p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32]);
    // Commands (a /tp, a /home set) go to the server, not to other players.
    if coords && !message.starts_with('/') && at.is_some_and(|at| bc::gives_coords(message, at)) {
        game.ui.chat.add_recent(message.trim());
        say(game, "Not sent: the line gives your coordinates (Better Chat).", 0xFF7070);
        return ControlFlow::Break(());
    }
    let out = bc::outgoing(message, &prefix, &suffix);
    if out == message {
        return ControlFlow::Continue(());
    }
    game.ui.chat.add_recent(message.trim());
    runtime::with(|rt| rt.set_passthrough(true));
    game.handle_chat_input(&out);
    runtime::with(|rt| rt.set_passthrough(false));
    ControlFlow::Break(())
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
        crate::game::remote::mors_seed::hud(game, batch, corners);
        crate::game::remote::mors_stealth::hud(game, batch, corners);
        crate::game::remote::mors_seed_esp::hud(game, batch, corners);
        // Boss Stack: how many bars each stacked one stands for, beside it.
        let counts = runtime::with(|rt| {
            let on = rt.registry.is_on(::mors::core::modules::boss_stack::ID);
            if on { rt.modules.boss_stack.labels() } else { Vec::new() }
        });
        for ([x, y], n) in counts {
            let label = format!("×{n}");
            let w = game.native_text_width(batch, &label);
            game.native_text(batch, &label, [x as f32 - 4.0 - w, y as f32 - 2.0], 0xFFFF_FFFF, false);
        }
    }
    crate::game::mors_hud::hud(game, batch);
}
