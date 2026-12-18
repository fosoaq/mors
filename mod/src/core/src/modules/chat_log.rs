//! Chat Log: logs chat messages to `.txt` and/or `.jsonl` files, parses auction messages into
//! CSV-injection-safe `auction.csv`, supports custom `rules.txt` wildcard routing, and can forward
//! matched messages to a Discord webhook.

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "chat_log";
pub const FORMATS: &[&str] = &["txt", "jsonl", "both"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Chat Log",
        Category::Client,
        "Logs chat to txt/jsonl, parses auction deals to CSV, routes custom rules.txt filters, and forwards webhooks.",
    )
    .alias("chatlog")
    .alias("logger")
    .safe()
    .setting(Setting::choice("format", "Log format", FORMATS, "txt"))
    .setting(Setting::bool("per_server", "Separate per server", true))
    .setting(Setting::bool("system", "Log system messages", true))
    .setting(Setting::bool("overlay", "Log actionbar/overlay", false))
    .setting(
        Setting::bool("auction_csv", "Parse auction CSV", true)
            .help("Extracts buy/sell/listed auction deals into auction.csv safely quoted."),
    )
    .setting(
        Setting::bool("rules_file", "Use rules.txt", true)
            .help("Routes matching lines from chatlog/rules.txt (`name = *pattern*`)."),
    )
    .setting(
        Setting::text("webhook", "Discord webhook", "")
            .help("Optional Discord webhook URL (.chatlog test sends 'Mors: chat log test.')."),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Sold,
    Bought,
    Listed,
    TakenBack,
    Mail,
    MailFull,
}

impl Event {
    pub fn word(self) -> &'static str {
        match self {
            Event::Sold => "sold",
            Event::Bought => "bought",
            Event::Listed => "listed",
            Event::TakenBack => "taken_back",
            Event::Mail => "from_mail",
            Event::MailFull => "mail_full",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deal {
    pub event: Event,
    pub id: String,
    pub count: String,
    pub item: String,
    pub price: String,
    pub player: String,
    pub duration: String,
}

impl Deal {
    fn new(event: Event) -> Self {
        Self {
            event,
            id: String::new(),
            count: String::new(),
            item: String::new(),
            price: String::new(),
            player: String::new(),
            duration: String::new(),
        }
    }

    fn goods(mut self, text: &str) -> Option<Self> {
        let text = text.trim();
        let (count, item) = text.split_once(' ').unwrap_or(("", text));
        if !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()) {
            self.count = count.to_owned();
            self.item = item.trim().to_owned();
        } else {
            self.item = text.to_owned();
        }
        (!self.item.is_empty()).then_some(self)
    }

    fn paid(mut self, text: &str) -> Option<Self> {
        let number: String = text.trim().split(' ').next()?.chars().filter(|c| *c != ',').collect();
        let ok =
            number.starts_with(|c: char| c.is_ascii_digit()) && number.chars().all(|c| c.is_ascii_digit() || c == '.');
        self.price = number.trim_end_matches('.').to_owned();
        ok.then_some(self)
    }

    fn number(text: &str) -> Option<&str> {
        text.strip_prefix('#').filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    }

    pub fn read(line: &str) -> Option<Self> {
        let line = line.trim();
        let body = line.strip_suffix('.').unwrap_or(line);
        if let Some((player, rest)) = body.split_once(" bought your ") {
            let (goods, price) = rest.rsplit_once(" for ")?;
            let mut d = Deal::new(Event::Sold).goods(goods)?.paid(price)?;
            d.player = player.trim().to_owned();
            return Some(d);
        }
        if let Some(rest) = body.strip_prefix("Listed ") {
            let (id, rest) = rest.split_once(": ")?;
            let (goods, price) = rest.rsplit_once(" for ")?;
            let mut d = Deal::new(Event::Listed).goods(goods)?.paid(price)?;
            d.id = Deal::number(id)?.to_owned();
            d.duration = price.rsplit_once(", ").map(|(_, dur)| dur.trim().to_owned()).unwrap_or_default();
            return Some(d);
        }
        if let Some(rest) = body.strip_prefix("Took ") {
            let (id, rest) = rest.split_once(" (")?;
            let mut d = Deal::new(Event::TakenBack).goods(rest.strip_suffix(") back")?)?;
            d.id = Deal::number(id)?.to_owned();
            return Some(d);
        }
        if let Some(goods) = body.strip_prefix("From your mail: ") {
            return Deal::new(Event::Mail).goods(goods);
        }
        if body.starts_with("Your inventory is full: the rest waits in your mail") {
            return Some(Deal::new(Event::MailFull));
        }
        if let Some(rest) = body.strip_prefix("You bought ").or_else(|| body.strip_prefix("Bought ")) {
            let (goods, price) = rest.rsplit_once(" for ")?;
            let (id, goods) = match goods.split_once(": ") {
                Some((id, goods)) => (Deal::number(id)?, goods),
                None => ("", goods),
            };
            let (goods, player) = goods.rsplit_once(" from ").unwrap_or((goods, ""));
            let mut d = Deal::new(Event::Bought).goods(goods)?.paid(price)?;
            (d.id, d.player) = (id.to_owned(), player.trim().to_owned());
            return Some(d);
        }
        None
    }

    pub const HEADER: &'static str = "date,time,event,id,count,item,price,player,duration,line\n";

    /// Escapes formula injection (`=`, `+`, `-`, `@`) and spreadsheet delimiters cleanly.
    pub fn row(&self, date: &str, time: &str, line: &str) -> String {
        let fields = [
            date,
            time,
            self.event.word(),
            &self.id,
            &self.count,
            &self.item,
            &self.price,
            &self.player,
            &self.duration,
            line,
        ];
        let cell = |f: &str| {
            let plain = |c: char| match c {
                ';' => ',',
                c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => ' ',
                c => c,
            };
            let f: String = f.chars().map(plain).collect();
            let begins = |c: char| matches!(c, '=' | '+' | '-' | '@' | '＝' | '＋' | '－' | '＠');
            if f.trim_start().starts_with(begins) {
                return format!("\"'{}\"", f.replace('"', "\"\""));
            }
            if f.contains(['"', ',']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f }
        };
        format!("{}\n", fields.map(cell).join(","))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: String,
    pub pattern: String,
}

pub fn read_rules(text: &str) -> Vec<Rule> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let (name, pattern) = l.split_once('=')?;
            let name: String =
                name.trim().chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).take(40).collect();
            let pattern = pattern.trim();
            let fine = !name.is_empty() && !pattern.is_empty() && !name.eq_ignore_ascii_case("auction");
            fine.then(|| Rule { name, pattern: pattern.to_owned() })
        })
        .collect()
}

