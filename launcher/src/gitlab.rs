//! Mors on GitLab (`gitlab.com/fosoaq/mors`): everything the launcher reads is in the project's
//! generic package registry, the one part of GitLab both token kinds can read:
//! - a personal access token (`glpat-…`, scope `read_api`) of a member of the project;
//! - a deploy token (`gldt-…`, scope `read_package_registry`), one shared by many players.
//!
//! The layout CI writes (`.gitlab-ci.yml`, `publish` job):
//! - `mors-index/main/releases.json`: the release list, newest first, as GitHub would answer it
//!   (tag, notes, date, the files and their sizes);
//! - `mors-index/main/<path with / as __>`: the repository files the launcher reads
//!   (`profiles__index.json`, `mods__index.json.minisig`, `mods__icons__emi.png`);
//! - `mors/<version>/<file>`: each release's files (`mors/0.17.5/manifest-linux-x64.json`).

use crate::github::Release;
use std::{io::Read, time::Duration};

pub const HOST: &str = "https://gitlab.com/";
const API: &str = "https://gitlab.com/api/v4/projects/fosoaq%2Fmors";
const INDEX: &str = "mors-index";
const INDEX_VERSION: &str = "main";
const UA: &str = "mors-launcher";

/// A GitLab token, by its prefix: a personal access token or a deploy token.
pub fn is_token(token: &str) -> bool {
    let t = token.trim();
    t.starts_with("glpat-") || t.starts_with("gldt-")
}

/// Whether `url` is one of this project's, so a GitLab token may go with it.
pub fn owns(url: &str) -> bool {
    url.starts_with(API) && url.as_bytes().get(API.len()) == Some(&b'/')
}

/// The header GitLab reads `token` from: deploy tokens have their own.
pub fn header(token: &str) -> (&'static str, &str) {
    let t = token.trim();
    if t.starts_with("gldt-") {
        ("Deploy-Token", t)
    } else {
        ("PRIVATE-TOKEN", t)
    }
}

/// The address of one file of the package registry. Names are checked by the caller.
pub fn package_url(package: &str, version: &str, file: &str) -> String {
    format!("{API}/packages/generic/{package}/{version}/{file}")
}

/// A repository path as the index package names it (`mods/index.json` → `mods__index.json`).
fn index_name(path: &str) -> String {
    path.replace('/', "__")
}

fn plain(s: &str) -> bool {
    !s.is_empty() && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "-._+".contains(c))
}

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

fn refusal(code: u16) -> String {
    match code {
        401 => "GitLab refused the token: it is wrong or has expired. Enter a new one.".into(),
        403 => "GitLab refused the request: the token can't read fosoaq/mors' packages (a personal token needs read_api, a deploy token read_package_registry).".into(),
        404 => "Nothing of fosoaq/mors is visible with this token: it can't read the project, or nothing is published there yet.".into(),
        429 => "GitLab asks to wait: too many requests. Try again in a minute.".into(),
        _ => format!("GitLab answered {code}."),
    }
}

/// Opens `url` with the token, then follows one redirect to the storage host without it.
pub fn open(token: &str, url: &str) -> Result<ureq::Response, String> {
    if !owns(url) {
        return Err("Not a file of Mors on GitLab.".into());
    }
    let agent = agent();
    let (name, value) = header(token);
    let first = match agent.get(url).set("User-Agent", UA).set(name, value).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) if (300..400).contains(&code) => r,
        Err(ureq::Error::Status(code, _)) => return Err(refusal(code)),
        Err(e) => return Err(format!("No connection to GitLab: {e}")),
    };
    if !(300..400).contains(&first.status()) {
        return Ok(first);
    }
    let location = first.header("Location").ok_or("GitLab's download redirect named no address.")?.to_owned();
    match agent.get(&location).set("User-Agent", UA).call() {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(code, _)) => Err(format!("The download answered {code}.")),
        Err(e) => Err(format!("The download broke off: {e}")),
    }
}

fn small(token: &str, url: &str, what: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open(token, url)?.into_reader().take(16 << 20).read_to_end(&mut bytes).map_err(|e| format!("{what}: {e}"))?;
    Ok(bytes)
}

/// Whether the token reads the project's packages.
pub fn check(token: &str) -> Result<(), String> {
    all_releases(token).map(drop)
}

/// Every release in `releases.json`, prereleases too, each file's address filled in.
pub fn all_releases(token: &str) -> Result<Vec<Release>, String> {
    let bytes = small(token, &package_url(INDEX, INDEX_VERSION, "releases.json"), "releases.json")?;
    let mut list: Vec<Release> =
        serde_json::from_slice(&bytes).map_err(|e| format!("GitLab's release list did not read: {e}"))?;
    list.retain(|r| r.version().is_some_and(plain));
    for r in &mut list {
        let version = r.version().unwrap_or_default().to_owned();
        r.assets.retain(|a| plain(&a.name));
        for a in &mut r.assets {
            a.url = package_url("mors", &version, &a.name);
        }
    }
    Ok(list)
}

/// A repository file, as the index package keeps it, at most 1 MB.
pub fn raw(token: &str, path: &str) -> Result<Vec<u8>, String> {
    let name = index_name(path);
    if !plain(&name) {
        return Err(format!("Bad repository path {path:?}."));
    }
    let mut bytes = Vec::new();
    open(token, &package_url(INDEX, INDEX_VERSION, &name))?
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{path}: {e}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_kinds() {
        assert!(is_token("glpat-abc"));
        assert!(is_token(" gldt-abc "));
        assert!(!is_token("github_pat_abc"));
        assert_eq!(header("gldt-x").0, "Deploy-Token");
        assert_eq!(header("glpat-x").0, "PRIVATE-TOKEN");
    }

    #[test]
    fn index_names() {
        assert_eq!(index_name("mods/icons/emi.png"), "mods__icons__emi.png");
        assert!(plain("mods__index.json.minisig"));
        assert!(!plain("../x"));
    }

    #[test]
    fn urls_stay_on_the_project() {
        assert!(owns(&package_url("mors", "0.1.0", "a.tar.gz")));
        assert!(!owns("https://gitlab.com/api/v4/projects/other%2Fmors/packages/generic/mors/1/a"));
        assert!(!owns("https://gitlab.com/api/v4/projects/fosoaq%2Fmors-evil/packages/generic/mors/1/a"));
        assert!(open("glpat-x", "https://example.com/a").is_err());
    }

    #[test]
    fn release_list_reads() {
        let json = r#"[{"tag_name":"mors-v0.18.0","body":"n","published_at":"2026-12-10T00:00:00Z",
            "assets":[{"name":"manifest-linux-x64.json","size":2}]}]"#;
        let list: Vec<Release> = serde_json::from_str(json).unwrap();
        assert_eq!(list[0].assets[0].size, 2);
    }
}
