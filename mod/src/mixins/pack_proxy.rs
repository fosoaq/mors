// A server's resource pack is downloaded through the proxy in use too: the pack's host is the
// server's to name, and would see the address the proxy hides (the fork's replaceable
// `server_packs::download::download_proxy`). A list that cannot be read fails the download.
fn mors_pack_proxy() -> ::core::ops::ControlFlow<Option<String>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    match ::mors::shared().proxy_in_use() {
        Ok(Some(chosen)) => Break(Some(chosen.url())),
        Ok(None) => Continue(()),
        Err(_) => Break(Some("unreadable://".into())),
    }
}
