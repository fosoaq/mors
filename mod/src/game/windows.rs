// The Accounts, Proxies and Profiles windows over the title, the game side (core `windows`): they show
// the folder shared with the launcher (core `share`) and change it; what needs the network or a
// sign-in is asked of the launcher's program (`broker`) on a thread. Also keeps the game on the
// account and the proxy that folder names, whichever program changed them, and loads the faces and
// skins drawn. Added as `game::mors_windows`.
use crate::game::Game;
use ::mors::core::lang::trf;
use ::mors::core::share::{Account, AccountKind, Accounts, Checked, LAUNCHER_ENV, Shared};
use ::mors::core::windows::{AccountsWindow, Act, ProfilesWindow, ProxiesWindow, Window};
use ::mors::core::{kit, proxy, runtime, status};
use horizon_client::hud::HudBatch;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn shared() -> &'static Shared {
    ::mors::shared()
}

fn unix_now() -> u64 {
    crate::game::mors_gui::now_ms() / 1000
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum Kind {
    Accounts,
    Proxies,
    Profiles,
}

/// What a thread found, taken up by the next frame.
enum Reply {
    Say(String, bool),
    Code(String, String),
    Done(Result<String, String>),
    NeedsApp,
    Login { id: String, result: Result<(String, u128, String), String> },
}

static REPLIES: Mutex<Vec<Reply>> = Mutex::new(Vec::new());
/// The account last switched to, or being switched to.
static ACCOUNT: Mutex<Option<String>> = Mutex::new(None);
/// The sign-in running: taken away, its answers are dropped.
static SIGN_IN: AtomicBool = AtomicBool::new(false);

fn reply(r: Reply) {
    REPLIES.lock().unwrap_or_else(|e| e.into_inner()).push(r);
}

/// Asks the launcher's program: its `key value` lines go to `line`, a secret goes in through stdin.
/// The error is the program's own words, or why there is no program to ask.
fn broker(args: &[&str], secret: Option<&str>, line: &mut dyn FnMut(&str, &str)) -> Result<(), String> {
    let program = std::env::var_os(LAUNCHER_ENV).ok_or("Start the game from the Mors launcher for this.")?;
    let mut command = Command::new(program);
    if let Some(dir) = std::env::var_os(::mors::core::share::SHARED_ENV) {
        command.env("MORS_LAUNCHER_HOME", dir);
    }
    command.arg("broker").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // No console window flashes up.
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    }
    let mut child = command.spawn().map_err(|_| "The Mors launcher did not start.".to_owned())?;
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(secret.unwrap_or_default().as_bytes());
    }
    if let Some(out) = child.stdout.take() {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            let (key, value) = l.split_once(' ').unwrap_or((&l, ""));
            line(key, value);
        }
    }
    let end = child.wait_with_output().map_err(|e| e.to_string())?;
    if end.status.success() {
        return Ok(());
    }
    let words = String::from_utf8_lossy(&end.stderr);
    Err(words
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map_or_else(|| "That did not work.".into(), |l| l.trim().to_owned()))
}

fn spawn(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("mors-windows".into()).spawn(f);
}

fn fresh(kind: Kind) -> Result<Window, String> {
    let s = shared();
    Ok(match kind {
        Kind::Accounts => {
            let (a, app) = accounts(s)?;
            AccountsWindow::new(a, app).into()
        }
        Kind::Proxies => ProxiesWindow::new(proxies_for_window(s)?).into(),
        Kind::Profiles => ProfilesWindow::new(s.profiles()?).into(),
    })
}

/// The accounts as seen by this window (its own active account marked current), and whether
/// the app's ID must be asked for with a refresh token.
fn accounts(s: &Shared) -> Result<(Accounts, bool), String> {
    let mut a = s.accounts()?;
    if let Some(active) = ::mors::active_account()
        && a.list.iter().any(|acc| acc.id == active)
    {
        a.current = Some(active);
    }
    let needed = a.last_app.is_none();
    Ok((a, needed))
}

