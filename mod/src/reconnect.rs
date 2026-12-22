//! Auto Reconnect, the part that needs no game types: the server the last connection went to (Horizon's
//! connection hooks tell it when one starts) and the attempt the core plans when one ends. The hooks are reached
//! from `mixins/reconnect_*.rs`.

use crate::core::modules::auto_reconnect as ar;
use crate::core::runtime;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone)]
struct Last {
    address: String,
    name: String,
    lan: bool,
}

static LAST: Mutex<Option<Last>> = Mutex::new(None);

/// An attempt the game's Disconnected screen counts down to.
pub struct Plan {
    pub address: String,
    pub name: String,
    pub lan: bool,
    pub at: Instant,
    pub attempt: usize,
    pub attempts: usize,
}

/// A connection to `address` as `name` starts.
pub fn connecting(address: &str, name: &str, lan: bool) {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Last { address: address.to_owned(), name: name.to_owned(), lan });
}

/// The server let the player in: a connection that lasts starts the count anew.
pub fn joined() {
    runtime::with(|rt| rt.modules.reconnect.joined(Instant::now()));
}

/// The player left the server on purpose: nothing to join again.
pub fn left() {
    runtime::with(|rt| rt.modules.reconnect.reset());
}

/// A connection ended. `None`: Auto Reconnect is off and the game's own decides; `Some(None)`: no attempt;
/// `Some(Some(plan))`: the next attempt.
pub fn ended(reason: &str, key: Option<&str>) -> Option<Option<Plan>> {
    let s = runtime::with(|rt| ar::Settings::from(&rt.registry));
    if !s.enabled {
        return None;
    }
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let now = Instant::now();
    Some(runtime::with(|rt| rt.modules.reconnect.ended(&s, &last.address, reason, key, now)).map(|plan| {
        let attempt = plan.attempt as usize;
        // No limit (0) shows the count so far as the total.
        let attempts = if s.attempts > 0 { s.attempts as usize } else { attempt };
        Plan { address: last.address, name: last.name, lan: last.lan, at: now + plan.delay, attempt, attempts }
    }))
}
