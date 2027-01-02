// Small player and server helpers, the game side: No Miss Cooldown, No Rotate, Message Aura,
// Pay All, Auto Login, Middle Click, and the player's state Speed Mine's hook reads. Added as
// `game::remote::mors_misc`, inside the server client's module.
use crate::game::Game;
use ::mors::core::modules::{
    auto_login as al, message_aura as ma, middle_click as mc, no_miss_cooldown, no_rotate, pay_all as pa, speed_mine,
};
use ::mors::core::runtime;
use horizon_protocol::packets::play::{self, Clientbound as C, Serverbound as S};

const PLAYER: &str = "minecraft:player";

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    anticheat();
    damage(game);
    fake_coords(game);
    track_inventories(game);
    login(game);
    clock();
    flag_ticks(game);
    names(game);
    if game.player.is_none() {
        return;
    }
    // No Rotate: the view the server's teleport turned, given back.
    if let Some((yaw, pitch)) = runtime::with(|rt| rt.modules.keep_look.take()) {
        game.yaw = yaw;
        game.pitch = pitch;
    }
    let body = game.player.as_ref().map(|p| speed_mine::Body {
        in_water: p.fluids.was_touching_water,
        aqua_affinity: game.armor[0].as_ref().is_some_and(|h| h.enchantment_level("minecraft:aqua_affinity") > 0),
        on_ground: p.ground.on_ground,
    });
    runtime::with(|rt| rt.modules.dig_body = body.unwrap_or_default());
    if runtime::with(|rt| rt.registry.is_on(no_miss_cooldown::ID)) {
        game.hand_input.clicks.miss_time = 0;
    }
    aura(game);
    pay(game);
    middle(game);
    derp_info(game);
    book_bot(game);
    kick(game);
    admin_tools(game);
}

/// Kick: leaves the server with the reason given, then turns itself off.
fn kick(game: &mut Game<'_>) {
    use ::mors::core::modules::kick as k;
    let reason = runtime::with(|rt| {
        rt.registry.is_on(k::ID).then(|| {
            let reason = rt.registry.text(k::ID, "reason").to_string();
            if let Some(i) = rt.registry.index(k::ID) {
                rt.registry.set_on(i, false);
            }
            reason
        })
    });
    if let Some(reason) = reason {
        let _ = game.disconnect(Some(horizon_client::text::Text::literal(reason)));
    }
}

/// Book Bot: every `delay` ticks the first book and quill in the hotbar written (and signed).
fn book_bot(game: &mut Game<'_>) {
    use ::mors::core::modules::book_bot as bb;
    let o = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(bb::ID) && !r.panicked()).then(|| {
            (
                r.choice(bb::ID, "mode").to_string(),
                r.int(bb::ID, "pages") as usize,
                r.int(bb::ID, "characters") as usize,
                r.int(bb::ID, "delay") as u32,
                r.bool(bb::ID, "sign"),
                r.text(bb::ID, "title").to_string(),
                r.bool(bb::ID, "count"),
                rt.modules.book,
                rt.modules.server_ticks,
            )
        })
    });
    let Some((mode, pages, chars, delay, sign, base, count, (wait, written), tick)) = o else {
        runtime::with(|rt| rt.modules.book = (0, 0));
        return;
    };
    if wait > 0 {
        runtime::with(|rt| rt.modules.book.0 = wait - 1);
        return;
    }
    let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == "minecraft:writable_book")) else {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(bb::ID) {
                rt.registry.set_on(i, false);
            }
            rt.registry.notify(
                ::mors::core::NoticeKind::Info,
                ::mors::core::lang::trf(
                    "Book Bot: {books} written, no book and quill left",
                    &[("books", &::mors::core::lang::trn(written as usize, "{n} book", "{n} books"))],
                ),
            );
            rt.modules.book = (0, 0);
        });
        return;
    };
    let text = match mode.as_str() {
        "file" => match std::fs::read_to_string(game.native_data_dir(::mors::ID).join("book.txt")) {
            Ok(t) => bb::text_pages(&t, pages),
            Err(_) => {
                runtime::with(|rt| {
                    if let Some(i) = rt.registry.index(bb::ID) {
                        rt.registry.set_on(i, false);
                    }
                    rt.registry.notify(
                        ::mors::core::NoticeKind::Warn,
                        ::mors::core::lang::tr("Book Bot: no book.txt in Mors' folder").into_owned(),
                    );
                });
                return;
            }
        },
        m => bb::random_pages(tick ^ u64::from(written) << 32, pages, chars, m == "ascii"),
    };
    let title = sign.then(|| bb::title(&base, count, written + 1));
    game.send(S::EditBook(play::EditBook { slot: slot as i32, pages: text, title }));
    runtime::with(|rt| rt.modules.book = (delay, written + 1));
}

