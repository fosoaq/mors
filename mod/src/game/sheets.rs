// The title screen's Profiles sheet, the game side: the list of saved profiles, loading, saving and
// deleting them through the same commands as `.profile` (core `sheet`). Added as `game::mors_sheets`.
use crate::game::Game;
use ::mors::core::profile::Store;
use ::mors::core::runtime;
use ::mors::core::sheet::{Act, Entry, Kind, Sheet};

fn store() -> runtime::FsStore {
    runtime::FsStore::new(&Game::mod_data_root().join(::mors::ID))
}

fn entries(kind: Kind) -> Vec<Entry> {
    match kind {
        Kind::Profiles => {
            let s = store();
            let current = runtime::current(&s);
            s.list()
                .into_iter()
                .map(|n| Entry { current: n == current, label: n.clone(), key: n, note: String::new(), removable: true })
                .collect()
        }
        Kind::Accounts => Vec::new(),
    }
}

/// Opens the sheet over the title.
pub(in crate::game) fn open(game: &Game<'_>, kind: Kind) {
    crate::game::mors_gui::prepare(game, false);
    let e = entries(kind);
    runtime::with(|rt| {
        rt.modules.sheet = Some(Sheet::new(kind, e));
        rt.modules.title.overlay = Some(false);
    });
}

/// What the sheet asked for.
pub(in crate::game) fn act(game: &Game<'_>, act: Act) {
    let kind = runtime::with(|rt| rt.modules.sheet.as_ref().map(|s| s.kind));
    let Some(kind) = kind else { return };
    let line = match (kind, act) {
        (_, Act::None) => return,
        (_, Act::Close) => {
            crate::game::mors_gui::close_overlay(game);
            return;
        }
        (Kind::Profiles, Act::Use(n)) => format!("profile load {n}"),
        (Kind::Profiles, Act::Remove(n)) => format!("profile delete {n}"),
        (Kind::Profiles, Act::Add(n)) => format!("profile save {n}"),
        (Kind::Accounts, _) => return,
    };
    let said = runtime::with(|rt| ::mors::core::command::run(&mut rt.registry, &mut store(), &line));
    let new = entries(kind);
    runtime::with(|rt| {
        if let Some(s) = rt.modules.sheet.as_mut() {
            s.set_entries(new);
            s.say(said.into_iter().next().unwrap_or_default());
            if line.starts_with("profile save") {
                s.clear_input();
            }
        }
    });
}
