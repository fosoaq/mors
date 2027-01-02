//! What the Content page browses and manages beside the mods: Modrinth's catalogue (searched
//! directly for its pictures, counts, sorting and pages; installs still go through Horizon's
//! program, which checks every file), the instance's worlds and its server list, and the pictures
//! (project icons) kept on disk.

use crate::cli::{Cli, INSTANCE};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const API: &str = "https://api.modrinth.com/v2";
/// The default Minecraft version when no Mors build is installed yet.
pub const DEFAULT_GAME: &str = "26.4.1";
/// Backwards-compatible alias for the default Minecraft version.
pub const GAME: &str = DEFAULT_GAME;

fn agent() -> Result<ureq::Agent, String> {
    crate::net::agent(
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .user_agent(&format!("mors-launcher/{} (Mors, a Horizon client)", env!("CARGO_PKG_VERSION"))),
    )
}

fn get(url: &str) -> Result<Value, String> {
    match agent()?.get(url).call() {
        Ok(r) => r.into_json().map_err(|e| format!("Modrinth's answer did not read: {e}")),
        Err(ureq::Error::Status(code, _)) => Err(format!("Modrinth answered {code}. Try again later.")),
        Err(_) => Err("Could not reach Modrinth. Check your internet connection.".into()),
    }
}

/// What the catalogue lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mod,
    Resource,
    Shader,
    Datapack,
}

impl Kind {
    fn project_type(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::Resource => "resourcepack",
            Kind::Shader => "shader",
            Kind::Datapack => "datapack",
        }
    }

    /// Horizon's program's `--kind`.
    pub fn cli(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::Resource => "resource",
            Kind::Shader => "shader",
            Kind::Datapack => "datapack",
        }
    }
}

/// Modrinth's orders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl Sort {
    pub const ALL: [Sort; 5] = [Sort::Relevance, Sort::Downloads, Sort::Follows, Sort::Newest, Sort::Updated];

    fn index(self) -> &'static str {
        match self {
            Sort::Relevance => "relevance",
            Sort::Downloads => "downloads",
            Sort::Follows => "follows",
            Sort::Newest => "newest",
            Sort::Updated => "updated",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sort::Relevance => "Relevance",
            Sort::Downloads => "Downloads",
            Sort::Follows => "Followers",
            Sort::Newest => "Newest",
            Sort::Updated => "Recently updated",
        }
    }
}

/// Loaders and platforms Modrinth lists among a project's categories: not shown as categories.
const LOADERS: &[&str] = &[
    "fabric",
    "forge",
    "neoforge",
    "quilt",
    "iris",
    "optifine",
    "minecraft",
    "bukkit",
    "spigot",
    "paper",
    "purpur",
    "folia",
    "sponge",
    "velocity",
    "bungeecord",
    "waterfall",
    "datapack",
    "liteloader",
    "modloader",
    "rift",
    "babric",
    "bta-babric",
    "java-agent",
    "legacy-fabric",
    "nilloader",
    "ornithe",
    "canvas",
    "vanilla",
    "geyser",
];

/// One search hit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub author: String,
    pub downloads: u64,
    pub follows: u64,
    pub icon: Option<String>,
    /// `2026-11-30T…`.
    pub updated: String,
    pub categories: Vec<String>,
    /// Modrinth's page.
    pub page: String,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub hits: Vec<Hit>,
    pub total: u64,
}

