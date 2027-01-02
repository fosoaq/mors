//! What the launcher and the game share, live: accounts, proxies and profiles, in one folder both
//! read and write. Free of game types and of any crate: the launcher links this same code.
//!
//! The folder is `$MORS_SHARED` (the launcher sets it for the game it starts), else the mod's own
//! data folder. Every change is made under a lock and put in place whole, so neither side ever
//! reads half a file or undoes the other's change. Both watch `Shared::stamp` and read again when
//! it moves.
//!
//! Tokens, proxy passwords and the passwords typed into modules are kept apart from the lists and
//! the profiles, in files only the player can read (`private/`, made so from the start). Not in the
//! system's keychain: the launcher is not signed by Apple, so the keychain would ask for the
//! player's password again after every update. Any program of the player's own can read them.
//!
//! ```text
//! accounts.list  proxies.list  friends.list  profiles.list   `# mors <list> 1`, then a line each
//! private/       the secrets of the first two, and of the profiles
//! profiles/      <Name>.mors, .versions/<Name>/ (earlier ones), .mors/ (as they came from Mors)
//! seeds.list     what Seed Cracker knows of each world (`world <hashed seed> <what it saw>`), for every account
//! hud.txt        the HUD's layout, for every profile without its own
//! .lock          held while anything here is written
//! ```
//!
//! Lines a newer Mors added to a list are kept as they are.

mod files;
mod migrate;
mod profiles;
mod seeds;
mod sha256;
#[cfg(test)]
mod tests;

pub(crate) use files::BUSY;
pub use files::Lock;
pub use profiles::{Content, DEFAULT_PROFILE, Saved, State, clean_name, mors_name, valid_name};

use crate::{
    proxy::{Kind, Proxy},
    registry::Friend,
};
use files::{BRIEF, How, WAIT, option, unoption, unword, word};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Names the shared folder to the game.
pub const SHARED_ENV: &str = "MORS_SHARED";
/// Names the launcher's program to the game: it signs in and renews tokens (`broker`).
pub const LAUNCHER_ENV: &str = "MORS_LAUNCHER";
/// Names the account id this game window started with (`ms:<uuid>`, `token:<uuid>`, `offline:<name>`).
pub const ACCOUNT_ENV: &str = "MORS_ACCOUNT";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountKind {
    /// Signed in through Horizon's own launcher program, which keeps and renews the sign-in.
    Microsoft,
    /// A Minecraft token as it is: works until it expires.
    Access,
    /// A Microsoft refresh token of the app with this ID: renewed by the launcher.
    Refresh { app: String },
    /// A name only, for servers that do not check accounts.
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// Stable, unique: `ms:<uuid>`, `token:<uuid>`, `offline:<name>`.
    pub id: String,
    pub name: String,
    /// 32 hex digits; none for an offline name.
    pub uuid: Option<String>,
    pub kind: AccountKind,
    /// When its token stops working (Unix seconds), where that is known.
    pub expires: Option<u64>,
    /// The sign-in is over: only signing in (or a new token) brings it back.
    pub ended: bool,
    /// Proxy entry id bound to this account (`None` = connect directly).
    pub proxy: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accounts {
    pub list: Vec<Account>,
    /// The current one's id.
    pub current: Option<String>,
    /// The app ID last used for a refresh token, offered again.
    pub last_app: Option<String>,
}

/// What a check of a proxy found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    Answers { ms: u32 },
    NoAnswer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyEntry {
    /// Stable, unique.
    pub id: String,
    /// With its password.
    pub proxy: Proxy,
    /// The country it goes out in, once a check found it.
    pub country: Option<String>,
    pub checked: Option<Checked>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proxies {
    pub list: Vec<ProxyEntry>,
    pub current: Option<String>,
    /// The one switch: off, everything connects directly and `current` is kept for later.
    pub on: bool,
}

/// One profile, as its file and its marks say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// The file's name without `.mors`; what is shown.
    pub name: String,
    pub text: String,
    pub current: bool,
    /// Came from Mors; `changed` once the player changed it.
    pub from_mors: bool,
    pub changed: bool,
    /// Server addresses it turns on at by itself.
    pub servers: Vec<String>,
    /// It has a HUD layout of its own (in the same file).
    pub own_hud: bool,
}

/// The shared folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shared {
    pub dir: PathBuf,
}

