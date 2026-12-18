// A play packet going to the server: Mors may change it (Criticals' hop, the look the server is told).
fn mors_rewrite(
    game: &Game<'_>,
    packet: horizon_protocol::packets::play::Serverbound,
) -> horizon_protocol::packets::play::Serverbound {
    crate::game::remote::mors_crits::rewrite(game, packet)
}