/// Skin Derp and Hand Derp: the client information the server is told, changed every few ticks;
/// the real one again once both are off.
fn derp_info(game: &mut Game<'_>) {
    use ::mors::core::modules::skin_derp as sd;
    let Some(real) = game.remote.as_ref().filter(|r| r.joined).map(|r| r.sent_info.clone()) else { return };
    let (skin, hand, was, tick) = runtime::with(|rt| {
        let r = &rt.registry;
        let off = r.panicked();
        (
            (r.is_on(sd::ID) && !off)
                .then(|| (r.int(sd::ID, "delay").max(1) as u64, r.choice(sd::ID, "mode").to_string())),
            (r.is_on(sd::HAND) && !off).then(|| r.int(sd::HAND, "delay").max(1) as u64),
            rt.modules.derping,
            rt.modules.server_ticks,
        )
    });
    if skin.is_none() && hand.is_none() {
        if was {
            runtime::with(|rt| rt.modules.derping = false);
            game.send(S::ClientInformation(real));
        }
        return;
    }
    let skin_due = skin.as_ref().is_some_and(|(d, _)| tick % d == 0);
    let hand_due = hand.is_some_and(|d| tick % d == 0);
    if !skin_due && !hand_due {
        return;
    }
    let mut info = real;
    if let Some((d, mode)) = &skin {
        info.model_customisation = sd::layers(mode, tick / d);
    }
    if let Some(d) = hand {
        info.main_hand = ((tick / d) % 2) as i32;
    }
    runtime::with(|rt| rt.modules.derping = true);
    game.send(S::ClientInformation(info));
}

/// Inventory Tracker: the other players' hands and armor, twice a second.
fn track_inventories(game: &Game<'_>) {
    use ::mors::core::modules::inventory_tracker as it;
    use horizon_items::equipment::{ARMOR, MAINHAND, OFFHAND};
    if !runtime::with(|rt| rt.registry.is_on(it::ID) && rt.modules.server_ticks % 10 == 0) {
        return;
    }
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for m in game.mobs.iter().filter(|m| !m.removed && m.kind.id == "minecraft:player" && Some(m.id as i64) != me) {
        let Some(name) = game.remote_player_name(m.id) else { continue };
        let items: Vec<String> = [MAINHAND, OFFHAND]
            .into_iter()
            .chain(ARMOR)
            .filter_map(|s| m.extra.equipment.get(s))
            .map(|s| s.item.to_string())
            .collect();
        seen.push((name.to_string(), items));
    }
    runtime::with(|rt| {
        for (name, items) in seen {
            rt.modules.inventory_tracker.saw(&name, items);
        }
    });
}

/// Fake Coords: a new draw each time it is turned on, anchored where the player is.
fn fake_coords(game: &Game<'_>) {
    use ::mors::core::modules::fake_coords as fc;
    let (on, drawn) = runtime::with(|rt| (rt.registry.is_on(fc::ID), rt.modules.fake_coords.drawn));
    if !on {
        if drawn {
            runtime::with(|rt| rt.modules.fake_coords.drawn = false);
        }
        return;
    }
    let Some(p) = game.player.as_ref().filter(|_| !drawn) else { return };
    let at = [p.position.x, p.position.y, p.position.z];
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
    runtime::with(|rt| rt.modules.fake_coords = fc::State::draw(seed, at));
}

/// Damage: one hurt of the amount asked, then off.
fn damage(game: &mut Game<'_>) {
    use ::mors::core::modules::damage as dm;
    let Some((amount, hop)) = runtime::with(|rt| {
        (rt.registry.is_on(dm::ID) && !rt.registry.panicked())
            .then(|| (rt.registry.int(dm::ID, "amount"), rt.registry.choice(dm::ID, "mode") == "hop"))
    }) else {
        return;
    };
    if game.player.is_none() || game.remote.is_none() {
        return;
    }
    let started = if hop {
        crate::game::remote::mors_crits::fall_hop(dm::fall_for(amount))
    } else {
        crate::game::remote::mors_crits::burst(game, amount);
        true
    };
    if started {
        runtime::with(|rt| {
            if let Some(i) = rt.registry.index(dm::ID) {
                rt.registry.set_on(i, false);
            }
        });
    }
}

