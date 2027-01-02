//! What the window's buttons do, step by step, on a worker thread. Each step reports through
//! `Event`s; the window only shows them.

use crate::{
    accounts, broker,
    cli::{self, Cli},
    disk, github,
    home::{CliInstalled, ClientInstalled, Home, State},
    i18n::{tr, trf},
    manifest, net, update,
};
use mors_core::share::Accounts;
use std::{fs, path::Path};

/// One running game window tracked across launcher restarts (`running.json`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunningEntry {
    pub pid: u32,
    pub account_id: String,
    pub account_name: String,
    pub version: String,
    pub started_ms: u64,
}

fn running_path(home: &Home) -> std::path::PathBuf {
    home.root.join("running.json")
}

static RUNNING_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static LAUNCH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Live game windows started by Mors (pruning any whose PID has exited).
pub fn running_entries(home: &Home) -> Vec<RunningEntry> {
    let _g = RUNNING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = running_path(home);
    let list: Vec<RunningEntry> =
        fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let live: Vec<RunningEntry> = list.iter().filter(|e| cli::pid_alive(e.pid)).cloned().collect();
    if live.len() != list.len() {
        if let Ok(text) = serde_json::to_string(&live) {
            let _ = fs::write(&path, text);
        }
    }
    live
}

fn record_running(home: &Home, entry: RunningEntry) {
    let _g = RUNNING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = running_path(home);
    let mut list: Vec<RunningEntry> =
        fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    list.retain(|e| e.pid != entry.pid && cli::pid_alive(e.pid));
    list.push(entry);
    if let Ok(text) = serde_json::to_string(&list) {
        let _ = fs::write(&path, text);
    }
}

