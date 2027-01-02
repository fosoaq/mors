//! Mors' releases and repository files on GitHub, read without any token: the API only for the
//! release lists, files through their public download addresses.

use crate::{home::Home, net};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

pub const REPO: &str = "fosoaq/mors";
const UA: &str = "mors-launcher";

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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

    /// The Minecraft version this release targets (`"26.4.1"`, `"26.3"`…): read from the hidden
    /// `<!-- mors-game: X -->` note marker when present, else inferred from the Mors version.
    pub fn game_version(&self) -> String {
        if let Some(body) = self.body.as_deref() {
            if let Some((_, rest)) = body.split_once("<!-- mors-game:") {
                if let Some((ver, _)) = rest.split_once("-->") {
                    let ver = ver.trim();
                    if !ver.is_empty() && ver.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
                        return ver.to_owned();
                    }
                }
            }
        }
        crate::manifest::infer_game(self.version().unwrap_or_default()).to_owned()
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
fn agent() -> Result<ureq::Agent, String> {
    static AGENT: net::Kept = net::Kept::new();
    // Redirects are followed by hand (`follow_redirect`), one hop to the storage host.
    AGENT.agent(|| {
        ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(20))
            .timeout_read(Duration::from_secs(120))
    })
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
    answer_of(request.call())
}

fn answer_of(answer: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, String> {
    match answer {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(code, response)) if (300..400).contains(&code) => Ok(response),
        Err(ureq::Error::Status(code, _)) => Err(refusal(code)),
        Err(e) => Err(format!("No connection to GitHub: {e}")),
    }
}

/// The address of a release's file.
pub fn asset_url(tag: &str, name: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/{tag}/{name}")
}

/// The newest release's tag, from where GitHub's `releases/latest` address for its file `name`
/// leads: one small answer, outside the API and its limit of requests.
pub fn latest_tag(name: &str) -> Result<String, String> {
    let url = format!("https://github.com/{REPO}/releases/latest/download/{name}");
    let response = call(agent()?.get(&url).set("User-Agent", UA))?;
    response
        .header("Location")
        .and_then(tag_in)
        .ok_or_else(|| format!("Nothing of {REPO} was found: there is no release yet."))
}

/// The newest release's file `name` and the release's tag, read from the way GitHub leads to it.
pub fn fetch_latest(name: &str) -> Result<(String, Vec<u8>), String> {
    let agent = agent()?;
    let first =
        call(agent.get(&format!("https://github.com/{REPO}/releases/latest/download/{name}")).set("User-Agent", UA))?;
    let tag = first
        .header("Location")
        .and_then(tag_in)
        .ok_or_else(|| format!("Nothing of {REPO} was found: there is no release yet."))?;
    let mut bytes = Vec::new();
    follow_redirect(&agent, first, 0)?
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    Ok((tag, bytes))
}

/// `…/releases/download/<tag>/<file>` → the tag.
fn tag_in(location: &str) -> Option<String> {
    let tag = location.split_once(&format!("/{REPO}/releases/download/"))?.1.split('/').next()?;
    (!tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))).then(|| tag.to_owned())
}

/// A small file of the release tagged `tag`, whole, in memory.
pub fn fetch_named(tag: &str, name: &str) -> Result<Vec<u8>, String> {
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
        return Err(format!("There is no release {tag}."));
    }
    let agent = agent()?;
    let first = match agent.get(&asset_url(tag, name)).set("User-Agent", UA).call() {
        Err(ureq::Error::Status(404, _)) => return Err(format!("Release {tag} has no file {name}.")),
        answer => answer_of(answer)?,
    };
    let mut bytes = Vec::new();
    follow_redirect(&agent, first, 0)?
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    Ok(bytes)
}

/// The release list as GitHub last gave it, with its mark (ETag): the same list is not sent again.
#[derive(Serialize, Deserialize)]
struct KeptList {
    etag: String,
    list: Vec<Release>,
}

fn kept_list(home: &Home) -> Option<KeptList> {
    serde_json::from_slice(&fs::read(home.root.join("releases.json")).ok()?).ok()
}

/// The releases and their notes as last read, for the window's start and for no network.
pub fn kept_releases(home: &Home) -> Vec<Release> {
    kept_list(home).map(|k| k.list).unwrap_or_default()
}

