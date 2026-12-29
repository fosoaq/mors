//! Mods and packs in Mors' instance, through Horizon's program: what is installed (browser mods,
//! resource and shader packs), the catalogue (Horizon's registry and Modrinth), installing,
//! switching and removing.

use crate::cli::{Cli, INSTANCE};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Installed from the catalogue (`mods list`): switched with `mods enable/disable`.
    Mod,
    /// A resource or shader pack (`packs list`): switched with `packs on/off`.
    Pack { shader: bool },
    /// A Horizon mod (`.hmod`) the launcher put in `horizon-mods/` from Horizon's registry:
    /// switched by its line in `horizon-mods.txt`, as the game reads it.
    Hmod,
    /// A core native mod compiled into every Mors build beside Mors (`baritone`): non-removable
    /// (it comes with Mors), switched on or off via `horizon-mods.txt` without rebuilding.
    Core,
    /// A native mod compiled into Mors' game build beside Mors (`native-mods.json` of the build):
    /// it comes and goes with the build, so it has no switch of its own.
    Built,
    /// A native `.hmod` the player put in `horizon-native-mods/`: built by the launcher's Build.
    /// `on` says whether the current build holds it.
    Native,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub what: What,
    /// The id commands take: the slug for a mod, the file for a pack.
    pub id: String,
    pub title: String,
    pub version: String,
    pub note: String,
    pub on: bool,
    pub path: Option<std::path::PathBuf>,
    /// Its project on Modrinth, for the picture and the page.
    pub project: Option<String>,
    /// Its picture's address, when known without Modrinth (a registry mod).
    pub icon: Option<String>,
    /// A native mod (`Native`, `Built`): the current build holds it. `on` then says it is not turned off.
    pub built: bool,
}

/// The one tag a mod may carry: what sets it apart from a mod that just works once installed. Every
/// place that lists mods takes it from here, so one mod never reads differently on two pages. Mors and
/// Baritone come with the game and carry none; who made a mod is its author line, not a tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    /// Compiled into the game: a change waits for Build.
    Native,
    /// A Java mod carried over to Horizon: parts of it may not run.
    Ported,
}

impl Tag {
    pub fn of(item: &Item) -> Option<Tag> {
        match item.what {
            What::Native | What::Built => Some(Tag::Native),
            // Only Modrinth's are Java mods; the registry's are made for Horizon.
            What::Mod if item.project.is_some() => Some(Tag::Ported),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tag::Native => "Native",
            Tag::Ported => "Ported",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tag::Native => {
                "Compiled into the game: installing, updating or removing it takes a Build. It runs with full access to your computer."
            }
            Tag::Ported => {
                "A Java mod from Modrinth, carried over to Horizon: blocks, items, recipes and textures. What is only Java code in it doesn't run."
            }
        }
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// The Horizon mod id a `mods list` entry refers to in `horizon-mods.txt`, taken from its `file`
/// (`horizon-mods/mcwlights` or `horizon-mods/clumps.hmod`), or `None` when `file` is not in `horizon-mods/`.
fn mod_id_from_file(file: &str) -> Option<String> {
    let norm = file.replace('\\', "/");
    let rest = norm.strip_prefix("horizon-mods/")?;
    let id = rest.strip_suffix(".hmod").unwrap_or(rest);
    (!id.is_empty() && !id.contains('/')).then(|| id.to_owned())
}

fn is_native_file(file: &str) -> bool {
    let norm = file.replace('\\', "/");
    norm.starts_with("horizon-native-mods/")
}

fn enabled_in(lines: &str, id: &str) -> bool {
    let key = format!("mod.{id}");
    lines.lines().filter_map(|l| l.split_once(':')).any(|(k, v)| k.trim() == key && v.trim() == "true")
}

fn browser_items(mods: &Value, lines: &str) -> (Vec<Item>, std::collections::HashMap<String, (String, String)>) {
    let mut out = Vec::new();
    // A pack the browser installed: its Modrinth project by its file, for the picture.
    let mut pack_projects = std::collections::HashMap::new();
    for m in mods.as_array().into_iter().flatten() {
        // Packs the browser installed show in the pack list below, with their switches.
        let kind = m.get("kind").map(|k| k.to_string().to_lowercase()).unwrap_or_default();
        if kind.contains("pack") || kind.contains("shader") {
            let file = s(m, "file");
            let name = file.rsplit('/').next().unwrap_or_default().to_owned();
            if !name.is_empty() && !s(m, "project").is_empty() {
                pack_projects.insert(name, (s(m, "project"), s(m, "title")));
            }
            continue;
        }
        let file = s(m, "file");
        // Native mods in `horizon-native-mods/` have their own row (`native_files`) with the
        // `mod.<id>:false` switch the game reads.
        if is_native_file(&file) {
            continue;
        }
        let mod_id = mod_id_from_file(&file).unwrap_or_else(|| s(m, "slug"));
        let modrinth = m.get("source").map(|v| v.to_string().to_lowercase().contains("modrinth")).unwrap_or(false);
        out.push(Item {
            project: Some(s(m, "project")).filter(|p| modrinth && !p.is_empty()),
            what: What::Mod,
            id: s(m, "slug"),
            title: s(m, "title"),
            version: s(m, "number"),
            note: m
                .get("source")
                .map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()))
                .unwrap_or_default(),
            // The list may not say; the game goes by `horizon-mods.txt`, keyed by the mod's id, not its slug.
            on: m.get("enabled").and_then(Value::as_bool).unwrap_or_else(|| enabled_in(lines, &mod_id)),
            path: None,
            icon: None,
            built: false,
        });
    }
    (out, pack_projects)
}

