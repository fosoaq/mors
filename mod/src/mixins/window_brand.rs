// The game window's title starts with Mors' name (the fork's replaceable `window_brand`).
fn mors_window_brand(brand: String) -> String {
    if ::mors::core::runtime::try_with(|rt| !rt.registry.panicked()) == Some(true) { "Mors".to_owned() } else { brand }
}
