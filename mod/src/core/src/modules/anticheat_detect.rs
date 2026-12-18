//! Anticheat Detect: names the server's anticheat from what it sends every player after joining:
//! the ids of its first pings (transactions), of its keep-alives, and the plugin channels it
//! registers, each piece of evidence with a certainty of its own.
//!
//! The detection table is ported from LiquidBounce (GPL-3.0); see CREDITS.md.

use crate::module::{Category, Info};

pub const ID: &str = "anticheat_detect";

pub fn info() -> Info {
    Info::new(
        ID,
        "Anticheat Detect",
        Category::Server,
        "Names the server's anticheat from its first pings after joining.",
    )
}

/// Pings recorded after joining before a guess.
pub const TRANSACTIONS: usize = 5;
/// Keep-alives recorded after joining.
pub const KEEP_ALIVES: usize = 5;

/// What the server showed since joining.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub capturing: bool,
    pub transactions: Vec<i32>,
    pub keep_alives: Vec<i64>,
    /// Namespaces of the plugin channels the server registered.
    pub channels: Vec<String>,
    /// The guess was told for this connection.
    pub told: bool,
}

impl State {
    pub fn joined(&mut self) {
        *self = State { capturing: true, ..State::default() };
    }

    /// A ping arrived; true once the pings are enough for a guess.
    pub fn ping(&mut self, id: i32) -> bool {
        if !self.capturing {
            return false;
        }
        self.transactions.push(transaction_id(id));
        if self.transactions.len() >= TRANSACTIONS {
            self.capturing = false;
            return true;
        }
        false
    }

    pub fn keep_alive(&mut self, id: i64) {
        if self.keep_alives.len() < KEEP_ALIVES {
            self.keep_alives.push(id);
        }
    }

    /// A `minecraft:register` payload: channel names split by NUL. Only the namespaces the table
    /// knows are kept (a server may register any number of channels).
    pub fn register(&mut self, data: &[u8]) {
        for name in data.split(|b| *b == 0).filter(|n| !n.is_empty()) {
            let ns = name.split(|b| *b == b':').next().unwrap_or(name);
            if let Some(&known) = CHANNELS.iter().find(|k| k.as_bytes() == ns)
                && !self.channels.iter().any(|c| c == known)
            {
                self.channels.push(known.to_string());
            }
        }
    }

    /// The most certain anticheat now: its name and the certainty in percent.
    pub fn guess(&self) -> Option<(&'static str, u32)> {
        let t = (self.transactions.len() >= TRANSACTIONS).then_some(&self.transactions[..]);
        guess(&self.channels, t, &self.keep_alives)
    }
}

/// The transaction behind a ping: ViaVersion carries a 1.8-1.16 server's transaction in a ping
/// `(1 << 30) | (window << 16) | (action & 0xFFFF)`; anticheats use window 0.
pub fn transaction_id(ping: i32) -> i32 {
    if (ping as u32) >> 16 == 0x4000 { i32::from(ping as i16) } else { ping }
}

fn differences(ids: &[i32]) -> Vec<i64> {
    ids.windows(2).map(|w| i64::from(w[1]) - i64::from(w[0])).collect()
}

fn counts_by(ids: &[i32], step: i64) -> bool {
    differences(ids).iter().all(|d| *d == step)
}

const SHORT_MIN: i32 = i16::MIN as i32;

/// The channel namespaces the table looks for.
const CHANNELS: &[&str] = &["intave", "matrix"];