pub fn clear_running(home: &Home, pid: u32) {
    let _g = RUNNING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = running_path(home);
    let mut list: Vec<RunningEntry> =
        fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let before = list.len();
    list.retain(|e| e.pid != pid && cli::pid_alive(e.pid));
    if list.len() != before {
        if let Ok(text) = serde_json::to_string(&list) {
            let _ = fs::write(&path, text);
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    /// One line for the log.
    Log(String),
    /// What is happening now.
    Status(String),
    /// A download: what, bytes done, bytes in all.
    Progress(String, u64, u64),
    /// Sign in at `link` with `code`.
    Code(String, String),
    /// The Microsoft account the game starts with, if any.
    Account(Option<String>),
    /// The newest release's Mors version, whether it is on the computer, and its package's bytes.
    Release { version: String, installed: bool, size: u64 },
    /// Mors as installed now.
    Installed(Option<String>),
    /// The game started (true) or ended (false).
    Playing(bool),
    /// A game session started for a specific account.
    SessionStarted(RunningEntry),
    /// A game session ended (by process group / PID).
    SessionEnded(u32),
    /// Every signed-in account, as the program lists them.
    Accounts(Vec<cli::Account>),
    /// Mors' instance: its folder and the time played.
    Instance(cli::Instance),
    /// The running game's process group, to stop it.
    Pid(Option<u32>),
    /// A second game, started beside the first: its process group and whether it runs.
    Second(u32, bool),
    /// The sign-in program while it waits for the browser, so it can be cancelled.
    SignInPid(Option<u32>),
    /// Mors' releases, newest first.
    Releases(Vec<github::Release>),
    /// The newest release names a newer launcher, or none.
    Launcher(Option<Box<crate::selfupdate::Offer>>),
    /// Mors' signed first-party optional mods index, and any installed ones updated in the background.
    /// The signed list of Mors' own mods, those downloaded just now, and the ready builds of the installed Mors (a
    /// mod is offered only once one of them holds it).
    FirstPartyMods {
        index: crate::first_party::Index,
        updated: Vec<String>,
        ready: Vec<crate::manifest::PrebuiltBuild>,
    },
    /// The step is over.
    Done(Result<(), String>),
}

pub type Tx = async_channel::Sender<Event>;

pub(crate) fn say(tx: &Tx, event: Event) {
    let _ = tx.send_blocking(event);
}

fn cli(home: &Home) -> Option<Cli> {
    let cli = home.load().cli.filter(CliInstalled::present)?;
    Some(Cli::new(cli.program, home))
}

/// What the window shows on start from this computer alone: the installed Mors and the account.
/// Nothing here waits for the network, so Play is ready at once; [`check`] runs beside it.
pub fn look(home: &Home, tx: &Tx) {
    say(tx, Event::Installed(home.reconcile().client.map(|c| c.version)));
    if let Some(cli) = cli(home) {
        crate::first_party::migrate_once(home, &cli);
        account(&cli, tx);
    } else {
        let start = accounts::token_for_start(&net::shared().accounts().unwrap_or_default()).map(|a| a.name.clone());
        say(tx, Event::Account(start));
    }
    say(
        tx,
        Event::FirstPartyMods {
            index: crate::first_party::cached(home),
            updated: Vec::new(),
            ready: ready_noted(home),
        },
    );
    say(tx, Event::Done(Ok(())));
}

/// Said where the game can't start for want of an account.
pub const NEEDS_MICROSOFT: &str = "Add a Minecraft account before playing: sign in with Microsoft or add a token.";

fn account(cli: &Cli, tx: &Tx) {
    let shared = net::shared();
    match cli.accounts() {
        Ok(list) => {
            if let Err(e) = broker::merge_microsoft(shared, &list) {
                say(tx, Event::Log(e));
            }
            let start = accounts::playable_name(&list, &shared.accounts().unwrap_or_default());
            say(tx, Event::Account(start));
            say(tx, Event::Accounts(list));
        }
        Err(e) => {
            say(tx, Event::Log(e));
            let start = accounts::token_for_start(&shared.accounts().unwrap_or_default()).map(|a| a.name.clone());
            if start.is_some() {
                say(tx, Event::Account(start));
            }
        }
    }
    if let Ok(Some(instance)) = cli.mors_instance() {
        say(tx, Event::Instance(instance));
    }
}

/// The accounts and the instance again (after a change made in the window).
pub fn accounts(home: &Home, tx: &Tx) {
    if let Some(cli) = cli(home) {
        account(&cli, tx);
    } else {
        let start = accounts::token_for_start(&net::shared().accounts().unwrap_or_default()).map(|a| a.name.clone());
        say(tx, Event::Account(start));
    }
    say(tx, Event::Done(Ok(())));
}

/// Makes an account of the shared list the current one; a Microsoft one is what Horizon's program
/// starts the game with from now on too.
pub fn use_account(home: &Home, tx: &Tx, id: &str) {
    let result = (|| {
        make_current(id)?;
        if let Some(cli) = cli(home) {
            if id.starts_with("ms:") {
                accounts::select_for_start(&cli, net::shared())?;
            }
            account(&cli, tx);
        } else {
            let start =
                accounts::token_for_start(&net::shared().accounts().unwrap_or_default()).map(|a| a.name.clone());
            say(tx, Event::Account(start));
        }
        Ok(())
    })();
    say(tx, Event::Done(result));
}

fn make_current(id: &str) -> Result<(), String> {
    net::shared().edit_accounts(|all| {
        if all.list.iter().any(|a| a.id == id) {
            all.current = Some(id.to_owned());
        }
    })
}

/// Asks whether the account's sign-in still works; its row says what came out.
pub fn check_account(home: &Home, tx: &Tx, id: &str) {
    let result = broker::check(home, id);
    if let Some(cli) = cli(home) {
        account(&cli, tx);
    }
    say(tx, Event::Done(result));
}

/// Signs the account out and forgets it; if it was the current one, another takes its place.
pub fn remove_account(home: &Home, tx: &Tx, id: &str) {
    let result = broker::remove(home, id).and_then(|()| {
        if let Some(cli) = cli(home) {
            account(&cli, tx);
        }
        let shared = net::shared();
        let all = shared.accounts()?;
        if all.current.as_ref().is_none_or(|c| !all.list.iter().any(|a| a.id == *c)) {
            if let Some(next) = all.list.iter().find(|a| !a.ended) {
                make_current(&next.id)?;
            }
        }
        Ok(())
    });
    say(tx, Event::Done(result));
}

/// What is out, asked of GitHub: one small signed file says it. Everything else the window shows
/// about releases comes by [`refresh`], which this answer never waits for.
pub fn check(home: &Home, tx: &Tx) {
    let result = newest(home, tx).map(|(release, manifest)| say(tx, Event::Launcher(offer(release, &manifest))));
    say(tx, Event::Done(result));
}

/// The launcher a release names, when it is newer than this one.
fn offer(release: github::Release, manifest: &manifest::Manifest) -> Option<Box<crate::selfupdate::Offer>> {
    let launcher = manifest.launcher.clone().filter(|l| crate::selfupdate::newer(&l.version))?;
    Some(Box::new(crate::selfupdate::Offer { release, launcher }))
}

/// The slower rest: every release with its notes, and Mors' own mods (a newer one of an
/// installed mod downloads here).
pub fn refresh(home: &Home, tx: &Tx) {
    let local_cli = cli(home);
    let result = std::thread::scope(|s| {
        let mods = s.spawn(|| {
            if let Ok((index, updated)) = crate::first_party::sync_installed(home, local_cli.as_ref()) {
                say(tx, Event::FirstPartyMods { index, updated, ready: ready_noted(home) });
            }
        });
        let list = github::releases(home).map(|l| say(tx, Event::Releases(l)));
        let _ = mods.join();
        list
    });
    say(tx, Event::Done(result));
}

/// What the last check found, kept as it came: signed, and verified again when read.
#[derive(serde::Serialize, serde::Deserialize)]
struct Known {
    tag: String,
    manifest: String,
    signature: String,
}

impl Known {
    fn path(home: &Home) -> std::path::PathBuf {
        home.root.join("newest.json")
    }

    fn read(home: &Home) -> Option<Known> {
        serde_json::from_slice(&fs::read(Known::path(home)).ok()?).ok()
    }

    fn write(&self, home: &Home) {
        let partial = home.root.join("newest.partial");
        let _ = fs::create_dir_all(&home.root);
        if let Ok(text) = serde_json::to_vec(self) {
            let _ = fs::write(&partial, text).and_then(|()| fs::rename(&partial, Known::path(home)));
        }
    }

    fn verified(&self) -> Result<manifest::Manifest, String> {
        let manifest = manifest::verify(self.manifest.as_bytes(), &self.signature, manifest::PUBLIC_KEY)?;
        if manifest.platform != manifest::platform() {
            return Err(format!("The release is for {}, not {}.", manifest.platform, manifest::platform()));
        }
        Ok(manifest)
    }
}

/// What the last check found, from this computer alone: the newest Mors as [`Event::Release`] and
/// [`Event::Launcher`] say it. The window starts with it, before GitHub has answered.
pub fn known(home: &Home) -> Option<[Event; 2]> {
    let known = Known::read(home)?;
    let manifest = known.verified().ok()?;
    let release = manifest.release(&known.tag);
    Some([found(home, &manifest), Event::Launcher(offer(release, &manifest))])
}

fn found(home: &Home, manifest: &manifest::Manifest) -> Event {
    // On the computer at all, selected or not: selecting an older one is not an update, and a
    // newer installed build never auto-updates backwards to an older latest tag.
    let target = manifest::version_key(&manifest.version);
    let installed = home.load().installed().any(|c| {
        c.present(home) && (c.sha256 == manifest.package.sha256 || manifest::version_key(&c.version) > target)
    });
    Event::Release { version: manifest.version.clone(), installed, size: manifest.package.size }
}

type Newest = Result<(github::Release, manifest::Manifest), String>;

/// The question asked before the window was there ([`check_early`]): the first check takes its answer.
static EARLY: std::sync::Mutex<Option<std::thread::JoinHandle<Newest>>> = std::sync::Mutex::new(None);

/// Asks for the newest release while the window is still being made.
pub fn check_early(home: &Home) {
    let home = home.clone();
    *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::thread::spawn(move || ask_newest(&home)));
}

/// The newest release and its verified manifest. GitHub names the newest tag in one short answer;
/// when it is the one the last check kept, that is the answer, and the manifest is compared in
/// the background (a launcher can be added to a release later). A new tag brings its manifest and
/// signature, both at once.
fn ask_newest(home: &Home) -> Newest {
    let name = manifest::name(manifest::platform());
    let Some(kept) = Known::read(home) else {
        // Nothing kept: the newest manifest and its signature straight away, side by side.
        let (manifest, signature) = std::thread::scope(|s| {
            let signature = s.spawn(|| github::fetch_latest(&format!("{name}.minisig")));
            (
                github::fetch_latest(&name),
                signature.join().unwrap_or_else(|_| Err("The release's signature did not download.".into())),
            )
        });
        let ((tag, bytes), (signed_tag, signature)) = (manifest?, signature?);
        let known = if tag == signed_tag {
            Known { tag, manifest: text(bytes, "manifest")?, signature: text(signature, "signature")? }
        } else {
            // A release came out between the two.
            fetch_known(&tag, &name)?
        };
        return keep(home, known);
    };
    let tag = github::latest_tag(&name)?;
    if tag == kept.tag {
        if let Ok(manifest) = kept.verified() {
            note_ready(home, &tag, &manifest);
            let home = home.clone();
            std::thread::spawn(move || {
                if github::fetch_named(&kept.tag, &name).is_ok_and(|now| now != kept.manifest.as_bytes()) {
                    if let Ok(known) = fetch_known(&kept.tag, &name) {
                        let _ = keep(&home, known);
                    }
                }
            });
            return Ok((manifest.release(&tag), manifest));
        }
    }
    keep(home, fetch_known(&tag, &name)?)
}

/// A verified manifest, kept for the next start and the next check.
fn keep(home: &Home, known: Known) -> Newest {
    let manifest = known.verified()?;
    known.write(home);
    note_ready(home, &known.tag, &manifest);
    Ok((manifest.release(&known.tag), manifest))
}

/// The ready builds the record of the installed Mors holds.
pub fn ready_noted(home: &Home) -> Vec<manifest::PrebuiltBuild> {
    home.load().client.map(|c| c.ready).unwrap_or_default()
}

/// The ready builds a release's signed manifest names, put into the record of the version installed from it: a mod
/// released after Mors was gets its ready build added to the release's manifest later, and the record the install
/// made would not know it.
pub(crate) fn note_ready(home: &Home, tag: &str, manifest: &manifest::Manifest) {
    let mut state = home.load();
    if state.note_ready(tag, &manifest.build, &manifest.prebuilt) {
        let _ = home.save(&state);
    }
}

fn text(bytes: Vec<u8>, what: &str) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| format!("The release's {what} is not text."))
}

