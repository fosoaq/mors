// Chams: the colour a mob is drawn in over everything, if Chams draws it.
fn mors_chams(mob: &Mob, see_through: Option<u32>) -> Option<u32> {
    see_through.or_else(|| crate::game::mors_world::chams(mob.id))
}
