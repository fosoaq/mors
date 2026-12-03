// No Interpolation: fewer ticks for a mob or player to reach each position its server sends.
fn mors_no_interpolation(steps: i32) -> i32 {
    ::mors::interpolation_steps(steps)
}
