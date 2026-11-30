//! Mods and packs in Mors' instance, through Horizon's program: what is installed (browser mods,
//! resource and shader packs), the catalogue (Horizon's registry and Modrinth), installing,
//! switching and removing.

use crate::cli::{Cli, INSTANCE};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Installed from the catalogue (`mods list`): switched with `mods enable/disable`.
    Mod,
    /// A resource or shader pack (`packs list`): switched with `packs on/off`.
    Pack { shader: bool },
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
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Everything installed in Mors' instance but Mors itself.
pub fn installed(cli: &Cli) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    let mods: Value = serde_json::from_str(&cli.run_quiet(&["mods", "list", "--instance", INSTANCE, "--json"])?)
        .map_err(|e| format!("The mod list did not read: {e}"))?;
    for m in mods.as_array().into_iter().flatten() {
        // Packs the browser installed show in the pack list below, with their switches.
        let kind = m.get("kind").map(|k| k.to_string().to_lowercase()).unwrap_or_default();
        if kind.contains("pack") || kind.contains("shader") {
            continue;
        }
        let modrinth = m.get("source").map(|v| v.to_string().to_lowercase().contains("modrinth")).unwrap_or(false);
        out.push(Item {
            project: Some(s(m, "project")).filter(|p| modrinth && !p.is_empty()),
            what: What::Mod,
            id: s(m, "slug"),
            title: s(m, "title"),
            version: s(m, "number"),
            note: m.get("source").map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())).unwrap_or_default(),
            on: m.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            path: None,
        });
    }
    let packs: Value = serde_json::from_str(&cli.run_quiet(&["packs", "list", "--instance", INSTANCE, "--json"])?)
        .map_err(|e| format!("The pack list did not read: {e}"))?;
    for p in packs.as_array().into_iter().flatten() {
        out.push(Item {
            what: What::Pack { shader: s(p, "kind").contains("shader") },
            id: s(p, "file"),
            title: s(p, "title"),
            version: String::new(),
            note: s(p, "description"),
            on: p.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            path: p.get("path").and_then(Value::as_str).map(Into::into),
            project: None,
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
        What::Mod => cli.run_quiet(&["mods", if on { "enable" } else { "disable" }, &item.id, "--instance", INSTANCE]),
        What::Pack { .. } => cli.run_quiet(&["packs", if on { "on" } else { "off" }, &item.id, "--instance", INSTANCE]),
    }
    .map(drop)
}

pub fn remove(cli: &Cli, item: &Item) -> Result<(), String> {
    match item.what {
        What::Mod => cli.run_quiet(&["mods", "remove", &item.id, "--instance", INSTANCE]),
        What::Pack { .. } => cli.run_quiet(&["packs", "remove", &item.id, "--instance", INSTANCE]),
    }
    .map(drop)
}
