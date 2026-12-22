//! Signing in, for the launcher's window and for the running game: the game starts this program as
//! `mors-launcher broker <command>`, without a window. Accounts are kept in the shared folder
//! (`mors_core::share`); Microsoft ones by Horizon's program, which is asked each time.
//!
//! The answer is `key value` lines on stdout, why something failed is on stderr for the player, and
//! the exit code says which of the two. A token comes in on stdin (one line) and goes out on stdout,
//! never in an argument, where every program could read it.
//!
//! ```text
//! accounts             account <id> <name>, one line each
//! session <id>         name …, uuid …, token …
//! add-access           < token           id …, done <name>
//! add-refresh [app]    < token           id …, done <name>, or needs-app
//! add-token            < token or cookie file contents       id …, done <name>
//! sign-in              < cancel (if so)  code <link> <code>, then id …, done <name>
//! check <id>           done <name>, or ended
//! remove <id>          done <name>
//! ```
//!
//! `needs-app`: none of the supported OAuth clients accepted the refresh token.
//! `ended`: only a new sign-in or token brings the account back.

use crate::{
    accounts::{microsoft_id, plain},
    cli::{self, Cli, INSTANCE},
    home::{CliInstalled, Home},
    net,
};
use mors_core::share::{Account, AccountKind, Shared, session_key};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "XboxLive.signin offline_access";
/// Microsoft client used by the classic Minecraft Java sign-in flow.
const MINECRAFT_APP: &str = "00000000402b5328";
/// Microsoft client registered by Prism Launcher, used by clients that follow its Azure flow.
const PRISM_APP: &str = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";
const REFRESH_APPS: [&str; 2] = [MINECRAFT_APP, PRISM_APP];
const MINECRAFT_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const MINECRAFT_REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";
const MAX_CREDENTIAL: usize = 64 * 1024;
/// A Minecraft token is renewed when less than this is left of it (seconds).
const SPARE: u64 = 600;
/// How long one renewal waits for another program's.
const RENEWING: Duration = Duration::from_secs(60);

/// The shared folder in the launcher's own, what older versions of the mod kept in the instance
/// taken over. What fails there is said by what needs it (`Shared::proxy_in_use`).
pub fn open(home: &Home) -> Shared {
    let shared = Shared::at(&home.root);
    let _ = shared.migrate(&home.game().join("instances").join(INSTANCE).join("horizon-mods/.horizon-mod-data/mors"));
    shared
}

/// Why an account can't be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    /// The refresh token and the app ID don't belong together.
    NeedsApp,
    /// The sign-in is over.
    Ended(String),
    Other(String),
}

impl From<String> for Fail {
    fn from(say: String) -> Fail {
        Fail::Other(say)
    }
}

impl From<&str> for Fail {
    fn from(say: &str) -> Fail {
        Fail::Other(say.into())
    }
}

impl From<Fail> for String {
    fn from(f: Fail) -> String {
        match f {
            Fail::NeedsApp => "Microsoft refused this refresh token for the supported sign-in apps. It may have expired or come from an app Mors cannot use; sign in again or paste a newer token.".into(),
            Fail::Ended(say) | Fail::Other(say) => say,
        }
    }
}

/// What a server asks for when a player joins. Not `Debug`: it has the token in it.
pub struct Session {
    pub name: String,
    pub uuid: String,
    pub token: String,
}

/// Where the requests go: the real services, or a stand-in in tests.
#[derive(Clone)]
struct Endpoints {
    microsoft: String,
    microsoft_legacy: String,
    xbox: String,
    xsts: String,
    minecraft: String,
}

impl Endpoints {
    fn live() -> Endpoints {
        Endpoints {
            microsoft: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
            microsoft_legacy: "https://login.live.com/oauth20_token.srf".into(),
            xbox: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            minecraft: "https://api.minecraftservices.com".into(),
        }
    }
}

struct Broker<'a> {
    shared: &'a Shared,
    /// Horizon's program, once it is installed.
    cli: Option<Cli>,
    to: Endpoints,
}

fn broker(home: &Home) -> Broker<'static> {
    let cli = home.load().cli.filter(CliInstalled::present).map(|c| Cli::new(c.program, home));
    Broker { shared: net::shared(), cli, to: Endpoints::live() }
}

