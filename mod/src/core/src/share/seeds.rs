//! Seed Cracker's worlds, kept for every account and every window: what one window finds, another
//! already has, and a seed once cracked is never cracked again. Worlds are named by the server's
//! obfuscated seed, so the same world is the same entry whichever server or account reaches it.

use super::{
    Shared,
    files::{self, BRIEF, How},
    keep,
};
use crate::seed::World;
use std::{collections::BTreeMap, time::UNIX_EPOCH};

pub type Worlds = BTreeMap<i64, World>;

impl Shared {
    /// Another value whenever the worlds file changed, whoever changed it. Cheap.
    pub fn seeds_stamp(&self) -> u64 {
        let Ok(meta) = std::fs::metadata(self.list("seeds")) else {
            return 0;
        };
        let time = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
        #[cfg(unix)]
        let node = std::os::unix::fs::MetadataExt::ino(&meta);
        #[cfg(not(unix))]
        let node: u64 = 0;
        (time as u64) ^ meta.len().rotate_left(40) ^ node.rotate_left(20) ^ 1
    }

    /// Every world kept.
    pub fn seeds(&self) -> Result<Worlds, String> {
        Ok(self.read_seeds()?.0)
    }

    /// Adds what `mine` saw to the worlds kept, under the lock, and gives the worlds as they are then. Where
    /// `mine` holds nothing new the file is left alone. For the game's tick: it does not wait long.
    pub fn merge_seeds(&self, mine: &Worlds) -> Result<Worlds, String> {
        let _lock = self.lock(BRIEF)?;
        let path = self.list("seeds");
        let (before, unknown) = match self.read_seeds() {
            Err(fault) if fault.damaged => files::aside(&path).map(|()| Default::default())?,
            other => other?,
        };
        let mut now = before.clone();
        for (hashed, world) in mine.iter().filter(|(h, _)| **h != 0) {
            now.entry(*hashed).or_default().merge(world);
        }
        if now != before {
            let mut text = files::head("seeds");
            for (hashed, world) in &now {
                text.push_str(&format!("world {hashed} {}\n", world.line()));
            }
            keep(&mut text, &unknown);
            files::put(&path, &text, How::Safe)?;
        }
        Ok(now)
    }

    fn read_seeds(&self) -> Result<(Worlds, Vec<String>), files::Fault> {
        let (mut worlds, mut unknown) = (Worlds::new(), Vec::new());
        for line in files::read_list(&self.list("seeds"), "seeds")? {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["world", hashed, what] if hashed.parse::<i64>().is_ok_and(|h| h != 0) => {
                    worlds.insert(hashed.parse().unwrap_or_default(), World::read(what));
                }
                _ => unknown.push(line),
            }
        }
        Ok((worlds, unknown))
    }
}
