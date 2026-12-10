//! Releases of the private repository, read with the player's token: from GitHub, or from GitLab
//! when the token is GitLab's (`glpat-…`, `gldt-…`; see [`crate::gitlab`]). A token only ever goes to
//! its own host.

use crate::gitlab;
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
    /// The API address of the asset (needs the token; answers with a redirect to the file).
    /// GitLab's list carries none: [`gitlab::all_releases`] fills it in.
    #[serde(default)]
    pub url: String,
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
    // Redirects are followed by hand: the token must not go to the storage host they lead to.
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

fn api_opt(agent: &ureq::Agent, token: Option<&str>, url: &str, accept: &str) -> ureq::Request {
    let req = agent
        .get(url)
        .set("Accept", accept)
        .set("X-GitHub-Api-Version", "2022-11-28")
        .set("User-Agent", UA);
    // A GitHub token goes to GitHub only: a GitLab one is never sent here.
    match token.filter(|t| !t.trim().is_empty() && !gitlab::is_token(t)) {
        Some(t) if url.starts_with("https://api.github.com/") => req.set("Authorization", &format!("Bearer {}", t.trim())),
        _ => req,
    }
}

fn api(agent: &ureq::Agent, token: &str, url: &str, accept: &str) -> ureq::Request {
    api_opt(agent, Some(token), url, accept)
}

fn refusal(code: u16) -> String {
    match code {
        401 => "GitHub refused the token: it is wrong or has expired. Enter a new one.".into(),
        403 => "GitHub refused the request: the token lacks access or the rate limit was hit. Try again in a minute.".into(),
        404 => format!("Nothing of {REPO} is visible with this token: it can't read the repository, or there is no release yet."),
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

/// Whether the token reads the repository.
pub fn check(token: &str) -> Result<(), String> {
    if gitlab::is_token(token) {
        return gitlab::check(token);
    }
    let agent = agent();
    call(api(&agent, token, &format!("https://api.github.com/repos/{REPO}"), "application/vnd.github+json")).map(drop)
}

pub fn latest(token: &str) -> Result<Release, String> {
    if gitlab::is_token(token) {
        return releases(token)?.into_iter().next().ok_or_else(|| "There is no Mors release on GitLab yet.".to_owned());
    }
    let agent = agent();
    let response = call(api(
        &agent,
        token,
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        "application/vnd.github+json",
    ))?;
    response
        .into_json()
        .map_err(|e| format!("GitHub's release list did not read: {e}"))
}

/// Mors' releases, newest first (drafts, prereleases and other tags such as `deps` left out).
pub fn releases(token: &str) -> Result<Vec<Release>, String> {
    let all: Vec<Release> = if gitlab::is_token(token) {
        gitlab::all_releases(token)?
    } else {
        let agent = agent();
        let response = call(api(
            &agent,
            token,
            &format!("https://api.github.com/repos/{REPO}/releases?per_page=50"),
            "application/vnd.github+json",
        ))?;
        response.into_json().map_err(|e| format!("GitHub's release list did not read: {e}"))?
    };
    let mut list: Vec<Release> = all.into_iter().filter(|r| !r.draft && !r.prerelease && r.version().is_some()).collect();
    list.sort_by_key(|r| std::cmp::Reverse(version_key(r.version().unwrap_or(""))));
    Ok(list)
}

/// The release tagged `tag`, a prerelease too (`releases` lists only the finished ones).
pub fn release_by_tag(token: &str, tag: &str) -> Result<Release, String> {
    release_by_tag_in(Some(token), REPO, tag)
}

/// Validates `owner/repo`.
pub fn plain_repo(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else { return false };
    let ok = |s: &str| !s.is_empty() && !s.contains('/') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    ok(owner) && ok(name)
}

/// The release tagged `tag` in `repo` (`owner/name`), trying `token` first when given and
/// retrying without it if a fine-grained token cannot read a public repository.
pub fn release_by_tag_in(token: Option<&str>, repo: &str, tag: &str) -> Result<Release, String> {
    if !plain_repo(repo) || tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
        return Err(format!("There is no release {tag}."));
    }
    if let Some(t) = token.filter(|t| gitlab::is_token(t)) {
        if repo == REPO {
            return gitlab::all_releases(t)?
                .into_iter()
                .find(|r| r.tag_name == tag)
                .ok_or_else(|| format!("There is no release {tag} on GitLab."));
        }
        // Another repository: GitHub's public one, asked without the GitLab token.
        return release_by_tag_in(None, repo, tag);
    }
    let agent = agent();
    let url = format!("https://api.github.com/repos/{repo}/releases/tags/{tag}");
    let response = match call(api_opt(&agent, token, &url, "application/vnd.github+json")) {
        Ok(r) => r,
        Err(_) if token.is_some() => call(api_opt(&agent, None, &url, "application/vnd.github+json"))
            .map_err(|_| format!("There is no release {tag} in {repo}."))?,
        Err(_) => return Err(format!("There is no release {tag} in {repo}.")),
    };
    response.into_json().map_err(|e| format!("GitHub's release did not read: {e}"))
}

/// `0.13.1` → (0, 13, 1), for ordering versions as numbers.
pub fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// A file of the repository's main branch (`profiles/index.json`, `mods/index.json`), at most 1 MB.
pub fn raw(token: &str, path: &str) -> Result<Vec<u8>, String> {
    raw_opt(Some(token), path)
}

/// Like [`raw`], falling back to `raw.githubusercontent.com` when no token is present or the token
/// cannot read a public repository.
pub fn raw_opt(token: Option<&str>, path: &str) -> Result<Vec<u8>, String> {
    if path.is_empty() || path.starts_with('/') || path.contains("..") {
        return Err(format!("Bad repository path {path:?}."));
    }
    let agent = agent();
    let read_body = |response: ureq::Response| -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        response.into_reader().take(1 << 20).read_to_end(&mut bytes).map_err(|e| format!("{path}: {e}"))?;
        Ok(bytes)
    };
    let mut gitlab_err = None;
    if let Some(t) = token.filter(|t| gitlab::is_token(t)) {
        match gitlab::raw(t, path) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => gitlab_err = Some(e),
        }
    } else if let Some(t) = token.filter(|t| !t.trim().is_empty()) {
        if let Ok(resp) = call(api(&agent, t, &format!("https://api.github.com/repos/{REPO}/contents/{path}?ref=main"), "application/vnd.github.raw")) {
            return read_body(resp);
        }
    }
    let public_url = format!("https://raw.githubusercontent.com/{REPO}/main/{path}");
    match agent.get(&public_url).set("User-Agent", UA).call() {
        Ok(resp) => read_body(resp),
        Err(_) if gitlab_err.is_some() => Err(gitlab_err.unwrap()),
        Err(ureq::Error::Status(code, _)) => Err(refusal(code)),
        Err(e) => Err(format!("No connection to GitHub: {e}")),
    }
}

