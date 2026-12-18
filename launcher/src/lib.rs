//! The Mors launcher's core, free of UI: where it keeps its files, the signed release manifest, the
//! archives, and Horizon's own launcher program (the CLI) it drives.
//!
//! Horizon's signed `horizon-launcher` handles Microsoft sign-in, preparation, instances and Play.
//! Mors can verify a pasted session and fetch the public, checksum-pinned vanilla files from Mojang
//! so Horizon can prepare without a Horizon account. Mors brings the game build (a base named as a
//! Nightly plus the native build with Mors and Baritone in it) and puts it in the CLI's own data
//! folder inside Mors' home.

pub mod accounts;
pub mod archive;
pub mod brand;
pub mod broker;
pub mod cli;
#[cfg(windows)]
pub mod console;
pub mod content;
pub mod cosmetics;
pub mod disk;
pub mod first_party;
pub mod flow;
pub mod game;
pub mod github;
pub mod home;
pub mod i18n;
pub mod leases;
pub mod manifest;
mod minecraft;
pub mod mods;
pub mod native;
pub mod net;
pub mod old_token;
pub mod profiles;
pub mod proxies;
pub mod registry;
pub mod selfupdate;
pub mod settings;
pub mod shortcut;
pub mod skins;
pub mod sound;
pub mod stats;
pub mod update;

/// The licences of the crates built into the launcher (`THIRD-PARTY-LICENSES.md`, made by
/// `cargo about generate about.hbs -o THIRD-PARTY-LICENSES.md`): carried inside the program, so every
/// copy of it comes with them.
pub const THIRD_PARTY_LICENSES: &str = include_str!("../THIRD-PARTY-LICENSES.md");

/// Writes [`THIRD_PARTY_LICENSES`] into `dir` for the player to read, and returns the file.
pub fn third_party_licenses_file(dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join("THIRD-PARTY-LICENSES.md");
    std::fs::write(&file, THIRD_PARTY_LICENSES).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// Environment flag set on Windows `native-build` so `mors-launcher.exe` acts as a hidden
/// `CREATE_NO_WINDOW` inner `RUSTC_WRAPPER` for Horizon's `SUBSYSTEM:WINDOWS` `registry_rustc`.
pub const RUSTC_WRAPPER_ENV: &str = "MORS_RUSTC_WRAPPER";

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

/// Dispatches `mors-launcher <rustc> <args…>` when [`RUSTC_WRAPPER_ENV`] is set, before any console
/// attachment or UI starts. Runs `<rustc>` with [`quiet`] (`CREATE_NO_WINDOW`) so Horizon's
/// `SUBSYSTEM:WINDOWS` `registry_rustc` adapter never flashes console windows on Windows.
pub fn rustc_wrapper() -> Option<i32> {
    let _ = std::env::var_os(RUSTC_WRAPPER_ENV)?;
    let mut args = std::env::args_os().skip(1);
    let Some(compiler) = args.next() else {
        eprintln!("mors rustc wrapper: missing compiler");
        return Some(1);
    };
    let status = quiet(&mut std::process::Command::new(compiler))
        .args(args)
        .env_remove(RUSTC_WRAPPER_ENV)
        .status();
    Some(match status {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("mors rustc wrapper: {e}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustc_wrapper_ignores_normal_runs() {
        std::env::remove_var(RUSTC_WRAPPER_ENV);
        assert_eq!(rustc_wrapper(), None);
    }
}
