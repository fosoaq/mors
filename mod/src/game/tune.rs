// Notebot, the game side. Added as `game::remote::mors_tune`. The song and the choice of blocks
// are the core's; here the song file and the note blocks are read, the blocks tuned (a use) and
// played (a dig started and dropped: in survival that only sounds the block).
use crate::game::Game;
use ::mors::core::modules::notebot::{self as nb, Phase};
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;
use horizon_protocol::packets::{
    Empty,
    play::{self, Serverbound as S},
};
use std::cell::RefCell;
use std::collections::VecDeque;

/// The farthest a block's middle may be from the eyes.
const REACH: f64 = 4.8;
/// A song file bigger than this is refused.
const MOST_BYTES: u64 = 8 << 20;

thread_local! {
    /// The tuning uses still to send, one block each.
    static USES: RefCell<VecDeque<[i32; 3]>> = const { RefCell::new(VecDeque::new()) };
}

fn songs_dir(game: &Game<'_>) -> std::path::PathBuf {
    game.native_data_dir(::mors::ID).join("songs")
}

/// `.songs`: what the songs folder holds.
pub(in crate::game) fn songs(game: &Game<'_>) -> Vec<String> {
    let dir = songs_dir(game);
    let _ = std::fs::create_dir_all(&dir);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect())
        .unwrap_or_default();
    names.sort();
    if names.is_empty() {
        return vec![::mors::core::lang::trf(
            "No songs yet. Put .nbs or .txt files in {dir}",
            &[("dir", &dir.display().to_string())],
        )];
    }
    names.truncate(100);
    vec![
        ::mors::core::lang::trf("Songs: {list}", &[("list", &names.join(", "))]),
        ::mors::core::lang::tr("Pick one with .set notebot song <name>").into_owned(),
    ]
}

/// The song named, from the songs folder only.
fn read(game: &Game<'_>, name: &str) -> Result<Vec<nb::Raw>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(::mors::core::lang::tr("Name a song: .set notebot song <name> (.songs lists them).").into_owned());
    }
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return Err(::mors::core::lang::tr("A song is a file in the songs folder, not a path.").into_owned());
    }
    let dir = songs_dir(game);
    let found = ["", ".nbs", ".txt"].iter().map(|end| format!("{name}{end}")).find(|n| dir.join(n).is_file());
    let Some(file) = found else {
        return Err(::mors::core::lang::trf("No song {name} in the songs folder.", &[("name", name)]));
    };
    let path = dir.join(&file);
    if std::fs::metadata(&path).map_or(true, |m| m.len() > MOST_BYTES) {
        return Err(::mors::core::lang::trf("{file} is too big.", &[("file", &file)]));
    }
    let bytes = std::fs::read(&path)
        .map_err(|e| ::mors::core::lang::trf("{file} can't be read: {e}", &[("file", &file), ("e", &e.to_string())]))?;
    nb::load(&file, &bytes)
}

/// The note block at `p`, if it can sound (air above it).
fn block(game: &Game<'_>, p: [i32; 3]) -> Option<nb::Block> {
    let registry = &game.pack.assets.registry;
    let state = registry.state(game.world.block(p[0], p[1], p[2]))?;
    if !state.name.ends_with("note_block") || !game.res.facts().is_air(game.world.block(p[0], p[1] + 1, p[2])) {
        return None;
    }
    let instrument = state.properties.get("instrument")?;
    let instrument = nb::INSTRUMENTS.iter().position(|i| i == instrument)? as u8;
    let note = state.properties.get("note")?.parse().ok()?;
    Some(nb::Block { pos: p, instrument, note })
}

fn middle(p: [i32; 3]) -> [f64; 3] {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5]
}

fn in_reach(eye: [f64; 3], p: [i32; 3]) -> bool {
    let m = middle(p);
    (0..3).map(|i| (m[i] - eye[i]).powi(2)).sum::<f64>() <= REACH * REACH
}

fn around(game: &Game<'_>) -> Vec<nb::Block> {
    let Some(eye) = game.eye_position() else { return Vec::new() };
    let at = eye.map(|v| v.floor() as i32);
    let mut out = Vec::new();
    for dx in -5..=5 {
        for dy in -5..=5 {
            for dz in -5..=5 {
                let p = [at[0] + dx, at[1] + dy, at[2] + dz];
                if in_reach(eye, p)
                    && let Some(b) = block(game, p)
                {
                    out.push(b);
                }
            }
        }
    }
    out
}

/// Off, with the reason for the player.
fn stop(kind: NoticeKind, why: String) {
    runtime::with(|rt| {
        rt.registry.notify(kind, why);
        if let Some(i) = rt.registry.index(nb::ID) {
            rt.registry.set_on(i, false);
        }
        rt.modules.notebot = Default::default();
    });
    USES.with_borrow_mut(VecDeque::clear);
}

fn look(game: &mut Game<'_>, p: [i32; 3]) {
    let Some(eye) = game.eye_position() else { return };
    let (yaw, pitch) = ::mors::core::modules::kill_aura::look_at(eye, middle(p));
    let on_ground = game.player.as_ref().is_some_and(|p| p.ground.on_ground);
    game.send(S::MovePlayerRot(play::MovePlayerRot { yaw, pitch, flags: u8::from(on_ground) }));
}

