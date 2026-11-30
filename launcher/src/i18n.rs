//! The window's words: English in the code, other languages from `lang/<code>.json` (English key →
//! translation). A missing key shows the English.

use crate::settings::Language;
use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{OnceLock, RwLock},
};

static RU: &str = include_str!("../lang/ru.json");
static CURRENT: RwLock<Option<&'static HashMap<String, String>>> = RwLock::new(None);

fn table_ru() -> &'static HashMap<String, String> {
    static T: OnceLock<HashMap<String, String>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(RU).unwrap_or_default())
}

/// Whether the computer's own language is Russian (macOS: the first of AppleLanguages; else LANG).
pub fn system_is_ru() -> bool {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(first) = text.split('"').nth(1) {
            return first.starts_with("ru");
        }
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .is_some_and(|v| v.starts_with("ru"))
}

pub fn set_language(lang: Language) {
    let ru = match lang {
        Language::Ru => true,
        Language::En => false,
        Language::System => system_is_ru(),
    };
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = ru.then(table_ru);
}

pub fn is_ru() -> bool {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// `text` in the window's language. A key may carry its context after `|` ("Installed|tab"):
/// the English is the part before it.
pub fn tr(text: &str) -> Cow<'_, str> {
    let plain = text.split('|').next().unwrap_or(text);
    match *CURRENT.read().unwrap_or_else(|e| e.into_inner()) {
        Some(table) => table.get(text).map_or(Cow::Borrowed(plain), |t| Cow::Owned(t.clone())),
        None => Cow::Borrowed(plain),
    }
}

/// `text` translated, then each `{name}` replaced.
pub fn trf(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(text).into_owned();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// A Russian count word: 1 час, 2 часа, 5 часов.
pub fn plural_ru<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let (d10, d100) = (n % 10, n % 100);
    if d10 == 1 && d100 != 11 {
        one
    } else if (2..=4).contains(&d10) && !(12..=14).contains(&d100) {
        few
    } else {
        many
    }
}

/// Time played, as "36 h 12 min" / "36 ч 12 мин".
pub fn played(secs: u64) -> String {
    let (h, m) = (secs / 3600, secs / 60 % 60);
    let (hs, ms) = if is_ru() { ("ч", "мин") } else { ("h", "min") };
    match (h, m) {
        (0, m) => format!("{m} {ms}"),
        (h, 0) => format!("{h} {hs}"),
        (h, m) => format!("{h} {hs} {m} {ms}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_counts() {
        assert_eq!(plural_ru(1, "a", "b", "c"), "a");
        assert_eq!(plural_ru(3, "a", "b", "c"), "b");
        assert_eq!(plural_ru(11, "a", "b", "c"), "c");
        assert_eq!(plural_ru(22, "a", "b", "c"), "b");
        assert_eq!(plural_ru(25, "a", "b", "c"), "c");
    }

    #[test]
    fn the_russian_table_reads() {
        assert!(table_ru().len() > 10);
    }
}
