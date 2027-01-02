//! Where the launcher keeps everything, and what it installed.

use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The launcher's folder: its state, the CLI, downloads, and the CLI's own data (`horizon/`).
#[derive(Clone, Debug)]
pub struct Home {
    pub root: PathBuf,
}

impl Home {
    /// `MORS_LAUNCHER_HOME` when set, else the platform's application data folder.
    pub fn locate() -> Home {
        let root = std::env::var_os("MORS_LAUNCHER_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(moved_root)
            .unwrap_or_else(default_root);
        // The real path, no links in it: Horizon's launcher program refuses a home reached through a link
        // ("Not a directory" while checking the game's assets), and a home on another disk is often reached by one.
        Home { root: fs::canonicalize(&root).unwrap_or(root) }
    }

    pub fn at(root: impl Into<PathBuf>) -> Home {
        Home { root: root.into() }
    }

    /// The CLI's launcher data (`HORIZON_LAUNCHER_HOME`): versions, accounts, settings.
    pub fn launcher(&self) -> PathBuf {
        self.root.join("horizon").join("launcher")
    }

    /// The CLI's game data (`HORIZON_HOME`): instances, worlds, sessions.
    pub fn game(&self) -> PathBuf {
        self.root.join("horizon").join("game")
    }

    pub fn versions(&self) -> PathBuf {
        self.launcher().join("versions")
    }

    pub fn cli_root(&self) -> PathBuf {
        self.root.join("cli")
    }

    pub fn downloads(&self) -> PathBuf {
        self.root.join("downloads")
    }

    fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    /// What is installed; empty when nothing is yet or the file does not read.
    pub fn load(&self) -> State {
        fs::read(self.state_path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// The state as the disk bears it out: a version whose files are gone is not installed. If
    /// that was the one in use, the newest left takes its place.
    pub fn reconcile(&self) -> State {
        let was = self.load();
        let mut state = was.clone();
        state.kept.retain(|k| k.present(self));
        if state.client.as_ref().is_some_and(|c| !c.present(self)) {
            state.client = None;
            state.promote();
        }
        if state != was {
            let _ = self.save(&state);
        }
        state
    }

    pub fn save(&self, state: &State) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        let path = self.state_path();
        let partial = path.with_extension("json.partial");
        fs::write(&partial, serde_json::to_vec_pretty(state)?)?;
        fs::rename(partial, path)
    }
}

/// Where the data folder was moved to (Settings → Storage), if it was.
fn moved_root() -> Option<PathBuf> {
    let text = fs::read_to_string(pointer()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let root = PathBuf::from(v["root"].as_str()?);
    root.is_dir().then_some(root)
}

/// The note beside the default data folder that names a moved one.
fn pointer() -> PathBuf {
    let d = default_root();
    d.with_file_name("mors-launcher-location.json")
}

/// Moves the data folder into `parent` (as `parent/mors-launcher`): everything copied, the note
/// written, the old folder taken away. The caller restarts the launcher.
pub fn relocate(home: &Home, parent: &Path, progress: &mut dyn FnMut(String)) -> Result<PathBuf, String> {
    let to = parent.join("mors-launcher");
    if to.exists() {
        return Err(format!("{} is there already: pick another folder.", to.display()));
    }
    let from = &home.root;
    if to.starts_with(from) {
        return Err("The new place can't be inside the data folder itself.".into());
    }
    progress("Moving the data folder…".into());
    // The same disk: one rename. Else a copy, then the old one goes.
    if fs::rename(from, &to).is_err() {
        if let Err(e) = crate::selfupdate::copy_all(from, &to) {
            let _ = fs::remove_dir_all(&to);
            return Err(format!("The data folder did not copy: {e}. Nothing changed."));
        }
        let _ = fs::remove_dir_all(from);
    }
    // What names the old place: the program's path in state.json.
    let moved = Home::at(&to);
    let mut state = moved.load();
    if let Some(c) = state.cli.as_mut() {
        if let Ok(rest) = c.program.strip_prefix(from) {
            c.program = to.join(rest);
        }
    }
    moved.save(&state).map_err(|e| e.to_string())?;
    let note = serde_json::json!({ "root": to });
    fs::write(pointer(), serde_json::to_vec_pretty(&note).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(to)
}

fn default_root() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/mors-launcher")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or(home).join("mors-launcher")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"))
            .join("mors-launcher")
    }
}