/// Anticheat Detect: the guess told once a connection's first pings are in (or as it is turned on).
fn anticheat() {
    use ::mors::core::modules::anticheat_detect as ad;
    runtime::with(|rt| {
        let st = &rt.modules.anticheat;
        if !rt.registry.is_on(ad::ID) || st.told || st.capturing || st.transactions.len() < ad::TRANSACTIONS {
            return;
        }
        let line = match st.guess() {
            Some((name, certainty)) => ::mors::core::lang::trf(
                "Anticheat: {name} ({pct}%)",
                &[("name", name), ("pct", &certainty.to_string())],
            ),
            None => ::mors::core::lang::tr("Anticheat: none recognised").into_owned(),
        };
        rt.modules.anticheat.told = true;
        rt.registry.notify(::mors::core::NoticeKind::Info, line);
    });
}

/// Monotonic milliseconds since the first call, immune to system clock jumps.
pub(in crate::game) fn mono_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// A play packet before the game handles it.
pub(in crate::game) fn packet(game: &mut Game<'_>, packet: &play::Clientbound) {
    HEARD.set(Some(std::time::Instant::now()));
    // Anticheat Detect: what the server sends every player after joining.
    match packet {
        C::Login(_) => runtime::with(|rt| rt.modules.anticheat.joined()),
        C::Ping(p) => {
            runtime::with(|rt| rt.modules.anticheat.ping(p.id));
        }
        C::KeepAlive(k) => runtime::with(|rt| rt.modules.anticheat.keep_alive(k.id)),
        C::CustomPayload(c) if c.channel == "minecraft:register" => {
            runtime::with(|rt| rt.modules.anticheat.register(&c.data))
        }
        // Auto Crafter: the recipe book's crafting recipes and what each makes.
        C::RecipeBookAdd(p) => {
            use horizon_protocol::packets::recipes::{RecipeDisplay as D, SlotDisplay as Sd};
            let items = game.remote.as_ref().and_then(|r| r.builtin.get("minecraft:item"));
            let entries: Vec<(i32, String)> = p
                .entries
                .iter()
                .filter_map(|e| {
                    let result = match &e.display {
                        D::Shaped { result, .. } | D::Shapeless { result, .. } => result,
                        _ => return None,
                    };
                    let id = match result {
                        Sd::Item(i) => *i,
                        Sd::ItemStack(s) => s.item,
                        _ => return None,
                    };
                    items.and_then(|i| i.name(id)).map(|n| (e.id, n.to_string()))
                })
                .collect();
            runtime::with(|rt| rt.modules.auto_crafter.add(p.replace, entries));
        }
        C::RecipeBookRemove(p) => runtime::with(|rt| rt.modules.auto_crafter.remove(&p.ids)),
        _ => {}
    }
    // The HUD's TPS: rolling window of server time updates against the monotonic clock.
    if let C::SetTime(t) = packet {
        let now = mono_ms();
        let gt = t.game_time as i64;
        runtime::with(|rt| rt.modules.tps.sample(gt, now));
    }
    if let C::PlayerPosition(p) = packet {
        flagged(game, p);
    }
    if matches!(packet, C::PlayerPosition(_))
        && game.player.is_some()
        && runtime::with(|rt| rt.registry.is_on(no_rotate::ID))
    {
        let look = (game.yaw, game.pitch);
        runtime::with(|rt| rt.modules.keep_look = Some(look));
    }
}

fn say(game: &mut Game<'_>, line: &str) {
    let _ = game.send_chat(line);
}

fn friend(game: &Game<'_>, id: u32) -> bool {
    let name = game.remote_player_name(id).map(str::to_owned);
    let uuid = game.remote_player_uuid(id).map(|u| format!("{u:032x}"));
    name.is_some_and(|n| runtime::with(|rt| rt.registry.is_friend(&n, uuid.as_deref())))
}

fn aura(game: &mut Game<'_>) {
    let (on, message, command, skip_friends) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(ma::ID),
            r.text(ma::ID, "message").to_owned(),
            r.text(ma::ID, "command").to_owned(),
            r.bool(ma::ID, "friends"),
        )
    });
    if !on {
        runtime::with(|rt| rt.modules.message_aura.greeted.clear());
        return;
    }
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    let seen: Vec<(u32, String)> = game
        .mobs
        .iter()
        .filter(|m| !m.removed && m.kind.id == PLAYER && Some(m.id as i64) != me)
        .filter_map(|m| Some((m.id, game.remote_player_name(m.id)?.to_owned())))
        .collect();
    for (id, name) in seen {
        if (skip_friends && friend(game, id)) || crate::game::mors_world::is_bot(game, id) {
            continue;
        }
        let new = runtime::with(|rt| {
            let g = &mut rt.modules.message_aura.greeted;
            if g.contains(&name) {
                false
            } else {
                g.push(name.clone());
                true
            }
        });
        if new {
            say(game, &ma::line(&command, &name, &message));
            return;
        }
    }
}