/// Everything installed in Mors' instance but Mors itself.
pub fn installed(cli: &Cli) -> Result<Vec<Item>, String> {
    let mods: Value = serde_json::from_str(&cli.run_quiet(&["mods", "list", "--instance", INSTANCE, "--json"])?)
        .map_err(|e| format!("The mod list did not read: {e}"))?;
    let lines = fs::read_to_string(cli.instance_home().join("horizon-mods.txt")).unwrap_or_default();
    let (mut out, pack_projects) = browser_items(&mods, &lines);
    out.extend(hmods(&cli.instance_home()));
    let packs: Value = serde_json::from_str(&cli.run_quiet(&["packs", "list", "--instance", INSTANCE, "--json"])?)
        .map_err(|e| format!("The pack list did not read: {e}"))?;
    for p in packs.as_array().into_iter().flatten() {
        let known = pack_projects.get(&s(p, "file")).cloned();
        let title = match &known {
            // The pack list names a pack by its file when it has no title of its own.
            Some((_, t)) if !t.is_empty() && s(p, "title") == s(p, "file") => t.clone(),
            _ => s(p, "title"),
        };
        out.push(Item {
            what: What::Pack { shader: s(p, "kind").contains("shader") },
            id: s(p, "file"),
            title,
            version: String::new(),
            note: s(p, "description"),
            on: p.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            path: p.get("path").and_then(Value::as_str).map(Into::into),
            project: known.map(|k| k.0),
            icon: None,
            built: false,
        });
    }
    Ok(out)
}

