//! Builds with first-party native mods in them, made ahead of time.
//!
//! A release's own build holds Mors and Baritone. The release workflow builds the game once more with all the
//! first-party mods (EMI, Horizonmatica) in it and keeps only what differs from the release's own build: the libraries
//! and the rows of `native-mods.json`. The player who turns any of those mods on gets that archive (a few megabytes)
//! and the launcher lays it over a copy of the release's build, instead of fetching the mod tools (hundreds of
//! megabytes) and compiling.
//!
//! The game loads a build by its `native-mods.json`: every library it names must be a real file with the SHA-256 and
//! the identity the row says. This module writes nothing the game does not check itself. A mod the player has not
//! turned on is in the libraries but not in the build's `mods`, and the launcher switches it off in
//! `horizon-mods.txt` (`mod.<id>:false`): the game then dispatches none of its code.

use crate::{
    archive::{self, Folder},
    github::sha256_file,
    manifest::PrebuiltBuild,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

/// The build's record: which libraries the game loads.
const RECORD: &str = "native-mods.json";

/// What is never compared or shipped: Mojang's files prepared on this computer, the developer install's provenance and
/// the launcher's own marks.
const MARKS: &[&str] = &[".local", "developer.json", "developer-source.tar", ".last-used", ".installed"];

/// The archive's `variant.json`.
#[derive(Serialize, Deserialize)]
struct Variant {
    /// The release build's files this build does not have.
    remove: Vec<String>,
    /// The `mods` and `libraries` of the build's `native-mods.json`: laid over the release build's record.
    mods: Value,
    libraries: Value,
}

/// A path inside a build: plain names only.
fn plain(rel: &str) -> bool {
    !rel.is_empty() && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_))) && !rel.contains('\\')
}

/// The regular files under `root`, by their `/`-separated path.
fn files(root: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
            let path = e.path();
            let rel = path.strip_prefix(root).map_err(|e| e.to_string())?;
            if dir == root && MARKS.iter().any(|m| rel == Path::new(m)) {
                continue;
            }
            let kind = e.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                walk(root, &path, out)?;
            } else if kind.is_file() {
                out.insert(rel.to_string_lossy().replace('\\', "/"), path);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

/// Whether two files hold the same bytes.
fn same(a: &Path, b: &Path) -> Result<bool, String> {
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).map_err(|e| format!("{}: {e}", p.display()));
    Ok(size(a)? == size(b)? && sha256_file(a)? == sha256_file(b)?)
}

