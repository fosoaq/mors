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
}

