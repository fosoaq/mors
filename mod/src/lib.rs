//! Mors' own crate: the client's logic, free of game types, with its tests.
//!
//! The game is reached from the mixin helpers (`mixins/`) and support modules, which the launcher
//! compiles into the game's function copies; they call this crate as `mors`.

pub use mors_core as core;

/// The mod's id.
pub const ID: &str = "mors";

/// The client's version; keep it equal to `version` in horizon-mod.toml (and the core's).
pub const VERSION: &str = mors_core::runtime::VERSION;

#[derive(Default)]
struct Mod;

/// Empty listeners: the game fires these hooks (whose native twins Mors hooks) only while some
/// mod listens to them.
#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn render_level_stage(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::RenderLevelStageEvent<'_>) {}
    fn entity_outline(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::EntityOutlineEvent<'_>) {}
    // The click GUI: Mors' screen is drawn and clicked through these hooks' native twins.
    fn screen_render_post(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenRenderPostEvent<'_>) {}
    fn screen_mouse_button_pressed_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_button_released_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_dragged_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_scrolled_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_key_pressed_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_char_typed_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn menu_background(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::MenuBackgroundEvent<'_>) {}
}

