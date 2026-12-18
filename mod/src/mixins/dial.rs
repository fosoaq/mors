// A server reached through the proxy in use (the Proxies window, the launcher, `.proxy`): joins and status pings
// alike (the fork's replaceable `net::dial_server`). It is read from the folder shared
// with the launcher on every connection. No proxy in use and this
// network's own addresses: the game's own connection. Anything wrong with the proxy: the connection
// fails; it never goes out directly instead.
fn mors_dial(
    host: &str,
    port: u16,
    timeout: Duration,
) -> ::core::ops::ControlFlow<Option<Result<(Connection, String, u16), String>>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    use ::mors::core::proxy;
    let chosen = match ::mors::active_proxy() {
        Ok(Some(chosen)) => chosen,
        Ok(None) => return Continue(()),
        Err(e) => return Break(Some(Err(e))),
    };
    if proxy::is_local(host) {
        return Continue(());
    }
    // The `_minecraft._tcp` SRV lookup goes through the proxy, and the target's name is resolved by
    // it. Only when the proxy forbids port 53 is the SRV record asked of public resolvers directly:
    // they see this computer's address and the server's name, the server sees nothing of it.
    let (target, target_port) = match chosen.redirect(host, port, timeout) {
        Ok(found) => found,
        Err(e) => return Break(Some(Err(e))),
    };
    log::info!(
        "Mors: connecting to {target}:{target_port} through the {} proxy {}",
        chosen.kind.name(),
        chosen.address()
    );
    Break(Some(chosen.connect(&target, target_port, timeout).and_then(|stream| {
        let connection = Connection::from_stream(stream).map_err(|e| e.to_string())?;
        Ok((connection, target, target_port))
    })))
}