/// What the launcher installed, so it knows what an update replaces.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct State {
    pub cli: Option<CliInstalled>,
    pub client: Option<ClientInstalled>,
    /// Other installed versions of Mors, kept to go back to (newest first).
    #[serde(default)]
    pub kept: Vec<ClientInstalled>,
    /// Versions the player removed: installing by itself must not bring one back.
    #[serde(default)]
    pub removed: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CliInstalled {
    pub version: String,
    pub sha256: String,
    /// The program, absolute.
    pub program: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClientInstalled {
    /// The GitHub release it came from (`mors-v0.1.0`).
    pub release: String,
    /// Mors' version.
    pub version: String,
    /// The Minecraft version this build plays (`"26.4.1"`, `"26.3"`…).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub game: String,
    /// The Horizon commit it was built on.
    pub horizon: String,
    /// The base version folder (`nightly-2026-11-24-ae632ed`).
    pub base: String,
    /// The native build folder with Mors (`native-ae632ed-…`), the version the instance plays.
    pub build: String,
    pub sha256: String,
    /// The builds with first-party mods in them that this release has ready (its manifest's `prebuilt`), kept so
    /// the Build page knows offline whether a build needs a compile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ready: Vec<crate::manifest::PrebuiltBuild>,
}

impl State {
    /// Every installed version, the one in use first.
    pub fn installed(&self) -> impl Iterator<Item = &ClientInstalled> {
        self.client.iter().chain(&self.kept)
    }

    /// The Minecraft version of the selected client (or the default when nothing is installed).
    pub fn active_game(&self) -> &str {
        self.client.as_ref().map(|c| c.game_version()).unwrap_or(crate::content::DEFAULT_GAME)
    }

    /// Notes the ready builds the signed manifest of the release `release` names now, for the installed version made
    /// from it: a mod that came out after the release got its ready build added to the release later. Whether
    /// anything changed.
    pub fn note_ready(&mut self, release: &str, build: &str, ready: &[crate::manifest::PrebuiltBuild]) -> bool {
        let mut changed = false;
        for c in self.client.iter_mut().chain(self.kept.iter_mut()) {
            if c.release == release && c.build == build && c.ready != ready {
                c.ready = ready.to_vec();
                changed = true;
            }
        }
        changed
    }

    /// With no version in use, the highest one kept becomes it.
    pub fn promote(&mut self) {
        if self.client.is_some() {
            return;
        }
        let number =
            |c: &ClientInstalled| c.version.split('.').map(|n| n.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
        if let Some(i) = (0..self.kept.len()).max_by_key(|&i| number(&self.kept[i])) {
            self.client = Some(self.kept.remove(i));
        }
    }
}

impl CliInstalled {
    pub fn present(&self) -> bool {
        self.program.is_file()
    }
}

impl ClientInstalled {
    /// The Minecraft version this build plays (inferred from Mors' version for older state files).
    pub fn game_version(&self) -> &str {
        if self.game.is_empty() { crate::manifest::infer_game(&self.version) } else { &self.game }
    }

    /// Whether Minecraft's files the CLI prepares are on the disk. A native build shares its
    /// base's, in `.local/`. Asked of the disk each time: a remembered "prepared" outlived the
    /// files once (a reinstall of the shared base), and the game then never started.
    pub fn prepared(&self, home: &Home) -> bool {
        let made = home.versions().join(&self.base).join(".local").join("horizon-client");
        fs::read_dir(made)
            .into_iter()
            .flatten()
            .flatten()
            .any(|v| fs::metadata(v.path().join("horizon-resources.json")).is_ok_and(|m| m.len() > 0))
    }

    pub fn present(&self, home: &Home) -> bool {
        [&self.base, &self.build].iter().all(|tag| home.versions().join(tag).join(".installed").is_file())
    }
}

/// Removes `path` when it lies inside `root` (a guard against a bad name in a manifest).
pub fn remove_inside(root: &Path, path: &Path) -> io::Result<()> {
    if !path.starts_with(root) || path == root {
        return Err(io::Error::other(format!("refusing to remove {} outside {}", path.display(), root.display())));
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_and_a_missing_file_is_empty() {
        let dir = std::env::temp_dir().join(format!("mors-home-{}", std::process::id()));
        let home = Home::at(&dir);
        assert_eq!(home.load(), State::default());
        let state = State {
            cli: Some(CliInstalled { version: "0.2.107".into(), sha256: "ab".into(), program: dir.join("cli/x") }),
            client: None,
            kept: Vec::new(),
            removed: Vec::new(),
        };
        home.save(&state).unwrap();
        assert_eq!(home.load(), state);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_version_without_files_is_forgotten_and_the_newest_left_plays() {
        let dir = std::env::temp_dir().join(format!("mors-reconcile-{}", std::process::id()));
        let home = Home::at(&dir);
        let one = |version: &str| ClientInstalled {
            release: String::new(),
            version: version.into(),
            game: String::new(),
            horizon: String::new(),
            base: format!("base-{version}"),
            build: format!("build-{version}"),
            sha256: String::new(),
            ready: Vec::new(),
        };
        for version in ["0.9.0", "0.10.0"] {
            for tag in [one(version).base, one(version).build] {
                fs::create_dir_all(home.versions().join(&tag)).unwrap();
                fs::write(home.versions().join(&tag).join(".installed"), "").unwrap();
            }
        }
        home.save(&State {
            client: Some(one("0.13.1")),
            kept: vec![one("0.9.0"), one("0.13.0"), one("0.10.0")],
            ..State::default()
        })
        .unwrap();
        let state = home.reconcile();
        assert_eq!(state.installed().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["0.10.0", "0.9.0"]);
        assert_eq!(home.load(), state);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_ready_builds_of_a_release_are_noted_for_the_version_made_from_it() {
        use crate::manifest::{FileRef, PrebuiltBuild, PrebuiltMod};
        let one = |release: &str, build: &str| ClientInstalled {
            release: release.into(),
            version: "0.30.0".into(),
            game: String::new(),
            horizon: String::new(),
            base: "b".into(),
            build: build.into(),
            sha256: String::new(),
            ready: Vec::new(),
        };
        let row = PrebuiltBuild {
            mods: vec![PrebuiltMod { id: "emi".into(), version: "0.7.0".into(), sha256: "ab".into() }],
            archive: FileRef { file: "mors-mods-emi.tar.gz".into(), size: 7, sha256: "cd".into() },
        };
        let mut state = State {
            client: Some(one("mors-v0.30.0", "native-1")),
            kept: vec![one("mors-v0.29.0", "native-0")],
            ..State::default()
        };
        // Another release, or another build of the same tag, is not this one.
        assert!(!state.note_ready("mors-v0.30.0", "native-other", std::slice::from_ref(&row)));
        assert!(!state.note_ready("mors-v0.31.0", "native-1", std::slice::from_ref(&row)));
        assert!(state.note_ready("mors-v0.30.0", "native-1", std::slice::from_ref(&row)));
        assert_eq!(state.client.as_ref().unwrap().ready, std::slice::from_ref(&row));
        assert!(state.kept[0].ready.is_empty());
        // The same list again changes nothing.
        assert!(!state.note_ready("mors-v0.30.0", "native-1", std::slice::from_ref(&row)));
    }

    #[test]
    fn removal_stays_inside_the_root() {
        let root = Path::new("/tmp/mors-root");
        assert!(remove_inside(root, Path::new("/tmp/other")).is_err());
        assert!(remove_inside(root, root).is_err());
    }
}
