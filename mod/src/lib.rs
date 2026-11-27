//! Mors' own crate: the client's logic, free of game types, with its tests.
//!
//! The game is reached from the mixin helpers (`mixins/`) and support modules, which the launcher
//! compiles into the game's function copies; they call this crate as `mors`.

pub use mors_core as core;

/// The mod's id.
pub const ID: &str = "mors";

/// The client's version; keep it equal to `version` in horizon-mod.toml. The launcher compiles the
/// crate with rustc alone, so Cargo's `CARGO_PKG_VERSION` is not there.
pub const VERSION: &str = "0.1.0";

/// What the HUD shows while the client runs.
pub const WATERMARK: &str = concat!("Mors ", "0.1.0");

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {}

#[cfg(test)]
mod tests {
    #[test]
    fn watermark_names_the_version() {
        assert_eq!(super::WATERMARK, format!("Mors {}", super::VERSION));
    }
}