/// The program's Microsoft accounts as they are now in the shared list: new ones added, those
/// signed out there taken off. With none chosen, or the chosen one gone, the program's choice is the current one.
pub fn merge_microsoft(shared: &Shared, list: &[cli::Account]) -> Result<(), String> {
    shared.edit_accounts(|all| {
        all.list.retain(|a| a.kind != AccountKind::Microsoft || list.iter().any(|m| microsoft_id(&m.uuid) == a.id));
        for m in list {
            let id = microsoft_id(&m.uuid);
            let account = Account {
                id,
                name: m.name.clone(),
                uuid: Some(plain(&m.uuid)),
                kind: AccountKind::Microsoft,
                expires: None,
                ended: m.expired(),
                proxy: None,
            };
            match all.list.iter_mut().find(|a| a.id == account.id) {
                Some(a) => {
                    let proxy = a.proxy.clone();
                    *a = Account { proxy, ..account };
                }
                None => all.list.push(account),
            }
        }
        if all.current.as_ref().is_none_or(|c| !all.list.iter().any(|a| a.id == *c)) {
            all.current = list.iter().find(|m| m.selected).map(|m| microsoft_id(&m.uuid));
        }
    })
}

pub fn session(home: &Home, id: &str) -> Result<Session, Fail> {
    broker(home).session(id)
}

pub fn add_access(home: &Home, token: &str) -> Result<Account, Fail> {
    broker(home).add_access(token)
}

pub fn add_refresh(home: &Home, app: &str, token: &str) -> Result<Account, Fail> {
    broker(home).add_refresh(app, token)
}

/// Adds a pasted token or cookie export without asking the player to choose its type.
pub fn add_token(home: &Home, text: &str) -> Result<Account, Fail> {
    broker(home).add_token(text)
}

/// Whether the account still works: its name and state in the list follow.
pub fn check(home: &Home, id: &str) -> Result<(), String> {
    broker(home).check(id).map(drop).map_err(String::from)
}

/// Signs the account out where it was signed in, and forgets it.
pub fn remove(home: &Home, id: &str) -> Result<(), String> {
    broker(home).remove(id).map(drop).map_err(String::from)
}

/// The sign-in page to open in the browser.
///
/// Do not append `?otc=<code>` to `microsoft.com/link`: Microsoft's device-code
/// endpoint rejects pre-filled OTC redirects for some first-party client IDs with
/// an `invalid_request` consent error. Opening the plain link lets the player enter
/// or paste the code shown in the launcher.
pub fn with_code(link: &str, _code: &str) -> String {
    link.trim_end_matches('/').to_owned()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// When a Minecraft token runs out, as it says itself (a JWT's `exp`).
fn expiry(token: &str) -> Option<u64> {
    let part = token.split('.').nth(1)?;
    let mut bytes = Vec::new();
    let (mut bits, mut have) = (0u32, 0);
    for c in part.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            bytes.push((bits >> have) as u8);
        }
    }
    serde_json::from_slice::<Value>(&bytes).ok()?.get("exp")?.as_u64()
}

/// A token as it may stand in a header.
fn a_token(text: &str) -> Result<&str, Fail> {
    let t = text.trim();
    if t.is_empty() {
        return Err("Paste a token first.".into());
    }
    if t.len() > 16 * 1024 || !t.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("That is not a token.".into());
    }
    Ok(t)
}

enum Credential {
    Access(String),
    Refresh(String),
    Cookie(String),
    Either(String),
}

/// Finds common account export fields before interpreting a raw token.
fn credential(text: &str) -> Result<Credential, Fail> {
    let text = text.trim().trim_start_matches('\u{feff}');
    if text.is_empty() {
        return Err("Paste a token or drop a cookie file first.".into());
    }
    if text.len() > MAX_CREDENTIAL {
        return Err("That token or cookie file is too large.".into());
    }

    if text.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            for key in [
                "refresh_token",
                "refreshToken",
                "ms_refresh_token",
                "microsoft_refresh_token",
                "microsoftRefreshToken",
            ] {
                if let Some(token) = field(&value, key) {
                    return Ok(Credential::Refresh(clean_token(&token).to_owned()));
                }
            }
            for key in ["access_token", "accessToken", "mc_access_token", "mcToken", "minecraftAccessToken", "token"] {
                if let Some(token) = field(&value, key) {
                    return Ok(Credential::Either(clean_token(&token).to_owned()));
                }
            }
            if value.get("cookies").is_some_and(Value::is_array) {
                return Ok(Credential::Cookie(text.to_owned()));
            }
        }
    }
    if text.starts_with('[') && serde_json::from_str::<Value>(text).ok().is_some_and(|v| v.as_array().is_some()) {
        return Ok(Credential::Cookie(text.to_owned()));
    }

    if text
        .lines()
        .any(|line| line.trim_start().starts_with("# Netscape HTTP Cookie File") || line.starts_with("#HttpOnly_"))
    {
        return Ok(Credential::Cookie(text.to_owned()));
    }
    if text.trim_start().get(..7).is_some_and(|s| s.eq_ignore_ascii_case("cookie:")) {
        return Ok(Credential::Cookie(text.to_owned()));
    }

    let token = clean_token(text);
    if token.starts_with("M.") {
        return Ok(Credential::Refresh(a_token(token)?.to_owned()));
    }
    if token.starts_with("eyJ") {
        return Ok(Credential::Access(a_token(token)?.to_owned()));
    }
    if token.contains(['\n', '\r']) {
        return Ok(Credential::Cookie(text.to_owned()));
    }
    Ok(Credential::Either(a_token(token)?.to_owned()))
}

