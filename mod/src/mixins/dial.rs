// A server reached through the proxy in use (the Proxies window, the launcher, `.proxy`): joins and status pings
// alike (Horizon's own replaceable `net::open_server_socket`). It is read from the folder shared
// with the launcher on every connection. No proxy in use and this
// network's own addresses: the game's own connection. Anything wrong with the proxy: the connection
// fails; it never goes out directly instead. A friends relay's endpoint is the game's own, as before.
fn mors_dial(
    host: &str,
    port: u16,
    timeout: Duration,
    relayed: bool,
) -> ::core::ops::ControlFlow<horizon_protocol::Result<(Connection, String, u16)>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    use ::mors::core::proxy;
    use horizon_protocol::Error;
    if relayed {
        return Continue(());
    }
    let chosen = match ::mors::active_proxy() {
        Ok(Some(chosen)) => chosen,
        Ok(None) => return Continue(()),
        Err(e) => return Break(Err(Error::new(e))),
    };
    if proxy::is_local(host) {
        return Continue(());
    }
    // The `_minecraft._tcp` SRV lookup goes through the proxy, and the target's name is resolved by
    // it. Only when the proxy forbids port 53 is the SRV record asked of public resolvers directly:
    // they see this computer's address and the server's name, the server sees nothing of it.
    let (target, target_port) = match chosen.redirect(host, port, timeout) {
        Ok(found) => found,
        Err(e) => return Break(Err(Error::new(e))),
    };
    log::info!(
        "Mors: connecting to {target}:{target_port} through the {} proxy {}",
        chosen.kind.name(),
        chosen.address()
    );
    Break(chosen.connect(&target, target_port, timeout).map_err(Error::new).and_then(|stream| {
        let connection = Connection::from_stream(stream)?;
        Ok((connection, target, target_port))
    }))
}
