//! What the window's buttons do, step by step, on a worker thread. Each step reports through
//! `Event`s; the window only shows them.

use crate::{
    archive,
    cli::{self, Cli},
    github,
    home::{remove_inside, ClientInstalled, CliInstalled, Home},
    keychain, manifest,
};
use std::{fs, path::Path};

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
    /// The account that plays, if any.
    Account(Option<String>),
    /// The newest release's Mors version, and whether it is installed.
    Release { version: String, installed: bool },
    /// Mors as installed now.
    Installed(Option<String>),
    /// The game started (true) or ended (false).
    Playing(bool),
    /// Every signed-in account, as the program lists them.
    Accounts(Vec<cli::Account>),
    /// Mors' instance: its folder and the time played.
    Instance(cli::Instance),
    /// The running game's process group, to stop it.
    Pid(Option<u32>),
    /// The sign-in program while it waits for the browser, so it can be cancelled.
    SignInPid(Option<u32>),
    /// Mors' releases, newest first.
    Releases(Vec<github::Release>),
    /// A newer launcher is downloaded and waits here: its version and where it is.
    LauncherReady(String, std::path::PathBuf),
    /// The step is over.
    Done(Result<(), String>),
}

pub type Tx = async_channel::Sender<Event>;

fn say(tx: &Tx, event: Event) {
    let _ = tx.send_blocking(event);
}

fn cli(home: &Home) -> Option<Cli> {
    let cli = home.load().cli.filter(CliInstalled::present)?;
    Some(Cli::new(cli.program, home))
}

/// What the window shows on start: account, installed Mors, and the newest release.
pub fn look(home: &Home, tx: &Tx) {
    let state = home.load();
    say(tx, Event::Installed(state.client.filter(|c| c.present(home)).map(|c| c.version)));
    if let Some(cli) = cli(home) {
        account(&cli, tx);
    }
    let result = keychain::get(home).ok_or_else(|| "No GitHub token.".to_string()).and_then(|token| {
        newest(home, &token, tx)?;
        if let Ok(list) = github::releases(&token) {
            say(tx, Event::Releases(list));
        }
        Ok(())
    });
    say(tx, Event::Done(result));
}

fn account(cli: &Cli, tx: &Tx) {
    match cli.accounts() {
        Ok(accounts) => {
            say(
                tx,
                Event::Account(
                    accounts
                        .iter()
                        .find(|a| a.selected)
                        .or(accounts.first())
                        .map(|a| a.name.clone()),
                ),
            );
            say(tx, Event::Accounts(accounts));
        }
        Err(e) => say(tx, Event::Log(e)),
    }
    if let Ok(Some(instance)) = cli.mors_instance() {
        say(tx, Event::Instance(instance));
    }
}

/// The accounts and the instance again (after a change made in the window).
pub fn accounts(home: &Home, tx: &Tx) {
    if let Some(cli) = cli(home) {
        account(&cli, tx);
    }
    say(tx, Event::Done(Ok(())));
}

/// Runs one account command, then lists the accounts again.
pub fn account_do(home: &Home, tx: &Tx, what: &str, uuid: &str) {
    let result = (|| {
        let cli = cli(home).ok_or("Install Mors first.")?;
        match what {
            "select" => cli.select_account(uuid)?,
            "sign-out" => cli.sign_out(uuid)?,
            "refresh" => cli.refresh(uuid)?,
            _ => return Err(format!("Unknown account command {what}.")),
        }
        account(&cli, tx);
        Ok(())
    })();
    say(tx, Event::Done(result));
}

/// Only the newest release and the whole list, for the window's quiet check while it is open.
pub fn check(home: &Home, tx: &Tx) {
    let result = keychain::get(home).ok_or_else(|| "No GitHub token.".to_string()).and_then(|token| {
        newest(home, &token, tx)?;
        say(tx, Event::Releases(github::releases(&token)?));
        Ok(())
    });
    say(tx, Event::Done(result));
}

/// The newest release's verified manifest, and the release.
fn newest(home: &Home, token: &str, tx: &Tx) -> Result<(github::Release, manifest::Manifest), String> {
    chosen(home, token, tx, None)
}

