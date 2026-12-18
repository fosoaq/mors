//! A shortcut on the desktop that plays Mors (`mors-launcher play`). Mors' own rather than the one
//! Horizon's program makes: that one starts the program by itself, which then neither finds Mors'
//! data nor knows the accounts and the proxy in use.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Makes the shortcut on the desktop: where it is.
pub fn make() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .ok_or("The desktop folder was not found.")?;
    make_at(&desktop(&home), &program)
}

/// The desktop folder; on Linux as `user-dirs.dirs` names it.
fn desktop(home: &Path) -> PathBuf {
    let named = fs::read_to_string(home.join(".config/user-dirs.dirs"))
        .ok()
        .filter(|_| cfg!(target_os = "linux"))
        .and_then(|text| {
            let line = text.lines().find_map(|l| l.trim().strip_prefix("XDG_DESKTOP_DIR="))?;
            let path = line.trim_matches('"');
            Some(path.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(path), |rest| home.join(rest)))
        });
    named.unwrap_or_else(|| home.join("Desktop"))
}

#[cfg(target_os = "macos")]
fn make_at(desktop: &Path, program: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let app = desktop.join("Play Mors.app");
    let failed = |e: std::io::Error| format!("{}: {e}", app.display());
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).map_err(failed)?;
    fs::create_dir_all(contents.join("Resources")).map_err(failed)?;
    fs::write(contents.join("Info.plist"), PLIST).map_err(failed)?;
    fs::write(contents.join("Resources/Mors.icns"), include_bytes!("../assets/icon/Mors.icns")).map_err(failed)?;
    let script = contents.join("MacOS/play");
    let quoted = program.to_string_lossy().replace('\'', r"'\''");
    fs::write(&script, format!("#!/bin/sh\nexec '{quoted}' play\n")).map_err(failed)?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).map_err(failed)?;
    Ok(app)
}

#[cfg(target_os = "macos")]
const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key>
	<string>play</string>
	<key>CFBundleIdentifier</key>
	<string>dev.fosoaq.mors.play</string>
	<key>CFBundleName</key>
	<string>Play Mors</string>
	<key>CFBundleIconFile</key>
	<string>Mors</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>LSUIElement</key>
	<true/>
</dict>
</plist>
"#;

#[cfg(all(unix, not(target_os = "macos")))]
fn make_at(desktop: &Path, program: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let file = desktop.join("play-mors.desktop");
    let failed = |e: std::io::Error| format!("{}: {e}", file.display());
    // As the desktop entry format quotes a program: these four are escaped, `%` is doubled.
    let quoted: String = program
        .to_string_lossy()
        .chars()
        .flat_map(|c| match c {
            '"' | '`' | '$' | '\\' => vec!['\\', '\\', c],
            '%' => vec!['%', '%'],
            c => vec![c],
        })
        .collect();
    fs::create_dir_all(desktop).map_err(failed)?;
    fs::write(&file, format!("[Desktop Entry]\nType=Application\nName=Play Mors\nExec=\"{quoted}\" play\nTerminal=false\nCategories=Game;\n")).map_err(failed)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).map_err(failed)?;
    Ok(file)
}

#[cfg(windows)]
fn make_at(_: &Path, program: &Path) -> Result<PathBuf, String> {
    // Windows' own shell makes it, and knows where the desktop is (OneDrive moves it). The paths go
    // through the environment, so nothing in them is read as a command.
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; $s=New-Object -ComObject WScript.Shell; \
        $f=Join-Path $s.SpecialFolders.Item('Desktop') 'Play Mors.lnk'; $l=$s.CreateShortcut($f); \
        $l.TargetPath=$env:MORS_SHORTCUT_PROGRAM; $l.Arguments='play'; $l.IconLocation=$env:MORS_SHORTCUT_PROGRAM; $l.Save(); $f";
    let out = crate::quiet(&mut std::process::Command::new("powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("MORS_SHORTCUT_PROGRAM", program)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Windows did not make the shortcut.".into());
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_runs_the_launcher_with_play() {
        let dir = std::env::temp_dir().join(format!("mors-shortcut-{}", std::process::id()));
        let made = make_at(&dir, Path::new("/some/where it's/mors-launcher")).unwrap();
        let text = if made.is_dir() {
            fs::read_to_string(made.join("Contents/MacOS/play")).unwrap()
        } else {
            fs::read_to_string(&made).unwrap()
        };
        assert!(text.contains("mors-launcher") && text.contains(" play\n"), "{text}");
        fs::remove_dir_all(dir).unwrap();
    }
}
