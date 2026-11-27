// Server modules, the game side: Plugin Scan. Added as `game::remote::mors_server`, inside the
// server client's own module, for its private fields. Reads only what the server sent.
use crate::game::Game;
use ::mors::core::modules::plugin_scan;
use ::mors::core::runtime;
use horizon_client::chat::ChatSource;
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

fn report(game: &mut Game<'_>, roots: &[String]) {
    let r = plugin_scan::scan(roots);
    for (i, line) in r.lines().into_iter().enumerate() {
        let color = match i {
            1 if !r.anticheats.is_empty() => RED,
            2 if !r.staff.is_empty() => AMBER,
            _ => GRAY,
        };
        say(game, &line, color);
    }
}

pub(in crate::game) fn packet(_game: &mut Game<'_>, packet: &Packet) {
    if let Packet::Login(_) = packet {
        runtime::with(|rt| rt.modules.plugin_scan_done = false);
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (on, on_join, done) = runtime::with(|rt| {
        (rt.registry.is_on(plugin_scan::ID), rt.registry.bool(plugin_scan::ID, "on_join"), rt.modules.plugin_scan_done)
    });
    if !on && !(on_join && !done) {
        return;
    }
    let Some(roots) = roots(game) else {
        if on {
            say(game, "No command list from this server yet.", GRAY);
            runtime::with(|rt| {
                let i = rt.registry.index(plugin_scan::ID).unwrap();
                rt.registry.set_on(i, false);
            });
        }
        return;
    };
    report(game, &roots);
    runtime::with(|rt| {
        rt.modules.plugin_scan_done = true;
        let i = rt.registry.index(plugin_scan::ID).unwrap();
        rt.registry.set_on(i, false);
    });
}
