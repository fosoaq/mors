//! Taking over what Mors kept before 0.18 in the mod's data folder: `profiles/*.txt` with
//! `.current.txt`, `.proxies.txt` and the launcher's `.official.json`, `accounts.txt` (offline
//! names) and `hud.txt`.
//!
//! Each file is copied to `backup-before-0.18/` first, then taken over, then removed: while one is
//! still there, there is something to do, so a run that stopped halfway is finished by the next
//! one. What it did already it finds done. All under the lock: two programs take turns.

use super::{
    Account, AccountKind, DEFAULT_PROFILE, Shared,
    files::{self, How, WAIT},
    profiles::{NOT_KEPT, lines, taken_apart},
    sha256,
};
use crate::{profile, proxy};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
};

const BACKUP: &str = "backup-before-0.18";

/// Folders this program could not take over yet: the shared one and the old one.
static UNFINISHED: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

fn unfinished() -> std::sync::MutexGuard<'static, Vec<(PathBuf, PathBuf)>> {
    UNFINISHED.lock().unwrap_or_else(|p| p.into_inner())
}

/// The old files in `from`, by their paths in it.
fn old_files(from: &Path, shared: &Path) -> Result<Vec<String>, String> {
    let mut all = Vec::new();
    let dir = from.join("profiles");
    match fs::read_dir(&dir) {
        Ok(entries) => {
            for e in entries {
                let e = e.map_err(|e| files::said(&dir, &e))?;
                let Ok(name) = e.file_name().into_string() else { continue };
                let known = match name.strip_prefix('.') {
                    Some(hidden) => matches!(hidden, "current.txt" | "proxies.txt" | "official.json"),
                    None => name.ends_with(".txt"),
                };
                if known && e.path().is_file() {
                    all.push(format!("profiles/{name}"));
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(files::said(&dir, &e)),
    }
    if from.join("accounts.txt").is_file() {
        all.push("accounts.txt".into());
    }
    if from != shared && from.join("hud.txt").is_file() {
        all.push("hud.txt".into());
    }
    all.sort();
    Ok(all)
}

fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| files::said(path, &e))
}

/// The `"name.txt": "<sha256>"` pairs of the launcher's `.official.json`.
fn checksums(json: &str) -> Vec<(String, String)> {
    let words: Vec<&str> = json.split('"').skip(1).step_by(2).collect();
    words
        .windows(2)
        .filter(|w| w[0].ends_with(".txt") && w[1].len() == 64 && w[1].bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|w| (w[0].to_owned(), w[1].to_ascii_lowercase()))
        .collect()
}

impl Shared {
    /// Takes over what older versions kept in `data_dir` (the mod's data folder). Does nothing,
    /// quickly, when there is nothing left to take. What fails is tried again before the next
    /// `proxy_in_use`, which fails as long as this does: the old proxy may be among it.
    pub fn migrate(&self, data_dir: &Path) -> Result<(), String> {
        let done = match old_files(data_dir, &self.dir) {
            Ok(all) if all.is_empty() => Ok(()),
            Ok(_) => self.take_over(data_dir),
            Err(e) => Err(e),
        };
        let this = (self.dir.clone(), data_dir.to_owned());
        let mut open = unfinished();
        open.retain(|o| *o != this);
        done.inspect_err(|_| open.push(this)).map_err(|e| format!("Mors' older files were not taken over: {e}"))
    }

    pub(super) fn migrate_once(&self, data_dir: &Path) {
        // Remembered, and said when something needs it.
        let _ = self.migrate(data_dir);
    }

    pub(super) fn migrate_again(&self) -> Result<(), String> {
        let open: Vec<PathBuf> =
            unfinished().iter().filter(|(dir, _)| *dir == self.dir).map(|(_, from)| from.clone()).collect();
        open.iter().try_for_each(|from| self.migrate(from))
    }

    fn take_over(&self, from: &Path) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        // Again, alone with them: the other program may just have done it.
        let all = old_files(from, &self.dir)?;
        for file in &all {
            self.back_up(from, file)?;
        }
        let there = |name: &str| all.iter().any(|f| f == name).then(|| from.join(name));
        let remove = |path: &Path| fs::remove_file(path).map_err(|e| files::said(path, &e));
        // The proxy first: until it is here, connections fail.
        if let Some(path) = there("profiles/.proxies.txt") {
            self.old_proxies(&String::from_utf8_lossy(&bytes(&path)?))?;
            remove(&path)?;
        }
        if let Some(path) = there("accounts.txt") {
            let text = String::from_utf8_lossy(&bytes(&path)?).into_owned();
            self.change_accounts(|accounts| {
                let valid =
                    |n: &&str| (3..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                for name in text.lines().map(str::trim).filter(valid) {
                    let id = format!("offline:{name}");
                    if !accounts.list.iter().any(|a| a.id == id) {
                        accounts.list.push(Account {
                            id,
                            name: name.into(),
                            uuid: None,
                            kind: AccountKind::Offline,
                            expires: None,
                            ended: false,
                            proxy: None,
                        });
                    }
                }
            })?;
            remove(&path)?;
        }
        if let Some(path) = there("hud.txt") {
            let to = self.dir.join("hud.txt");
            if !to.exists() {
                files::put(&to, bytes(&path)?, How::Safe)?;
            }
            remove(&path)?;
        }
        self.old_profiles(from, &all)?;
        for file in all.iter().filter(|f| f.starts_with("profiles/") && !f.ends_with("/.proxies.txt")).rev() {
            // In this order the marks (`.current.txt`, `.official.json`) go last.
            remove(&from.join(file))?;
        }
        Ok(())
    }

    /// A copy under the same name, only the player's to read: passwords were in these files.
    fn back_up(&self, from: &Path, file: &str) -> Result<(), String> {
        files::private_dir(&self.dir.join(BACKUP)).map_err(|e| files::said(&self.dir, &e))?;
        let text = bytes(&from.join(file))?;
        for n in 1.. {
            let to = self.dir.join(BACKUP).join(if n == 1 { file.to_owned() } else { format!("{file}.{n}") });
            match fs::read(&to) {
                Ok(there) if there == text => break,
                // Another one of that name (an older Mors was used again): both stay.
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => return files::put(&to, text, How::Private),
                Err(e) => return Err(files::said(&to, &e)),
            }
        }
        Ok(())
    }

    fn old_proxies(&self, text: &str) -> Result<(), String> {
        let list = proxy::List::parse(text);
        // One in use that does not read must fail as before, not turn into a direct connection.
        let used = text.lines().any(|l| l.trim().starts_with('*'));
        self.change_proxies(|all| {
            let ids: Vec<String> = list.proxies.iter().map(|p| all.add(p.clone())).collect();
            if used && !all.on {
                all.on = true;
                all.current = Some(list.current.map(|i| ids[i].clone()).unwrap_or_default());
            }
        })
    }

    fn old_profiles(&self, from: &Path, all: &[String]) -> Result<(), String> {
        let read = |name: &str| {
            all.iter()
                .any(|f| f == name)
                .then(|| bytes(&from.join(name)).map(|b| String::from_utf8_lossy(&b).into_owned()))
                .transpose()
        };
        let official = read("profiles/.official.json")?.map_or_else(Vec::new, |t| checksums(&t));
        let current = read("profiles/.current.txt")?.map_or_else(|| "default".to_owned(), |t| t.trim().to_owned());
        let mut names: Vec<&str> = all
            .iter()
            .filter_map(|f| f.strip_prefix("profiles/")?.strip_suffix(".txt"))
            .filter(|n| !n.starts_with('.'))
            .collect();
        // The player's own names come first, then Mors'; the friends of the current one, then the others'.
        let is_mors = |name: &str| official.iter().any(|(f, _)| f.strip_suffix(".txt") == Some(name));
        names.sort_by_key(|n| (is_mors(n), *n != current));
        let mut friends = Vec::new();
        let mut chosen = None;
        for name in names {
            let file = format!("{name}.txt");
            let raw = bytes(&from.join("profiles").join(&file))?;
            let text = String::from_utf8_lossy(&raw);
            if text.lines().next().map(str::trim) != Some(profile::HEADER) {
                continue; // Never one the game could read; the backup has it.
            }
            friends.extend(profile::friends(&text));
            let (clean, secrets) = taken_apart(&text);
            let here = match official.iter().find(|(f, _)| *f == file) {
                Some((_, sum)) => {
                    let mors = name.strip_prefix("mors-").unwrap_or(name);
                    let shown = super::mors_name(mors);
                    let here = self.place(&shown, &format!("Mors {shown}"), &clean)?;
                    let original = if sha256::hex(&raw) == *sum { &*text } else { NOT_KEPT };
                    self.mark_mors(mors, &here, original)?;
                    here
                }
                None => {
                    let shown = if name == "default" { DEFAULT_PROFILE } else { name };
                    // Nothing was ever changed in it: the defaults, which need no file.
                    if name == "default" && lines(&clean).is_empty() && current != name {
                        continue;
                    }
                    self.place(shown, shown, &clean)?
                }
            };
            self.placed(&here, secrets)?;
            if name == current {
                chosen = Some(here);
            }
        }
        if !friends.is_empty() {
            self.change_friends(|all| {
                for f in friends {
                    if !all.iter().any(|a| super::same_friend(a, &f)) {
                        all.push(f);
                    }
                }
            })?;
        }
        chosen.map_or(Ok(()), |name| self.mark_current(&name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launchers_marks_read() {
        let sum = "0123456789abcdef".repeat(4);
        let json =
            format!("{{\n  \"files\": {{\n    \"mors-pvp.txt\": \"{sum}\",\n    \"mors-x.txt\": \"short\"\n  }}\n}}");
        assert_eq!(checksums(&json), [("mors-pvp.txt".to_owned(), sum)]);
        assert!(checksums("{").is_empty());
    }
}
