// Anti Vanish, the game side: the player list looked at four times a second, the server's
// messages heard (read only), the news told on this screen alone, the HUD's list and flash.
// Added as `game::remote::mors_watch`, inside the server client's own module, for the list's
// private fields. Nothing goes to the server.
use crate::game::Game;
use ::mors::core::NoticeKind;
use ::mors::core::modules::anti_vanish as av;
use ::mors::core::runtime;
use horizon_client::chat::ChatSource;
use horizon_client::extras::Corner;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::HudBatch;
use horizon_client::scoreboard::comp_text;
use horizon_client::text::Text;
use horizon_protocol::packets::play::Clientbound as Packet;

/// Client ticks between looks at the list.
const EVERY: u32 = 5;
/// The HUD's lines at most.
const LINES: usize = 8;
/// Fewer others who left are no measure.
const EVIDENCE: u32 = 3;
const SPECTATOR: u32 = 0x8FD3FF;
const VANISHED: u32 = 0xFFB347;
const COME: u32 = 0xFF4040;
const GONE: u32 = 0x50E070;

/// Seconds since the first look.
fn now() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

fn on() -> bool {
    runtime::with(|rt| rt.registry.is_on(av::ID))
}

fn setting(name: &str) -> bool {
    runtime::with(|rt| rt.registry.bool(av::ID, name))
}

fn reset() {
    runtime::with(|rt| rt.modules.anti_vanish = av::State::default());
}

/// A play packet from the server, before the game handles it.
pub(in crate::game) fn packet(_game: &mut Game<'_>, packet: &Packet) {
    match packet {
        // Another server (a proxy's) sends its own list.
        Packet::Login(_) => reset(),
        Packet::Unknown(id, data) if *id == horizon_protocol::ids::play::clientbound::COMMAND_SUGGESTIONS && on() => {
            probe_answer(_game, data);
        }
        Packet::Sound(p) if on() && setting("sounds") => {
            if let Some(name) = _game.remote_sound_name(&p.sound) {
                heard(_game, &name, [f64::from(p.x) / 8.0, f64::from(p.y) / 8.0, f64::from(p.z) / 8.0]);
            }
        }
        Packet::SystemChat(p) if !p.overlay && on() => {
            let text = super::remote_text(&p.content);
            let kind = av::Said::of_key(text.translation_key());
            let now = now();
            runtime::with(|rt| rt.modules.anti_vanish.tracker.said(kind, text.plain(), now));
        }
        _ => {}
    }
}

/// The end of a client tick: the list looked at, the news told.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    // Name Protect: the player's own name, as the server knows it.
    if let Some(r) = game.remote.as_ref()
        && runtime::with(|rt| rt.modules.name_protect.own != r.profile_name)
    {
        let own = r.profile_name.clone();
        runtime::with(|rt| rt.modules.name_protect.own = own);
    }
    // Name Protect's Everyone: the player list's names, now and then.
    if let Some(r) = game.remote.as_ref()
        && runtime::with(|rt| {
            rt.modules.server_ticks % 20 == 0 && rt.registry.is_on(::mors::core::modules::name_protect::ID)
        })
    {
        let own = r.profile_name.clone();
        let listed: Vec<String> =
            r.tab_players.values().map(|p| p.name.clone()).filter(|n| !n.is_empty() && *n != own).collect();
        runtime::with(|rt| rt.modules.name_protect.listed = listed);
    }
    if !on() {
        reset();
        return;
    }
    if runtime::with(|rt| av::ring(&mut rt.modules.anti_vanish.rings)) {
        alarm(game);
    }
    let (Some(r), Some(player)) = (game.remote.as_ref(), game.player.as_ref()) else { return };
    let due = runtime::with(|rt| {
        let s = &mut rt.modules.anti_vanish;
        s.wait = s.wait.checked_sub(1).unwrap_or(EVERY - 1);
        s.wait == 0
    });
    if !due {
        return;
    }
    let me = [player.position.x, player.position.y, player.position.z];
    let list: Vec<av::Listed> = r
        .tab_players
        .values()
        .filter(|p| p.uuid != r.profile)
        .map(|p| av::Listed {
            uuid: p.uuid,
            name: p.name.clone(),
            shown: p.display_name.as_ref().map(|c| comp_text(c).plain()),
            mode: p.game_mode,
            listed: r.listed.contains(&p.uuid),
        })
        .collect();
    let sight: Vec<(u128, [f64; 3])> = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.kind.id == "minecraft:player")
        .filter_map(|m| Some((*r.level_players.get(&(m.id as i32))?, [m.position.x, m.position.y, m.position.z])))
        .collect();
    let now = now();
    let mut events = runtime::with(|rt| rt.modules.anti_vanish.tracker.look(now, me, &list, &sight));
    events.extend(invisible(game, me, now));
    for event in events {
        tell(game, event);
    }
    probe(game, now);
}