/// The proxies as seen by this window: `on` and `current` reflect this window's active account.
fn proxies_for_window(s: &Shared) -> Result<::mors::core::share::Proxies, String> {
    let mut p = s.proxies()?;
    if let Some(active) = ::mors::active_account()
        && let Ok(all) = s.accounts()
        && let Some(acc) = all.list.iter().find(|a| a.id == active)
    {
        match &acc.proxy {
            Some(pid) => {
                p.current = Some(pid.clone());
                p.on = true;
            }
            None => {
                p.on = false;
            }
        }
    }
    Ok(p)
}

/// Opens a window over the title.
pub(in crate::game) fn open(game: &Game<'_>, kind: Kind) {
    crate::game::mors_gui::prepare(game, false);
    let window = match fresh(kind) {
        Ok(w) => w,
        Err(e) => {
            log::warn!("Mors: the shared folder did not read: {e}");
            let mut w: Window = match kind {
                Kind::Accounts => AccountsWindow::new(Accounts::default(), true).into(),
                Kind::Proxies => ProxiesWindow::new(Default::default()).into(),
                Kind::Profiles => ProfilesWindow::new(Vec::new()).into(),
            };
            w.say(&e, false);
            w
        }
    };
    runtime::with(|rt| {
        rt.modules.window = Some(window);
        rt.modules.title.overlay = Some(false);
    });
    if kind == Kind::Accounts {
        // The launcher's Microsoft accounts as they are now.
        spawn(|| drop(broker(&["accounts"], None, &mut |_, _| {})));
    }
}

/// Runs `f` on the open window.
fn window<R>(f: impl FnOnce(&mut Window) -> R) -> Option<R> {
    runtime::with(|rt| rt.modules.window.as_mut().map(f))
}

fn say(text: &str, good: bool) {
    window(|w| w.say(text, good));
}

/// The folder read again into the open window.
fn refresh() {
    let s = shared();
    let failed = window(|w| {
        let r = match w {
            Window::Accounts(a) => accounts(s).map(|(d, app)| a.set_data(d, app)),
            Window::Proxies(p) => proxies_for_window(s).map(|d| p.set_data(d)),
            Window::Profiles(p) => s.profiles().map(|d| p.set_data(d)),
        };
        r.err()
    });
    if let Some(Some(e)) = failed {
        say(&e, false);
    }
}

/// A change of the folder: shown at once, or why it did not happen.
fn change<R>(r: Result<R, String>, done: &str) -> Option<R> {
    let out = match r {
        Ok(v) => {
            if !done.is_empty() {
                say(done, true);
            }
            Some(v)
        }
        Err(e) => {
            say(&e, false);
            None
        }
    };
    refresh();
    out
}