/// Case-insensitive wildcard matcher (`*` = any substring; without `*`, substring match).
pub fn like(text: &str, pattern: &str) -> bool {
    let t = text.to_ascii_lowercase();
    let p = pattern.to_ascii_lowercase();
    if !p.contains('*') {
        return t.contains(&p);
    }
    let parts: Vec<&str> = p.split('*').collect();
    let mut pos = 0usize;
    let last_idx = parts.len().saturating_sub(1);
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 && !p.starts_with('*') {
            if !t.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if i == last_idx && !p.ends_with('*') {
            return t[pos..].ends_with(part);
        } else {
            let Some(found) = t[pos..].find(part) else {
                return false;
            };
            pos += found + part.len();
        }
    }
    true
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn sanitize_server(addr: &str) -> String {
    let s: String = addr
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .take(64)
        .collect();
    if s.is_empty() { "local".into() } else { s }
}

#[derive(Default)]
pub struct State {
    pub logged_count: u64,
    pub auction_count: u64,
    pub webhook_sent: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auction_parser_and_csv_formula_protection() {
        let deal = Deal::read("Alice bought your 2 enchanted book for 1,500 coins.").unwrap();
        assert_eq!(deal.event, Event::Sold);
        assert_eq!(deal.price, "1500");
        assert_eq!(deal.player, "Alice");

        let evil = Deal::read("=CMD() bought your 1 +100,000 for 50 coins.").unwrap();
        let csv = evil.row("2026-12-16", "12:00:00", "=evil");
        assert!(csv.contains("\"'=CMD()\""));
        assert!(csv.contains("\"'=evil\""));
    }

    #[test]
    fn rules_and_wildcards_match_cleanly() {
        let rules = read_rules("# comment\nauction = ignored\nwhispers = *whispers to you:*\ndiamonds = diamond\n");
        assert_eq!(rules.len(), 2);
        assert!(like("Steve whispers to you: hi", &rules[0].pattern));
        assert!(!like("Steve says hi", &rules[0].pattern));
        assert!(like("Found 3 Diamond Ore", &rules[1].pattern));
    }
}