/// The Tab probe's request id: far from the chat screen's own.
const PROBE_ID: i32 = 31_337;
/// Seconds between probes.
const PROBE_EVERY: f64 = 10.0;

/// Every few seconds: the server asked to complete the probe command's player name.
fn probe(game: &mut Game<'_>, now: f64) {
    let (on, command) = runtime::with(|rt| {
        (rt.registry.bool(av::ID, "probe"), rt.registry.text(av::ID, "probe_command").trim().to_owned())
    });
    if !on || command.is_empty() || runtime::with(|rt| now - rt.modules.anti_vanish.sensors.probed < PROBE_EVERY) {
        return;
    }
    runtime::with(|rt| rt.modules.anti_vanish.sensors.probed = now);
    let mut w = horizon_protocol::buf::Writer::new();
    w.varint(PROBE_ID);
    w.string(&format!("/{} ", command.trim_start_matches('/')));
    game.send(horizon_protocol::packets::play::Serverbound::Unknown(
        horizon_protocol::ids::play::serverbound::COMMAND_SUGGESTION,
        w.data,
    ));
}

/// The server's completions: a name it knows that the player list does not hold is hidden.
fn probe_answer(game: &mut Game<'_>, data: &[u8]) {
    let Some((PROBE_ID, names)) = super::mors_server::suggestions(data) else { return };
    let Some(remote) = game.remote.as_ref() else { return };
    let listed: Vec<String> = remote.tab_players.values().map(|p| p.name.clone()).collect();
    let me = remote.tab_players.get(&remote.profile).map(|p| p.name.clone()).unwrap_or_default();
    let now = now();
    for name in av::hidden_names(&names, &listed, &me) {
        if runtime::with(|rt| rt.modules.anti_vanish.sensors.fresh(&format!("hidden:{name}"), now, 60.0)) {
            tell(game, av::Event::Hidden { name });
        }
    }
}

/// A sound from the server: a chest, a door, a lever where nobody is seen.
fn heard(game: &mut Game<'_>, sound: &str, at: [f64; 3]) {
    if !av::suspicious_sound(sound) {
        return;
    }
    let Some(p) = game.player.as_ref() else { return };
    let me = [p.position.x, p.position.y, p.position.z];
    let others: Vec<[f64; 3]> = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.alive())
        .map(|m| [m.position.x, m.position.y, m.position.z])
        .collect();
    let range = runtime::with(|rt| rt.registry.int(av::ID, "range")) as f64;
    if !av::unexplained(at, me, &others, range) {
        return;
    }
    let block = at.map(|v| v.floor() as i32);
    let key = format!("sound:{}:{}:{}", block[0] >> 2, block[1] >> 2, block[2] >> 2);
    if runtime::with(|rt| rt.modules.anti_vanish.sensors.fresh(&key, now(), 30.0)) {
        let dist = ((at[0] - me[0]).powi(2) + (at[1] - me[1]).powi(2) + (at[2] - me[2]).powi(2)).sqrt();
        let what = sound.rsplit(':').next().unwrap_or(sound).replace("block.", "").replace('_', " ");
        tell(game, av::Event::Sound { what, at: block, dist });
    }
}

/// Invisible players within range (the server still sends their bodies).
fn invisible(game: &Game<'_>, me: [f64; 3], now: f64) -> Vec<av::Event> {
    let (on, range) =
        runtime::with(|rt| (rt.registry.bool(av::ID, "invisible"), rt.registry.int(av::ID, "range") as f64));
    let Some(r) = game.remote.as_ref().filter(|_| on) else { return Vec::new() };
    let mut out = Vec::new();
    for m in game.mobs.iter().filter(|m| !m.removed && m.alive() && m.kind.id == "minecraft:player") {
        if !crate::game::mors_world::really_invisible(m) {
            continue;
        }
        let dist =
            ((m.position.x - me[0]).powi(2) + (m.position.y - me[1]).powi(2) + (m.position.z - me[2]).powi(2)).sqrt();
        let Some(uuid) = r.level_players.get(&(m.id as i32)) else { continue };
        if dist > range || *uuid == r.profile {
            continue;
        }
        let name = r.tab_players.get(uuid).map_or_else(|| format!("{uuid:032x}"), |p| p.name.clone());
        if runtime::with(|rt| rt.modules.anti_vanish.sensors.fresh(&format!("invisible:{name}"), now, 60.0)) {
            out.push(av::Event::Invisible { name, dist });
        }
    }
    out
}