/// What the window asked for.
pub(in crate::game) fn act(game: &mut Game<'_>, acts: Vec<Act>) {
    use horizon_client::clipboard::Clipboard as _;
    let s = shared();
    for a in acts {
        match a {
            Act::Close => crate::game::mors_gui::close_overlay(game),
            Act::CopyText(text) => {
                game.clipboard.set(&text);
                say("Copied", true);
            }
            Act::OpenLink(link) => link_open(&link),
            Act::UseAccount(id) => {
                let name = s.accounts().ok().and_then(|all| all.list.into_iter().find(|a| a.id == id).map(|a| a.name));
                ::mors::set_active_account(Some(id), name);
                follow_account(true);
                refresh();
            }
            Act::CheckAccount(id) => {
                window(|w| w.busy(Some("Checking")));
                spawn(move || match broker(&["check", &id], None, &mut |_, _| {}) {
                    Ok(()) => reply(Reply::Say("It works".into(), true)),
                    Err(e) => reply(Reply::Say(e, false)),
                });
            }
            Act::RemoveAccount(id) => {
                window(|w| w.busy(Some("Removing")));
                spawn(move || {
                    // An offline name is only in the list: no program is needed to take it out.
                    let r = if id.starts_with("offline:") {
                        forget(&id)
                    } else {
                        broker(&["remove", &id], None, &mut |_, _| {})
                    };
                    reply(Reply::Say(r.as_ref().map_or_else(Clone::clone, |()| "Removed".into()), r.is_ok()));
                });
            }
            Act::SignInMicrosoft => {
                SIGN_IN.store(true, Ordering::Release);
                spawn(|| {
                    let mut name = String::new();
                    let r = broker(&["sign-in"], None, &mut |key, value| match key {
                        "code" if SIGN_IN.load(Ordering::Acquire) => {
                            let (link, code) = value.split_once(' ').unwrap_or((value, ""));
                            reply(Reply::Code(link.to_owned(), code.to_owned()));
                        }
                        "done" => name = value.to_owned(),
                        _ => {}
                    });
                    if SIGN_IN.swap(false, Ordering::AcqRel) {
                        reply(Reply::Done(r.map(|()| name)));
                    }
                });
            }
            Act::CancelSignIn => SIGN_IN.store(false, Ordering::Release),
            Act::AddToken { text } => spawn(move || add(&["add-token"], &text)),
            Act::AddAccess { token } => spawn(move || add(&["add-access"], &token)),
            Act::AddRefresh { token, app } => match app {
                Some(app) => spawn(move || add(&["add-refresh", &app], &token)),
                None => {
                    window(|w| {
                        if let Window::Accounts(w) = w {
                            w.refresh_needs_app()
                        }
                    });
                }
            },
            Act::AddOffline { name } => {
                let id = format!("offline:{name}");
                let account = Account {
                    id,
                    name: name.clone(),
                    uuid: None,
                    kind: AccountKind::Offline,
                    expires: None,
                    ended: false,
                    proxy: None,
                };
                reply(Reply::Done(s.add_account(account, None).map(|()| name)));
            }
            Act::UseProxy(id) => {
                let r = if let Some(acc_id) = ::mors::active_account() {
                    let _ = s.edit_proxies(|p| p.current = Some(id.clone()));
                    s.set_account_proxy(&acc_id, Some(&id))
                } else {
                    s.edit_proxies(|p| {
                        p.current = Some(id);
                        p.on = true;
                    })
                };
                change(r, "On from the next connection");
            }
            Act::SetProxyOn(on) => {
                let r = if let Some(acc_id) = ::mors::active_account() {
                    if on {
                        let pick = s.proxies().ok().and_then(|p| {
                            p.current
                                .filter(|id| p.list.iter().any(|e| e.id == *id))
                                .or_else(|| p.list.first().map(|e| e.id.clone()))
                        });
                        match pick {
                            Some(pid) => s.set_account_proxy(&acc_id, Some(&pid)),
                            None => Err("Add a proxy first.".into()),
                        }
                    } else {
                        s.set_account_proxy(&acc_id, None)
                    }
                } else {
                    s.edit_proxies(|p| p.on = on)
                };
                change(r, "");
            }
            Act::AddProxy(p) => add_proxies(vec![p]),
            Act::AddProxies(text) => add_proxies(::mors::core::windows::proxies::found(&text).0),
            Act::AddProxiesFromClipboard => {
                add_proxies(::mors::core::windows::proxies::found(&game.clipboard.text()).0)
            }
            Act::EditProxy { id, proxy } => {
                change(
                    s.edit_proxies(|p| {
                        if let Some(e) = p.list.iter_mut().find(|e| e.id == id) {
                            (e.proxy, e.country, e.checked) = (proxy, None, None);
                        }
                    }),
                    "",
                );
            }
            Act::RemoveProxy(id) => {
                // The one in use taken away leaves nothing to go through: the switch goes off
                // with it, plainly to see, as the player asked for it to be gone.
                change(
                    s.edit_proxies(|p| {
                        p.list.retain(|e| e.id != id);
                        if p.current.as_deref() == Some(&*id) {
                            (p.current, p.on) = (None, false);
                        }
                    }),
                    "Removed",
                );
            }
            Act::CheckProxy(id) => check_proxies(Some(id)),
            Act::CheckAllProxies => check_proxies(None),
            Act::UseProfile(n) => {
                change(s.use_profile(&n), "");
            }
            Act::NewProfile(n) => {
                let from = s
                    .profiles()
                    .ok()
                    .and_then(|l| l.into_iter().find(|p| p.current))
                    .map_or_else(|| "Default".into(), |p| p.name);
                change(s.copy_profile(&from, &n), "");
            }
            Act::RenameProfile { from, to } => {
                change(s.rename_profile(&from, &to), "");
            }
            Act::CopyProfile(n) => {
                change(s.copy_profile(&n, &n), "");
            }
            Act::DeleteProfile(n) => {
                change(s.delete_profile(&n), "Deleted");
            }
            Act::ResetProfile(n) => {
                change(s.back_to_mors(&n), "Back to Mors' version");
            }
            Act::RestoreProfile { name, version } => {
                change(s.restore_profile(&name, version), "The earlier version is back");
            }
            Act::SetProfileServers { name, servers } => {
                change(s.set_profile_servers(&name, &servers), "");
            }
            Act::SetProfileHud { name, own } => {
                change(s.set_profile_hud(&name, own), "");
            }
            Act::ListVersions(name) => {
                let v = s.profile_versions(&name);
                window(|w| {
                    if let Window::Profiles(w) = w {
                        w.set_versions(&name, v)
                    }
                });
            }
            // The game has no file picker of its own: a file put in the folder is there at once.
            Act::ImportProfile => {
                folder(&s.dir.join("profiles"));
                say("Put the .mors file in this folder: it appears here by itself", true);
            }
            Act::OpenProfilesFolder => folder(&s.dir.join("profiles")),
            Act::ExportProfile(n) => {
                let to = home().map_or_else(|| s.dir.join("exports"), |h| h.join("Downloads"));
                let file = to.join(format!("{n}.mors"));
                let r = s.export_profile(&n).and_then(|text| {
                    std::fs::create_dir_all(&to).and_then(|()| std::fs::write(&file, text)).map_err(|e| e.to_string())
                });
                let folder_name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if change(r, &trf("{name}.mors is in {folder}", &[("name", &n), ("folder", &folder_name)])).is_some() {
                    folder(&to);
                }
            }
        }
    }
}

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(Into::into)
}