fn pay(game: &mut Game<'_>) {
    let (on, amount, command, delay, skip_friends) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(pa::ID),
            r.text(pa::ID, "amount").trim().to_owned(),
            r.text(pa::ID, "command").trim().to_owned(),
            r.int(pa::ID, "delay") as u32,
            r.bool(pa::ID, "friends"),
        )
    });
    if !on {
        runtime::with(|rt| rt.modules.pay_all.queue = None);
        return;
    }
    if runtime::with(|rt| rt.modules.pay_all.queue.is_none()) {
        let Some(r) = game.remote.as_ref() else { return };
        let own = r.profile_name.clone();
        let mut names: Vec<String> = r.tab_players.values().map(|p| p.name.clone()).filter(|n| *n != own).collect();
        if skip_friends {
            names.retain(|n| !runtime::with(|rt| rt.registry.is_friend(n, None)));
        }
        names.sort();
        runtime::with(|rt| rt.modules.pay_all.queue = Some(names));
    }
    let next = runtime::with(|rt| {
        let s = &mut rt.modules.pay_all;
        s.wait = s.wait.saturating_sub(1);
        if s.wait > 0 {
            return None;
        }
        let q = s.queue.as_mut()?;
        match q.pop() {
            Some(n) => {
                s.wait = delay;
                Some(Some(n))
            }
            None => Some(None),
        }
    });
    match next {
        Some(Some(name)) => say(game, &format!("{command} {name} {amount}")),
        Some(None) => runtime::with(|rt| {
            if let Some(i) = rt.registry.index(pa::ID) {
                rt.registry.set_on(i, false);
            }
            rt.modules.pay_all.queue = None;
        }),
        None => {}
    }
}

fn login(game: &mut Game<'_>) {
    let in_world = game.remote.is_some() && game.player.is_some();
    let due = runtime::with(|rt| {
        let s = &mut rt.modules.auto_login;
        if !in_world {
            s.joined = None;
            s.done = false;
            return false;
        }
        let t = s.joined.get_or_insert(0);
        *t = t.saturating_add(1);
        let r = &rt.registry;
        r.is_on(al::ID) && !s.done && *t >= r.int(al::ID, "delay") as u32
    });
    if !due {
        return;
    }
    let (password, command, only) = runtime::with(|rt| {
        let r = &rt.registry;
        rt.modules.auto_login.done = true;
        (
            r.text(al::ID, "password").to_owned(),
            r.text(al::ID, "command").trim().to_owned(),
            r.list(al::ID, "servers").to_vec(),
        )
    });
    // The password goes only to a server listed exactly, never to any other.
    let address = game.last_server.address().unwrap_or_default();
    if password.is_empty() || !al::allowed(&only, address) {
        return;
    }
    say(game, &format!("{command} {password}"));
}

fn middle(game: &mut Game<'_>) {
    let pressed = runtime::with(|rt| std::mem::take(&mut rt.modules.middle_pressed));
    let (on, befriend, air) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.is_on(mc::ID), r.bool(mc::ID, "friend"), r.choice(mc::ID, "air"))
    });
    if !on || !pressed || !game.playing() {
        return;
    }
    if let Some(pick) = game.crosshair_entity(true)
        && let crate::game::remote_vehicles::PickKind::Mob(i) = pick.kind
    {
        if befriend && game.mobs[i].kind.id == PLAYER {
            let id = game.mobs[i].id;
            let Some(name) = game.remote_player_name(id).map(str::to_owned) else { return };
            let uuid = game.remote_player_uuid(id).map(|u| format!("{u:032x}"));
            runtime::with(|rt| {
                let r = &mut rt.registry;
                if r.is_friend(&name, uuid.as_deref()) {
                    r.remove_friend(&name);
                    r.notify(
                        ::mors::core::registry::NoticeKind::Info,
                        ::mors::core::lang::trf("{name} is no longer a friend", &[("name", &name)]),
                    );
                } else {
                    r.add_friend(&name, uuid.as_deref());
                    r.notify(
                        ::mors::core::registry::NoticeKind::Good,
                        ::mors::core::lang::trf("{name} is a friend", &[("name", &name)]),
                    );
                }
            });
        }
        return;
    }
    if game.pick().is_some() {
        return;
    }
    let Some(item) = mc::item(air) else { return };
    let Some(slot) = (0..9).find(|&i| game.stack_in(i).is_some_and(|s| &*s.item == item)) else { return };
    let before = game.selected;
    game.selected = slot;
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw: game.yaw, pitch: game.pitch }));
    game.swing_arm();
    game.selected = before;
    game.remote_send_carried();
}

