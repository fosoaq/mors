//! Optional first-party native mods maintained by Mors' team (`mods/index.json`, signed with
//! Mors' minisign release key).
//!
//! Unlike core built-in mods (`mors` and `baritone`, which compile into every Mors game build),
//! optional first-party mods such as `emi` and `horizonmatica` are never forced onto players:
//! they appear pinned at the top of Discover → Mods, install into `horizon-native-mods/` on
//! request, and automatically download newer signed `.hmod` releases in the background ONLY for
//! players who currently have them installed.

use crate::{cli::Cli, github, home::Home, manifest, mods, native};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

const EMBEDDED_INDEX: &str = include_str!("../../mods/index.json");
const EMBEDDED_EMI_ICON: &[u8] = include_bytes!("../../mods/icons/emi.png");
const EMBEDDED_HORIZONMATICA_ICON: &[u8] = include_bytes!("../../mods/icons/horizonmatica.png");

/// Marker written once after clearing pre-0.17.5 auto-bundled `.hmod` files (`baritone`, `emi`,
/// `horizonmatica`) so players start clean and choose optional mods from Discover.
const MIGRATION_MARKER: &str = ".first-party-mods-v1";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Index {
    pub mods: Vec<Entry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Origin repository for this mod (`fosoaq/emi-horizon`, kept for provenance and GitHub fallback).
    pub repo: String,
    /// Release tag on `repo` holding `file` (`v0.4.0`).
    pub tag: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// A release of `fosoaq/mors` that also holds the file, for a mod whose own repository has no release yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_release: Option<String>,
    #[serde(default)]
    pub published: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub changelog: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub credits: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub issues: String,
    /// Path inside `fosoaq/mors` (`mods/icons/emi.png`).
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub icon_sha256: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub horizon: String,
}

impl Entry {
    /// Checks that every field used as a path, URL segment or checksum is well-formed.
    pub fn valid(&self) -> bool {
        mods::plain_id(&self.id)
            && !native::is_core(&self.id)
            && mods::plain_hmod(&self.file)
            && github::plain_repo(&self.repo)
            && !self.tag.is_empty()
            && self.tag.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
            && self.size > 0
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// Whether this entry matches Discover's search words and optional category filter.
    pub fn matches(&self, query: &str, category: Option<&str>) -> bool {
        if let Some(cat) = category.filter(|c| !c.is_empty()) {
            if !self.categories.iter().any(|c| c.eq_ignore_ascii_case(cat)) {
                return false;
            }
        }
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return true;
        }
        let hay = format!(
            "{} {} {} {} {} mors",
            self.id,
            self.name,
            self.summary,
            self.description,
            self.categories.join(" ")
        )
        .to_lowercase();
        words.iter().all(|w| hay.contains(w))
    }
}

fn cache_file(home: &Home) -> PathBuf {
    home.root.join("mors-mods.json")
}

fn icons_dir(home: &Home) -> PathBuf {
    home.root.join("mors-mod-icons")
}

/// Seeds the compiled-in icons onto disk so Discover shows them offline on the first frame.
pub fn seed_embedded_icons(home: &Home) {
    let dir = icons_dir(home);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (id, bytes) in [("emi", EMBEDDED_EMI_ICON), ("horizonmatica", EMBEDDED_HORIZONMATICA_ICON)] {
        let sha = github::hex(&Sha256::digest(bytes));
        let path = dir.join(format!("{id}-{}.png", &sha[..12]));
        if !path.is_file() {
            let _ = fs::write(path, bytes);
        }
    }
}

/// `file:...` icon URL for `entry`, when its verified PNG is cached on disk.
pub fn icon_url(home: &Home, entry: &Entry) -> Option<String> {
    seed_embedded_icons(home);
    if entry.icon_sha256.len() >= 12 {
        let path = icons_dir(home).join(format!("{}-{}.png", entry.id, &entry.icon_sha256[..12]));
        if path.is_file() {
            return Some(format!("file:{}", path.display()));
        }
    }
    None
}

/// The compiled-in baseline list.
pub fn embedded() -> Index {
    let mut idx: Index = serde_json::from_str(EMBEDDED_INDEX).unwrap_or_default();
    idx.mods.retain(Entry::valid);
    idx
}

/// The last verified index saved on disk, or the compiled-in baseline before the first check.
pub fn cached(home: &Home) -> Index {
    seed_embedded_icons(home);
    fs::read(cache_file(home))
        .ok()
        .and_then(|b| serde_json::from_slice::<Index>(&b).ok())
        .map(|mut idx| {
            idx.mods.retain(Entry::valid);
            idx
        })
        .filter(|idx| !idx.mods.is_empty())
        .unwrap_or_else(embedded)
}