/// A release (the newest, or the one tagged `tag`) and its verified manifest.
fn chosen(
    home: &Home,
    token: &str,
    tx: &Tx,
    tag: Option<&str>,
) -> Result<(github::Release, manifest::Manifest), String> {
    let release = match tag {
        None => {
            say(tx, Event::Status("Looking for the newest Mors…".into()));
            github::latest(token)?
        }
        Some(tag) => github::releases(token)?
            .into_iter()
            .find(|r| r.tag_name == tag)
            .ok_or_else(|| format!("There is no release {tag}."))?,
    };
    let name = manifest::name(manifest::platform());
    let bytes = github::fetch(token, release.asset(&name)?)?;
    let signature = github::fetch(token, release.asset(&format!("{name}.minisig"))?)?;
    let signature = String::from_utf8(signature).map_err(|_| "The release's signature is not text.".to_string())?;
    let manifest = manifest::verify(&bytes, &signature, manifest::PUBLIC_KEY)?;
    if manifest.platform != manifest::platform() {
        return Err(format!("The release is for {}, not {}.", manifest.platform, manifest::platform()));
    }
    // A newer launcher in the same signed manifest: ready it in the background.
    let auto = crate::settings::Settings::load(home).launcher_auto;
    if let Some(l) = manifest.launcher.as_ref().filter(|l| auto && crate::selfupdate::newer(&l.version)) {
        match crate::selfupdate::stage(home, token, &release, l) {
            Ok(path) => say(tx, Event::LauncherReady(l.version.clone(), path)),
            Err(e) => say(tx, Event::Log(e)),
        }
    }
    if tag.is_none() {
        let installed = home
            .load()
            .client
            .is_some_and(|c| c.sha256 == manifest.package.sha256 && c.present(home));
        say(tx, Event::Release { version: manifest.version.clone(), installed });
    }
    Ok((release, manifest))
}

