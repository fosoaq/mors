// Villager Roller, the game side. Added as `game::remote::mors_villager`, inside the server
// client's module: the villager is clicked with the game's own `Interact`, the lectern placed and
// dug as Mors' building and digging modules do.
use crate::game::{Game, Screen};
use ::mors::core::modules::villager_roller::{self as vr, State};
use ::mors::core::runtime;
use ::mors::core::NoticeKind;
use horizon_protocol::packets::play::{self, Serverbound as S};
use horizon_protocol::packets::Empty;

const LECTERN: &str = "minecraft:lectern";
const REACH: f64 = 4.5;
/// Ticks a drop is given to reach the player (it can be picked up after 10).
const PICKUP: u32 = 16;
/// How near the villager must be to the lectern to take the job.
const NEAR_JOB: f64 = 2.0;

struct Options {
    wanted: Vec<&'static str>,
    max_level: bool,
    price: u32,
    delay: u32,
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (options, mut st) = runtime::with(|rt| {
        let r = &rt.registry;
        let options = (r.is_on(vr::ID) && !r.panicked()).then(|| Options {
            wanted: vr::NAMES.iter().copied().filter(|n| r.has(vr::ID, "wanted", n)).collect(),
            max_level: r.bool(vr::ID, "max_level"),
            price: r.int(vr::ID, "price") as u32,
            delay: r.int(vr::ID, "delay") as u32,
        });
        (options, std::mem::take(&mut rt.modules.villager_roller))
    });
    let Some(o) = options else {
        // Turned off: a dig under way is given up.
        if let Some((p, _)) = st.dig {
            let sequence = game.next_sequence();
            game.send(S::PlayerAction(play::PlayerAction { action: 2, pos: p, direction: 1, sequence }));
        }
        return;
    };
    if game.player.is_none() || game.remote.is_none() || game.spectator() {
        return;
    }
    if let Err(why) = step(game, &o, &mut st) {
        stop(&why);
        return;
    }
    runtime::with(|rt| rt.modules.villager_roller = st);
}

fn stop(why: &str) {
    let why = format!("Villager Roller: {why}");
    runtime::with(|rt| {
        rt.modules.villager_roller = State::default();
        if let Some(i) = rt.registry.index(vr::ID) {
            rt.registry.set_on(i, false);
        }
        rt.registry.notify(NoticeKind::Info, why);
    });
}

/// One tick of rolling. `Err` ends it, with what to tell the player.
fn step(game: &mut Game<'_>, o: &Options, st: &mut State) -> Result<(), String> {
    if o.wanted.is_empty() {
        return Err("choose an enchantment in its settings first".into());
    }
    if game.station.as_ref().is_some_and(|s| s.merchant.is_some()) && st.asked {
        return offers(game, o, st);
    }
    // Any other screen (the menu, chat, a chest): wait for the player to be back.
    if !game.playing() {
        return Ok(());
    }
    if st.villager.is_none() {
        start(game, st)?;
    }
    if st.wait > 0 {
        st.wait -= 1;
        return Ok(());
    }
    let Some(eye) = game.eye_position() else { return Ok(()) };
    let Some(i) = game.mobs.iter().position(|m| Some(m.id as u32) == st.villager && !m.removed && m.alive()) else {
        return Err("the villager is gone".into());
    };
    let center = game.mobs[i].bounds().center();
    let at = [center.x, center.y, center.z];
    if distance(eye, at) > REACH + 0.5 {
        return Err("the villager walked out of reach: pen them in".into());
    }
    let profession = game.mobs[i].extra.profession.id();
    let spot = st.spot;
    let block = name(game, spot);
    match block.as_deref() {
        Some(LECTERN) if st.rejected => {
            if let Some(slot) = (0..9).find(|&j| game.stack_in(j).is_some_and(|s| s.item.ends_with("_axe"))) {
                game.selected = slot;
                game.remote_send_carried();
            }
            look(eye, middle(spot));
            if crate::game::remote::mors_dig::work(game, spot, &mut st.dig).is_none() {
                return Err("the lectern can't be broken here".into());
            }
        }
        Some(LECTERN) => {
            st.dig = None;
            if profession == "minecraft:librarian" {
                look(eye, at);
                let id = game.mobs[i].id as i32;
                game.send(S::Interact(play::Interact { id, hand: 0, location: [0.0, 1.0, 0.0], secondary: false }));
                game.swing_arm();
                game.send(S::Punch(Empty));
                st.asked = true;
                st.wait = 20;
                st.stuck += 20;
                if st.stuck > 200 {
                    return Err("the villager doesn't open their trades".into());
                }
            } else if profession != "minecraft:none" {
                return Err(format!("this villager is a {}, break their block first", short(&profession)));
            } else {
                st.stuck += 1;
                // Long without a job: put the lectern down again.
                if st.stuck > 600 {
                    st.stuck = 0;
                    st.rejected = true;
                }
            }
        }
        None => {
            st.dig = None;
            // The broken lectern is picked up first: a new one in its place would push it away.
            if st.rejected && st.stuck < PICKUP {
                st.stuck += 1;
                return Ok(());
            }
            if profession != "minecraft:none" {
                // The old job is still theirs for a moment after the lectern goes.
                st.stuck += 1;
                if st.stuck > 200 {
                    return Err("the villager keeps the job: they have another lectern, or were traded with".into());
                }
                return Ok(());
            }
            let Some(slot) = (0..9).find(|&j| game.stack_in(j).is_some_and(|s| &*s.item == LECTERN)) else {
                if refill(game) {
                    st.wait = o.delay;
                    return Ok(());
                }
                // The broken one may still be on its way to the inventory.
                st.stuck += 1;
                return if st.stuck > 100 { Err("out of lecterns: stand right by it, or carry spares".into()) } else { Ok(()) };
            };
            game.selected = slot;
            game.remote_send_carried();
            if crate::game::remote::mors_build::place(game, spot, false, true, true) {
                st.rejected = false;
                st.stuck = 0;
                st.wait = o.delay.max(6);
            }
        }
        Some(_) => return Err("something else stands where the lectern goes".into()),
    }
    Ok(())
}

