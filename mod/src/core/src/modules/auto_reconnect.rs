//! Auto Reconnect: when the connection to a server ends (a restart, a shutdown, a timeout, a lost
//! network) the game joins it again after a pause, as many times as it takes or up to a set number
//! of attempts. Never after a ban, a whitelist or version refusal, a login from another place or
//! the account's session refusals; after a kick only when asked.
//!
//! The delay is 3.5 s by default.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

use std::time::{Duration, Instant};

pub const ID: &str = "auto_reconnect";

pub fn info() -> Info {
    Info::new(ID, "Auto Reconnect", Category::Client, "Joins the server again after a restart or a lost connection.")
        .alias("auto_rejoin")
        .alias("rejoin")
        .on()
        .safe()
        .setting(Setting::float("delay", "Delay", 3.5, 1.0, 120.0, 0.5).unit(" s"))
        .setting(
            Setting::int("attempts", "Attempts", 0, 0, 100).help("Attempts in a row before it stops (0: no limit)."),
        )
        .setting(
            Setting::bool("after_kick", "After a kick", false)
                .help("Also after a kick (an operator's, an anticheat's, an idle kick)."),
        )
}

/// Staying connected this long counts the next drop as a fresh one.
pub const STABLE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    /// Seconds before each attempt.
    pub delay: f64,
    /// Attempts in a row before it stops; 0: no limit.
    pub attempts: u32,
    /// Rejoin after a kick too (an operator's, an anti-cheat's, an idle kick's).
    pub after_kick: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { enabled: true, delay: 3.5, attempts: 0, after_kick: false }
    }
}

impl Settings {
    pub fn from(r: &Registry) -> Settings {
        Settings {
            enabled: r.is_on(ID),
            delay: r.float(ID, "delay").clamp(1.0, 120.0),
            attempts: r.int(ID, "attempts").clamp(0, 100) as u32,
            after_kick: r.bool(ID, "after_kick"),
        }
    }
}

/// Why it never rejoins, as the reasons' translation keys (a prefix matches
/// the key's variants, `multiplayer.disconnect.banned.expiration`): bans,
/// whitelists, version refusals, a login from elsewhere, the account's
/// session refusals and Horizon's own refusals.
const NEVER_KEYS: [&str; 13] = [
    "multiplayer.disconnect.banned",
    "multiplayer.disconnect.ip_banned",
    "multiplayer.disconnect.not_whitelisted",
    "multiplayer.disconnect.incompatible",
    "multiplayer.disconnect.outdated_client",
    "multiplayer.disconnect.outdated_server",
    "multiplayer.disconnect.duplicate_login",
    "multiplayer.disconnect.unverified_username",
    "disconnect.loginFailedInfo.invalidSession",
    "disconnect.loginFailedInfo.insufficientPrivileges",
    "disconnect.loginFailedInfo.userBanned",
    "horizon.multiplayer.not_signed_in",
    "horizon.multiplayer.invalid_address",
];
/// Kicks' keys: an operator's `/kick`, the idle timeout.
const KICK_KEYS: [&str; 2] = ["multiplayer.disconnect.kicked", "multiplayer.disconnect.idling"];
/// The same, as words of a plain reason (a server's or a plugin's own text,
/// an OS error).
const NEVER_WORDS: [&str; 22] = [
    "banned",
    "white-list",
    "whitelist",
    "incompatible",
    "outdated",
    "another location",
    "online mode",
    "invalid server address",
    "invalid session",
    "multiplayer is disabled",
    "failed to verify username",
    "microsoft account",
    // This client and a Horizon server of another build that disagree on Horizon's own payloads:
    // joining again changes nothing.
    "horizon raw protocol",
    "payload negotiation",
    "incompatible payload",
    "забанен",
    "заблокирован",
    "блокировк",
    "в бане",
    "белый список",
    "вайтлист",
    "бан ",
];
/// The account's session service refused the login (`Failed to log in: Status: 429`, its rate
/// limit, or a 5xx): joining again at once only keeps it refusing.
const LOGIN_WORDS: [&str; 1] = ["failed to log in"];
/// The pause after the session service refused, doubling with each refusal in a row, up to the
/// longest.
const LOGIN_PAUSE: u64 = 60;
const LOGIN_PAUSE_MAX: u64 = 600;
/// A plain reason that says the server is going away for a while wins over a kick's word.
const RESTART_WORDS: [&str; 11] = [
    "restart",
    "reboot",
    "shutdown",
    "shutting down",
    "server closed",
    "stopping",
    "перезагруз",
    "рестарт",
    "сервер выключ",
    "выключен",
    "техработ",
];
const KICK_WORDS: [&str; 6] = ["kick", "idle", "afk", "кикнут", "афк", "бездейств"];

