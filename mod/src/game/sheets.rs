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
        Kind::Accounts => accounts(),
    }
}

/// The file the offline nicks are kept in, one a line.
fn nicks_file() -> std::path::PathBuf {
    Game::mod_data_root().join(::mors::ID).join("accounts.txt")
}

fn nicks() -> Vec<String> {
    std::fs::read_to_string(nicks_file()).map(|t| t.lines().map(|l| l.trim().to_owned()).filter(|l| valid_nick(l)).collect()).unwrap_or_default()
}

fn save_nicks(list: &[String]) -> Result<(), String> {
    let path = nicks_file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, list.join("\n")).map_err(|e| e.to_string())
}

/// A Minecraft name: 3 to 16 letters, digits and underscores.
fn valid_nick(n: &str) -> bool {
    (3..=16).contains(&n.chars().count()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The launcher's signed-in accounts (Microsoft), then the offline nicks.
fn accounts() -> Vec<Entry> {
    let current = horizon_client::auth::current();
    let offline = horizon_client::auth::offline_name();
    let mut out: Vec<Entry> = crate::game::split::launcher::accounts()
        .iter()
        .map(|a| Entry {
            key: format!("ms:{:032x}", a.uuid),
            label: a.name.clone(),
            note: if a.expired() { "Microsoft, expired".into() } else { "Microsoft".into() },
            removable: false,
            current: current.as_ref().is_some_and(|c| c.uuid == a.uuid),
        })
        .collect();
    // The account the game started with is there even when the launcher listed no others.
    if let Some(c) = current.as_ref().filter(|c| !out.iter().any(|e| e.key == format!("ms:{:032x}", c.uuid))) {
        out.insert(0, Entry { key: format!("ms:{:032x}", c.uuid), label: c.name.clone(), note: "Microsoft".into(), removable: false, current: true });
    }
    out.extend(nicks().into_iter().map(|n| Entry { current: current.is_none() && offline.as_deref() == Some(n.as_str()), key: format!("off:{n}"), label: n, note: "Offline".into(), removable: true }));
    out
}

/// What an Accounts action did, for the line under the list.
fn account_act(act: Act) -> String {
    match act {
        Act::Use(k) => {
            if let Some(hex) = k.strip_prefix("ms:") {
                let found = crate::game::split::launcher::accounts().into_iter().find(|a| format!("{:032x}", a.uuid) == hex);
                let Some(a) = found.or_else(|| horizon_client::auth::current().filter(|c| format!("{:032x}", c.uuid) == hex)) else {
                    return "That account is not in the launcher any more.".into();
                };
                if a.expired() {
                    return format!("{}'s sign-in expired: sign in again in the launcher.", a.name);
                }
                horizon_client::auth::switch_to(horizon_client::auth::AuthSession::new(&a.name, a.uuid, a.access_token()));
                format!("Playing as {} (Microsoft) from the next join.", a.name)
            } else if let Some(n) = k.strip_prefix("off:") {
                horizon_client::auth::go_offline(n);
                format!("Playing as {n} (offline) from the next join: offline-mode servers only.")
            } else {
                String::new()
            }
        }
        Act::Add(n) => {
            if !valid_nick(&n) {
                return "A name is 3 to 16 letters, digits and _.".into();
            }
            let mut all = nicks();
            if all.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
                return format!("{n} is there already.");
            }
            all.push(n.clone());
            match save_nicks(&all) {
                Ok(()) => format!("Added {n}."),
                Err(e) => e,
            }
        }
        Act::Remove(k) => {
            let n = k.strip_prefix("off:").unwrap_or(&k).to_owned();
            let all: Vec<String> = nicks().into_iter().filter(|x| *x != n).collect();
            match save_nicks(&all) {
                Ok(()) => format!("Removed {n}."),
                Err(e) => e,
            }
        }
        _ => String::new(),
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
        (Kind::Accounts, a) => {
            let said = account_act(a.clone());
            let new = entries(kind);
            runtime::with(|rt| {
                if let Some(s) = rt.modules.sheet.as_mut() {
                    s.set_entries(new);
                    s.say(said);
                    if matches!(a, Act::Add(_)) && !s.message.starts_with("A name") && !s.message.contains("already") {
                        s.clear_input();
                    }
                }
            });
            return;
        }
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