/// Parses and verifies a signed `mods/index.json` payload.
pub fn verify_index(bytes: &[u8], signature: &str, key: &str) -> Result<Index, String> {
    manifest::signed(bytes, signature, key)?;
    let index: Index = serde_json::from_slice(bytes).map_err(|e| format!("The mods index did not read: {e}"))?;
    for entry in &index.mods {
        if !entry.valid() {
            return Err(format!("The mods index has an invalid entry for {:?}.", entry.id));
        }
    }
    Ok(index)
}

/// Fetches and verifies `mods/index.json` (+ icons) from GitHub and caches them locally.
pub fn refresh(home: &Home) -> Result<Index, String> {
    let bytes = github::raw("mods/index.json")?;
    let sig_bytes = github::raw("mods/index.json.minisig")?;
    let sig = String::from_utf8(sig_bytes).map_err(|_| "The mods index signature is not text.".to_string())?;
    let index = verify_index(&bytes, &sig, manifest::PUBLIC_KEY)?;
    seed_embedded_icons(home);
    let dir = icons_dir(home);
    let _ = fs::create_dir_all(&dir);
    for entry in &index.mods {
        if !entry.icon.is_empty() && entry.icon_sha256.len() == 64 {
            let dest = dir.join(format!("{}-{}.png", entry.id, &entry.icon_sha256[..12]));
            if !dest.is_file() {
                if let Ok(png) = github::raw(&entry.icon) {
                    if png.starts_with(&[0x89, b'P', b'N', b'G'])
                        && github::hex(&Sha256::digest(&png)).eq_ignore_ascii_case(&entry.icon_sha256)
                    {
                        let _ = fs::write(dest, png);
                    }
                }
            }
        }
    }
    let _ = fs::write(cache_file(home), &bytes);
    Ok(index)
}

/// Removes any loose `mors` or `baritone` `.hmod` from `horizon-native-mods/`: both ship compiled
/// into Mors' own game build.
pub fn clean_core_hmods(cli: &Cli) {
    let folder = cli.native_home();
    for e in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !mods::plain_hmod(&name) {
            continue;
        }
        if native::read(&e.path()).is_ok_and(|p| native::is_core(&p.id)) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// One-time reset for pre-0.17.5 installs where `baritone`, `emi` and `horizonmatica` were pushed
/// into `horizon-native-mods/` automatically: clears them once so players install only the optional
/// mods they actually want from Discover. Never touches files installed afterwards.
pub fn migrate_once(home: &Home, cli: &Cli) {
    clean_core_hmods(cli);
    let marker = home.root.join(MIGRATION_MARKER);
    if marker.is_file() {
        return;
    }
    let folder = cli.native_home();
    if folder.is_dir() {
        for e in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !mods::plain_hmod(&name) {
                continue;
            }
            if let Ok(p) = native::read(&e.path()) {
                if matches!(p.id.as_str(), "baritone" | "emi" | "horizonmatica") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }
    let instance_home = cli.instance_home();
    if instance_home.is_dir() {
        for id in ["emi", "horizonmatica"] {
            let _ = mods::clear_switch(&instance_home, id);
        }
        // Keep `mod.baritone:false` if the player explicitly switched Baritone off; drop a redundant `:true`.
        if !mods::disabled_ids(&instance_home).contains("baritone") {
            let _ = mods::clear_switch(&instance_home, "baritone");
        }
    }
    let _ = fs::remove_file(home.root.join("bundled-mods.json"));
    let _ = fs::create_dir_all(&home.root);
    let _ = fs::write(marker, "1\n");
}

/// Downloads `entry`'s `.hmod` from its GitHub repository's release (or the transitional
/// fallback release on Mors' own repository). Verifies the size and SHA-256 against the signed
/// index before returning the file.
pub fn download(home: &Home, entry: &Entry, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, String> {
    if !entry.valid() {
        return Err("This mod entry is not valid.".into());
    }
    let dir = home.downloads().join("mods");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&entry.file);
    let _ = fs::remove_file(&dest);

    let public_url = format!("https://github.com/{}/releases/download/{}/{}", entry.repo, entry.tag, entry.file);
    let got = github::download_public(&public_url, &entry.file, entry.size, &dest, progress).or_else(|first_err| {
        // Transitional fallback release on `fosoaq/mors` for older entries.
        let Some(fallback_tag) = entry.fallback_release.as_deref() else {
            return Err(first_err);
        };
        let rel = github::release_by_tag_in(github::REPO, fallback_tag)?;
        let asset = rel.asset(&entry.file)?;
        if asset.size != entry.size {
            return Err(format!("{} on {fallback_tag} is not the size the signed index names.", entry.file));
        }
        github::download(asset, &dest, progress)
    })?;

    let actual_size = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if actual_size != entry.size || !got.eq_ignore_ascii_case(&entry.sha256) {
        let _ = fs::remove_file(&dest);
        return Err(format!("{} does not match Mors' signed mods index: refused.", entry.file));
    }
    Ok(dest)
}

/// Highest installed `.hmod` version per mod id in `folder`.
pub fn installed_versions(folder: &Path) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = HashMap::new();
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !mods::plain_hmod(&name) {
            continue;
        }
        if let Ok(p) = native::read(&e.path()) {
            if p.native && !native::is_core(&p.id) {
                let replace =
                    map.get(&p.id).is_none_or(|have| native::newer(&p.version, have) == std::cmp::Ordering::Greater);
                if replace {
                    map.insert(p.id, p.version);
                }
            }
        }
    }
    map
}

