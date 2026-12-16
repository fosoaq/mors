//! Downloads Mojang's public Java files for a token-authenticated first run. Horizon's own
//! downloader is owner-gated; the metadata, client, libraries and assets are public, so Mors
//! verifies them against the hashes in its signed `research-lock.json` and supplies the folder to
//! Horizon's existing prepare command.

use serde_json::Value;
use sha1_smol::Sha1;
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};

const VERSION_FILES: &str = "https://piston-meta.mojang.com";
const OBJECTS: &str = "https://resources.download.minecraft.net";
const MAX_METADATA: u64 = 32 * 1024 * 1024;
const WORKERS: usize = 8;

#[derive(Clone)]
struct Artifact {
    url: String,
    sha1: String,
    size: Option<u64>,
    path: PathBuf,
}

/// Installs the version pinned in `version_dir/research-lock.json` into an official Minecraft
/// folder. All files come from Mojang's metadata URLs and are checked before replacing a file.
pub(crate) fn download(
    version_dir: &Path,
    destination: &Path,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let lock_path = version_dir.join("research-lock.json");
    let lock: Value = serde_json::from_slice(
        &fs::read(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?,
    )
    .map_err(|_| "Minecraft's signed version lock did not read.".to_owned())?;
    let game = &lock["minecraft"];
    let version = value_text(game, "version")?;
    let client_sha1 = value_text(game, "client_sha1")?.to_ascii_lowercase();
    if !safe_component(&version) || !valid_sha1(&client_sha1) {
        return Err("Minecraft's signed version lock has invalid file pins.".into());
    }

    let mut manifests = vec![value_text(game, "manifest_sha1")?.to_ascii_lowercase()];
    if let Some(accepted) = game["accepted_manifest_sha1"].as_array() {
        manifests.extend(
            accepted
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_ascii_lowercase),
        );
    }
    manifests.dedup();
    if manifests.iter().any(|sha1| !valid_sha1(sha1)) {
        return Err("Minecraft's signed version lock has an invalid metadata hash.".into());
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(180))
        .user_agent(concat!("mors-launcher/", env!("CARGO_PKG_VERSION")))
        .build();
    let version_path = destination
        .join("versions")
        .join(&version)
        .join(format!("{version}.json"));
    let mut version_bytes = None;
    let mut last_error = String::new();
    for manifest_sha1 in manifests {
        if verified_file(&version_path, &manifest_sha1, None) {
            version_bytes = fs::read(&version_path).ok();
            if version_bytes.is_some() {
                break;
            }
        }
        let url = format!("{VERSION_FILES}/v1/packages/{manifest_sha1}/{version}.json");
        match fetch_bytes(&agent, &url, MAX_METADATA).and_then(|bytes| {
            verify_bytes(&bytes, &manifest_sha1, None)?;
            write_bytes(&version_path, &bytes)?;
            Ok(bytes)
        }) {
            Ok(bytes) => {
                version_bytes = Some(bytes);
                break;
            }
            Err(error) => last_error = error,
        }
    }
    let version_bytes = version_bytes.ok_or_else(|| {
        format!(
            "Mojang's pinned Minecraft {version} metadata could not be downloaded: {last_error}"
        )
    })?;
    let manifest: Value = serde_json::from_slice(&version_bytes)
        .map_err(|_| "Mojang's Minecraft version metadata did not read.".to_owned())?;
    if manifest["id"].as_str() != Some(version.as_str()) {
        return Err("Mojang returned metadata for a different Minecraft version.".into());
    }

    let client = &manifest["downloads"]["client"];
    let reported_client_sha1 = value_text(client, "sha1")?.to_ascii_lowercase();
    if reported_client_sha1 != client_sha1 {
        return Err("Mojang's client hash does not match Mors' signed version lock.".into());
    }
    let mut files = Vec::new();
    let mut paths = HashSet::new();
    add_artifact(
        &mut files,
        &mut paths,
        client,
        destination
            .join("versions")
            .join(&version)
            .join(format!("{version}.jar")),
    )?;

    let os = match std::env::consts::OS {
        "macos" => "osx",
        "windows" => "windows",
        "linux" => "linux",
        _ => return Err("Mojang has no Minecraft libraries for this operating system.".into()),
    };
    let libraries = manifest["libraries"]
        .as_array()
        .ok_or("Mojang's version metadata has no library list.")?;
    for library in libraries.iter().filter(|library| allowed(library, os)) {
        let artifacts = &library["downloads"];
        let artifact = &artifacts["artifact"];
        if !artifact.is_null() {
            let path = safe_relative(&value_text(artifact, "path")?)?;
            add_artifact(
                &mut files,
                &mut paths,
                artifact,
                destination.join("libraries").join(path),
            )?;
        }
        if let Some(classifier) = native_classifier(library, os) {
            let native = &artifacts["classifiers"][classifier];
            if !native.is_null() {
                let path = safe_relative(&value_text(native, "path")?)?;
                add_artifact(
                    &mut files,
                    &mut paths,
                    native,
                    destination.join("libraries").join(path),
                )?;
            }
        }
    }

    let logging = &manifest["logging"]["client"]["file"];
    if !logging.is_null() {
        let path = safe_relative(&value_text(logging, "id")?)?;
        add_artifact(
            &mut files,
            &mut paths,
            logging,
            destination.join("assets/log_configs").join(path),
        )?;
    }

    log(format!(
        "Downloading Minecraft {version} from Mojang ({} game files)",
        files.len()
    ));
    download_files(&agent, &files, log)?;

    let asset = &manifest["assetIndex"];
    let asset_id = value_text(asset, "id")?;
    if !safe_component(&asset_id) {
        return Err("Mojang's asset index has an invalid name.".into());
    }
    let asset_index = Artifact {
        url: value_text(asset, "url")?,
        sha1: value_text(asset, "sha1")?.to_ascii_lowercase(),
        size: asset["size"].as_u64(),
        path: destination
            .join("assets/indexes")
            .join(format!("{asset_id}.json")),
    };
    validate_artifact(&asset_index)?;
    log("Downloading Minecraft's resource index…".into());
    download_files(&agent, std::slice::from_ref(&asset_index), log)?;
    let index: Value = serde_json::from_slice(
        &fs::read(&asset_index.path).map_err(|e| format!("{}: {e}", asset_index.path.display()))?,
    )
    .map_err(|_| "Mojang's resource index did not read.".to_owned())?;
    let objects = asset_objects(&index, destination)?;
    log(format!(
        "Downloading Minecraft's resources ({} files)…",
        objects.len()
    ));
    download_files(&agent, &objects, log)?;
    log(format!("Verified Minecraft {version} files from Mojang."));
    Ok(())
}