/// Saves a token once GitHub accepts it.
pub fn save_token(home: &Home, token: &str, tx: &Tx) {
    let result = github::check(token.trim()).and_then(|()| keychain::set(home, token));
    if result.is_ok() {
        say(tx, Event::Log("GitHub accepted the token; it is kept in the keychain.".into()));
    }
    say(tx, Event::Done(result));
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

fn download(token: &str, release: &github::Release, file: &manifest::FileRef, dest: &Path, tx: &Tx) -> Result<(), String> {
    let asset = release.asset(&file.file)?;
    if asset.size != file.size {
        return Err(format!("{} on GitHub is not the size the manifest names.", file.file));
    }
    let label = file.file.clone();
    let mut last = 0u64;
    let sha = github::download(token, asset, dest, &mut |done, total| {
        if done - last >= 1 << 20 || done == total {
            last = done;
            say(tx, Event::Progress(label.clone(), done, total));
        }
    })?;
    if sha != file.sha256 {
        let _ = fs::remove_file(dest);
        return Err(format!("{} does not match the signed manifest: not installed.", file.file));
    }
    Ok(())
}

fn install_steps(home: &Home, tx: &Tx, tag: Option<&str>) -> Result<(), String> {
    let token = keychain::get(home).ok_or("No GitHub token.")?;
    let (release, manifest) = chosen(home, &token, tx, tag)?;
    let mut state = home.load();
    fs::create_dir_all(home.downloads()).map_err(|e| e.to_string())?;

    // Horizon's launcher program.
    let cli_ok = state
        .cli
        .as_ref()
        .is_some_and(|c| c.sha256 == manifest.cli.archive.sha256 && c.present());
    if !cli_ok {
        say(tx, Event::Status(format!("Downloading Horizon's launcher {}…", manifest.cli.version)));
        let file = home.downloads().join(&manifest.cli.archive.file);
        download(&token, &release, &manifest.cli.archive, &file, tx)?;
        let dir = home.cli_root().join(&manifest.cli.version);
        remove_inside(&home.root, &dir).map_err(|e| e.to_string())?;
        archive::unpack(&file, &dir)?;
        let _ = fs::remove_file(&file);
        let program = dir.join(&manifest.cli.program);
        if !program.is_file() {
            return Err(format!("{} is not in the program's archive.", manifest.cli.program));
        }
        state.cli = Some(CliInstalled {
            version: manifest.cli.version.clone(),
            sha256: manifest.cli.archive.sha256.clone(),
            program,
        });
        home.save(&state).map_err(|e| e.to_string())?;
    }
    let cli = cli(home).ok_or("Horizon's launcher program is missing after its install.")?;

    // Mors: the base and the native build.
    let client_ok = state
        .client
        .as_ref()
        .is_some_and(|c| c.sha256 == manifest.package.sha256 && c.present(home));
    if !client_ok {
        say(tx, Event::Status(format!("Downloading Mors {}…", manifest.version)));
        let file = home.downloads().join(&manifest.package.file);
        download(&token, &release, &manifest.package, &file, tx)?;
        say(tx, Event::Status("Unpacking…".into()));
        let incoming = home.launcher().join(".mors-incoming");
        remove_inside(&home.root, &incoming).map_err(|e| e.to_string())?;
        archive::unpack(&file, &incoming)?;
        let versions = home.versions();
        fs::create_dir_all(&versions).map_err(|e| e.to_string())?;
        for tag in [&manifest.base, &manifest.build] {
            let from = incoming.join("versions").join(tag);
            if !from.join(".installed").is_file() {
                return Err(format!("The package holds no complete {tag}."));
            }
            let to = versions.join(tag);
            remove_inside(&home.root, &to).map_err(|e| e.to_string())?;
            fs::rename(&from, &to).map_err(|e| e.to_string())?;
        }
        remove_inside(&home.root, &incoming).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&file);
        // The previous Mors stays installed to go back to; the oldest beyond the setting go.
        if let Some(old) = state.client.take() {
            if old.version != manifest.version {
                state.kept.retain(|k| k.version != old.version);
                state.kept.insert(0, old);
            }
        }
        state.kept.retain(|k| k.version != manifest.version);
        let keep = crate::settings::Settings::load(home).keep_versions.max(1) - 1;
        while state.kept.len() > keep {
            let gone = state.kept.pop().unwrap();
            drop_build(home, &cli, &state, &manifest.base, &manifest.build, &gone, tx);
        }
        state.client = Some(ClientInstalled {
            release: release.tag_name.clone(),
            version: manifest.version.clone(),
            horizon: manifest.horizon.clone(),
            base: manifest.base.clone(),
            build: manifest.build.clone(),
            sha256: manifest.package.sha256.clone(),
            prepared: false,
        });
        home.save(&state).map_err(|e| e.to_string())?;
    }
    say(tx, Event::Installed(Some(manifest.version.clone())));
    if tag.is_none() {
        say(tx, Event::Release { version: manifest.version, installed: true });
    } else {
        // An older one went in: whether the newest is installed is now "no".
        let _ = newest(home, &token, tx);
    }
    say(tx, Event::Status("Mors is installed.".into()));
    Ok(())
}

/// Removes a version's folders unless another installed version still uses them.
fn drop_build(home: &Home, cli: &Cli, state: &crate::home::State, base: &str, build: &str, gone: &ClientInstalled, tx: &Tx) {
    let versions = home.versions();
    let used = |tag: &str| tag == base || tag == build || state.kept.iter().any(|k| k.base == tag || k.build == tag);
    for tag in [&gone.build, &gone.base] {
        if !used(tag) && versions.join(tag).exists() && cli.remove(tag, &mut |l| say(tx, Event::Log(l))).is_err() {
            let _ = remove_inside(&home.root, &versions.join(tag));
        }
    }
}

/// Makes an installed version the one Play starts (no download).
pub fn activate(home: &Home, tx: &Tx, version: &str) {
    let result = (|| {
        let mut state = home.load();
        let i = state.kept.iter().position(|k| k.version == version).ok_or("That version is not installed.")?;
        let next = state.kept.remove(i);
        if !next.present(home) {
            return Err(format!("Mors {version}'s files are missing: install it again."));
        }
        if let Some(cur) = state.client.replace(next) {
            state.kept.insert(0, cur);
        }
        home.save(&state).map_err(|e| e.to_string())?;
        say(tx, Event::Installed(Some(version.to_owned())));
        let token = keychain::get(home).ok_or("No GitHub token.")?;
        let _ = newest(home, &token, tx);
        Ok(())
    })();
    say(tx, Event::Done(result));
}