impl Shared {
    /// The folder the environment names, else `data_dir`; what older versions kept in `data_dir`
    /// is taken over the first time.
    pub fn open(data_dir: &Path) -> Shared {
        let named = std::env::var_os(SHARED_ENV).map(PathBuf::from).filter(|p| p.is_absolute());
        let shared = Shared { dir: named.unwrap_or_else(|| data_dir.to_owned()) };
        shared.migrate_once(data_dir);
        shared
    }

    /// The folder as it is. A launcher calls `migrate` before it relies on it.
    pub fn at(dir: impl Into<PathBuf>) -> Shared {
        Shared { dir: dir.into() }
    }

    fn list(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.list"))
    }

    fn private(&self, name: &str) -> PathBuf {
        self.dir.join("private").join(format!("{name}.list"))
    }

    /// Another value whenever a list or a profile changed, whoever changed it. Cheap.
    pub fn stamp(&self) -> u64 {
        // FNV-1a over each file's name, size, time and (a file put in place is a new one) number:
        // two changes within one tick of the disk's clock still differ.
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |bytes: &[u8]| {
            for b in bytes {
                hash = (hash ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
            }
        };
        let mut files: Vec<PathBuf> = ["accounts", "proxies", "friends", "profiles"].map(|n| self.list(n)).into();
        files.extend(["accounts", "proxies", "settings"].map(|n| self.private(n)));
        files.push(self.dir.join("hud.txt"));
        files.extend(self.profile_files().into_iter().map(|(_, path)| path));
        for path in files {
            let Ok(meta) = std::fs::metadata(&path) else { continue };
            add(path.as_os_str().as_encoded_bytes());
            add(&meta.len().to_le_bytes());
            let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            add(&time.map_or(0, |t| t.as_nanos()).to_le_bytes());
            #[cfg(unix)]
            add(&std::os::unix::fs::MetadataExt::ino(&meta).to_le_bytes());
        }
        hash
    }

    // ---- accounts

    pub fn accounts(&self) -> Result<Accounts, String> {
        Ok(self.read_accounts()?.0)
    }

    /// Changes the accounts under the lock: read fresh, given to `f`, written if they differ.
    /// What is taken off the list loses its token. `f` must not ask the folder for anything.
    pub fn edit_accounts<R>(&self, f: impl FnOnce(&mut Accounts) -> R) -> Result<R, String> {
        let _lock = self.lock(WAIT)?;
        self.change_accounts(f)
    }

    fn change_accounts<R>(&self, f: impl FnOnce(&mut Accounts) -> R) -> Result<R, String> {
        let path = self.list("accounts");
        let (before, unknown) = match self.read_accounts() {
            Err(fault) if fault.damaged => files::aside(&path).map(|()| Default::default())?,
            other => other?,
        };
        let mut now = before.clone();
        let out = f(&mut now);
        let mut seen = HashSet::new();
        now.list.retain(|a| seen.insert(a.id.clone()));
        if now.current.as_ref().is_some_and(|c| !seen.contains(c)) {
            now.current = None;
        }
        if now == before {
            return Ok(out);
        }
        files::put(&path, accounts_text(&now, &unknown), How::Safe)?;
        let gone: Vec<&String> = before.list.iter().map(|a| &a.id).filter(|id| !seen.contains(*id)).collect();
        if !gone.is_empty() {
            let path = self.private("accounts");
            let mut secrets = files::secrets_to_change(&path, 1)?;
            let all = secrets.len();
            secrets.retain(|(name, _)| !gone.iter().any(|id| name[0] == **id || name[0] == session_key(id)));
            if secrets.len() != all {
                files::put_secrets(&path, &secrets)?;
            }
        }
        Ok(out)
    }

    fn read_accounts(&self) -> Result<(Accounts, Vec<String>), files::Fault> {
        let mut accounts = Accounts::default();
        let mut unknown = Vec::new();
        for line in files::read_list(&self.list("accounts"), "accounts")? {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["current", id] => accounts.current = unword(id),
                ["last-app", app] => accounts.last_app = unword(app),
                ["account", ..] => match account(&words) {
                    Some(a) => accounts.list.push(a),
                    None => unknown.push(line),
                },
                _ => unknown.push(line),
            }
        }
        Ok((accounts, unknown))
    }

