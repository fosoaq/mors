//! Native mods the player put in the instance's `horizon-native-mods/` as `.hmod` files, and the
//! build that makes them part of the game beside Mors.
//!
//! Horizon's own "build what is turned on" reads that folder but would leave Mors out of the
//! build (Mors is not a file there). So the launcher builds a folder instead: Mors' source, as
//! the installed build holds it, and each `.hmod` unpacked beside it. No `horizon-mods.txt`
//! switch is needed: a mod in the build is in the game.

use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// What a `.hmod` says of itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    /// It carries Rust source (`[native]`): else it is a content or WebAssembly mod, which goes
    /// in `horizon-mods/` and needs no build.
    pub native: bool,
}

/// An id the build may use as a folder name.
fn plain(id: &str) -> bool {
    crate::mods::plain_id(id) && !id.starts_with('.')
}

/// Reads a `.hmod`'s `horizon-mod.toml`, running none of its code.
pub fn read(file: &Path) -> Result<Package, String> {
    let f = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("not a .hmod: {e}"))?;
    let mut text = String::new();
    zip.by_name("horizon-mod.toml")
        .map_err(|_| "it has no horizon-mod.toml".to_string())?
        .take(1 << 22)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let v: toml::Table = text.parse().map_err(|e| format!("horizon-mod.toml did not read: {e}"))?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
    let id = get("id");
    if !plain(&id) {
        return Err("its id is not one the launcher builds".into());
    }
    Ok(Package { name: get("name"), version: get("version"), native: v.contains_key("native"), id })
}

/// Unpacks `file` into `out`, refusing any path that leaves it.
fn unpack(file: &Path, out: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { return Err("it holds a path outside itself".into()) };
        let to = out.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut w = fs::File::create(&to).map_err(|e| e.to_string())?;
        std::io::copy(&mut (&mut entry).take(1 << 29), &mut w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Stage `out`: Mors' source from `mors_src`, then each native `.hmod` of `hmods`. Returns what was
/// left out and why (a content mod, a second Mors, a file that did not read).
pub fn stage(hmods: &Path, mors_src: &Path, out: &Path) -> Result<Vec<String>, String> {
    let _ = fs::remove_dir_all(out);
    copy_dir(mors_src, &out.join("mors")).map_err(|e| format!("Mors' source did not copy: {e}"))?;
    let mut left = Vec::new();
    let mut files: Vec<PathBuf> = fs::read_dir(hmods)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "hmod"))
        .collect();
    files.sort();
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match read(&file) {
            Err(why) => left.push(format!("{name}: {why}")),
            Ok(p) if p.id == "mors" => left.push(format!("{name}: Mors comes with the game, not from this folder")),
            Ok(p) if !p.native => left.push(format!("{name}: not a native mod; put it in horizon-mods/")),
            Ok(p) => {
                if out.join(&p.id).exists() {
                    left.push(format!("{name}: another file has the id {}", p.id));
                    continue;
                }
                unpack(&file, &out.join(&p.id)).map_err(|e| format!("{name}: {e}"))?;
            }
        }
    }
    Ok(left)
}

/// The version folder Mors' instance plays now (Horizon's own `instances.json`).
pub fn playing(launcher: &Path, instance: &str) -> Option<String> {
    let v: Value = serde_json::from_slice(&fs::read(launcher.join("instances.json")).ok()?).ok()?;
    let name = v.get("instances")?.get(instance)?.get("version")?.as_str()?.to_owned();
    (!name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')).then_some(name)
}

/// The ids of the mods the build `version` holds (its `native-mods.json`).
pub fn built_ids(versions: &Path, version: &str) -> Vec<String> {
    let Ok(text) = fs::read_to_string(versions.join(version).join("native-mods.json")) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    v.get("mods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn hmod(path: &Path, toml: &str) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("horizon-mod.toml", o).unwrap();
        z.write_all(toml.as_bytes()).unwrap();
        z.start_file("src/lib.rs", o).unwrap();
        z.write_all(b"// x").unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn a_native_hmod_is_staged_beside_mors_and_others_are_left_out() {
        let dir = std::env::temp_dir().join(format!("mors-stage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (mods, src, out) = (dir.join("mods"), dir.join("src"), dir.join("out"));
        fs::create_dir_all(&mods).unwrap();
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("horizon-mod.toml"), "id = \"mors\"").unwrap();
        hmod(&mods.join("a.hmod"), "id = \"skins_3d\"\nname = \"3D\"\nversion = \"2\"\n[native]\ngame = \"26.3\"\n");
        hmod(&mods.join("b.hmod"), "id = \"pack\"\n");
        hmod(&mods.join("c.hmod"), "id = \"mors\"\n[native]\n");
        fs::write(mods.join("d.hmod"), "not a zip").unwrap();
        let left = stage(&mods, &src, &out).unwrap();
        assert!(out.join("mors/horizon-mod.toml").is_file());
        assert!(out.join("skins_3d/src/lib.rs").is_file());
        assert!(!out.join("pack").exists());
        assert_eq!(left.len(), 3, "{left:?}");
        assert_eq!(read(&mods.join("a.hmod")).unwrap().id, "skins_3d");
        let _ = fs::remove_dir_all(&dir);
    }
}