/// The villager (looked at, else the nearest) and the lectern's place (looked at, else the one
/// they already work at, else a free one beside them).
fn start(game: &Game<'_>, st: &mut State) -> Result<(), String> {
    let Some(eye) = game.eye_position() else { return Ok(()) };
    let villager = |i: usize| game.mobs.get(i).is_some_and(|m| &*m.kind.id == "minecraft:villager" && !m.removed && m.alive());
    let aimed = match game.crosshair_entity(true).map(|p| p.kind) {
        Some(crate::game::remote_vehicles::PickKind::Mob(i)) if villager(i) => Some(i),
        _ => None,
    };
    let nearest = || {
        (0..game.mobs.len())
            .filter(|&i| villager(i))
            .map(|i| {
                let c = game.mobs[i].bounds().center();
                (i, distance(eye, [c.x, c.y, c.z]))
            })
            .filter(|v| v.1 <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    };
    let Some(i) = aimed.or_else(nearest) else { return Err("no villager in reach".into()) };
    let m = &game.mobs[i];
    if m.is_baby() {
        return Err("a baby villager takes no job".into());
    }
    let profession = m.extra.profession.id();
    if !matches!(profession.as_str(), "minecraft:none" | "minecraft:librarian") {
        return Err(format!("this villager is a {}, break their block first", short(&profession)));
    }
    if m.extra.villager_level > 1 {
        return Err("this villager was traded with: their offers stay".into());
    }
    let feet = [m.position.x, m.position.y, m.position.z];
    let looked = if aimed.is_none() { game.pick() } else { None };
    let spot = match looked {
        Some(h) if name(game, h.pos).as_deref() == Some(LECTERN) => Some(h.pos),
        looked => {
            let above = looked.map(|h| [h.pos[0], h.pos[1] + 1, h.pos[2]]).filter(|p| around(feet).contains(p) && fits(game, eye, feet, *p));
            above.or_else(|| {
                let around = around(feet);
                if profession == "minecraft:librarian" {
                    // Only a single lectern by them is surely theirs.
                    let mut lecterns = around.into_iter().filter(|&p| name(game, p).as_deref() == Some(LECTERN));
                    lecterns.next().filter(|_| lecterns.next().is_none())
                } else {
                    // Between the two: the villager takes the job, the player picks the broken one up.
                    let far = |p| distance(feet, middle(p)) + distance(eye, middle(p));
                    around
                        .into_iter()
                        .filter(|&p| fits(game, eye, feet, p))
                        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
                }
            })
        }
    };
    let Some(spot) = spot else {
        return Err(if profession == "minecraft:librarian" { "look at their lectern and turn it on again" } else { "no free place for a lectern beside the villager" }.into());
    };
    st.villager = Some(m.id as u32);
    st.spot = spot;
    Ok(())
}

/// A spare lectern from the main inventory into a free hotbar slot (else the held one).
fn refill(game: &mut Game<'_>) -> bool {
    use horizon_client::menu::Input;
    let Some(from) = (9..36).find(|&j| game.stack_in(j).is_some_and(|s| &*s.item == LECTERN)) else { return false };
    let to = (0..9).find(|&j| game.stack_in(j).is_none()).unwrap_or(game.selected);
    if game.carried.is_some() || !game.tweak_click(from, 0, Input::Pickup) {
        return false;
    }
    game.tweak_click(to, 0, Input::Pickup);
    if game.carried.is_some() {
        game.tweak_click(from, 0, Input::Pickup);
    }
    true
}

/// The open trading window: stop on a wanted book, else close it and take the lectern down.
fn offers(game: &mut Game<'_>, o: &Options, st: &mut State) -> Result<(), String> {
    let Some(merchant) = game.station.as_ref().and_then(|s| s.merchant.as_ref()) else { return Ok(()) };
    let session = &merchant.session;
    // The offers come in their own packet, after the window.
    if session.offers.is_empty() {
        return Ok(());
    }
    let locked = session.xp > 0 || session.level > 1;
    let items = game.items();
    let found = session.offers.iter().find_map(|offer| {
        let price = offer.cost_a_count(items);
        let book = offer.result.stored_enchantments().iter().map(|(id, level)| (&**id, *level));
        vr::matching(book, &o.wanted, o.max_level, price, o.price).map(|(name, level)| (name, level, price))
    });
    st.tries += 1;
    st.asked = false;
    st.stuck = 0;
    if let Some((name, level, price)) = found {
        // The window stays open: a trade now keeps these offers for good.
        return Err(format!("{} {level} for {price} emeralds, try {}. Trade once to keep it", name.replace('_', " "), st.tries));
    }
    if locked {
        return Err("this villager was traded with: their offers stay".into());
    }
    game.close_container();
    game.set_screen(Screen::Playing);
    game.capture(true);
    st.rejected = true;
    st.wait = o.delay;
    Ok(())
}

/// The places a lectern could go for a villager standing at `feet`.
fn around(feet: [f64; 3]) -> Vec<[i32; 3]> {
    let base = [feet[0].floor() as i32, (feet[1] + 0.1).floor() as i32, feet[2].floor() as i32];
    let mut out = Vec::new();
    for dy in [0, 1, -1] {
        for dx in -2..=2 {
            for dz in -2..=2 {
                let p = [base[0] + dx, base[1] + dy, base[2] + dz];
                if distance(feet, middle(p)) < NEAR_JOB {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// A free place on solid ground, in reach, clear of the player and the villager.
fn fits(game: &Game<'_>, eye: [f64; 3], villager: [f64; 3], p: [i32; 3]) -> bool {
    let open = crate::game::remote::mors_build::open;
    let Some(me) = game.player.as_ref().map(|p| p.position) else { return false };
    // Whether a body standing at `at` is partly in the block.
    let inside = |at: [f64; 3]| {
        let over = |c: f64, lo: i32, half: f64| c + half > f64::from(lo) && c - half < f64::from(lo) + 1.0;
        over(at[0], p[0], 0.3) && over(at[2], p[2], 0.3) && at[1] < f64::from(p[1]) + 1.0 && at[1] + 1.9 > f64::from(p[1])
    };
    open(game, p) && !open(game, [p[0], p[1] - 1, p[2]]) && distance(eye, middle(p)) <= REACH && !inside([me.x, me.y, me.z]) && !inside(villager)
}

/// The server is told the player looks at `to`; the camera stays.
fn look(eye: [f64; 3], to: [f64; 3]) {
    let v = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
    let yaw = (-v[0].atan2(v[2])).to_degrees() as f32;
    let pitch = (-v[1].atan2((v[0] * v[0] + v[2] * v[2]).sqrt())).to_degrees() as f32;
    crate::game::remote::mors_crits::set_look(yaw, pitch);
}

fn name(game: &Game<'_>, p: [i32; 3]) -> Option<String> {
    let state = game.world.block(p[0], p[1], p[2]);
    if game.res.facts().is_air(state) || game.res.facts().get(state).replaceable {
        return None;
    }
    game.pack.assets.registry.state(state).map(|s| s.name.to_string())
}

fn short(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

fn middle(p: [i32; 3]) -> [f64; 3] {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
