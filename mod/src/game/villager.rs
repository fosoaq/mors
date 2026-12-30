// Villager Roller, the game side. Added as `game::remote::mors_villager`, inside the server
// client's module: interacts with the villager, replaces any of the 13 job-site workstations
// (auto-detected or explicitly chosen) with the optimal breaking tool, and stops when a wanted
// enchantment or trade item (buy or sell) appears.
use crate::game::{Game, Screen};
use ::mors::core::NoticeKind;
use ::mors::core::modules::villager_roller::{self as vr, OfferView, State, TradeSide, Workstation};
use ::mors::core::runtime;
use horizon_protocol::packets::Empty;
use horizon_protocol::packets::play::{self, Serverbound as S};

const REACH: f64 = 4.5;
/// Ticks a drop is given to reach the player (it can be picked up after 10).
const PICKUP: u32 = 16;
/// How near the villager must be to the workstation to take the job.
const NEAR_JOB: f64 = 2.0;

struct Options {
    enchantments: Vec<String>,
    items: Vec<String>,
    workstation: Option<&'static Workstation>,
    side: TradeSide,
    max_level: bool,
    price: u32,
    delay: u32,
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (options, mut st) = runtime::with(|rt| {
        let r = &rt.registry;
        let options = (r.is_on(vr::ID) && !r.panicked()).then(|| Options {
            enchantments: r.list(vr::ID, "enchantments").to_vec(),
            items: r.list(vr::ID, "items").to_vec(),
            workstation: vr::workstation_by_choice(r.choice(vr::ID, "workstation")),
            side: TradeSide::from_choice(r.choice(vr::ID, "side")),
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
    let why = ::mors::core::lang::trf("Villager Roller: {why}", &[("why", why)]);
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
    if o.enchantments.is_empty() && o.items.is_empty() {
        return Err(::mors::core::lang::tr("choose an enchantment or trade item in settings first").into_owned());
    }
    if game.station.as_ref().is_some_and(|s| s.merchant.is_some()) && st.asked {
        return offers(game, o, st);
    }
    // Any other screen (the menu, chat, a chest): wait for the player to be back.
    if !game.playing() {
        return Ok(());
    }
    if st.villager.is_none() || st.workstation.is_none() {
        start(game, o, st)?;
    }
    let Some(ws) = st.workstation else { return Ok(()) };
    if st.wait > 0 {
        st.wait -= 1;
        return Ok(());
    }
    let Some(eye) = game.eye_position() else { return Ok(()) };
    let Some(i) = game.mobs.iter().position(|m| Some(m.id as u32) == st.villager && !m.removed && m.alive()) else {
        return Err(::mors::core::lang::tr("the villager is gone").into_owned());
    };
    let center = game.mobs[i].bounds().center();
    let at = [center.x, center.y, center.z];
    if distance(eye, at) > REACH + 0.5 {
        return Err(::mors::core::lang::tr("the villager walked out of reach: pen them in").into_owned());
    }
    let profession = game.mobs[i].extra.profession.id();
    let spot = st.spot;
    let block = name(game, spot);
    let matches_ws = block.as_deref().is_some_and(|b| is_workstation_block(b, ws));

    match block.as_deref() {
        Some(_) if matches_ws && st.rejected => {
            if let Some(slot) = best_tool_slot(game, ws.tool_suffix) {
                game.selected = slot;
                game.remote_send_carried();
            }
            look(eye, middle(spot));
            if crate::game::remote::mors_dig::work(game, spot, &mut st.dig).is_none() {
                return Err(::mors::core::lang::trf(
                    "the {block} can't be broken here",
                    &[("block", &::mors::core::lang::tr(ws.label).to_lowercase())],
                ));
            }
        }
        Some(_) if matches_ws => {
            st.dig = None;
            if profession == ws.profession {
                look(eye, at);
                let id = game.mobs[i].id as i32;
                game.send(S::Interact(play::Interact { id, hand: 0, location: [0.0, 1.0, 0.0], secondary: false }));
                game.swing_arm();
                game.send(S::Punch(Empty));
                st.asked = true;
                st.wait = 20;
                st.stuck += 20;
                if st.stuck > 200 {
                    return Err(::mors::core::lang::tr("the villager doesn't open their trades").into_owned());
                }
            } else if profession != "minecraft:none" {
                return Err(::mors::core::lang::trf(
                    "this villager is a {job}, break their block first",
                    &[("job", short(&profession))],
                ));
            } else {
                st.stuck += 1;
                // Long without a job: pick the workstation up and replace it.
                if st.stuck > 600 {
                    st.stuck = 0;
                    st.rejected = true;
                }
            }
        }
        None => {
            st.dig = None;
            // The broken workstation is picked up first: a new one in its place would push it away.
            if st.rejected && st.stuck < PICKUP {
                st.stuck += 1;
                return Ok(());
            }
            if profession != "minecraft:none" {
                // The old job is still theirs for a moment after the workstation goes.
                st.stuck += 1;
                if st.stuck > 200 {
                    return Err(::mors::core::lang::trf(
                        "the villager keeps the job: they have another {block}, or were traded with",
                        &[("block", &::mors::core::lang::tr(ws.label).to_lowercase())],
                    ));
                }
                return Ok(());
            }
            let Some(slot) = (0..9).find(|&j| game.stack_in(j).is_some_and(|s| &*s.item == ws.block)) else {
                if refill(game, ws.block) {
                    st.wait = o.delay;
                    return Ok(());
                }
                // The broken one may still be on its way to the inventory.
                st.stuck += 1;
                return if st.stuck > 100 {
                    Err(::mors::core::lang::trf(
                        "out of {block}s: stand right by it, or carry spares",
                        &[("block", &::mors::core::lang::tr(ws.label).to_lowercase())],
                    ))
                } else {
                    Ok(())
                };
            };
            game.selected = slot;
            game.remote_send_carried();
            if crate::game::remote::mors_build::place(game, spot, false, true, true) {
                st.rejected = false;
                st.stuck = 0;
                st.wait = o.delay.max(6);
            }
        }
        Some(_) => {
            return Err(::mors::core::lang::trf(
                "something else stands where the {block} goes",
                &[("block", &::mors::core::lang::tr(ws.label).to_lowercase())],
            ));
        }
    }
    Ok(())
}

/// Detects the workstation to use when `Workstation` is set to Auto.
fn resolve_workstation(
    game: &Game<'_>,
    o: &Options,
    profession: &str,
    looked_block: Option<&str>,
) -> Result<&'static Workstation, String> {
    if let Some(ws) = o.workstation {
        if profession != "minecraft:none" && profession != ws.profession {
            return Err(::mors::core::lang::trf(
                "this villager is a {job}, break their block first",
                &[("job", short(profession))],
            ));
        }
        return Ok(ws);
    }
    // 1. Villager already holds a known job -> match their workstation.
    if let Some(ws) = vr::workstation_by_profession(profession) {
        return Ok(ws);
    }
    // 2. Player is looking directly at a workstation block.
    if let Some(ws) = looked_block.and_then(vr::workstation_by_block) {
        return Ok(ws);
    }
    // 3. Player is holding a workstation block in the active hotbar slot.
    if let Some(stack) = game.stack_in(game.selected)
        && let Some(ws) = vr::workstation_by_block(&stack.item)
    {
        return Ok(ws);
    }
    // 4. First workstation block anywhere in hotbar or main inventory.
    for slot in 0..36 {
        if let Some(stack) = game.stack_in(slot)
            && let Some(ws) = vr::workstation_by_block(&stack.item)
        {
            return Ok(ws);
        }
    }
    // 5. Fallback to lectern when only enchantments are requested.
    if !o.enchantments.is_empty() && o.items.is_empty() {
        return Ok(&vr::WORKSTATIONS[0]);
    }
    Err(::mors::core::lang::tr("hold or look at a workstation block, or pick one in Workstation").into_owned())
}

/// The villager (looked at, else the nearest), their workstation type, and its block spot.
fn start(game: &Game<'_>, o: &Options, st: &mut State) -> Result<(), String> {
    let Some(eye) = game.eye_position() else { return Ok(()) };
    let villager =
        |i: usize| game.mobs.get(i).is_some_and(|m| &*m.kind.id == "minecraft:villager" && !m.removed && m.alive());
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
    let Some(i) = aimed.or_else(nearest) else {
        return Err(::mors::core::lang::tr("no villager in reach").into_owned());
    };
    let m = &game.mobs[i];
    if m.is_baby() {
        return Err(::mors::core::lang::tr("a baby villager takes no job").into_owned());
    }
    let profession = m.extra.profession.id();
    if profession == "minecraft:nitwit" {
        return Err(::mors::core::lang::tr("a nitwit villager never takes a job").into_owned());
    }
    if m.extra.villager_level > 1 {
        return Err(::mors::core::lang::tr("this villager was traded with: their offers stay").into_owned());
    }
    let feet = [m.position.x, m.position.y, m.position.z];
    let looked = if aimed.is_none() { game.pick() } else { None };
    let looked_block = looked.and_then(|h| name(game, h.pos));
    let ws = resolve_workstation(game, o, &profession, looked_block.as_deref())?;

    let spot = match looked {
        Some(h) if looked_block.as_deref().is_some_and(|b| is_workstation_block(b, ws)) => Some(h.pos),
        looked => {
            let above = looked
                .map(|h| [h.pos[0], h.pos[1] + 1, h.pos[2]])
                .filter(|p| around(feet).contains(p) && fits(game, eye, feet, *p));
            above.or_else(|| {
                let around = around(feet);
                if profession == ws.profession {
                    // Only a single matching workstation by them is surely theirs.
                    let mut sites = around
                        .into_iter()
                        .filter(|&p| name(game, p).as_deref().is_some_and(|b| is_workstation_block(b, ws)));
                    sites.next().filter(|_| sites.next().is_none())
                } else {
                    // Between the two: the villager takes the job, the player picks the broken one up.
                    let far = |p| distance(feet, middle(p)) + distance(eye, middle(p));
                    around.into_iter().filter(|&p| fits(game, eye, feet, p)).min_by(|&a, &b| far(a).total_cmp(&far(b)))
                }
            })
        }
    };
    let Some(spot) = spot else {
        let block = ::mors::core::lang::tr(ws.label).to_lowercase();
        return Err(if profession == ws.profession {
            ::mors::core::lang::trf("look at their {block} and turn it on again", &[("block", &block)])
        } else {
            ::mors::core::lang::trf("no free place for a {block} beside the villager", &[("block", &block)])
        });
    };
    st.villager = Some(m.id as u32);
    st.workstation = Some(ws);
    st.spot = spot;
    Ok(())
}

fn is_workstation_block(block: &str, ws: &Workstation) -> bool {
    vr::workstation_by_block(block).is_some_and(|found| found.block == ws.block)
}

/// Picks the highest-tier tool in the hotbar matching `suffix` (`_axe` or `_pickaxe`).
fn best_tool_slot(game: &Game<'_>, suffix: &str) -> Option<usize> {
    let tier = |item: &str| -> u8 {
        let s = vr::short_id(item);
        if s.starts_with("netherite_") {
            6
        } else if s.starts_with("diamond_") {
            5
        } else if s.starts_with("iron_") {
            4
        } else if s.starts_with("golden_") {
            3
        } else if s.starts_with("stone_") {
            2
        } else {
            1
        }
    };
    (0..9)
        .filter_map(|j| {
            let stack = game.stack_in(j)?;
            stack.item.ends_with(suffix).then(|| (j, tier(&stack.item)))
        })
        .max_by_key(|&(_, t)| t)
        .map(|(j, _)| j)
}

/// A spare workstation block from the main inventory into a free hotbar slot (else the held one).
fn refill(game: &mut Game<'_>, block_id: &str) -> bool {
    use horizon_client::menu::Input;
    let Some(from) = (9..36).find(|&j| game.stack_in(j).is_some_and(|s| &*s.item == block_id)) else { return false };
    let to = (0..9).find(|&j| game.stack_in(j).is_none()).unwrap_or(game.selected);
    if game.carried.is_some() || !crate::game::mors_sort::tweak_click(game, from, 0, Input::Pickup) {
        return false;
    }
    crate::game::mors_sort::tweak_click(game, to, 0, Input::Pickup);
    if game.carried.is_some() {
        crate::game::mors_sort::tweak_click(game, from, 0, Input::Pickup);
    }
    true
}

/// The open trading window: stop on a wanted enchantment or trade item, else close and re-roll.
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
        let enchants: Vec<(&str, u32)> = offer
            .result
            .stored_enchantments()
            .iter()
            .chain(offer.result.enchantments().iter())
            .map(|(id, lvl)| (&**id, *lvl))
            .collect();
        let view = OfferView {
            cost_a_item: &offer.base_cost_a.stack.item,
            cost_a_count: offer.cost_a_count(items),
            cost_b_item: offer.cost_b.as_ref().map(|c| &*c.stack.item),
            cost_b_count: offer.cost_b.as_ref().map_or(0, |c| c.stack.count.max(1) as u32),
            result_item: &offer.result.item,
            result_count: offer.result.count.max(1) as u32,
            enchants: &enchants,
        };
        vr::match_offer(&view, &o.enchantments, &o.items, o.side, o.max_level, o.price)
    });
    st.tries += 1;
    st.asked = false;
    st.stuck = 0;
    if let Some(matched) = found {
        // The window stays open: a trade now keeps these offers for good.
        return Err(matched.describe(st.tries));
    }
    if locked {
        return Err(::mors::core::lang::tr("this villager was traded with: their offers stay").into_owned());
    }
    game.close_container();
    game.set_screen(Screen::Playing);
    game.capture(true);
    st.rejected = true;
    st.wait = o.delay;
    Ok(())
}

/// The places a workstation could go for a villager standing at `feet`.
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
        over(at[0], p[0], 0.3)
            && over(at[2], p[2], 0.3)
            && at[1] < f64::from(p[1]) + 1.0
            && at[1] + 1.9 > f64::from(p[1])
    };
    open(game, p)
        && !open(game, [p[0], p[1] - 1, p[2]])
        && distance(eye, middle(p)) <= REACH
        && !inside([me.x, me.y, me.z])
        && !inside(villager)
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
