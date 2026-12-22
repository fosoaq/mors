// A connection to a server ended: Auto Reconnect, when on, decides the next attempt instead of the
// game's own auto-reconnect (Horizon's connection hooks).
fn mors_reconnect_ended(end: &Ended<'_>) -> core::ops::ControlFlow<Option<Reconnect>> {
    use core::ops::ControlFlow::{Break, Continue};
    match ::mors::reconnect::ended(end.reason, end.key) {
        None => Continue(()),
        Some(None) => Break(None),
        Some(Some(p)) => Break(Some(Reconnect {
            address: p.address,
            name: p.name,
            lan: p.lan,
            at: p.at,
            attempt: p.attempt,
            attempts: p.attempts,
        })),
    }
}
