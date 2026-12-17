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

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GameWindow {
    /// A window of `game_size` (or the wide default).
    #[default]
    Window,
    /// A window as big as the screen.
    Maximized,
    /// The game's own full screen (`--fullscreen`).
    Fullscreen,
}

/// Where the Play page shows the black hole. In a big window (see `whole_page`) it goes behind
/// the whole page instead, unless it is `None`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HoleLayout {
    /// A strip across the top.
    Banner,
    /// About half the page.
    #[default]
    Tall,
    /// No picture.
    None,
}

/// The size of "Mors 0.13.1" on the Play page.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TitleSize {
    #[default]
    Standard,
    Larger,
    Huge,
    Absurd,
}

impl TitleSize {
    pub const ALL: [TitleSize; 4] = [TitleSize::Standard, TitleSize::Larger, TitleSize::Huge, TitleSize::Absurd];

    pub fn points(self) -> f32 {
        match self {
            TitleSize::Standard => 36.,
            TitleSize::Larger => 52.,
            TitleSize::Huge => 76.,
            TitleSize::Absurd => 128.,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub while_playing: WhilePlaying,
    /// A new release installs by itself in the background.
    pub auto_install: bool,
    /// The version an update just brought, said on the Play page until its notes are opened or
    /// the game is started.
    pub updated_to: Option<String>,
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
    /// A newer launcher downloads by itself and goes in when the launcher is closed.
    pub launcher_auto: bool,
    /// A soft sound once an update that came out while the launcher is open is ready.
    pub update_sound: bool,
    /// The launcher's version at its last start: a higher one now means it was updated.
    pub launcher_seen: Option<String>,
    /// The version an update of the launcher brought, said until read or put away.
    pub launcher_news: Option<String>,
    /// Why the waiting launcher did not go in as this one closed.
    pub launcher_apply_error: Option<String>,
    /// How the game's window opens.
    pub game_window: GameWindow,
    /// The game window's size in points; None: wide (21:9), three quarters of the screen.
    pub game_size: Option<[u32; 2]>,
    /// The look (Settings → Appearance): the black hole's place and picture, behind the whole page
    /// in a big window, the title's size, the window's colours. (0.5.0's trial keys are left behind.)
    pub hole_place: HoleLayout,
    pub hole_picture: String,
    pub whole_page: bool,
    pub title_size: TitleSize,
    pub colours: String,
    /// The access token older launchers kept was removed (`old_token::forget`), once.
    pub old_token_removed: bool,
    /// A proxy set in Horizon's program came into the shared list (`proxies::take_over`), once.
    pub proxy_taken: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Language::System,
            while_playing: WhilePlaying::Minimize,
            auto_install: true,
            updated_to: None,
            ping: true,
            version: None,
            keep_versions: 2,
            profiles_auto: true,
            mors_on: true,
            launcher_auto: true,
            update_sound: true,
            launcher_seen: None,
            launcher_news: None,
            launcher_apply_error: None,
            game_window: GameWindow::Window,
            game_size: None,
            hole_place: HoleLayout::Tall,
            hole_picture: "approach".into(),
            whole_page: true,
            title_size: TitleSize::Standard,
            colours: "graphite".into(),
            old_token_removed: false,
            proxy_taken: false,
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

    #[test]
    fn the_trial_look_of_0_5_0_does_not_carry_over() {
        let s: Settings = serde_json::from_str(r#"{"hole_layout": "full", "hole_art": "classic", "palette": "oled"}"#).unwrap();
        assert_eq!(s.hole_place, HoleLayout::Tall);
        assert_eq!(s.hole_picture, "approach");
        assert_eq!(s.colours, "graphite");
        assert!(s.whole_page);
    }
}