fn swing(game: &mut Game<'_>) {
    game.swing_arm();
    game.send(S::Punch(Empty));
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let on = runtime::with(|rt| rt.registry.is_on(nb::ID) && !rt.registry.panicked());
    if !on || game.player.is_none() || game.remote.is_none() {
        runtime::with(|rt| {
            if rt.modules.notebot.phase != Phase::Idle {
                rt.modules.notebot = Default::default();
            }
        });
        USES.with_borrow_mut(VecDeque::clear);
        return;
    }
    if !crate::game::remote::mors_combat::in_world(game, false) {
        return;
    }
    // Creative breaks a block a dig is started on.
    if game.creative {
        stop(
            NoticeKind::Warn,
            ::mors::core::lang::tr("Notebot needs survival: in creative, playing a note breaks the block.")
                .into_owned(),
        );
        return;
    }
    match runtime::with(|rt| rt.modules.notebot.phase.clone()) {
        Phase::Idle => prepare(game),
        Phase::Tuning(wait) if wait > 0 => runtime::with(|rt| rt.modules.notebot.phase = Phase::Tuning(wait - 1)),
        Phase::Tuning(_) => tune(game),
        Phase::Playing(t) => play(game, t),
    }
}

fn prepare(game: &mut Game<'_>) {
    let (name, any, transpose, chords) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.text(nb::ID, "song").to_owned(),
            r.choice(nb::ID, "instruments") == "any",
            r.bool(nb::ID, "transpose"),
            r.bool(nb::ID, "polyphonic"),
        )
    });
    let song = match read(game, &name) {
        Ok(notes) => nb::Song::new(&notes, any, transpose, chords),
        Err(why) => return stop(NoticeKind::Bad, why),
    };
    let voices = song.voices();
    if voices.is_empty() {
        return stop(
            NoticeKind::Bad,
            ::mors::core::lang::tr("The song has no notes a note block can play.").into_owned(),
        );
    }
    let found = around(game);
    let (blocks, missing) = nb::assign(&voices, &found);
    if missing > 0 {
        return stop(
            NoticeKind::Warn,
            ::mors::core::lang::trf(
                "Notebot needs {need} more within reach (air above each).",
                &[("need", &nb::wanted(&voices, &found))],
            ),
        );
    }
    runtime::with(|rt| {
        rt.registry.notify(
            NoticeKind::Info,
            ::mors::core::lang::trf(
                "Notebot: tuning {blocks}.",
                &[("blocks", &::mors::core::lang::trn(blocks.len(), "{n} block", "{n} blocks"))],
            ),
        );
        rt.modules.notebot = nb::State { phase: Phase::Tuning(0), song, blocks, used: false, turn: 0 };
    });
    USES.with_borrow_mut(VecDeque::clear);
}

/// One use a step; once all are sent and the server has had time, the blocks are read again.
fn tune(game: &mut Game<'_>) {
    let (delay, check, rotate, swings) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.int(nb::ID, "tune_delay") as u32,
            r.int(nb::ID, "check_delay") as u32,
            r.bool(nb::ID, "rotate"),
            r.bool(nb::ID, "swing"),
        )
    });
    if let Some(pos) = USES.with_borrow_mut(VecDeque::pop_front) {
        if rotate {
            look(game, pos);
        }
        // A sneaking use would place the held block instead.
        game.remote_send_carried();
        let sequence = game.next_sequence();
        game.send(S::UseItemOn(play::UseItemOn {
            hand: 0,
            pos,
            face: 1,
            cursor: [0.5, 1.0, 0.5],
            inside: false,
            world_border: false,
            sequence,
        }));
        if swings {
            swing(game);
        }
        let more = USES.with_borrow(|u| !u.is_empty());
        runtime::with(|rt| rt.modules.notebot.phase = Phase::Tuning(if more { delay } else { check }));
        return;
    }
    let blocks = runtime::with(|rt| rt.modules.notebot.blocks.clone());
    let mut uses = VecDeque::new();
    for ((_, want), pos) in blocks {
        let Some(now) = block(game, pos) else {
            return stop(
                NoticeKind::Warn,
                ::mors::core::lang::tr("A note block of the song is gone or covered.").into_owned(),
            );
        };
        uses.extend((0..nb::clicks(now.note, want)).map(|_| pos));
    }
    if uses.is_empty() {
        runtime::with(|rt| {
            rt.registry.notify(NoticeKind::Good, ::mors::core::lang::tr("Notebot: playing.").into_owned());
            rt.modules.notebot.phase = Phase::Playing(0);
        });
        return;
    }
    USES.set(uses);
}

fn play(game: &mut Game<'_>, t: u32) {
    let (due, end, again, rotate, swings) = runtime::with(|rt| {
        let again = rt.registry.bool(nb::ID, "loop");
        let (rotate, swings) = (rt.registry.bool(nb::ID, "rotate"), rt.registry.bool(nb::ID, "swing"));
        let s = &rt.modules.notebot;
        let due: Vec<[i32; 3]> = s.song.ticks.get(&t).map_or_else(Vec::new, |voices| {
            voices.iter().filter_map(|v| s.blocks.iter().find(|b| b.0 == *v).map(|b| b.1)).collect()
        });
        (due, s.song.end(), again, rotate, swings)
    });
    let eye = game.eye_position();
    for pos in due {
        // Walked off: the rest of the chord still sounds.
        if !eye.is_some_and(|eye| in_reach(eye, pos)) {
            continue;
        }
        if rotate {
            look(game, pos);
        }
        crate::game::remote::mors_dig::tap(game, pos);
        if swings {
            swing(game);
        }
    }
    if t < end {
        runtime::with(|rt| rt.modules.notebot.phase = Phase::Playing(t + 1));
    } else if again {
        // A second's rest before it starts over.
        runtime::with(|rt| rt.modules.notebot.phase = Phase::Tuning(20));
    } else {
        stop(NoticeKind::Info, ::mors::core::lang::tr("Notebot: the song is over.").into_owned());
    }
}
