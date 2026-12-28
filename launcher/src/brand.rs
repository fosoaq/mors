//! The game's own name and icon. Horizon's game app is called "Horizon" with its icon; on a Mac
//! the Dock and the menu bar take both from the app's `Info.plist` and `Resources`, so the build
//! Mors plays gets Mors' own. Nothing else of the app changes.

use std::path::Path;

const NAME: &str = "Mors";
const IDENTIFIER: &str = "dev.fosoaq.mors.game";
const ICON: &[u8] = include_bytes!("../assets/icon/Mors.icns");

/// The text of an `Info.plist` with Mors' name and identifier; `None` when it needs no change.
pub fn plist(text: &str) -> Option<String> {
    let mut out = text.to_owned();
    for key in ["CFBundleDisplayName", "CFBundleName"] {
        out = string_of(&out, key, NAME);
    }
    out = string_of(&out, "CFBundleIdentifier", IDENTIFIER);
    (out != text).then_some(out)
}

/// `<key>K</key><string>…</string>` with `value` inside the string.
fn string_of(text: &str, key: &str, value: &str) -> String {
    let marker = format!("<key>{key}</key>");
    let Some(at) = text.find(&marker) else { return text.to_owned() };
    let after = at + marker.len();
    let Some(open) = text[after..].find("<string>").map(|i| after + i + "<string>".len()) else {
        return text.to_owned();
    };
    let Some(close) = text[open..].find("</string>").map(|i| open + i) else { return text.to_owned() };
    format!("{}{}{}", &text[..open], value, &text[close..])
}

/// The bundle's name in a version's folder, the one Horizon's launcher program makes too.
#[cfg(unix)]
pub const APP: &str = "Horizon.app";

/// The game, then horizon-ctl, which the game looks for beside itself.
#[cfg(unix)]
const PROGRAMS: [&str; 2] = ["horizon-client", "horizon-ctl"];

#[cfg(unix)]
const MIC_DESCRIPTION: &str = "Native mods can use your microphone for voice chat when you enable it.";

/// The `Info.plist` of the game's app: what Horizon's launcher program writes, with Mors' name and
/// identifier and the icon file the bundle holds.
#[cfg(unix)]
fn app_plist() -> String {
    let mic = crate::i18n::tr(MIC_DESCRIPTION).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDisplayName</key>
	<string>{NAME}</string>
	<key>CFBundleExecutable</key>
	<string>{exe}</string>
	<key>CFBundleIconFile</key>
	<string>horizon</string>
	<key>CFBundleIdentifier</key>
	<string>{IDENTIFIER}</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>{NAME}</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.games</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>{mic}</string>
</dict>
</plist>
"#,
        exe = PROGRAMS[0]
    )
}

/// The game's app in `version` (a version's folder), made as Mors plays it: Mors' name and icon,
/// the programs inside hard links to the version's own (the bundle takes no disk space and the
/// signature of the programs stays). Returns the game's program inside it. This is what Horizon's
/// launcher program does for a game it starts; a game Mors starts itself (a token account) needs it
/// here, or macOS shows the bare program: "horizon-client" and the terminal's icon.
#[cfg(unix)]
pub fn app_program(version: &Path) -> std::io::Result<std::path::PathBuf> {
    use std::fs;
    let contents = version.join(APP).join("Contents");
    let programs = contents.join("MacOS");
    fs::create_dir_all(&programs)?;
    fs::create_dir_all(contents.join("Resources"))?;
    write_if_changed(&contents.join("Info.plist"), app_plist().as_bytes())?;
    write_if_changed(&contents.join("Resources/horizon.icns"), ICON)?;
    for (i, name) in PROGRAMS.into_iter().enumerate() {
        let (from, to) = (version.join(name), programs.join(name));
        // Releases before horizon-ctl shipped have only the game.
        if i > 0 && !from.exists() {
            continue;
        }
        if !same_file(&from, &to) {
            let _ = fs::remove_file(&to);
            fs::hard_link(&from, &to)?;
        }
    }
    // The companions the game reads beside its own program.
    for name in ["native-mods.json", "horizon-wasm-std.wasm"] {
        let (from, to) = (version.join(name), programs.join(name));
        if from.is_file() {
            if !same_file(&from, &to) {
                link_over(&to, |temp| fs::hard_link(fs::canonicalize(&from)?, temp))?;
            }
        } else {
            remove_if_present(&to)?;
        }
    }
    for name in ["native-data", "native-content", "horizon-native-mods"] {
        let to = programs.join(name);
        let target = Path::new("../../..").join(name);
        if version.join(name).is_dir() {
            match fs::symlink_metadata(&to) {
                Ok(m) if m.file_type().is_symlink() && fs::read_link(&to)? == target => {}
                Ok(m) if !m.file_type().is_symlink() => return Err(std::io::ErrorKind::AlreadyExists.into()),
                _ => link_over(&to, |temp| std::os::unix::fs::symlink(&target, temp))?,
            }
        } else if fs::symlink_metadata(&to).is_ok_and(|m| m.file_type().is_symlink()) {
            remove_if_present(&to)?;
        }
    }
    // The libraries of the game and of each mod, and no retired ones.
    for entry in fs::read_dir(version)?.flatten() {
        if entry.file_name().to_string_lossy().ends_with(".dylib") {
            let to = programs.join(entry.file_name());
            if !same_file(&entry.path(), &to) {
                link_over(&to, |temp| fs::hard_link(entry.path(), temp))?;
            }
        }
    }
    for entry in fs::read_dir(&programs)?.flatten() {
        if entry.file_name().to_string_lossy().ends_with(".dylib") && !version.join(entry.file_name()).exists() {
            remove_if_present(&entry.path())?;
        }
    }
    Ok(programs.join(PROGRAMS[0]))
}