/// Better Chat's stamp: the local time, set each tick for its hook.
fn clock() {
    use chrono::Timelike;
    let seconds = runtime::with(|rt| rt.registry.bool(::mors::core::modules::better_chat::ID, "seconds"));
    let now = chrono::Local::now();
    let stamp = ::mors::core::modules::better_chat::stamp(now.hour(), now.minute(), now.second(), seconds);
    runtime::with(|rt| rt.modules.clock = stamp);
}

/// Flag Check: ticks in this world (a teleport soon after joining is the spawn).
fn flag_ticks(game: &Game<'_>) {
    let in_world = game.player.is_some();
    runtime::with(|rt| {
        let s = &mut rt.modules.flag_check;
        if in_world {
            s.ticks = s.ticks.saturating_add(1);
        } else {
            *s = Default::default();
        }
    });
}

/// Flag Check: the server put the player somewhere else.
fn flagged(game: &Game<'_>, p: &play::PlayerPosition) {
    use ::mors::core::modules::flag_check as fc;
    let Some(pl) = game.player.as_ref() else { return };
    // Relative coordinates (bits 0-2) say nothing of where the server wanted the player.
    let distance = if p.relatives & 0b111 == 0 {
        let d = [p.position[0] - pl.position.x, p.position[1] - pl.position.y, p.position[2] - pl.position.z];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    } else {
        0.0
    };
    runtime::with(|rt| {
        let r = &mut rt.registry;
        if !r.is_on(fc::ID) || r.panicked() || rt.modules.flag_check.ticks < r.int(fc::ID, "after") as u32 {
            return;
        }
        // A far teleport is a command or a portal, not a flag.
        if distance > 16.0 {
            return;
        }
        let s = &mut rt.modules.flag_check;
        s.flags += 1;
        let line = fc::line(s.flags, distance);
        let (chat, notify) = (r.bool(fc::ID, "chat"), r.bool(fc::ID, "notification"));
        if notify || !chat {
            r.notify(::mors::core::registry::NoticeKind::Bad, line.clone());
        }
        if chat {
            FLAG_LINES.with_borrow_mut(|l| l.push(line));
        }
    });
}

thread_local! {
    /// Flag Check's lines for the chat, said on the next tick.
    static FLAG_LINES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Name Collector: the server whose names are known, and those names.
    static NAMES: std::cell::RefCell<(String, std::collections::BTreeSet<String>)> = const { std::cell::RefCell::new((String::new(), std::collections::BTreeSet::new())) };
}

/// Flag Check's chat lines, said once the packet is applied.
pub(in crate::game) fn flag_lines() -> Vec<String> {
    FLAG_LINES.with_borrow_mut(std::mem::take)
}

/// Name Collector: names on the player list not yet written down are appended to the server's file.
fn names(game: &Game<'_>) {
    use ::mors::core::modules::name_collector as nc;
    let (on, notify, tick) = runtime::with(|rt| {
        (
            rt.registry.is_on(nc::ID) && !rt.registry.panicked(),
            rt.registry.bool(nc::ID, "notify"),
            rt.modules.server_ticks,
        )
    });
    if !on || tick % 20 != 0 {
        return;
    }
    let Some(r) = game.remote.as_ref() else { return };
    let address = game.last_server.address().unwrap_or_default().to_owned();
    let dir = game.native_data_dir(::mors::ID).join("names");
    let path = dir.join(nc::file_name(&address));
    let fresh: Vec<String> = NAMES.with_borrow_mut(|(server, known)| {
        if *server != address {
            *server = address.clone();
            *known = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().to_owned())
                .filter(|l| !l.is_empty())
                .collect();
        }
        let mut new: Vec<String> =
            r.tab_players.values().map(|p| p.name.clone()).filter(|n| !n.is_empty() && !known.contains(n)).collect();
        new.sort();
        new.dedup();
        known.extend(new.iter().cloned());
        new
    });
    if fresh.is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all((fresh.join("\n") + "\n").as_bytes());
    }
    if notify {
        runtime::with(|rt| {
            rt.registry.notify(
                ::mors::core::registry::NoticeKind::Info,
                ::mors::core::lang::trf("New names: {names}", &[("names", &fresh.join(", "))]),
            )
        });
    }
}

