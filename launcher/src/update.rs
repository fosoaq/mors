//! A release put in two steps. [`stage`] downloads and unpacks it aside, touching nothing that is
//! installed, so it can run while the game does; [`apply`] moves it into place, a matter of
//! renames, and only with no game running. A download that waits is kept across restarts.

use crate::{
    archive, disk,
    flow::{self, Event, Tx, say},
    github,
    home::{CliInstalled, ClientInstalled, Home, State, remove_inside},
    i18n::tr,
    manifest::Manifest,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

/// Where a release waits and where its archives land.
pub struct Area {
    pub dir: PathBuf,
    downloads: PathBuf,
}

impl Area {
    /// The new release the launcher fetches beside whatever else it does.
    pub fn background(home: &Home) -> Area {
        Area { dir: home.launcher().join(".mors-update"), downloads: home.downloads().join("update") }
    }

    /// An install the player asked for and waits for; its own folders, so the two never meet.
    pub fn direct(home: &Home) -> Area {
        Area { dir: home.launcher().join(".mors-incoming"), downloads: home.downloads() }
    }

    fn note(&self) -> PathBuf {
        self.dir.join("ready.json")
    }
}

/// A release that is downloaded and unpacked, from its verified manifest.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Staged {
    pub release: String,
    pub manifest: Manifest,
}

/// What waits in `area`, if it is whole. Its note is written last.
pub fn staged(area: &Area) -> Option<Staged> {
    serde_json::from_slice(&fs::read(area.note()).ok()?).ok()
}

/// The installed version made of exactly this package, files and all.
fn already<'a>(home: &Home, state: &'a State, sha256: &str) -> Option<&'a ClientInstalled> {
    state.installed().find(|c| c.sha256 == sha256 && c.present(home))
}

