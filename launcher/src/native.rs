//! Native mods the player put in the instance's `horizon-native-mods/` as `.hmod` files, and the
//! build that makes them part of the game beside Mors.
//!
//! Horizon's own "build what is turned on" reads that folder but would leave Mors out of the
//! build (Mors is not a file there). So the launcher builds a folder instead: Mors' source, as
//! the installed build holds it, and each `.hmod` unpacked beside it. No `horizon-mods.txt`
//! switch is needed: a mod in the build is in the game.

use crate::home::Home;
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// What a `.hmod` says of itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    /// It carries Rust source (`[native]`): else it is a content or WebAssembly mod, which goes
    /// in `horizon-mods/` and needs no build.
    pub native: bool,
    /// Its one-line description and `icon.png`, as the author gave them.
    pub description: String,
    pub icon: Option<Vec<u8>>,
    pub authors: Vec<String>,
    pub license: String,
    pub homepage: String,
    pub issues: String,
    pub credits: String,
}

/// Core native mods that ship compiled into every Mors game build ("Built for this game").
/// Both stay in every custom Build too; their On/Off switches take effect without rebuilding.
pub const CORE_IDS: &[&str] = &["mors", "baritone"];

pub fn is_core(id: &str) -> bool {
    CORE_IDS.contains(&id)
}

/// The version folder Play will actually start right now (`client.base` when Mors is switched off,
/// else `own_build` for `client.build`, else `client.build`).
pub fn active_build(home: &Home, mors_on: bool) -> Option<String> {
    let client = home.load().client?;
    if !mors_on {
        return Some(client.base);
    }
    Some(own_build(home, &client.build).unwrap_or(client.build))
}

/// An id the build may use as a folder name.
fn plain(id: &str) -> bool {
    crate::mods::plain_id(id) && !id.starts_with('.')
}

/// Reads a `.hmod`'s `horizon-mod.toml`, running none of its code.
pub fn read(file: &Path) -> Result<Package, String> {
    let f = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("not a .hmod: {e}"))?;
    let mut text = String::new();
    zip.by_name("horizon-mod.toml")
        .map_err(|_| "it has no horizon-mod.toml".to_string())?
        .take(1 << 22)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let v: toml::Table = text.parse().map_err(|e| format!("horizon-mod.toml did not read: {e}"))?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_owned();
    let id = get("id");
    if !plain(&id) {
        return Err("its id is not one the launcher builds".into());
    }
    let mut icon = Vec::new();
    let icon = match zip.by_name("icon.png") {
        Ok(f) => f
            .take(256 << 10)
            .read_to_end(&mut icon)
            .ok()
            .map(|_| icon)
            .filter(|b| b.starts_with(&[0x89, b'P', b'N', b'G'])),
        Err(_) => None,
    };
    Ok(Package {
        name: get("name"),
        version: get("version"),
        native: v.contains_key("native"),
        id,
        description: get("description"),
        icon,
        authors: v
            .get("authors")
            .and_then(|a| a.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
        license: get("license"),
        homepage: get("homepage"),
        issues: get("issues"),
        credits: get("credits"),
    })
}

/// For what Mors signs (the mods feed): the archive must read the same to any zip reader. Third-party `.hmod`s the
/// player installs are not held to it.
pub fn strict(file: &Path) -> Result<(), String> {
    let mut names = central_names(file)?;
    let zip = zip::ZipArchive::new(fs::File::open(file).map_err(|e| e.to_string())?)
        .map_err(|e| format!("not a .hmod: {e}"))?;
    let mut read: Vec<String> = Vec::with_capacity(zip.len());
    for name in zip.file_names() {
        read.push(name.map_err(|e| format!("not a .hmod: {e}"))?.into_owned());
    }
    names.sort();
    read.sort();
    if names != read {
        return Err("not a .hmod: its zip reader sees another set of files".into());
    }
    Ok(())
}

/// Every entry name of a zip's central directory, read strictly: the end record must be the archive's last 22 bytes
/// (no comment, no zip64: a .hmod is small and written without them), the directory must end right where the end
/// record starts and hold exactly the entries it declares, and no name may repeat. A reader that differs from this
/// one would then see the same files, so the id the feed checks is the id the game builds.
pub fn central_names(file: &Path) -> Result<Vec<String>, String> {
    let b = fs::read(file).map_err(|e| e.to_string())?;
    let bad = |why: &str| format!("not a .hmod: {why}");
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    if b.len() < 22 {
        return Err(bad("too short"));
    }
    let end = b.len() - 22;
    if b[end..end + 4] != [0x50, 0x4b, 0x05, 0x06] || u16_at(end + 20) != 0 {
        return Err(bad("the end record is not the archive's last bytes"));
    }
    if u16_at(end + 4) != 0 || u16_at(end + 6) != 0 || u16_at(end + 8) != u16_at(end + 10) {
        return Err(bad("a split archive"));
    }
    let (count, size, offset) = (u16_at(end + 10), u32_at(end + 12), u32_at(end + 16));
    if count == 0xffff || size == 0xffff_ffff || offset == 0xffff_ffff || offset + size != end {
        return Err(bad("its directory is not where the end record says"));
    }
    let (mut at, mut names) = (offset, Vec::with_capacity(count));
    let mut seen = std::collections::HashSet::new();
    while at < end {
        if at + 46 > end || b[at..at + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err(bad("a broken directory entry"));
        }
        let (n, x, c) = (u16_at(at + 28), u16_at(at + 30), u16_at(at + 32));
        let next = at + 46 + n + x + c;
        if next > end {
            return Err(bad("a broken directory entry"));
        }
        let name = String::from_utf8(b[at + 46..at + 46 + n].to_vec()).map_err(|_| bad("a name that is not UTF-8"))?;
        if !canonical(&name) {
            return Err(bad(&format!("the name {name:?} is not a plain relative path")));
        }
        // One file per name, whatever a file system makes of case: `a.rs` and `A.rs` are the same here.
        if !seen.insert(name.trim_end_matches('/').to_lowercase()) {
            return Err(format!("it holds {name} twice"));
        }
        names.push(name);
        at = next;
    }
    if names.len() != count {
        return Err(bad("its directory holds another number of entries than it says"));
    }
    // A file may not also be a folder (`a` and `a/b`).
    for name in names.iter().filter(|n| !n.ends_with('/')) {
        let folder = format!("{}/", name.to_lowercase());
        if seen.iter().any(|other| other.starts_with(&folder)) {
            return Err(bad(&format!("{name} is both a file and a folder")));
        }
    }
    Ok(names)
}

