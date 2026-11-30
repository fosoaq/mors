//! The launcher updates itself from the same signed manifest as Mors: a newer `launcher` there is
//! downloaded in the background, its checksum checked against the signed one, unpacked beside the
//! launcher's data, and put in place of the running one when the player restarts it.

use crate::{archive, github, home::{remove_inside, Home}, manifest::LauncherRef};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// This launcher's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether `other` is newer than this launcher.
pub fn newer(other: &str) -> bool {
    github::version_key(other) > github::version_key(VERSION)
}

/// What runs now: the app bundle on macOS (`…/Mors.app`), else the program itself.
pub fn installed_at() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(bundle_of(&exe).unwrap_or(exe))
}

/// `…/Mors.app/Contents/MacOS/mors-launcher` → `…/Mors.app`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS" && contents.file_name()? == "Contents" && app.extension()? == "app")
        .then(|| app.to_path_buf())
}

/// Downloads and unpacks the launcher `r` names (once): where its app or program now waits.
pub fn stage(home: &Home, token: &str, release: &github::Release, r: &LauncherRef) -> Result<PathBuf, String> {
    let dir = home.root.join("launcher-update").join(&r.version);
    let ready = dir.join(&r.program);
    if dir.join(".ready").is_file() && ready.exists() {
        return Ok(ready);
    }
    let asset = release.asset(&r.archive.file)?;
    if asset.size != r.archive.size {
        return Err(format!("{} on GitHub is not the size the manifest names.", r.archive.file));
    }
    fs::create_dir_all(home.downloads()).map_err(|e| e.to_string())?;
    let file = home.downloads().join(&r.archive.file);
    let sha = github::download(token, asset, &file, &mut |_, _| {})?;
    if sha != r.archive.sha256 {
        let _ = fs::remove_file(&file);
        return Err("The new launcher does not match the signed manifest: not installed.".into());
    }
    remove_inside(&home.root, &dir).map_err(|e| e.to_string())?;
    archive::unpack(&file, &dir)?;
    let _ = fs::remove_file(&file);
    if !ready.exists() {
        return Err(format!("{} is not in the launcher's archive.", r.program));
    }
    fs::write(dir.join(".ready"), &r.version).map_err(|e| e.to_string())?;
    Ok(ready)
}

/// Puts the staged launcher in place of the running one and starts it. The caller quits next.
pub fn restart_into(staged: &Path) -> Result<(), String> {
    let current = installed_at().ok_or("Where the launcher runs from is unknown.")?;
    let old = current.with_extension(match current.extension() {
        Some(e) => format!("{}.old", e.to_string_lossy()),
        None => "old".into(),
    });
    let _ = remove_any(&old);
    // A running program may be renamed (Windows too); the new one goes where it was.
    fs::rename(&current, &old).map_err(|e| format!("The launcher could not move itself aside: {e}"))?;
    if let Err(e) = copy_all(staged, &current) {
        let _ = remove_any(&current);
        let _ = fs::rename(&old, &current);
        return Err(format!("The new launcher did not go in: {e}"));
    }
    start(&current)
}

/// Starts the launcher again (after its data folder moved), the caller quits.
pub fn relaunch() -> Result<(), String> {
    start(&installed_at().ok_or("Where the launcher runs from is unknown.")?)
}

/// Removes what a finished update left (`Mors.app.old`), on the next start.
pub fn clean_up(home: &Home) {
    if let Some(current) = installed_at() {
        let old = current.with_extension(match current.extension() {
            Some(e) => format!("{}.old", e.to_string_lossy()),
            None => "old".into(),
        });
        let _ = remove_any(&old);
    }
    let done = home.root.join("launcher-update");
    if let Ok(entries) = fs::read_dir(&done) {
        for e in entries.flatten() {
            let v = e.file_name().to_string_lossy().into_owned();
            if !newer(&v) {
                let _ = remove_inside(&home.root, &e.path());
            }
        }
    }
}

fn start(current: &Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") && current.extension().is_some_and(|e| e == "app") {
        let mut c = Command::new("open");
        c.arg("-n").arg(current);
        c
    } else {
        Command::new(current)
    };
    command.spawn().map(drop).map_err(|e| format!("The new launcher did not start: {e}"))
}

fn remove_any(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Copies a file or a folder (an .app) with its links and permissions.
pub fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(fs::read_link(from)?, to);
        #[cfg(not(unix))]
        return fs::copy(from, to).map(drop);
    }
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to)?;
        fs::set_permissions(to, meta.permissions())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_of_a_mac_program() {
        assert_eq!(
            bundle_of(Path::new("/Users/a/Applications/Mors.app/Contents/MacOS/mors-launcher")),
            Some(PathBuf::from("/Users/a/Applications/Mors.app"))
        );
        assert_eq!(bundle_of(Path::new("/opt/mors/mors-launcher")), None);
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        assert!(newer("99.0.0"));
        assert!(!newer(VERSION));
        assert!(!newer("0.0.1"));
    }

    #[test]
    fn a_folder_copies_whole() {
        let dir = std::env::temp_dir().join(format!("mors-copy-{}", std::process::id()));
        let from = dir.join("A.app/Contents/MacOS");
        fs::create_dir_all(&from).unwrap();
        fs::write(from.join("x"), b"hi").unwrap();
        copy_all(&dir.join("A.app"), &dir.join("B.app")).unwrap();
        assert_eq!(fs::read(dir.join("B.app/Contents/MacOS/x")).unwrap(), b"hi");
        fs::remove_dir_all(dir).unwrap();
    }
}