/// Whether a ready build holds `entry`: the same version, built from the same file.
pub fn covered(ready: &[manifest::PrebuiltBuild], entry: &Entry) -> bool {
    ready.iter().any(|b| {
        b.mods
            .iter()
            .any(|m| m.id == entry.id && m.version == entry.version && m.sha256.eq_ignore_ascii_case(&entry.sha256))
    })
}

/// Whether the player may have `entry` now. The installed Mors release lists its ready builds (`ready`, not empty:
/// releases before 0.29.0 list none): a version is the player's only once one of them holds it, so a mod is never
/// seen, downloaded or switched on before it is built. Until then the player keeps the version they have.
pub fn offered(ready: &[manifest::PrebuiltBuild], entry: &Entry) -> bool {
    ready.is_empty() || covered(ready, entry)
}

/// The ready builds of the installed release as of now: the list its record holds, and when the feed names a mod
/// that list does not hold, the release's signed manifest, read again (a mod that came out after Mors did gets its
/// ready build added to the manifest later; the record keeps the new list).
pub fn ready_now(home: &Home, index: &Index) -> Vec<manifest::PrebuiltBuild> {
    let Some(client) = home.load().client else { return Vec::new() };
    if client.ready.is_empty() || index.mods.iter().all(|e| covered(&client.ready, e)) {
        return client.ready;
    }
    let (tx, _rx) = async_channel::unbounded();
    match crate::flow::chosen(home, &tx, Some(&client.release)) {
        Ok((_, m)) if m.build == client.build => {
            crate::flow::note_ready(home, &client.release, &m);
            m.prebuilt
        }
        _ => client.ready,
    }
}