/// Admin Tools: one queued `/summon` command a tick, `delay` apart.
fn admin_tools(game: &mut Game<'_>) {
    use ::mors::core::modules::admin_tools as at;
    let delay = runtime::with(|rt| {
        if !rt.registry.is_on(at::ID) || rt.registry.panicked() {
            rt.modules.admin_queue.clear();
            return None;
        }
        Some(rt.registry.int(at::ID, "delay") as u32)
    });
    let Some(delay) = delay else { return };
    let line = runtime::with(|rt| {
        rt.modules.admin_wait = rt.modules.admin_wait.saturating_sub(1);
        if rt.modules.admin_wait > 0 {
            return None;
        }
        let line = rt.modules.admin_queue.pop_front();
        if line.is_some() {
            rt.modules.admin_wait = delay;
        }
        line
    });
    if let Some(line) = line.filter(|_| game.player.is_some()) {
        let _ = game.send_chat(&line);
    }
}

/// Admin Tools: `.admin storm` and `.admin strike` queue the fireballs; returns the reply lines.
pub(in crate::game) fn admin_command(game: &Game<'_>, rest: &[&str]) -> Vec<String> {
    use ::mors::core::modules::admin_tools as at;
    if !runtime::with(|rt| rt.registry.is_on(at::ID)) {
        return vec![::mors::core::lang::tr("Admin Tools is off: turn it on first.").into_owned()];
    }
    let Some(p) = game.player.as_ref() else {
        return vec![::mors::core::lang::tr("Join a world first.").into_owned()];
    };
    let eye = game.eye_position().unwrap_or([p.position.x, p.position.y + 1.62, p.position.z]);
    let look = horizon_client::gizmos::view_vector(game.pitch, game.yaw);
    let rng = || {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        f64::from(n % 10_000) / 10_000.0
    };
    let commands: Vec<String> = match rest.first().copied() {
        Some("storm") => {
            let s = runtime::with(|rt| {
                let r = &rt.registry;
                at::Storm {
                    count: r.int(at::ID, "storm_count"),
                    spread: r.float(at::ID, "storm_spread"),
                    speed: r.float(at::ID, "storm_speed"),
                    power: r.int(at::ID, "storm_power"),
                    distance: r.float(at::ID, "storm_distance"),
                    aim: r.choice(at::ID, "storm_aim"),
                }
            });
            (0..s.count)
                .map(|i| {
                    at::fireball_command(
                        [eye[0], eye[1], eye[2]],
                        [f64::from(look[0]), f64::from(look[1]), f64::from(look[2])],
                        i,
                        s.count,
                        &s,
                        rng,
                    )
                })
                .collect()
        }
        Some("strike") => {
            let s = runtime::with(|rt| {
                let r = &rt.registry;
                at::Strike {
                    count: r.int(at::ID, "strike_count"),
                    radius: r.float(at::ID, "strike_radius"),
                    height: r.float(at::ID, "strike_height"),
                    speed: r.float(at::ID, "strike_speed"),
                    power: r.int(at::ID, "strike_power"),
                }
            });
            // The point looked at, or 32 blocks ahead.
            let center = game
                .clip_ray(eye, [f64::from(look[0]), f64::from(look[1]), f64::from(look[2])], 128.0)
                .map(|h| [f64::from(h.pos[0]) + 0.5, f64::from(h.pos[1]) as f64 + 1.0, f64::from(h.pos[2]) + 0.5])
                .unwrap_or([
                    eye[0] + f64::from(look[0]) * 32.0,
                    eye[1] + f64::from(look[1]) * 32.0,
                    eye[2] + f64::from(look[2]) * 32.0,
                ]);
            (0..s.count).map(|i| at::airstrike_command(center, i, &s, rng)).collect()
        }
        _ => {
            return vec![
                ::mors::core::lang::tr("Use .admin storm or .admin strike (needs op on the server).").into_owned(),
            ];
        }
    };
    let n = commands.len();
    runtime::with(|rt| rt.modules.admin_queue.extend(commands));
    vec![::mors::core::lang::trf("Admin Tools: queued {n} fireballs.", &[("n", &n.to_string())])]
}