/// A search like Horizon's own browser makes it: made for Horizon's Minecraft (unless
/// `everything`), mods the server needs too (client-only ones almost never run), the loaders
/// Horizon ports from.
#[allow(clippy::too_many_arguments)]
pub fn search(
    kind: Kind,
    text: &str,
    sort: Sort,
    category: Option<&str>,
    everything: bool,
    game: &str,
    offset: u64,
    limit: u64,
) -> Result<Page, String> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", kind.project_type())]];
    if !everything && matches!(kind, Kind::Mod | Kind::Resource | Kind::Datapack) {
        facets.push(vec![format!("versions:{game}")]);
        if kind == Kind::Mod {
            facets.push(vec!["server_side:required".into()]);
        }
    }
    if kind == Kind::Resource && !everything {
        facets.push(vec!["categories!=modded".into()]);
    }
    match kind {
        Kind::Mod => {
            facets.push(["neoforge", "fabric", "forge", "quilt"].iter().map(|l| format!("categories:{l}")).collect())
        }
        Kind::Shader => facets.push(["iris", "optifine"].iter().map(|l| format!("categories:{l}")).collect()),
        _ => {}
    }
    if let Some(c) = category {
        facets.push(vec![format!("categories:{c}")]);
    }
    let sort = if text.trim().is_empty() && sort == Sort::Relevance { Sort::Downloads } else { sort };
    let mut url = format!(
        "{API}/search?facets={}&index={}&offset={offset}&limit={}",
        encode(&serde_json::to_string(&facets).unwrap_or_default()),
        sort.index(),
        limit.clamp(1, 100)
    );
    if !text.trim().is_empty() {
        url.push_str("&query=");
        url.push_str(&encode(text.trim()));
    }
    let v = get(&url)?;
    let hits = v["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| {
            let slug = s(&h["slug"]);
            Hit {
                id: s(&h["project_id"]),
                page: format!("https://modrinth.com/{}/{slug}", h["project_type"].as_str().unwrap_or("mod")),
                slug,
                title: s(&h["title"]),
                summary: s(&h["description"]),
                author: s(&h["author"]),
                downloads: h["downloads"].as_u64().unwrap_or(0),
                follows: h["follows"].as_u64().unwrap_or(0),
                icon: h["icon_url"].as_str().filter(|u| !u.is_empty()).map(str::to_owned),
                updated: s(&h["date_modified"]),
                categories: strings(&h["display_categories"])
                    .into_iter()
                    .filter(|c| !LOADERS.contains(&c.as_str()))
                    .collect(),
            }
        })
        .collect();
    Ok(Page { hits, total: v["total_hits"].as_u64().unwrap_or(0) })
}

/// Modrinth's categories for a kind (`adventure`, `optimization`…), for the filter.
pub fn categories(kind: Kind) -> Result<Vec<String>, String> {
    let v = get(&format!("{API}/tag/category"))?;
    let mut out: Vec<String> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            c["project_type"].as_str() == Some(kind.project_type()) && c["header"].as_str() == Some("categories")
        })
        .map(|c| s(&c["name"]))
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// A project as its page shows it.
#[derive(Clone, Debug, Default)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub icon: Option<String>,
    pub downloads: u64,
    pub follows: u64,
    pub updated: String,
    pub published: String,
    pub license: String,
    pub categories: Vec<String>,
    pub versions: Vec<String>,
    pub gallery: Vec<String>,
    pub links: Vec<(&'static str, String)>,
    pub page: String,
}

pub fn project(id: &str) -> Result<Project, String> {
    let id: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    let p = get(&format!("{API}/project/{id}"))?;
    let slug = s(&p["slug"]);
    let mut links = Vec::new();
    for (key, name) in
        [("source_url", "Source code"), ("issues_url", "Issues"), ("wiki_url", "Wiki"), ("discord_url", "Discord")]
    {
        if let Some(u) = p[key].as_str().filter(|u| u.starts_with("https://")) {
            links.push((name, u.to_owned()));
        }
    }
    let mut gallery: Vec<(bool, String)> = p["gallery"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| Some((g["featured"].as_bool().unwrap_or(false), g["url"].as_str()?.to_owned())))
        .collect();
    gallery.sort_by_key(|(featured, _)| !featured);
    let versions = strings(&p["game_versions"]);
    Ok(Project {
        id: s(&p["id"]),
        page: format!("https://modrinth.com/{}/{slug}", p["project_type"].as_str().unwrap_or("mod")),
        slug,
        title: s(&p["title"]),
        summary: s(&p["description"]),
        body: s(&p["body"]),
        icon: p["icon_url"].as_str().filter(|u| !u.is_empty()).map(str::to_owned),
        downloads: p["downloads"].as_u64().unwrap_or(0),
        follows: p["followers"].as_u64().unwrap_or(0),
        updated: s(&p["updated"]),
        published: s(&p["published"]),
        license: p["license"]["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .map_or_else(|| s(&p["license"]["id"]), str::to_owned),
        categories: strings(&p["categories"]),
        versions: versions.into_iter().rev().take(6).collect(),
        gallery: gallery.into_iter().map(|(_, u)| u).take(4).collect(),
        links,
    })
}

/// Several projects' icons at once (installed rows): id → icon address.
pub fn icons_of(ids: &[String]) -> Vec<(String, String)> {
    if ids.is_empty() {
        return Vec::new();
    }
    let list = serde_json::to_string(ids).unwrap_or_default();
    let Ok(v) = get(&format!("{API}/projects?ids={}", encode(&list))) else { return Vec::new() };
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((s(&p["id"]), p["icon_url"].as_str().filter(|u| !u.is_empty())?.to_owned())))
        .collect()
}