/// A plain relative path inside the archive: `/`-separated, no empty, `.` or `..` part, no backslash, colon or NUL.
fn canonical(name: &str) -> bool {
    let body = name.strip_suffix('/').unwrap_or(name);
    !body.is_empty()
        && !name.contains(['\\', ':', '\0'])
        && body.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Unpacks `file` into `out`, refusing any path that leaves it.
fn unpack(file: &Path, out: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { return Err("it holds a path outside itself".into()) };
        let to = out.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Never over a file already written from this archive.
        let mut w = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to)
            .map_err(|e| format!("{}: {e}", rel.display()))?;
        std::io::copy(&mut (&mut entry).take(1 << 29), &mut w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// `manifest` with its `[native] horizon` pin set to `revision`. The launcher builds every mod
/// against the one game Mors runs on (a developer base takes only mods pinned to it), so a mod made
/// for another build is repinned, as `cargo horizon-mod update --horizon` does; the compile then
/// decides whether it still works, and a mod that does not is left out of the build.
fn repin(manifest: &str, revision: &str) -> String {
    let mut section = String::new();
    let mut out = String::with_capacity(manifest.len());
    for line in manifest.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') {
            section = t.trim_matches(|c| c == '[' || c == ']').trim().to_owned();
        } else if section == "native" && t.split('=').next().is_some_and(|k| k.trim() == "horizon") && t.contains('=') {
            let end = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            out.push_str(&format!("horizon = \"{revision}\"{}", if line.ends_with('\n') { end } else { "" }));
            continue;
        }
        out.push_str(line);
    }
    out
}

/// Stage `out`: Mors' core built-in mods (`mors`, `baritone`) from `stock_mods`, then each enabled
/// native `.hmod` of `hmods`. Returns what was left out and why.
pub fn stage(
    hmods: &Path,
    stock_mods: &Path,
    out: &Path,
    revision: &str,
    off: &std::collections::HashSet<String>,
) -> Result<Vec<String>, String> {
    let _ = fs::remove_dir_all(out);
    if stock_mods.join("horizon-mod.toml").is_file() {
        copy_dir(stock_mods, &out.join("mors")).map_err(|e| format!("Mors' source did not copy: {e}"))?;
    } else {
        let mut copied_mors = false;
        for e in fs::read_dir(stock_mods).map_err(|e| format!("Mors' source did not copy: {e}"))?.flatten() {
            let p = e.path();
            let id = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() && is_core(&id) && p.join("horizon-mod.toml").is_file() {
                let dst = out.join(&id);
                copy_dir(&p, &dst).map_err(|e| format!("{id}'s source did not copy: {e}"))?;
                let manifest = dst.join("horizon-mod.toml");
                if let Ok(text) = fs::read_to_string(&manifest) {
                    let _ = fs::write(&manifest, repin(&text, revision));
                }
                if id == "mors" {
                    copied_mors = true;
                }
            }
        }
        if !copied_mors {
            return Err("The installed Mors build has no source of Mors to build beside your mods.".into());
        }
    }
    let mut left = Vec::new();
    let mut files: Vec<PathBuf> = fs::read_dir(hmods)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "hmod"))
        .collect();
    files.sort();
    // Two files of one mod (an old version left beside a new one): the newest is built, not
    // whichever file's name sorts first ("emi-0.0.1" before "emi-0.1.0").
    let mut newest: std::collections::HashMap<String, (String, PathBuf)> = std::collections::HashMap::new();
    for file in &files {
        if let Some(p) = read(file).ok().filter(|p| p.native) {
            let keep = newest.get(&p.id).is_some_and(|(v, _)| newer(v, &p.version) != std::cmp::Ordering::Less);
            if !keep {
                newest.insert(p.id.clone(), (p.version.clone(), file.clone()));
            }
        }
    }
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match read(&file) {
            Ok(p) if p.native && newest.get(&p.id).is_some_and(|(_, f)| *f != file) => {
                let other = newest[&p.id].1.file_name().unwrap_or_default().to_string_lossy().into_owned();
                left.push(format!("{name}: an older version of {}; {other} is built instead", p.id));
            }
            Err(why) => left.push(format!("{name}: {why}")),
            Ok(p) if is_core(&p.id) => left.push(format!(
                "{name}: {} comes with the game, not from this folder",
                if p.id == "baritone" { "Baritone" } else { "Mors" }
            )),
            Ok(p) if !p.native => left.push(format!("{name}: not a native mod; put it in horizon-mods/")),
            Ok(p) if off.contains(&p.id) => left.push(format!("{name}: turned off")),
            Ok(p) => {
                if out.join(&p.id).exists() {
                    left.push(format!("{name}: another file has the id {}", p.id));
                    continue;
                }
                let dir = out.join(&p.id);
                unpack(&file, &dir).map_err(|e| format!("{name}: {e}"))?;
                let manifest = dir.join("horizon-mod.toml");
                let text = fs::read_to_string(&manifest).map_err(|e| format!("{name}: {e}"))?;
                // What was unpacked must be the mod that was read.
                let unpacked: toml::Table = text.parse().map_err(|e| format!("{name}: {e}"))?;
                if unpacked.get("id").and_then(|v| v.as_str()) != Some(p.id.as_str()) {
                    return Err(format!("{name}: its unpacked horizon-mod.toml is not the mod {}", p.id));
                }
                fs::write(&manifest, repin(&text, revision)).map_err(|e| format!("{name}: {e}"))?;
            }
        }
    }
    Ok(left)
}

