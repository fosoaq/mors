// The game's boot screen and early title while it still loads (no mods' hooks run yet): Mors'
// splash instead of them.
fn mors_title_startup(loading: &Loading, batch: &mut HudBatch) -> core::ops::ControlFlow<()> {
    let spin = loading.settings.file.double("panoramaScrollSpeed") as f32;
    let drawn = match loading.gui.as_ref() {
        None => crate::game::mors_title::startup(batch, &loading.boot, spin, true),
        Some(gui) => {
            let menu = &loading.menu;
            let main = menu.pending.is_none()
                && !menu.options_open
                && menu.win.is_none()
                && menu.title.as_ref().is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main));
            main && crate::game::mors_title::startup(batch, &gui.atlas, spin, false)
        }
    };
    if drawn { core::ops::ControlFlow::Break(()) } else { core::ops::ControlFlow::Continue(()) }
}