/// The manifest of the release tagged `tag` and its signature, both at once.
fn fetch_known(tag: &str, name: &str) -> Result<Known, String> {
    let (bytes, signature) = std::thread::scope(|s| {
        let signature = s.spawn(|| github::fetch_named(tag, &format!("{name}.minisig")));
        let bytes = github::fetch_named(tag, name);
        (bytes, signature.join().unwrap_or_else(|_| Err("The release's signature did not download.".into())))
    });
    Ok(Known { tag: tag.to_owned(), manifest: text(bytes?, "manifest")?, signature: text(signature?, "signature")? })
}

/// Downloads the launcher `offer` names, beside whatever else runs.
pub fn download_launcher(home: &Home, tx: &Tx, offer: &crate::selfupdate::Offer, asked: bool) {
    let result = {
        let mut told = 0;
        crate::selfupdate::stage(home, offer, asked, &mut |done, total| {
            // Every quarter of a megabyte is often enough for a bar.
            if done == total || done >= told + (1 << 18) {
                told = done;
                say(tx, Event::Progress("launcher".into(), done, total));
            }
        })
        .map(drop)
    };
    say(tx, Event::Done(result));
}

/// The newest release's verified manifest, and the release.
fn newest(home: &Home, tx: &Tx) -> Newest {
    chosen(home, tx, None)
}

