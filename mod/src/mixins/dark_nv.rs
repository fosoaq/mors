// No Status Effects (Darkness): lets Night Vision keep working while Darkness is suppressed.
fn mors_dark_nv(none: bool) -> bool {
    none || ::mors::no_darkness()
}
