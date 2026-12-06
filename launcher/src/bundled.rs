//! The native mods a release brings (`Manifest::mods`): put in the native mods folder once, so the next Build makes them part of the game.
//! A mod the player removed stays removed, and one turned off stays off: a version later than the one offered before replaces the file
//! that is there, and nothing else is ever added or switched.

use crate::{cli::Cli, home::Home, manifest::BundledMod};
use std::{collections::BTreeMap, fs, path::PathBuf};

/// What to do with one bundled mod.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// Never offered before: put it in, turned on or off as the release says.
    Add { switch: bool },
    /// Offered before, a newer version now, and a file of it is still in the folder: replace it, the switch stays.
    Replace,
    Skip,
}

/// `offered`: the versions put in before, by id. `present`: the ids of the files in the folder.
pub fn decide(m: &BundledMod, offered: &BTreeMap<String, String>, present: &[String]) -> Act {
    match offered.get(&m.id) {
        None if present.contains(&m.id) => Act::Skip,
        None => Act::Add { switch: m.on },
        Some(v) if *v != m.version && present.contains(&m.id) => Act::Replace,
        Some(_) => Act::Skip,
    }
}

fn record(home: &Home) -> PathBuf {
    home.root.join("bundled-mods.json")
}

fn load(home: &Home) -> BTreeMap<String, String> {
    fs::read(record(home)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Puts in the mods of the installed release that the player has not been given. Returns the ids it added or replaced.
pub fn get(home: &Home, cli: &Cli, tx: &crate::flow::Tx) -> Result<Vec<String>, String> {
    let client = home.load().client.ok_or("Mors is not installed.")?;
    let token = crate::keychain::get(home).ok_or("No GitHub token.")?;
    let (release, manifest) = crate::flow::chosen(home, &token, tx, Some(&client.release))?;
    let mut offered = load(home);
    let present = crate::native::folder_ids(&cli.native_home());
    let work: Vec<(BundledMod, Act)> = manifest
        .mods
        .iter()
        .map(|b| (b.clone(), decide(b, &offered, &present)))
        .filter(|(_, act)| *act != Act::Skip)
        .collect();
    if work.is_empty() {
        return Ok(Vec::new());
    }
    let dir = home.downloads().join("mods");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut touched = Vec::new();
    for (b, act) in work {
        let file = dir.join(&b.archive.file);
        crate::flow::download(&token, &release, &b.archive, &file, tx)?;
        let added = crate::mods::add_native(cli, &file);
        let _ = fs::remove_file(&file);
        added?;
        if act == (Act::Add { switch: false }) {
            crate::mods::set_switch(cli, &b.id, false)?;
        }
        offered.insert(b.id.clone(), b.version.clone());
        // after each file, so a stop between two leaves the first one recorded
        fs::write(record(home), serde_json::to_vec_pretty(&offered).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        touched.push(b.id.clone());
    }
    Ok(touched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::FileRef;

    fn m(id: &str, version: &str, on: bool) -> BundledMod {
        BundledMod { id: id.into(), version: version.into(), on, archive: FileRef { file: format!("{id}.hmod"), size: 1, sha256: String::new() } }
    }

    #[test]
    fn a_new_mod_is_added_with_the_releases_switch() {
        let none = BTreeMap::new();
        assert_eq!(decide(&m("emi", "1", true), &none, &[]), Act::Add { switch: true });
        assert_eq!(decide(&m("horizonmatica", "1", false), &none, &[]), Act::Add { switch: false });
    }

    #[test]
    fn a_file_the_player_put_there_first_is_left_alone() {
        assert_eq!(decide(&m("emi", "1", true), &BTreeMap::new(), &["emi".into()]), Act::Skip);
    }

    #[test]
    fn a_removed_mod_stays_removed_and_a_newer_one_replaces_only_what_is_there() {
        let offered: BTreeMap<String, String> = [("emi".to_string(), "1".to_string())].into();
        assert_eq!(decide(&m("emi", "1", true), &offered, &["emi".into()]), Act::Skip);
        assert_eq!(decide(&m("emi", "2", true), &offered, &["emi".into()]), Act::Replace);
        assert_eq!(decide(&m("emi", "2", true), &offered, &[]), Act::Skip);
    }
}