    /// Adds an account, or takes the place of the one with its id, its token kept with it.
    pub fn add_account(&self, account: Account, token: Option<&str>) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        // The token first: an account on the list has one.
        self.change_token(&account.id, token)?;
        self.change_token(&session_key(&account.id), None)?;
        self.change_accounts(|all| match all.list.iter_mut().find(|a| a.id == account.id) {
            Some(a) => {
                let proxy = account.proxy.or_else(|| a.proxy.clone());
                *a = Account { proxy, ..account };
            }
            None => all.list.push(account),
        })
    }

    /// Binds a proxy entry (`Some(proxy_id)`) or direct connection (`None`) to one account.
    pub fn set_account_proxy(&self, account_id: &str, proxy_id: Option<&str>) -> Result<(), String> {
        self.edit_accounts(|all| {
            if let Some(a) = all.list.iter_mut().find(|a| a.id == account_id) {
                a.proxy = proxy_id.map(str::to_owned);
            }
        })
    }

    /// An account's token, if it has one here: the Minecraft token of an `Access` one, the
    /// Microsoft refresh token of a `Refresh` one.
    pub fn token(&self, id: &str) -> Result<Option<String>, String> {
        let secrets = files::read_secrets(&self.private("accounts"), 1)?;
        Ok(secrets.into_iter().find(|(name, _)| name[0] == id).map(|(_, token)| token))
    }

    /// Keeps (or with none forgets) an account's token.
    pub fn set_token(&self, id: &str, token: Option<&str>) -> Result<(), String> {
        let _lock = self.lock(WAIT)?;
        self.change_token(id, token)
    }

    fn change_token(&self, id: &str, token: Option<&str>) -> Result<(), String> {
        let path = self.private("accounts");
        let mut secrets = files::secrets_to_change(&path, 1)?;
        if token.is_none() && !secrets.iter().any(|(name, _)| name[0] == id) {
            return Ok(());
        }
        secrets.retain(|(name, _)| name[0] != id);
        secrets.extend(token.map(|t| (vec![id.to_owned()], t.to_owned())));
        files::put_secrets(&path, &secrets)
    }

    // ---- proxies

    pub fn proxies(&self) -> Result<Proxies, String> {
        let _lock = self.read_lock(WAIT)?;
        Ok(self.read_proxies()?.0)
    }

    /// As `edit_accounts`. A list that could not be read starts anew switched on with none
    /// chosen, so nothing connects until the player says how.
    pub fn edit_proxies<R>(&self, f: impl FnOnce(&mut Proxies) -> R) -> Result<R, String> {
        let _lock = self.lock(WAIT)?;
        self.change_proxies(f)
    }

    fn change_proxies<R>(&self, f: impl FnOnce(&mut Proxies) -> R) -> Result<R, String> {
        let (path, private) = (self.list("proxies"), self.private("proxies"));
        let mut fresh = false;
        let (before, kept) = match self.read_proxies() {
            Err(fault) if fault.damaged => {
                // Either of the two: with the passwords unreadable the list is still whole.
                if files::read_secrets(&private, 1).is_err_and(|f| f.damaged) {
                    files::aside(&private)?;
                }
                match self.read_proxies() {
                    Err(fault) if fault.damaged => {
                        files::aside(&path)?;
                        fresh = true;
                        (Proxies { on: true, ..Default::default() }, Kept::default())
                    }
                    other => other?,
                }
            }
            other => other?,
        };
        let mut now = before.clone();
        let out = f(&mut now);
        let mut seen = HashSet::new();
        now.list.retain(|p| seen.insert(p.id.clone()));
        if now == before && !fresh {
            return Ok(out);
        }
        // A password that went missing stays missed until the player types it again.
        let lost: Vec<&str> = now
            .list
            .iter()
            .filter(|p| {
                p.proxy.password.is_empty()
                    && kept.lost.contains(&p.id)
                    && before.list.iter().any(|b| b.id == p.id && b.proxy == p.proxy)
            })
            .map(|p| p.id.as_str())
            .collect();
        // The passwords first: the list never names one that is not there.
        let secrets: files::Secrets = now
            .list
            .iter()
            .filter(|p| !p.proxy.password.is_empty())
            .map(|p| (vec![p.id.clone()], p.proxy.password.clone()))
            .collect();
        files::put_secrets(&private, &secrets)?;
        files::put(&path, proxies_text(&now, &lost, &kept.unknown), How::Safe)?;
        Ok(out)
    }

    fn read_proxies(&self) -> Result<(Proxies, Kept), files::Fault> {
        let path = self.list("proxies");
        let mut proxies = Proxies::default();
        let mut kept = Kept::default();
        let lines = files::read_list(&path, "proxies")?;
        let secrets = files::read_secrets(&self.private("proxies"), 1)?;
        for line in lines {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["on", on] => proxies.on = on != "no",
                // One that does not read is still a choice: it must fail, not vanish.
                ["current", id] => proxies.current = Some(unword(id).unwrap_or_default()),
                ["proxy", ..] => match proxy_entry(&words) {
                    Some((mut entry, signs)) => {
                        match secrets.iter().find(|(name, _)| name[0] == entry.id) {
                            Some((_, password)) if signs => entry.proxy.password = password.clone(),
                            None if signs => {
                                kept.lost.insert(entry.id.clone());
                            }
                            _ => {}
                        }
                        proxies.list.push(entry);
                    }
                    None => kept.unknown.push(line),
                },
                _ => kept.unknown.push(line),
            }
        }
        Ok((proxies, kept))
    }

    /// The proxy everything goes through now; none when it is off. An error must fail the
    /// connection that asked: it never goes out directly instead.
    pub fn proxy_in_use(&self) -> Result<Option<Proxy>, String> {
        self.migrate_again()?;
        let _lock = self.read_lock(WAIT)?;
        let (proxies, kept) = self.read_proxies()?;
        resolve_global_proxy(proxies, &kept)
    }

    /// The proxy assigned to `account_id` (or the current account when `account_id` is `None`).
    ///
    /// When an account exists, its explicit `proxy` binding always wins (`None` = direct,
    /// `Some(id)` = that exact proxy, failing closed if missing or missing its password).
    /// Only when no account exists at all does this fall back to the legacy global proxy switch.
    pub fn proxy_for_account(&self, account_id: Option<&str>) -> Result<Option<Proxy>, String> {
        self.proxy_entry_for_account(account_id).map(|opt| opt.map(|e| e.proxy))
    }

    /// Like [`Shared::proxy_for_account`], returning the full [`ProxyEntry`] (country, latency, etc.).
    pub fn proxy_entry_for_account(&self, account_id: Option<&str>) -> Result<Option<ProxyEntry>, String> {
        self.migrate_again()?;
        let _lock = self.read_lock(WAIT)?;
        let (accounts, _) = self.read_accounts()?;
        let (proxies, kept) = self.read_proxies()?;
        let target_id = account_id.or(accounts.current.as_deref());
        if let Some(id) = target_id
            && let Some(acc) = accounts.list.iter().find(|a| a.id == id)
        {
            let Some(proxy_id) = acc.proxy.as_deref() else {
                return Ok(None);
            };
            let entry = proxies.list.into_iter().find(|p| p.id == proxy_id).ok_or(
                "The proxy assigned to this account is gone from the list. Choose another or switch it to direct.",
            )?;
            if kept.lost.contains(&entry.id) {
                return Err(crate::lang::trf(
                    "The password of proxy {address} is missing. Type it again.",
                    &[("address", &entry.proxy.address())],
                ));
            }
            return Ok(Some(entry));
        }
        resolve_global_proxy_entry(proxies, &kept)
    }

    // ---- friends, one list for every profile

    pub fn friends(&self) -> Result<Vec<Friend>, String> {
        Ok(self.read_friends()?.0)
    }

    pub fn edit_friends<R>(&self, f: impl FnOnce(&mut Vec<Friend>) -> R) -> Result<R, String> {
        let _lock = self.lock(WAIT)?;
        self.change_friends(f)
    }

    /// Adds and takes out what changed here since `base`, over what the other program did: the
    /// list as it is then. For the tick (it does not wait long).
    pub(crate) fn merge_friends(&self, base: &[Friend], now: &[Friend]) -> Result<Vec<Friend>, String> {
        let _lock = self.lock(BRIEF)?;
        self.change_friends(|all| {
            all.retain(|f| now.iter().any(|n| same_friend(n, f)) || !base.iter().any(|b| same_friend(b, f)));
            for f in now.iter().filter(|f| !base.iter().any(|b| same_friend(b, f))) {
                if !all.iter().any(|a| same_friend(a, f)) {
                    all.push(f.clone());
                }
            }
            all.clone()
        })
    }

    fn change_friends<R>(&self, f: impl FnOnce(&mut Vec<Friend>) -> R) -> Result<R, String> {
        let path = self.list("friends");
        let (before, unknown) = match self.read_friends() {
            Err(fault) if fault.damaged => files::aside(&path).map(|()| Default::default())?,
            other => other?,
        };
        let mut now = before.clone();
        let out = f(&mut now);
        if now != before {
            let mut text = files::head("friends");
            for f in &now {
                text.push_str(&format!("friend {} {}\n", word(&f.name), option(f.uuid.as_deref())));
            }
            keep(&mut text, &unknown);
            files::put(&path, &text, How::Safe)?;
        }
        Ok(out)
    }

    fn read_friends(&self) -> Result<(Vec<Friend>, Vec<String>), files::Fault> {
        let (mut friends, mut unknown) = (Vec::new(), Vec::new());
        for line in files::read_list(&self.list("friends"), "friends")? {
            let words: Vec<&str> = line.split_whitespace().collect();
            let read = match words[..] {
                ["friend", name, uuid] => unword(name).filter(|n| !n.is_empty()).zip(unoption(uuid)),
                _ => None,
            };
            match read {
                Some((name, uuid)) => friends.push(Friend { name, uuid }),
                None => unknown.push(line),
            }
        }
        Ok((friends, unknown))
    }
}

