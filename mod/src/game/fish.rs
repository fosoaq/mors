// Auto Fish, the game side. Added as `game::remote::mors_fish`, inside the server client's own
// module, so the rod is used exactly as the right mouse button uses it (`remote_use_item`: the
// UseItem packet, the swing, the hand's dip). Every window is a server's client, single player too.
use crate::game::{Game, Screen};
use ::mors::core::NoticeKind;
use ::mors::core::modules::auto_fish as af;
use ::mors::core::runtime;
use horizon_client::first_person::Hand;
use horizon_client::items::ItemStack;

const ROD: &str = "minecraft:fishing_rod";

/// A stack's durability left; one that does not wear has all of it.
fn durability(game: &Game<'_>, stack: Option<&ItemStack>) -> u32 {
    let Some(stack) = stack else { return 0 };
    let max = horizon_items::durability::stack_max_damage(game.items(), stack);
    if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(stack.damage) }
}

fn rod_hand(game: &Game<'_>) -> Option<Hand> {
    if game.main_hand_rod() {
        Some(Hand::Main)
    } else if game.offhand.as_ref().is_some_and(|s| &*s.item == ROD) {
        Some(Hand::Off)
    } else {
        None
    }
}

/// The player's own hook, from what the server told of it.
fn line(game: &Game<'_>) -> af::Line {
    let Some(status) = game.hook_status() else { return af::Line::None };
    if status["state"].as_str().is_some_and(|s| s.starts_with("Hooked")) {
        af::Line::Hooked
    } else if status["nibble"].as_i64().is_some_and(|n| n > 0) {
        af::Line::Biting
    } else {
        af::Line::Out
    }
}

fn use_rod(game: &mut Game<'_>, hand: Hand) {
    game.use_delay = 4;
    if game.remote_use_item(hand) {
        game.heights.item_used(hand);
    }
}

/// The end of each client tick: one step of the fisher, and what it asks.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    if game.remote.is_none() {
        return;
    }
    let (on, o, switch) = runtime::with(|rt| {
        (rt.registry.is_on(af::ID), af::Options::from(&rt.registry), rt.registry.bool(af::ID, "auto_switch"))
    });
    let active = on && game.player.is_some() && game.screen != Screen::Dead && game.screen == Screen::Playing;
    // Auto switch: a rod from the hotbar when the hands hold none.
    if active && o.auto_cast && switch && rod_hand(game).is_none() {
        let rods: Vec<Option<u32>> = (0..9)
            .map(|slot| game.stack_in(slot).filter(|s| &*s.item == ROD).map(|s| durability(game, Some(s))))
            .collect();
        if let Some(slot) = af::best_rod(&rods, o.min_durability) {
            game.selected = slot;
        }
    }
    let hand = rod_hand(game);
    let held = hand.map(|h| match h {
        Hand::Main => game.held(),
        Hand::Off => game.offhand.as_ref(),
    });
    let seen = af::Seen {
        active,
        rod: hand.is_some(),
        durability: held.map_or(0, |s| durability(game, s)),
        line: if active { line(game) } else { af::Line::None },
    };
    let (act, caught, before) = runtime::with(|rt| {
        let f = &mut rt.modules.auto_fish;
        let before = f.caught;
        let act = f.step(&o, seen);
        (act, f.caught, before)
    });
    if caught > before {
        runtime::with(|rt| {
            rt.registry.notify(NoticeKind::Good, ::mors::core::lang::trf("Caught {n}", &[("n", &caught.to_string())]))
        });
    }
    match (act, hand) {
        (af::Act::Reel | af::Act::Cast, Some(hand)) => use_rod(game, hand),
        (af::Act::RodWorn, _) => runtime::with(|rt| {
            rt.registry
                .notify(NoticeKind::Warn, ::mors::core::lang::tr("Auto Fish: the rod is nearly broken").into_owned())
        }),
        _ => {}
    }
}