fn folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    if horizon_client::desktop::open_path(path).is_err() {
        say("The folder did not open", false);
    }
}

fn link_open(link: &str) {
    // Only ever Microsoft's sign-in page, whatever came out of the other program.
    if link.starts_with("https://www.microsoft.com/")
        || link.starts_with("https://microsoft.com/")
        || link.starts_with("https://login.microsoftonline.com/")
        || link.starts_with("https://login.live.com/")
    {
        let _ = horizon_client::desktop::open_uri(link);
    }
}

fn forget(id: &str) -> Result<(), String> {
    shared().set_token(id, None)?;
    shared().edit_accounts(|a| {
        a.list.retain(|x| x.id != id);
        if a.current.as_deref() == Some(id) {
            a.current = None;
        }
    })
}

/// A token account added by the launcher's program, which asks Minecraft whose it is.
fn add(args: &[&str], token: &str) {
    let (mut name, mut id, mut app) = (String::new(), String::new(), false);
    let r = broker(args, Some(token), &mut |key, value| match key {
        "done" | "name" => name = value.to_owned(),
        "id" => id = value.to_owned(),
        "needs-app" => app = true,
        _ => {}
    });
    if r.is_ok() && args.first() == Some(&"add-token") && !id.is_empty() {
        ::mors::set_active_account(Some(id), (!name.is_empty()).then(|| name.clone()));
    }
    reply(if app { Reply::NeedsApp } else { Reply::Done(r.map(|()| name)) });
}

fn add_proxies(found: Vec<proxy::Proxy>) {
    if found.is_empty() {
        say("No proxy found in that text", false);
        return;
    }
    let n = found.len();
    let mut first: Option<String> = None;
    let r = shared().edit_proxies(|list| {
        for p in found {
            let id: String = list.add(p);
            first.get_or_insert(id);
        }
    });
    change(r, &if n == 1 { "Added".to_owned() } else { trf("Added {n}", &[("n", &n.to_string())]) });
    if let Some(id) = first {
        window(|w| {
            if let Window::Proxies(w) = w {
                w.select(&id)
            }
        });
    }
}