/// What a catalogue search lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mod,
    Modpack,
    Resource,
    Shader,
    Datapack,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Mod, Kind::Modpack, Kind::Resource, Kind::Shader, Kind::Datapack];

    pub fn arg(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::Modpack => "modpack",
            Kind::Resource => "resource",
            Kind::Shader => "shader",
            Kind::Datapack => "datapack",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Mod => "Mods",
            Kind::Modpack => "Modpacks",
            Kind::Resource => "Resource packs",
            Kind::Shader => "Shaders",
            Kind::Datapack => "Data packs",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Found {
    pub id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub downloads: u64,
    /// Modrinth's Java mods: "Works", "Partly" or "Doesn't run" in Horizon.
    #[serde(default)]
    pub support: Option<String>,
    #[serde(default)]
    pub page: Option<String>,
}

/// The catalogue: `horizon` = Horizon's registry, else Modrinth.
pub fn search(cli: &Cli, kind: Kind, horizon: bool, text: &str) -> Result<Vec<Found>, String> {
    let source = if horizon { "horizon" } else { "modrinth" };
    let mut args = vec!["mods", "search", "--kind", kind.arg(), "--source", source, "--instance", INSTANCE, "--json"];
    if !text.trim().is_empty() {
        args.push(text.trim());
    }
    let out = cli.run_quiet(&args)?;
    serde_json::from_str(&out).map_err(|e| format!("The catalogue's answer did not read: {e}"))
}

pub fn install(cli: &Cli, found: &Found, horizon: bool) -> Result<(), String> {
    let source = if horizon { "horizon" } else { "modrinth" };
    let id = if found.slug.is_empty() { &found.id } else { &found.slug };
    cli.run_quiet(&["mods", "install", id, "--source", source, "--instance", INSTANCE]).map(drop)
}

pub fn switch(cli: &Cli, item: &Item, on: bool) -> Result<(), String> {
    match item.what {
        What::Mod => {
            cli.run_quiet(&["mods", if on { "enable" } else { "disable" }, &item.id, "--instance", INSTANCE]).map(drop)
        }
        What::Pack { shader } => cli
            .run_quiet(&[
                "packs",
                if on { "on" } else { "off" },
                &item.id,
                "--kind",
                kind_arg(shader),
                "--instance",
                INSTANCE,
            ])
            .map(drop),
        What::Hmod => set_line(&cli.instance_home(), &item.id, Some(on)),
        What::Native | What::Built | What::Core => set_line(&cli.instance_home(), &item.id, Some(on)),
    }
}

pub fn remove(cli: &Cli, item: &Item) -> Result<(), String> {
    match item.what {
        What::Mod => cli.run_quiet(&["mods", "remove", &item.id, "--instance", INSTANCE]).map(drop),
        What::Pack { shader } => {
            cli.run_quiet(&["packs", "remove", &item.id, "--kind", kind_arg(shader), "--instance", INSTANCE]).map(drop)
        }
        What::Built | What::Core => Err("It is part of the game's build: it can't be removed alone.".into()),
        What::Native => {
            // Only a plain `.hmod` straight in the native mods folder.
            let home = cli.native_home();
            match item.path.as_ref().filter(|p| {
                p.parent() == Some(home.as_path()) && p.file_name().is_some_and(|n| plain_hmod(&n.to_string_lossy()))
            }) {
                Some(p) => {
                    fs::remove_file(p).map_err(|e| e.to_string())?;
                    // Its switch goes with it, unless another file of the mod (another version) stays.
                    if crate::native::folder_ids(&home).contains(&item.id) {
                        return Ok(());
                    }
                    set_line(&cli.instance_home(), &item.id, None)
                }
                None => Err("This file is not in the native mods folder.".into()),
            }
        }
        What::Hmod => {
            let home = cli.instance_home();
            // Only a file the notes may name: in horizon-mods/, a plain `.hmod`.
            if let Some(p) = item.path.as_ref().filter(|p| {
                p.parent() == Some(home.join("horizon-mods").as_path())
                    && p.file_name().is_some_and(|n| plain_hmod(&n.to_string_lossy()))
            }) {
                fs::remove_file(p).map_err(|e| e.to_string())?;
                let mut notes = notes(&home);
                notes.retain(|file, _| p.file_name().is_none_or(|n| n.to_string_lossy() != file.as_str()));
                save_notes(&home, &notes)?;
            }
            set_line(&home, &item.id, None)
        }
    }
}

/// `packs on/off/remove` take a shader pack only with `--kind shader`.
fn kind_arg(shader: bool) -> &'static str {
    if shader { "shader" } else { "resource" }
}