/// Removes an installed version that is not the one in use.
pub fn remove_version(home: &Home, tx: &Tx, version: &str) {
    let result = (|| {
        let cli = cli(home).ok_or("Horizon's launcher program is missing.")?;
        let mut state = home.load();
        let i = state.kept.iter().position(|k| k.version == version).ok_or("That version is not installed.")?;
        let gone = state.kept.remove(i);
        let (base, build) = state.client.as_ref().map(|c| (c.base.clone(), c.build.clone())).unwrap_or_default();
        drop_build(home, &cli, &state, &base, &build, &gone, tx);
        home.save(&state).map_err(|e| e.to_string())?;
        say(tx, Event::Status(format!("Mors {version} is removed.")));
        Ok(())
    })();
    say(tx, Event::Done(result));
}

/// Signs a Microsoft account in through Horizon's program.
pub fn sign_in(home: &Home, tx: &Tx) {
    let result = (|| {
        let cli = cli(home).ok_or("Install Mors first: it brings the program that signs in.")?;
        say(tx, Event::Status("Waiting for the sign-in in your browser…".into()));
        cli.sign_in(
            &mut |link, code| say(tx, Event::Code(link.to_owned(), code.to_owned())),
            &mut |l| say(tx, Event::Log(l)),
            &mut |pid| say(tx, Event::SignInPid(Some(pid))),
        )?;
        account(&cli, tx);
        Ok(())
    })();
    say(tx, Event::Done(result));
}

/// Minecraft's files prepared (once) and the Mors instance on the installed build.
fn ready(home: &Home, tx: &Tx) -> Result<Cli, String> {
    let cli = cli(home).ok_or("Install Mors first.")?;
    let mut state = home.load();
    let client = state.client.clone().filter(|c| c.present(home)).ok_or("Install Mors first.")?;
    let log = &mut |l: String| say(tx, Event::Log(l));
    if !client.prepared {
        say(tx, Event::Status("Preparing Minecraft's files (once)…".into()));
        cli.prepare(&client.build, log)?;
        if let Some(c) = state.client.as_mut() {
            c.prepared = true;
        }
        home.save(&state).map_err(|e| e.to_string())?;
    }
    // Mors switched off on the Mods page: the same base, without Mors.
    let mors_on = crate::settings::Settings::load(home).mors_on;
    if !mors_on {
        say(tx, Event::Status("Preparing Minecraft's files (once)…".into()));
        cli.prepare(&client.base, log)?;
    }
    let version = if mors_on { &client.build } else { &client.base };
    cli.instance(version, log)?;
    Ok(cli)
}

/// Everything Play does before it starts the game.
pub fn get_ready(home: &Home, tx: &Tx) {
    let result = ready(home, tx).map(drop);
    say(tx, Event::Done(result));
}

/// Prepares what is missing, then starts the game and reports until it ends.
/// Plays Mors; `extra` goes to the game as it is (the window's size or full screen).
pub fn play(home: &Home, tx: &Tx, extra: &[String]) {
    let result = (|| {
        let cli = ready(home, tx)?;
        say(tx, Event::Status("Starting Mors…".into()));
        let (lines, rx) = std::sync::mpsc::channel();
        let ping = crate::settings::Settings::load(home).ping;
        let mut child = cli.play(lines, ping, extra)?;
        say(tx, Event::Pid(Some(child.id())));
        say(tx, Event::Playing(true));
        for line in rx {
            match line {
                cli::Line::Out(s) | cli::Line::Err(s) => say(tx, Event::Log(s)),
            }
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        say(tx, Event::Pid(None));
        say(tx, Event::Playing(false));
        if let Ok(Some(instance)) = cli.mors_instance() {
            say(tx, Event::Instance(instance));
        }
        if status.success() {
            say(tx, Event::Status("The game ended.".into()));
            Ok(())
        } else {
            Err("The game ended with an error; the log above says why.".into())
        }
    })();
    say(tx, Event::Done(result));
}