/// Refreshes the signed first-party mods index and auto-downloads newer `.hmod` versions in the
/// background ONLY for first-party mods the player currently has installed in `horizon-native-mods/`,
/// and only those a ready build of the installed Mors already holds ([`offered`]).
/// Returns the refreshed index and the display names (`"EMI 0.4.1"`) of any updated mods.
pub fn sync_installed(home: &Home, cli: Option<&Cli>) -> Result<(Index, Vec<String>), String> {
    if let Some(cli) = cli {
        migrate_once(home, cli);
    }
    let index = match refresh(home) {
        Ok(idx) => idx,
        // Before `mods/index.json` is pushed to `main`, fall back cleanly to the cached/embedded index.
        Err(_) => cached(home),
    };
    let Some(cli) = cli else {
        return Ok((index, Vec::new()));
    };
    let have = installed_versions(&cli.native_home());
    let ready = ready_now(home, &index);
    let mut updated = Vec::new();
    for entry in &index.mods {
        let Some(current) = have.get(&entry.id) else {
            continue;
        };
        if native::newer(&entry.version, current) != std::cmp::Ordering::Greater || !offered(&ready, entry) {
            continue;
        }
        let file = download(home, entry, &mut |_, _| {})?;
        let res = mods::add_native(cli, &file);
        let _ = fs::remove_file(&file);
        res?;
        updated.push(format!("{} {}", entry.name, entry.version));
    }
    Ok((index, updated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_hmod(path: &Path, id: &str, version: &str) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        z.start_file("horizon-mod.toml", zip::write::SimpleFileOptions::default()).unwrap();
        write!(z, "id = \"{id}\"\nname = \"{id}\"\nversion = \"{version}\"\n[native]\n").unwrap();
        z.finish().unwrap();
    }

    fn built_with(id: &str, version: &str, sha256: &str) -> manifest::PrebuiltBuild {
        manifest::PrebuiltBuild {
            mods: vec![manifest::PrebuiltMod { id: id.into(), version: version.into(), sha256: sha256.into() }],
            archive: manifest::FileRef { file: "a.tar.gz".into(), size: 1, sha256: "cd".into() },
        }
    }

    #[test]
    fn a_version_is_the_players_only_once_a_ready_build_holds_that_file() {
        let entry = Entry { id: "emi".into(), version: "0.7.0".into(), sha256: "AB".into(), ..Entry::default() };
        // No list (an older release): everything is offered, as before.
        assert!(offered(&[], &entry));
        // The build of the release holds the older one only: not offered yet.
        assert!(!offered(&[built_with("emi", "0.6.0", "ab")], &entry));
        // The same version from another file is another mod.
        assert!(!offered(&[built_with("emi", "0.7.0", "ef")], &entry));
        assert!(offered(&[built_with("emi", "0.7.0", "ab")], &entry));
        assert!(!offered(&[built_with("horizonmatica", "0.7.0", "ab")], &entry));
    }

    #[test]
    fn embedded_index_is_signed_by_mors_release_key_and_tampering_is_refused() {
        let bytes = EMBEDDED_INDEX.as_bytes();
        let sig = include_str!("../../mods/index.json.minisig");
        let verified = verify_index(bytes, sig, manifest::PUBLIC_KEY).unwrap();
        // EMI and Horizonmatica lead the feed; mods added after them do not break this.
        assert!(verified.mods.len() >= 2);
        let mut tampered = bytes.to_vec();
        tampered[20] ^= 1;
        assert!(verify_index(&tampered, sig, manifest::PUBLIC_KEY).is_err());
    }

    #[test]
    fn embedded_index_entries_are_valid_and_searchable() {
        let idx = embedded();
        assert!(idx.mods.len() >= 2);
        assert!(idx.mods.iter().all(Entry::valid));
        assert!(idx.mods[0].matches("", None));
        assert!(idx.mods[0].matches("recipe", None));
        assert!(!idx.mods[0].matches("litematic", None));
        assert!(idx.mods[1].matches("litematic", Some("building")));
        assert!(!idx.mods[1].matches("litematic", Some("magic")));
    }

    #[test]
    fn migration_runs_once_and_preserves_later_user_installs() {
        let dir = std::env::temp_dir().join(format!("mors-fp-mig-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let home = Home::at(&dir);
        let cli = Cli::new("horizon".into(), &home);
        let native_dir = cli.native_home();
        fs::create_dir_all(&native_dir).unwrap();
        fs::write(home.root.join("bundled-mods.json"), "{}").unwrap();
        write_hmod(&native_dir.join("baritone-0.3.1.hmod"), "baritone", "0.3.1");
        write_hmod(&native_dir.join("emi-0.1.1.hmod"), "emi", "0.1.1");
        write_hmod(&native_dir.join("horizonmatica-0.7.3.hmod"), "horizonmatica", "0.7.3");
        write_hmod(&native_dir.join("custom-1.0.0.hmod"), "custom_mod", "1.0.0");
        mods::set_switch(&cli, "baritone", false).unwrap();
        mods::set_switch(&cli, "emi", true).unwrap();

        migrate_once(&home, &cli);

        assert!(!native_dir.join("baritone-0.3.1.hmod").exists());
        assert!(!native_dir.join("emi-0.1.1.hmod").exists());
        assert!(!native_dir.join("horizonmatica-0.7.3.hmod").exists());
        assert!(native_dir.join("custom-1.0.0.hmod").is_file(), "player's own mod stays");
        assert!(!home.root.join("bundled-mods.json").exists());
        // Player's explicit `baritone: off` choice is preserved.
        assert!(mods::disabled_ids(&cli.instance_home()).contains("baritone"));

        // After the one-time reset, if the player installs EMI from Discover, later runs keep it!
        write_hmod(&native_dir.join("emi-0.4.0.hmod"), "emi", "0.4.0");
        migrate_once(&home, &cli);
        assert!(native_dir.join("emi-0.4.0.hmod").is_file());
        assert_eq!(installed_versions(&native_dir).get("emi").map(String::as_str), Some("0.4.0"));

        let _ = fs::remove_dir_all(&dir);
    }
}
