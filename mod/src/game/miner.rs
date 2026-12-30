// Infinity Miner, the game side: reads the tool and the inventory and tells the Baritone mod what to mine, as a chat
// command (`/b mine ...`, which that mod answers; nothing reaches the server). Added as `game::mors_miner`.
use crate::game::Game;
use crate::game::remote::mors_seed_ores as seed_ores;
use ::mors::core::modules::infinity_miner as im;
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;
use ::mors::core::seed_ores as ores;
use horizon_items::items::ItemStack;

/// Looks once every this many ticks.
const EVERY: u32 = 10;
/// The longest it waits for the seed's ores before setting off without them.
const WAIT: u32 = 300;

/// The Baritone mod is in the game's mod list.
pub(in crate::game) fn baritone_installed(game: &Game<'_>) -> bool {
    game.settings.mods.installed.iter().any(|m| m.id == "baritone")
}

/// Sends a command line to Baritone, without the slash.
pub(in crate::game) fn baritone_cmd(game: &mut Game<'_>, line: &str) {
    send(game, line);
}

/// A command line to the client's mods, without the slash: not as typed in chat, which would join what the up arrow
/// recalls. `passthrough` keeps Mors' own parser out of it.
fn send(game: &mut Game<'_>, line: &str) {
    runtime::with(|rt| rt.set_passthrough(true));
    let mut ran = false;
    game.native_command(line, &mut ran);
    runtime::with(|rt| rt.set_passthrough(false));
}

fn tool_percent(game: &Game<'_>) -> Option<f64> {
    // The selected slot first, then the rest of the hotbar and the inventory: the first pickaxe read.
    let order = std::iter::once(game.selected).chain((0..36).filter(|i| *i != game.selected));
    for i in order {
        let Some(s) = game.slot_view(i) else { continue };
        if !s.item.to_string().ends_with("_pickaxe") {
            continue;
        }
        let max = horizon_items::durability::stack_max_damage(game.items(), &s);
        if max == 0 {
            return None;
        }
        return Some(f64::from(max.saturating_sub(s.damage)) * 100.0 / f64::from(max));
    }
    None
}

fn full(game: &Game<'_>) -> bool {
    (0..36).all(|i| game.slot_view(i).is_some_and(|s: ItemStack| s.count > 0))
}

fn stop(game: &mut Game<'_>) {
    let sent = runtime::with(|rt| std::mem::take(&mut rt.modules.infinity_miner.mode).is_some());
    if sent {
        send(game, "b stop");
    }
    runtime::with(|rt| {
        rt.modules.infinity_miner.home = None;
        rt.modules.infinity_miner.finished = false;
        rt.modules.infinity_miner.ticks = 0;
        rt.modules.infinity_miner.hinted.clear();
        rt.modules.infinity_miner.waited = 0;
    });
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let on = runtime::with(|rt| rt.registry.is_on(im::ID));
    if !on {
        stop(game);
        return;
    }
    if game.player.is_none() || !game.playing() {
        return;
    }
    if !baritone_installed(game) {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(im::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry.notify(
                NoticeKind::Warn,
                ::mors::core::lang::tr("Infinity Miner needs the Baritone mod (install it from the mod list)")
                    .into_owned(),
            );
        });
        return;
    }
    let due = runtime::with(|rt| {
        let s = &mut rt.modules.infinity_miner;
        s.ticks += 1;
        s.ticks == 1 || s.ticks % EVERY == 0
    });
    if !due {
        return;
    }
    let (finished, mode, home, o) = runtime::with(|rt| {
        let r = &rt.registry;
        let o = (
            r.list(im::ID, "blocks").to_vec(),
            r.bool(im::ID, "repair"),
            r.list(im::ID, "repair_blocks").to_vec(),
            f64::from(r.int(im::ID, "repair_below") as i32),
            f64::from(r.int(im::ID, "mine_above") as i32),
            r.choice(im::ID, "when_full").to_owned(),
            r.bool(im::ID, "by_seed"),
        );
        let s = &rt.modules.infinity_miner;
        (s.finished, s.mode, s.home, o)
    });
    if finished {
        return;
    }
    let (blocks, repair, repair_blocks, below, above, when_full, by_seed) = o;
    let feet = game
        .player
        .as_ref()
        .map(|p| [p.position.x.floor() as i32, p.position.y.floor() as i32, p.position.z.floor() as i32]);
    if home.is_none() {
        runtime::with(|rt| rt.modules.infinity_miner.home = feet);
    }
    if full(game) {
        let home = home.or(feet);
        runtime::with(|rt| {
            rt.modules.infinity_miner.finished = true;
            rt.modules.infinity_miner.mode = None;
        });
        match when_full.as_str() {
            "Walk home" if home.is_some() => {
                let h = home.unwrap_or([0, 0, 0]);
                send(game, &format!("b goto {} {} {}", h[0], h[1], h[2]));
                runtime::with(|rt| {
                    rt.registry.notify(
                        NoticeKind::Info,
                        ::mors::core::lang::tr("Infinity Miner: inventory full, walking home").into_owned(),
                    )
                });
            }
            "Log out" => {
                send(game, "b stop");
                let _ = game.disconnect(Some(horizon_client::text::Text::literal(
                    ::mors::core::lang::tr("Infinity Miner: the inventory is full").into_owned(),
                )));
            }
            _ => {
                send(game, "b stop");
                runtime::with(|rt| {
                    rt.registry
                        .notify(NoticeKind::Info, ::mors::core::lang::tr("Infinity Miner: inventory full").into_owned())
                });
            }
        }
        return;
    }
    let want = im::next_mode(mode.unwrap_or(im::Mode::Target), tool_percent(game), repair, below, above);
    let list = if want == im::Mode::Target { &blocks } else { &repair_blocks };
    if mode != Some(want) {
        // Set off once the seed's ores around are known: with nothing in sight Baritone would wander off instead.
        if by_seed && seed_ores::pending(game) && runtime::with(|rt| rt.modules.infinity_miner.waited < WAIT) {
            runtime::with(|rt| rt.modules.infinity_miner.waited += EVERY);
            return;
        }
        let Some(line) = im::command(list) else {
            runtime::with(|rt| {
                rt.registry.notify(
                    NoticeKind::Warn,
                    ::mors::core::lang::tr("Infinity Miner: the block list is empty or has an invalid name")
                        .into_owned(),
                );
                rt.modules.infinity_miner.mode = Some(want);
            });
            return;
        };
        send(game, &line);
        runtime::with(|rt| {
            rt.modules.infinity_miner.mode = Some(want);
            // `mine` starts afresh: Baritone has no places now.
            rt.modules.infinity_miner.hinted.clear();
            rt.modules.infinity_miner.waited = 0;
            if want == im::Mode::Repair {
                rt.registry.notify(
                    NoticeKind::Info,
                    ::mors::core::lang::tr("Infinity Miner: repairing the tool").into_owned(),
                );
            }
        });
    }
    hint(game, list, by_seed);
}

/// Hands Baritone the nearest places the seed predicts for `list`, when they changed.
fn hint(game: &mut Game<'_>, list: &[String], by_seed: bool) {
    let places = if by_seed { seed_ores::nearest(game, list, ores::HINTS) } else { Vec::new() };
    let places: Vec<[i32; 3]> = places.into_iter().map(|(at, _)| at).collect();
    let mut sorted = places.clone();
    sorted.sort_unstable();
    if runtime::with(|rt| rt.modules.infinity_miner.hinted == sorted) {
        return;
    }
    send(game, &ores::hint_command(&places));
    runtime::with(|rt| rt.modules.infinity_miner.hinted = sorted);
}
