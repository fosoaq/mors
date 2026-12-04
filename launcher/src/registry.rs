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
/// Horizon's temporary download mirror (announced on their Discord): an `index.html` holding the
/// catalogue and every file under `files/`, each with its SHA-256. It is read first while it
/// stands. Set this to `None` once Horizon's own registry is back: the catalogue then reads the
/// entries from `MIRROR` and files come from their authors, as before.
pub const DL_MIRROR: Option<&str> = Some("https://dl.playhorizon.dev/mods");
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
    /// Where the latest version's file is downloaded from, when the download mirror gave the entry.
    #[serde(default)]
    pub download: String,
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
        if !self.download.is_empty() {
            return self.latest().is_some_and(|v| !v.file.is_empty() && v.sha256.len() == 64);
        }
        self.repo().is_some() && (self.native() || self.latest().is_some_and(|v| !v.file.is_empty() && v.sha256.len() == 64))
    }
}

#[derive(Serialize, Deserialize)]
struct Cached {
    at: u64,
    entries: Vec<Entry>,
}

/// The entries read last time, however old, and whether they are still fresh (read within the
/// hour): the catalogue shows them at once and reads the mirror again behind them when stale.
pub fn cached(home: &Path) -> Option<(Vec<Entry>, bool)> {
    let c: Cached = serde_json::from_slice(&fs::read(home.join("horizon-registry.json")).ok()?).ok()?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    (!c.entries.is_empty()).then(|| (c.entries, now.saturating_sub(c.at) < FRESH.as_secs()))
}

/// Reads every entry from the mirror and keeps them (`progress(done, all)` while it reads).
pub fn refresh(home: &Path, token: Option<&str>, progress: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let from_dl = DL_MIRROR.and_then(|base| fetch_dl(base).ok());
    // One GraphQL request carries all ~300 entries (~4 s); without a token, one request each.
    let entries = match from_dl {
        Some(e) => e,
        None => match token.map(fetch_at_once) {
            Some(Ok(e)) => e,
            _ => fetch(token, progress)?,
        },
    };
    let _ = fs::write(home.join("horizon-registry.json"), serde_json::to_vec(&Cached { at: now, entries: entries.clone() }).unwrap_or_default());
    Ok(entries)
}

/// The download mirror's catalogue: the `ITEMS` array in its `index.html`.
fn fetch_dl(base: &str) -> Result<Vec<Entry>, String> {
    let page = agent()
        .get(&format!("{base}/index.html"))
        .call()
        .map_err(|_| "The download mirror could not be reached.".to_owned())?
        .into_string()
        .map_err(|e| e.to_string())?;
    parse_dl(&page, base)
}

