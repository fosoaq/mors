//! What the player is told: where the crack stands and what to do next. Free of game types.

use super::{CrackStatus, DIM_END, DIM_NETHER, DIM_OVERWORLD, SeedState, crack};
use crate::lang::{tr, trf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    NoWorld,
    /// The server sends no seed hash.
    Hidden,
    Known,
    Cracking,
    Collecting,
    /// The search ended with too many seeds to tell.
    TooMany,
    /// The search ended with none.
    NoSeed,
}

/// One line of the checklist.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub done: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub stage: Stage,
    /// 0 to 100.
    pub percent: u32,
    pub headline: String,
    /// The HUD's one line; empty when the seed is known or nothing applies.
    pub hud: String,
    pub steps: Vec<Step>,
    /// What to do next.
    pub next: String,
}

/// Bits a typical structure adds, for "about N more".
const TYPICAL_BITS: f64 = 7.0;

fn more(missing: f64) -> String {
    ((missing / TYPICAL_BITS).ceil().max(1.0) as u32).to_string()
}

pub fn advise(state: &SeedState) -> Advice {
    let mut out = Advice {
        stage: Stage::NoWorld,
        percent: 0,
        headline: tr("Join a world or a server to start.").into_owned(),
        hud: String::new(),
        steps: Vec::new(),
        next: String::new(),
    };
    if state.hidden {
        out.stage = Stage::Hidden;
        out.headline = tr("This server hides its seed hash, so the seed can't be cracked here.").into_owned();
        out.next = tr("If you know the seed, type it below.").into_owned();
        return out;
    }
    let Some(world) = state.current_world() else {
        return out;
    };
    if let Some(seed) = world.seed {
        out.stage = Stage::Known;
        out.percent = 100;
        out.headline = trf("Seed found: {seed}", &[("seed", &seed.to_string())]);
        return out;
    }
    let clues = world.clues();
    let plan = crack::plan(&world.pillars, &clues);
    let pillar_route = plan.pillar_route >= plan.lift_route;
    out.percent = (plan.progress * 100.0).floor() as u32;
    out.stage = Stage::Collecting;

    let seen = plan.seen.to_string();
    if pillar_route {
        out.steps.push(Step {
            done: plan.seen >= crack::PILLARS_SEEN_MIN,
            text: trf(
                "End pillars read: {seen} of 10 (at least {min} needed)",
                &[("seen", &seen), ("min", &crack::PILLARS_SEEN_MIN.to_string())],
            ),
        });
        out.steps.push(Step {
            done: plan.bits >= plan.needed,
            text: trf(
                "Structure clues: {bits} of {needed} bits",
                &[("bits", &format!("{:.0}", plan.bits)), ("needed", &format!("{:.0}", plan.needed))],
            ),
        });
    } else {
        out.steps.push(Step {
            done: plan.lifted >= crack::LIFT_BITS_NEEDED,
            text: trf(
                "Temples, huts and igloos: {bits} of {needed} low seed bits",
                &[("bits", &plan.lifted.to_string()), ("needed", &crack::LIFT_BITS_NEEDED.to_string())],
            ),
        });
        out.steps.push(Step {
            done: plan.bits >= crack::LIFT_ALL_BITS_NEEDED,
            text: trf(
                "Structure clues: {bits} of {needed} bits",
                &[("bits", &format!("{:.0}", plan.bits)), ("needed", &format!("{:.0}", crack::LIFT_ALL_BITS_NEEDED))],
            ),
        });
    }

    let short = if pillar_route && plan.seen < crack::PILLARS_SEEN_MIN {
        trf("End pillars {seen}/10", &[("seen", &seen)])
    } else {
        trf(
            "{bits}/{needed} bits",
            &[
                ("bits", &format!("{:.0}", plan.bits)),
                ("needed", &format!("{:.0}", if pillar_route { plan.needed } else { crack::LIFT_ALL_BITS_NEEDED })),
            ],
        )
    };
    let percent = out.percent.to_string();

    out.next = if pillar_route && plan.seen < crack::PILLARS_SEEN_MIN {
        if state.dim == DIM_END {
            trf("Look at the obsidian pillars on the main island: {seen} of 10 read.", &[("seen", &seen)])
        } else {
            tr("Go to the End: its ten obsidian pillars give the first 16 bits of the seed.").into_owned()
        }
    } else if !pillar_route && plan.lifted < crack::LIFT_BITS_NEEDED {
        tr("Find desert temples, igloos, swamp huts or jungle temples; each one narrows the seed a lot.").into_owned()
    } else {
        let target = if pillar_route { plan.needed } else { crack::LIFT_ALL_BITS_NEEDED };
        let n = more((target - plan.bits).max(1.0));
        let at = match state.dim {
            DIM_END => "Find End cities: fly over the outer islands. About {n} more structures.",
            DIM_NETHER => "Find nether fortresses and bastions. About {n} more structures.",
            DIM_OVERWORLD => "Find temples, huts, igloos, ocean monuments or mineshafts. About {n} more structures.",
            _ => "Find more structures in the End, the Nether or the Overworld. About {n} more.",
        };
        trf(at, &[("n", &n)])
    };

    match &state.crack {
        Some(CrackStatus::Running(p)) => {
            out.stage = Stage::Cracking;
            out.percent = (p * 100.0).floor() as u32;
            out.headline = trf("Cracking the seed: {percent}%", &[("percent", &out.percent.to_string())]);
            out.hud = trf("Seed Cracker: cracking {percent}%", &[("percent", &out.percent.to_string())]);
            out.next = tr("It runs in the background; keep playing.").into_owned();
        }
        Some(CrackStatus::NoSeed) => {
            out.stage = Stage::NoSeed;
            out.headline = tr("No vanilla seed fits these clues.").into_owned();
            out.hud = tr("Seed Cracker: no vanilla seed fits the clues").into_owned();
            out.next = tr("The server may use its own seed, or a clue was misread. Press Rescan Area to start over.")
                .into_owned();
        }
        Some(CrackStatus::TooMany) => {
            out.stage = Stage::TooMany;
            out.headline = tr("Several seeds fit: more clues are needed.").into_owned();
            out.hud = trf("Seed Cracker: need more clues ({short})", &[("short", &short)]);
        }
        None => {
            out.headline = trf("Collecting clues: {percent}%", &[("percent", &percent)]);
            out.hud = trf("Seed {percent}%: {short}", &[("percent", &percent), ("short", &short)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::{Source, Temple, World};

    fn state_with(world: World) -> SeedState {
        let mut s = SeedState { current: Some(7), ..SeedState::default() };
        s.worlds.insert(7, world);
        s
    }

    #[test]
    fn says_what_is_missing_and_where_to_go() {
        let mut s = state_with(World::default());
        s.dim = DIM_OVERWORLD;
        let a = advise(&s);
        assert_eq!(a.stage, Stage::Collecting);
        assert!(a.next.contains("End"), "{}", a.next);
        assert!(a.hud.starts_with("Seed 0%"), "{}", a.hud);

        let mut w = World::default();
        w.pillars = [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5), Some(6), Some(7), None, None];
        let mut s = state_with(w);
        s.dim = DIM_NETHER;
        assert!(advise(&s).next.contains("fortresses"));
        s.dim = DIM_END;
        assert!(advise(&s).next.contains("End cities"));
    }

    #[test]
    fn known_hidden_and_failed_worlds_say_so() {
        let mut w = World::default();
        w.set_seed(5, Source::Typed);
        let a = advise(&state_with(w));
        assert_eq!((a.stage, a.percent, a.hud.as_str()), (Stage::Known, 100, ""));
        assert!(advise(&SeedState { hidden: true, ..SeedState::default() }).headline.contains("hides"));
        assert_eq!(advise(&SeedState::default()).stage, Stage::NoWorld);

        let mut s = state_with(World::default());
        s.crack = Some(CrackStatus::NoSeed);
        assert_eq!(advise(&s).stage, Stage::NoSeed);
        s.crack = Some(CrackStatus::Running(0.42));
        let a = advise(&s);
        assert_eq!((a.stage, a.percent), (Stage::Cracking, 42));
        s.crack = Some(CrackStatus::TooMany);
        assert_eq!(advise(&s).stage, Stage::TooMany);
    }

    #[test]
    fn the_temple_route_is_told_when_it_is_nearer() {
        let mut w = World::default();
        w.temples.insert((Temple::DesertPyramid.code(), [100, 100]));
        w.temples.insert((Temple::SwampHut.code(), [-60, 20]));
        let a = advise(&state_with(w));
        assert!(a.steps[0].text.contains("low seed bits"), "{:?}", a.steps);
    }
}
