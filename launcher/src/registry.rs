//! Horizon's own mod registry.
//!
//! The registry is a repository of reviewed entries, horizon-rust/horizon-mods on GitHub (`mods/<id>.toml`),
//! published as one `index.json`: what each project is, who made it, every version's file (a release of that
//! repository) with its SHA-256, and what was taken down. The catalogue reads the index; an install takes the
//! file from the registry's release and checks it against the entry's SHA-256.

use crate::github;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const INDEX: &str = "https://horizon-rust.github.io/horizon-mods/index.json";
/// Where every file of the registry is: a release of its repository.
const FILES: &str = "https://github.com/horizon-rust/horizon-mods/releases/download/";
const RAW: &str = "https://raw.githubusercontent.com/horizon-rust/horizon-mods/main";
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
    /// Where the latest version's file is downloaded from.
    #[serde(default)]
    pub download: String,
}

impl Entry {
    pub fn icon_url(&self) -> Option<String> {
        self.icon.starts_with("https://").then(|| self.icon.clone())
    }

    /// The newest version made for `game` (of two from one day, the first: the registry's rule).
    pub fn latest_for(&self, game: &str) -> Option<&Version> {
        self.versions
            .iter()
            .rev()
            .filter(|v| v.game.is_empty() || v.game == game)
            .max_by(|a, b| a.published.cmp(&b.published))
    }

    /// The newest version made for the default game version.
    pub fn latest(&self) -> Option<&Version> {
        self.latest_for(crate::content::DEFAULT_GAME)
    }

    pub fn native(&self) -> bool {
        self.kind == "native-mod"
    }

    /// The download URL for `game`, checked against the registry's release naming rule.
    pub fn download_url_for(&self, game: &str) -> Option<String> {
        let v = self.latest_for(game)?;
        (v.sha256.len() == 64).then(|| file_url(&self.id, &v.version, &v.file)).flatten()
    }

    /// Whether the registry gives a file and its checksum for `game`.
    pub fn installable_for(&self, game: &str) -> bool {
        self.download_url_for(game).is_some()
    }

    /// Whether the registry gives a file and its checksum for any Minecraft version.
    pub fn has_any_installable(&self) -> bool {
        self.versions.iter().any(|v| v.sha256.len() == 64 && file_url(&self.id, &v.version, &v.file).is_some())
    }

    /// Whether the registry gives a file and its checksum for the default game.
    pub fn installable(&self) -> bool {
        self.installable_for(crate::content::DEFAULT_GAME)
    }
}

/// Where the registry keeps a version's file: the release `<id>-<version>` of its repository. Made from
/// plain names, so no address the index gives is ever followed.
fn file_url(id: &str, version: &str, file: &str) -> Option<String> {
    let plain = |s: &str| {
        !s.is_empty()
            && !s.starts_with('.')
            && !s.contains("..")
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.+-".contains(c))
    };
    (plain(id) && plain(version) && plain(file)).then(|| format!("{FILES}{id}-{version}/{file}"))
}

#[derive(Serialize, Deserialize)]
struct Cached {
    at: u64,
    entries: Vec<Entry>,
}

/// The entries read last time, however old, and whether they are still fresh (read within the
/// hour): the catalogue shows them at once and reads the index again behind them when stale.
pub fn cached(home: &Path) -> Option<(Vec<Entry>, bool)> {
    let c: Cached = serde_json::from_slice(&fs::read(home.join("horizon-registry.json")).ok()?).ok()?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // A list an older launcher kept names no file in the registry's releases: read it anew.
    c.entries.iter().any(Entry::has_any_installable).then(|| (c.entries, now.saturating_sub(c.at) < FRESH.as_secs()))
}

/// Reads the registry's index and keeps its entries.
pub fn refresh(home: &Path) -> Result<Vec<Entry>, String> {
    let entries = read()?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let _ = fs::write(
        home.join("horizon-registry.json"),
        serde_json::to_vec(&Cached { at: now, entries: entries.clone() }).unwrap_or_default(),
    );
    Ok(entries)
}

fn read() -> Result<Vec<Entry>, String> {
    let index = agent()?
        .get(INDEX)
        .call()
        .map_err(|_| "Could not reach Horizon's registry. Check your internet connection.".to_owned())?
        .into_reader();
    parse(std::io::Read::take(index, 64 << 20))
}

