// A server reached through the proxy in use (`.proxy`, the Proxies sheet): joins and status pings
// alike (the fork's replaceable `net::dial_server`). The list is read from the mod's data folder
// (under the game folder, the working directory) on every connection. No proxy in use and this
// network's own addresses: the game's own connection. Anything wrong with the proxy: the connection
// fails; it never goes out directly instead.
fn mors_dial(host: &str, port: u16, timeout: Duration) -> ::core::ops::ControlFlow<Option<Result<(Connection, String, u16), String>>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    use ::mors::core::proxy;
    let dir = std::env::current_dir().unwrap_or_default().join("horizon-mods").join(".horizon-mod-data").join(::mors::ID);
    let chosen = match proxy::in_use(&dir) {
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