fn near(text: String, dist: Option<f64>) -> String {
    match dist {
        Some(d) => ::mors::core::lang::trf(
            "{text}, {blocks} away",
            &[
                ("text", &text),
                ("blocks", &::mors::core::lang::trn(d.round().max(0.0) as usize, "{n} block", "{n} blocks")),
            ],
        ),
        None => text,
    }
}

fn tell(game: &mut Game<'_>, event: av::Event) {
    use ::mors::core::lang::{trf, trn};
    use av::Event as E;
    let vanished = setting("vanished");
    // Without the list's news, a spectator off it has just left.
    let event = match event {
        E::Vanished { name, spectator: true, .. } if !vanished => E::Quit { name },
        event => event,
    };
    let (text, color) = match &event {
        E::Entered { name, dist } => {
            (near(trf("{name} went into spectator mode", &[("name", name)]), *dist), SPECTATOR)
        }
        E::Arrived { name, silent: false } => (trf("{name} joined in spectator mode", &[("name", name)]), SPECTATOR),
        E::Arrived { name, silent: true } => {
            (trf("{name} joined in spectator mode without a join message", &[("name", name)]), VANISHED)
        }
        E::Left { name } => (trf("{name} left spectator mode", &[("name", name)]), SPECTATOR),
        E::Quit { name } => (trf("{name}, a spectator, left the game", &[("name", name)]), SPECTATOR),
        E::Vanished { name, dist, told, of, .. } => {
            let mut text =
                near(trf("{name} vanished from the player list without a leave message", &[("name", name)]), *dist);
            if *of >= EVIDENCE {
                text = trf(
                    "{text} ({told} of {of} others who left had one)",
                    &[("text", &text), ("told", &told.to_string()), ("of", &of.to_string())],
                );
            }
            (text, VANISHED)
        }
        E::Back { name } => (trf("{name} is back on the list without a join message", &[("name", name)]), VANISHED),
        E::Hidden { name } => {
            (trf("{name} is online but hidden from the player list (Tab probe)", &[("name", name)]), COME)
        }
        E::Sound { what, at, dist } => (
            trf(
                "{what} at {x} {y} {z} with nobody there, {blocks} away",
                &[
                    ("what", what),
                    ("x", &at[0].to_string()),
                    ("y", &at[1].to_string()),
                    ("z", &at[2].to_string()),
                    ("blocks", &trn(dist.round().max(0.0) as usize, "{n} block", "{n} blocks")),
                ],
            ),
            VANISHED,
        ),
        E::Invisible { name, dist } => (
            trf(
                "{name} is invisible, {blocks} away",
                &[("name", name), ("blocks", &trn(dist.round().max(0.0) as usize, "{n} block", "{n} blocks"))],
            ),
            COME,
        ),
    };
    if matches!(event, E::Vanished { .. } | E::Back { .. }) && !vanished {
        return;
    }
    let come = matches!(event, E::Entered { .. } | E::Arrived { .. } | E::Hidden { .. } | E::Invisible { .. });
    let gone = matches!(event, E::Left { .. } | E::Quit { .. } | E::Vanished { spectator: true, .. });
    if setting("flash") && (come || gone) {
        let new = av::Flash { come, text: text.clone(), at: now() };
        runtime::with(|rt| {
            let s = &mut rt.modules.anti_vanish;
            s.flash = Some(av::flash_after(s.flash.take(), new));
        });
    }
    if setting("sound") {
        if come {
            runtime::with(|rt| rt.modules.anti_vanish.rings = av::RINGS.to_vec());
        } else {
            loud(game, "minecraft:block.note_block.bass", 0.8);
            loud(game, "minecraft:block.note_block.bell", 0.6);
        }
    }
    if setting("chat") {
        game.add_chat_line(Text::literal(format!("Mors › {text}")).with_color(color), ChatSource::Client);
    } else {
        let kind = if come { NoticeKind::Bad } else { NoticeKind::Warn };
        runtime::with(|rt| rt.registry.notify(kind, text));
    }
}

/// A sound at full volume, whatever the sliders of its own category: only the master one counts.
fn loud(game: &mut Game<'_>, sound: &str, pitch: f32) {
    let seed = game.audio.next_sound_seed();
    game.audio.play_on_seeded(horizon_client::sound_engine::MASTER, sound, None, 1.0, pitch, seed);
}

/// One ring of the alarm: a volume past 1 counts as 1, so it is several sounds at once.
fn alarm(game: &mut Game<'_>) {
    for (sound, pitch) in [
        ("minecraft:block.bell.use", 1.0),
        ("minecraft:block.bell.use", 1.5),
        ("minecraft:block.note_block.pling", 1.4),
        ("minecraft:block.note_block.pling", 2.0),
        ("minecraft:block.note_block.bit", 1.4),
    ] {
        loud(game, sound, pitch);
    }
}

