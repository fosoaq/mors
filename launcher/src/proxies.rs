//! Horizon's program and the proxy. The program downloads, signs in and renews sessions by itself,
//! through the `proxy` of its own `settings.json`. The proxy in use is for game servers, and game
//! proxies commonly refuse Microsoft's addresses: so before each run (`cli`) the launcher puts
//! back what was there before a proxy of Mors' was written there by an earlier version. Written into the file
//! and not given as `settings proxy …`: a command line shows its password to every program.

use crate::{home::Home, settings::Settings};
use mors_core::{
    proxy::Proxy,
    share::{ProxyEntry, Shared},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{fs, io::Write, path::Path, sync::Mutex};

/// What the program's setting was before the proxy in use took its place. There only meanwhile.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
struct Before {
    proxy: Option<String>,
}

const BEFORE: &str = "mors-proxy-before.json";

/// Two steps of the launcher may start the program at once.
static WRITING: Mutex<()> = Mutex::new(());

fn read_settings(launcher: &Path) -> Result<Map<String, Value>, String> {
    let path = launcher.join("settings.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn set_in(settings: &Map<String, Value>) -> Option<String> {
    settings.get("proxy").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned)
}

/// Writes a file only the player can read, whole or not at all.
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let partial = path.with_extension("mors-partial");
    let _ = fs::remove_file(&partial);
    let mut open = fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let written = open
        .open(&partial)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&partial, path));
    written.map_err(|e| {
        let _ = fs::remove_file(&partial);
        format!("{}: {e}", path.display())
    })
}

/// Makes `want` the proxy of Horizon's program, whose data is in `launcher`; none puts back what
/// was set there before. Writes only what differs.
pub fn hand_over(launcher: &Path, want: Option<&Proxy>) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mark = launcher.join(BEFORE);
    let before: Option<Before> = match fs::read(&mark) {
        Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", mark.display())),
    };
    if want.is_none() && before.is_none() {
        return Ok(());
    }
    let mut settings = read_settings(launcher)?;
    let have = set_in(&settings);
    let wanted = match want {
        Some(p) => Some(p.url()),
        None => before.as_ref().and_then(|b| b.proxy.clone()),
    };
    if want.is_some() {
        fs::create_dir_all(launcher).map_err(|e| format!("{}: {e}", launcher.display()))?;
        // The program writes this file again whenever it likes, readable by everyone: so nobody
        // else gets into the folder.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(launcher, fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("{}: {e}", launcher.display()))?;
        }
        if before.is_none() {
            let was = Before { proxy: have.clone().filter(|h| Some(h) != wanted.as_ref()) };
            write_private(&mark, &serde_json::to_vec(&was).map_err(|e| e.to_string())?)?;
        }
    }
    if have != wanted {
        match &wanted {
            Some(p) => settings.insert("proxy".into(), Value::String(p.clone())),
            None => settings.remove("proxy"),
        };
        write_private(
            &launcher.join("settings.json"),
            &serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?,
        )?;
    }
    if want.is_none() {
        fs::remove_file(&mark).map_err(|e| format!("{}: {e}", mark.display()))?;
    }
    Ok(())
}

/// Takes a proxy set in Horizon's program by an older launcher (its Settings → Network) into the
/// shared list, once: downloads went through it, so it is the one in use from now on, unless
/// another one is on already.
pub fn take_over(home: &Home, shared: &Shared) -> Result<(), String> {
    let mut mine = Settings::load(home);
    if mine.proxy_taken {
        return Ok(());
    }
    // A mark means the setting is the launcher's own doing.
    let set = if home.launcher().join(BEFORE).exists() { None } else { set_in(&read_settings(&home.launcher())?) };
    // Without a scheme the program reads an address as http, the list as SOCKS5.
    let found = set.and_then(|p| Proxy::parse(&if p.contains("://") { p } else { format!("http://{p}") }).ok());
    if let Some(proxy) = found {
        shared.edit_proxies(|all| {
            let id = match all.list.iter().find(|e| e.proxy == proxy) {
                Some(e) => e.id.clone(),
                None => {
                    let id = free_id(&all.list);
                    all.list.push(ProxyEntry { id: id.clone(), proxy: proxy.clone(), country: None, checked: None });
                    id
                }
            };
            if !all.on || all.current.is_none() {
                all.current = Some(id);
                all.on = true;
            }
        })?;
    }
    mine.proxy_taken = true;
    mine.save(home)
}

/// An id no entry has.
pub fn free_id(list: &[ProxyEntry]) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    (0..).map(|n| format!("{:x}", now + n)).find(|id| !list.iter().any(|e| e.id == *id)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mors-proxies-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn now(dir: &Path) -> Option<String> {
        set_in(&read_settings(dir).unwrap())
    }

    #[test]
    fn the_program_gets_the_proxy_and_its_own_setting_back() {
        let dir = folder("back");
        fs::write(dir.join("settings.json"), r#"{"proxy": "http://school:3128", "game_args": "--x", "new": [1]}"#)
            .unwrap();
        hand_over(&dir, None).unwrap();
        assert_eq!(now(&dir).as_deref(), Some("http://school:3128"), "nothing was on: untouched");
        let one = Proxy::parse("socks5://me:secret@203.0.113.7:1080").unwrap();
        let two = Proxy::parse("http://203.0.113.8:8080").unwrap();
        hand_over(&dir, Some(&one)).unwrap();
        assert_eq!(now(&dir), Some(one.url()));
        hand_over(&dir, Some(&two)).unwrap();
        assert_eq!(now(&dir), Some(two.url()));
        let all = read_settings(&dir).unwrap();
        assert_eq!((all["game_args"].as_str(), all["new"][0].as_u64()), (Some("--x"), Some(1)), "the rest stays");
        hand_over(&dir, None).unwrap();
        assert_eq!(now(&dir).as_deref(), Some("http://school:3128"));
        assert!(!dir.join(BEFORE).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_program_without_settings_goes_back_to_none() {
        let dir = folder("none");
        hand_over(&dir, Some(&Proxy::parse("203.0.113.7:1080").unwrap())).unwrap();
        assert!(now(&dir).is_some());
        hand_over(&dir, None).unwrap();
        assert_eq!(now(&dir), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_reads_the_password() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("mode");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        hand_over(&dir, Some(&Proxy::parse("me:secret@203.0.113.7:1080").unwrap())).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("settings.json"))), (0o700, 0o600));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_that_do_not_read_are_an_error_not_lost() {
        let dir = folder("broken");
        fs::write(dir.join("settings.json"), "{oops").unwrap();
        assert!(hand_over(&dir, Some(&Proxy::parse("203.0.113.7:1080").unwrap())).is_err());
        assert_eq!(fs::read_to_string(dir.join("settings.json")).unwrap(), "{oops");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_proxy_set_before_comes_into_the_list_once() {
        let root = folder("take");
        let home = Home::at(&root);
        let shared = Shared::at(&root);
        fs::create_dir_all(home.launcher()).unwrap();
        fs::write(home.launcher().join("settings.json"), r#"{"proxy": "127.0.0.1:7890"}"#).unwrap();
        take_over(&home, &shared).unwrap();
        let all = shared.proxies().unwrap();
        assert!(all.on);
        assert_eq!(all.list[0].proxy.url(), "http://127.0.0.1:7890");
        shared.edit_proxies(|all| all.list.clear()).unwrap();
        take_over(&home, &shared).unwrap();
        assert!(shared.proxies().unwrap().list.is_empty(), "taken once only");
        fs::remove_dir_all(root).unwrap();
    }
}