fn clean_token(raw: &str) -> &str {
    let mut token = raw.trim().trim_matches(|c| c == '"' || c == '\'');
    if token.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("bearer ")) {
        token = token[7..].trim();
    }
    for prefix in ["refresh_token=", "refreshToken=", "access_token=", "accessToken="] {
        if token.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix)) {
            token = token[prefix.len()..].trim_matches(|c| c == '"' || c == '\'');
            break;
        }
    }
    // Several exporters prepend the Minecraft name but leave the token itself unchanged.
    if let Some((_, tail)) = token.split_once(':') {
        let tail = tail.trim_matches(|c| c == '"' || c == '\'');
        if tail.starts_with("M.") || tail.starts_with("eyJ") {
            token = tail;
        }
    }
    token
}

/// Cookie file values are sent only to login.live.com. Netscape rows from other domains are ignored.
fn cookie_header(text: &str) -> Result<String, Fail> {
    let text = text.trim().trim_start_matches('\u{feff}');
    if text.len() > MAX_CREDENTIAL {
        return Err("That cookie file is too large.".into());
    }
    let mut pairs = Vec::<(String, String)>::new();
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        let cookies = value.get("cookies").and_then(Value::as_array).or_else(|| value.as_array());
        if let Some(cookies) = cookies {
            for cookie in cookies {
                let Some(domain) = field(cookie, "domain") else { continue };
                let domain = domain.trim_start_matches('.').to_ascii_lowercase();
                if domain != "login.live.com" && domain != "live.com" {
                    continue;
                }
                let Some(name) = field(cookie, "name") else { continue };
                let Some(value) = field(cookie, "value") else { continue };
                let path = field(cookie, "path").unwrap_or_else(|| "/".into());
                let expires = cookie.get("expirationDate").and_then(Value::as_f64).unwrap_or(0.0) as u64;
                if (path == "/" || "/oauth20_authorize.srf".starts_with(path.trim_end_matches('/')))
                    && (expires == 0 || expires > now())
                    && cookie_pair(&name, &value)
                {
                    pairs.push((name, value));
                }
            }
        }
    }
    if pairs.is_empty() {
        if let Some((_, header)) = text
            .lines()
            .find(|line| line.trim_start().get(..7).is_some_and(|s| s.eq_ignore_ascii_case("cookie:")))
            .and_then(|line| line.split_once(':'))
        {
            for pair in header.split(';') {
                let Some((name, value)) = pair.trim().split_once('=') else { continue };
                if cookie_pair(name.trim(), value.trim()) {
                    pairs.push((name.trim().to_owned(), value.trim().to_owned()));
                }
            }
        } else {
            for line in text.lines() {
                let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
                if line.trim().is_empty() || line.trim_start().starts_with('#') {
                    continue;
                }
                let columns: Vec<_> = line.split('\t').collect();
                if columns.len() != 7 {
                    continue;
                }
                let domain = columns[0].trim_start_matches('.').to_ascii_lowercase();
                let include_subdomains = columns[1].eq_ignore_ascii_case("true");
                let path = columns[2];
                let expires = columns[4].parse::<u64>().unwrap_or(0);
                let domain_matches = domain == "login.live.com" || domain == "live.com" && include_subdomains;
                let path_matches = path == "/" || "/oauth20_authorize.srf".starts_with(path.trim_end_matches('/'));
                if !domain_matches || !path_matches || expires != 0 && expires <= now() {
                    continue;
                }
                let name = columns[5].trim();
                let value = columns[6].trim();
                if cookie_pair(name, value) {
                    pairs.push((name.to_owned(), value.to_owned()));
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    pairs.retain(|(name, _)| seen.insert(name.clone()));
    if pairs.is_empty() {
        return Err(
            "The file has no usable login.live.com cookies. Export a signed-in Microsoft cookie file and try again."
                .into(),
        );
    }
    Ok(pairs.into_iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; "))
}

fn cookie_pair(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b';' | b'"' | b'\\'))
}

fn base64_url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    for chunk in bytes.chunks(3) {
        let a = u32::from(chunk[0]);
        let b = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let c = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let bits = a << 16 | b << 8 | c;
        out.push(TABLE[((bits >> 18) & 63) as usize] as char);
        out.push(TABLE[((bits >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((bits >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(bits & 63) as usize] as char);
        }
    }
    out
}

fn query_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap().to_ascii_uppercase());
            out.push(char::from_digit(u32::from(byte & 15), 16).unwrap().to_ascii_uppercase());
        }
    }
    out
}