/// A release (the newest, or the one tagged `tag`) and its verified manifest.
pub(crate) fn chosen(home: &Home, tx: &Tx, tag: Option<&str>) -> Newest {
    let Some(tag) = tag else {
        say(tx, Event::Status("Looking for the newest Mors…".into()));
        let early = EARLY.lock().unwrap_or_else(|e| e.into_inner()).take();
        // One that failed before the window was there gets a second try now.
        let (release, manifest) = match early.and_then(|job| job.join().ok()) {
            Some(Ok(found)) => found,
            _ => ask_newest(home)?,
        };
        say(tx, found(home, &manifest));
        return Ok((release, manifest));
    };
    let manifest = fetch_known(tag, &manifest::name(manifest::platform()))?.verified()?;
    Ok((manifest.release(tag), manifest))
}

/// Installs or updates Mors and the program that plays it.
pub fn install(home: &Home, tx: &Tx) {
    let result = install_steps(home, tx, None);
    say(tx, Event::Done(result));
}

/// Installs the release tagged `tag` (an older one too), in place of the installed Mors.
pub fn install_tag(home: &Home, tx: &Tx, tag: &str) {
    let result = install_steps(home, tx, Some(tag));
    say(tx, Event::Done(result));
}

/// `before` and `all`: the bytes of this step's earlier files and of all of them, so its progress
/// runs once from nothing to the end.
pub(crate) fn download(
    release: &github::Release,
    file: &manifest::FileRef,
    dest: &Path,
    tx: &Tx,
    (before, all): (u64, u64),
) -> Result<(), String> {
    let asset = release.asset(&file.file)?;
    if asset.size != file.size {
        return Err(format!("{} is not the size the manifest names.", file.file));
    }
    let label = file.file.clone();
    let mut last = 0u64;
    let sha = github::download(asset, dest, &mut |done, total| {
        if done < last || done - last >= 1 << 20 || done == total {
            last = done;
            say(tx, Event::Progress(label.clone(), before + done, all));
        }
    })?;
    if sha != file.sha256 {
        let _ = fs::remove_file(dest);
        return Err(format!("{} does not match the signed manifest: not installed.", file.file));
    }
    Ok(())
}

