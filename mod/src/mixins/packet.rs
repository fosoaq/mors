// A play packet from the server, before the game handles it.
fn mors_packet(game: &mut Game<'_>, packet: &horizon_protocol::packets::play::Clientbound) {
    crate::game::mors_bus::packet(game, packet);
}