fn value_text(value: &Value, key: &str) -> Result<String, String> {
    value[key]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("Mojang metadata is missing {key}."))
}

fn safe_component(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('.')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn safe_relative(text: &str) -> Result<PathBuf, String> {
    let path = Path::new(text);
    if text.is_empty()
        || text.contains('\\')
        || text
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
        || !path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err("Mojang metadata contains an unsafe file path.".into());
    }
    Ok(path.to_path_buf())
}

fn valid_sha1(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::from(bytes).digest().to_string()
}

fn sha1_file(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut hash = Sha1::new();
    let mut buffer = [0; 128 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Some(hash.digest().to_string())
}

fn verified_file(path: &Path, sha1: &str, size: Option<u64>) -> bool {
    if size.is_some_and(|size| fs::metadata(path).map(|metadata| metadata.len()).ok() != Some(size))
    {
        return false;
    }
    sha1_file(path).as_deref() == Some(sha1)
}

fn partial_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "download".into());
    name.push(".partial");
    path.with_file_name(name)
}

fn verify_bytes(bytes: &[u8], sha1: &str, size: Option<u64>) -> Result<(), String> {
    if size.is_some_and(|size| size != bytes.len() as u64) {
        return Err("the file size does not match Mojang's metadata".into());
    }
    if sha1_hex(bytes) != sha1 {
        return Err("the SHA-1 does not match Mojang's metadata".into());
    }
    Ok(())
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Mojang file has no parent folder.")?;
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let partial = partial_path(path);
    fs::write(&partial, bytes).map_err(|e| format!("{}: {e}", partial.display()))?;
    replace_file(&partial, path)
}

fn fetch_bytes(agent: &ureq::Agent, url: &str, limit: u64) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("Mojang metadata named a non-HTTPS download.".into());
    }
    let response = response(agent, url)?;
    if response.status() != 200 {
        return Err(format!("Mojang answered HTTP {}.", response.status()));
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Mojang's metadata could not be read.".to_owned())?;
    if bytes.len() as u64 > limit {
        return Err("Mojang's metadata is larger than expected.".into());
    }
    Ok(bytes)
}

fn response(agent: &ureq::Agent, url: &str) -> Result<ureq::Response, String> {
    match agent.get(url).call() {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(_, response)) => Ok(response),
        Err(ureq::Error::Transport(error)) => {
            Err(format!("Mojang could not be reached: {}.", error.kind()))
        }
    }
}

fn add_artifact(
    files: &mut Vec<Artifact>,
    paths: &mut HashSet<PathBuf>,
    value: &Value,
    path: PathBuf,
) -> Result<(), String> {
    let artifact = Artifact {
        url: value_text(value, "url")?,
        sha1: value_text(value, "sha1")?.to_ascii_lowercase(),
        size: value["size"].as_u64(),
        path,
    };
    validate_artifact(&artifact)?;
    if paths.insert(artifact.path.clone()) {
        files.push(artifact);
    }
    Ok(())
}

fn validate_artifact(file: &Artifact) -> Result<(), String> {
    if !file.url.starts_with("https://") || !valid_sha1(&file.sha1) {
        return Err("Mojang metadata contains an invalid download.".into());
    }
    Ok(())
}

fn allowed(library: &Value, os: &str) -> bool {
    let Some(rules) = library["rules"].as_array() else {
        return true;
    };
    rules
        .iter()
        // Download a safe superset: feature and OS-version rules may add unused jars, but
        // omitting a jar because a launcher-only feature was guessed wrong can break prepare.
        .any(|rule| {
            rule["action"] == "allow" && rule["os"]["name"].as_str().is_none_or(|name| name == os)
        })
}

