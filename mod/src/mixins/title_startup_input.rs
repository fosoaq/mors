// Under Mors' splash the early title's own buttons are hidden: their clicks and keys go nowhere.
fn mors_title_startup_input(loading: &Loading, event: &WindowEvent) -> core::ops::ControlFlow<Result<()>> {
    let menu = &loading.menu;
    let main = loading.gui.is_some()
        && menu.pending.is_none()
        && !menu.options_open
        && menu.win.is_none()
        && menu.title.as_ref().is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main));
    let input = matches!(
        event,
        WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::KeyboardInput { .. }
    );
    if main && input && crate::game::mors_title::splashing() {
        core::ops::ControlFlow::Break(Ok(()))
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