/// The version folder Mors' instance plays now (Horizon's own `instances.json`).
pub fn playing(launcher: &Path, instance: &str) -> Option<String> {
    let v: Value = serde_json::from_slice(&fs::read(launcher.join("instances.json")).ok()?).ok()?;
    let name = v.get("instances")?.get(instance)?.get("version")?.as_str()?.to_owned();
    (!name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')).then_some(name)
}

/// Compares two mod versions by their numbers ("0.10.0" after "0.9.2"); text that is not a number
/// compares as text.
pub fn newer(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| -> Vec<(u64, String)> {
        v.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|x| !x.is_empty())
            .map(|x| (x.parse().unwrap_or(u64::MAX), x.to_owned()))
            .collect()
    };
    parts(a).cmp(&parts(b))
}

/// The mods the build `version` holds (its `native-mods.json`), each with the version built.
pub fn built_versions(versions: &Path, version: &str) -> std::collections::HashMap<String, String> {
    let Ok(text) = fs::read_to_string(versions.join(version).join("native-mods.json")) else {
        return Default::default();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Default::default() };
    v.get("mods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            Some((
                m.get("id")?.as_str()?.to_owned(),
                m.get("version").and_then(Value::as_str).unwrap_or_default().to_owned(),
            ))
        })
        .collect()
}

/// The ids of the mods the build `version` holds (its `native-mods.json`).
pub fn built_ids(versions: &Path, version: &str) -> Vec<String> {
    let Ok(text) = fs::read_to_string(versions.join(version).join("native-mods.json")) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    v.get("mods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

/// The ids of the native `.hmod` files in `folder` (the ones Build would make part of the game).
pub fn folder_ids(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| crate::mods::plain_hmod(&e.file_name().to_string_lossy()))
        .filter_map(|e| read(&e.path()).ok())
        .filter(|p| p.native)
        .map(|p| p.id)
        .collect()
}

/// Where the mod tools of the Horizon commit `revision` are kept: `<root>/sdk/<short>/`, holding
/// `sdk/` (the SDK folder the build reads) and `developer/` (the base's provenance).
pub fn sdk_root(home: &Home, revision: &str) -> PathBuf {
    home.root.join("sdk").join(&revision[..7.min(revision.len())])
}

/// Whether the mod tools for `revision` are on the computer, whole.
pub fn sdk_present(home: &Home, revision: &str) -> bool {
    let root = sdk_root(home, revision);
    root.join("sdk/horizon-prebuilt.json").is_file()
        && root.join("developer/developer.json").is_file()
        && root.join(".complete").is_file()
}

/// The developer base's tag the mod tools of `revision` build on.
pub fn sdk_tag(home: &Home, revision: &str) -> Option<String> {
    let tag = fs::read_to_string(sdk_root(home, revision).join(".tag")).ok()?;
    let tag = tag.trim();
    tag.starts_with("developer-").then(|| tag.to_owned())
}

/// Where a build is: what the player is told about and what the bar shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The mod tools are downloading (bytes follow).
    Tools,
    /// The downloaded mod tools are being put in place.
    Unpacking,
    /// The base and the source are made ready.
    Preparing,
    /// Compiling Mors and this many of the player's mods.
    Compiling(usize),
    /// The build with the player's mods in it, made ahead by Mors' release, is downloaded and put together (bytes follow).
    Ready,
}

/// What a build tells while it runs.
#[derive(Clone, Debug)]
pub enum Update {
    Step(Step),
    /// A download: bytes done, in all.
    Bytes(u64, u64),
    /// One line of the build's own words.
    Line(String),
}

/// How a build ended: the mods that are part of the game now, and those it left out with why.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub built: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// The ids of the player's native mods a build would make part of the game: in the folder, not
/// turned off.
pub fn wanted(cli: &crate::cli::Cli) -> Vec<String> {
    let off = crate::mods::disabled_ids(&cli.instance_home());
    let mut ids: Vec<String> =
        folder_ids(&cli.native_home()).into_iter().filter(|i| !is_core(i) && !off.contains(i)).collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The mod a failed build names: `could not compile \`mod-<id>\``, or a refusal that names it.
pub fn culprit(lines: &[String], ids: &[String]) -> Option<String> {
    let same = |a: &str, b: &str| a.replace('_', "-").eq_ignore_ascii_case(&b.replace('_', "-"));
    for l in lines {
        if let Some(rest) = l.split("could not compile `mod-").nth(1) {
            let name = rest.split('`').next().unwrap_or_default();
            if let Some(id) = ids.iter().find(|i| same(i, name)) {
                return Some(id.clone());
            }
        }
        if let Some(rest) = l.split("Native mod ").nth(1) {
            let name = rest.split_whitespace().next().unwrap_or_default();
            if let Some(id) = ids.iter().find(|i| same(i, name)) {
                return Some(id.clone());
            }
        }
    }
    None
}

/// The compiler's own first words of a failed build: its `error` lines, not the noise around.
pub fn compile_words(lines: &[String]) -> String {
    let said: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| {
            l.starts_with("error")
                && !l.contains("could not compile")
                && !l.contains("whole of it in")
                && !l.contains("libraries failed")
        })
        .take(2)
        .collect();
    if said.is_empty() { "It did not compile; the build log has the compiler's words.".into() } else { said.join(" ") }
}

