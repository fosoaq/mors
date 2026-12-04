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
    let Some(open) = text[after..].find("<string>").map(|i| after + i + "<string>".len()) else { return text.to_owned() };
    let Some(close) = text[open..].find("</string>").map(|i| open + i) else { return text.to_owned() };
    format!("{}{}{}", &text[..open], value, &text[close..])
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
    // The signature covers the app's files: sign it again, as it was (ad hoc).
    let _ = std::process::Command::new("codesign").args(["--force", "--sign", "-"]).arg(app).output();
    let _ = std::process::Command::new("touch").arg(app).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = "<dict><key>CFBundleDisplayName</key>\n\t<string>Horizon</string>\n<key>CFBundleIdentifier</key><string>dev.horizon.game</string><key>CFBundleName</key><string>Horizon</string><key>X</key><string>Horizon</string></dict>";

    #[test]
    fn the_name_and_identifier_change_nothing_else_does() {
        let out = plist(PLIST).unwrap();
        assert!(out.contains("<key>CFBundleDisplayName</key>\n\t<string>Mors</string>"));
        assert!(out.contains("<string>dev.fosoaq.mors.game</string>"));
        assert!(out.contains("<key>CFBundleName</key><string>Mors</string>"));
        assert!(out.contains("<key>X</key><string>Horizon</string>"));
        assert_eq!(plist(&out), None);
    }
}
