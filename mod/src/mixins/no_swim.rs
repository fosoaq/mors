// No Pose's No swim: the client's own player stays standing (or sneaking) instead of swimming or crawling.
fn mors_no_swim(pose: Pose, client: bool, current: Pose) -> Pose {
    if client && pose == Pose::Swimming && ::mors::no_swim() {
        return if current == Pose::Swimming { Pose::Standing } else { current };
    }
    pose
}