/// Builds the native mods of the instance beside Mors, fetching the mod tools first when they are
/// not on the computer. `report` hears every step.
pub fn build(home: &Home, cli: &crate::cli::Cli, report: &mut dyn FnMut(Update)) -> Result<Report, String> {
    build_as(home, cli, false, report)
}

/// The build the launcher makes by itself, without a question: only a ready build (files the signed manifest names,
/// no mod tools, no compile). Anything that would compile native code stops here with an error and waits for the
/// player, who is asked first (Build).
pub fn build_ready(home: &Home, cli: &crate::cli::Cli, report: &mut dyn FnMut(Update)) -> Result<Report, String> {
    build_as(home, cli, true, report)
}

fn build_as(
    home: &Home,
    cli: &crate::cli::Cli,
    ready_only: bool,
    report: &mut dyn FnMut(Update),
) -> Result<Report, String> {
    let client = home.load().client.ok_or("Mors is not installed.")?;
    if !ready_only {
        // Refresh signed first-party mods so any installed one (e.g. EMI) builds at its latest version.
        match crate::first_party::sync_installed(home, Some(cli)) {
            Ok((_, updated)) if !updated.is_empty() => {
                report(Update::Line(format!("Updated before building: {}.", updated.join(", "))));
            }
            Ok(_) => {}
            Err(e) => report(Update::Line(format!("Could not check Mors' mod updates: {e}"))),
        }
    }
    let ids = wanted(cli);
    match ready_build(home, cli, &client, &ids, report) {
        Ok(Some(done)) => return Ok(done),
        Ok(None) if ready_only => return Err("There is no ready build for your mods: press Build.".into()),
        Ok(None) => {}
        Err(e) if ready_only => return Err(format!("The ready build did not work out ({e}): press Build.")),
        Err(e) => report(Update::Line(format!("The ready build did not work out ({e}); building it here instead."))),
    }
    if !sdk_present(home, &client.horizon) {
        report(Update::Step(Step::Tools));
        let (tx, rx) = async_channel::unbounded();
        let mut unpacking = false;
        let got = std::thread::scope(|s| {
            let job = s.spawn(move || get_sdk(home, &tx));
            while let Ok(event) = rx.recv_blocking() {
                match event {
                    crate::flow::Event::Progress(_, done, total) => {
                        report(Update::Bytes(done, total));
                        if total > 0 && done >= total && !unpacking {
                            unpacking = true;
                            report(Update::Step(Step::Unpacking));
                        }
                    }
                    crate::flow::Event::Log(l) | crate::flow::Event::Status(l) => report(Update::Line(l)),
                    _ => {}
                }
            }
            job.join().unwrap_or_else(|_| Err("The download stopped unexpectedly.".into()))
        });
        got?;
    }
    report(Update::Step(Step::Preparing));
    let tag = sdk_tag(home, &client.horizon).ok_or("The mod tools do not name their base.")?;
    let root = sdk_root(home, &client.horizon);
    prepare_developer(&home.versions(), &client.base, &tag, &root.join("developer"))?;
    // The developer base needs Minecraft's files of its own, as every version does (quick when they are there already).
    cli.prepare(&tag, &mut |l| report(Update::Line(l)))?;
    install_source(home, &client.horizon, &root.join("developer/developer-source.tar"))?;
    // One mod that does not compile stops the whole build: the mod is named in the output, so it
    // is taken out and the rest built again, as many times as there are such mods.
    let mut skip: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut failed: Vec<(String, String)> = Vec::new();
    loop {
        report(Update::Step(Step::Compiling(ids.len() - skip.len())));
        let mut lines: Vec<String> = Vec::new();
        let result = cli.build_native(&client.build, &tag, &client.horizon, &root.join("sdk"), &skip, &mut |l| {
            lines.push(l.clone());
            report(Update::Line(l));
        });
        match result {
            Ok(()) => break,
            Err(e) => {
                let culprit = culprit(&lines, &ids).filter(|c| !skip.contains(c));
                let Some(culprit) = culprit.filter(|_| failed.len() < 8) else { return Err(e) };
                report(Update::Line(format!("Building again without {culprit}, which does not build.")));
                failed.push((culprit.clone(), compile_words(&lines)));
                skip.insert(culprit);
            }
        }
    }
    // Play must keep to this build: it is Mors' build with the player's mods in it.
    let own = playing(&home.launcher(), crate::cli::INSTANCE).filter(|p| *p != client.build);
    if let Some(own) = &own {
        remember_build(home, &client.build, own);
    }
    let held = built_ids(&home.versions(), own.as_deref().unwrap_or(&client.build));
    let (built, missing): (Vec<String>, Vec<String>) =
        ids.into_iter().filter(|i| !skip.contains(i)).partition(|i| held.contains(i));
    // What the build left out without a failure of its own (a mod it refused): the log's words.
    failed.extend(missing.into_iter().map(|id| (id, "The build left it out; the build log says why.".to_owned())));
    Ok(Report { built, failed })
}

/// The `.hmod` the player has for each of `ids`: its id, version and the SHA-256 of the file, as a ready build names its
/// mods. When a mod has two files, the newest version is the one built (as `stage` takes it).
fn held_files(folder: &Path, ids: &[String]) -> Option<Vec<(String, String, String)>> {
    let mut newest: std::collections::HashMap<String, (String, PathBuf)> = std::collections::HashMap::new();
    for e in fs::read_dir(folder).ok()?.flatten() {
        let path = e.path();
        if !crate::mods::plain_hmod(&e.file_name().to_string_lossy()) {
            continue;
        }
        let Some(p) = read(&path).ok().filter(|p| p.native) else { continue };
        if !newest.get(&p.id).is_some_and(|(v, _)| newer(v, &p.version) != std::cmp::Ordering::Less) {
            newest.insert(p.id, (p.version, path));
        }
    }
    ids.iter()
        .map(|id| {
            let (version, path) = newest.get(id)?;
            Some((id.clone(), version.clone(), crate::github::sha256_file(path).ok()?))
        })
        .collect()
}

