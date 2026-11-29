// No Bob: the walk's bob amount as the view's bob matrix reads it (none while No Bob is on);
// Dank Bobbing multiplies it.
fn mors_no_bob(bob: f32) -> f32 {
    use ::mors::core::modules::{dank_bobbing as db, no_bob};
    match ::mors::core::runtime::try_with(|rt| {
        let r = &rt.registry;
        if r.panicked() {
            None
        } else if r.is_on(no_bob::ID) {
            Some(0.0)
        } else if r.is_on(db::ID) {
            Some(r.float(db::ID, "intensity") as f32)
        } else {
            None
        }
    }) {
        Some(Some(f)) => bob * f,
        _ => bob,
    }
}