fn parse_dl(page: &str, base: &str) -> Result<Vec<Entry>, String> {
    #[derive(Deserialize)]
    struct Item {
        id: String,
        #[serde(default)]
        kind: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        summary: String,
        #[serde(default)]
        authors: Vec<String>,
        #[serde(default)]
        license: String,
        #[serde(default)]
        categories: Vec<String>,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default)]
        version: String,
        #[serde(default)]
        published: String,
        #[serde(default)]
        game: String,
        #[serde(default)]
        file: String,
        #[serde(default)]
        sha256: String,
    }
    const MARK: &str = "const ITEMS = ";
    let start = page.find(MARK).ok_or("The mirror's page has no catalogue.")? + MARK.len();
    let items: Vec<Item> = serde_json::Deserializer::from_str(&page[start..])
        .into_iter::<Vec<Item>>()
        .next()
        .ok_or("The mirror's catalogue is empty.")?
        .map_err(|e| format!("The mirror's catalogue did not read: {e}"))?;
    let mut out: Vec<Entry> = items
        .into_iter()
        .filter(|i| !i.id.is_empty() && !i.file.is_empty())
        .map(|i| Entry {
            download: format!("{base}/files/{}", i.file),
            versions: vec![Version { version: i.version, published: i.published, game: i.game, file: i.file, sha256: i.sha256, changelog: String::new() }],
            id: i.id,
            kind: i.kind,
            name: i.name,
            summary: i.summary,
            authors: i.authors,
            license: i.license,
            categories: i.categories,
            tags: i.tags,
            ..Entry::default()
        })
        .collect();
    if out.is_empty() {
        return Err("The mirror gave no entries.".into());
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Every entry in one GraphQL request (needs a GitHub token).
fn fetch_at_once(token: &str) -> Result<Vec<Entry>, String> {
    let (owner, name) = MIRROR.split_once('/').unwrap_or_default();
    let query = format!(
        "{{ repository(owner: \"{owner}\", name: \"{name}\") {{ object(expression: \"main:mods\") {{ ... on Tree {{ entries {{ name object {{ ... on Blob {{ text }} }} }} }} }} }} }}"
    );
    let answer: serde_json::Value = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(40))
        .user_agent("mors-launcher")
        .build()
        .post("https://api.github.com/graphql")
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(serde_json::json!({ "query": query }))
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    let mut out: Vec<Entry> = answer["data"]["repository"]["object"]["entries"]
        .as_array()
        .ok_or("no entries")?
        .iter()
        .filter(|e| e["name"].as_str().is_some_and(|n| n.ends_with(".toml")))
        .filter_map(|e| toml::from_str::<Entry>(e["object"]["text"].as_str()?).ok())
        .collect();
    if out.is_empty() {
        return Err("no entries".into());
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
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

/// The address of `file` in its author's GitHub releases.
fn author_file_url(entry: &Entry, file: &str, token: Option<&str>) -> Result<String, String> {
    let repo = entry.repo().ok_or("Its source is not on GitHub, so the launcher can't fetch it.")?;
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
    releases
        .iter()
        .flat_map(|r| &r.assets)
        .find(|a| a.name == file)
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| "Its author's GitHub releases don't hold its file: the launcher can't install it while Horizon's registry is down.".to_owned())
}

/// Whether the registry's own entry names the same file with the same SHA-256 as the download
/// mirror's: two sources that don't share a host, so a file swapped on one is caught by the other.
fn agrees(mirror: &Entry, registry: &Entry) -> bool {
    let (Some(a), Some(b)) = (mirror.latest(), registry.versions.iter().find(|v| v.version == mirror.latest().map(|m| m.version.clone()).unwrap_or_default())) else {
        return false;
    };
    a.sha256.len() == 64 && a.file == b.file && a.sha256.eq_ignore_ascii_case(&b.sha256)
}

/// A native mod runs with full access, so the download mirror's checksum alone is not enough for it:
/// the registry's entry (read from `MIRROR` on GitHub, another host) must give the same one.
pub fn verify_native(entry: &Entry) -> Result<(), String> {
    if entry.download.is_empty() {
        return Ok(());
    }
    if !crate::mods::plain_id(&entry.id) {
        return Err("Its id is not one the launcher takes.".into());
    }
    let text = agent()
        .get(&format!("{RAW}/mods/{}.toml", entry.id))
        .call()
        .map_err(|_| "A native mod is installed only when the registry's own entry confirms its checksum, and that entry could not be read. Try again later.".to_owned())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let registry: Entry = toml::from_str(&text).map_err(|_| "The registry's entry for it did not read.".to_owned())?;
    if agrees(entry, &registry) {
        Ok(())
    } else {
        Err("The registry's entry does not confirm this file's checksum, so it is not installed.".into())
    }
}

/// Downloads an entry's file from the download mirror, else from its author's GitHub release, checked against the entry's SHA-256:
/// where it now is.
pub fn download(entry: &Entry, token: Option<&str>, dir: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, String> {
    let v = entry.latest().ok_or("It has no version for this game.")?;
    if v.file.is_empty() || v.file.contains('/') || v.file.contains('\\') || v.file.contains("..") || v.file.starts_with('.') {
        return Err("Its file's name is not one the launcher takes.".into());
    }
    // The registry's checksum is what makes a file from an author's GitHub the one it reviewed.
    if v.sha256.len() != 64 {
        return Err("The registry gives no checksum for its file, so the launcher won't install it.".into());
    }
    let url = if entry.download.is_empty() { author_file_url(entry, &v.file, token)? } else { entry.download.clone() };
    let r = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .user_agent("mors-launcher")
        .build()
        .get(&url)
        .call()
        .map_err(|_| "The file did not download.".to_owned())?;
    let total: u64 = r.header("Content-Length").and_then(|l| l.parse().ok()).unwrap_or(0);
    let mut reader = std::io::Read::take(r.into_reader(), 512 << 20);
    let mut bytes = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        let n = std::io::Read::read(&mut reader, &mut chunk).map_err(|_| "The download broke off. Try again.".to_owned())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        progress(bytes.len() as u64, total);
    }
    if github::hex(&Sha256::digest(&bytes)) != v.sha256.to_lowercase() {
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

    #[test]
    fn a_native_file_needs_the_registry_to_agree() {
        let v = |file: &str, sha: &str| Version { version: "1".into(), file: file.into(), sha256: sha.into(), ..Version::default() };
        let sha = "a".repeat(64);
        let mirror = Entry { id: "x".into(), download: "u".into(), versions: vec![v("x-1.hmod", &sha)], ..Entry::default() };
        let same = Entry { id: "x".into(), versions: vec![v("x-1.hmod", &sha.to_uppercase())], ..Entry::default() };
        let other = Entry { id: "x".into(), versions: vec![v("x-1.hmod", &"b".repeat(64))], ..Entry::default() };
        let renamed = Entry { id: "x".into(), versions: vec![v("y-1.hmod", &sha)], ..Entry::default() };
        let none = Entry { id: "x".into(), ..Entry::default() };
        assert!(agrees(&mirror, &same));
        assert!(!agrees(&mirror, &other) && !agrees(&mirror, &renamed) && !agrees(&mirror, &none));
    }

    #[test]
    fn the_download_mirrors_page_reads_into_entries() {
        let page = r#"<script>const ITEMS = [{"id":"skins_3d","name":"3D Skins","kind":"native-mod","summary":"s","authors":["a"],"categories":[],"tags":[],"license":"MIT","version":"2.0.1","published":"2026-11-20","game":"26.3","file":"skins_3d-2.0.1.hmod","sha256":"a0248c381a0e5f803aa5f4e85152ed8813a7e049699b066506a569e93db1b695","runtime":"native","size":1}];
let x = 1;</script>"#;
        let e = parse_dl(page, "https://dl.example/mods").unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].download, "https://dl.example/mods/files/skins_3d-2.0.1.hmod");
        assert!(e[0].native() && e[0].installable());
        assert_eq!(e[0].latest().unwrap().version, "2.0.1");
        assert!(parse_dl("nothing", "x").is_err());
    }

    /// Needs the network: `cargo test -- --ignored live_mirror`.
    #[test]
    #[ignore]
    fn live_mirror_reads() {
        let all = fetch_dl(DL_MIRROR.unwrap()).unwrap();
        assert!(all.len() > 100, "{}", all.len());
        assert!(all.iter().all(|e| e.installable()));
    }

    /// Needs the network: the download mirror's native entries against the registry's own.
    #[test]
    #[ignore]
    fn live_native_entries_agree() {
        let all = fetch_dl(DL_MIRROR.unwrap()).unwrap();
        let natives: Vec<&Entry> = all.iter().filter(|e| e.native()).take(12).collect();
        let ok = natives.iter().filter(|e| verify_native(e).is_ok()).count();
        println!("{ok} of {} agree", natives.len());
        assert!(ok * 2 >= natives.len());
    }
}