/// Whether the installed release has a build ready that holds all of the player's mods (as the install noted it, so
/// without the network): then a build needs no mod tools and no compile. With no mod on, the release's own build is
/// already ready.
pub fn ready_offline(home: &Home, cli: &crate::cli::Cli) -> bool {
    let Some(client) = home.load().client else { return false };
    let ids = wanted(cli);
    if ids.is_empty() {
        return home.versions().join(&client.build).join(".installed").is_file();
    }
    held_files(&cli.native_home(), &ids).is_some_and(|w| crate::prebuilt::find(&client.ready, &w).is_some())
}

/// The build with the player's mods in it, when the installed release has one that holds them all: its files downloaded
/// (a few megabytes, checked against the signed manifest) and laid over the release's own build, with no mod tools
/// and no compile. `None` when there is none for these mods, as the player has them; the caller then builds.
fn ready_build(
    home: &Home,
    cli: &crate::cli::Cli,
    client: &crate::home::ClientInstalled,
    ids: &[String],
    report: &mut dyn FnMut(Update),
) -> Result<Option<Report>, String> {
    let stock_here = home.versions().join(&client.build).join(".installed").is_file();
    if ids.is_empty() {
        // None of the player's mods is on: the game is the release's own build, which needs no compile.
        if !stock_here {
            return Ok(None);
        }
        remember_build(home, &client.build, &client.build);
        report(Update::Line("None of your mods is on: the game is Mors' own build.".into()));
        return Ok(Some(Report::default()));
    }
    let Some(wanted) = held_files(&cli.native_home(), ids) else { return Ok(None) };
    let (tx, rx) = async_channel::unbounded();
    // What the release has ready: as the install noted it, and when that holds no build for these mods (or noted none),
    // as the release's signed manifest says now: a mod that came out after Mors did gets its ready build added to the
    // manifest later.
    let mut ready = client.ready.clone();
    let mut release = None;
    if crate::prebuilt::find(&ready, &wanted).is_none() {
        if let Ok((r, m)) = crate::flow::chosen(home, &tx, Some(&client.release)) {
            if m.build == client.build {
                crate::flow::note_ready(home, &client.release, &m);
                release = Some(r);
                ready = m.prebuilt;
            }
        }
    }
    let release =
        release.unwrap_or_else(|| crate::manifest::release_of(&client.release, ready.iter().map(|b| &b.archive)));
    let Some(found) = crate::prebuilt::find(&ready, &wanted) else { return Ok(None) };
    if !stock_here {
        return Ok(None);
    }
    let name = crate::prebuilt::name(&client.horizon, &found.archive.sha256, ids);
    if !home.versions().join(&name).join(".installed").is_file() {
        report(Update::Step(Step::Ready));
        let dir = home.downloads().join("ready");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(&found.archive.file);
        let got = std::thread::scope(|s| {
            let (release, archive, file) = (&release, &found.archive, &file);
            // The sender goes with the job: the loop below ends when the download does.
            let job = s.spawn(move || crate::flow::download(release, archive, file, &tx, (0, archive.size)));
            while let Ok(event) = rx.recv_blocking() {
                if let crate::flow::Event::Progress(_, done, total) = event {
                    report(Update::Bytes(done, total));
                }
            }
            job.join().unwrap_or_else(|_| Err("The download stopped unexpectedly.".into()))
        });
        let made = got.and_then(|()| crate::prebuilt::assemble(&home.versions(), &client.build, &file, &name, ids));
        let _ = fs::remove_file(&file);
        made?;
    }
    // The ready build holds the first-party mods the player has not turned on too: they rest, switched off.
    let build = home.versions().join(&name);
    for id in crate::prebuilt::resting(&build) {
        crate::mods::set_switch(cli, &id, false)?;
    }
    report(Update::Line(format!("Took the ready build {name}: {} are part of the game.", ids.join(", "))));
    remember_build(home, &client.build, &name);
    Ok(Some(Report { built: ids.to_vec(), failed: Vec::new() }))
}

fn own_build_file(home: &Home) -> PathBuf {
    home.launcher().join("mors-own-build.txt")
}

/// Notes that `own` is the build made from the stock Mors build `stock` with the player's mods.
pub fn remember_build(home: &Home, stock: &str, own: &str) {
    let _ = fs::write(own_build_file(home), format!("{stock}\n{own}\n"));
}

/// The player's own build of the installed Mors build `stock`, when there is one on the disk. A
/// newer Mors has another stock build: the old own build is not used for it. With no note yet
/// (builds made before Play kept to them), the newest build of this Mors version that holds mods
/// besides Mors is the player's.
pub fn own_build(home: &Home, stock: &str) -> Option<String> {
    if let Ok(text) = fs::read_to_string(own_build_file(home)) {
        let mut lines = text.lines();
        if let (Some(was), Some(own)) = (lines.next(), lines.next()) {
            if was == stock && home.versions().join(own).is_dir() {
                return Some(own.to_owned());
            }
        }
    }
    let client = home.load().client?;
    let prefix = stock.rsplit_once('-').map_or(stock, |(p, _)| p);
    let found = fs::read_dir(home.versions())
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name != stock && name.starts_with(prefix) && name.starts_with("native-")
        })
        .filter(|e| {
            let Ok(text) = fs::read_to_string(e.path().join("native-mods.json")) else { return false };
            let Ok(v) = serde_json::from_str::<Value>(&text) else { return false };
            let mods = v.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
            let mors_here = mods.iter().any(|m| {
                m.get("id").and_then(Value::as_str) == Some("mors")
                    && m.get("version").and_then(Value::as_str) == Some(client.version.as_str())
            });
            let has_extra = mods.iter().any(|m| m.get("id").and_then(Value::as_str).is_some_and(|id| !is_core(id)));
            mors_here && has_extra
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    let own = found.file_name().to_string_lossy().into_owned();
    remember_build(home, stock, &own);
    Some(own)
}

/// Unpacks the mod tools archive `file` into place for `revision`.
pub fn install_sdk(home: &Home, file: &Path, revision: &str, tag: &str) -> Result<(), String> {
    let root = sdk_root(home, revision);
    let partial = root.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    crate::archive::unpack(file, &partial)?;
    if !partial.join("sdk/horizon-prebuilt.json").is_file() || !partial.join("developer/developer.json").is_file() {
        let _ = fs::remove_dir_all(&partial);
        return Err("The mod tools archive is not the one the launcher expects.".into());
    }
    // The horizon-mixins tool goes where the launcher's build looks for it.
    let tools = partial.join("tools");
    if tools.is_dir() {
        copy_new(&tools, &home.launcher().join("native").join("tools"))?;
        let _ = fs::remove_dir_all(&tools);
    }
    fs::write(partial.join(".tag"), tag).map_err(|e| e.to_string())?;
    fs::write(partial.join(".complete"), "").map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.parent().unwrap_or(&root)).map_err(|e| e.to_string())?;
    fs::rename(&partial, &root).map_err(|e| e.to_string())
}

