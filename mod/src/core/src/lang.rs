//! The client's words: English in the code, Russian from `mod/assets/mors/lang/ru_ru.json` (English text → translation).
//! Whatever has no translation shows its English, so a new module is usable before anyone translates it.
//! Commands, profiles, binds and saved settings keep the English ids and values: only what is drawn changes.
//!
//! A key may carry its context after `|` ("Add|a list's button"): the English is the part before it.
//! The table is JSON like the launcher's `lang/ru.json`, read here with std alone (the core has no dependencies).

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

static RU: &str = include_str!("../../../assets/mors/lang/ru_ru.json");
static RUSSIAN: AtomicBool = AtomicBool::new(false);

/// The Language setting's choices, in this order (`resolve` reads the index).
pub const CHOICES: [&str; 3] = ["Auto", "English", "Русский"];

fn table() -> &'static HashMap<String, String> {
    static T: OnceLock<HashMap<String, String>> = OnceLock::new();
    T.get_or_init(|| parse(RU).unwrap_or_default())
}

/// Every key of the Russian table, with its translation (for the tests that keep it whole).
pub fn entries() -> impl Iterator<Item = (&'static str, &'static str)> {
    table().iter().map(|(k, v)| (k.as_str(), v.as_str()))
}

/// Whether the choice (an index of [`CHOICES`]) means Russian: Auto follows the game's language `code`
/// (`ru_ru`), anything else is the choice itself.
pub fn resolve(choice: usize, game_code: &str) -> bool {
    match choice {
        1 => false,
        2 => true,
        _ => game_code.to_ascii_lowercase().starts_with("ru"),
    }
}

pub fn set_russian(on: bool) {
    RUSSIAN.store(on, Ordering::Relaxed);
}

pub fn is_russian() -> bool {
    #[cfg(test)]
    if let Some(forced) = tests_force::get() {
        return forced;
    }
    RUSSIAN.load(Ordering::Relaxed)
}

/// A language for this thread alone, so a test can draw in Russian while the others, running beside it, stay English.
#[cfg(test)]
pub mod tests_force {
    use std::cell::Cell;

    thread_local! {
        static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
    }

    pub fn get() -> Option<bool> {
        FORCED.with(Cell::get)
    }

    pub fn set(russian: Option<bool>) {
        FORCED.with(|f| f.set(russian));
    }
}

/// `text` in the client's language.
pub fn tr(text: &str) -> Cow<'_, str> {
    tr_in(is_russian(), text)
}

/// `text` in Russian when `russian`, else its English (without the context after `|`).
pub fn tr_in(russian: bool, text: &str) -> Cow<'_, str> {
    let plain = text.split('|').next().unwrap_or(text);
    if !russian {
        return Cow::Borrowed(plain);
    }
    table().get(text).map_or(Cow::Borrowed(plain), |t| Cow::Borrowed(t.as_str()))
}

/// A count with its noun: `one` for 1, else `other` (both with `{n}`). Russian has three forms, kept in the
/// table as `other|one`, `other|few` (2 to 4) and `other` itself (the rest); a missing one shows the English.
pub fn trn(n: usize, one: &str, other: &str) -> String {
    trn_in(is_russian(), n, one, other)
}

pub fn trn_in(russian: bool, n: usize, one: &str, other: &str) -> String {
    let count = n.to_string();
    let text = if russian && table().contains_key(other) {
        let form = match (n % 10, n % 100) {
            (_, 11..=14) => other.to_owned(),
            (1, _) => format!("{other}|one"),
            (2..=4, _) => format!("{other}|few"),
            _ => other.to_owned(),
        };
        table().get(&form).or_else(|| table().get(other)).cloned().unwrap_or_default()
    } else if n == 1 {
        one.to_owned()
    } else {
        other.to_owned()
    };
    text.replace("{n}", &count)
}

/// `text` translated, then each `{name}` replaced.
pub fn trf(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(text).into_owned();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// A flat JSON object of strings: `{"English": "Русский", ...}`.
fn parse(text: &str) -> Option<HashMap<String, String>> {
    let mut chars = text.chars().peekable();
    let mut out = HashMap::new();
    let skip = |c: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        while c.peek().is_some_and(|c| c.is_whitespace()) {
            c.next();
        }
    };
    skip(&mut chars);
    if chars.next()? != '{' {
        return None;
    }
    loop {
        skip(&mut chars);
        match chars.peek()? {
            '}' => return Some(out),
            ',' => {
                chars.next();
                continue;
            }
            _ => {}
        }
        let key = string(&mut chars)?;
        skip(&mut chars);
        if chars.next()? != ':' {
            return None;
        }
        skip(&mut chars);
        let value = string(&mut chars)?;
        out.insert(key, value);
    }
}