/// Mors' releases, newest first (drafts, prereleases and other tags such as `deps` left out).
pub fn releases(home: &Home) -> Result<Vec<Release>, String> {
    let agent = agent()?;
    let kept = kept_list(home);
    let mut request = api(&agent, &format!("https://api.github.com/repos/{REPO}/releases?per_page=50"));
    if let Some(k) = &kept {
        request = request.set("If-None-Match", &k.etag);
    }
    let response = call(request)?;
    if response.status() == 304 {
        return Ok(kept.map(|k| k.list).unwrap_or_default());
    }
    let etag = response.header("ETag").map(str::to_owned);
    let all: Vec<Release> = response.into_json().map_err(|e| format!("GitHub's release list did not read: {e}"))?;
    let mut list: Vec<Release> =
        all.into_iter().filter(|r| !r.draft && !r.prerelease && r.version().is_some()).collect();
    list.sort_by_key(|r| std::cmp::Reverse(version_key(r.version().unwrap_or(""))));
    if let Some(etag) = etag {
        let keep = KeptList { etag, list };
        if let Ok(text) = serde_json::to_vec(&keep) {
            let partial = home.root.join("releases.partial");
            let _ = fs::write(&partial, text).and_then(|()| fs::rename(&partial, home.root.join("releases.json")));
        }
        return Ok(keep.list);
    }
    Ok(list)
}

/// Validates `owner/repo`.
pub fn plain_repo(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else { return false };
    let ok = |s: &str| {
        !s.is_empty()
            && !s.contains('/')
            && !s.contains("..")
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    ok(owner) && ok(name)
}

/// The release tagged `tag` in `repo` (`owner/name`).
pub fn release_by_tag_in(repo: &str, tag: &str) -> Result<Release, String> {
    if !plain_repo(repo) || tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
        return Err(format!("There is no release {tag}."));
    }
    let agent = agent()?;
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
    match agent()?.get(&url).set("User-Agent", UA).call() {
        Ok(response) => {
            let mut bytes = Vec::new();
            response.into_reader().take(1 << 20).read_to_end(&mut bytes).map_err(|e| format!("{path}: {e}"))?;
            Ok(bytes)
        }
        Err(ureq::Error::Status(code, _)) => Err(refusal(code)),
        Err(e) => Err(format!("No connection to GitHub: {e}")),
    }
}

/// The asset's file from byte `from` on, through its public download address (no API call, so no
/// rate limit).
fn open(asset: &Asset, from: u64) -> Result<ureq::Response, String> {
    if !asset.browser_download_url.starts_with("https://github.com/") {
        return Err(format!("{} has no download address on GitHub.", asset.name));
    }
    open_url(&asset.browser_download_url, from)
}

fn open_url(url: &str, from: u64) -> Result<ureq::Response, String> {
    let agent = agent()?;
    let first = call(agent.get(url).set("User-Agent", UA))?;
    follow_redirect(&agent, first, from)
}

fn follow_redirect(agent: &ureq::Agent, first: ureq::Response, from: u64) -> Result<ureq::Response, String> {
    let mut response = first;
    for _ in 0..3 {
        if !(300..400).contains(&response.status()) {
            break;
        }
        let location = response.header("Location").ok_or("GitHub's download redirect named no address.")?.to_owned();
        let mut request = agent.get(&location).set("User-Agent", UA);
        if from > 0 {
            request = request.set("Range", &format!("bytes={from}-")).set("Accept-Encoding", "identity");
        }
        response = match request.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(code, _)) => return Err(format!("The download answered {code}.")),
            Err(e) => return Err(format!("The download broke off: {e}")),
        };
    }
    Ok(response)
}

