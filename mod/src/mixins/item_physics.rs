// Item Physics: a dropped item's pose, laid down and at rest.
fn mors_item_physics(
    pose: glam::Mat4,
    pos: glam::Vec3,
    bob: f32,
    min_offset_y: f32,
    spin: f32,
    depth: f32,
    bob_offset: f32,
) -> glam::Mat4 {
    let plan = ::mors::core::runtime::try_with(|rt| {
        ::mors::core::modules::item_physics::plan(&rt.registry, bob, min_offset_y, spin, depth, bob_offset)
    })
    .flatten();
    let Some(plan) = plan else { return pose };
    let turned = glam::Mat4::from_translation(pos)
        * glam::Mat4::from_translation(glam::Vec3::new(0.0, plan.lift, 0.0))
        * glam::Mat4::from_rotation_y(plan.yaw);
    if plan.flat { turned * glam::Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2) } else { turned }
}
