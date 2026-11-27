// The zoom a mod asks while playing: Zoom.
fn mors_zoom(zoom: &mut Option<mod_api::Zoom>) {
    crate::game::mors_render::zoom(zoom);
}