enum Evidence {
    Channel(&'static str, u32),
    Transactions(u32, fn(&[i32]) -> bool),
    KeepAlives(u32, fn(&[i64]) -> bool),
}

/// (name, evidence) in the table's order (a tie goes to the first).
fn table() -> Vec<(&'static str, Vec<Evidence>)> {
    use Evidence::*;
    vec![
        (
            "Grim",
            vec![
                Transactions(75, |t| t[0] == 0 && counts_by(t, -1)),
                Transactions(40, |t| (-5..=-1).contains(&t[0]) && counts_by(t, -1)),
            ],
        ),
        (
            "Intave",
            vec![
                Channel("intave", 95),
                Transactions(85, |t| {
                    t.iter().all(|i| *i < SHORT_MIN) && {
                        let mut d = differences(t);
                        d.sort_unstable();
                        d.dedup();
                        d.len() > 1
                    }
                }),
                Transactions(85, |t| (-23767..=-23762).contains(&t[0]) && counts_by(t, 1)),
                Transactions(50, |t| t[0] <= -3001 && counts_by(t, -1)),
                Transactions(50, |t| t[0] < -3000 && t.contains(&0)),
            ],
        ),
        (
            "Vulcan",
            vec![Transactions(90, |t| {
                i64::from(t[1]) - i64::from(t[0]) != 1 && (SHORT_MIN..=-32700).contains(&t[1]) && counts_by(&t[1..], 1)
            })],
        ),
        (
            "Matrix",
            vec![
                Channel("matrix", 95),
                Transactions(60, |t| (95..=105).contains(&t[0]) && counts_by(t, 1)),
                Transactions(60, |t| (-20005..=-19995).contains(&t[0]) && counts_by(t, 1)),
                Transactions(50, |t| {
                    t.iter().all(|i| (SHORT_MIN..=-1).contains(i)) && {
                        let d = differences(t);
                        let mut u = d.clone();
                        u.sort_unstable();
                        u.dedup();
                        u.len() == d.len()
                    }
                }),
            ],
        ),
        (
            "Karhu",
            vec![
                Transactions(90, |t| {
                    t[0] == SHORT_MIN + 1 && (-3000..=-2995).contains(&t[1]) && counts_by(&t[1..], -1)
                }),
                Transactions(60, |t| (-3000..=-2995).contains(&t[0]) && counts_by(t, -1)),
            ],
        ),
        (
            "Verus",
            vec![Transactions(60, |t| t[0] == t[1] && counts_by(&t[2..], 1)), Transactions(60, |t| counts_by(t, 1))],
        ),
        (
            "Polar",
            vec![
                Transactions(60, |t| {
                    let d = differences(t);
                    d[0] >= 100 && d[1..].iter().all(|x| *x == -1)
                }),
                Transactions(30, |t| counts_by(t, -1)),
                KeepAlives(90, |k| k.iter().filter(|i| (i64::from(i16::MIN)..=-1).contains(*i)).count() >= 2),
            ],
        ),
    ]
}

/// The most certain anticheat for these observations: each piece that holds leaves less room for
/// all being wrong; channels are ignored when several anticheats claim them (test servers register
/// all).
pub fn guess(channels: &[String], transactions: Option<&[i32]>, keep_alives: &[i64]) -> Option<(&'static str, u32)> {
    let t = table();
    let claiming = t
        .iter()
        .filter(|(_, ev)| ev.iter().any(|e| matches!(e, Evidence::Channel(ns, _) if channels.iter().any(|c| c == ns))))
        .count();
    let trusted = claiming <= 1;
    let mut best: Option<(&'static str, u32)> = None;
    for (name, ev) in &t {
        let mut doubt = 1.0_f64;
        for e in ev {
            let (holds, certainty) = match e {
                Evidence::Channel(ns, c) => (trusted && channels.iter().any(|x| x == ns), *c),
                Evidence::Transactions(c, f) => (transactions.is_some_and(|t| t.len() >= TRANSACTIONS && f(t)), *c),
                Evidence::KeepAlives(c, f) => (f(keep_alives), *c),
            };
            if holds {
                doubt *= 1.0 - f64::from(certainty) / 100.0;
            }
        }
        if doubt < 1.0 {
            let c = ((1.0 - doubt) * 100.0) as u32;
            if best.is_none_or(|b| c > b.1) {
                best = Some((name, c));
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grim_counts_down_from_zero() {
        assert_eq!(guess(&[], Some(&[0, -1, -2, -3, -4]), &[]), Some(("Grim", 75)));
    }

    #[test]
    fn vulcan_and_karhu() {
        assert_eq!(guess(&[], Some(&[5, -32768, -32767, -32766, -32765]), &[]).map(|g| g.0), Some("Vulcan"));
        assert_eq!(guess(&[], Some(&[-32767, -3000, -3001, -3002, -3003]), &[]).map(|g| g.0), Some("Karhu"));
    }

    #[test]
    fn channels_and_nothing() {
        assert_eq!(guess(&["intave".into()], None, &[]), Some(("Intave", 95)));
        assert_eq!(guess(&["intave".into(), "matrix".into()], None, &[]), None);
        assert_eq!(guess(&[], None, &[1, 2, 3]), None);
    }

    #[test]
    fn only_known_channels_kept() {
        let mut st = State::default();
        st.register(b"intave:movdebug\0foo:bar\0intave:x\0matrix:y");
        assert_eq!(st.channels, ["intave", "matrix"]);
    }

    #[test]
    fn via_transactions() {
        assert_eq!(transaction_id(0x4000_FFFF_u32 as i32), -1);
        assert_eq!(transaction_id(7), 7);
    }
}
