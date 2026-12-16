// The game window's title starts with Mors' name and the window's active player name so
// multiple simultaneous clients are easy to tell apart (the fork's replaceable `window_brand`).
fn mors_window_brand(brand: String) -> String {
    if ::mors::core::runtime::try_with(|rt| !rt.registry.panicked()) != Some(true) {
        return brand;
    }
    let name = ::mors::active_name()
        .or_else(|| horizon_client::auth::current().map(|c| c.name.clone()))
        .or_else(horizon_client::auth::offline_name);
    match name.filter(|n| !n.is_empty()) {
        Some(n) => format!("Mors · {n}"),
        None => "Mors".to_owned(),
    }
}
