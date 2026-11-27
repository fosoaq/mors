// A line sent from the chat screen: Mors' `.` commands stop here.
fn mors_chat(game: &mut Game<'_>, message: &str) -> ::core::ops::ControlFlow<()> {
    crate::game::mors_bus::chat(game, message)
}