/// An install the player waits for: both steps at once.
fn install_steps(home: &Home, tx: &Tx, tag: Option<&str>) -> Result<(), String> {
    let area = update::Area::direct(home);
    let release = update::stage(home, tx, tag, &area)?;
    nothing_runs(home)?;
    let version = update::apply(home, tx, &area)?;
    say(tx, Event::Installed(Some(version.clone())));
    if tag.is_none() {
        say(tx, Event::Release { version, installed: true, size: release.manifest.package.size });
    } else {
        // Whether the newest is on the computer, after an older one went in.
        say_known(home, tx);
    }
    say(tx, Event::Status("Mors is installed.".into()));
    Ok(())
}

/// Downloads the newest release to wait beside the installed ones; nothing of theirs changes.
pub fn download_update(home: &Home, tx: &Tx) {
    let result = update::stage(home, tx, None, &update::Area::background(home)).map(drop);
    say(tx, Event::Done(result));
}

/// Puts the downloaded release into place.
pub fn apply_update(home: &Home, tx: &Tx) {
    let result =
        nothing_runs(home).and_then(|()| update::apply(home, tx, &update::Area::background(home))).map(|version| {
            say(tx, Event::Installed(Some(version)));
            say_known(home, tx);
        });
    say(tx, Event::Done(result));
}

/// Deletes the folders of `gone` that no version in `state` uses.
pub(crate) fn drop_folders(home: &Home, state: &State, gone: &ClientInstalled) -> Result<(), String> {
    for tag in [&gone.build, &gone.base] {
        // A tag is one folder's name; anything else (an empty one, `..`) deletes nothing.
        let one_name = matches!(Path::new(tag).components().collect::<Vec<_>>()[..], [std::path::Component::Normal(_)]);
        if one_name && !state.installed().any(|c| c.base == *tag || c.build == *tag) {
            disk::delete(home, &home.versions().join(tag))?;
        }
    }
    Ok(())
}

/// Deleting under a running game would break it; one started outside this window too.
fn nothing_runs(home: &Home) -> Result<(), String> {
    if disk::game_running(home) {
        return Err(tr("The game is running. Close it first.").into_owned());
    }
    Ok(())
}

/// Makes an installed version the one Play starts (no download).
pub fn activate(home: &Home, tx: &Tx, version: &str) {
    let result = swap(home, tx, version);
    say(tx, Event::Done(result));
}

/// Makes the kept `version` the installed one, the installed one kept.
fn swap(home: &Home, tx: &Tx, version: &str) -> Result<(), String> {
    let mut state = home.reconcile();
    let Some(i) = state.kept.iter().position(|k| k.version == version) else {
        say(tx, Event::Installed(state.client.map(|c| c.version)));
        return Err(trf("Mors {version}'s files are gone from the disk. Install it again.", &[("version", version)]));
    };
    let next = state.kept.remove(i);
    if let Some(cur) = state.client.replace(next) {
        state.kept.insert(0, cur);
    }
    home.save(&state).map_err(|e| e.to_string())?;
    say(tx, Event::Installed(Some(version.to_owned())));
    say_known(home, tx);
    Ok(())
}

/// Whether the newest release the last check found is on the computer now.
fn say_known(home: &Home, tx: &Tx) {
    if let Some([release, _]) = known(home) {
        say(tx, release);
    }
}