/// Downloads and unpacks the release tagged `tag` (None: the newest) into `area`. Writes nothing
/// outside the area and its downloads.
pub fn stage(home: &Home, tx: &Tx, tag: Option<&str>, area: &Area) -> Result<Staged, String> {
    let (release, manifest) = flow::chosen(home, tx, tag)?;
    // Downloaded before (the game ran, or the launcher quit): no second time.
    if let Some(waiting) = staged(area).filter(|s| s.manifest == manifest) {
        return Ok(waiting);
    }
    let state = home.load();
    remove_inside(&home.root, &area.dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&area.downloads).map_err(|e| format!("{}: {e}", area.downloads.display()))?;
    // Horizon's launcher program.
    let cli_ok = state.cli.as_ref().is_some_and(|c| c.sha256 == manifest.cli.archive.sha256 && c.present());
    let mors_ok = already(home, &state, &manifest.package.sha256).is_some();
    let program = if cli_ok { 0 } else { manifest.cli.archive.size };
    let all = program + if mors_ok { 0 } else { manifest.package.size };
    forget_older(&area.downloads, &manifest);
    if !cli_ok {
        stage_program(&release, &manifest, tx, area, all)?;
    }
    // Mors: the base and the native build.
    if !mors_ok {
        say(tx, Event::Status(format!("Downloading Mors {}…", manifest.version)));
        let file = area.downloads.join(&manifest.package.file);
        flow::download(&release, &manifest.package, &file, tx, (program, all))?;
        say(tx, Event::Status("Unpacking…".into()));
        archive::unpack(&file, &area.dir)?;
        let _ = fs::remove_file(&file);
        for folder in [&manifest.base, &manifest.build] {
            if !area.dir.join("versions").join(folder).join(".installed").is_file() {
                return Err(format!("The package holds no complete {folder}."));
            }
        }
    }
    let ready = Staged { release: release.tag_name.clone(), manifest };
    fs::create_dir_all(&area.dir).map_err(|e| e.to_string())?;
    let partial = area.note().with_extension("partial");
    fs::write(&partial, serde_json::to_vec(&ready).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(partial, area.note()).map_err(|e| e.to_string())?;
    Ok(ready)
}

/// Half a download is kept to go on with; one of a release that is no longer wanted goes.
fn forget_older(downloads: &std::path::Path, manifest: &Manifest) {
    let wanted = [&manifest.package, &manifest.cli.archive]
        .map(|f| downloads.join(&f.file))
        .map(|f| (github::partial_of(&f), f));
    for e in fs::read_dir(downloads).into_iter().flatten().flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let ours =
            (name.starts_with("mors-") && !name.starts_with("mors-sdk-")) || name.starts_with("horizon-launcher-");
        if ours && path.is_file() && !wanted.iter().any(|(p, f)| *p == path || *f == path) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Downloads and unpacks Horizon's launcher program into `area`.
fn stage_program(release: &github::Release, manifest: &Manifest, tx: &Tx, area: &Area, all: u64) -> Result<(), String> {
    say(tx, Event::Status(format!("Downloading Horizon's launcher {}…", manifest.cli.version)));
    fs::create_dir_all(&area.downloads).map_err(|e| format!("{}: {e}", area.downloads.display()))?;
    let file = area.downloads.join(&manifest.cli.archive.file);
    flow::download(release, &manifest.cli.archive, &file, tx, (0, all))?;
    let dir = area.dir.join("cli");
    archive::unpack(&file, &dir)?;
    let _ = fs::remove_file(&file);
    if !dir.join(&manifest.cli.program).is_file() {
        return Err(format!("{} is not in the program's archive.", manifest.cli.program));
    }
    Ok(())
}

/// Moves the program waiting in `area`, if one does, into place and notes it in `state`.
/// Never downgrades an existing present CLI when the player installs an older Mors release.
fn place_program(home: &Home, state: &mut State, manifest: &Manifest, area: &Area) -> Result<(), String> {
    let downgrade = state.cli.as_ref().is_some_and(|c| {
        c.present() && crate::manifest::version_key(&manifest.cli.version) < crate::manifest::version_key(&c.version)
    });
    if downgrade {
        return Ok(());
    }
    let program = home.cli_root().join(&manifest.cli.version).join(&manifest.cli.program);
    let fresh_cli = area.dir.join("cli");
    if fresh_cli.is_dir() {
        let dir = home.cli_root().join(&manifest.cli.version);
        disk::delete(home, &dir)?;
        fs::create_dir_all(home.cli_root()).map_err(|e| e.to_string())?;
        fs::rename(&fresh_cli, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if program.is_file() && state.cli.as_ref().is_none_or(|c| c.sha256 != manifest.cli.archive.sha256 || !c.present()) {
        state.cli = Some(CliInstalled {
            version: manifest.cli.version.clone(),
            sha256: manifest.cli.archive.sha256.clone(),
            program,
        });
        home.save(state).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Horizon's launcher program alone, from the newest release: it signs in, with no Mors installed.
pub fn program(home: &Home, tx: &Tx) -> Result<(), String> {
    let (release, manifest) = flow::chosen(home, tx, None)?;
    // Its own folder: an install's area may hold a download that waits.
    let area = Area { dir: home.root.join(".mors-program"), downloads: home.downloads().join("program") };
    remove_inside(&home.root, &area.dir).map_err(|e| e.to_string())?;
    stage_program(&release, &manifest, tx, &area, manifest.cli.archive.size)?;
    place_program(home, &mut home.reconcile(), &manifest, &area)?;
    remove_inside(&home.root, &area.dir).map_err(|e| e.to_string())
}

/// Puts what waits in `area` into place and makes it the selected version. The caller has seen
/// that no game runs. Interrupted, it goes on from where it stopped. Returns the version.
pub fn apply(home: &Home, tx: &Tx, area: &Area) -> Result<String, String> {
    let Staged { release, manifest } = staged(area).ok_or("There is no downloaded release to install.")?;
    let mut state = home.reconcile();
    place_program(home, &mut state, &manifest, area)?;
    let versions = home.versions();
    fs::create_dir_all(&versions).map_err(|e| e.to_string())?;
    if already(home, &state, &manifest.package.sha256).is_none() {
        for folder in [&manifest.base, &manifest.build] {
            let from = area.dir.join("versions").join(folder);
            let to = versions.join(folder);
            if !from.join(".installed").is_file() {
                // Moved in by an earlier, interrupted try.
                if to.join(".installed").is_file() {
                    continue;
                }
                remove_inside(&home.root, &area.dir).map_err(|e| e.to_string())?;
                return Err(tr("The downloaded files are no longer whole. Download them again.").into_owned());
            }
            // Minecraft's files prepared for this very folder stay with it: other installed
            // versions share the base's.
            let prepared = to.join(".local");
            if prepared.is_dir() && !from.join(".local").exists() {
                fs::rename(&prepared, from.join(".local")).map_err(|e| e.to_string())?;
            }
            disk::delete(home, &to)?;
            fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
    }
    // The previous Mors stays installed to go back to; the oldest beyond the setting go.
    let next = ClientInstalled {
        release,
        version: manifest.version.clone(),
        game: manifest.game_version().to_owned(),
        horizon: manifest.horizon.clone(),
        base: manifest.base.clone(),
        build: manifest.build.clone(),
        sha256: manifest.package.sha256.clone(),
        ready: manifest.prebuilt.clone(),
    };
    if let Some(old) = state.client.take() {
        if old.version != next.version {
            state.kept.insert(0, old);
        }
    }
    state.kept.retain(|k| k.version != next.version);
    let keep = crate::settings::Settings::load(home).keep_versions.max(1) - 1;
    let dropped = prune_kept(&mut state.kept, next.game_version(), keep);
    state.removed.retain(|v| *v != next.version);
    state.client = Some(next);
    home.save(&state).map_err(|e| e.to_string())?;
    // After the save: what stays installed is what the folders are checked against.
    for gone in &dropped {
        if let Err(e) = flow::drop_folders(home, &state, gone) {
            say(tx, Event::Log(e));
        }
    }
    remove_inside(&home.root, &area.dir).map_err(|e| e.to_string())?;
    Ok(manifest.version)
}

/// Drops the oldest kept versions beyond `keep`, preferring older builds of `active_game` (or
/// any Minecraft version that already has more than one kept build) so updating one Minecraft
/// version does not silently evict the last installed build of another Minecraft version.
fn prune_kept(kept: &mut Vec<ClientInstalled>, active_game: &str, keep: usize) -> Vec<ClientInstalled> {
    let mut dropped = Vec::new();
    while kept.len() > keep {
        // 1) Oldest build of the same Minecraft version as the newly activated client.
        let idx = kept
            .iter()
            .rposition(|k| k.game_version() == active_game)
            // 2) Else oldest build of any Minecraft version that has at least two kept builds.
            .or_else(|| {
                kept.iter().rposition(|k| {
                    let g = k.game_version();
                    kept.iter().filter(|other| other.game_version() == g).count() > 1
                })
            })
            // 3) Else the oldest kept build overall.
            .unwrap_or(kept.len() - 1);
        dropped.push(kept.remove(idx));
    }
    dropped
}

/// What the launcher knows when it decides about a newer release.
#[derive(Clone, Copy, Debug, Default)]
pub struct Situation<'a> {
    /// The newest release's version, when it is not on the computer (and some version is).
    pub pending: Option<&'a str>,
    /// New releases install by themselves.
    pub auto: bool,
    /// The player removed the pending version by hand.
    pub removed: bool,
    /// The player pressed Update for it.
    pub asked: bool,
    /// The version that is downloaded and waits.
    pub waiting: Option<&'a str>,
    pub downloading: bool,
    /// The last try failed; the next check tries again.
    pub failed: bool,
    /// No step runs and no game does.
    pub idle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Nothing,
    Download,
    Apply,
}

impl Situation<'_> {
    /// Whether the pending release may go in without another word from the player.
    pub fn allowed(&self) -> bool {
        self.pending.is_some() && (self.asked || (self.auto && !self.removed))
    }

    /// Whether what waits will never be wanted: another release replaced it, it is installed
    /// by now, or the player removed it.
    pub fn stale(&self) -> bool {
        self.waiting.is_some() && !self.downloading && (self.waiting != self.pending || (self.removed && !self.asked))
    }

    pub fn next(&self) -> Next {
        if !self.allowed() || self.downloading || self.failed {
            Next::Nothing
        } else if self.waiting != self.pending {
            Next::Download
        } else if self.idle {
            Next::Apply
        } else {
            Next::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{Cli, FileRef};

    #[test]
    fn a_new_release_downloads_beside_the_game_and_goes_in_after_it() {
        let playing = Situation { pending: Some("2"), auto: true, ..Situation::default() };
        assert_eq!(playing.next(), Next::Download);
        let downloaded = Situation { waiting: Some("2"), ..playing };
        assert_eq!(downloaded.next(), Next::Nothing);
        assert_eq!(Situation { idle: true, ..downloaded }.next(), Next::Apply);
        // Off, or removed by hand: only when asked.
        for held in [Situation { auto: false, ..playing }, Situation { removed: true, ..playing }] {
            assert_eq!(held.next(), Next::Nothing);
            assert_eq!(Situation { asked: true, ..held }.next(), Next::Download);
        }
        // An installed version selected over a newer installed one is not an update.
        assert_eq!(Situation { pending: None, ..playing }.next(), Next::Nothing);
        assert!(Situation { pending: Some("3"), ..downloaded }.stale());
    }

    #[test]
    fn applying_moves_the_new_one_in_and_keeps_the_prepared_files() {
        let dir = std::env::temp_dir().join(format!("mors-apply-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let home = Home::at(fs::canonicalize(&dir).unwrap());
        let put = |path: PathBuf| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        };
        for tag in ["base", "old"] {
            put(home.versions().join(tag).join(".installed"));
        }
        put(home.versions().join("base/.local/prepared"));
        let old = ClientInstalled {
            release: String::new(),
            version: "1".into(),
            game: "26.3".into(),
            horizon: String::new(),
            base: "base".into(),
            build: "old".into(),
            sha256: "1".into(),
            ready: Vec::new(),
        };
        home.save(&State { client: Some(old.clone()), ..State::default() }).unwrap();
        let area = Area::background(&home);
        for tag in ["base", "new"] {
            put(area.dir.join("versions").join(tag).join(".installed"));
        }
        let file = |name: &str| FileRef { file: name.into(), size: 1, sha256: "2".into() };
        let manifest = Manifest {
            format: 1,
            version: "2".into(),
            game: "26.4.1".into(),
            horizon: String::new(),
            platform: String::new(),
            base: "base".into(),
            build: "new".into(),
            package: file("package"),
            cli: Cli { version: "c".into(), archive: file("cli"), program: "program".into() },
            launcher: None,
            sdk: None,
            mods: Vec::new(),
            prebuilt: Vec::new(),
        };
        put(area.note());
        fs::write(area.note(), serde_json::to_vec(&Staged { release: "mors-v2".into(), manifest }).unwrap()).unwrap();
        let (tx, _rx) = async_channel::unbounded();
        assert_eq!(apply(&home, &tx, &area).unwrap(), "2");
        let state = home.load();
        assert_eq!(state.installed().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["2", "1"]);
        assert!(home.versions().join("base/.local/prepared").is_file());
        assert!(home.versions().join("new/.installed").is_file() && !area.dir.exists());
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn pruning_kept_versions_protects_other_minecraft_versions() {
        let make = |version: &str, game: &str| ClientInstalled {
            release: format!("mors-v{version}"),
            version: version.into(),
            game: game.into(),
            horizon: String::new(),
            base: format!("base-{game}"),
            build: format!("build-{version}"),
            sha256: String::new(),
            ready: Vec::new(),
        };
        // Active is 0.37.2 (26.4.1); kept has two older 26.4.1 builds and one 26.3 build (oldest).
        let mut kept = vec![make("0.37.1", "26.4.1"), make("0.37.0", "26.4.1"), make("0.36.1", "26.3")];
        let dropped = prune_kept(&mut kept, "26.4.1", 2);
        // Should drop 0.37.0 (same MC 26.4.1), keeping 0.37.1 (26.4.1) AND 0.36.1 (26.3)!
        assert_eq!(dropped.iter().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["0.37.0"]);
        assert_eq!(kept.iter().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["0.37.1", "0.36.1"]);
    }
}
