// Chat Log: captures incoming chat lines cleanly.
fn mors_chat_log_received(game: &Game<'_>, system: bool, overlay: bool, line: &horizon_client::text::Text) {
    crate::game::mors_chatlog::received(game, system, overlay, line);
}
