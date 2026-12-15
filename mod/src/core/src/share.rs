//! What the launcher and the game share, live: accounts, proxies and profiles, in one folder both
//! read and write. Free of game types and of any crate: the launcher links this same code.
//!
//! The folder is `$MORS_SHARED` (the launcher sets it for the game it starts), else the mod's own
//! data folder. Every change is made under a lock and put in place whole, so neither side ever
//! reads half a file or undoes the other's change. Both watch `Shared::stamp` and read again when
//! it moves.
//!
//! Tokens and proxy passwords are kept apart from the lists, in files only the player can read.

use crate::proxy::Proxy;
use std::path::{Path, PathBuf};

/// Names the shared folder to the game.
pub const SHARED_ENV: &str = "MORS_SHARED";
/// Names the launcher's program to the game: it signs in and renews tokens (`broker`).
pub const LAUNCHER_ENV: &str = "MORS_LAUNCHER";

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
    /// The folder the environment names, else `data_dir`.
    pub fn open(data_dir: &Path) -> Shared {
        let named = std::env::var_os(SHARED_ENV).map(PathBuf::from).filter(|p| p.is_absolute());
        Shared { dir: named.unwrap_or_else(|| data_dir.to_owned()) }
    }

    pub fn at(dir: impl Into<PathBuf>) -> Shared {
        Shared { dir: dir.into() }
    }

    /// Another value whenever a list or a profile changed, whoever changed it. Cheap.
    pub fn stamp(&self) -> u64 {
        0
    }

    pub fn accounts(&self) -> Result<Accounts, String> {
        Err("Not built yet.".into())
    }

    /// Changes the accounts under the lock: read fresh, given to `f`, written.
    pub fn edit_accounts<R>(&self, _f: impl FnOnce(&mut Accounts) -> R) -> Result<R, String> {
        Err("Not built yet.".into())
    }

    /// An account's token, if it has one here.
    pub fn token(&self, _id: &str) -> Result<Option<String>, String> {
        Err("Not built yet.".into())
    }

    /// Keeps (or with none forgets) an account's token.
    pub fn set_token(&self, _id: &str, _token: Option<&str>) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    pub fn proxies(&self) -> Result<Proxies, String> {
        Err("Not built yet.".into())
    }

    pub fn edit_proxies<R>(&self, _f: impl FnOnce(&mut Proxies) -> R) -> Result<R, String> {
        Err("Not built yet.".into())
    }

    /// The proxy everything goes through now; none when it is off. An error must fail the
    /// connection that asked: it never goes out directly instead.
    pub fn proxy_in_use(&self) -> Result<Option<Proxy>, String> {
        Err("Not built yet.".into())
    }

    /// Every profile, the ones from Mors first.
    pub fn profiles(&self) -> Result<Vec<Profile>, String> {
        Err("Not built yet.".into())
    }

    /// Makes a profile the current one; the open game takes it up by itself.
    pub fn use_profile(&self, _name: &str) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    /// Writes a profile, the text it had before kept among its earlier versions.
    pub fn write_profile(&self, _name: &str, _text: &str) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    /// A new profile copied from another, under a free name near `name`: its name.
    pub fn copy_profile(&self, _from: &str, _name: &str) -> Result<String, String> {
        Err("Not built yet.".into())
    }

    pub fn rename_profile(&self, _from: &str, _to: &str) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    pub fn delete_profile(&self, _name: &str) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    pub fn set_profile_servers(&self, _name: &str, _servers: &[String]) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    pub fn set_profile_hud(&self, _name: &str, _own: bool) -> Result<(), String> {
        Err("Not built yet.".into())
    }

    /// Takes in a profile file the player picked or dropped: its name.
    pub fn import_profile(&self, _file: &Path) -> Result<String, String> {
        Err("Not built yet.".into())
    }

    /// A profile as a file to send: no passwords, keys shared with others, or friends in it.
    pub fn export_profile(&self, _name: &str) -> Result<String, String> {
        Err("Not built yet.".into())
    }

    /// When a profile's earlier versions were written (Unix seconds), newest first.
    pub fn profile_versions(&self, _name: &str) -> Vec<u64> {
        Vec::new()
    }

    /// Brings an earlier version back (the present one becomes an earlier version).
    pub fn restore_profile(&self, _name: &str, _version: u64) -> Result<(), String> {
        Err("Not built yet.".into())
    }
}
