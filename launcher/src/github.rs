//! Mors' releases and repository files on GitHub, read without any token: the API only for the
//! release lists, files through their public download addresses.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

pub const REPO: &str = "fosoaq/mors";
const UA: &str = "mors-launcher";

#[derive(Clone, Debug, Deserialize)]
pub struct Asset {
    #[serde(default)]
    pub id: u64,
    pub name: String,
    pub size: u64,
    /// The public download address (`https://github.com/<repo>/releases/download/<tag>/<name>`),
    /// which answers with a redirect to the file.
    #[serde(default)]
    pub browser_download_url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub assets: Vec<Asset>,
    /// The release's notes (Markdown), as written on GitHub.
    #[serde(default)]
    pub body: Option<String>,
    /// `2026-11-30T00:13:28Z`.
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
}

impl Release {
    /// The bytes of the game package for `platform` (`mors-<version>-<horizon>-<platform>.tar.gz`):
    /// what installing the release downloads.
    pub fn package_size(&self, platform: &str) -> Option<u64> {
        let start = format!("mors-{}-", self.version()?);
        let end = format!("-{platform}.tar.gz");
        self.assets.iter().find(|a| a.name.starts_with(&start) && a.name.ends_with(&end)).map(|a| a.size)
    }

    /// The Mors version a `mors-vX.Y.Z` tag names.
    pub fn version(&self) -> Option<&str> {
        self.tag_name.strip_prefix("mors-v")
    }
}

impl Release {
    pub fn asset(&self, name: &str) -> Result<&Asset, String> {
        self.assets
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| format!("Release {} has no file {name}.", self.tag_name))
    }
}

/// One for the whole run: its connections stay open, so only the first request to a host pays
/// for the handshake.
fn agent() -> ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    // Redirects are followed by hand (`follow_redirect`), one hop to the storage host.
    AGENT
        .get_or_init(|| {
            ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_secs(20))
                .timeout_read(Duration::from_secs(120))
                .build()
        })
        .clone()
}

fn api(agent: &ureq::Agent, url: &str) -> ureq::Request {
    agent
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .set("User-Agent", UA)
}

fn refusal(code: u16) -> String {
    match code {
        403 | 429 => "GitHub asks to wait: too many requests from this network. Try again in a few minutes.".into(),
        404 => format!("Nothing of {REPO} was found: there is no release yet."),
        _ => format!("GitHub answered {code}."),
    }
}

fn call(request: ureq::Request) -> Result<ureq::Response, String> {
    match request.call() {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(code, response)) if (300..400).contains(&code) => Ok(response),
        Err(ureq::Error::Status(code, _)) => Err(refusal(code)),
        Err(e) => Err(format!("No connection to GitHub: {e}")),
    }
}

pub fn latest() -> Result<Release, String> {
    let agent = agent();
    let response = call(api(&agent, &format!("https://api.github.com/repos/{REPO}/releases/latest")))?;
    response
        .into_json()
        .map_err(|e| format!("GitHub's release list did not read: {e}"))
}

/// Mors' releases, newest first (drafts, prereleases and other tags such as `deps` left out).
pub fn releases() -> Result<Vec<Release>, String> {
    let agent = agent();
    let response = call(api(&agent, &format!("https://api.github.com/repos/{REPO}/releases?per_page=50")))?;
    let all: Vec<Release> = response.into_json().map_err(|e| format!("GitHub's release list did not read: {e}"))?;
    let mut list: Vec<Release> = all.into_iter().filter(|r| !r.draft && !r.prerelease && r.version().is_some()).collect();
    list.sort_by_key(|r| std::cmp::Reverse(version_key(r.version().unwrap_or(""))));
    Ok(list)
}

/// The release tagged `tag`, a prerelease too (`releases` lists only the finished ones).
pub fn release_by_tag(tag: &str) -> Result<Release, String> {
    release_by_tag_in(REPO, tag)
}

/// Validates `owner/repo`.
pub fn plain_repo(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else { return false };
    let ok = |s: &str| !s.is_empty() && !s.contains('/') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    ok(owner) && ok(name)
}