/// A picture from the web (Modrinth's CDN), kept in `cache` by its address' hash.
pub fn picture(cache: &Path, url: &str) -> Option<Vec<u8>> {
    // A file the launcher itself wrote (a native mod's icon).
    if let Some(path) = url.strip_prefix("file:") {
        let meta = fs::metadata(path).ok()?;
        return (meta.len() <= 256 << 10).then(|| fs::read(path).ok()).flatten();
    }
    if !url.starts_with("https://") {
        return None;
    }
    let name = format!("{:x}", Sha256::digest(url.as_bytes()));
    let file = cache.join(&name[..32]);
    if let Ok(bytes) = fs::read(&file) {
        return Some(bytes);
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(agent().ok()?.get(url).call().ok()?.into_reader(), 8 << 20),
        &mut bytes,
    )
    .ok()?;
    let _ = fs::create_dir_all(cache);
    let _ = fs::write(&file, &bytes);
    Some(bytes)
}

/// A picture's format by its first bytes.
pub fn format_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, ..] => Some("jpeg"),
        [b'G', b'I', b'F', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        [b'<', ..] => Some("svg"),
        _ => None,
    }
}

/// Markdown (and the HTML Modrinth pages hold) as plain blocks: headings, paragraphs, list items.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(String),
    Para(String),
    Item(String),
}

/// What a release's notes say changed. A release page may open with things only its visitors need
/// (what to download, how to install); the launcher's reader has done both. With a "What's new"
/// heading, that section alone, without the heading (the card has its own), up to the next one of
/// its rank; without it, the notes whole.
pub fn changes(notes: &str) -> String {
    let rank = |l: &str| l.trim_start().chars().take_while(|&c| c == '#').count();
    let mut lines = notes.lines();
    let found = lines.by_ref().find(|l| {
        rank(l) > 0
            && l.trim_start()
                .trim_start_matches('#')
                .trim()
                .to_lowercase()
                .replace('\u{2019}', "'")
                .starts_with("what's new")
    });
    match found {
        Some(heading) => {
            let top = rank(heading);
            lines.take_while(|l| !(1..=top).contains(&rank(l))).collect::<Vec<_>>().join("\n")
        }
        None => notes.to_owned(),
    }
}

pub fn blocks(markdown: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, out: &mut Vec<Block>| {
        let p = clean(para);
        if !p.is_empty() {
            out.push(Block::Para(p));
        }
        para.clear();
    };
    for line in markdown.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("---") || l.starts_with("```") {
            flush(&mut para, &mut out);
            continue;
        }
        if let Some(h) = l.strip_prefix('#') {
            flush(&mut para, &mut out);
            let h = clean(h.trim_start_matches('#'));
            if !h.is_empty() {
                out.push(Block::Heading(h));
            }
        } else if let Some(item) =
            l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).or_else(|| l.strip_prefix("+ "))
        {
            flush(&mut para, &mut out);
            let item = clean(item);
            if !item.is_empty() {
                out.push(Block::Item(item));
            }
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(l);
        }
    }
    flush(&mut para, &mut out);
    out.truncate(80);
    out
}