/// The screen's edges light up red (a spectator came) or green (one is gone) and fade.
fn flash(game: &Game<'_>, batch: &mut HudBatch) {
    let Some(f) = runtime::with(|rt| {
        rt.modules.anti_vanish.flash.as_ref().map(|f| av::Flash { come: f.come, text: f.text.clone(), at: f.at })
    }) else {
        return;
    };
    let Some(strength) = f.strength(now()) else {
        runtime::with(|rt| rt.modules.anti_vanish.flash = None);
        return;
    };
    let rgb = if f.come { COME } else { GONE };
    let alpha = (176.0 * strength) as u32;
    let (edge, soft) = (rgb | alpha << 24, rgb | (alpha / 3) << 24);
    let (w, h) = (batch.width, batch.height);
    let t = 10.0;
    for (r, c) in [
        ([0.0, 0.0, w, t], edge),
        ([0.0, h - t, w, t], edge),
        ([0.0, t, t, h - 2.0 * t], edge),
        ([w - t, t, t, h - 2.0 * t], edge),
        ([t, t, w - 2.0 * t, h - 2.0 * t], soft),
    ] {
        game.native_fill(batch, r, c);
    }
    let tw = game.native_text_width(batch, &f.text);
    let (x, y) = (((w - tw) / 2.0).floor(), (h / 2.0).floor() - 66.0);
    game.native_fill(batch, [x - 4.0, y - 3.0, tw + 8.0, 14.0], 0xC000_0000);
    game.native_text(batch, &f.text, [x, y], 0xFF00_0000 | rgb, false);
}

/// Who is watching out of sight, for the HUD's element.
pub(in crate::game) fn watching(game: &Game<'_>) -> Vec<(String, bool, Option<u64>)> {
    if !on() || game.remote.is_none() || !setting("list") {
        return Vec::new();
    }
    let (now, tab) = (now(), setting("vanished"));
    let lines = runtime::with(|rt| rt.modules.anti_vanish.tracker.lines(now, tab));
    lines.into_iter().take(LINES).map(|l| (l.name, l.vanished, l.secs)).collect()
}

/// The flash, and the list in the top left corner while the HUD (which has the list as an element
/// of its own) is off.
pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut Corners) {
    if !on() || game.remote.is_none() || game.player.is_none() {
        return;
    }
    if setting("flash") {
        flash(game, batch);
    }
    if !setting("list") || runtime::with(|rt| rt.registry.is_on(::mors::core::modules::hud::ID)) {
        return;
    }
    let now = now();
    let tab = setting("vanished");
    let lines = runtime::with(|rt| rt.modules.anti_vanish.tracker.lines(now, tab));
    if lines.is_empty() || !game.native_corner_shown(Corner::TopLeft) {
        return;
    }
    let mut rows = vec![(::mors::core::lang::tr("Watching").into_owned(), 0xFFFFFF)];
    for l in lines.iter().take(LINES) {
        let mut text = if l.vanished {
            ::mors::core::lang::trf("{name} (vanished)", &[("name", &l.name)])
        } else {
            l.name.clone()
        };
        if let Some(secs) = l.secs {
            text = format!("{text}  {}", av::clock(secs));
        }
        rows.push((text, if l.vanished { VANISHED } else { SPECTATOR }));
    }
    if lines.len() > LINES {
        rows.push((format!("+{}", lines.len() - LINES), 0xB0B0B8));
    }
    let w = rows.iter().map(|(t, _)| game.native_text_width(batch, t)).fold(0.0, f32::max) + 6.0;
    let h = rows.len() as f32 * 10.0 + 4.0;
    let (x, y) = corners.place(Corner::TopLeft, w, h);
    game.native_fill(batch, [x, y, w, h], 0x8000_0000);
    for (i, (text, rgb)) in rows.iter().enumerate() {
        game.native_text(batch, text, [x + 3.0, y + 3.0 + i as f32 * 10.0], 0xFF00_0000 | rgb, false);
    }
}

/// Whether the server's player list has `uuid`. It never takes the runtime, so it is safe inside
/// `runtime::with` (`tab` is not: it resolves a latency of 0 through the runtime, and that lock
/// is not re-entrant).
pub(in crate::game) fn listed(game: &Game<'_>, uuid: u128) -> bool {
    game.remote.as_ref().is_some_and(|r| r.tab_players.contains_key(&uuid))
}

/// A listed player's latency (ms) and game mode, for Nametags.
pub(in crate::game) fn tab(game: &Game<'_>, uuid: u128) -> Option<(i32, i32)> {
    let t = game.remote.as_ref()?.tab_players.get(&uuid)?;
    let lat = if t.latency > 0 {
        t.latency
    } else {
        runtime::with(|rt| rt.modules.tab_pings.resolve(uuid, t.latency, rt.modules.own_ping))
    };
    Some((lat, t.game_mode))
}