/// The release tagged `tag` in `repo` (`owner/name`).
pub fn release_by_tag_in(repo: &str, tag: &str) -> Result<Release, String> {
    if !plain_repo(repo) || tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
        return Err(format!("There is no release {tag}."));
    }
    let agent = agent();
    let url = format!("https://api.github.com/repos/{repo}/releases/tags/{tag}");
    let response = call(api(&agent, &url)).map_err(|_| format!("There is no release {tag} in {repo}."))?;
    response.into_json().map_err(|e| format!("GitHub's release did not read: {e}"))
}

/// `0.13.1` → (0, 13, 1), for ordering versions as numbers.
pub fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// A file of the repository's main branch (`profiles/index.json`, `mods/index.json`), at most 1 MB.
pub fn raw(path: &str) -> Result<Vec<u8>, String> {
    if path.is_empty() || path.starts_with('/') || path.contains("..") {
        return Err(format!("Bad repository path {path:?}."));
    }
    let url = format!("https://raw.githubusercontent.com/{REPO}/main/{path}");
    match agent().get(&url).set("User-Agent", UA).call() {
        Ok(response) => {
            let mut bytes = Vec::new();
            response.into_reader().take(1 << 20).read_to_end(&mut bytes).map_err(|e| format!("{path}: {e}"))?;
            Ok(bytes)
        }
        Err(ureq::Error::Status(code, _)) => Err(refusal(code)),
        Err(e) => Err(format!("No connection to GitHub: {e}")),
    }
}

/// The asset's file, through its public download address (no API call, so no rate limit).
fn open(asset: &Asset) -> Result<ureq::Response, String> {
    if !asset.browser_download_url.starts_with("https://github.com/") {
        return Err(format!("{} has no download address on GitHub.", asset.name));
    }
    let agent = agent();
    let first = call(agent.get(&asset.browser_download_url).set("User-Agent", UA))?;
    follow_redirect(&agent, first)
}

fn follow_redirect(agent: &ureq::Agent, first: ureq::Response) -> Result<ureq::Response, String> {
    if !(300..400).contains(&first.status()) {
        return Ok(first);
    }
    let location = first
        .header("Location")
        .ok_or("GitHub's download redirect named no address.")?
        .to_owned();
    match agent.get(&location).set("User-Agent", UA).call() {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(code, _)) => Err(format!("The download answered {code}.")),
        Err(e) => Err(format!("The download broke off: {e}")),
    }
}

/// A small asset, whole, in memory.
pub fn fetch(asset: &Asset) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open(asset)?
        .into_reader()
        .take(16 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", asset.name))?;
    Ok(bytes)
}

/// Downloads `asset` to `dest` and returns its SHA-256 (hex). `progress(done, total)`.
pub fn download(asset: &Asset, dest: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<String, String> {
    stream_to_file(open(asset)?, &asset.name, asset.size, dest, progress)
}

/// Downloads a public GitHub release URL (following one redirect without sending any token) to `dest`.
pub fn download_public(
    url: &str,
    name: &str,
    expected_size: u64,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    let agent = agent();
    let first = call(agent.get(url).set("User-Agent", UA))?;
    let response = follow_redirect(&agent, first)?;
    stream_to_file(response, name, expected_size, dest, progress)
}

fn stream_to_file(
    response: ureq::Response,
    name: &str,
    total_size: u64,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let partial = dest.with_extension("partial");
    let mut out = fs::File::create(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    let mut reader = response.into_reader();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("The download of {name} broke off: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress(done, total_size);
    }
    out.sync_all().map_err(|e| e.to_string())?;
    drop(out);
    fs::rename(&partial, dest).map_err(|e| e.to_string())?;
    Ok(hex(&hasher.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 (hex) of a file on disk.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

#[cfg(test)]
mod version_tests {
    #[test]
    fn versions_order_as_numbers() {
        assert!(super::version_key("0.13.1") > super::version_key("0.9.0"));
        assert!(super::version_key("0.10.0") > super::version_key("0.9.9"));
    }
}