fn check_proxies(only: Option<String>) {
    let Ok(list) = shared().proxies() else { return };
    let list: Vec<_> = list.list.into_iter().filter(|e| only.as_ref().is_none_or(|id| *id == e.id)).collect();
    let all = list.len();
    window(|w| w.busy(Some("Checking")));
    spawn(move || {
        // Each takes as long as its server does: side by side, a few at a time.
        let answered = std::sync::atomic::AtomicUsize::new(0);
        let last = Mutex::new(None);
        for few in list.chunks(8) {
            std::thread::scope(|t| {
                for e in few {
                    let (answered, last) = (&answered, &last);
                    t.spawn(move || {
                        let (found, country) = proxy::check(&e.proxy, Duration::from_secs(8));
                        if matches!(found, Checked::Answers { .. }) {
                            answered.fetch_add(1, Ordering::Relaxed);
                        }
                        *last.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
                        let _ = shared().edit_proxies(|p| {
                            // Changed meanwhile: what was found is about another address.
                            if let Some(x) = p.list.iter_mut().find(|x| x.id == e.id && x.proxy == e.proxy) {
                                x.checked = Some(found);
                                if country.is_some() {
                                    x.country = country;
                                }
                            }
                        });
                    });
                }
            });
        }
        let n = answered.into_inner();
        reply(match (all, last.into_inner().unwrap_or_else(|e| e.into_inner())) {
            (1, Some(Checked::Answers { ms })) => {
                Reply::Say(trf("Answers in {ms} ms", &[("ms", &ms.to_string())]), true)
            }
            (1, _) => Reply::Say("No answer".into(), false),
            _ => Reply::Say(trf("{n} of {all} answer", &[("n", &n.to_string()), ("all", &all.to_string())]), n > 0),
        });
    });
}

/// Switches this game window to its own active account (`::mors::active_account()`).
/// Never follows another window's or launcher's `accounts.current` change once running.
fn follow_account(asked: bool) {
    let Ok(list) = shared().accounts() else { return };
    let Some(target) = ::mors::active_account() else { return };
    let Some(a) = list.list.iter().find(|a| a.id == target) else { return };
    ::mors::set_active_name(Some(a.name.clone()));
    let mut now = ACCOUNT.lock().unwrap_or_else(|e| e.into_inner());
    if !asked && now.as_deref() == Some(&*a.id) {
        return;
    }
    *now = Some(a.id.clone());
    drop(now);
    if a.kind == AccountKind::Offline {
        horizon_client::auth::go_offline(&a.name);
        return;
    }
    // The launcher started the game with this very account: nothing to ask for.
    let same =
        |c: &horizon_client::auth::AuthSession| a.uuid.as_ref().is_some_and(|u| *u == format!("{:032x}", c.uuid));
    if horizon_client::auth::current().is_some_and(|c| same(&c) && !c.expired()) {
        return;
    }
    let id = a.id.clone();
    spawn(move || {
        let (mut name, mut uuid, mut token) = (String::new(), None, String::new());
        let r = broker(&["session", &id], None, &mut |key, value| match key {
            "name" => name = value.to_owned(),
            "uuid" => uuid = horizon_client::auth::parse_uuid(value),
            "token" => token = value.to_owned(),
            _ => {}
        });
        let result = r.and_then(|()| {
            uuid.filter(|_| !name.is_empty() && !token.is_empty())
                .map(|u| (name, u, token))
                .ok_or_else(|| "The sign-in did not read.".into())
        });
        reply(Reply::Login { id, result });
    });
}

