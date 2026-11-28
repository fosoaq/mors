// A play packet on its way to the server: Mors may keep it back.
fn mors_send(game: &Game<'_>, packet: &horizon_protocol::packets::play::Serverbound) -> std::ops::ControlFlow<bool> {
    crate::game::remote::mors_net::outgoing(game, packet)
}