/// Fake Player: spawned, kept and removed by packets of our own, applied as the server's are.
pub(in crate::game) fn fake_player(game: &mut Game<'_>) {
    use ::mors::core::modules::fake_player as fp;
    use horizon_protocol::packets::play::{self, Clientbound as C};
    let (on, name, health, copy, follow, delay, entity) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(fp::ID) && !r.panicked(),
            fp::name(r.text(fp::ID, "name")),
            r.float(fp::ID, "health") as f32,
            r.bool(fp::ID, "copy"),
            r.choice(fp::ID, "mode") == "follow",
            r.int(fp::ID, "delay") as usize,
            rt.modules.fake_player.entity,
        )
    });
    if game.player.is_none() || game.remote.is_none() {
        // Another world or none: its entities are gone.
        runtime::with(|rt| (rt.modules.fake_player.entity = None, rt.modules.fake_player.steps.clear()));
        return;
    }
    let there = entity.is_some_and(|(id, _)| game.mobs.iter().any(|m| m.id as i32 == id && !m.removed));
    if !on {
        if let Some((id, uuid)) = entity {
            let _ = game.apply_packet(C::RemoveEntities(play::RemoveEntities { ids: vec![id] }));
            let _ = game.apply_packet(C::PlayerInfoRemove(play::PlayerInfoRemove { uuids: vec![uuid] }));
            runtime::with(|rt| (rt.modules.fake_player.entity = None, rt.modules.fake_player.steps.clear()));
        }
        return;
    }
    let Some(p) = game.player.as_ref() else { return };
    let now: fp::Step = ([p.position.x, p.position.y, p.position.z], game.yaw, game.pitch);
    if !there {
        spawn_fake(game, &name, now);
        runtime::with(|rt| rt.modules.fake_player.steps.clear());
        let Some((id, _)) = runtime::with(|rt| rt.modules.fake_player.entity) else { return };
        let gear: Vec<Option<horizon_client::items::ItemStack>> = if copy {
            let armor = |k: usize| game.armor[k].clone();
            vec![game.held().cloned(), game.offhand.clone(), armor(3), armor(2), armor(1), armor(0)]
        } else {
            Vec::new()
        };
        if let Some(i) = game.mobs.iter().position(|m| m.id as i32 == id) {
            game.mobs.update(i, |m| {
                m.health = health;
                for (slot, stack) in gear.iter().enumerate() {
                    m.set_equipment_stack(slot, stack.clone());
                }
            });
        }
        return;
    }
    let Some((id, _)) = entity else { return };
    if runtime::with(|rt| std::mem::take(&mut rt.modules.fake_player.struck)) {
        let _ = game.apply_packet(C::HurtAnimation(play::HurtAnimation { id, yaw: game.yaw }));
    }
    if !follow {
        return;
    }
    let Some((at, yaw, pitch)) = runtime::with(|rt| rt.modules.fake_player.follow(now, delay)) else { return };
    let _ = game.apply_packet(C::EntityPositionSync(play::EntityPositionSync {
        id,
        path: play::PositionPath::Linear(at),
        yaw,
        pitch,
        head_yaw: yaw,
        on_ground: true,
    }));
    let _ =
        game.apply_packet(C::RotateHead(play::RotateHead { id, head_yaw: horizon_protocol::buf::pack_degrees(yaw) }));
}

fn spawn_fake(game: &mut Game<'_>, name: &str, (at, yaw, pitch): ::mors::core::modules::fake_player::Step) {
    use ::mors::core::modules::fake_player as fp;
    use horizon_protocol::packets::play::{self, Clientbound as C};
    let Some(kind) = game.remote.as_ref().and_then(|r| {
        let types = r.builtin.get("minecraft:entity_type")?;
        (0..1024).find(|&i| types.name(i) == Some("minecraft:player"))
    }) else {
        return;
    };
    let made = runtime::with(|rt| {
        rt.modules.fake_player.made += 1;
        rt.modules.fake_player.made
    });
    let id = fp::FIRST_ID + made;
    let uuid = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos()) | 1;
    let info = play::PlayerInfo { uuid, name: Some(name.to_owned()), listed: Some(false), ..Default::default() };
    // Add the player, not listed in the tab list.
    let _ = game.apply_packet(C::PlayerInfoUpdate(play::PlayerInfoUpdate { actions: 1 | 8, entries: vec![info] }));
    let turned = horizon_protocol::buf::pack_degrees(yaw);
    let _ = game.apply_packet(C::AddEntity(play::AddEntity {
        id,
        uuid,
        kind,
        position: at,
        velocity: [0.0; 3],
        pitch: horizon_protocol::buf::pack_degrees(pitch),
        yaw: turned,
        head_yaw: turned,
        data: 0,
    }));
    runtime::with(|rt| rt.modules.fake_player.entity = Some((id, uuid)));
}

