//! The run leases Horizon's game asks for before it opens anything in the launcher's data: an empty
//! file in `run-leases/` per folder, named after the folder's identity on the disk. Horizon's
//! launcher program makes them for the games it starts; a game Mors starts itself (a token account)
//! needs Mors to make them, or it stops with "isn't registered by the launcher". A folder made
//! again (an update) has a new identity, so this is done before every start.

use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

/// Registers each of `folders` that lies in the `launcher` data, and every folder above it up to
/// that data. Folders elsewhere, and data with no `run-leases/` (the game then asks for none), are
/// left as they are.
pub fn register(launcher: &Path, folders: &[&Path]) -> io::Result<()> {
    let data = launcher.canonicalize()?;
    let leases = data.join("run-leases");
    if !leases.is_dir() {
        return Ok(());
    }
    make(&leases.join("gate"))?;
    for folder in folders {
        let folder = folder.canonicalize()?;
        for unit in folder.ancestors().take_while(|unit| *unit != data && unit.starts_with(&data)) {
            make(&leases.join(name(unit)?))?;
        }
    }
    Ok(())
}

/// An empty file at `path`; one already there, maybe held by a running game, is left alone.
fn make(path: &Path) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    match fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    }
}

/// The lease file's name, as Horizon computes it: SHA-256 of `volume:file` in decimal.
fn name(folder: &Path) -> io::Result<String> {
    Ok(format!("{:x}", Sha256::digest(identity(folder)?.as_bytes())))
}

#[cfg(unix)]
fn identity(folder: &Path) -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(folder)?;
    Ok(format!("{}:{}", meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn identity(folder: &Path) -> io::Result<String> {
    let handle = winapi_util::Handle::from_path_any(folder)?;
    let info = winapi_util::file::information(&handle)?;
    Ok(format!("{}:{}", info.volume_serial_number(), info.file_index()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_folder_and_those_above_it_are_registered() {
        let root = std::env::temp_dir().join(format!("mors-leases-{}", std::process::id()));
        let data = root.join("launcher");
        let program = data.join("versions/build/Horizon.app/Contents/MacOS");
        let resources = data.join("versions/base/.local/horizon-client/26.3");
        let outside = root.join("game");
        for dir in [&program, &resources, &outside] {
            fs::create_dir_all(dir).unwrap();
        }
        let folders: [&Path; 3] = [&program, &resources, &outside];

        // No registry yet: nothing is made.
        register(&data, &folders).unwrap();
        assert!(!data.join("run-leases").exists());

        fs::create_dir(data.join("run-leases")).unwrap();
        register(&data, &folders).unwrap();
        register(&data, &folders).unwrap();

        let made = |folder: &Path| data.join("run-leases").join(name(folder).unwrap()).is_file();
        let units = [
            "versions",
            "versions/build",
            "versions/build/Horizon.app",
            "versions/build/Horizon.app/Contents",
            "versions/build/Horizon.app/Contents/MacOS",
            "versions/base",
            "versions/base/.local",
            "versions/base/.local/horizon-client",
            "versions/base/.local/horizon-client/26.3",
        ];
        for unit in units {
            assert!(made(&data.join(unit)), "{unit}");
        }
        assert!(!made(&data) && !made(&outside));
        // The units and the gate, nothing else.
        assert_eq!(fs::read_dir(data.join("run-leases")).unwrap().count(), units.len() + 1);

        // A folder made again is another one and is registered anew.
        let base = data.join("versions/base");
        fs::rename(&base, data.join("versions/old")).unwrap();
        fs::create_dir_all(&resources).unwrap();
        assert!(!made(&base));
        register(&data, &folders).unwrap();
        assert!(made(&base));
        fs::remove_dir_all(root).unwrap();
    }
}