/// The index's projects as entries, without what the registry took down.
fn parse(index: impl std::io::Read) -> Result<Vec<Entry>, String> {
    #[derive(Deserialize)]
    struct Index {
        projects: Vec<serde_json::Value>,
        #[serde(default)]
        revoked: Vec<Revoked>,
    }
    /// A project (no `sha256`), or one file of it.
    #[derive(Deserialize)]
    struct Revoked {
        id: String,
        #[serde(default)]
        sha256: String,
    }
    #[derive(Deserialize)]
    struct Project {
        #[serde(flatten)]
        entry: Entry,
        #[serde(rename = "versions", default)]
        releases: Vec<Release>,
    }
    #[derive(Deserialize)]
    struct Release {
        version: String,
        #[serde(default)]
        published: String,
        #[serde(default)]
        game: String,
        #[serde(default)]
        changelog: String,
        file: File,
    }
    #[derive(Deserialize)]
    struct File {
        name: String,
        sha256: String,
    }
    let index: Index = serde_json::from_reader(std::io::BufReader::new(index))
        .map_err(|e| format!("The registry's list did not read: {e}"))?;
    let gone = |id: &str, sha: &str| {
        index.revoked.iter().any(|r| r.id == id && (r.sha256.is_empty() || r.sha256.eq_ignore_ascii_case(sha)))
    };
    let mut out = Vec::new();
    // One project that does not read (a field of a later schema) leaves the others.
    for p in index.projects.into_iter().filter_map(|v| serde_json::from_value::<Project>(v).ok()) {
        let Project { mut entry, releases } = p;
        for r in releases {
            if gone(&entry.id, &r.file.sha256) || file_url(&entry.id, &r.version, &r.file.name).is_none() {
                continue;
            }
            entry.versions.push(Version {
                version: r.version,
                published: r.published,
                game: r.game,
                changelog: r.changelog,
                file: r.file.name,
                sha256: r.file.sha256,
            });
        }
        entry.download = entry.latest().and_then(|v| file_url(&entry.id, &v.version, &v.file)).unwrap_or_default();
        if crate::mods::plain_id(&entry.id) && entry.has_any_installable() {
            out.push(entry);
        }
    }
    if out.is_empty() {
        return Err("Horizon's registry gave no entries.".into());
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}

fn agent() -> Result<ureq::Agent, String> {
    crate::net::agent(ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).user_agent("mors-launcher"))
}

