// A server's resource pack is downloaded through the proxy in use too: the pack's host is the
// server's to name, and would see the address the proxy hides (the fork's replaceable
// `server_packs::download::download_proxy`). A list that cannot be read fails the download.
fn mors_pack_proxy() -> ::core::ops::ControlFlow<Option<String>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    let dir = std::env::current_dir().unwrap_or_default().join("horizon-mods").join(".horizon-mod-data").join(::mors::ID);
    match ::mors::core::proxy::in_use(&dir) {
        Ok(Some(chosen)) => Break(Some(chosen.url())),
        Ok(None) => Continue(()),
        Err(_) => Break(Some("unreadable://".into())),
    }
}
