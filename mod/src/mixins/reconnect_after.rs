// A connection to a server ended: Auto Reconnect, when on, decides the next attempt instead of the
// game's own auto-reconnect. `Retry` is the target file's own import.
fn mors_reconnect_after(game: &mut Game<'_>, reason: &str, key: Option<&str>) -> core::ops::ControlFlow<Option<Retry>> {
    crate::game::mors_reconnect::after(game, reason, key)
}
