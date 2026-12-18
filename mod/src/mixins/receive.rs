// A play packet from the server, before the game applies it: Mors may drop it.
fn mors_receive(
    game: &mut Game<'_>,
    packet: &horizon_protocol::packets::play::Clientbound,
) -> std::ops::ControlFlow<Result<()>> {
    if crate::game::remote::mors_net::incoming(game, packet) {
        std::ops::ControlFlow::Break(Ok(()))
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