/// Each frame, on the title and in a world: answers taken up, and the folder watched.
pub(in crate::game) fn frame() {
    thread_local!(static SEEN: std::cell::Cell<(Option<Instant>, Option<u64>)> = const { std::cell::Cell::new((None, None)) });
    let replies = std::mem::take(&mut *REPLIES.lock().unwrap_or_else(|e| e.into_inner()));
    let mut again = !replies.is_empty();
    for r in replies {
        match r {
            Reply::Say(text, good) => say(&text, good),
            Reply::Code(link, code) => {
                link_open(&link);
                window(|w| {
                    if let Window::Accounts(w) = w {
                        w.sign_in_code(&link, &code)
                    }
                });
            }
            Reply::Done(r) => {
                window(|w| {
                    if let Window::Accounts(w) = w {
                        w.sign_in_done(r)
                    }
                });
            }
            Reply::NeedsApp => {
                window(|w| {
                    if let Window::Accounts(w) = w {
                        w.refresh_needs_app()
                    }
                });
            }
            Reply::Login { id, result } => {
                // Another was chosen while this one was asked for.
                if ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()).as_deref() != Some(&*id) {
                    continue;
                }
                match result {
                    Ok((name, uuid, token)) => {
                        ::mors::set_active_name(Some(name.clone()));
                        horizon_client::auth::switch_to(horizon_client::auth::AuthSession::new(&name, uuid, &token));
                    }
                    Err(e) => {
                        log::warn!("Mors: the account was not switched: {e}");
                        say(&e, false);
                    }
                }
            }
        }
    }
    let (at, stamp) = SEEN.get();
    if at.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
        let now = shared().stamp();
        SEEN.set((Some(Instant::now()), Some(now)));
        if stamp != Some(now) {
            again = true;
            follow_account(false);
            follow_proxy();
        }
    }
    if again {
        refresh();
    }
}

/// The game's own requests (session join, skins, the live ping) go out directly: the proxy is for
/// game servers and their packs (`dial`, `pack_proxy`), and game proxies commonly refuse Mojang's
/// and Microsoft's addresses, which would leave every skin and join failing.
fn follow_proxy() {
    horizon_client::auth::set_proxy(None);
}

/// Who plays and through what, for the server list's corner (isolated to this window's account).
pub(in crate::game) fn status() -> status::Facts {
    let name = ::mors::active_name()
        .or_else(|| horizon_client::auth::current().map(|c| c.name.clone()))
        .or_else(horizon_client::auth::offline_name);
    let active = ::mors::active_account();
    match shared().proxy_entry_for_account(active.as_deref()) {
        Ok(Some(e)) => {
            let ms = if let Some(Checked::Answers { ms }) = e.checked { Some(ms) } else { None };
            let via = e.country.clone().unwrap_or_else(|| e.proxy.address());
            status::Facts { name, broken: false, proxy: Some(via), ms }
        }
        Ok(None) => status::Facts { name, ..Default::default() },
        Err(_) => status::Facts { name, broken: true, ..Default::default() },
    }
}

// ---- Faces and skins -------------------------------------------------------------------------

enum Skin {
    Asked(Instant),
    Ready { texture: String, slim: bool },
}

/// What is asked by: the name shown, and what the skin file is named after (an account's UUID,
/// which has a real skin; else the name, which gets a default one).
struct Wanted {
    key: String,
    skin: Skin,
}

thread_local!(static SKINS: std::cell::RefCell<HashMap<String, Wanted>> = std::cell::RefCell::new(HashMap::new()));

/// Where the launcher's program keeps a skin: one byte (1: slim arms), then 64 × 64 RGBA pixels.
fn skin_file(who: &str) -> std::path::PathBuf {
    shared().dir.join("skins").join(format!("{who}.skin"))
}

/// A name's UUID when it is one of the signed-in accounts: those have a real skin. Else the name as
/// written: the default skin an offline name gets depends on its capitals.
fn key_of(who: &str) -> String {
    shared()
        .accounts()
        .ok()
        .and_then(|all| all.list.into_iter().find(|a| a.name.eq_ignore_ascii_case(who)).and_then(|a| a.uuid))
        .map(|u| u.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_ascii_lowercase())
        .filter(|u| u.len() == 32)
        .unwrap_or_else(|| who.to_owned())
}

