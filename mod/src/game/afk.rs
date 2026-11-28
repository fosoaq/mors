// Anti AFK, the game side. Added as `game::mors_afk`, a child of `game`, so it reaches the view,
// the player, the swing, the packets and the chat.
//
// At the end of each client tick the module is told whether the player touched the mouse (the
// view is not where the module left it) or the movement keys (the movement hook saw them), and
// does what it answers: the next tick's keys, a swing, a chat line, a turn to make. The turn is
// drawn each frame (`frame`), so it runs smooth at any frame rate.
use crate::game::{Game, Screen};
use ::mors::core::modules::anti_afk as afk;
use ::mors::core::runtime;
use horizon_protocol::packets::{Empty, play::Serverbound as S};

/// The end of each client tick.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    spammer(game);
    let (s, fight) = runtime::with(|rt| (afk::Settings::from(&rt.registry), rt.modules.kill_aura.fight.on()));
    let loading = game.remote.as_ref().is_some_and(|r| r.level_load.is_active());
    let alive = game.player.is_some() && game.title.is_none() && !matches!(game.screen, Screen::Dead | Screen::Win);
    let open = game.screen != Screen::Playing || game.sign_edit.is_some() || game.book.is_some();
    let allowed = s.enabled
        && alive
        && !loading
        && !game.pause
        && !game.spectator()
        && !(s.fights && fight)
        && (!open || s.screens);
    let (yaw, pitch) = (game.yaw, game.pitch);
    let turned = runtime::with(|rt| {
        rt.modules.anti_afk.left_look.is_some_and(|(y, p)| (y - yaw).abs() > 1e-3 || (p - pitch).abs() > 1e-3)
    });
    let touched = runtime::with(|rt| std::mem::take(&mut rt.modules.anti_afk.touched)) || turned;
    let at = game.player.as_ref().map_or([0.0; 2], |p| [p.position.x, p.position.z]);
    let seen = afk::Seen { allowed, touched, at, yaw, pitch, riding: game.riding.is_some() };
    let (doing, playing) = runtime::with(|rt| {
        let a = &mut rt.modules.anti_afk.afk;
        let d = a.step(&s, seen);
        (d, a.playing())
    });
    if doing.swing {
        game.swing_arm();
        game.send(S::Punch(Empty));
    }
    if let Some(line) = doing.say
        && let Err(e) = game.send_chat(&line)
    {
        log::warn!("Anti AFK: the chat line was not sent: {e}");
    }
    // Switch hotbar: another slot now and then while it plays.
    let (hotbar, every, random) = runtime::with(|rt| {
        let r = &rt.registry;
        (r.bool(afk::ID, "hotbar"), r.int(afk::ID, "hotbar_every").max(1) as u32 * 20, r.bool(afk::ID, "hotbar_random"))
    });
    if playing && hotbar && game.using.is_none() {
        let due = runtime::with(|rt| {
            let w = &mut rt.modules.anti_afk.hotbar_wait;
            *w = w.saturating_sub(1);
            if *w == 0 {
                *w = every;
                true
            } else {
                false
            }
        });
        if due {
            let next = if random {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
                (game.selected + 1 + t as usize % 8) % 9
            } else {
                (game.selected + 1) % 9
            };
            game.selected = next;
        }
    }
    runtime::with(|rt| {
        rt.modules.anti_afk.push = doing.push;
        rt.modules.anti_afk.left_look = Some((yaw, pitch));
    });
}

/// Each frame, before the mouse's own turn: a mouse move since the last frame stops the turn and
/// counts as input; else the turn or the spin goes on a frame's worth.
pub(in crate::game) fn frame(game: &mut Game<'_>, elapsed: std::time::Duration) {
    let (yaw, pitch) = (game.yaw, game.pitch);
    let look = runtime::with(|rt| {
        let st = &mut rt.modules.anti_afk;
        let moved = st.left_look.is_some_and(|(y, p)| (y - yaw).abs() > 1e-3 || (p - pitch).abs() > 1e-3);
        let look = if moved {
            st.touched = true;
            st.afk.let_go();
            None
        } else {
            st.afk.frame(yaw, pitch, elapsed.as_secs_f32())
        };
        st.left_look = Some(look.unwrap_or((yaw, pitch)));
        look
    });
    if let Some((y, p)) = look {
        game.yaw = y;
        game.pitch = p.clamp(-90.0, 90.0);
    }
}

/// The player's movement keys: the player's own input (a direction, the jump, the sneak pressed
/// or let go) counts as being back; else the module's keys for this tick.
pub(in crate::game) fn keys(keys: &mut horizon_client::sprint::Keys) {
    let [strafe, forward] = keys.direction();
    let moved = keys.forward || keys.backward || keys.left || keys.right || keys.jump || strafe != 0.0 || forward != 0.0;
    let shift = keys.shift;
    let (own, push) = runtime::with(|rt| {
        let st = &mut rt.modules.anti_afk;
        let own = moved || st.shift_was.is_some_and(|was| was != shift);
        st.shift_was = Some(shift);
        st.touched |= own;
        (own, st.push.take())
    });
    let Some(p) = push.filter(|_| !own) else { return };
    if p.forward != 0.0 || p.strafe != 0.0 {
        keys.forward = p.forward > 0.0;
        keys.backward = p.forward < 0.0;
        keys.left = p.strafe > 0.0;
        keys.right = p.strafe < 0.0;
        keys.analog = Some([p.strafe, p.forward]);
    }
    keys.jump |= p.jump;
    keys.shift |= p.sneak;
}

/// Spammer: a line to chat every so often.
fn spammer(game: &mut Game<'_>) {
    use ::mors::core::modules::spammer as sp;
    let line = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(sp::ID) {
            rt.modules.spam.0 = 0;
            return None;
        }
        let (since, sent) = &mut rt.modules.spam;
        *since += 1;
        if i64::from(*since) < r.int(sp::ID, "delay") * 20 {
            return None;
        }
        *since = 0;
        let lines = r.list(sp::ID, "lines");
        if lines.is_empty() {
            return None;
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let i = sp::next(lines.len(), *sent, r.bool(sp::ID, "random"), seed);
        *sent += 1;
        let mut line = lines[i].clone();
        if r.bool(sp::ID, "suffix") {
            let tag: String = (0..4).map(|k| (b'a' + ((seed >> (k * 5)) % 26) as u8) as char).collect();
            line = format!("{line} {tag}");
        }
        Some(line)
    });
    if let Some(line) = line.filter(|_| game.player.is_some())
        && let Err(e) = game.send_chat(&line)
    {
        log::warn!("Spammer: the line was not sent: {e}");
    }
}