/// The entries of the kinds a tab lists, compatible with `game`, matching `text`.
pub fn search<'a>(all: &'a [Entry], kinds: &[&str], text: &str, game: &str) -> Vec<&'a Entry> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    all.iter()
        .filter(|e| kinds.contains(&e.kind.as_str()) && e.installable_for(game))
        .filter(|e| {
            let hay = format!("{} {} {} {} {}", e.name, e.summary, e.id, e.tags.join(" "), e.categories.join(" "))
                .to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .collect()
}

/// Whether `reviewed` names the same file with the same SHA-256 as the newest version of `index` for `game`.
fn agrees(index: &Entry, reviewed: &Entry, game: &str) -> bool {
    if index.id != reviewed.id {
        return false;
    }
    let (Some(a), Some(b)) = (
        index.latest_for(game),
        reviewed
            .versions
            .iter()
            .find(|v| v.version == index.latest_for(game).map(|m| m.version.clone()).unwrap_or_default()),
    ) else {
        return false;
    };
    a.sha256.len() == 64 && a.file == b.file && a.sha256.eq_ignore_ascii_case(&b.sha256)
}

/// A native mod runs with full access, so its checksum must also be in the entry as reviewed and merged
/// (`mods/<id>.toml` on the registry's main branch). That catches an index published wrong, not a
/// takeover of the registry itself: index, files and entries are all Horizon's, and it is trusted here.
pub fn verify_native(entry: &Entry, game: &str) -> Result<(), String> {
    if !crate::mods::plain_id(&entry.id) {
        return Err("Its id is not one the launcher takes.".into());
    }
    let text = agent()?
        .get(&format!("{RAW}/mods/{}.toml", entry.id))
        .call()
        .map_err(|_| "A native mod is installed only when the registry's own entry confirms its checksum, and that entry could not be read. Try again later.".to_owned())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let registry: Entry = toml::from_str(&text).map_err(|_| "The registry's entry for it did not read.".to_owned())?;
    if agrees(entry, &registry, game) {
        Ok(())
    } else {
        Err("The registry's entry does not confirm this file's checksum, so it is not installed.".into())
    }
}

/// Downloads an entry's file for `game` from the registry's release, checked against the entry's SHA-256: where it now is.
pub fn download(entry: &Entry, game: &str, dir: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, String> {
    let v = entry.latest_for(game).ok_or("It has no version for this game.")?;
    if v.file.is_empty()
        || v.file.contains('/')
        || v.file.contains('\\')
        || v.file.contains("..")
        || v.file.starts_with('.')
    {
        return Err("Its file's name is not one the launcher takes.".into());
    }
    // The checksum is what makes the file the one the registry reviewed.
    if v.sha256.len() != 64 {
        return Err("The registry gives no checksum for its file, so the launcher won't install it.".into());
    }
    let url = entry.download_url_for(game).ok_or("The registry gives no file for it.")?;
    // The list on the page may be old: what was taken down since is not installed.
    if !read()?.iter().any(|now| agrees(entry, now, game)) {
        return Err("Horizon's registry no longer offers this version. Open Discover again for the current one.".into());
    }
    let slow = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .user_agent("mors-launcher");
    let r = crate::net::agent(slow)?.get(&url).call().map_err(|_| "The file did not download.".to_owned())?;
    let total: u64 = r.header("Content-Length").and_then(|l| l.parse().ok()).unwrap_or(0);
    let mut reader = std::io::Read::take(r.into_reader(), 512 << 20);
    let mut bytes = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        let n = std::io::Read::read(&mut reader, &mut chunk)
            .map_err(|_| "The download broke off. Try again.".to_owned())?;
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

    const INDEX_TEXT: &str = r#"{"schema":1,"projects":[
        {"id":"x","kind":"native-mod","name":"X","summary":"s","authors":["a"],"icon":"https://horizon-rust.github.io/horizon-mods/icons/x.png?v=1",
         "source":"https://github.com/a/x","downloads":5,"versions":[
            {"version":"0.2.1","published":"2026-11-23","game":"26.3","api":"n","file":{"name":"x.hmod","size":1,"sha256":"SHA2","url":"u"}},
            {"version":"0.2.0","published":"2026-11-23","game":"26.3","api":"n","file":{"name":"x.hmod","size":1,"sha256":"SHA1","url":"u"}}]},
        {"id":"gone","kind":"mod","name":"Gone","versions":[{"version":"1","game":"26.3","file":{"name":"g.hmod","sha256":"SHA1"}}]},
        {"id":"elsewhere","kind":"mod","name":"E","versions":[{"version":"1","game":"26.3","file":{"name":"../../e.hmod","sha256":"SHA1"}}]},
        {"id":"odd","versions":7}],
        "revoked":[{"id":"gone","reason":"r"}]}"#;

    fn index(revoke: &str) -> String {
        INDEX_TEXT
            .replace("SHA1", &"1".repeat(64))
            .replace("SHA2", &"2".repeat(64))
            .replace("\"revoked\":[", &format!("\"revoked\":[{revoke}"))
    }

    #[test]
    fn the_index_reads_into_entries_without_what_was_taken_down() {
        let all = parse(index("").as_bytes()).unwrap();
        assert_eq!(all.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["x"]);
        assert!(
            all[0].native()
                && all[0].installable_for("26.3")
                && !all[0].installable_for("26.4.1")
                && all[0].icon_url().is_some()
        );
        // Two versions of one day: the first is the newest.
        assert_eq!(all[0].latest_for("26.3").unwrap().version, "0.2.1");
        assert_eq!(all[0].download_url_for("26.3").as_deref(), Some(format!("{FILES}x-0.2.1/x.hmod").as_str()));
        // One revoked file leaves the version before it.
        let all = parse(index(&format!(r#"{{"id":"x","sha256":"{}"}},"#, "2".repeat(64))).as_bytes()).unwrap();
        assert_eq!(all[0].latest_for("26.3").unwrap().version, "0.2.0");
        assert!(all[0].download_url_for("26.3").unwrap().ends_with("x-0.2.0/x.hmod"));
        assert!(parse("nothing".as_bytes()).is_err());
        for (id, version, file) in [
            ("a/b", "1", "f"),
            ("a", "1%2f", "f"),
            ("a", "1", "..\\f"),
            ("a", "", "f"),
            ("a", "1", ".f"),
            ("a@b", "1", "f"),
        ] {
            assert_eq!(file_url(id, version, file), None);
        }
    }

    #[test]
    fn a_native_file_needs_the_registry_to_agree() {
        let v = |file: &str, sha: &str| Version {
            version: "1".into(),
            file: file.into(),
            sha256: sha.into(),
            ..Version::default()
        };
        let sha = "a".repeat(64);
        let mirror =
            Entry { id: "x".into(), download: "u".into(), versions: vec![v("x-1.hmod", &sha)], ..Entry::default() };
        let same = Entry { id: "x".into(), versions: vec![v("x-1.hmod", &sha.to_uppercase())], ..Entry::default() };
        let other = Entry { id: "x".into(), versions: vec![v("x-1.hmod", &"b".repeat(64))], ..Entry::default() };
        let renamed = Entry { id: "x".into(), versions: vec![v("y-1.hmod", &sha)], ..Entry::default() };
        let none = Entry { id: "x".into(), ..Entry::default() };
        assert!(agrees(&mirror, &same, "26.4.1"));
        assert!(
            !agrees(&mirror, &other, "26.4.1")
                && !agrees(&mirror, &renamed, "26.4.1")
                && !agrees(&mirror, &none, "26.4.1")
        );
    }

    /// Needs the network: the published index, and its native entries against the reviewed ones.
    #[test]
    #[ignore]
    fn live_registry() {
        let home = std::env::temp_dir().join(format!("mors-registry-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let all = refresh(&home).unwrap();
        assert!(all.len() > 100, "{}", all.len());
        assert!(cached(&home).is_some_and(|(kept, fresh)| fresh && kept.len() == all.len()));
        let game = crate::content::DEFAULT_GAME;
        let natives: Vec<&Entry> = all.iter().filter(|e| e.native() && e.installable_for(game)).take(12).collect();
        let ok = natives.iter().filter(|e| verify_native(e, game).is_ok()).count();
        println!("{} entries; {ok} of {} native ones agree", all.len(), natives.len());
        assert!(ok * 2 >= natives.len());
        let file = download(natives[0], game, &home, &mut |_, _| ()).unwrap();
        assert!(file.is_file());
        let _ = fs::remove_dir_all(&home);
    }
}
