// Text Field Protect: what a text box shows (the fork's replaceable `shown_value`).
fn mors_shown_value(shown: String, value: &str) -> String {
    use ::mors::core::modules::text_field_protect as tp;
    ::mors::core::runtime::try_with(|rt| {
        let r = &rt.registry;
        if !r.is_on(tp::ID) || r.panicked() {
            return None;
        }
        tp::shown(value, r.list(tp::ID, "words"))
    })
    .flatten()
    .unwrap_or(shown)
}
