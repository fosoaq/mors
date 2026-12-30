// Server modules, the game side: Plugin Scan, Staff Alert, Base Guard. Added as `game::remote::mors_server`, inside the
// server client's own module, for its private fields. Reads only what the server sent.
use crate::game::Game;
use ::mors::core::NoticeKind;
use ::mors::core::modules::{base_guard, plugin_scan, staff};
use ::mors::core::runtime;
use horizon_client::chat::ChatSource;
use horizon_client::extras::Corner;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::HudBatch;
use horizon_client::scoreboard::comp_text;
use horizon_client::text::Text;
use horizon_protocol::packets::play::Clientbound as Packet;

const GRAY: u32 = 0xB8BCCB;
const RED: u32 = 0xFF6B7A;
const AMBER: u32 = 0xFFC870;

/// The root commands of the tree the server sent.
fn roots(game: &Game<'_>) -> Option<Vec<String>> {
    let r = game.remote.as_ref()?;
    if !r.chat_tree_received {
        return None;
    }
    let nodes = &r.chat_tree.nodes;
    let root = nodes.iter().find(|n| matches!(n.kind, horizon_command::NodeKind::Root))?;
    Some(
        root.children
            .iter()
            .filter_map(|&i| match &nodes.get(i)?.kind {
                horizon_command::NodeKind::Literal(name) => Some(name.clone()),
                _ => None,
            })
            .collect(),
    )
}

fn say(game: &mut Game<'_>, text: &str, color: u32) {
    game.add_chat_line(Text::literal(format!("Mors › {text}")).with_color(color), ChatSource::Client);
}

fn report(game: &mut Game<'_>, r: &plugin_scan::Report) {
    for (i, line) in r.lines().into_iter().enumerate() {
        let color = match i {
            1 if !r.anticheats.is_empty() => RED,
            2 if !r.staff.is_empty() => AMBER,
            _ => GRAY,
        };
        say(game, &line, color);
    }
}

/// The completions a suggestions answer carries: its id and the texts.
pub(in crate::game) fn suggestions(data: &[u8]) -> Option<(i32, Vec<String>)> {
    let mut r = horizon_protocol::buf::Reader::new(data);
    (|| {
        let id = r.varint()?;
        let (_start, _len) = (r.varint()?, r.varint()?);
        let n = r.count(4096)?;
        let mut out = Vec::new();
        for _ in 0..n {
            out.push(r.string(32767)?);
            if r.bool()? {
                r.nbt()?;
            }
        }
        horizon_protocol::Result::Ok((id, out))
    })()
    .ok()
}

fn now() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

pub(in crate::game) fn packet(_game: &mut Game<'_>, packet: &Packet) {
    if let Packet::Unknown(id, data) = packet
        && *id == horizon_protocol::ids::play::clientbound::COMMAND_SUGGESTIONS
        && let Some((id, names)) = suggestions(data)
    {
        runtime::with(|rt| {
            if let Some(p) = rt.modules.plugin_probe.as_mut() {
                p.answer(id, &names);
            }
        });
    }
    if let Packet::Login(_) = packet {
        runtime::with(|rt| {
            rt.modules.plugin_scan_done = false;
            rt.modules.plugin_probe = None;
            rt.modules.staff = staff::Tracker::default();
            rt.modules.base_guard = base_guard::Guard::default();
        });
    }
}

/// Client ticks between looks at the list.
const EVERY: u64 = 10;
const STAFF: u32 = 0xFF8A65;

fn ping(game: &mut Game<'_>, pitch: f32) {
    let seed = game.audio.next_sound_seed();
    game.audio.play_on_seeded(
        horizon_client::sound_engine::MASTER,
        "minecraft:block.note_block.pling",
        None,
        1.0,
        pitch,
        seed,
    );
}