fn open_opt(token: Option<&str>, asset: &Asset) -> Result<ureq::Response, String> {
    if gitlab::owns(&asset.url) {
        let t = token.filter(|t| gitlab::is_token(t)).ok_or("A file on GitLab needs a GitLab token.")?;
        return gitlab::open(t, &asset.url);
    }
    let agent = agent();
    let first = match call(api_opt(&agent, token, &asset.url, "application/octet-stream")) {
        Ok(r) => r,
        Err(_) if token.is_some() => call(api_opt(&agent, None, &asset.url, "application/octet-stream"))?,
        Err(e) => return Err(e),
    };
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

fn open(token: &str, asset: &Asset) -> Result<ureq::Response, String> {
    open_opt(Some(token), asset)
}

/// A small asset, whole, in memory.
pub fn fetch(token: &str, asset: &Asset) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open(token, asset)?
        .into_reader()
        .take(16 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", asset.name))?;
    Ok(bytes)
}

/// Downloads `asset` to `dest` and returns its SHA-256 (hex). `progress(done, total)`.
pub fn download(
    token: &str,
    asset: &Asset,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    download_opt(Some(token), asset, dest, progress)
}

pub fn download_opt(
    token: Option<&str>,
    asset: &Asset,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    stream_to_file(open_opt(token, asset)?, &asset.name, asset.size, dest, progress)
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