#[cfg(unix)]
fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// A fresh link renamed over `to`: a link already there is never written through.
#[cfg(unix)]
fn link_over(to: &Path, link: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temp = to.with_extension(format!("{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    link(&temp)?;
    let result = std::fs::rename(&temp, to);
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

#[cfg(unix)]
fn write_if_changed(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).ok().as_deref() != Some(bytes) {
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Gives the game app at `app` (`…/Horizon.app`) Mors' name and icon, once. Off a Mac, or when
/// anything is odd, it does nothing: the game is only called by another name then.
pub fn game_app(app: &Path) {
    if !cfg!(target_os = "macos") || !app.join("Contents/Info.plist").is_file() {
        return;
    }
    let Ok(text) = std::fs::read_to_string(app.join("Contents/Info.plist")) else { return };
    let renamed = plist(&text);
    let icon_path = std::fs::read_dir(app.join("Contents/Resources"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "icns"));
    let icon_done = icon_path.as_ref().is_none_or(|p| std::fs::metadata(p).is_ok_and(|m| m.len() == ICON.len() as u64));
    // Already Mors': nothing to do (Horizon puts its own back each time it plays).
    if renamed.is_none() && icon_done {
        return;
    }
    if let Some(changed) = renamed {
        if std::fs::write(app.join("Contents/Info.plist"), changed).is_err() {
            return;
        }
    }
    if let Some(icon) = icon_path {
        let _ = std::fs::write(icon, ICON);
    }
    // Only resources changed: the programs inside are hard links to the version's own, so
    // nothing is signed again.
    let _ = std::process::Command::new("touch").arg(app).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = "<dict><key>CFBundleDisplayName</key>\n\t<string>Horizon</string>\n<key>CFBundleIdentifier</key><string>dev.horizon.game</string><key>CFBundleName</key><string>Horizon</string><key>X</key><string>Horizon</string></dict>";

    #[cfg(unix)]
    #[test]
    fn the_app_plist_is_mors_and_names_the_program_it_holds() {
        let plist = app_plist();
        for (key, want) in [
            ("CFBundleName", NAME),
            ("CFBundleDisplayName", NAME),
            ("CFBundleIdentifier", IDENTIFIER),
            ("CFBundleExecutable", "horizon-client"),
        ] {
            assert!(plist.contains(&format!("<key>{key}</key>\n\t<string>{want}</string>")), "{key}");
        }
        // What the game's app already is needs no change.
        assert_eq!(super::plist(&plist), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_app_of_a_version_holds_its_programs_as_links_and_the_icon_of_mors() {
        use std::os::unix::fs::MetadataExt;
        let version = std::env::temp_dir().join(format!("mors-brand-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&version);
        std::fs::create_dir_all(version.join("native-data")).unwrap();
        for name in ["horizon-client", "horizon-ctl", "native-mods.json", "libmors.dylib"] {
            std::fs::write(version.join(name), name).unwrap();
        }
        let program = app_program(&version).unwrap();
        assert_eq!(program, version.join("Horizon.app/Contents/MacOS/horizon-client"));
        let macos = version.join("Horizon.app/Contents/MacOS");
        for name in ["horizon-client", "horizon-ctl", "native-mods.json", "libmors.dylib"] {
            let (a, b) = (std::fs::metadata(version.join(name)).unwrap(), std::fs::metadata(macos.join(name)).unwrap());
            assert_eq!(a.ino(), b.ino(), "{name} is the version's own file");
        }
        assert_eq!(std::fs::read_link(macos.join("native-data")).unwrap(), Path::new("../../../native-data"));
        assert_eq!(std::fs::read(version.join("Horizon.app/Contents/Resources/horizon.icns")).unwrap(), ICON);
        let plist = std::fs::read_to_string(version.join("Horizon.app/Contents/Info.plist")).unwrap();
        assert_eq!(super::plist(&plist), None, "named Mors from the start");
        // Again with a retired library and a replaced program: the bundle follows, nothing fails.
        std::fs::remove_file(version.join("libmors.dylib")).unwrap();
        std::fs::remove_file(version.join("horizon-client")).unwrap();
        std::fs::write(version.join("horizon-client"), "new").unwrap();
        app_program(&version).unwrap();
        assert!(!macos.join("libmors.dylib").exists());
        assert_eq!(std::fs::read(macos.join("horizon-client")).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&version);
    }

    #[test]
    fn the_name_and_identifier_change_nothing_else_does() {
        let out = plist(PLIST).unwrap();
        assert!(out.contains("<key>CFBundleDisplayName</key>\n\t<string>Mors</string>"));
        assert!(out.contains("<string>dev.fosoaq.mors.game</string>"));
        assert!(out.contains("<key>CFBundleName</key><string>Mors</string>"));
        assert!(out.contains("<key>X</key><string>Horizon</string>"));
        assert_eq!(plist(&out), None);
    }

    /// The value of `<key>K</key><string>V</string>` (whitespace between the two allowed).
    fn value_of(text: &str, key: &str) -> Option<String> {
        let marker = format!("<key>{key}</key>");
        let rest = text[text.find(&marker)? + marker.len()..].trim_start().strip_prefix("<string>")?;
        Some(rest[..rest.find("</string>")?].to_owned())
    }

    /// The game's app that Horizon's own launcher program makes (a Microsoft account's game) becomes Mors' by
    /// `plist` and `game_app`. CI points MORS_FORK_GAME_APP_RS at the fork's `launcher/src/game_app.rs` at the pin
    /// (build-game.yml), so a pin that renames a key, the icon or the program fails here and not in a player's Dock.
    /// Without it (an ordinary `cargo test`) there is nothing to check.
    #[test]
    fn the_forks_game_app_at_the_pin_becomes_mors() {
        let Some(path) = std::env::var_os("MORS_FORK_GAME_APP_RS") else { return };
        let source = std::fs::read_to_string(&path).expect("the fork's launcher/src/game_app.rs");
        let open = "const INFO_PLIST: &str = r#\"";
        let start = source.find(open).expect("the fork's game_app.rs has no INFO_PLIST") + open.len();
        let info = &source[start..start + source[start..].find("\"#;").expect("INFO_PLIST does not end")];
        let renamed = plist(info).expect("the fork's Info.plist needs Mors' name, so it must hold the keys");
        for (key, want) in [("CFBundleDisplayName", NAME), ("CFBundleName", NAME), ("CFBundleIdentifier", IDENTIFIER)] {
            assert_eq!(value_of(&renamed, key).as_deref(), Some(want), "{key} is not Mors' after `plist`");
        }
        assert_eq!(plist(&renamed), None);
        // The program inside, and the icon file `game_app` finds by its extension in Resources.
        assert_eq!(value_of(info, "CFBundleExecutable").as_deref(), Some("horizon-client"));
        let icon = value_of(info, "CFBundleIconFile").expect("the fork's app names no icon");
        assert!(source.contains(&format!("Resources/{icon}.icns")), "the fork no longer writes Resources/{icon}.icns");
        if !cfg!(target_os = "macos") {
            return;
        }
        let app = std::env::temp_dir().join(format!("mors-brand-fork-{}/Horizon.app", std::process::id()));
        let _ = std::fs::remove_dir_all(&app);
        std::fs::create_dir_all(app.join("Contents/Resources")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), info).unwrap();
        std::fs::write(app.join(format!("Contents/Resources/{icon}.icns")), b"Horizon's icon").unwrap();
        game_app(&app);
        assert_eq!(std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap(), renamed);
        assert_eq!(std::fs::read(app.join(format!("Contents/Resources/{icon}.icns"))).unwrap(), ICON);
        let _ = std::fs::remove_dir_all(app.parent().unwrap());
    }
}
