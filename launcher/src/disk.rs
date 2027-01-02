//! What Mors keeps on disk and can delete, and the deleting.
//!
//! The launcher does it itself, not through `horizon-launcher storage`/`remove`: those keep every
//! cache the game can read (the instance's, outside their own data folder, always) and call every
//! native build no instance plays "spare", Mors' other installed versions among them. The whole
//! home is Mors' own, so what excludes a user of these files is simply that no game runs from it.

use crate::home::{Home, State};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The instances' caches, and the ones Horizon's program makes: made again when needed.
    GameCache,
    /// Compilers and build outputs under the program's `native/`: only building mods needs them.
    BuildFiles,
    /// What no installed version uses: old version folders, downloads, half-deleted folders.
    Leftovers,
}

pub const KINDS: [Kind; 3] = [Kind::GameCache, Kind::BuildFiles, Kind::Leftovers];

#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    /// In [`KINDS`]' order.
    pub kinds: [u64; 3],
    /// The installed versions' folders: removed on the Versions page.
    pub versions: u64,
}

fn children(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

fn named(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}

/// The version folders the installed versions use.
fn used(state: &State) -> HashSet<&str> {
    state.client.iter().chain(&state.kept).flat_map(|c| [c.base.as_str(), c.build.as_str()]).collect()
}

/// The existing files and folders `kind` stands for.
pub fn paths(home: &Home, kind: Kind) -> Vec<PathBuf> {
    let launcher = home.launcher();
    let mut found = match kind {
        Kind::GameCache => {
            let mut v: Vec<PathBuf> = children(&home.game().join("instances"))
                .iter()
                .flat_map(|i| [".horizon-cache", "wasm-cache", "cache"].map(|n| i.join(n)))
                .collect();
            v.extend(["cache", "mod-browser", "profile-heads"].map(|n| launcher.join(n)));
            v
        }
        Kind::BuildFiles => children(&launcher.join("native")),
        Kind::Leftovers => {
            let state = home.load();
            let used = used(&state);
            let mut v: Vec<PathBuf> =
                children(&home.versions()).into_iter().filter(|p| p.is_dir() && !used.contains(named(p))).collect();
            v.extend(children(&home.downloads()));
            v.push(launcher.join(".mors-incoming"));
            // A whole download that waits to be installed is no leftover.
            let update = crate::update::Area::background(home);
            if crate::update::staged(&update).is_none() {
                v.push(update.dir);
            }
            for dir in [home.root.clone(), launcher.clone()] {
                v.extend(children(&dir).into_iter().filter(|p| named(p).starts_with(TRASH)));
            }
            v
        }
    };
    found.retain(|p| p.symlink_metadata().is_ok());
    found
}

/// The bytes under `path`; a link counts as nothing and is not followed.
fn size(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else { return 0 };
    if meta.is_dir() {
        children(path).iter().map(|p| size(p)).sum()
    } else if meta.is_file() {
        meta.len()
    } else {
        0
    }
}

pub fn report(home: &Home) -> Report {
    let state = home.load();
    Report {
        kinds: KINDS.map(|k| paths(home, k).iter().map(|p| size(p)).sum()),
        versions: used(&state).iter().map(|tag| size(&home.versions().join(tag))).sum(),
    }
}

/// A game (or a build) is running from this home: its command line names a file under it.
/// On Windows the system refuses to move a folder with a running program, so [`delete`] fails whole.
pub fn game_running(home: &Home) -> bool {
    if cfg!(windows) {
        return false;
    }
    let out = std::process::Command::new("ps").args(["-A", "-ww", "-o", "args="]).output();
    let Ok(out) = out else { return false };
    let versions = format!("{}/", home.versions().display());
    let native = format!("{}/", home.launcher().join("native").display());
    String::from_utf8_lossy(&out.stdout).lines().any(|l| l.contains(&versions) || l.contains(&native))
}

const TRASH: &str = ".trash-mors-";

/// Deletes `path` inside `home`. It is renamed aside first, so it is either still whole (the
/// error says why) or gone from its place; what can't be erased then waits in Leftovers.
pub fn delete(home: &Home, path: &Path) -> Result<(), String> {
    let failed = |e: io::Error| format!("{}: {e}", path.display());
    if !path.starts_with(&home.root) || path == home.root {
        return Err(failed(io::Error::other("outside the launcher's folder")));
    }
    if path.symlink_metadata().is_err() {
        return Ok(());
    }
    let aside = if named(path).starts_with(TRASH) {
        path.to_owned()
    } else {
        // Where `paths` looks for leftovers, so a half-erased folder is found again.
        let launcher = home.launcher();
        let parent = if path.starts_with(&launcher) && launcher.is_dir() { launcher } else { home.root.clone() };
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let aside = parent.join(format!("{TRASH}{stamp}-{}", named(path)));
        match fs::rename(path, &aside) {
            Ok(()) => aside,
            // A game folder on another disk than the program's (a link): erase it where it is.
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => path.to_owned(),
            Err(e) => return Err(failed(e)),
        }
    };
    erase(&aside)
        .or_else(|_| {
            unlock(&aside);
            erase(&aside)
        })
        .map_err(|e| format!("{}: {e}", aside.display()))
}

/// Removes a file, a link (never what it names) or a whole folder.
fn erase(path: &Path) -> io::Result<()> {
    let done = match path.symlink_metadata() {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match done {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Makes everything under `path` writable, for a second try at erasing it.
fn unlock(path: &Path) {
    let Ok(meta) = path.symlink_metadata() else { return };
    if meta.file_type().is_symlink() {
        return;
    }
    let mut perms = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(perms.mode() | if meta.is_dir() { 0o700 } else { 0o600 });
    }
    #[cfg(not(unix))]
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    let _ = fs::set_permissions(path, perms);
    if meta.is_dir() {
        children(path).iter().for_each(|p| unlock(p));
    }
}

/// Deletes all of `kind`; goes on past a failure and returns the first.
pub fn clear(home: &Home, kind: Kind) -> Result<(), String> {
    let mut first = None;
    for path in paths(home, kind) {
        if let Err(e) = delete(home, &path) {
            first.get_or_insert(e);
        }
    }
    first.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::ClientInstalled;

    fn scratch(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("mors-disk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Home::at(fs::canonicalize(dir).unwrap())
    }

    fn file(path: PathBuf) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"x").unwrap();
        path
    }

    #[test]
    fn leftovers_spare_every_installed_version() {
        let home = scratch("leftovers");
        for tag in ["base", "now", "before", "orphan"] {
            file(home.versions().join(tag).join(".installed"));
        }
        let one = |version: &str, build: &str| ClientInstalled {
            release: String::new(),
            version: version.into(),
            game: String::new(),
            horizon: String::new(),
            base: "base".into(),
            build: build.into(),
            sha256: String::new(),
            ready: Vec::new(),
        };
        home.save(&State { client: Some(one("2", "now")), kept: vec![one("1", "before")], ..State::default() })
            .unwrap();
        clear(&home, Kind::Leftovers).unwrap();
        for (tag, there) in [("base", true), ("now", true), ("before", true), ("orphan", false)] {
            assert_eq!(home.versions().join(tag).exists(), there, "{tag}");
        }
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn game_cache_goes_with_read_only_files_but_not_what_its_links_name() {
        use std::os::unix::fs::PermissionsExt;
        let home = scratch("cache");
        let kept = file(home.versions().join("v").join("asset"));
        let cache = home.game().join("instances/mors/.horizon-cache");
        let locked = file(cache.join("packs/locked/file"));
        std::os::unix::fs::symlink(kept.parent().unwrap(), cache.join("packs/mirror")).unwrap();
        fs::set_permissions(locked.parent().unwrap(), fs::Permissions::from_mode(0o500)).unwrap();
        clear(&home, Kind::GameCache).unwrap();
        assert!(!cache.exists() && kept.is_file());
        assert!(paths(&home, Kind::Leftovers).iter().all(|p| !named(p).starts_with(TRASH)));
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn nothing_outside_the_home_is_deleted() {
        let home = scratch("outside");
        assert!(delete(&home, &home.root).is_err());
        assert!(delete(&home, home.root.parent().unwrap()).is_err());
        fs::remove_dir_all(&home.root).unwrap();
    }
}