/// `from`'s files copied into `to`, those already there kept.
fn copy_new(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_new(&src, &dst)?;
        } else if !dst.exists() {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

/// `to` as a tree of hard links to `from`'s files: the game's files, not copied twice.
pub(crate) fn link_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let kind = e.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            link_tree(&src, &dst)?;
        } else if kind.is_file() {
            fs::hard_link(&src, &dst)
                .or_else(|_| fs::copy(&src, &dst).map(drop))
                .map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

/// Makes the developer base `tag` from the installed base `base` (both in `versions`): the same
/// game files, linked, with the provenance a developer base carries. Mors ships its base without
/// it, so a build with the fork's SDK has to restore it. Does nothing when `tag` is there.
pub fn prepare_developer(versions: &Path, base: &str, tag: &str, developer: &Path) -> Result<(), String> {
    let plain = |n: &str| !n.is_empty() && !n.contains(['/', '\\']) && !n.starts_with('.');
    if !plain(base) || !plain(tag) || !tag.starts_with("developer-") {
        return Err("The base's name is not one the launcher takes.".into());
    }
    let target = versions.join(tag);
    if target.join(".installed").is_file() && target.join("developer.json").is_file() {
        return Ok(());
    }
    let from = versions.join(base);
    if !from.join(".installed").is_file() {
        return Err("Mors' base is not installed.".into());
    }
    let partial = versions.join(format!(".{tag}.partial"));
    let _ = fs::remove_dir_all(&partial);
    link_tree(&from, &partial)?;
    for name in ["developer.json", "developer-source.tar"] {
        let _ = fs::remove_file(partial.join(name));
        fs::copy(developer.join(name), partial.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    let _ = fs::remove_dir_all(&target);
    fs::rename(&partial, &target).map_err(|e| e.to_string())
}

/// Puts the game's source at `revision` where a build looks for it (`native/source/<revision>/`,
/// from the developer base's own snapshot: the commit's download no longer exists). Mixins are
/// applied to it. Links in the snapshot are left out.
pub fn install_source(home: &Home, revision: &str, snapshot: &Path) -> Result<(), String> {
    if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("The revision is not a commit.".into());
    }
    let native = home.launcher().join("native").join("source");
    let dir = native.join(revision);
    if dir.join(".horizon-revision").is_file() {
        return Ok(());
    }
    let partial = native.join(format!(".{revision}.partial"));
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial).map_err(|e| e.to_string())?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(
        fs::File::open(snapshot).map_err(|e| format!("{}: {e}", snapshot.display()))?,
    ));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if entry.header().entry_type().is_file() || entry.header().entry_type().is_dir() {
            // `unpack_in` refuses a path that leaves `partial`.
            entry.unpack_in(&partial).map_err(|e| e.to_string())?;
        }
    }
    fs::write(partial.join(".horizon-revision"), revision).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&partial, &dir).map_err(|e| e.to_string())
}

