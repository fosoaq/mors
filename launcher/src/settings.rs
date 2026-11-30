//! The launcher's own settings (`settings.json` in its home). The game's (arguments, proxy) stay
//! with Horizon's program, which keeps them in its own data.

use crate::home::Home;
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    En,
    Ru,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WhilePlaying {
    /// The window goes to the Dock and comes back when the game ends.
    #[default]
    Minimize,
    /// The window hides and comes back when the game ends.
    Hide,
    Stay,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub while_playing: WhilePlaying,
    /// A new release installs by itself in the background.
    pub auto_install: bool,
    /// The game sends Horizon's anonymous "I'm playing" ping (off: `HORIZON_NO_HEARTBEAT=1`).
    pub ping: bool,
    /// The installed version Play starts (a Mors version, `0.13.1`); None follows the newest.
    pub version: Option<String>,
    /// How many installed versions are kept after an update (the one in use is always kept).
    pub keep_versions: usize,
    /// Profiles from Mors update by themselves.
    pub profiles_auto: bool,
    /// Mors plays (off: plain Horizon on the same base, from the Mods page).
    pub mors_on: bool,
    /// A newer launcher downloads by itself and waits for a restart.
    pub launcher_auto: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Language::System,
            while_playing: WhilePlaying::Minimize,
            auto_install: true,
            ping: true,
            version: None,
            keep_versions: 2,
            profiles_auto: true,
            mors_on: true,
            launcher_auto: true,
        }
    }
}

impl Settings {
    pub fn load(home: &Home) -> Settings {
        fs::read(home.root.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, home: &Home) -> Result<(), String> {
        fs::create_dir_all(&home.root).map_err(|e| e.to_string())?;
        let path = home.root.join("settings.json");
        let partial = path.with_extension("json.partial");
        fs::write(&partial, serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(partial, path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_or_partial_file_keeps_the_defaults() {
        let s: Settings = serde_json::from_str(r#"{"ping": false}"#).unwrap();
        assert!(!s.ping);
        assert!(s.auto_install);
        assert_eq!(s.while_playing, WhilePlaying::Minimize);
        assert_eq!(s.keep_versions, 2);
    }
}