fn query_value(url: &str, wanted: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|part| {
        let (key, value) = part.split_once('=')?;
        (query_decode(key).as_deref() == Some(wanted)).then(|| query_decode(value)).flatten()
    })
}

fn query_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut chars = text.bytes();
    while let Some(byte) = chars.next() {
        match byte {
            b'+' => bytes.push(b' '),
            b'%' => {
                let high = chars.next()?;
                let low = chars.next()?;
                let hex = |b| match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                };
                bytes.push(hex(high)? << 4 | hex(low)?);
            }
            _ => bytes.push(byte),
        }
    }
    String::from_utf8(bytes).ok()
}

fn field(v: &Value, name: &str) -> Option<String> {
    v.get(name).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

struct Renewed {
    refresh: String,
    /// Microsoft's, for Xbox Live.
    access: String,
}

struct Minecraft {
    token: String,
    expires: u64,
}

impl Broker<'_> {
    /// Directly: Microsoft is no game server, and game proxies commonly refuse it. No redirect is followed: there is a token in it.
    fn agent(&self) -> Result<ureq::Agent, Fail> {
        let builder = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("mors-launcher/", env!("CARGO_PKG_VERSION")));
        Ok(net::through(builder, None)?)
    }

    /// The answer's status and JSON. What fails is said without what was sent.
    fn read(who: &str, answer: Result<ureq::Response, ureq::Error>) -> Result<(u16, Value), Fail> {
        match answer {
            Ok(r) | Err(ureq::Error::Status(_, r)) => {
                let status = r.status();
                let text = r.into_string().map_err(|_| format!("{who} stopped answering."))?;
                Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
            }
            Err(ureq::Error::Transport(t)) => Err(format!("{who} could not be reached: {}.", t.kind()).into()),
        }
    }

    fn account(&self, id: &str) -> Result<Account, Fail> {
        Ok(self
            .shared
            .accounts()?
            .list
            .into_iter()
            .find(|a| a.id == id)
            .ok_or("That account is not in the list any more.")?)
    }

    /// Changes one account of the list, if it is still there.
    fn change(&self, id: &str, f: impl FnOnce(&mut Account)) -> Result<(), Fail> {
        Ok(self.shared.edit_accounts(|all| all.list.iter_mut().find(|a| a.id == id).map(f)).map(drop)?)
    }

    fn cli(&self) -> Result<&Cli, Fail> {
        self.cli.as_ref().ok_or("Horizon's launcher program is not installed yet: open Mors' launcher once.".into())
    }

    fn merge(&self) -> Result<(), Fail> {
        Ok(merge_microsoft(self.shared, &self.cli()?.accounts()?)?)
    }

    fn ended(&self, account: &Account) -> Fail {
        let _ = self.change(&account.id, |a| a.ended = true);
        Fail::Ended(match account.kind {
            AccountKind::Microsoft => format!("{}'s sign-in is over. Sign in again.", account.name),
            _ => format!("{}'s token does not work any more. Add a new one.", account.name),
        })
    }

    // ---- what is asked of it

    fn session(&self, id: &str) -> Result<Session, Fail> {
        let account = self.account(id)?;
        let uuid = || account.uuid.clone().ok_or(Fail::from("That account has no UUID."));
        match &account.kind {
            AccountKind::Offline => Err("An offline name has no sign-in.".into()),
            AccountKind::Microsoft => {
                let cli = self.cli()?;
                match cli.game_session(&uuid()?) {
                    Ok(s) => Ok(Session { name: s.name, uuid: plain(&s.uuid), token: s.access_token }),
                    Err(say) => {
                        // The program knows whether it is over or only out of reach.
                        self.merge()?;
                        if self.account(id)?.ended { Err(Fail::Ended(say)) } else { Err(Fail::Other(say)) }
                    }
                }
            }
            AccountKind::Access => {
                if account.ended || account.expires.is_some_and(|t| t <= now()) {
                    return Err(self.ended(&account));
                }
                let token = self.shared.token(id)?.ok_or_else(|| self.ended(&account))?;
                Ok(Session { name: account.name.clone(), uuid: uuid()?, token })
            }
            AccountKind::Refresh { app } => {
                // One at a time, in every program: a refresh token may work only once.
                let _renewing = self.shared.hold("renew", RENEWING)?;
                if let Some(token) = self.kept(id)? {
                    return Ok(Session { name: account.name.clone(), uuid: uuid()?, token });
                }
                let refresh = self.shared.token(id)?.ok_or_else(|| self.ended(&account))?;
                let (app, new) = match self.renew_any(Some(app), &refresh) {
                    // It worked with this app before: now it is over.
                    Err(Fail::NeedsApp | Fail::Ended(_)) => return Err(self.ended(&account)),
                    other => other?,
                };
                // Kept before anything else can fail: the old one may be used up.
                self.account(id)?;
                self.shared.set_token(id, Some(&new.refresh))?;
                let mc = self.minecraft(&new.access, app == MINECRAFT_APP)?;
                let (uuid, name) = self.profile(&mc.token)?;
                self.account(id)?;
                self.shared.set_token(&session_key(id), Some(&format!("{} {}", mc.expires, mc.token)))?;
                self.change(id, |a| {
                    a.name = name.clone();
                    a.ended = false;
                    if let AccountKind::Refresh { app: saved } = &mut a.kind {
                        *saved = app.clone();
                    }
                })?;
                Ok(Session { name, uuid, token: mc.token })
            }
        }
    }

    /// The Minecraft token made at the last renewal, while it lasts.
    fn kept(&self, id: &str) -> Result<Option<String>, Fail> {
        let kept = self.shared.token(&session_key(id))?;
        Ok(kept.and_then(|k| {
            let (until, token) = k.split_once(' ')?;
            (until.parse::<u64>().ok()? > now() + SPARE).then(|| token.to_owned())
        }))
    }

    fn add_access(&self, token: &str) -> Result<Account, Fail> {
        let token = a_token(token)?;
        let expires = expiry(token);
        if expires.is_some_and(|t| t <= now()) {
            return Err(Fail::Ended("That token has run out.".into()));
        }
        let (uuid, name) = self.profile(token)?;
        let account = Account {
            id: format!("token:{uuid}"),
            name,
            uuid: Some(uuid),
            kind: AccountKind::Access,
            expires,
            ended: false,
            proxy: None,
        };
        self.shared.add_account(account.clone(), Some(token))?;
        Ok(account)
    }

    fn add_token(&self, text: &str) -> Result<Account, Fail> {
        match credential(text)? {
            Credential::Access(token) => self.add_access(&token),
            Credential::Refresh(token) => self.add_refresh("", &token),
            Credential::Cookie(text) => self.add_cookie(&text),
            Credential::Either(token) => match self.add_access(&token) {
                Ok(account) => Ok(account),
                Err(Fail::Ended(_)) => self.add_refresh("", &token),
                Err(other) => Err(other),
            },
        }
    }

    fn add_refresh(&self, app: &str, token: &str) -> Result<Account, Fail> {
        let (app, token) = (app.trim(), a_token(token)?);
        if !app.is_empty() && !app.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(Fail::NeedsApp);
        }
        let _renewing = self.shared.hold("renew", RENEWING)?;
        let preferred = (!app.is_empty()).then_some(app);
        let (app, new) = self.renew_any(preferred, token)?;
        self.add_renewed(&app, new)
    }

    fn add_renewed(&self, app: &str, new: Renewed) -> Result<Account, Fail> {
        let mc = self.minecraft(&new.access, app == MINECRAFT_APP)?;
        let (uuid, name) = self.profile(&mc.token)?;
        let account = Account {
            id: format!("token:{uuid}"),
            name,
            uuid: Some(uuid),
            kind: AccountKind::Refresh { app: app.into() },
            expires: None,
            ended: false,
            proxy: None,
        };
        self.shared.add_account(account.clone(), Some(&new.refresh))?;
        self.shared.set_token(&session_key(&account.id), Some(&format!("{} {}", mc.expires, mc.token)))?;
        self.shared.edit_accounts(|all| all.last_app = Some(app.to_owned()))?;
        Ok(account)
    }

    /// Tries the known OAuth clients in a stable order; old accounts can put their saved client first.
    fn renew_any(&self, preferred: Option<&str>, refresh: &str) -> Result<(String, Renewed), Fail> {
        let mut apps = Vec::with_capacity(REFRESH_APPS.len() + 1);
        if let Some(app) = preferred.filter(|app| !app.is_empty()) {
            apps.push(app.to_owned());
        }
        for app in REFRESH_APPS {
            if !apps.iter().any(|known| known == app) {
                apps.push(app.to_owned());
            }
        }
        for app in apps {
            match self.renew(&app, refresh) {
                Ok(new) => return Ok((app, new)),
                Err(Fail::NeedsApp) => {}
                Err(other) => return Err(other),
            }
        }
        Err(Fail::NeedsApp)
    }

    /// Exchanges a browser-exported Microsoft session cookie through the legacy OAuth redirect.
    fn add_cookie(&self, text: &str) -> Result<Account, Fail> {
        let cookie = cookie_header(text)?;
        let _renewing = self.shared.hold("renew", RENEWING)?;
        let mut verifier_bytes = [0u8; 32];
        getrandom::fill(&mut verifier_bytes).map_err(|_| "A secure sign-in could not be started on this device.")?;
        let verifier = base64_url(&verifier_bytes);
        let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
        let mut state_bytes = [0u8; 24];
        getrandom::fill(&mut state_bytes).map_err(|_| "A secure sign-in could not be started on this device.")?;
        let state = base64_url(&state_bytes);
        let authorize = format!(
            "https://login.live.com/oauth20_authorize.srf?client_id={MINECRAFT_APP}&response_type=code&redirect_uri={}&scope={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&prompt=none",
            query_encode(MINECRAFT_REDIRECT),
            query_encode(MINECRAFT_SCOPE),
        );
        let response = match self.agent()?.get(&authorize).set("Cookie", &cookie).set("Accept", "text/html").call() {
            Ok(response) | Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(error)) => {
                return Err(format!("Microsoft's sign-in page could not be reached: {}.", error.kind()).into());
            }
        };
        let status = response.status();
        let location = response.header("Location").map(str::to_owned);
        let _ = response.into_string();
        let location = location.ok_or_else(|| {
            if status == 429 {
                Fail::Other("Too many sign-ins in a short time. Wait a minute and try again.".into())
            } else {
                Fail::Other("Microsoft did not accept this cookie file for a silent sign-in. Try a newer export or use Microsoft sign-in.".into())
            }
        })?;
        let returned_state = query_value(&location, "state");
        if returned_state.as_deref() != Some(state.as_str()) {
            return Err("Microsoft's sign-in reply did not match this request.".into());
        }
        if let Some(error) = query_value(&location, "error") {
            let _ = error;
            return Err("Microsoft did not accept this cookie file for a silent sign-in. Try a newer export or use Microsoft sign-in.".into());
        }
        let code = query_value(&location, "code").ok_or("Microsoft's sign-in reply had no authorization code.")?;
        let (status, response) = Self::read(
            "Microsoft",
            self.agent()?.post(&self.to.microsoft_legacy).send_form(&[
                ("grant_type", "authorization_code"),
                ("client_id", MINECRAFT_APP),
                ("code", &code),
                ("redirect_uri", MINECRAFT_REDIRECT),
                ("code_verifier", &verifier),
                ("scope", MINECRAFT_SCOPE),
            ]),
        )?;
        if status != 200 {
            return Err(
                "Microsoft did not exchange the cookie sign-in. Use Microsoft sign-in or paste a fresh token.".into()
            );
        }
        let access = field(&response, "access_token").ok_or("Microsoft's sign-in answer did not read.")?;
        let refresh = field(&response, "refresh_token").unwrap_or_default();
        if !refresh.is_empty() {
            self.add_renewed(MINECRAFT_APP, Renewed { access, refresh })
        } else {
            let mc = self.minecraft(&access, true)?;
            let expires = Some(mc.expires);
            let (uuid, name) = self.profile(&mc.token)?;
            let account = Account {
                id: format!("token:{uuid}"),
                name,
                uuid: Some(uuid),
                kind: AccountKind::Access,
                expires,
                ended: false,
                proxy: None,
            };
            self.shared.add_account(account.clone(), Some(&mc.token))?;
            Ok(account)
        }
    }

    fn check(&self, id: &str) -> Result<String, Fail> {
        let account = self.account(id)?;
        match account.kind {
            AccountKind::Offline => {}
            AccountKind::Microsoft => {
                let cli = self.cli()?;
                let renewed = cli.refresh(account.uuid.as_deref().unwrap_or_default());
                self.merge()?;
                if self.account(id)?.ended {
                    return Err(self.ended(&account));
                }
                renewed?;
            }
            AccountKind::Access | AccountKind::Refresh { .. } => {
                // Asked again even when it was over: a service may have been wrong about it.
                let token = match account.kind {
                    AccountKind::Access => self.shared.token(id)?.ok_or_else(|| self.ended(&account))?,
                    _ => self.session(id)?.token,
                };
                let found = match (self.profile(&token), &account.kind) {
                    // The kept Minecraft token was taken back early: the refresh token decides.
                    (Err(Fail::Ended(_)), AccountKind::Refresh { .. }) => {
                        self.shared.set_token(&session_key(id), None)?;
                        self.session(id).map(|s| (s.uuid, s.name))
                    }
                    (found, _) => found,
                };
                match found {
                    Ok((_, name)) => self.change(id, |a| (a.name, a.ended) = (name, false))?,
                    Err(Fail::Ended(_)) => return Err(self.ended(&account)),
                    Err(other) => return Err(other),
                }
            }
        }
        Ok(self.account(id)?.name)
    }

    fn remove(&self, id: &str) -> Result<String, Fail> {
        let account = self.account(id)?;
        if let (AccountKind::Microsoft, Some(uuid)) = (&account.kind, &account.uuid) {
            let cli = self.cli()?;
            if cli.accounts()?.iter().any(|a| plain(&a.uuid) == *uuid) {
                cli.sign_out(uuid)?;
            }
        }
        self.shared.edit_accounts(|all| all.list.retain(|a| a.id != id))?;
        Ok(account.name)
    }

    /// Signs in through Horizon's program: `on_code` gets the page and the code once they are known,
    /// `on_pid` the program to stop should the player give up.
    fn sign_in(&self, on_code: &mut dyn FnMut(&str, &str), on_pid: &mut dyn FnMut(u32)) -> Result<Account, Fail> {
        let cli = self.cli()?;
        let name = cli.sign_in(&mut |link, code| on_code(&with_code(link, code), code), &mut |_| {}, on_pid)?;
        let list = cli.accounts()?;
        merge_microsoft(self.shared, &list)?;
        // The program selects the one that just signed in.
        let signed = list
            .iter()
            .find(|a| a.name == name)
            .or_else(|| list.iter().find(|a| a.selected))
            .ok_or("The sign-in left no account.")?;
        self.account(&microsoft_id(&signed.uuid))
    }

    // ---- Microsoft, Xbox Live, Minecraft

    fn renew(&self, app: &str, refresh: &str) -> Result<Renewed, Fail> {
        let legacy = app == MINECRAFT_APP;
        let mut form = vec![
            ("grant_type", "refresh_token"),
            ("client_id", app),
            ("refresh_token", refresh),
            ("scope", if legacy { MINECRAFT_SCOPE } else { SCOPE }),
        ];
        let endpoint = if legacy {
            form.push(("redirect_uri", MINECRAFT_REDIRECT));
            &self.to.microsoft_legacy
        } else {
            &self.to.microsoft
        };
        let (status, v) = Self::read("Microsoft", self.agent()?.post(endpoint).send_form(&form))?;
        if status == 200 {
            let access = field(&v, "access_token").ok_or("Microsoft's answer did not read.")?;
            return Ok(Renewed { access, refresh: field(&v, "refresh_token").unwrap_or_else(|| refresh.to_owned()) });
        }
        match field(&v, "error").as_deref() {
            // Microsoft says the same of a token that is too old and of another app's.
            Some("invalid_grant" | "invalid_client" | "unauthorized_client" | "invalid_request" | "invalid_scope") => {
                Err(Fail::NeedsApp)
            }
            _ if status == 429 => Err("Too many sign-ins in a short time. Wait a minute and try again.".into()),
            _ => Err(format!("Microsoft did not renew the sign-in (it answered {status}).").into()),
        }
    }

    fn minecraft(&self, microsoft: &str, legacy: bool) -> Result<Minecraft, Fail> {
        let agent = self.agent()?;
        let refused = "Xbox Live refused the sign-in.";
        let ticket = format!("{}={microsoft}", if legacy { "t" } else { "d" });
        let ask = json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": ticket },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        });
        let (status, user) = Self::read("Xbox Live", agent.post(&self.to.xbox).send_json(ask))?;
        let user = field(&user, "Token").filter(|_| status == 200).ok_or(refused)?;
        let ask = json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [user] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        });
        let (status, xsts) = Self::read("Xbox Live", agent.post(&self.to.xsts).send_json(ask))?;
        if let Some(code) = xsts.get("XErr").and_then(Value::as_u64) {
            return Err(match code {
                2148916233 => {
                    "This Microsoft account has no Xbox profile yet. Make one at xbox.com, then try again.".into()
                }
                2148916235 => "Xbox Live is not available in this account's country.".into(),
                2148916236 | 2148916237 => "Xbox wants this account's age checked first, at xbox.com.".into(),
                2148916238 => "This is a child's account: an adult has to add it to a family first.".into(),
                _ => format!("{refused} (error {code})").into(),
            });
        }
        let hash = xsts.pointer("/DisplayClaims/xui/0/uhs").and_then(Value::as_str);
        let (Some(token), Some(hash)) = (field(&xsts, "Token").filter(|_| status == 200), hash) else {
            return Err(refused.into());
        };
        let who = format!("XBL3.0 x={hash};{token}");
        // The newer way in first: the older one's token names no profile for a new account, and
        // servers refuse it. Not every app may use the newer one.
        let mut answer = Self::read(
            "Minecraft's service",
            agent
                .post(&format!("{}/launcher/login", self.to.minecraft))
                .send_json(json!({ "xtoken": who, "platform": "PC_LAUNCHER" })),
        );
        if !matches!(&answer, Ok((200, v)) if field(v, "access_token").is_some()) {
            answer = Self::read(
                "Minecraft's service",
                agent
                    .post(&format!("{}/authentication/login_with_xbox", self.to.minecraft))
                    .send_json(json!({ "identityToken": who })),
            );
        }
        let (status, v) = answer?;
        match (status, field(&v, "access_token")) {
            (200, Some(token)) => {
                let lasts = v.get("expires_in").and_then(Value::as_u64).unwrap_or(86_400).min(7 * 86_400);
                Ok(Minecraft { token, expires: now() + lasts })
            }
            (403, _) => Err("Minecraft's service does not accept sign-ins from this token's app.".into()),
            (429, _) => Err("Too many sign-ins in a short time. Wait a minute and try again.".into()),
            _ => Err("Minecraft's service refused the sign-in.".into()),
        }
    }

    /// Whose Minecraft token it is: UUID and name.
    fn profile(&self, token: &str) -> Result<(String, String), Fail> {
        let ask = self
            .agent()?
            .get(&format!("{}/minecraft/profile", self.to.minecraft))
            .set("Authorization", &format!("Bearer {token}"));
        let (status, v) = Self::read("Minecraft's service", ask.call())?;
        match status {
            200 => {
                let uuid = field(&v, "id").map(|id| plain(&id)).filter(|id| id.len() == 32);
                Ok(uuid.zip(field(&v, "name")).ok_or("Minecraft's answer did not read.")?)
            }
            401 | 403 => Err(Fail::Ended("Minecraft's service refused that token: it has run out or is none.".into())),
            404 => Err("That account has no Minecraft profile: it does not own the game.".into()),
            429 => Err("Too many checks in a short time. Wait a minute and try again.".into()),
            _ => Err(format!("Minecraft's service can't say now (it answered {status}).").into()),
        }
    }
}