/// Downloads the mod tools of the installed Mors release, checked against its signed manifest.
pub fn get_sdk(home: &Home, tx: &crate::flow::Tx) -> Result<(), String> {
    let client = home.load().client.ok_or("Mors is not installed.")?;
    if sdk_present(home, &client.horizon) {
        return Ok(());
    }
    let (release, manifest) = crate::flow::chosen(home, tx, Some(&client.release))?;
    let sdk = manifest.sdk.ok_or("This Mors release comes without mod tools for this system yet.")?;
    if sdk.revision != client.horizon {
        return Err("The mod tools of this release are for another game build.".into());
    }
    let dir = home.downloads().join("sdk");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&sdk.archive.file);
    crate::flow::download(&release, &sdk.archive, &file, tx, (0, sdk.archive.size))?;
    let result = install_sdk(home, &file, &sdk.revision, &sdk.tag);
    let _ = fs::remove_file(&file);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn hmod(path: &Path, toml: &str) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("horizon-mod.toml", o).unwrap();
        z.write_all(toml.as_bytes()).unwrap();
        z.start_file("src/lib.rs", o).unwrap();
        z.write_all(b"// x").unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn an_older_own_build_is_found_for_the_installed_mors() {
        let dir = std::env::temp_dir().join(format!("mors-own-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let home = Home::at(&dir);
        let versions = home.versions();
        let made = |name: &str, mors: &str, mods: &[&str]| {
            fs::create_dir_all(versions.join(name)).unwrap();
            let list: Vec<String> = std::iter::once("mors")
                .chain(mods.iter().copied())
                .map(|m| format!("{{\"id\":\"{m}\",\"version\":\"{}\"}}", if m == "mors" { mors } else { "1" }))
                .collect();
            fs::write(versions.join(name).join("native-mods.json"), format!("{{\"mods\":[{}]}}", list.join(",")))
                .unwrap();
        };
        made("native-963cb7f-aaaaaaaaaaaa", "0.15.0", &["baritone"]);
        made("native-963cb7f-bbbbbbbbbbbb", "0.14.0", &["baritone", "x"]);
        made("native-963cb7f-cccccccccccc", "0.15.0", &["baritone", "x"]);
        fs::write(
            dir.join("state.json"),
            r#"{"client":{"release":"mors-v0.15.0","version":"0.15.0","horizon":"f155","base":"b","build":"native-963cb7f-aaaaaaaaaaaa","sha256":""},"kept":[]}"#,
        )
        .unwrap();
        // The stock build is never its own; an older Mors' build is not used.
        assert_eq!(own_build(&home, "native-963cb7f-aaaaaaaaaaaa").as_deref(), Some("native-963cb7f-cccccccccccc"));
        // And it is remembered for the next time.
        assert_eq!(
            fs::read_to_string(own_build_file(&home)).unwrap(),
            "native-963cb7f-aaaaaaaaaaaa\nnative-963cb7f-cccccccccccc\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_build_names_the_mod_that_did_not_compile() {
        let ids = vec!["brokenmod".to_owned(), "skins_3d".to_owned()];
        let lines: Vec<String> = [
            "error: Compiling registry mod libraries failed (exit status: 101).",
            "error: this file contains an unclosed delimiter",
            "error: could not compile `mod-skins-3d` (lib) due to 1 previous error",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(culprit(&lines, &ids).as_deref(), Some("skins_3d"));
        let dup =
            vec!["error: Native mod brokenmod uses reserved or duplicate library file libmod_x.dylib.".to_owned()];
        assert_eq!(culprit(&dup, &ids).as_deref(), Some("brokenmod"));
        assert_eq!(culprit(&["error: disk full".to_owned()], &ids), None);
        assert_eq!(compile_words(&lines), "error: this file contains an unclosed delimiter");
    }

    #[test]
    fn a_developer_base_is_made_from_the_installed_one() {
        let dir = std::env::temp_dir().join(format!("mors-dev-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (versions, dev) = (dir.join("versions"), dir.join("dev"));
        fs::create_dir_all(versions.join("base/sub")).unwrap();
        fs::write(versions.join("base/.installed"), "").unwrap();
        fs::write(versions.join("base/sub/game"), "x").unwrap();
        fs::create_dir_all(&dev).unwrap();
        fs::write(dev.join("developer.json"), "{}").unwrap();
        fs::write(dev.join("developer-source.tar"), "t").unwrap();
        prepare_developer(&versions, "base", "developer-ab", &dev).unwrap();
        let made = versions.join("developer-ab");
        assert!(made.join("sub/game").is_file() && made.join(".installed").is_file());
        assert!(made.join("developer.json").is_file() && made.join("developer-source.tar").is_file());
        // The shipped base is untouched.
        assert!(!versions.join("base/developer.json").exists());
        assert!(prepare_developer(&versions, "base", "nightly-x", &dev).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_native_hmod_is_staged_beside_mors_and_others_are_left_out() {
        let dir = std::env::temp_dir().join(format!("mors-stage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (mods, src, out) = (dir.join("mods"), dir.join("src"), dir.join("out"));
        fs::create_dir_all(&mods).unwrap();
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("horizon-mod.toml"), "id = \"mors\"").unwrap();
        hmod(
            &mods.join("a.hmod"),
            "id = \"skins_3d\"\nname = \"3D\"\nversion = \"2\"\n[native]\ngame = \"26.3\"\nhorizon = \"0a875da\"\n[[native.mixin]]\nhorizon = \"keep\"\n",
        );
        hmod(&mods.join("b.hmod"), "id = \"pack\"\n");
        hmod(&mods.join("c.hmod"), "id = \"mors\"\n[native]\n");
        fs::write(mods.join("d.hmod"), "not a zip").unwrap();
        let left = stage(&mods, &src, &out, "963cb7f", &Default::default()).unwrap();
        assert!(fs::read_to_string(out.join("skins_3d/horizon-mod.toml")).unwrap().contains("horizon = \"963cb7f\""));
        assert!(out.join("mors/horizon-mod.toml").is_file());
        assert!(out.join("skins_3d/src/lib.rs").is_file());
        assert!(!out.join("pack").exists());
        assert_eq!(left.len(), 3, "{left:?}");
        assert_eq!(read(&mods.join("a.hmod")).unwrap().id, "skins_3d");
        // A mod turned off is left out of the build.
        let off: std::collections::HashSet<String> = ["skins_3d".to_owned()].into();
        let left = stage(&mods, &src, &out, "963cb7f", &off).unwrap();
        assert!(!out.join("skins_3d").exists());
        assert!(left.iter().any(|l| l.contains("turned off")), "{left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stock_core_mods_mors_and_baritone_stage_even_when_baritone_is_switched_off() {
        let dir = std::env::temp_dir().join(format!("mors-core-stage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (mods, stock, out) = (dir.join("mods"), dir.join("stock"), dir.join("out"));
        fs::create_dir_all(&mods).unwrap();
        fs::create_dir_all(stock.join("mors")).unwrap();
        fs::create_dir_all(stock.join("baritone")).unwrap();
        fs::write(stock.join("mors/horizon-mod.toml"), "id = \"mors\"\n[native]\nhorizon = \"old\"\n").unwrap();
        fs::write(stock.join("baritone/horizon-mod.toml"), "id = \"baritone\"\n[native]\nhorizon = \"old\"\n").unwrap();
        hmod(&mods.join("baritone-0.3.1.hmod"), "id = \"baritone\"\nversion = \"0.3.1\"\n[native]\n");
        hmod(&mods.join("emi-0.4.0.hmod"), "id = \"emi\"\nversion = \"0.4.0\"\n[native]\n");
        let off: std::collections::HashSet<String> = ["baritone".to_owned()].into();
        let left = stage(&mods, &stock, &out, "d68f506", &off).unwrap();
        assert!(out.join("mors/horizon-mod.toml").is_file());
        assert!(out.join("baritone/horizon-mod.toml").is_file());
        assert!(fs::read_to_string(out.join("baritone/horizon-mod.toml")).unwrap().contains("horizon = \"d68f506\""));
        assert!(out.join("emi/horizon-mod.toml").is_file());
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(left[0].contains("Baritone comes with the game"), "{left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn of_two_versions_of_a_mod_the_newest_is_built() {
        assert_eq!(newer("0.10.0", "0.9.2"), std::cmp::Ordering::Greater);
        assert_eq!(newer("0.0.1", "0.1.0"), std::cmp::Ordering::Less);
        let dir = std::env::temp_dir().join(format!("mors-two-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (mods, src, out) = (dir.join("mods"), dir.join("src"), dir.join("out"));
        fs::create_dir_all(&mods).unwrap();
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("horizon-mod.toml"), "id = \"mors\"").unwrap();
        hmod(&mods.join("emi-0.0.1.hmod"), "id = \"emi\"\nversion = \"0.0.1\"\n[native]\n");
        hmod(&mods.join("emi-0.1.0.hmod"), "id = \"emi\"\nversion = \"0.1.0\"\n[native]\n");
        let left = stage(&mods, &src, &out, "963cb7f", &Default::default()).unwrap();
        assert!(fs::read_to_string(out.join("emi/horizon-mod.toml")).unwrap().contains("0.1.0"));
        assert!(left.len() == 1 && left[0].starts_with("emi-0.0.1.hmod: an older version"), "{left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn switching_all_native_mods_off_is_ready_offline_and_returns_to_stock_build() {
        let dir = std::env::temp_dir().join(format!("mors-ready-off-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let home = Home::at(&dir);
        let cli = crate::cli::Cli::new("horizon".into(), &home);
        let stock = "native-3e35a52-stock";
        let custom = "native-3e35a52-with-emi";
        fs::create_dir_all(home.versions().join(stock)).unwrap();
        fs::write(home.versions().join(stock).join(".installed"), "").unwrap();
        fs::create_dir_all(home.versions().join(custom)).unwrap();
        fs::write(home.versions().join(custom).join(".installed"), "").unwrap();
        fs::create_dir_all(cli.native_home()).unwrap();
        hmod(&cli.native_home().join("emi-0.8.2.hmod"), "id = \"emi\"\nversion = \"0.8.2\"\n[native]\n");
        let state = crate::home::State {
            client: Some(crate::home::ClientInstalled {
                release: "mors-v0.31.0".into(),
                version: "0.31.0".into(),
                game: "26.3".into(),
                horizon: "3e35a524c792e74a17615411471887dadf8fbebb".into(),
                base: "nightly-2026-12-19-aa3b280".into(),
                build: stock.into(),
                sha256: "0".repeat(64),
                ready: Vec::new(),
            }),
            ..Default::default()
        };
        home.save(&state).unwrap();
        remember_build(&home, stock, custom);
        assert_eq!(active_build(&home, true).as_deref(), Some(custom));
        // Switching EMI off leaves no native mods wanted: stock build is already ready offline.
        crate::mods::set_switch(&cli, "emi", false).unwrap();
        assert!(ready_offline(&home, &cli));
        let report = build_ready(&home, &cli, &mut |_| {}).unwrap();
        assert!(report.built.is_empty() && report.failed.is_empty());
        assert_eq!(active_build(&home, true).as_deref(), Some(stock));
        let _ = fs::remove_dir_all(&dir);
    }

    /// The whole way on a copy of a launcher's folder, which takes minutes and a mod tools archive:
    /// `MORS_TEST_HOME=copy MORS_TEST_SDK_ARCHIVE=file cargo test -- --ignored whole_build`.
    #[test]
    #[ignore]
    fn whole_build() {
        let home = Home::at(std::env::var("MORS_TEST_HOME").expect("MORS_TEST_HOME"));
        let archive = PathBuf::from(std::env::var("MORS_TEST_SDK_ARCHIVE").expect("MORS_TEST_SDK_ARCHIVE"));
        let client = home.load().client.expect("an installed Mors");
        let tag = std::env::var("MORS_TEST_TAG").expect("MORS_TEST_TAG");
        install_sdk(&home, &archive, &client.horizon, &tag).unwrap();
        assert!(sdk_present(&home, &client.horizon));
        let cli = crate::cli::Cli::new(home.load().cli.expect("a program").program, &home);
        let root = sdk_root(&home, &client.horizon);
        prepare_developer(&home.versions(), &client.base, &tag, &root.join("developer")).unwrap();
        install_source(&home, &client.horizon, &root.join("developer/developer-source.tar")).unwrap();
        cli.build_native(&client.build, &tag, &client.horizon, &root.join("sdk"), &Default::default(), &mut |l| {
            println!("{l}")
        })
        .unwrap();
    }

    /// Needs the network and a release holding the mod tools: `MORS_TEST_HOME=dir` whose state.json
    /// names that release.
    #[test]
    #[ignore]
    fn sdk_download() {
        let home = Home::at(std::env::var("MORS_TEST_HOME").expect("MORS_TEST_HOME"));
        let client = home.load().client.expect("an installed Mors");
        let (tx, _rx) = async_channel::unbounded();
        get_sdk(&home, &tx).unwrap();
        assert!(sdk_present(&home, &client.horizon));
        assert!(sdk_tag(&home, &client.horizon).is_some());
        assert!(home.launcher().join("native/tools").is_dir());
    }
}