/// The resource and shader packs' files, whether each is on, and whether it is a shader pack.
pub fn pack_files(cli: &Cli) -> Result<Vec<(String, bool, bool)>, String> {
    let packs: Value = serde_json::from_str(&cli.run_quiet(&["packs", "list", "--instance", INSTANCE, "--json"])?)
        .map_err(|e| format!("The pack list did not read: {e}"))?;
    Ok(packs
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            (s(p, "file"), p.get("enabled").and_then(Value::as_bool).unwrap_or(false), s(p, "kind").contains("shader"))
        })
        .collect())
}

/// Turns on the packs that came since `before` (an install leaves a pack off, so it would do
/// nothing in the game).
pub fn turn_on_new_packs(cli: &Cli, before: &[(String, bool, bool)]) -> Result<(), String> {
    for (file, on, shader) in pack_files(cli)? {
        if !on && !before.iter().any(|(f, _, _)| f == &file) {
            cli.run_quiet(&["packs", "on", &file, "--kind", kind_arg(shader), "--instance", INSTANCE])?;
        }
    }
    Ok(())
}

/// Puts a pack file in and turns it on.
pub fn add_pack(cli: &Cli, file: &Path) -> Result<(), String> {
    let before = pack_files(cli)?;
    cli.run_quiet(&["packs", "add", &file.to_string_lossy(), "--instance", INSTANCE])?;
    turn_on_new_packs(cli, &before)
}

/// A mod id as `horizon-mods.txt` takes it: letters, digits, `_ . -` (no `:` or line breaks).
pub fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

/// A `.hmod` file's own name in `horizon-mods/`: one plain component, not hidden.
pub(crate) fn plain_hmod(name: &str) -> bool {
    !name.starts_with('.')
        && name.ends_with(".hmod")
        && Path::new(name).file_name().is_some_and(|f| f == name)
        && !name.contains("..")
}

/// What the launcher knows of the `.hmod` files it put in (their names are the authors').
#[derive(Clone, Debug, Serialize, Deserialize)]
struct HmodNote {
    id: String,
    title: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    icon: Option<String>,
}

const NOTES: &str = "horizon-mods/.mors-launcher.json";