/// Packs what the build folder `build` has that the release's build folder `stock` has not (the mods' libraries and
/// whatever else the build added or changed), and the rows of its record, into `out`.
pub fn pack(stock: &Path, build: &Path, out: &Path) -> Result<(), String> {
    let record: Value = serde_json::from_slice(
        &fs::read(build.join(RECORD)).map_err(|e| format!("{}: {e}", build.join(RECORD).display()))?,
    )
    .map_err(|e| format!("{RECORD}: {e}"))?;
    let (mods, libraries) = (record["mods"].clone(), record["libraries"].clone());
    if !mods.is_array() || !libraries.is_array() {
        return Err(format!("{RECORD} of the build has no mods or libraries"));
    }
    let (have, had) = (files(build)?, files(stock)?);
    let staging = out.with_extension("staging");
    let _ = fs::remove_dir_all(&staging);
    let put = |rel: &str, from: &Path| -> Result<(), String> {
        let to = staging.join("files").join(rel);
        fs::create_dir_all(to.parent().ok_or("no parent")?).map_err(|e| e.to_string())?;
        fs::copy(from, &to).map(drop).map_err(|e| format!("{}: {e}", from.display()))
    };
    for (rel, path) in &have {
        if rel == RECORD {
            continue;
        }
        if !plain(rel) {
            return Err(format!("{rel} is not a plain path"));
        }
        match had.get(rel) {
            Some(old) if same(old, path)? => {}
            _ => put(rel, path)?,
        }
    }
    let remove: Vec<String> = had.keys().filter(|r| *r != RECORD && !have.contains_key(*r)).cloned().collect();
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let variant = Variant { remove, mods, libraries };
    fs::write(staging.join("variant.json"), serde_json::to_vec(&variant).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let result = archive::pack(out, &[Folder { source: &staging, name: "", skip: &[], replace: &[] }]);
    let _ = fs::remove_dir_all(&staging);
    result
}

/// The folder name of the build made from `archive_sha256`'s archive for the Horizon commit `horizon`, with the mods
/// `keep` turned on (another set of them is another build).
pub fn name(horizon: &str, archive_sha256: &str, keep: &[String]) -> String {
    use sha2::{Digest, Sha256};
    let mut keep: Vec<&str> = keep.iter().map(String::as_str).collect();
    keep.sort_unstable();
    let key = Sha256::digest(format!("{archive_sha256}\n{}", keep.join(",")));
    let key: String = key.iter().take(6).map(|b| format!("{b:02x}")).collect();
    format!("native-{}-{key}", &horizon[..7.min(horizon.len())])
}

/// Makes the build `name` in `versions` from the release's build `stock` and the archive `file`: a copy of `stock`
/// (its files linked, not copied twice) with the archive's files laid over it and the archive's rows in its record.
/// `keep` are the mods turned on: the record's `mods` lists those and the core ones; the archive's other mods stay in
/// the libraries, resting (`resting` names them, for the caller to switch off). A build that is there whole already is
/// left as it is.
pub fn assemble(versions: &Path, stock: &str, file: &Path, name: &str, keep: &[String]) -> Result<(), String> {
    let plain_name = |n: &str| !n.is_empty() && !n.contains(['/', '\\']) && !n.starts_with('.');
    if !plain_name(stock) || !plain_name(name) {
        return Err("The build's name is not one the launcher takes.".into());
    }
    let target = versions.join(name);
    if target.join(".installed").is_file() {
        return Ok(());
    }
    let from = versions.join(stock);
    if !from.join(".installed").is_file() {
        return Err("Mors' own build is not installed.".into());
    }
    let unpacked = versions.join(format!(".{name}.unpacked"));
    let partial = versions.join(format!(".{name}.partial"));
    let result = (|| {
        let _ = fs::remove_dir_all(&unpacked);
        let _ = fs::remove_dir_all(&partial);
        archive::unpack(file, &unpacked)?;
        let variant: Variant = serde_json::from_slice(
            &fs::read(unpacked.join("variant.json"))
                .map_err(|e| format!("The ready build has no variant.json: {e}"))?,
        )
        .map_err(|e| format!("The ready build's variant.json does not read: {e}"))?;
        crate::native::link_tree(&from, &partial)?;
        for rel in &variant.remove {
            if !plain(rel) {
                return Err(format!("The ready build names {rel:?}, which is not a plain path."));
            }
            let _ = fs::remove_file(partial.join(rel));
        }
        let added = files(&unpacked.join("files")).unwrap_or_default();
        for (rel, path) in &added {
            if !plain(rel) {
                return Err(format!("The ready build holds {rel:?}, which is not a plain path."));
            }
            let to = partial.join(rel);
            fs::create_dir_all(to.parent().ok_or("no parent")?).map_err(|e| e.to_string())?;
            // A linked file is the release build's too: never written through.
            let _ = fs::remove_file(&to);
            fs::copy(path, &to).map_err(|e| format!("{rel}: {e}"))?;
        }
        let record_path = partial.join(RECORD);
        let mut record: Value = serde_json::from_slice(&fs::read(&record_path).map_err(|e| format!("{RECORD}: {e}"))?)
            .map_err(|e| format!("{RECORD}: {e}"))?;
        // Every library loads, but only the mods turned on (and the core ones) are the build's mods.
        let rows = variant.mods.as_array().cloned().unwrap_or_default();
        record["mods"] = Value::Array(
            rows.into_iter()
                .filter(|m| {
                    let id = m["id"].as_str().unwrap_or_default();
                    crate::native::is_core(id) || keep.iter().any(|k| k == id)
                })
                .collect(),
        );
        record["libraries"] = variant.libraries.clone();
        let _ = fs::remove_file(&record_path);
        fs::write(&record_path, serde_json::to_vec(&record).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        // What the game checks when it starts, checked here: each library there, whole, as the row says.
        for row in variant.libraries.as_array().into_iter().flatten() {
            let (lib, sha) = (row["file"].as_str().unwrap_or_default(), row["sha256"].as_str().unwrap_or_default());
            if !plain(lib) || lib.contains('/') {
                return Err(format!("The ready build names a library {lib:?}, which is not a plain file name."));
            }
            let path = partial.join(lib);
            if fs::symlink_metadata(&path).map(|m| !m.is_file()).unwrap_or(true) || sha256_file(&path)? != sha {
                return Err(format!("The ready build's {lib} is not the file its record names."));
            }
        }
        fs::write(partial.join(".installed"), "").map_err(|e| e.to_string())?;
        let _ = fs::remove_dir_all(&target);
        fs::rename(&partial, &target).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_dir_all(&unpacked);
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result
}

/// The mods of the build folder `build` that rest: their libraries are loaded, but they are not among its mods. The
/// launcher switches them off in `horizon-mods.txt`, and the game runs none of their code.
pub fn resting(build: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(build.join(RECORD)) else { return Vec::new() };
    let Ok(record) = serde_json::from_slice::<Value>(&bytes) else { return Vec::new() };
    let on: Vec<&str> = record["mods"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).collect();
    record["libraries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["kind"] == "mod")
        .filter_map(|l| l["mod"].as_str())
        .filter(|id| !on.contains(id))
        .map(str::to_owned)
        .collect()
}

/// The ready build that holds all of `wanted` (mod id, the version and the SHA-256 of the `.hmod` the player has), if the
/// release has one. It may hold more: those rest.
pub fn find<'a>(ready: &'a [PrebuiltBuild], wanted: &[(String, String, String)]) -> Option<&'a PrebuiltBuild> {
    ready.iter().find(|b| {
        !wanted.is_empty()
            && wanted.iter().all(|(id, version, sha)| {
                b.mods.iter().any(|m| m.id == *id && m.version == *version && m.sha256.eq_ignore_ascii_case(sha))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{FileRef, PrebuiltMod};
    use sha2::{Digest, Sha256};

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn write(dir: &Path, rel: &str, bytes: &[u8]) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    fn record(libs: &[(&str, &[u8])], mods: &[&str]) -> Vec<u8> {
        let libraries: Vec<Value> = libs
            .iter()
            .map(|(f, b)| serde_json::json!({"file": f, "sha256": hex(b), "kind": "mod", "mod": f.trim_start_matches("lib").trim_end_matches(".dylib"), "identity": "x"}))
            .collect();
        let mods: Vec<Value> = mods.iter().map(|m| serde_json::json!({"id": m, "version": "1"})).collect();
        serde_json::to_vec(
            &serde_json::json!({"base": "nightly-x", "horizon": "abc", "mods": mods, "libraries": libraries}),
        )
        .unwrap()
    }

    /// A release build, and the same build with a mod in it; the ready build laid over the first is the second.
    #[test]
    fn the_archive_holds_only_the_difference_and_assembles_to_the_build() {
        let root = std::env::temp_dir().join(format!("mors-prebuilt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (versions, scratch) = (root.join("versions"), root.join("scratch"));
        let (stock, built) = (versions.join("native-stock"), scratch.join("built"));
        for dir in [&stock, &built] {
            write(dir, "horizon-client", b"program");
            write(dir, "libhorizon_core.dylib", &[7u8; 4000]);
            write(dir, "crates/a/lib.rs", b"source");
            write(dir, ".last-used", b"");
            write(dir, "developer.json", b"{}");
        }
        fs::write(stock.join(".installed"), "").unwrap();
        write(&stock, "libmors.dylib", b"mors, stock");
        write(&stock, "libhorizon_patch.dylib", b"patch, stock");
        write(&stock, "old-only.txt", b"gone in the build");
        fs::write(
            stock.join(RECORD),
            record(&[("libmors.dylib", b"mors, stock"), ("libhorizon_patch.dylib", b"patch, stock")], &["mors"]),
        )
        .unwrap();
        write(&built, "libmors.dylib", b"mors, rebuilt");
        write(&built, "libemi.dylib", b"emi");
        write(&built, "libhorizon_patch.dylib", b"patch, rebuilt");
        write(&built, "horizon-native-mods/emi/horizon-mod.toml", b"id = \"emi\"");
        fs::write(
            built.join(RECORD),
            record(
                &[
                    ("libmors.dylib", b"mors, rebuilt"),
                    ("libemi.dylib", b"emi"),
                    ("libhorizon_patch.dylib", b"patch, rebuilt"),
                ],
                &["mors", "emi"],
            ),
        )
        .unwrap();

        let archive = scratch.join("ready.tar.gz");
        pack(&stock, &built, &archive).unwrap();
        let unpacked = scratch.join("look");
        archive::unpack(&archive, &unpacked).unwrap();
        let held: Vec<String> = files(&unpacked.join("files")).unwrap().into_keys().collect();
        // The program, the shared library and the sources are the release build's already.
        assert_eq!(
            held,
            ["horizon-native-mods/emi/horizon-mod.toml", "libemi.dylib", "libhorizon_patch.dylib", "libmors.dylib"]
        );

        let sha = sha256_file(&archive).unwrap();
        let keep = vec!["emi".to_owned()];
        let name = name("3e35a524c792e74a17615411471887dadf8fbebb", &sha, &keep);
        assert!(name.starts_with("native-3e35a52-") && name.len() == "native-3e35a52-".len() + 12);
        // Another set of mods turned on is another build.
        assert_ne!(name, super::name("3e35a524c792e74a17615411471887dadf8fbebb", &sha, &[]));
        assemble(&versions, "native-stock", &archive, &name, &keep).unwrap();
        let made = versions.join(&name);
        assert!(made.join(".installed").is_file());
        assert_eq!(fs::read(made.join("libemi.dylib")).unwrap(), b"emi");
        assert_eq!(fs::read(made.join("libmors.dylib")).unwrap(), b"mors, rebuilt");
        assert!(!made.join("old-only.txt").exists());
        assert_eq!(fs::read(made.join("horizon-client")).unwrap(), b"program");
        // The release's own build is untouched: no file of it was written through a link.
        assert_eq!(fs::read(stock.join("libmors.dylib")).unwrap(), b"mors, stock");
        assert!(stock.join("old-only.txt").is_file());
        let record: Value = serde_json::from_slice(&fs::read(made.join(RECORD)).unwrap()).unwrap();
        assert_eq!(record["base"], "nightly-x");
        assert_eq!(record["mods"].as_array().unwrap().len(), 2);
        let stock_record: Value = serde_json::from_slice(&fs::read(stock.join(RECORD)).unwrap()).unwrap();
        assert_eq!(stock_record["mods"].as_array().unwrap().len(), 1);
        // Once made, it is left alone.
        fs::write(made.join("marker"), "kept").unwrap();
        assemble(&versions, "native-stock", &archive, &name, &keep).unwrap();
        assert!(made.join("marker").is_file());
        fs::remove_dir_all(&root).unwrap();
    }

    /// A build with two mods, one turned on: both libraries load, one is the build's mod, the other rests.
    #[test]
    fn a_mod_that_is_not_turned_on_stays_in_the_libraries_and_rests() {
        let root = std::env::temp_dir().join(format!("mors-prebuilt-rest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (versions, scratch) = (root.join("versions"), root.join("scratch"));
        let (stock, built) = (versions.join("native-stock"), scratch.join("built"));
        write(&stock, ".installed", b"");
        fs::write(stock.join(RECORD), record(&[("libmors.dylib", b"m")], &["mors"])).unwrap();
        write(&stock, "libmors.dylib", b"m");
        write(&built, "libmors.dylib", b"m2");
        write(&built, "libemi.dylib", b"emi");
        write(&built, "libhm.dylib", b"hm");
        fs::write(
            built.join(RECORD),
            record(
                &[("libmors.dylib", b"m2"), ("libemi.dylib", b"emi"), ("libhm.dylib", b"hm")],
                &["mors", "emi", "hm"],
            ),
        )
        .unwrap();
        let archive = scratch.join("ready.tar.gz");
        pack(&stock, &built, &archive).unwrap();
        assemble(&versions, "native-stock", &archive, "native-x-1", &["emi".to_owned()]).unwrap();
        let made = versions.join("native-x-1");
        let record: Value = serde_json::from_slice(&fs::read(made.join(RECORD)).unwrap()).unwrap();
        let ids: Vec<&str> = record["mods"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["mors", "emi"]);
        assert_eq!(record["libraries"].as_array().unwrap().len(), 3);
        assert_eq!(resting(&made), ["hm"]);
        // With none turned on, both rest; a build that is not there rests nothing.
        assemble(&versions, "native-stock", &archive, "native-x-2", &[]).unwrap();
        let mut both = resting(&versions.join("native-x-2"));
        both.sort();
        assert_eq!(both, ["emi", "hm"]);
        assert!(resting(&versions.join("native-nothing")).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_library_that_is_not_the_one_its_row_names_is_refused_and_leaves_nothing() {
        let root = std::env::temp_dir().join(format!("mors-prebuilt-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (versions, scratch) = (root.join("versions"), root.join("scratch"));
        let (stock, built) = (versions.join("native-stock"), scratch.join("built"));
        write(&stock, ".installed", b"");
        write(&stock, "horizon-client", b"program");
        fs::write(stock.join(RECORD), record(&[], &["mors"])).unwrap();
        write(&built, "horizon-client", b"program");
        write(&built, "libemi.dylib", b"emi");
        // The row names other bytes than the file holds.
        fs::write(built.join(RECORD), record(&[("libemi.dylib", b"another")], &["emi"])).unwrap();
        let archive = scratch.join("ready.tar.gz");
        pack(&stock, &built, &archive).unwrap();
        let error = assemble(&versions, "native-stock", &archive, "native-x-1", &["emi".to_owned()]).unwrap_err();
        assert!(error.contains("libemi.dylib"), "{error}");
        let left: Vec<String> =
            fs::read_dir(&versions).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["native-stock"]);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_ready_build_is_found_only_when_it_holds_every_mod_and_file_wanted() {
        let build = |mods: &[(&str, &str, &str)]| PrebuiltBuild {
            mods: mods
                .iter()
                .map(|(id, v, s)| PrebuiltMod { id: (*id).into(), version: (*v).into(), sha256: (*s).into() })
                .collect(),
            archive: FileRef { file: "a.tar.gz".into(), size: 1, sha256: "0".into() },
        };
        let ready =
            vec![build(&[("emi", "0.6.0", "AA")]), build(&[("emi", "0.6.0", "aa"), ("horizonmatica", "0.9.0", "bb")])];
        let want = |list: &[(&str, &str, &str)]| -> Vec<(String, String, String)> {
            list.iter().map(|(a, b, c)| ((*a).into(), (*b).into(), (*c).into())).collect()
        };
        // One mod of the two, or both, in any order: the build holds them (the other rests).
        assert!(find(&ready, &want(&[("emi", "0.6.0", "AA")])).is_some());
        assert!(find(&ready, &want(&[("horizonmatica", "0.9.0", "bb")])).is_some());
        assert!(find(&ready, &want(&[("horizonmatica", "0.9.0", "bb"), ("emi", "0.6.0", "aa")])).is_some());
        // Another version or file, a mod the build does not hold, or no mod at all: none.
        assert!(find(&ready, &want(&[("emi", "0.6.1", "aa")])).is_none());
        assert!(find(&ready, &want(&[("emi", "0.6.0", "cc")])).is_none());
        assert!(find(&ready, &want(&[("emi", "0.6.0", "aa"), ("other", "1", "dd")])).is_none());
        assert!(find(&ready, &[]).is_none());
    }

    /// By hand, on a release's files: `MORS_READY_VERSIONS` (the versions folder holding the release's build),
    /// `MORS_READY_STOCK` (its name) and `MORS_READY_ARCHIVE` (a ready build's archive). Makes the build there.
    #[test]
    #[ignore]
    fn assemble_a_ready_build_of_a_release() {
        let get = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"));
        let (versions, stock, archive) =
            (get("MORS_READY_VERSIONS"), get("MORS_READY_STOCK"), get("MORS_READY_ARCHIVE"));
        let sha = sha256_file(Path::new(&archive)).unwrap();
        let keep: Vec<String> = std::env::var("MORS_READY_KEEP")
            .unwrap_or_default()
            .split(',')
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect();
        let name = name("3e35a524c792e74a17615411471887dadf8fbebb", &sha, &keep);
        assemble(Path::new(&versions), &stock, Path::new(&archive), &name, &keep).unwrap();
        println!("made {name}");
    }

    #[test]
    fn only_plain_paths_pass() {
        for ok in ["a", "a/b.rs", "libemi.dylib"] {
            assert!(plain(ok), "{ok}");
        }
        for bad in ["", "../a", "/a", "a/../b", "a\\b", "./a"] {
            assert!(!plain(bad), "{bad}");
        }
    }
}