impl Proxies {
    /// Adds a proxy, unless it is there already: its id.
    pub fn add(&mut self, proxy: Proxy) -> String {
        if let Some(there) = self.list.iter().find(|p| p.proxy == proxy) {
            return there.id.clone();
        }
        let base = format!("{}-{}", proxy.kind.name().to_lowercase(), proxy.address());
        let id = (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
            .find(|id| self.current.as_ref() != Some(id) && !self.list.iter().any(|p| p.id == *id))
            .unwrap_or(base.clone());
        self.list.push(ProxyEntry { id: id.clone(), proxy, country: None, checked: None });
        id
    }
}

/// The name a `Refresh` account's Minecraft token is kept under (`Shared::token`), as
/// `<when it expires> <token>`: asked for again only when it runs out.
pub fn session_key(id: &str) -> String {
    format!("{id}#session")
}

/// What is read with the proxies and written back.
#[derive(Default)]
struct Kept {
    unknown: Vec<String>,
    /// Proxies with a password that is not in the private file.
    lost: HashSet<String>,
}

fn same_friend(a: &Friend, b: &Friend) -> bool {
    a.name.eq_ignore_ascii_case(&b.name) || (a.uuid.is_some() && a.uuid == b.uuid)
}

fn keep(text: &mut String, unknown: &[String]) {
    for line in unknown {
        text.push_str(line);
        text.push('\n');
    }
}

fn resolve_global_proxy(proxies: Proxies, kept: &Kept) -> Result<Option<Proxy>, String> {
    resolve_global_proxy_entry(proxies, kept).map(|opt| opt.map(|e| e.proxy))
}

fn resolve_global_proxy_entry(proxies: Proxies, kept: &Kept) -> Result<Option<ProxyEntry>, String> {
    if !proxies.on {
        return Ok(None);
    }
    let current = proxies.current.ok_or("The proxy is on, but none is chosen. Choose one or turn it off.")?;
    let entry = proxies
        .list
        .into_iter()
        .find(|p| p.id == current)
        .ok_or("The chosen proxy is gone from the list. Choose another or turn it off.")?;
    if kept.lost.contains(&entry.id) {
        return Err(crate::lang::trf(
            "The password of proxy {address} is missing. Type it again.",
            &[("address", &entry.proxy.address())],
        ));
    }
    Ok(Some(entry))
}

/// `account <id> <kind> <uuid> <expires> <ready or ended> <name> [proxy]`.
fn account(words: &[&str]) -> Option<Account> {
    let (id, kind, uuid, expires, state, name, proxy) = match *words {
        [_, id, kind, uuid, expires, state, name] => (id, kind, uuid, expires, state, name, None),
        [_, id, kind, uuid, expires, state, name, proxy] => (id, kind, uuid, expires, state, name, unoption(proxy)?),
        _ => return None,
    };
    let kind = match kind.split_once(':') {
        Some(("refresh", app)) => AccountKind::Refresh { app: unword(app)? },
        None => match kind {
            "microsoft" => AccountKind::Microsoft,
            "access" => AccountKind::Access,
            "offline" => AccountKind::Offline,
            _ => return None,
        },
        _ => return None,
    };
    let expires = match expires {
        "-" => None,
        n => Some(n.parse().ok()?),
    };
    Some(Account {
        id: unword(id)?,
        name: unword(name)?,
        uuid: unoption(uuid)?,
        kind,
        expires,
        ended: state == "ended",
        proxy,
    })
}

fn accounts_text(all: &Accounts, unknown: &[String]) -> String {
    let mut text = files::head("accounts");
    if let Some(id) = &all.current {
        text.push_str(&format!("current {}\n", word(id)));
    }
    if let Some(app) = &all.last_app {
        text.push_str(&format!("last-app {}\n", word(app)));
    }
    for a in &all.list {
        let kind = match &a.kind {
            AccountKind::Microsoft => "microsoft".to_owned(),
            AccountKind::Access => "access".to_owned(),
            AccountKind::Refresh { app } => format!("refresh:{}", word(app)),
            AccountKind::Offline => "offline".to_owned(),
        };
        let expires = a.expires.map_or_else(|| "-".into(), |t| t.to_string());
        let state = if a.ended { "ended" } else { "ready" };
        text.push_str(&format!(
            "account {} {kind} {} {expires} {state} {} {}\n",
            word(&a.id),
            option(a.uuid.as_deref()),
            word(&a.name),
            option(a.proxy.as_deref()),
        ));
    }
    keep(&mut text, unknown);
    text
}

/// `proxy <id> <kind> <host> <port> <user> <password or open> <country> <checked>`, and whether
/// it has a password.
fn proxy_entry(words: &[&str]) -> Option<(ProxyEntry, bool)> {
    let [_, id, kind, host, port, user, signs, country, checked] = *words else { return None };
    let kind = match kind {
        "socks5" => Kind::Socks5,
        "socks4" => Kind::Socks4,
        "http" => Kind::Http,
        _ => return None,
    };
    let signs = match signs {
        "password" => true,
        "open" => false,
        _ => return None,
    };
    let checked = match checked {
        "-" => None,
        "none" => Some(Checked::NoAnswer),
        ms => Some(Checked::Answers { ms: ms.parse().ok()? }),
    };
    let proxy = Proxy {
        kind,
        host: unword(host)?,
        port: port.parse().ok()?,
        user: unoption(user)?.unwrap_or_default(),
        password: String::new(),
    };
    Some((ProxyEntry { id: unword(id)?, proxy, country: unoption(country)?, checked }, signs))
}

fn proxies_text(all: &Proxies, lost: &[&str], unknown: &[String]) -> String {
    let mut text = files::head("proxies");
    text.push_str(if all.on { "on yes\n" } else { "on no\n" });
    if let Some(id) = &all.current {
        text.push_str(&format!("current {}\n", word(id)));
    }
    for ProxyEntry { id, proxy: p, country, checked } in &all.list {
        let kind = p.kind.name().to_lowercase();
        let user = option((!p.user.is_empty()).then_some(p.user.as_str()));
        let signs = if p.password.is_empty() && !lost.contains(&id.as_str()) { "open" } else { "password" };
        let checked = match checked {
            None => "-".to_owned(),
            Some(Checked::NoAnswer) => "none".to_owned(),
            Some(Checked::Answers { ms }) => ms.to_string(),
        };
        text.push_str(&format!(
            "proxy {} {kind} {} {} {user} {signs} {} {checked}\n",
            word(id),
            word(&p.host),
            p.port,
            option(country.as_deref())
        ));
    }
    keep(&mut text, unknown);
    text
}