/// Fake Player: a packet about the stand-in stays here (a blow on it only makes it flinch).
pub(in crate::game) fn fake_player_outgoing(packet: &horizon_protocol::packets::play::Serverbound) -> bool {
    use horizon_protocol::packets::play::Serverbound as S;
    let id = match packet {
        S::Attack(a) => a.id,
        S::Interact(i) => i.id,
        _ => return false,
    };
    let attack = matches!(packet, S::Attack(_));
    runtime::with(|rt| {
        let ours = rt.modules.fake_player.is(id);
        rt.modules.fake_player.struck |= ours && attack;
        ours
    })
}

/// Discord Presence: what to show, put together twice a second and sent when it changed (no
/// oftener than Discord takes it). Off or Panic closes the connection, which takes it down.
pub(in crate::game) fn discord(game: &Game<'_>) {
    use ::mors::core::modules::discord_presence as dp;
    use ::mors::core::registry::NoticeKind;
    /// Ticks between looks, and between changes.
    const LOOK: u64 = 10;
    const CHANGE: u32 = 300;
    let on = runtime::with(|rt| {
        let on = rt.registry.is_on(dp::ID) && !rt.registry.panicked();
        if !on && (rt.modules.discord.link.is_some() || rt.modules.discord.told.is_some()) {
            rt.modules.discord = Default::default();
        }
        rt.modules.discord.wait = rt.modules.discord.wait.saturating_sub(1);
        // Its own count: this also runs in the menus.
        rt.modules.discord.ticks += 1;
        on && rt.modules.discord.ticks % LOOK == 1
    });
    if !on {
        return;
    }
    let in_world = game.player.is_some();
    let server = match game.last_server.address() {
        _ if !in_world => String::new(),
        Some(address) => address.to_owned(),
        None => "single player".to_owned(),
    };
    let player = game.remote.as_ref().and_then(|r| r.players.get(&r.profile).cloned()).unwrap_or_default();
    let dimension = if in_world { game.dim.id().to_owned() } else { "In the menus".to_owned() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    runtime::with(|rt| {
        let r = &rt.registry;
        let id = dp::app_id(r.text(dp::ID, "app_id")).map(str::to_owned);
        let facts = dp::Facts { server, dimension, player, modules: (0..r.len()).filter(|&i| r.state(i).on).count() };
        let (line1, line2) = (dp::line(r.text(dp::ID, "line1"), &facts), dp::line(r.text(dp::ID, "line2"), &facts));
        let timed = r.bool(dp::ID, "time");
        let s = &mut rt.modules.discord;
        let since = *s.since.get_or_insert(now);
        let Some(id) = id else {
            if s.told.is_none() {
                s.told = Some(dp::Status::NoDiscord);
                s.link = None;
                rt.registry.notify(
                    NoticeKind::Warn,
                    ::mors::core::lang::tr(
                        "Discord Presence needs your application's ID: .set discord_presence app_id <digits>",
                    )
                    .into_owned(),
                );
            }
            return;
        };
        let activity = dp::Activity { details: line1, state: line2, start: timed.then_some(since) };
        match &s.link {
            Some(link) if link.id == id => {
                if activity != s.shown && s.wait == 0 {
                    link.show(activity.clone());
                    s.shown = activity;
                    s.wait = CHANGE;
                }
            }
            _ => {
                s.link = Some(dp::Link::open(&id, activity.clone()));
                s.shown = activity;
                s.wait = CHANGE;
                s.told = None;
            }
        }
        // Each new state of the connection is told once.
        if let Some(status) = s.link.as_ref().and_then(dp::Link::status)
            && s.told.as_ref() != Some(&status)
        {
            s.told = Some(status.clone());
            let (kind, text) = match status {
                dp::Status::Shown => {
                    (NoticeKind::Good, ::mors::core::lang::tr("Discord Presence: shown.").into_owned())
                }
                dp::Status::NoDiscord => (
                    NoticeKind::Warn,
                    ::mors::core::lang::tr("Discord Presence: no Discord app is running here.").into_owned(),
                ),
                dp::Status::Refused(why) => (
                    NoticeKind::Bad,
                    ::mors::core::lang::trf("Discord Presence: Discord refused: {why}", &[("why", &why)]),
                ),
            };
            rt.registry.notify(kind, text);
        }
    });
}

thread_local! {
    /// When the server last said anything.
    static HEARD: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Seconds since a multiplayer server last sent a packet (the HUD's lag notifier).
pub(in crate::game) fn silence(game: &Game<'_>) -> Option<f32> {
    game.remote.as_ref().filter(|_| game.last_server.address().is_some())?;
    HEARD.get().map(|t| t.elapsed().as_secs_f32())
}