/// The skin's texture and whether its arms are slim, once it is there.
fn skin(who: &str) -> Option<(String, bool)> {
    let shown: String = who.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let who = shown.to_ascii_lowercase();
    if who.is_empty() {
        return None;
    }
    SKINS.with_borrow_mut(|all| {
        let key = match all.get(&who) {
            Some(Wanted { skin: Skin::Ready { texture, slim }, .. }) => return Some((texture.clone(), *slim)),
            Some(Wanted { skin: Skin::Asked(at), .. }) if at.elapsed() < Duration::from_millis(400) => return None,
            Some(w) => w.key.clone(),
            None => {
                let key = key_of(&shown);
                let asked = key.clone();
                spawn(move || drop(broker(&["skin", &asked], None, &mut |_, _| {})));
                key
            }
        };
        if let Ok(bytes) = std::fs::read(skin_file(&key.to_ascii_lowercase()))
            && bytes.len() == 1 + 64 * 64 * 4
        {
            let texture = format!("mors:skin/{}", key.to_ascii_lowercase());
            ::mors::upload(texture.clone(), bytes[1..].to_vec());
            all.insert(who, Wanted { key, skin: Skin::Ready { texture, slim: bytes[0] == 1 } });
        } else {
            all.insert(who, Wanted { key, skin: Skin::Asked(Instant::now()) });
        }
        None
    })
}

fn pieces(game: &Game<'_>, batch: &mut HudBatch, texture: &str, pieces: &[::mors::core::figure::Piece]) -> bool {
    let Some(r) = game.gui.atlas.sprites.get(texture).copied() else { return false };
    for p in pieces {
        let light = (p.light * 255.0) as u8;
        let uv = p.uv.map(|[u, v]| [r.u0 + (r.u1 - r.u0) * u, r.v0 + (r.v1 - r.v0) * v]);
        batch.quad(p.quad, uv, horizon_client::hud::rgba(light, light, light, 255));
    }
    true
}

/// A face: checks a direct atlas sprite key, live online player skins published into
/// `atlas.object_skins`, the launcher broker's skin cache, and finally the default skin.
pub(in crate::game) fn head(game: &Game<'_>, batch: &mut HudBatch, who: &str, at: [f32; 2], size: f32) {
    let face = ::mors::core::figure::face(at, size);
    // 1. Direct sprite key in the game's atlas (e.g. "skins/...", "horizon/offline_skin").
    if pieces(game, batch, who, &face) {
        return;
    }
    // 2. Live online player skin published by Horizon into `atlas.object_skins`.
    let lower = who.to_ascii_lowercase();
    let obj_sprite = game
        .gui
        .atlas
        .object_skins
        .get(&format!("name:{lower}"))
        .or_else(|| (lower.len() == 32).then(|| game.gui.atlas.object_skins.get(&format!("id:{lower}"))).flatten());
    if let Some(sprite) = obj_sprite
        && (sprite.starts_with("skins/") || sprite == "horizon/offline_skin")
        && pieces(game, batch, sprite, &face)
    {
        return;
    }
    // 3. Launcher broker skin cache (signed-in accounts / title screen).
    if skin(who).is_some_and(|(t, _)| pieces(game, batch, &t, &face)) {
        return;
    }
    // 4. Tab player's real-UUID default skin if published, else offline UUID default skin.
    if let Some(sprite) = obj_sprite
        && pieces(game, batch, sprite, &face)
    {
        return;
    }
    let uuid = (who.len() == 32)
        .then(|| u128::from_str_radix(who, 16).ok())
        .flatten()
        .unwrap_or_else(|| horizon_protocol::crypto::offline_uuid(who));
    if !pieces(game, batch, horizon_client::tab_list::default_skin(uuid), &face) {
        crate::game::mors_gui::draw_all(
            game,
            batch,
            vec![kit::Draw::Icon { name: "user", at, size, color: kit::FAINT }],
        );
    }
}

pub(in crate::game) fn figure(game: &Game<'_>, batch: &mut HudBatch, who: &str, r: kit::Rect, yaw: f32, pitch: f32) {
    if let Some((t, slim)) = skin(who) {
        pieces(game, batch, &t, &::mors::core::figure::figure(r, yaw, pitch, slim));
    }
}