/// A second game while the first runs: selects the kept `version`, then starts it beside the
/// first. Reports through [`Event::Second`]; its words go nowhere, the first game owns the log.
pub fn play_second(home: &Home, tx: &Tx, version: &str, extra: &[String]) {
    let result = (|| {
        swap(home, tx, version)?;
        let (ready, mut child) = {
            let _launch = LAUNCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let ready = ready_for(home, tx, None)?;
            let (lines, rx) = std::sync::mpsc::channel();
            let ping = crate::settings::Settings::load(home).ping;
            if ready.token.is_none() {
                brand_when_written(home, &ready.cli);
            }
            let child = match &ready.token {
                Some(session) => ready.cli.play_token(
                    &ready.version,
                    &ready.resources_from,
                    session,
                    lines,
                    ping,
                    Some(&ready.account_id),
                    extra,
                )?,
                None => ready.cli.play(lines, ping, Some(&ready.account_id), extra)?,
            };
            ((ready, rx), child)
        };
        let ((ready, rx), started) = (ready, std::time::SystemTime::now());
        let pid = child.id();
        let entry = RunningEntry {
            pid,
            account_id: ready.account_id.clone(),
            account_name: ready.account_name.clone(),
            version: ready.client_version.clone(),
            started_ms: now_ms(),
        };
        record_running(home, entry.clone());
        say(tx, Event::SessionStarted(entry));
        say(tx, Event::Second(pid, true));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        for line in rx {
            match line {
                cli::Line::Out(s) => out.push(s),
                cli::Line::Err(s) => err.push(s),
            }
            for kept in [&mut out, &mut err] {
                if kept.len() > 40 {
                    kept.remove(0);
                }
            }
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        clear_running(home, pid);
        say(tx, Event::SessionEnded(pid));
        say(tx, Event::Second(pid, false));
        if status.success() {
            return Ok(());
        }
        let why = cli::last_words(&err.join("\n"), &out.join("\n"));
        let wrote = crate::game::wrote_log_since(&ready.cli.instance_home(), started);
        let what = if wrote { "The game ended with an error: {why}" } else { "The game did not start: {why}" };
        Err(trf(what, &[("why", &why)]))
    })();
    say(tx, Event::Done(result));
}

/// Removes any installed version, the one in use too: the highest left then plays, or Mors is
/// not installed any more. Worlds, settings and profiles are the instance's and stay.
pub fn remove_version(home: &Home, tx: &Tx, version: &str) {
    let result = (|| {
        nothing_runs(home)?;
        let was = home.reconcile();
        let mut state = was.clone();
        let gone = if state.client.as_ref().is_some_and(|c| c.version == version) {
            state.client.take()
        } else {
            state.kept.iter().position(|k| k.version == version).map(|i| state.kept.remove(i))
        };
        // Gone already: what was asked for is so.
        let Some(gone) = gone else {
            say(tx, Event::Installed(state.client.map(|c| c.version)));
            return Ok(());
        };
        state.promote();
        state.removed.retain(|v| v != version);
        state.removed.push(version.to_owned());
        home.save(&state).map_err(|e| e.to_string())?;
        let deleted = drop_folders(home, &state, &gone);
        if let Err(e) = &deleted {
            // Still whole (its build could not be moved): it stays installed.
            if gone.present(home) {
                home.save(&was).map_err(|e| e.to_string())?;
                return Err(e.clone());
            }
        }
        say(tx, Event::Installed(state.client.as_ref().map(|c| c.version.clone())));
        // The instance leaves the removed build; Play sets it again if this fails.
        if let (Some(cli), Some(next)) = (cli(home), &state.client) {
            if let Err(e) = cli.instance(&next.build, &mut |l| say(tx, Event::Log(l))) {
                say(tx, Event::Log(e));
            }
        }
        deleted?;
        say(tx, Event::Status(trf("Mors {version} is removed.", &[("version", version)])));
        Ok(())
    })();
    say(tx, Event::Done(result));
}

/// Deletes one kind of what Mors keeps (Settings → Disk space).
pub fn clear_disk(home: &Home, tx: &Tx, kind: disk::Kind) {
    let result = nothing_runs(home).and_then(|()| {
        // So a version whose files are gone doesn't keep its remains out of the leftovers.
        home.reconcile();
        disk::clear(home, kind)
    });
    say(tx, Event::Done(result));
}

/// Signs a Microsoft account in through Horizon's program.
pub fn sign_in(home: &Home, tx: &Tx) {
    let result = (|| {
        let cli = match cli(home) {
            Some(cli) => cli,
            // Nothing installed yet: only Horizon's program comes now, an install reuses it.
            None => {
                crate::update::program(home, tx)?;
                self::cli(home).ok_or("Horizon's launcher program did not install.")?
            }
        };
        say(tx, Event::Status("Waiting for the sign-in in your browser…".into()));
        cli.sign_in(
            &mut |link, code| say(tx, Event::Code(link.to_owned(), code.to_owned())),
            &mut |l| say(tx, Event::Log(l)),
            &mut |pid| say(tx, Event::SignInPid(Some(pid))),
        )?;
        account(&cli, tx);
        // The one that just signed in (the program selects it) is the one wanted now.
        if let Some(new) = cli.accounts()?.iter().find(|a| a.selected) {
            make_current(&accounts::microsoft_id(&new.uuid))?;
        }
        Ok(())
    })();
    say(tx, Event::Done(result));
}

struct Ready {
    cli: Cli,
    version: String,
    client_version: String,
    resources_from: String,
    token: Option<broker::Session>,
    account_id: String,
    account_name: String,
}

fn ready(home: &Home, tx: &Tx) -> Result<Ready, String> {
    ready_for(home, tx, None)
}

/// Minecraft's files prepared (once) and the Mors instance on the installed build,
/// bound to `wanted_account` (or the currently selected account when `None`).
fn ready_for(home: &Home, tx: &Tx, wanted_account: Option<&str>) -> Result<Ready, String> {
    let cli = cli(home).ok_or("Install Mors first.")?;
    let client = home.reconcile().client.ok_or("Install Mors first.")?;
    let shared = net::shared();
    let all: Accounts = shared.accounts()?;
    let target_id = wanted_account.or(all.current.as_deref());
    let target_acc = target_id.and_then(|id| all.list.iter().find(|a| a.id == id));

    let chosen_token = target_acc.filter(|a| accounts::is_token(a)).map(|a| a.id.clone()).or_else(|| {
        let has_ms = cli.accounts().ok().is_some_and(|list| accounts::for_start(&list, &all).is_some());
        if has_ms { None } else { accounts::token_for_start(&all).map(|a| a.id.clone()) }
    });

    let (token, boot_id, boot_name) = if let Some(id) = chosen_token {
        // Check the Minecraft profile before using the direct Launch API path. This validates
        // the pasted account before skipping Horizon's own signed-in-account requirement.
        broker::check(home, &id)?;
        let session = broker::session(home, &id).map_err(String::from)?;
        let name = session.name.clone();
        (Some(session), id, name)
    } else {
        let list = cli.accounts()?;
        let effective = Accounts { current: target_id.map(str::to_owned), ..all.clone() };
        let chosen = accounts::for_start(&list, &effective).ok_or(NEEDS_MICROSOFT)?;
        if !chosen.selected {
            cli.select_account(&chosen.uuid)?;
        }
        (None, accounts::microsoft_id(&chosen.uuid), chosen.name.clone())
    };
    let (account_id, account_name) = match target_acc {
        Some(a) => (a.id.clone(), a.name.clone()),
        None => (boot_id, boot_name),
    };
    let log = &mut |l: String| say(tx, Event::Log(l));
    if !client.prepared(home) {
        say(tx, Event::Status("Preparing Minecraft's files (once)…".into()));
        if token.is_some() {
            cli.prepare_for_token(&client.build, &client.base, log)?;
        } else {
            cli.prepare(&client.build, log)?;
        }
    }
    // Mors switched off on the Mods page: the same base, without Mors.
    let mors_on = crate::settings::Settings::load(home).mors_on;
    // With the player's mods built in, their build; else the one that came with Mors.
    let version = crate::native::active_build(home, mors_on).unwrap_or_else(|| client.build.clone());
    cli.instance(&version, log)?;
    Ok(Ready {
        cli,
        version,
        client_version: client.version,
        resources_from: client.base,
        token,
        account_id,
        account_name,
    })
}

/// Everything Play does before it starts the game.
pub fn get_ready(home: &Home, tx: &Tx) {
    let result = ready(home, tx).map(drop);
    say(tx, Event::Done(result));
}

/// What the Build button does, for `mors-check`: adds the mods the release brings, then builds the native mods beside Mors.
pub fn build_mods(home: &Home, tx: &Tx) {
    let result = (|| {
        let cli = cli(home).ok_or_else(|| "Horizon's program is not installed.".to_string())?;
        let report = crate::native::build(home, &cli, &mut |u| {
            if let crate::native::Update::Line(l) = u {
                say(tx, Event::Log(l));
            }
        })?;
        say(tx, Event::Log(format!("built: {:?}, failed: {:?}", report.built, report.failed)));
        Ok(())
    })();
    say(tx, Event::Done(result));
}

/// Horizon puts its own name and icon on the game app each time it plays, just before it starts
/// the game: so Mors' are put back at once after, for a few seconds, on a thread of its own.
fn brand_when_written(home: &Home, cli: &Cli) {
    if !crate::settings::Settings::load(home).mors_on {
        return;
    }
    let Some(client) = home.reconcile().client else { return };
    let build = crate::native::own_build(home, &client.build).unwrap_or(client.build);
    let app = home.versions().join(build).join("Horizon.app");
    let _ = cli;
    std::thread::spawn(move || {
        // Often and from before the program starts: the game reads its name as it starts.
        for _ in 0..4000 {
            crate::brand::game_app(&app);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    });
}

/// Prepares what is missing, then starts the game and reports until it ends.
/// Plays Mors; `extra` goes to the game as it is (the window's size or full screen).
pub fn play(home: &Home, tx: &Tx, extra: &[String]) {
    play_account(home, tx, None, extra);
}

/// Starts a game window bound to `account_id` (or the current account when `None`).
/// Multiple windows may run concurrently, each isolated to its own account and proxy.
pub fn play_account(home: &Home, tx: &Tx, account_id: Option<String>, extra: &[String]) {
    let result = (|| {
        let ((ready, rx), mut child) = {
            let _launch = LAUNCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let ready = ready_for(home, tx, account_id.as_deref())?;
            say(tx, Event::Status("Starting Mors…".into()));
            let (lines, rx) = std::sync::mpsc::channel();
            let ping = crate::settings::Settings::load(home).ping;
            if ready.token.is_none() {
                brand_when_written(home, &ready.cli);
            }
            let child = match &ready.token {
                Some(session) => ready.cli.play_token(
                    &ready.version,
                    &ready.resources_from,
                    session,
                    lines,
                    ping,
                    Some(&ready.account_id),
                    extra,
                )?,
                None => ready.cli.play(lines, ping, Some(&ready.account_id), extra)?,
            };
            ((ready, rx), child)
        };
        let started = std::time::SystemTime::now();
        let pid = child.id();
        let entry = RunningEntry {
            pid,
            account_id: ready.account_id.clone(),
            account_name: ready.account_name.clone(),
            version: ready.client_version.clone(),
            started_ms: now_ms(),
        };
        record_running(home, entry.clone());
        say(tx, Event::SessionStarted(entry));
        say(tx, Event::Pid(Some(pid)));
        say(tx, Event::Playing(true));
        // The program's last words: why, if it fails.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        for line in rx {
            let (kept, s) = match line {
                cli::Line::Out(s) => (&mut out, s),
                cli::Line::Err(s) => (&mut err, s),
            };
            kept.push(s.clone());
            if kept.len() > 40 {
                kept.remove(0);
            }
            say(tx, Event::Log(s));
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        clear_running(home, pid);
        say(tx, Event::SessionEnded(pid));
        say(tx, Event::Pid(None));
        say(tx, Event::Playing(false));
        if let Ok(Some(instance)) = ready.cli.mors_instance() {
            say(tx, Event::Instance(instance));
        }
        if status.success() {
            say(tx, Event::Status("The game ended.".into()));
            return Ok(());
        }
        let why = cli::last_words(&err.join("\n"), &out.join("\n"));
        // The Log tab showed the game's own log while it ran: the program's lines go under it.
        for s in out.into_iter().chain(err) {
            say(tx, Event::Log(s));
        }
        let wrote = crate::game::wrote_log_since(&ready.cli.instance_home(), started);
        let what = if wrote { "The game ended with an error: {why}" } else { "The game did not start: {why}" };
        Err(trf(what, &[("why", &why)]))
    })();
    say(tx, Event::Done(result));
}

/// `mors-launcher play` (the desktop shortcut): plays without the launcher's window, until the
/// game ends.
pub fn play_alone(home: &Home) -> Result<(), String> {
    use crate::settings::{GameWindow, Settings};
    let settings = Settings::load(home);
    let extra = match (settings.game_window, settings.game_size) {
        (GameWindow::Fullscreen, _) => vec!["--fullscreen".to_owned()],
        (GameWindow::Window, Some([w, h])) => vec!["--width".into(), w.to_string(), "--height".into(), h.to_string()],
        // The sizes taken from the screen need the window's toolkit: the game's own default then.
        _ => Vec::new(),
    };
    let (tx, rx) = async_channel::unbounded();
    std::thread::scope(|s| {
        s.spawn(move || play(home, &tx, &extra));
        let mut result = Err("The game stopped without an answer.".to_owned());
        while let Ok(event) = rx.recv_blocking() {
            if let Event::Done(r) = event {
                result = r;
            }
        }
        result
    })
}
