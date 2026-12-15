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
//! add-refresh <app>    < token           id …, done <name>, or needs-app
//! sign-in              < cancel (if so)  code <link> <code>, then id …, done <name>
//! check <id>           done <name>, or ended
//! remove <id>          done <name>
//! ```
//!
//! `needs-app`: the refresh token is another app's than the ID given, which Microsoft refuses.
//! `ended`: only a new sign-in or token brings the account back.

use crate::{
    accounts::{microsoft_id, plain},
    cli::{self, Cli, INSTANCE},
    home::{CliInstalled, Home},
    net,
};
use mors_core::share::{session_key, Account, AccountKind, Shared};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Read, Write},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "XboxLive.signin offline_access";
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
            Fail::NeedsApp => "Microsoft refused this refresh token for this app ID. Give the ID of the app the token was made with, or a newer token.".into(),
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
    xbox: String,
    xsts: String,
    minecraft: String,
}

impl Endpoints {
    fn live() -> Endpoints {
        Endpoints {
            microsoft: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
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
            let account = Account { id, name: m.name.clone(), uuid: Some(plain(&m.uuid)), kind: AccountKind::Microsoft, expires: None, ended: m.expired() };
            match all.list.iter_mut().find(|a| a.id == account.id) {
                Some(a) => *a = account,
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

/// Whether the account still works: its name and state in the list follow.
pub fn check(home: &Home, id: &str) -> Result<(), String> {
    broker(home).check(id).map(drop).map_err(String::from)
}

/// Signs the account out where it was signed in, and forgets it.
pub fn remove(home: &Home, id: &str) -> Result<(), String> {
    broker(home).remove(id).map(drop).map_err(String::from)
}

/// The sign-in page with the code already in it, where the page takes one.
pub fn with_code(link: &str, code: &str) -> String {
    let page = link.trim_end_matches('/').trim_start_matches("https://").trim_start_matches("www.");
    if page == "microsoft.com/link" { format!("{}?otc={code}", link.trim_end_matches('/')) } else { link.to_owned() }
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
        let builder = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(20)).user_agent(concat!("mors-launcher/", env!("CARGO_PKG_VERSION")));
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
        Ok(self.shared.accounts()?.list.into_iter().find(|a| a.id == id).ok_or("That account is not in the list any more.")?)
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
                let new = match self.renew(app, &refresh) {
                    // It worked with this app before: now it is over.
                    Err(Fail::NeedsApp | Fail::Ended(_)) => return Err(self.ended(&account)),
                    other => other?,
                };
                // Kept before anything else can fail: the old one may be used up.
                self.account(id)?;
                self.shared.set_token(id, Some(&new.refresh))?;
                let mc = self.minecraft(&new.access)?;
                let (uuid, name) = self.profile(&mc.token)?;
                self.account(id)?;
                self.shared.set_token(&session_key(id), Some(&format!("{} {}", mc.expires, mc.token)))?;
                self.change(id, |a| (a.name, a.ended) = (name.clone(), false))?;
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
        let account = Account { id: format!("token:{uuid}"), name, uuid: Some(uuid), kind: AccountKind::Access, expires, ended: false };
        self.shared.add_account(account.clone(), Some(token))?;
        Ok(account)
    }

    fn add_refresh(&self, app: &str, token: &str) -> Result<Account, Fail> {
        let (app, token) = (app.trim(), a_token(token)?);
        if app.is_empty() || !app.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(Fail::NeedsApp);
        }
        let _renewing = self.shared.hold("renew", RENEWING)?;
        let new = self.renew(app, token)?;
        let mc = self.minecraft(&new.access)?;
        let (uuid, name) = self.profile(&mc.token)?;
        let account = Account { id: format!("token:{uuid}"), name, uuid: Some(uuid), kind: AccountKind::Refresh { app: app.into() }, expires: None, ended: false };
        self.shared.add_account(account.clone(), Some(&new.refresh))?;
        self.shared.set_token(&session_key(&account.id), Some(&format!("{} {}", mc.expires, mc.token)))?;
        self.shared.edit_accounts(|all| all.last_app = Some(app.to_owned()))?;
        Ok(account)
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
        let signed = list.iter().find(|a| a.name == name).or_else(|| list.iter().find(|a| a.selected)).ok_or("The sign-in left no account.")?;
        self.account(&microsoft_id(&signed.uuid))
    }

    // ---- Microsoft, Xbox Live, Minecraft

    fn renew(&self, app: &str, refresh: &str) -> Result<Renewed, Fail> {
        let form = [("grant_type", "refresh_token"), ("client_id", app), ("refresh_token", refresh), ("scope", SCOPE)];
        let (status, v) = Self::read("Microsoft", self.agent()?.post(&self.to.microsoft).send_form(&form))?;
        if status == 200 {
            let access = field(&v, "access_token").ok_or("Microsoft's answer did not read.")?;
            return Ok(Renewed { access, refresh: field(&v, "refresh_token").unwrap_or_else(|| refresh.to_owned()) });
        }
        match field(&v, "error").as_deref() {
            // Microsoft says the same of a token that is too old and of another app's.
            Some("invalid_grant" | "invalid_client" | "unauthorized_client" | "invalid_request" | "invalid_scope") => Err(Fail::NeedsApp),
            _ if status == 429 => Err("Too many sign-ins in a short time. Wait a minute and try again.".into()),
            _ => Err(format!("Microsoft did not renew the sign-in (it answered {status}).").into()),
        }
    }

    fn minecraft(&self, microsoft: &str) -> Result<Minecraft, Fail> {
        let agent = self.agent()?;
        let refused = "Xbox Live refused the sign-in.";
        let ask = json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={microsoft}") },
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
                2148916233 => "This Microsoft account has no Xbox profile yet. Make one at xbox.com, then try again.".into(),
                2148916235 => "Xbox Live is not available in this account's country.".into(),
                2148916236 | 2148916237 => "Xbox wants this account's age checked first, at xbox.com.".into(),
                2148916238 => "This is a child's account: an adult has to add it to a family first.".into(),
                _ => format!("{refused} (error {code})").into(),
            });
        }
        let hash = xsts.pointer("/DisplayClaims/xui/0/uhs").and_then(Value::as_str);
        let (Some(token), Some(hash)) = (field(&xsts, "Token").filter(|_| status == 200), hash) else { return Err(refused.into()) };
        let who = format!("XBL3.0 x={hash};{token}");
        // The newer way in first: the older one's token names no profile for a new account, and
        // servers refuse it. Not every app may use the newer one.
        let mut answer = Self::read("Minecraft's service", agent.post(&format!("{}/launcher/login", self.to.minecraft)).send_json(json!({ "xtoken": who, "platform": "PC_LAUNCHER" })));
        if !matches!(&answer, Ok((200, v)) if field(v, "access_token").is_some()) {
            answer = Self::read("Minecraft's service", agent.post(&format!("{}/authentication/login_with_xbox", self.to.minecraft)).send_json(json!({ "identityToken": who })));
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
        let ask = self.agent()?.get(&format!("{}/minecraft/profile", self.to.minecraft)).set("Authorization", &format!("Bearer {token}"));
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
    Some(match run(&broker(&home), &args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => 0,
        Err(fail) => {
            match &fail {
                Fail::NeedsApp => put("needs-app"),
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
        ["add-refresh", app] => added(b.add_refresh(app, &one_line()?)?),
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
        _ => return Err("broker accounts | skin <uuid or name> | session <id> | add-access | add-refresh <app id> | sign-in | check <id> | remove <id>".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