/// Downloads `asset` to `dest` and returns its SHA-256 (hex). `progress(done, total)`. What an
/// earlier try brought is kept: the download goes on from there.
pub fn download(asset: &Asset, dest: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<String, String> {
    to_file(&|from| open(asset, from), &asset.name, asset.size, dest, progress)
}

/// Downloads a public GitHub release URL (following one redirect without sending any token) to `dest`.
pub fn download_public(
    url: &str,
    name: &str,
    expected_size: u64,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    to_file(&|from| open_url(url, from), name, expected_size, dest, progress)
}

/// Where a download that broke off waits for its rest.
pub fn partial_of(dest: &Path) -> std::path::PathBuf {
    dest.with_extension("partial")
}

fn to_file(
    open: &dyn Fn(u64) -> Result<ureq::Response, String>,
    name: &str,
    total_size: u64,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Down already (the launcher closed while it was being unpacked).
    if fs::metadata(dest).is_ok_and(|m| m.is_file() && m.len() == total_size) {
        progress(total_size, total_size);
        return sha256_file(dest);
    }
    let partial = partial_of(dest);
    let have = fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
    let from = if have < total_size { have } else { 0 };
    let response = open(from)?;
    // Only the rest, when the server gives just that; else from the start.
    let goes_on = from > 0 && response.status() == 206;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let mut out = if goes_on {
        let mut kept = fs::File::open(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
        loop {
            let n = kept.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            done += n as u64;
        }
        fs::OpenOptions::new().append(true).open(&partial)
    } else {
        fs::File::create(&partial)
    }
    .map_err(|e| format!("{}: {e}", partial.display()))?;
    let mut reader = response.into_reader();
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("The download of {name} broke off: {e}"))?;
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
    if done < total_size {
        return Err(format!("The download of {name} broke off: {done} of {total_size} bytes came."));
    }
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
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn versions_order_as_numbers() {
        assert!(version_key("0.13.1") > version_key("0.9.0"));
        assert!(version_key("0.10.0") > version_key("0.9.9"));
    }

    #[test]
    fn the_newest_tag_is_in_the_address_github_names() {
        let at =
            |tag: &str| tag_in(&format!("https://github.com/{REPO}/releases/download/{tag}/manifest-linux-x64.json"));
        assert_eq!(at("mors-v0.19.7").as_deref(), Some("mors-v0.19.7"));
        assert_eq!(at("a b"), None);
        assert_eq!(tag_in("https://github.com/someone/else/releases/download/v1/x"), None);
    }

    /// A server that sends `body`, or its end when asked for a range; the ranges it was asked for.
    fn server(body: &'static [u8], ranges: bool, answers: usize) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let job = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for _ in 0..answers {
                let (mut s, _) = listener.accept().unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut b = [0u8];
                    s.read_exact(&mut b).unwrap();
                    head.push(b[0]);
                }
                let head = String::from_utf8(head).unwrap().to_lowercase();
                let from = head
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .map(|r| r.trim_end_matches('-').parse::<usize>().unwrap());
                asked.push(format!("{from:?}"));
                let (status, part) = match from {
                    Some(n) if ranges => ("206 Partial Content", &body[n..]),
                    _ => ("200 OK", body),
                };
                write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", part.len()).unwrap();
                s.write_all(part).unwrap();
            }
            asked
        });
        (url, job)
    }

    #[test]
    fn a_broken_download_goes_on_from_where_it_stopped() {
        let dir = std::env::temp_dir().join(format!("mors-resume-{}", std::process::id()));
        for ranges in [true, false] {
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let body = b"the whole archive";
            let dest = dir.join("x.gz");
            fs::write(partial_of(&dest), &body[..6]).unwrap();
            let (url, job) = server(body, ranges, 1);
            let get = |from: u64| {
                let r = ureq::get(&url);
                let r = if from > 0 { r.set("Range", &format!("bytes={from}-")) } else { r };
                r.call().map_err(|e| e.to_string())
            };
            let mut seen = Vec::new();
            let sha = to_file(&get, "x", body.len() as u64, &dest, &mut |d, _| seen.push(d)).unwrap();
            assert_eq!(sha, hex(&Sha256::digest(body)));
            assert_eq!(fs::read(&dest).unwrap(), body);
            assert_eq!(*seen.last().unwrap(), body.len() as u64);
            assert_eq!(job.join().unwrap(), ["Some(6)"]);
            // Whole already: nothing is asked again.
            assert_eq!(to_file(&|_| Err("asked".into()), "x", body.len() as u64, &dest, &mut |_, _| ()).unwrap(), sha);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_short_download_is_no_download() {
        let dir = std::env::temp_dir().join(format!("mors-short-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (url, job) = server(b"half", true, 1);
        let dest = dir.join("x.gz");
        let got = to_file(&|_| ureq::get(&url).call().map_err(|e| e.to_string()), "x", 8, &dest, &mut |_, _| ());
        assert!(got.is_err() && !dest.exists());
        assert_eq!(fs::read(partial_of(&dest)).unwrap(), b"half", "kept for the next try");
        job.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn release_game_version_reads_marker_or_infers_from_version() {
        let make = |tag: &str, body: Option<&str>| Release {
            tag_name: tag.into(),
            assets: Vec::new(),
            body: body.map(str::to_owned),
            published_at: None,
            prerelease: false,
            draft: false,
        };
        assert_eq!(make("mors-v0.36.1", Some("## What's new")).game_version(), "26.3");
        assert_eq!(make("mors-v0.37.0", Some("## What's new\n<!-- mors-game: 26.4.1 -->")).game_version(), "26.4.1");
        assert_eq!(make("mors-v0.40.0", Some("<!-- mors-game: 26.5 -->")).game_version(), "26.5");
    }
}
