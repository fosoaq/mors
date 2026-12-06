//! The Mors launcher's core, free of UI: where it keeps its files, the GitHub token, the signed
//! release manifest, the archives, and Horizon's own launcher program (the CLI) it drives.
//!
//! Horizon's signed `horizon-launcher` does everything that touches the account and the game:
//! Microsoft sign-in (only its signed build carries Horizon's client ID), preparing Minecraft's
//! files, instances and Play. Mors brings the game build (a base named as a Nightly plus the
//! native build with Mors in it) and puts it in the CLI's own data folder inside Mors' home.

pub mod archive;
pub mod brand;
pub mod bundled;
pub mod cli;
#[cfg(windows)]
pub mod console;
pub mod content;
pub mod cosmetics;
pub mod disk;
pub mod flow;
pub mod game;
pub mod github;
pub mod home;
pub mod i18n;
pub mod keychain;
pub mod manifest;
pub mod mods;
pub mod native;
pub mod profiles;
pub mod registry;
pub mod selfupdate;
pub mod settings;
pub mod stats;
pub mod update;

/// `command` with no console window of its own on Windows, where every console program would else
/// open one. Windows ignores this for a windowed program, as Horizon's is: see `console`.
pub fn quiet(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
    command
}