// ---- the command

/// The exit code, when this program was started as `broker …`: no window then.
pub fn command() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "broker" {
        return None;
    }
    let args: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
    let home = Home::locate();
    if let ["skin", who] = args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        return Some(match crate::skins::write(&home, &net::shared().dir, who) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    let legacy_refresh = args.first().is_some_and(|arg| arg == "add-refresh");
    Some(match run(&broker(&home), &args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => 0,
        Err(fail) => {
            match &fail {
                Fail::NeedsApp if legacy_refresh => put("needs-app"),
                Fail::NeedsApp => {}
                Fail::Ended(_) => put("ended"),
                Fail::Other(_) => {}
            }
            eprintln!("{}", String::from(fail));
            1
        }
    })
}

/// A line of the answer, there at once. The game may have stopped listening: no reason to panic.
fn put(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// One line of stdin: whoever asks need not close it.
fn one_line() -> Result<String, Fail> {
    let mut line = String::new();
    std::io::stdin().lock().take(64 * 1024).read_line(&mut line).map_err(|_| "No token came in.")?;
    Ok(line)
}

fn input_text() -> Result<String, Fail> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_CREDENTIAL + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "No token or cookie file came in.")?;
    if bytes.len() > MAX_CREDENTIAL {
        return Err("That token or cookie file is too large.".into());
    }
    String::from_utf8(bytes).map_err(|_| "The token or cookie file is not UTF-8.".into())
}