fn notes(home: &Path) -> BTreeMap<String, HmodNote> {
    fs::read(home.join(NOTES)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_notes(home: &Path, notes: &BTreeMap<String, HmodNote>) -> Result<(), String> {
    fs::write(home.join(NOTES), serde_json::to_vec_pretty(notes).unwrap_or_default()).map_err(|e| e.to_string())
}

const BARITONE_ICON: &[u8] = include_bytes!("../../mods/icons/baritone.png");

/// The native mods compiled into the build `build` (in `versions`), Mors itself left out: its
/// own row is above the list. Core built-in mods (`baritone`) come first as [`What::Core`].
pub fn built_in(versions: &Path, build: &str, off: &std::collections::HashSet<String>) -> Vec<Item> {
    if build.is_empty() || build.contains(['/', '\\']) || build.starts_with('.') {
        return Vec::new();
    }
    let build_dir = versions.join(build);
    let Ok(text) = fs::read_to_string(build_dir.join("native-mods.json")) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    let mut list: Vec<Item> = v
        .get("mods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|m| (s(m, "id"), s(m, "version")))
        .filter(|(id, _)| !id.is_empty() && id != "mors")
        .map(|(id, version)| {
            let core = crate::native::is_core(&id);
            let icon = (id == "baritone")
                .then(|| {
                    let dir = versions.parent().unwrap_or(versions).join(".mors-icons");
                    fs::create_dir_all(&dir).ok()?;
                    let file = dir.join("baritone.png");
                    (fs::read(&file).ok().as_deref() == Some(BARITONE_ICON) || fs::write(&file, BARITONE_ICON).is_ok())
                        .then(|| format!("file:{}", file.display()))
                })
                .flatten();
            let note = if id == "baritone" {
                "Pathfinder for Horizon: walks, mines, follows, explores, builds, farms and flies an elytra (/b help)."
                    .into()
            } else {
                String::new()
            };
            Item {
                what: if core { What::Core } else { What::Built },
                title: built_title(&id),
                on: !off.contains(&id),
                id,
                version,
                note,
                path: core.then(|| build_dir.clone()),
                project: None,
                icon,
                built: true,
            }
        })
        .collect();
    list.sort_by_key(|i| (i.what != What::Core, i.title.to_lowercase()));
    list
}

/// The ids of the native mods the player turned off (`mod.<id>:false` in `horizon-mods.txt`): the
/// game lets them rest, and a Build leaves them out.
pub fn disabled_ids(home: &Path) -> std::collections::HashSet<String> {
    fs::read_to_string(home.join("horizon-mods.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(':'))
        .filter(|(_, v)| v.trim() == "false")
        .filter_map(|(k, _)| k.trim().strip_prefix("mod.").map(str::to_owned))
        .collect()
}

/// The native `.hmod` files in `native_home` (`horizon-native-mods/`): each with its switch
/// (`off`: the ones turned off) and whether the build Mors plays holds it (one added since waits for
/// a Build).
pub fn native_files(
    native_home: &Path,
    versions: &Path,
    playing: &str,
    off: &std::collections::HashSet<String>,
) -> Vec<Item> {
    // Built means this version is: a new file of a mod the build holds at another version waits for a Build.
    let built = crate::native::built_versions(versions, playing);
    let mut out: Vec<Item> = fs::read_dir(native_home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !plain_hmod(&name) {
                return None;
            }
            let p = crate::native::read(&e.path()).ok().filter(|p| p.native && !crate::native::is_core(&p.id))?;
            // The mod's own picture, kept beside the folder (never inside it: the game reads that one).
            let icon = p.icon.as_ref().and_then(|bytes| {
                let dir = native_home.parent()?.join(".mors-icons");
                fs::create_dir_all(&dir).ok()?;
                let file = dir.join(format!("{}-{}.png", p.id, p.version));
                (fs::read(&file).ok().as_deref() == Some(bytes.as_slice()) || fs::write(&file, bytes).is_ok())
                    .then(|| format!("file:{}", file.display()))
            });
            Some(Item {
                what: What::Native,
                title: if p.name.is_empty() { p.id.clone() } else { p.name },
                on: !off.contains(&p.id),
                built: built.get(&p.id).is_some_and(|v| *v == p.version),
                id: p.id,
                version: p.version,
                note: p.description,
                path: Some(e.path()),
                project: None,
                icon,
            })
        })
        .collect();
    out.sort_by_key(|a| a.title.to_lowercase());
    out
}

/// A `.hmod` without native code dropped in the native mods folder belongs in `horizon-mods/`:
/// moved there and turned on, as the registry's are. A file that does not read stays where it is.
pub fn adopt_content(cli: &Cli) {
    let home = cli.native_home();
    for e in fs::read_dir(&home).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !plain_hmod(&name) {
            continue;
        }
        let Ok(p) = crate::native::read(&e.path()) else { continue };
        if p.native || !plain_id(&p.id) {
            continue;
        }
        let title = if p.name.is_empty() { p.id.clone() } else { p.name.clone() };
        if add_hmod(cli, &e.path(), &p.id, &title, &p.version, None).is_ok() {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Puts a native `.hmod` in the native mods folder, where Build picks it up. Another file of the
/// same mod (an older or other version) goes: the new one takes its place, its switch stays.
/// A file of that name already there is replaced only when it is the same mod: the player may
/// have put it there. Returns the files it replaced.
pub fn add_native(cli: &Cli, file: &Path) -> Result<Vec<String>, String> {
    let name = file.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
    if !plain_hmod(&name) {
        return Err("Its file's name is not one the launcher takes.".into());
    }
    let id = crate::native::read(file)?.id;
    if crate::native::is_core(&id) {
        return Err(format!("{} comes built into Mors already.", built_title(&id)));
    }
    let home = cli.native_home();
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let to = home.join(&name);
    // A mod new to the folder starts on: a switch left from an earlier life (or the one a ready build rested it
    // with) would keep it out of the next build.
    let fresh = !fs::read_dir(&home)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| crate::native::read(&e.path()).is_ok_and(|p| p.native && p.id == id));
    if fresh {
        clear_switch(&cli.instance_home(), &id)?;
    }
    if to.exists() {
        let same = fs::read(&to).ok().zip(fs::read(file).ok()).is_some_and(|(a, b)| a == b);
        let same_mod = crate::native::read(&to).is_ok_and(|p| p.id == id);
        if !same && !same_mod {
            return Err("A different file of this name is already in the native mods folder. Delete it first.".into());
        }
    }
    if fs::canonicalize(file).ok() != fs::canonicalize(&to).ok() {
        // Through a temporary name, so a copy cut short leaves no broken mod behind.
        let part = home.join(format!(".{name}.part"));
        fs::copy(file, &part).map_err(|e| e.to_string())?;
        fs::rename(&part, &to).map_err(|e| e.to_string())?;
    }
    let mut replaced = Vec::new();
    for e in fs::read_dir(&home).into_iter().flatten().flatten() {
        let other = e.file_name().to_string_lossy().into_owned();
        if other != name
            && plain_hmod(&other)
            && crate::native::read(&e.path()).is_ok_and(|p| p.native && p.id == id)
            && fs::remove_file(e.path()).is_ok()
        {
            replaced.push(other);
        }
    }
    Ok(replaced)
}

/// A built-in mod's name: the known ones by name, else its id.
fn built_title(id: &str) -> String {
    match id {
        "baritone" => "Baritone".into(),
        _ => id.into(),
    }
}

pub fn hmods(home: &Path) -> Vec<Item> {
    let lines = fs::read_to_string(home.join("horizon-mods.txt")).unwrap_or_default();
    notes(home)
        .into_iter()
        .filter(|(file, n)| plain_hmod(file) && plain_id(&n.id))
        .filter_map(|(file, n)| {
            let path = home.join("horizon-mods").join(&file);
            path.is_file().then(|| Item {
                what: What::Hmod,
                on: lines.lines().any(|l| l.trim() == format!("mod.{}:true", n.id)),
                id: n.id,
                title: n.title,
                version: n.version,
                note: String::new(),
                path: Some(path),
                project: None,
                icon: n.icon,
                built: false,
            })
        })
        .collect()
}

/// Puts a `.hmod` in `horizon-mods/` and turns it on (`mod.<id>:true`), as the game's docs say.
pub fn add_hmod(
    cli: &Cli,
    file: &Path,
    id: &str,
    title: &str,
    version: &str,
    icon: Option<String>,
) -> Result<(), String> {
    let home = cli.instance_home();
    let name = file.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
    if !plain_hmod(&name) || !plain_id(id) {
        return Err("The registry names this mod in a way the launcher doesn't take.".into());
    }
    fs::create_dir_all(home.join("horizon-mods")).map_err(|e| e.to_string())?;
    fs::copy(file, home.join("horizon-mods").join(&name)).map_err(|e| e.to_string())?;
    let mut n = notes(&home);
    // Another file of the same mod (an older version) goes: the new one takes its place.
    let old: Vec<String> =
        n.iter().filter(|(f, note)| note.id == id && **f != name && plain_hmod(f)).map(|(f, _)| f.clone()).collect();
    for f in old {
        let _ = fs::remove_file(home.join("horizon-mods").join(&f));
        n.remove(&f);
    }
    n.insert(name, HmodNote { id: id.into(), title: title.into(), version: version.into(), icon });
    save_notes(&home, &n)?;
    set_line(&home, id, Some(true))
}

/// Sets (or with None removes) a mod's line in `horizon-mods.txt`.
/// Turns a native mod on or off for the instance.
pub fn set_switch(cli: &Cli, id: &str, on: bool) -> Result<(), String> {
    set_line(&cli.instance_home(), id, Some(on))
}

pub fn clear_switch(home: &Path, id: &str) -> Result<(), String> {
    set_line(home, id, None)
}

fn set_line(home: &Path, id: &str, on: Option<bool>) -> Result<(), String> {
    if !plain_id(id) {
        return Err("This mod's id is not one the launcher writes.".into());
    }
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let path = home.join("horizon-mods.txt");
    let old = fs::read_to_string(&path).unwrap_or_default();
    let key = format!("mod.{id}");
    let mut lines: Vec<String> =
        old.lines().filter(|l| l.split_once(':').is_none_or(|(k, _)| k.trim() != key)).map(str::to_owned).collect();
    if let Some(on) = on {
        lines.push(format!("{key}:{on}"));
    }
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    fs::write(&path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_files_are_plain() {
        assert!(plain_id("additional_lights"));
        assert!(!plain_id("x:true\nmod.y"));
        assert!(!plain_id(""));
        assert!(plain_hmod("clumps.hmod"));
        assert!(!plain_hmod(".mors-launcher.json"));
        assert!(!plain_hmod("../x.hmod"));
        assert!(!plain_hmod("a/b.hmod"));
        assert!(!plain_hmod("x.zip"));
    }

    fn hmod(path: &Path, toml: &str) {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        z.start_file("horizon-mod.toml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(toml.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn a_new_version_dropped_in_replaces_the_old_one() {
        let dir = std::env::temp_dir().join(format!("mors-replace-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cli = Cli::new("horizon".into(), &crate::home::Home::at(&dir));
        let (native, from) = (cli.native_home(), dir.join("downloads"));
        fs::create_dir_all(&native).unwrap();
        fs::create_dir_all(&from).unwrap();
        hmod(&native.join("emi-0.0.1.hmod"), "id = \"emi\"\nversion = \"0.0.1\"\n[native]\n");
        hmod(&native.join("other.hmod"), "id = \"other_mod\"\n[native]\n");
        set_line(&cli.instance_home(), "emi", Some(false)).unwrap();
        hmod(&from.join("emi-0.1.0.hmod"), "id = \"emi\"\nversion = \"0.1.0\"\n[native]\n");
        assert_eq!(add_native(&cli, &from.join("emi-0.1.0.hmod")).unwrap(), vec!["emi-0.0.1.hmod".to_owned()]);
        assert!(native.join("emi-0.1.0.hmod").is_file() && !native.join("emi-0.0.1.hmod").exists());
        assert!(native.join("other.hmod").is_file());
        // Its switch stays as the player set it.
        assert!(disabled_ids(&cli.instance_home()).contains("emi"));
        // The same name holding another mod is not overwritten.
        hmod(&from.join("other.hmod"), "id = \"another\"\n[native]\n");
        assert!(add_native(&cli, &from.join("other.hmod")).is_err());
        // Core built-in mods cannot be added as loose `.hmod` files.
        hmod(&from.join("baritone.hmod"), "id = \"baritone\"\n[native]\n");
        assert!(add_native(&cli, &from.join("baritone.hmod")).is_err());
        // A mod new to the folder starts on, whatever switch was left for it (a ready build rests the mods
        // the player did not have); one already there keeps its switch.
        set_line(&cli.instance_home(), "newcomer", Some(false)).unwrap();
        hmod(&from.join("newcomer.hmod"), "id = \"newcomer\"\n[native]\n");
        add_native(&cli, &from.join("newcomer.hmod")).unwrap();
        assert!(!disabled_ids(&cli.instance_home()).contains("newcomer"));
        set_line(&cli.instance_home(), "newcomer", Some(false)).unwrap();
        add_native(&cli, &from.join("newcomer.hmod")).unwrap();
        assert!(disabled_ids(&cli.instance_home()).contains("newcomer"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn turned_off_native_mods_are_read_from_the_list() {
        let dir = std::env::temp_dir().join(format!("mors-off-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("horizon-mods.txt"), "mod.a:true\nmod.b:false\nzoom:true\nmod.c: false \n").unwrap();
        let off = disabled_ids(&dir);
        assert!(off.contains("b") && off.contains("c") && !off.contains("a") && off.len() == 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn browser_mod_switch_follows_file_mod_id_and_skips_native_duplicates() {
        let list = serde_json::json!([
            {
                "source": "modrinth",
                "project": "w4an97C2",
                "slug": "macaws-lights-and-lamps",
                "title": "Macaw's Lights and Lamps",
                "kind": "mod",
                "number": "1.1.5",
                "file": "horizon-mods/mcwlights"
            },
            {
                "source": "horizon",
                "project": "clumps",
                "slug": "clumps-pack",
                "title": "Clumps",
                "kind": "mod",
                "number": "1.0.0",
                "file": "horizon-mods/clumps.hmod"
            },
            {
                "source": "horizon",
                "project": "dynamictrees",
                "slug": "dynamictrees",
                "title": "Dynamic Trees",
                "kind": "mod",
                "number": "0.1.38",
                "file": "horizon-native-mods/dynamictrees.hmod"
            }
        ]);
        // `mcwlights` is on in `horizon-mods.txt` even though its Modrinth slug differs.
        let (items, _) = browser_items(&list, "mod.mcwlights:true\nmod.clumps:false\n");
        assert_eq!(items.len(), 2, "native mod in horizon-native-mods/ is left to native_files");
        assert_eq!(items[0].id, "macaws-lights-and-lamps");
        assert!(items[0].on);
        assert_eq!(items[1].id, "clumps-pack");
        assert!(!items[1].on);
        // Once disabled (line removed), it reads as off.
        let (items, _) = browser_items(&list, "");
        assert!(!items[0].on);
    }

    #[test]
    fn set_line_creates_a_missing_instance_folder() {
        let dir = std::env::temp_dir().join(format!("mors-mkdir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let nested = dir.join("instances/mors");
        set_line(&nested, "baritone", Some(false)).unwrap();
        assert!(disabled_ids(&nested).contains("baritone"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mods_line_is_set_once_and_removed() {
        let dir = std::env::temp_dir().join(format!("mors-hmod-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("horizon-mods.txt"), "mod.other:true\nmod.x:false\n").unwrap();
        set_line(&dir, "x", Some(true)).unwrap();
        assert_eq!(fs::read_to_string(dir.join("horizon-mods.txt")).unwrap(), "mod.other:true\nmod.x:true\n");
        set_line(&dir, "x", None).unwrap();
        assert_eq!(fs::read_to_string(dir.join("horizon-mods.txt")).unwrap(), "mod.other:true\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn baritone_in_build_is_classified_as_core_with_live_switch() {
        let dir = std::env::temp_dir().join(format!("mors-core-built-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let versions = dir.join("versions");
        fs::create_dir_all(versions.join("b1")).unwrap();
        fs::write(
            versions.join("b1/native-mods.json"),
            r#"{"mods":[{"id":"mors","version":"0.18.0"},{"id":"baritone","version":"0.3.3"},{"id":"orphan","version":"1.0.0"}]}"#,
        )
        .unwrap();
        let off: std::collections::HashSet<String> = ["baritone".to_owned()].into();
        let list = built_in(&versions, "b1", &off);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "baritone");
        assert_eq!(list[0].what, What::Core);
        assert!(!list[0].on);
        assert!(list[0].icon.is_some());
        assert_eq!(list[1].id, "orphan");
        assert_eq!(list[1].what, What::Built);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tag_says_what_sets_a_mod_apart() {
        let item = |what, project: Option<&str>| Item {
            what,
            id: "x".into(),
            title: "X".into(),
            version: String::new(),
            note: String::new(),
            on: true,
            path: None,
            project: project.map(str::to_owned),
            icon: None,
            built: false,
        };
        assert_eq!(Tag::of(&item(What::Core, None)), None);
        assert_eq!(Tag::of(&item(What::Native, None)), Some(Tag::Native));
        assert_eq!(Tag::of(&item(What::Built, None)), Some(Tag::Native));
        assert_eq!(Tag::of(&item(What::Mod, Some("p"))), Some(Tag::Ported));
        // From Horizon's registry: made for Horizon, nothing to warn of.
        assert_eq!(Tag::of(&item(What::Mod, None)), None);
        assert_eq!(Tag::of(&item(What::Hmod, None)), None);
        assert_eq!(Tag::of(&item(What::Pack { shader: false }, Some("p"))), None);
    }
}