/// Staff Alert and Base Guard: the list and who is in sight, every half second.
fn watch(game: &mut Game<'_>) {
    let tick = runtime::with(|rt| {
        rt.modules.server_ticks += 1;
        rt.modules.server_ticks
    });
    if tick % EVERY != 0 {
        return;
    }
    let (staff_on, guard_on) = runtime::with(|rt| (rt.registry.is_on(staff::ID), rt.registry.is_on(base_guard::ID)));
    if !staff_on && !guard_on {
        return;
    }
    let (Some(r), Some(me)) = (game.remote.as_ref(), game.player.as_ref()) else { return };
    let me = [me.position.x, me.position.y, me.position.z];
    let dist = |p: [f64; 3]| ((p[0] - me[0]).powi(2) + (p[1] - me[1]).powi(2) + (p[2] - me[2]).powi(2)).sqrt();
    // Players in sight: UUID, name, distance.
    let sight: Vec<(u128, String, f64)> = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.kind.id == "minecraft:player")
        .filter_map(|m| {
            let uuid = *r.level_players.get(&(m.id as i32))?;
            let name = r.tab_players.get(&uuid).map(|p| p.name.clone())?;
            Some((uuid, name, dist([m.position.x, m.position.y, m.position.z])))
        })
        .filter(|(uuid, ..)| *uuid != r.profile)
        .collect();
    let players: Vec<staff::Player> = r
        .tab_players
        .values()
        .filter(|p| p.uuid != r.profile)
        .map(|p| staff::Player {
            uuid: p.uuid,
            name: p.name.clone(),
            shown: p.display_name.as_ref().map(|c| comp_text(c).plain()),
        })
        .collect();

    let mut lines: Vec<(String, u32)> = Vec::new();
    let mut sound = false;
    let mut leave = None;
    runtime::with(|rt| {
        let reg = &rt.registry;
        if staff_on {
            let names = reg.list(staff::ID, "names").to_vec();
            let ranks = reg.list(staff::ID, "ranks").to_vec();
            let near = reg.float(staff::ID, "near");
            let crew: Vec<staff::Player> =
                players.iter().filter(|p| staff::is_staff(p, &names, &ranks)).cloned().collect();
            let seen: Vec<(u128, f64)> = sight.iter().map(|(u, _, d)| (*u, *d)).collect();
            for e in rt.modules.staff.look(&crew, &seen, near) {
                lines.push(match e {
                    staff::Event::Joined(n) => {
                        (::mors::core::lang::trf("Staff online: {name}", &[("name", &n)]), STAFF)
                    }
                    staff::Event::Left(n) => (::mors::core::lang::trf("Staff left: {name}", &[("name", &n)]), GRAY),
                    staff::Event::Near { name, dist } => (
                        ::mors::core::lang::trf(
                            "Staff near: {name}, {blocks}",
                            &[
                                ("name", &name),
                                (
                                    "blocks",
                                    &::mors::core::lang::trn(dist.round().max(0.0) as usize, "{n} block", "{n} blocks"),
                                ),
                            ],
                        ),
                        RED,
                    ),
                });
                sound |= reg.bool(staff::ID, "sound");
            }
        }
        if guard_on {
            let strangers: Vec<(String, f64)> = sight
                .iter()
                .filter(|(u, n, _)| !reg.is_friend(n, Some(&format!("{u:032x}"))))
                .map(|(_, n, d)| (n.clone(), *d))
                .collect();
            let range = reg.float(base_guard::ID, "range");
            for (name, d) in rt.modules.base_guard.look(&strangers, range) {
                lines.push((
                    ::mors::core::lang::trf(
                        "Base Guard: {name} is {blocks} away",
                        &[
                            ("name", &name),
                            (
                                "blocks",
                                &::mors::core::lang::trn(d.round().max(0.0) as usize, "{n} block", "{n} blocks"),
                            ),
                        ],
                    ),
                    RED,
                ));
                sound |= reg.bool(base_guard::ID, "sound");
                if reg.bool(base_guard::ID, "leave") {
                    leave = Some(name);
                }
            }
        }
    });
    for (text, color) in &lines {
        say(game, text, *color);
    }
    if sound {
        ping(game, 0.7);
        ping(game, 1.4);
    }
    if let Some(name) = leave {
        runtime::with(|rt| {
            rt.registry.notify(NoticeKind::Bad, ::mors::core::lang::trf("Left: {name} came near", &[("name", &name)]))
        });
        let _ = game.leave_server(Some(Text::literal(::mors::core::lang::trf(
            "Mors Base Guard: {name} came near",
            &[("name", &name)],
        ))));
    }
}

/// The staff online, under Anti Vanish's list.
pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut Corners) {
    let names = runtime::with(|rt| {
        (rt.registry.is_on(staff::ID) && rt.registry.bool(staff::ID, "list")).then(|| rt.modules.staff.online())
    });
    let Some(names) = names.filter(|n| !n.is_empty()) else { return };
    if game.remote.is_none() || !game.native_corner_shown(Corner::TopLeft) {
        return;
    }
    let mut rows = vec![(::mors::core::lang::trf("Staff online: {n}", &[("n", &names.len().to_string())]), 0xFFFFFF)];
    rows.extend(names.into_iter().take(8).map(|n| (n, STAFF)));
    let w = rows.iter().map(|(t, _)| game.native_text_width(batch, t)).fold(0.0, f32::max) + 6.0;
    let h = rows.len() as f32 * 10.0 + 4.0;
    let (x, y) = corners.place(Corner::TopLeft, w, h);
    game.native_fill(batch, [x, y, w, h], 0x8000_0000);
    for (i, (text, rgb)) in rows.iter().enumerate() {
        game.native_text(batch, text, [x + 3.0, y + 3.0 + i as f32 * 10.0], 0xFF00_0000 | rgb, false);
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    watch(game);
    let (on, on_join, done) = runtime::with(|rt| {
        (rt.registry.is_on(plugin_scan::ID), rt.registry.bool(plugin_scan::ID, "on_join"), rt.modules.plugin_scan_done)
    });
    if !on && !(on_join && !done) {
        return;
    }
    let Some(roots) = roots(game) else {
        if on {
            say(game, &::mors::core::lang::tr("No command list from this server yet."), GRAY);
            runtime::with(|rt| {
                let i = rt.registry.index(plugin_scan::ID).unwrap();
                rt.registry.set_on(i, false);
            });
        }
        return;
    };
    // Active: the probe's requests one each other tick, the report once they are answered.
    let active = runtime::with(|rt| rt.registry.bool(plugin_scan::ID, "active"));
    let probe = if active {
        let now = now();
        let ask = runtime::with(|rt| {
            let p = rt.modules.plugin_probe.get_or_insert_with(|| plugin_scan::Probe::new(now));
            let tick = (now * 10.0) as u64 % 2 == 0;
            (if tick { p.next_request() } else { None }, p.done(now))
        });
        if let (Some((id, text)), _) = &ask {
            let mut w = horizon_protocol::buf::Writer::new();
            w.varint(*id);
            w.string(text);
            game.send(horizon_protocol::packets::play::Serverbound::Unknown(
                horizon_protocol::ids::play::serverbound::COMMAND_SUGGESTION,
                w.data,
            ));
        }
        if !ask.1 {
            return;
        }
        runtime::with(|rt| rt.modules.plugin_probe.take())
    } else {
        None
    };
    let r = match &probe {
        Some(p) => plugin_scan::scan_with(&roots, p),
        None => plugin_scan::scan(&roots),
    };
    report(game, &r);
    runtime::with(|rt| {
        rt.modules.plugin_scan_done = true;
        let i = rt.registry.index(plugin_scan::ID).unwrap();
        rt.registry.set_on(i, false);
    });
}