fn added(account: Account) {
    put(&format!("id {}", account.id));
    put(&format!("done {}", account.name));
}

fn run(b: &Broker<'_>, args: &[&str]) -> Result<(), Fail> {
    match args {
        ["accounts"] => {
            if b.cli.is_some() {
                b.merge()?;
            }
            for a in b.shared.accounts()?.list {
                put(&format!("account {} {}", a.id, a.name));
            }
        }
        ["session", id] => {
            let s = b.session(id)?;
            put(&format!("name {}\nuuid {}\ntoken {}", s.name, s.uuid, s.token));
        }
        ["add-access"] => added(b.add_access(&one_line()?)?),
        ["add-refresh"] => added(b.add_refresh("", &one_line()?)?),
        ["add-refresh", app] => added(b.add_refresh(app, &one_line()?)?),
        ["add-token"] => added(b.add_token(&input_text()?)?),
        ["sign-in"] => {
            let (pid, cancelled) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
            {
                let (pid, cancelled) = (pid.clone(), cancelled.clone());
                // Horizon's program waits for the player until its code runs out: told to stop, it
                // must not finish a sign-in nobody waits for.
                std::thread::spawn(move || {
                    if std::io::stdin().lines().map_while(Result::ok).any(|l| l.trim() == "cancel") {
                        cancelled.store(true, Ordering::SeqCst);
                        match pid.load(Ordering::SeqCst) {
                            0 => {}
                            pid => cli::stop_one(pid),
                        }
                    }
                });
            }
            let signed = b.sign_in(&mut |link, code| put(&format!("code {link} {code}")), &mut |p| {
                pid.store(p, Ordering::SeqCst);
                if cancelled.load(Ordering::SeqCst) {
                    cli::stop_one(p);
                }
            });
            if cancelled.load(Ordering::SeqCst) && signed.is_err() {
                return Err("Sign-in cancelled.".into());
            }
            added(signed?);
        }
        ["check", id] => put(&format!("done {}", b.check(id)?)),
        ["remove", id] => put(&format!("done {}", b.remove(id)?)),
        _ => {
            return Err(
                "broker accounts | skin <uuid or name> | session <id> | add-token | sign-in | check <id> | remove <id>"
                    .into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