/// One line of markdown as plain words: pictures, tags and link targets out, the link words kept.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '<' {
            // An HTML tag: skipped whole.
            while i < chars.len() && chars[i] != '>' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == '!' && chars.get(i + 1) == Some(&'[') {
            // A picture: skipped with its address.
            while i < chars.len() && chars[i] != ')' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == ']' && chars.get(i + 1) == Some(&'(') {
            while i < chars.len() && chars[i] != ')' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if matches!(c, '[' | '*' | '_' | '`' | '>') {
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------- worlds and servers, through Horizon's program ----------

#[derive(Clone, Debug, Default, Deserialize)]
pub struct World {
    pub folder: String,
    pub name: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub last_played_ms: u64,
    #[serde(default)]
    pub size: u64,
    pub path: PathBuf,
    #[serde(default)]
    pub icon: Option<PathBuf>,
}

pub fn worlds(cli: &Cli) -> Result<Vec<World>, String> {
    let out = cli.run_quiet(&["worlds", "list", "--instance", INSTANCE, "--json"])?;
    serde_json::from_str(&out).map_err(|e| format!("The world list did not read: {e}"))
}

/// `backup`, `copy` or `delete` (to the trash) a world.
pub fn world_do(cli: &Cli, what: &str, folder: &str) -> Result<String, String> {
    cli.run_quiet(&["worlds", what, folder, "--instance", INSTANCE])
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Datapack {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
}

pub fn datapacks(cli: &Cli, world: &str) -> Result<Vec<Datapack>, String> {
    let out = cli.run_quiet(&["worlds", "datapack-list", world, "--instance", INSTANCE, "--json"])?;
    let v: Value = serde_json::from_str(&out).map_err(|e| format!("The data pack list did not read: {e}"))?;
    let list = v.as_array().cloned().or_else(|| v["packs"].as_array().cloned()).unwrap_or_default();
    Ok(list
        .iter()
        .map(|p| Datapack {
            file: s(&p["file"]),
            name: p["name"].as_str().or(p["title"].as_str()).map_or_else(|| s(&p["file"]), str::to_owned),
            enabled: p["enabled"].as_bool().unwrap_or(true),
        })
        .collect())
}

pub fn datapack_remove(cli: &Cli, world: &str, file: &str) -> Result<(), String> {
    cli.run_quiet(&["worlds", "datapack-remove", world, file, "--instance", INSTANCE]).map(drop)
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Server {
    pub name: String,
    pub address: String,
}

pub fn servers(cli: &Cli) -> Result<Vec<Server>, String> {
    let out = cli.run_quiet(&["multiplayer", "list", "--instance", INSTANCE, "--json"])?;
    serde_json::from_str(&out).map_err(|e| format!("The server list did not read: {e}"))
}

pub fn server_add(cli: &Cli, name: &str, address: &str) -> Result<(), String> {
    let mut args = vec!["multiplayer", "add", address, "--instance", INSTANCE];
    if !name.trim().is_empty() {
        args.extend(["--name", name.trim()]);
    }
    cli.run_quiet(&args).map(drop)
}

/// Removes the server at `position` (from 1, as the list shows).
pub fn server_remove(cli: &Cli, position: usize) -> Result<(), String> {
    cli.run_quiet(&["multiplayer", "remove", &position.to_string(), "--instance", INSTANCE]).map(drop)
}

/// Installs a Modrinth project (into `world` for a data pack).
pub fn install(cli: &Cli, slug_or_id: &str, horizon: bool, world: Option<&str>) -> Result<(), String> {
    let source = if horizon { "horizon" } else { "modrinth" };
    let mut args = vec!["mods", "install", slug_or_id, "--source", source, "--instance", INSTANCE];
    if let Some(w) = world {
        args.extend(["--world", w]);
    }
    cli.run_quiet(&args).map(drop)
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).collect()
}

/// Percent-encoding for a query value.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_shows_only_what_changed() {
        let page =
            "## Download\n| a | b |\n\n## What\u{2019}s new in 1.2\n\nBetter.\n### Fixes\n- one\n\n## Checksums\nabc";
        assert_eq!(changes(page), "\nBetter.\n### Fixes\n- one\n");
        // The older releases have no such heading.
        assert_eq!(changes("2 new modules:\n- one"), "2 new modules:\n- one");
    }

    #[test]
    fn markdown_reads_as_plain_blocks() {
        let b = blocks(
            "# Hello **world**\n\nSome [link](https://x) and ![pic](a.png) text\nnext line\n\n- one\n* two <br>",
        );
        assert_eq!(
            b,
            vec![
                Block::Heading("Hello world".into()),
                Block::Para("Some link and text next line".into()),
                Block::Item("one".into()),
                Block::Item("two".into()),
            ]
        );
        // Hidden release metadata comments produce no blocks.
        assert_eq!(blocks("<!-- mors-game: 26.4.1 -->"), Vec::<Block>::new());
    }

    #[test]
    fn query_values_are_encoded() {
        assert_eq!(encode("[[\"a:b\"]] x"), "%5B%5B%22a%3Ab%22%5D%5D%20x");
    }

    #[test]
    fn pictures_are_known_by_their_bytes() {
        assert_eq!(format_of(b"\x89PNG...."), Some("png"));
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8"), Some("webp"));
    }
}
