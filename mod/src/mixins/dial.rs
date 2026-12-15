// A server reached through the proxy in use (the Proxies window, the launcher, `.proxy`): joins and status pings
// alike (the fork's replaceable `net::dial_server`). It is read from the folder shared
// with the launcher on every connection. No proxy in use and this
// network's own addresses: the game's own connection. Anything wrong with the proxy: the connection
// fails; it never goes out directly instead.
fn mors_dial(host: &str, port: u16, timeout: Duration) -> ::core::ops::ControlFlow<Option<Result<(Connection, String, u16), String>>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    use ::mors::core::proxy;
    let chosen = match ::mors::shared().proxy_in_use() {
        Ok(Some(chosen)) => chosen,
        Ok(None) => return Continue(()),
        Err(e) => return Break(Some(Err(e))),
    };
    if proxy::is_local(host) {
        return Continue(());
    }
    // The SRV record is looked up as vanilla does it; the name it gives is resolved by the proxy.
    let (target, target_port) = horizon_protocol::server_redirect(host, port);
    log::info!("Mors: connecting to {target}:{target_port} through the {} proxy {}", chosen.kind.name(), chosen.address());
    Break(Some(chosen.connect(&target, target_port, timeout).and_then(|stream| {
        let connection = Connection::from_stream(stream).map_err(|e| e.to_string())?;
        Ok((connection, target, target_port))
    })))
}