fn string(c: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if c.next()? != '"' {
        return None;
    }
    let mut s = String::new();
    loop {
        match c.next()? {
            '"' => return Some(s),
            '\\' => match c.next()? {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'u' => {
                    let hex: String = (0..4).filter_map(|_| c.next()).collect();
                    s.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => s.push(other),
            },
            ch => s.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_launchers_json_shape() {
        let t = parse(r#"{ "Range": "Дальность", "a\"b": "x\ny\u0041", "Add|a button": "Добавить" }"#).unwrap();
        assert_eq!(t["Range"], "Дальность");
        assert_eq!(t["a\"b"], "x\nyA");
        assert_eq!(t["Add|a button"], "Добавить");
        assert!(parse("[1]").is_none());
        assert!(parse(r#"{"a": "b""#).is_none());
    }

    #[test]
    fn a_missing_translation_shows_the_english_without_its_context() {
        assert_eq!(tr_in(true, "No such text|ctx"), "No such text");
        assert_eq!(tr_in(false, "Range"), "Range");
    }

    #[test]
    fn counts_take_the_russian_form_of_their_number() {
        // The table of a test is the real one: this key is in it for the list windows.
        let form = |n| trn_in(true, n, "{n} entry", "{n} entries");
        assert_eq!(form(1), "1 запись");
        assert_eq!(form(2), "2 записи");
        assert_eq!(form(5), "5 записей");
        assert_eq!(form(11), "11 записей");
        assert_eq!(form(21), "21 запись");
        assert_eq!(form(112), "112 записей");
        assert_eq!(trn_in(false, 1, "{n} entry", "{n} entries"), "1 entry");
        assert_eq!(trn_in(false, 3, "{n} entry", "{n} entries"), "3 entries");
    }

    #[test]
    fn the_choice_follows_the_game_or_is_itself() {
        assert!(resolve(0, "ru_ru"));
        assert!(resolve(0, "RU_RU"));
        assert!(!resolve(0, "en_us"));
        assert!(!resolve(1, "ru_ru"));
        assert!(resolve(2, "en_us"));
    }

    #[test]
    fn the_russian_table_is_whole() {
        assert!(entries().count() > 0, "ru.json does not read");
        for (key, ru) in entries() {
            let english = key.split('|').next().unwrap();
            assert!(!ru.trim().is_empty(), "{key}: empty");
            // Every {placeholder} of the English must be in the translation, and no other.
            fn holes(s: &str) -> Vec<&str> {
                let mut v: Vec<&str> = s.split('{').skip(1).filter_map(|p| p.split('}').next()).collect();
                v.sort_unstable();
                v
            }
            assert_eq!(holes(english), holes(ru), "{key}: placeholders differ");
            // Russian in the player's form of address: «вы», never «ты».
            for bad in [" ты ", " тебя ", " тебе ", " твой ", " твоя ", " твои ", " твоё "] {
                assert!(!format!(" {} ", ru.to_lowercase()).contains(bad), "{key}: «ты» form, use «вы»");
            }
        }
    }

    /// Every text the menu draws from the modules: the categories, each module's name and description, each
    /// setting's name, group, unit, action label and options. Their translations are kept whole by
    /// `the_modules_of_the_finished_categories_are_translated`.
    fn module_texts(only: Option<crate::module::Category>) -> Vec<(String, &'static str)> {
        use crate::{module::Category, setting::Kind};
        let mut out: Vec<(String, &'static str)> = Vec::new();
        let mut add = |who: &str, text: &'static str| {
            if !text.is_empty() {
                out.push((who.to_owned(), text));
            }
        };
        for c in Category::ALL {
            if only.is_none() {
                add("category", c.name());
            }
        }
        for info in crate::modules::all() {
            if only.is_some_and(|c| c != info.category) {
                continue;
            }
            add(info.id, info.name);
            add(info.id, info.help);
            for s in &info.settings {
                add(info.id, s.name);
                add(info.id, s.group);
                match &s.kind {
                    Kind::Int { unit, .. } | Kind::Float { unit, .. } => add(info.id, unit),
                    Kind::Action(label) => add(info.id, label),
                    Kind::Choice(options) | Kind::Multi(options) => options.iter().for_each(|o| add(info.id, o)),
                    _ => {}
                }
            }
        }
        out
    }

    /// Writes what has no translation yet, one English text a line, to the file named by MORS_DUMP_LANG
    /// (`cargo test dump_missing -- --ignored`): the list a translator starts from.
    #[test]
    #[ignore]
    fn dump_missing() {
        let path = std::env::var("MORS_DUMP_LANG").expect("MORS_DUMP_LANG names the file to write");
        let mut seen = std::collections::BTreeSet::new();
        for (_, text) in module_texts(None) {
            if !table().contains_key(text) {
                seen.insert(text);
            }
        }
        std::fs::write(path, seen.into_iter().collect::<Vec<_>>().join("\n")).unwrap();
    }

    /// A module added without its Russian shows English there, so the test fails until it has some: every text
    /// of every module that holds a word (two letters in a row) must be in the table. And a text no module has any more must go.
    #[test]
    fn the_modules_are_translated_and_the_table_has_no_stale_module_text() {
        let used: std::collections::HashSet<&str> = module_texts(None).into_iter().map(|(_, t)| t).collect();
        let missing: Vec<String> = module_texts(None)
            .into_iter()
            .filter(|(_, t)| {
                t.as_bytes().windows(2).any(|w| w.iter().all(u8::is_ascii_alphabetic)) && !table().contains_key(*t)
            })
            .map(|(who, t)| format!("{who}: {t:?}"))
            .collect();
        assert!(
            missing.is_empty(),
            "no Russian for (add it to mod/assets/mors/lang/ru_ru.json):\n{}",
            missing.join("\n")
        );
        // What the screens draw outside the modules is checked by the screens' own tests; a module's own text
        // that was reworded leaves its old key behind, found here by the sign every module text shares: it is
        // a key that no screen and no module uses. The screens' words are the ones in CHROME.
        let stale: Vec<&str> = entries()
            .map(|(k, _)| k)
            .filter(|k| !used.contains(k) && !CHROME.contains(k) && !k.contains('|') && !in_sources(k))
            .collect();
        assert!(stale.is_empty(), "in ru_ru.json but in no module and not in CHROME: {stale:?}");
    }

    /// The files whose literals the windows and their messages are made of: a table key found in none of them
    /// (as a Rust string) is one nobody asks for any more.
    const SOURCES: &[&str] = &[
        include_str!("command.rs"),
        include_str!("hud_layout.rs"),
        include_str!("hud_layout/content.rs"),
        include_str!("hud_layout/editor.rs"),
        include_str!("modules/flag_check.rs"),
        include_str!("modules/inventory_tracker.rs"),
        include_str!("modules/marker.rs"),
        include_str!("modules/notebot.rs"),
        include_str!("modules/notifier.rs"),
        include_str!("modules/plugin_scan.rs"),
        include_str!("modules/stealth_tunnel.rs"),
        include_str!("modules/swarm.rs"),
        include_str!("modules/villager_roller.rs"),
        include_str!("modules/waypoints.rs"),
        include_str!("profile.rs"),
        include_str!("registry.rs"),
        include_str!("runtime.rs"),
        include_str!("seed/advice.rs"),
        include_str!("seed/state.rs"),
        include_str!("seed/window.rs"),
        include_str!("setting.rs"),
        include_str!("title.rs"),
        include_str!("windows/mod.rs"),
        include_str!("windows/accounts.rs"),
        include_str!("windows/proxies.rs"),
        include_str!("windows/profiles.rs"),
        include_str!("share.rs"),
        include_str!("share/files.rs"),
        include_str!("share/profiles.rs"),
        include_str!("../../game/aim.rs"),
        include_str!("../../game/build.rs"),
        include_str!("../../game/bus.rs"),
        include_str!("../../game/camera.rs"),
        include_str!("../../game/chatlog.rs"),
        include_str!("../../game/claims.rs"),
        include_str!("../../game/dig.rs"),
        include_str!("../../game/fish.rs"),
        include_str!("../../game/hands.rs"),
        include_str!("../../game/hud.rs"),
        include_str!("../../game/inventory.rs"),
        include_str!("../../game/miner.rs"),
        include_str!("../../game/misc.rs"),
        include_str!("../../game/movement.rs"),
        include_str!("../../game/net.rs"),
        include_str!("../../game/player.rs"),
        include_str!("../../game/road.rs"),
        include_str!("../../game/seed.rs"),
        include_str!("../../game/seed_esp.rs"),
        include_str!("../../game/server.rs"),
        include_str!("../../game/swarm.rs"),
        include_str!("../../game/tune.rs"),
        include_str!("../../game/tunnel.rs"),
        include_str!("../../game/villager.rs"),
        include_str!("../../game/watch.rs"),
        include_str!("../../game/windows.rs"),
        include_str!("../../game/world.rs"),
    ];

    fn in_sources(key: &str) -> bool {
        let escaped = key.replace('\\', "\\\\").replace('"', "\\\"");
        let plain = format!("\"{escaped}\"");
        let unicode = format!("\"{}\"", escaped.replace('\u{2019}', "\\u{2019}"));
        SOURCES.iter().any(|s| s.contains(&plain) || s.contains(&unicode))
    }

    /// The words the menu and its windows draw themselves (not a module's), each translated in `ru.json`.
    const CHROME: &[&str] = &[
        "Profile",
        "Edit HUD",
        "Reset layout",
        "Search modules and settings",
        "press a key…",
        "Key bind",
        "None",
        "{key} (hold)",
        "Left click",
        "Right click",
        "Middle click",
        "Mouse {n}",
        "Search",
        "Chosen",
        "Chosen ({n})",
        "All",
        "Reset",
        "Clear",
        "Nothing chosen yet",
        "Nothing here",
        "Add {name}",
        "Max {n}",
        "Add",
        "New entry",
        "No entries yet",
        "{n} entries",
    ];

    #[test]
    fn the_menus_own_words_are_translated() {
        for text in CHROME {
            assert!(table().contains_key(*text), "{text:?} has no Russian");
        }
    }

    #[test]
    fn notices_speak_russian() {
        tests_force::set(Some(true));

        let mut r = crate::registry::tests::sample();
        r.key("key.keyboard.r", true);
        let n = r.take_notices();
        assert_eq!(n[0].text, "Аура убийства вкл.");
        r.key("key.keyboard.r", true);
        let n = r.take_notices();
        assert_eq!(n[0].text, "Аура убийства выкл.");

        let mut w = crate::modules::notifier::Watcher::default();
        assert_eq!(w.popped("Steve"), "Steve потратил 1 тотем");
        assert_eq!(w.popped("Steve"), "Steve потратил 2 тотема");
        assert_eq!(w.died("Steve").as_deref(), Some("Steve погиб, потратив 2 тотема"));

        assert_eq!(crate::modules::flag_check::line(3, 1.5), "Откат #3 (1.5 бл.)");

        let ref_mob = crate::modules::stealth_tunnel::Refusal { pos: [1, 2, 3], by_mob: true };
        assert!(ref_mob.text().contains("Скрытный тоннель на паузе"));

        tests_force::set(None);
    }

    #[test]
    fn command_replies_speak_russian() {
        tests_force::set(Some(true));

        let mut r = crate::registry::tests::sample();
        let dir = std::env::temp_dir().join(format!("mors-lang-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let shared = crate::share::Shared::at(dir.clone());
        let run = |r: &mut crate::registry::Registry, line: &str| crate::command::run(r, &shared, "", line);

        assert_eq!(run(&mut r, "t ka"), vec!["Аура убийства вкл."]);
        assert!(run(&mut r, "help")[0].contains("включить или выключить модуль"));
        assert_eq!(run(&mut r, "nope"), vec!["Нет команды .nope. Введите .help."]);
        assert_eq!(run(&mut r, "friend add Notch"), vec!["Notch добавлен в друзья."]);
        assert_eq!(run(&mut r, "modules combat"), vec!["Бой: Аура убийства*"]);
        assert!(run(&mut r, "settings ka")[0].starts_with("Аура убийства (вкл., r)"));
        assert!(run(&mut r, "set ka range nope")[0].contains("число"));

        let _ = std::fs::remove_dir_all(&dir);
        tests_force::set(None);
    }
}
