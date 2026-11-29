// No Ghost Blocks (breaking): the client waits for the server's word on a broken block.
fn mors_no_ghost_break() -> core::ops::ControlFlow<()> {
    use ::mors::core::modules::no_ghost_blocks as ng;
    if ::mors::core::runtime::try_with(|rt| rt.registry.is_on(ng::ID) && !rt.registry.panicked()) == Some(true) {
        core::ops::ControlFlow::Break(())
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