/// Whether a connection that ended for `reason` (translation key `key`, when
/// it had one) is joined again.
pub fn allowed(reason: &str, key: Option<&str>, after_kick: bool) -> bool {
    if let Some(key) = key {
        if NEVER_KEYS.iter().any(|k| key.starts_with(k)) {
            return false;
        }
        if KICK_KEYS.iter().any(|k| key.starts_with(k)) {
            return after_kick;
        }
    }
    let r = reason.to_lowercase();
    if NEVER_WORDS.iter().any(|w| r.contains(w)) {
        return false;
    }
    if RESTART_WORDS.iter().any(|w| r.contains(w)) {
        return true;
    }
    after_kick || !KICK_WORDS.iter().any(|w| r.contains(w))
}

/// The next attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub delay: Duration,
    /// 1-based.
    pub attempt: u32,
}

/// Attempts at one server.
#[derive(Debug, Default)]
pub struct Tracker {
    address: Option<String>,
    /// Attempts since the last connection that lasted.
    attempts: u32,
    /// Refusals of the session service in a row.
    refused: u32,
    joined: Option<Instant>,
}

impl Tracker {
    /// The server let the player in.
    pub fn joined(&mut self, now: Instant) {
        self.joined = Some(now);
    }
    /// The player left on purpose.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    /// The connection to `address` ended: the next attempt, or None (not for
    /// this reason, or out of attempts).
    pub fn ended(
        &mut self,
        s: &Settings,
        address: &str,
        reason: &str,
        key: Option<&str>,
        now: Instant,
    ) -> Option<Plan> {
        let lasted = self.joined.take().is_some_and(|t| now.saturating_duration_since(t) >= STABLE);
        if lasted || self.address.as_deref() != Some(address) {
            self.address = Some(address.to_owned());
            self.attempts = 0;
        }
        if !allowed(reason, key, s.after_kick) || (s.attempts > 0 && self.attempts >= s.attempts) {
            self.reset();
            return None;
        }
        self.attempts += 1;
        let mut delay = s.delay;
        if LOGIN_WORDS.iter().any(|w| reason.to_lowercase().contains(w)) {
            self.refused += 1;
            delay = delay.max((LOGIN_PAUSE << (self.refused - 1).min(4)).min(LOGIN_PAUSE_MAX) as f64);
        } else {
            self.refused = 0;
        }
        Some(Plan { delay: Duration::from_secs_f64(delay), attempt: self.attempts })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_and_lost_connections_are_rejoined() {
        for (reason, key) in [
            ("Server closed", Some("multiplayer.disconnect.server_shutdown")),
            ("Connection refused (os error 61)", None),
            ("Connection reset by peer (os error 54)", None),
            ("Timed out", Some("disconnect.timeout")),
            ("The server is full!", Some("multiplayer.disconnect.server_full")),
            ("Сервер перезагружается, зайдите через минуту", None),
            ("Go away", None),
            ("Kicked: server is restarting", None),
            ("Could not connect to a default or fallback server", None),
        ] {
            assert!(allowed(reason, key, false), "{reason}");
        }
    }

    #[test]
    fn bans_and_refusals_are_never_rejoined() {
        for (reason, key) in [
            ("You are banned from this server.", Some("multiplayer.disconnect.banned.reason")),
            ("You are banned from this server.\nReason: griefing", None),
            ("You are not white-listed on this server!", None),
            ("You logged in from another location", Some("multiplayer.disconnect.duplicate_login")),
            ("Incompatible client! Please use 26.3", None),
            ("Not signed in", Some("horizon.multiplayer.not_signed_in")),
        ] {
            assert!(!allowed(reason, key, true), "{reason}");
        }
    }

    #[test]
    fn kicks_only_when_asked() {
        for (reason, key) in [
            ("Kicked by an operator", Some("multiplayer.disconnect.kicked")),
            ("You have been idle for too long!", Some("multiplayer.disconnect.idling")),
            ("Kicked for flying", None),
        ] {
            assert!(!allowed(reason, key, false), "{reason}");
            assert!(allowed(reason, key, true), "{reason}");
        }
    }

    #[test]
    fn attempts_go_on_without_a_limit() {
        let s = Settings::default();
        let mut t = Tracker::default();
        let now = Instant::now();
        for n in 1..=500 {
            let plan = t.ended(&s, "play.example.net", "Connection refused", None, now).unwrap();
            assert_eq!(plan, Plan { delay: Duration::from_secs_f64(3.5), attempt: n });
        }
    }

    #[test]
    fn a_limit_stops_and_a_lasting_connection_starts_anew() {
        let s = Settings { attempts: 2, delay: 30.0, ..Settings::default() };
        let mut t = Tracker::default();
        let now = Instant::now();
        assert_eq!(t.ended(&s, "a", "Server closed", None, now).unwrap().attempt, 1);
        // Let in and dropped at once: still the same run of attempts.
        t.joined(now);
        assert_eq!(t.ended(&s, "a", "Server closed", None, now).unwrap().attempt, 2);
        assert_eq!(t.ended(&s, "a", "Server closed", None, now), None);
        // After a stop the next disconnect starts a new run.
        assert_eq!(t.ended(&s, "a", "Server closed", None, now).unwrap().attempt, 1);
        t.joined(now);
        let later = now + STABLE;
        assert_eq!(t.ended(&s, "a", "Server closed", None, later).unwrap().attempt, 1);
        // Another server counts anew.
        assert_eq!(t.ended(&s, "b", "Server closed", None, later).unwrap().attempt, 1);
    }

    #[test]
    fn a_ban_stops_the_run() {
        let s = Settings::default();
        let mut t = Tracker::default();
        let now = Instant::now();
        t.ended(&s, "a", "Server closed", None, now).unwrap();
        assert_eq!(t.ended(&s, "a", "You are banned", None, now), None);
        assert_eq!(t.attempts, 0);
    }

    #[test]
    fn a_refused_login_waits_longer_each_time() {
        let s = Settings { delay: 5.0, attempts: 0, ..Settings::default() };
        let mut t = Tracker::default();
        let now = Instant::now();
        let refused = "Failed to log in: Status: 429";
        let delays: Vec<u64> = (0..7).map(|_| t.ended(&s, "a", refused, None, now).unwrap().delay.as_secs()).collect();
        assert_eq!(delays, [60, 120, 240, 480, 600, 600, 600]);
        assert_eq!(t.ended(&s, "a", "Timed out", None, now).unwrap().delay.as_secs(), 5);
    }

    #[test]
    fn a_horizon_payload_mismatch_is_not_rejoined() {
        assert!(!allowed("Horizon raw protocol: missing response on horizon:payloads", None, true));
    }

    #[test]
    fn russian_reasons_distinguish_ban_restart_and_kick() {
        assert!(!allowed("Вы забанены на этом сервере", None, true));
        assert!(!allowed("Аккаунт заблокирован", None, true));
        assert!(allowed("Сервер перезагружается, зайдите позже", None, false));
        assert!(allowed("Рестарт сервера", None, false));
        assert!(!allowed("Вы были кикнуты за АФК", None, false));
        assert!(allowed("Вы были кикнуты за АФК", None, true));
    }
}
