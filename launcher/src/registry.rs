//! Horizon's own mod registry, read from its mirror while the original is down.
//!
//! The registry is a repository of entries (`mods/<id>.toml`: what a project is, who made it,
//! where its source is, each version's file and SHA-256), published by Horizon as `index.json`
//! on the GitHub Pages of horizon-rust, whose GitHub organisation is flagged: the index and the
//! files (release assets there) answer 404 for everyone, playhorizon.dev/mods included. The
//! entries live on in the mirror rdbtCVS/horizon-mods. So the catalogue reads the entries from the
//! mirror, and an install takes the file from its author's own GitHub: a native mod through Horizon's
//! program (`mods add-github`, which builds it from its source), a pack or data pack from the
//! author's release whose file the entry names, checked against the entry's SHA-256.

use crate::github;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub const MIRROR: &str = "rdbtCVS/horizon-mods";
const RAW: &str = "https://raw.githubusercontent.com/rdbtCVS/horizon-mods/main";
/// How long the read entries are used before they are read again.
const FRESH: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Version {
    pub version: String,
    #[serde(default)]
    pub published: String,
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub changelog: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub versions: Vec<Version>,
}

impl Entry {
    pub fn icon_url(&self) -> Option<String> {
        (!self.icon.is_empty() && !self.icon.contains("..")).then(|| format!("{RAW}/{}", self.icon))
    }

    /// The newest version made for Horizon's game.
    pub fn latest(&self) -> Option<&Version> {
        self.versions.iter().filter(|v| v.game.is_empty() || v.game == crate::content::GAME).max_by(|a, b| a.published.cmp(&b.published))
    }

    pub fn native(&self) -> bool {
        self.kind == "native-mod"
    }

    /// The author's GitHub repository (`OWNER/REPO`), from the source address.
    pub fn repo(&self) -> Option<String> {
        let rest = self.source.strip_prefix("https://github.com/")?;
        let mut parts = rest.split('/');
        let (owner, repo) = (parts.next()?, parts.next()?);
        let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        (ok(owner) && ok(repo)).then(|| format!("{owner}/{repo}"))
    }

    /// Whether the launcher can install it now (the original files are gone): a native mod with
    /// its source on GitHub, or a file in its author's GitHub releases.
    pub fn installable(&self) -> bool {
        self.repo().is_some() && (self.native() || self.latest().is_some_and(|v| !v.file.is_empty()))
    }
}

#[derive(Serialize, Deserialize)]
struct Cached {
    at: u64,
    entries: Vec<Entry>,
}

/// Every entry, from the cache when it is fresh, else from the mirror (`progress(done, all)`).
pub fn entries(home: &Path, token: Option<&str>, progress: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    let file = home.join("horizon-registry.json");
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let cached: Option<Cached> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(c) = &cached {
        if now.saturating_sub(c.at) < FRESH.as_secs() && !c.entries.is_empty() {
            return Ok(c.entries.clone());
        }
    }
    match fetch(token, progress) {
        Ok(entries) => {
            let _ = fs::write(&file, serde_json::to_vec(&Cached { at: now, entries: entries.clone() }).unwrap_or_default());
            Ok(entries)
        }
        // Offline: the last list read, however old.
        Err(e) => cached.map(|c| c.entries).filter(|e| !e.is_empty()).ok_or(e),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).user_agent("mors-launcher").build()
}

fn fetch(token: Option<&str>, progress: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    #[derive(Deserialize)]
    struct Item {
        name: String,
    }
    let mut req = agent().get(&format!("https://api.github.com/repos/{MIRROR}/contents/mods")).set("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    let list: Vec<Item> = req
        .call()
        .map_err(|_| "Could not reach the mirror of Horizon's registry. Check your internet connection.".to_owned())?
        .into_json()
        .map_err(|e| format!("The registry's list did not read: {e}"))?;
    let names: Vec<String> = list.into_iter().map(|i| i.name).filter(|n| n.ends_with(".toml") && !n.contains('/') && !n.contains("..")).collect();
    let all = names.len();
    let (tx, rx) = std::sync::mpsc::channel();
    let chunks: Vec<Vec<String>> = names.chunks(all.div_ceil(8).max(1)).map(<[String]>::to_vec).collect();
    for chunk in chunks {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let agent = agent();
            for n in chunk {
                let entry = agent
                    .get(&format!("{RAW}/mods/{n}"))
                    .call()
                    .ok()
                    .and_then(|r| r.into_string().ok())
                    .and_then(|text| toml::from_str::<Entry>(&text).ok());
                let _ = tx.send(entry);
            }
        });
    }
    drop(tx);
    let mut out = Vec::new();
    for (done, e) in rx.into_iter().enumerate() {
        if let Some(e) = e {
            out.push(e);
        }
        progress(done + 1, all);
    }
    if out.is_empty() {
        return Err("The mirror of Horizon's registry gave no entries.".into());
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// The entries of the kinds a tab lists, matching `text`.
pub fn search<'a>(all: &'a [Entry], kinds: &[&str], text: &str) -> Vec<&'a Entry> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    all.iter()
        .filter(|e| kinds.contains(&e.kind.as_str()))
        .filter(|e| {
            let hay = format!("{} {} {} {} {}", e.name, e.summary, e.id, e.tags.join(" "), e.categories.join(" ")).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .collect()
}

/// Downloads an entry's file from its author's GitHub release, checked against the entry's SHA-256:
/// where it now is.
pub fn download(entry: &Entry, token: Option<&str>, dir: &Path) -> Result<PathBuf, String> {
    let repo = entry.repo().ok_or("Its source is not on GitHub, so the launcher can't fetch it.")?;
    let v = entry.latest().ok_or("It has no version for this game.")?;
    if v.file.is_empty() || v.file.contains('/') || v.file.contains("..") {
        return Err("Its file's name is not one the launcher takes.".into());
    }
    #[derive(Deserialize)]
    struct Rel {
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
    }
    let mut req = agent().get(&format!("https://api.github.com/repos/{repo}/releases?per_page=50")).set("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    let releases: Vec<Rel> = req.call().map_err(|_| "Its author's GitHub releases could not be read.".to_owned())?.into_json().map_err(|e| e.to_string())?;
    let url = releases
        .iter()
        .flat_map(|r| &r.assets)
        .find(|a| a.name == v.file)
        .map(|a| a.browser_download_url.clone())
        .ok_or("Its author's GitHub releases don't hold its file: the launcher can't install it while Horizon's registry is down.")?;
    let r = agent().get(&url).call().map_err(|_| "The file did not download.".to_owned())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 512 << 20), &mut bytes).map_err(|e| e.to_string())?;
    if !v.sha256.is_empty() && github::hex(&Sha256::digest(&bytes)) != v.sha256.to_lowercase() {
        return Err("The file is not the one the registry checked (its SHA-256 differs): not installed.".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(&v.file);
    fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_reads_from_its_toml() {
        let e: Entry = toml::from_str(
            r#"id = "x"
kind = "native-mod"
name = "X"
source = "https://github.com/Owner/repo/tree/main/native/x"
icon = "icons/x.png"
[[versions]]
version = "0.1.0"
published = "2026-11-20"
game = "26.3"
file = "x-0.1.0.hmod"
sha256 = "ab"
"#,
        )
        .unwrap();
        assert_eq!(e.repo().as_deref(), Some("Owner/repo"));
        assert!(e.installable());
        assert_eq!(e.latest().unwrap().version, "0.1.0");
        assert!(e.icon_url().unwrap().ends_with("/icons/x.png"));
    }
}
