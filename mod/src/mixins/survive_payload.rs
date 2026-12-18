// Anti Exploit: a custom payload the client cannot read is skipped, not a disconnect (the fork's
// replaceable `survive_refused_payload`).
fn mors_survive_payload(survive: bool, reason: &str) -> bool {
    use ::mors::core::modules::anti_exploit as ae;
    let yes = ::mors::core::runtime::try_with(|rt| {
        rt.registry.is_on(ae::ID) && rt.registry.bool(ae::ID, "payloads") && !rt.registry.panicked()
    }) == Some(true);
    if yes && !survive {
        log::warn!("Mors: skipped a plugin message the client could not read: {reason}");
    }
    survive || yes
}
