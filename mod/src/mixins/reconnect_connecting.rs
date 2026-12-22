// A connection to a server starts: Auto Reconnect remembers where it goes (Horizon's connection hooks).
fn mors_reconnect_connecting(server: &Server<'_>) {
    ::mors::reconnect::connecting(server.address, server.name, server.lan);
}
