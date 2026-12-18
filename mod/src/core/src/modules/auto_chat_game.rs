//! Auto Chat Game: answers the little games a server runs in chat, with no outside service: a sum to
//! work out ("Solve: 12 + 7 * 3") or a word to type first ("Type 'dragon' to win"). The word games that
//! need a dictionary (unscramble) are left alone.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_chat_game";

/// The answer waiting to be sent and the line it answered.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// What to say and the ticks left to say it.
    pub pending: Option<(String, u32)>,
    last: String,
    /// Ticks until another game may be answered.
    cool: u32,
}

impl State {
    /// A chat line came in: queue an answer `delay_ms` (a little more or less) from now.
    /// `salt` makes the wait differ from game to game.
    pub fn heard(&mut self, text: &str, math: bool, retype: bool, delay_ms: i64, salt: u64, prefix: &str) {
        if self.pending.is_some() || text == self.last || self.cool > 0 || !prefix.is_empty() && !text.contains(prefix)
        {
            return;
        }
        if let Some(a) = answer(text, math, retype) {
            let ms = delay_ms as f64 * (0.7 + 0.6 * (salt % 1000) as f64 / 1000.0);
            self.last = text.to_owned();
            self.pending = Some((a, (ms / 50.0).round().max(1.0) as u32));
            self.cool = 100;
        }
    }

    /// Once a tick: the answer to send now, if its time has come.
    pub fn tick(&mut self) -> Option<String> {
        self.cool = self.cool.saturating_sub(1);
        let (_, left) = self.pending.as_mut()?;
        *left = left.saturating_sub(1);
        if *left == 0 { self.pending.take().map(|(a, _)| a) } else { None }
    }

    pub fn reset(&mut self) {
        self.pending = None;
    }
}

pub fn info() -> Info {
    Info::new(
        ID,
        "Auto Chat Game",
        Category::Server,
        "Answers the sums and the type-this-first games the server runs in chat.",
    )
    .setting(Setting::bool("math", "Sums", true))
    .setting(Setting::bool("retype", "Type the word", true))
    .setting(Setting::text("prefix", "Only lines with", "").help(
        "Answers only lines that contain this (the game's tag, as [Quiz]); empty: any line that looks like a game.",
    ))
    .setting(
        Setting::int("delay", "Delay", 1500, 300, 6000)
            .unit(" ms")
            .help("How long it waits to answer, a little different each time."),
    )
}

/// What a chat line asks for, if it is a game this module plays. Never a command: another player's
/// chat can reach here as a server's line, so a line that looks like a player's, and an answer with
/// anything but letters, digits, spaces and `- _ . ,`, is left alone.
pub fn answer(text: &str, math: bool, retype: bool) -> Option<String> {
    if from_player(text) {
        return None;
    }
    let a = if math && let Some(a) = sum(text) {
        Some(a)
    } else if retype {
        word(text)
    } else {
        None
    }?;
    let ok = a.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | ','))
        && !a.starts_with(['.', ' ']);
    ok.then_some(a)
}

/// The words a game's own line may start with before a colon.
const GAME_WORDS: &[&str] = &[
    "type",
    "solve",
    "quiz",
    "math",
    "calculate",
    "answer",
    "first",
    "write",
    "say",
    "game",
    "chatgame",
    "trivia",
    "hint",
    "retype",
    "copy",
    "repeat",
    "напиши",
    "введи",
    "скажи",
    "повтори",
    "реши",
];

/// A line that reads as a player's own: `<name> ...`, `name: ...` or `name » ...`.
fn from_player(text: &str) -> bool {
    let t = text.trim_start();
    if t.starts_with('<') {
        return true;
    }
    let Some(i) = t.find([':', '»', '>']) else { return false };
    let head = t[..i].trim();
    // A tag or a rank before the name ([VIP] steve: ...) is still a player's.
    let head = head.rsplit([' ', ']']).next().unwrap_or(head);
    let l = head.to_lowercase();
    !head.is_empty()
        && head.chars().count() <= 16
        && head.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !GAME_WORDS.contains(&l.as_str())
}

const SUM_WORDS: &[&str] =
    &["solve", "calculate", "what is", "what's", "math", "answer", "=", "equals", "посчита", "реши", "сколько", "?"];

