//! Mors' own crate: the client's logic, free of game types, with its tests.
//!
//! The game is reached from the mixin helpers (`mixins/`) and support modules, which the launcher
//! compiles into the game's function copies; they call this crate as `mors`.

/// The mod's id.
pub const ID: &str = "mors";

/// What the HUD shows while the client runs.
pub const WATERMARK: &str = concat!("Mors ", env!("CARGO_PKG_VERSION"));

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {}

#[cfg(test)]
mod tests {
    #[test]
    fn watermark_names_the_version() {
        assert_eq!(super::WATERMARK, concat!("Mors ", env!("CARGO_PKG_VERSION")));
    }
}