fn native_classifier(library: &Value, os: &str) -> Option<String> {
    let arch = if cfg!(target_pointer_width = "64") {
        "64"
    } else {
        "32"
    };
    library["natives"][os]
        .as_str()
        .map(|key| key.replace("${arch}", arch))
}

fn asset_objects(index: &Value, destination: &Path) -> Result<Vec<Artifact>, String> {
    let objects = index["objects"]
        .as_object()
        .ok_or("Mojang's resource index has no objects.")?;
    let mut seen = HashSet::new();
    let mut files = Vec::with_capacity(objects.len());
    for object in objects.values() {
        let hash = value_text(object, "hash")?.to_ascii_lowercase();
        if !valid_sha1(&hash) {
            return Err("Mojang's resource index contains an invalid hash.".into());
        }
        if !seen.insert(hash.clone()) {
            continue;
        }
        let prefix = &hash[..2];
        files.push(Artifact {
            url: format!("{OBJECTS}/{prefix}/{hash}"),
            sha1: hash.clone(),
            size: object["size"].as_u64(),
            path: destination.join("assets/objects").join(prefix).join(hash),
        });
    }
    Ok(files)
}

fn download_files(
    agent: &ureq::Agent,
    files: &[Artifact],
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let error = Mutex::new(None::<String>);
    let total = files.len();
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..WORKERS.min(total) {
            let agent = agent.clone();
            let next = &next;
            let done = &done;
            let stop = &stop;
            let error = &error;
            workers.push(scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(index) else { break };
                    if let Err(why) = download_one(&agent, file) {
                        let mut first = error.lock().unwrap_or_else(|e| e.into_inner());
                        if first.is_none() {
                            *first = Some(why);
                        }
                        stop.store(true, Ordering::Relaxed);
                        break;
                    }
                    done.fetch_add(1, Ordering::Relaxed);
                }
            }));
        }
        while workers.iter().any(|worker| !worker.is_finished()) {
            std::thread::sleep(Duration::from_secs(1));
            log(format!(
                "Mojang files: {} of {total}",
                done.load(Ordering::Relaxed)
            ));
        }
    });
    if let Some(error) = error.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(error);
    }
    log(format!("Verified {total} Mojang files."));
    Ok(())
}

fn download_one(agent: &ureq::Agent, file: &Artifact) -> Result<(), String> {
    if verified_file(&file.path, &file.sha1, file.size) {
        return Ok(());
    }
    let parent = file
        .path
        .parent()
        .ok_or("Mojang file has no parent folder.")?;
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let partial = partial_path(&file.path);
    let mut last_error = String::new();
    for _ in 0..3 {
        let result = download_once(agent, file, &partial);
        match result {
            Ok(()) => return replace_file(&partial, &file.path),
            Err(error) => {
                last_error = error;
                let _ = fs::remove_file(&partial);
            }
        }
    }
    let name = file
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    Err(format!(
        "Mojang file {name} could not be verified: {last_error}"
    ))
}

fn download_once(agent: &ureq::Agent, file: &Artifact, partial: &Path) -> Result<(), String> {
    let response = response(agent, &file.url)?;
    if response.status() != 200 {
        return Err(format!("Mojang answered HTTP {}.", response.status()));
    }
    let mut reader = response.into_reader();
    let mut output =
        fs::File::create(partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    let mut hash = Sha1::new();
    let mut bytes = 0u64;
    let mut buffer = [0; 128 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|_| "Mojang's file download was interrupted.".to_owned())?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        if file.size.is_some_and(|size| bytes > size) {
            return Err("Mojang's file is larger than its metadata lists.".into());
        }
        hash.update(&buffer[..read]);
        output
            .write_all(&buffer[..read])
            .map_err(|e| format!("{}: {e}", partial.display()))?;
    }
    output
        .flush()
        .map_err(|e| format!("{}: {e}", partial.display()))?;
    if file.size.is_some_and(|size| bytes != size) {
        return Err("Mojang's file size does not match its metadata.".into());
    }
    let actual = hash.digest().to_string();
    if actual != file.sha1 {
        return Err("Mojang's file SHA-1 does not match its metadata.".into());
    }
    Ok(())
}

fn replace_file(partial: &Path, destination: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if destination.exists() {
        fs::remove_file(destination).map_err(|e| format!("{}: {e}", destination.display()))?;
    }
    fs::rename(partial, destination).map_err(|e| format!("{}: {e}", destination.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_download_paths_cannot_escape_the_minecraft_folder() {
        assert!(safe_relative("libraries/com/example/client.jar").is_ok());
        for path in [
            "",
            "../outside",
            "libraries//client.jar",
            "C:\\outside.jar",
            "/outside.jar",
        ] {
            assert!(safe_relative(path).is_err(), "accepted {path:?}");
        }
    }

    #[test]
    fn uses_mojangs_sha1_file_hash_format() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }
}