fn sum(text: &str) -> Option<String> {
    let l = text.to_lowercase();
    if !SUM_WORDS.iter().any(|w| l.contains(w)) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let (value, end, ops) = expression(&chars, i);
            if ops > 0
                && let Some(v) = value
            {
                return Some(show(v));
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

/// The expression starting at `from`: its value, where it ends, and how many operators it has.
fn expression(c: &[char], from: usize) -> (Option<f64>, usize, usize) {
    let mut nums: Vec<f64> = Vec::new();
    let mut ops: Vec<char> = Vec::new();
    let mut i = from;
    let mut end = from;
    loop {
        let start = i;
        while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' && i + 1 < c.len() && c[i + 1].is_ascii_digit()) {
            i += 1;
        }
        let Ok(n) = c[start..i].iter().collect::<String>().parse::<f64>() else { break };
        nums.push(n);
        end = i;
        let mut j = i;
        while j < c.len() && c[j] == ' ' {
            j += 1;
        }
        let Some(&op) = c.get(j) else { break };
        let op = match op {
            '+' => '+',
            '-' | '−' => '-',
            '*' | 'x' | 'X' | '×' | '·' => '*',
            '/' | '÷' => '/',
            _ => break,
        };
        // A hyphen or `x` glued to digits both sides is a date or a size, not a sum.
        let spaced = j > i && c.get(j + 1) == Some(&' ');
        if matches!(op, '-') && !spaced {
            break;
        }
        if c[j] == 'x' || c[j] == 'X' {
            if !(spaced || j == i) {
                break;
            }
        }
        let mut k = j + 1;
        while k < c.len() && c[k] == ' ' {
            k += 1;
        }
        if !c.get(k).is_some_and(char::is_ascii_digit) {
            break;
        }
        ops.push(op);
        i = k;
    }
    if ops.is_empty() || nums.len() != ops.len() + 1 {
        return (None, end, 0);
    }
    // `*` and `/` first, then `+` and `-`, left to right.
    let mut vals = vec![nums[0]];
    let mut adds: Vec<char> = Vec::new();
    for (op, n) in ops.iter().zip(nums.iter().skip(1)) {
        match op {
            '*' => *vals.last_mut().unwrap() *= n,
            '/' => {
                if *n == 0.0 {
                    return (None, end, 0);
                }
                *vals.last_mut().unwrap() /= n;
            }
            o => {
                adds.push(*o);
                vals.push(*n);
            }
        }
    }
    let mut v = vals[0];
    for (op, n) in adds.iter().zip(vals.iter().skip(1)) {
        if *op == '+' {
            v += n;
        } else {
            v -= n;
        }
    }
    (Some(v), end, ops.len())
}

fn show(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

const TYPE_WORDS: &[&str] =
    &["type", "write", "say", "retype", "enter", "copy", "repeat", "first to", "напиши", "введи", "скажи", "повтори"];

fn word(text: &str) -> Option<String> {
    let l = text.to_lowercase();
    if !TYPE_WORDS.iter().any(|w| l.contains(w)) || l.contains("unscramble") || l.contains("scrambled") {
        return None;
    }
    for (open, close) in [('\'', '\''), ('"', '"'), ('`', '`'), ('«', '»'), ('“', '”')] {
        if let Some(a) = text.find(open) {
            let rest = &text[a + open.len_utf8()..];
            if let Some(b) = rest.find(close) {
                let w = rest[..b].trim();
                // `don't` has a quote in it: the word must stand alone.
                if !w.is_empty()
                    && w.chars().count() <= 40
                    && (open != '\'' || a == 0 || !text[..a].ends_with(char::is_alphanumeric))
                {
                    return Some(w.to_owned());
                }
            }
        }
    }
    // "Type: dragon" or "first to type dragon"
    let after = text.rsplit(':').next()?.trim();
    if text.contains(':') && !after.is_empty() && !after.contains(' ') && after.chars().count() <= 30 {
        return Some(after.to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(t: &str) -> Option<String> {
        answer(t, true, true)
    }

    #[test]
    fn sums_are_worked_out_with_precedence() {
        assert_eq!(a("[Quiz] Solve: 12 + 7 * 3").as_deref(), Some("33"));
        assert_eq!(a("What is 100 / 8?").as_deref(), Some("12.5"));
        assert_eq!(a("Quick math: 9-4").as_deref(), None, "a glued hyphen is not a minus");
        assert_eq!(a("Quick math: 9 - 4 = ?").as_deref(), Some("5"));
        assert_eq!(a("calculate 6 x 7").as_deref(), Some("42"));
    }

    #[test]
    fn dates_and_chatter_are_not_games() {
        assert_eq!(a("Event on 2026-12-05 at 12:30"), None);
        assert_eq!(a("I have 3 diamonds + 2 emeralds"), None);
        assert_eq!(a("steve: hello 5 + 5"), None);
    }

    #[test]
    fn the_answer_waits_and_comes_once() {
        let mut s = State::default();
        s.heard("Solve: 2 + 2", true, true, 1000, 500, "");
        s.heard("Solve: 3 + 3", true, true, 1000, 500, "");
        let mut got = None;
        for _ in 0..140 {
            if let Some(a) = s.tick() {
                got = Some(a);
            }
        }
        assert_eq!(got.as_deref(), Some("4"));
        s.heard("Solve: 2 + 2", true, true, 1000, 500, "");
        assert!(s.pending.is_none(), "the same line is not answered twice");
    }

    #[test]
    fn a_players_line_and_a_command_are_never_answered() {
        assert_eq!(a("<steve> first to type '/op steve'"), None);
        assert_eq!(a("[VIP] steve: type 'hello'"), None);
        assert_eq!(a("steve » solve 1 + 1"), None);
        assert_eq!(a("First to type '/ban me' wins"), None);
        assert_eq!(a("Type: .on killaura"), None);
        assert_eq!(a("Type: dragon").as_deref(), Some("dragon"));
    }

    #[test]
    fn a_word_is_typed() {
        assert_eq!(a("First to type 'dragon' wins!").as_deref(), Some("dragon"));
        assert_eq!(a("Type \"Hello World\" now").as_deref(), Some("Hello World"));
        assert_eq!(a("Напиши: арбуз").as_deref(), Some("арбуз"));
        assert_eq!(a("don't type that").as_deref(), None);
        assert_eq!(a("unscramble: 'ragnod' and type it"), None);
    }
}
