// The game's first-launch accessibility screen (narrator, sounds, language) is skipped: the title
// the loading phase has just made goes straight to its main page, and the game itself stores that
// the onboarding is finished (`onboarding_finished`), so it never comes back. The same options stay
// in Options > Accessibility Settings.
fn mors_skip_onboarding(_done: (), menu: &mut StartupMenu) {
    if let Some(title) = menu.title.as_mut() {
        if matches!(title.mode, horizon_client::title::Mode::Onboarding(_)) {
            title.set_mode(horizon_client::title::Mode::Main);
            title.onboarding_finished = true;
        }
    }
}
