//! Horizon's own launcher program, run on the launcher's data in Mors' home only.

use crate::home::Home;
use mors_core::share::{LAUNCHER_ENV, SHARED_ENV};
use serde::Deserialize;
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
};

/// The instance Mors plays in (`instance create Mors` makes this id).
pub const INSTANCE: &str = "mors";
const INSTANCE_NAME: &str = "Mors";

pub struct Cli {
    pub program: PathBuf,
    launcher: PathBuf,
    game: PathBuf,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub authentication: Authentication,
}

impl Account {
    /// The session needs a new sign-in before it can play online.
    pub fn expired(&self) -> bool {
        !self.authentication.state.is_empty() && self.authentication.state != "ready"
    }
}

/// What `account session` hands over: the account's Minecraft token, read once.
#[derive(Deserialize)]
pub struct GameSession {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
}

#[derive(Deserialize)]
struct Accounts {
    accounts: Vec<Account>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Instance {
    pub id: String,
    /// The instance's game folder: worlds, screenshots, logs, mods.
    #[serde(default)]
    pub home: PathBuf,
    #[serde(default)]
    pub played_secs: u64,
    #[serde(default)]
    pub last_played_ms: Option<u64>,
}

/// An account's state as the program reports it.
#[derive(Clone, Debug, Deserialize, Default)]
pub struct Authentication {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub message: String,
}

/// A line the program printed, and on which stream.
pub enum Line {
    Out(String),
    Err(String),
}

impl Cli {
    pub fn new(program: PathBuf, home: &Home) -> Cli {
        Cli { program, launcher: home.launcher(), game: home.game() }
    }

    /// Mors' instance's game folder (worlds, packs, `horizon-mods/`).
    pub fn instance_home(&self) -> PathBuf {
        self.game.join("instances").join(INSTANCE)
    }

    pub fn launcher_dir(&self) -> PathBuf {
        self.launcher.clone()
    }

    /// Where a native `.hmod` goes to be built: the instance's `horizon-native-mods/`, the folder
    /// Horizon's `native-build` reads (it builds the ones turned on in `horizon-mods.txt`).
    pub fn native_home(&self) -> PathBuf {
        self.instance_home().join("horizon-native-mods")
    }

    /// Builds the native `.hmod` files of `native_home()` into the game beside Mors' core built-in
    /// mods (`mors` and `baritone`, taken from `stock_build`, the installed Mors version's build):
    /// unpacked together into one staging folder, which Horizon's `native-build` compiles as the
    /// instance's next version. The player has agreed to run native code before this is called.
    pub fn build_native(&self, stock_build: &str, base: &str, revision: &str, sdk: &std::path::Path, skip: &std::collections::HashSet<String>, log: &mut dyn FnMut(String)) -> Result<(), String> {
        let versions = self.launcher.join("versions");
        let stock_mods = versions.join(stock_build).join("horizon-native-mods");
        if !stock_mods.join("mors").join("horizon-mod.toml").is_file() {
            return Err("The installed Mors build has no source of Mors to build beside your mods.".into());
        }
        let stage = self.launcher.join("mors-native-stage");
        for why in crate::native::stage(&self.native_home(), &stock_mods, &stage, revision, &crate::mods::disabled_ids(&self.instance_home()).into_iter().chain(skip.iter().cloned()).collect())? {
            log(format!("Left out: {why}"));
        }
        let stage_arg = stage.to_string_lossy().into_owned();
        let mut command = self.command(&["native-build", &stage_arg, "--instance", INSTANCE, "--version", base, "--trust-native-code"])?;
        command.env("HORIZON_LAUNCHER_DEVELOPER_SDK", sdk);
        #[cfg(windows)]
        if let Ok(exe) = std::env::current_exe() {
            // Horizon's `0.2.108` `registry_rustc` wrapper is `SUBSYSTEM:WINDOWS` and spawns its
            // inner compiler without `CREATE_NO_WINDOW`. Passing our own `SUBSYSTEM:WINDOWS` exe as
            // `RUSTC_WRAPPER` lets us run `rustc.exe` under `CREATE_NO_WINDOW` with zero console windows.
            command.env("RUSTC_WRAPPER", exe).env(crate::RUSTC_WRAPPER_ENV, "1");
        }
        let mut child = command.spawn().map_err(|e| format!("Horizon's launcher program did not start: {e}"))?;
        let (tx, rx) = mpsc::channel();
        let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let tx2 = tx.clone();
        let a = std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
        let b = std::thread::spawn(move || {
            for l in BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx2.send(l);
            }
        });
        let mut last = String::new();
        let mut first_error = String::new();
        for l in rx {
            if !l.trim().is_empty() {
                last = l.clone();
                if first_error.is_empty() && l.starts_with("error") {
                    first_error = l.clone();
                }
            }
            log(l);
        }
        let _ = (a.join(), b.join());
        let result = match child.wait() {
            Ok(s) if s.success() => Ok(()),
            _ => Err(if !first_error.is_empty() { first_error } else if last.is_empty() { "The build failed.".into() } else { last }),
        };
        let _ = std::fs::remove_dir_all(&stage);
        result
    }

    /// The program, ready to run `args` through the proxy in use (`proxies`). Without knowing that
    /// proxy only what stays on this computer runs.
    fn command(&self, args: &[&str]) -> Result<Command, String> {
        match crate::net::shared().proxy_in_use() {
            Ok(proxy) => crate::proxies::hand_over(&self.launcher, proxy.as_ref())?,
            Err(e) if !stays_here(args) => return Err(e),
            Err(_) => {}
        }
        let mut command = Command::new(&self.program);
        crate::quiet(&mut command)
            .args(args)
            // Both set: the program keeps to Mors' folders and never reads Horizon's own
            // data location (`data_location::configured_roots`).
            .env("HORIZON_LAUNCHER_HOME", &self.launcher)
            .env("HORIZON_HOME", &self.game)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }

    /// Starts `args`, handing each printed line to `each` until the program ends.
    fn stream(&self, args: &[&str], each: &mut dyn FnMut(Line)) -> Result<(String, String, bool), String> {
        self.stream_with_pid(args, each, &mut |_| {})
    }

    /// `stream`, telling `pid` the program's process id once it runs.
    fn stream_with_pid(
        &self,
        args: &[&str],
        each: &mut dyn FnMut(Line),
        pid: &mut dyn FnMut(u32),
    ) -> Result<(String, String, bool), String> {
        let mut child = self
            .command(args)?
            .spawn()
            .map_err(|e| format!("Horizon's launcher program did not start: {e}"))?;
        pid(child.id());
        let (tx, rx) = mpsc::channel();
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let tx2 = tx.clone();
        let a = std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(Line::Out(line));
            }
        });
        let b = std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx2.send(Line::Err(line));
            }
        });
        let (mut stdout, mut stderr) = (String::new(), String::new());
        for line in rx {
            match &line {
                Line::Out(s) => {
                    stdout.push_str(s);
                    stdout.push('\n');
                }
                Line::Err(s) => {
                    stderr.push_str(s);
                    stderr.push('\n');
                }
            }
            each(line);
        }
        let _ = (a.join(), b.join());
        let ok = child.wait().map(|s| s.success()).unwrap_or(false);
        Ok((stdout, stderr, ok))
    }

    fn run(&self, args: &[&str], log: &mut dyn FnMut(String)) -> Result<String, String> {
        let (out, err, ok) = self.stream(args, &mut |line| match line {
            Line::Out(s) | Line::Err(s) => log(s),
        })?;
        if ok {
            Ok(out)
        } else {
            Err(last_words(&err, &out))
        }
    }

    /// Runs a command, its output kept to itself: stdout, or the program's own words on failure.
    pub fn run_quiet(&self, args: &[&str]) -> Result<String, String> {
        self.run(args, &mut |_| {})
    }

    pub fn accounts(&self) -> Result<Vec<Account>, String> {
        let out = self.run(&["account", "list", "--json"], &mut |_| {})?;
        serde_json::from_str::<Accounts>(&out)
            .map(|a| a.accounts)
            .map_err(|e| format!("The account list did not read: {e}"))
    }

    /// Device-code sign-in: `on_code(link, code)` once the code is known; the account's name.
    pub fn sign_in(
        &self,
        on_code: &mut dyn FnMut(&str, &str),
        log: &mut dyn FnMut(String),
        on_pid: &mut dyn FnMut(u32),
    ) -> Result<String, String> {
        let mut name = None;
        let (out, err, ok) = self.stream_with_pid(&["account", "sign-in"], &mut |line| match line {
            Line::Err(s) => {
                if let Some((link, code)) = device_code(&s) {
                    on_code(&link, &code);
                } else {
                    log(s);
                }
            }
            Line::Out(s) => {
                if let Some(n) = s.strip_prefix("Signed in as ").and_then(|n| n.strip_suffix('.')) {
                    name = Some(n.to_owned());
                }
                log(s);
            }
        }, on_pid)?;
        match (ok, name) {
            (true, Some(name)) => Ok(name),
            (true, None) => Ok(String::new()),
            (false, _) => Err(last_words(&err, &out)),
        }
    }

    /// Prepares Minecraft's files for `version`: from an installed Minecraft, else downloaded
    /// from Mojang for the signed-in account.
    pub fn prepare(&self, version: &str, log: &mut dyn FnMut(String)) -> Result<(), String> {
        match self.run(&["prepare", "--version", version], log) {
            Ok(_) => Ok(()),
            Err(first) => {
                log(format!("No installed Minecraft 26.3 to use ({first}); downloading it from Mojang."));
                self.run(&["prepare", "--version", version, "--download"], log).map(drop)
            }
        }
    }

    /// Mors' instance as the program lists it (its folder, the time played).
    pub fn mors_instance(&self) -> Result<Option<Instance>, String> {
        let out = self.run(&["instance", "list", "--json"], &mut |_| {})?;
        let list: Vec<Instance> =
            serde_json::from_str(&out).map_err(|e| format!("The instance list did not read: {e}"))?;
        Ok(list.into_iter().find(|i| i.id == INSTANCE))
    }

    pub fn select_account(&self, uuid: &str) -> Result<(), String> {
        self.run(&["account", "select", uuid], &mut |_| {}).map(drop)
    }

    pub fn sign_out(&self, uuid: &str) -> Result<(), String> {
        self.run(&["account", "sign-out", uuid], &mut |_| {}).map(drop)
    }

    pub fn refresh(&self, uuid: &str) -> Result<(), String> {
        self.run(&["account", "refresh", uuid], &mut |_| {}).map(drop)
    }

    /// The account's Minecraft token, for a service that checks players the way an online-mode
    /// server does (the Wardrobe). The program writes it to a private file read once; it is read
    /// and deleted here at once, and never kept on disk by the launcher.
    pub fn game_session(&self, uuid: &str) -> Result<GameSession, String> {
        #[derive(Deserialize)]
        struct Out {
            session_file: Option<PathBuf>,
            authentication: Option<Authentication>,
        }
        let out = self.run(&["account", "session", uuid, "--json"], &mut |_| {})?;
        let out: Out = serde_json::from_str(&out).map_err(|e| format!("The session did not read: {e}"))?;
        let Some(file) = out.session_file else {
            return Err(out.authentication.map(|a| a.message).unwrap_or_else(|| "Sign in again.".into()));
        };
        let text = std::fs::read_to_string(&file);
        let _ = std::fs::remove_file(&file);
        serde_json::from_str(&text.map_err(|e| e.to_string())?).map_err(|e| format!("The session did not read: {e}"))
    }

    pub fn game_args(&self) -> Result<String, String> {
        #[derive(Deserialize)]
        struct S {
            #[serde(default)]
            game_args: String,
        }
        let out = self.run(&["settings", "--json"], &mut |_| {})?;
        Ok(serde_json::from_str::<S>(&out).map(|s| s.game_args).unwrap_or_default())
    }

    pub fn set_game_args(&self, args: &str) -> Result<(), String> {
        self.run(&["game-args", args], &mut |_| {}).map(drop)
    }

    /// Uploads the instance's latest.log to mclo.gs (names and paths taken out): its link.
    pub fn share_log(&self) -> Result<String, String> {
        let out = self.run(&["share-log", "--instance", INSTANCE], &mut |_| {})?;
        out.split_whitespace()
            .find(|w| w.starts_with("https://"))
            .map(str::to_owned)
            .ok_or_else(|| "mclo.gs gave no link.".into())
    }

    /// The Mors instance, playing `version` and selected.
    pub fn instance(&self, version: &str, log: &mut dyn FnMut(String)) -> Result<(), String> {
        let out = self.run(&["instance", "list", "--json"], &mut |_| {})?;
        let list: Vec<Instance> =
            serde_json::from_str(&out).map_err(|e| format!("The instance list did not read: {e}"))?;
        if !list.iter().any(|i| i.id == INSTANCE) {
            self.run(&["instance", "create", INSTANCE_NAME], log)?;
        }
        self.run(&["instance", "version", INSTANCE, version], log)?;
        self.run(&["instance", "select", INSTANCE], log)?;
        Ok(())
    }

    /// Starts the game; its lines go to `tx` while it runs. `ping`: the game may send Horizon's
    /// anonymous "I'm playing" ping. The program and the game run in a process group of their own,
    /// so [`stop`] ends both.
    pub fn play(&self, tx: mpsc::Sender<Line>, ping: bool, extra: &[String]) -> Result<Child, String> {
        let mut command = self.command(&["play", "--instance", INSTANCE])?;
        // The lists the game shares with the launcher, and the program that signs in for it.
        command.env(SHARED_ENV, &crate::net::shared().dir);
        if let Ok(me) = std::env::current_exe() {
            command.env(LAUNCHER_ENV, me);
        }
        for a in extra {
            // `--arg` takes one word each; after the player's own game arguments, so these win.
            command.arg(format!("--arg={a}"));
        }
        if !ping {
            command.env("HORIZON_NO_HEARTBEAT", "1");
        }
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .spawn()
            .map_err(|e| format!("Horizon's launcher program did not start: {e}"))?;
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(Line::Out(line));
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx2.send(Line::Err(line));
            }
        });
        Ok(child)
    }
}

/// Whether a command of the program's works on this computer alone.
fn stays_here(args: &[&str]) -> bool {
    match args {
        ["instance" | "settings" | "game-args" | "data" | "screenshots" | "worlds" | "multiplayer", ..] => true,
        ["account", "list" | "select", ..] => true,
        ["mods" | "packs", "list" | "enable" | "disable" | "on" | "off" | "remove", ..] => true,
        _ => false,
    }
}

/// Ends a game [`Cli::play`] started (its whole process group).
pub fn stop(pid: u32) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill").args(["-TERM", &format!("-{pid}")]).status();
    }
    #[cfg(windows)]
    {
        let _ = crate::quiet(&mut Command::new("taskkill")).args(["/T", "/F", "/PID", &pid.to_string()]).status();
    }
}

/// Stops one program (not its group): a sign-in that waits for the browser.
pub fn stop_one(pid: u32) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status();
    }
    #[cfg(windows)]
    {
        let _ = crate::quiet(&mut Command::new("taskkill")).args(["/F", "/PID", &pid.to_string()]).status();
    }
}

/// The program's own words for a failure: its last lines.
pub(crate) fn last_words(err: &str, out: &str) -> String {
    let text = if err.trim().is_empty() { out } else { err };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = &lines[lines.len().saturating_sub(3)..];
    let said = tail.join(" ").trim().trim_start_matches("error: ").to_owned();
    if said.is_empty() {
        "Horizon's launcher program failed without saying why.".into()
    } else {
        said
    }
}

/// `To sign in, open LINK in a browser and enter the code CODE` → (LINK, CODE).
pub fn device_code(line: &str) -> Option<(String, String)> {
    let rest = line.split_once("open ")?.1;
    let (link, rest) = rest.split_once(" in a browser and enter the code ")?;
    let code = rest.split_whitespace().next()?;
    Some((link.trim().to_owned(), code.trim_end_matches('.').to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_device_code_line() {
        assert_eq!(
            device_code("To sign in, open https://www.microsoft.com/link in a browser and enter the code ABCD1234"),
            Some(("https://www.microsoft.com/link".into(), "ABCD1234".into()))
        );
        assert_eq!(device_code("Signed in as fosoaq."), None);
    }

    #[test]
    fn only_what_stays_here_runs_without_knowing_the_proxy() {
        assert!(stays_here(&["account", "list", "--json"]));
        assert!(stays_here(&["packs", "off", "x"]));
        for out in [&["account", "sign-in"][..], &["account", "session", "u"], &["prepare", "--version", "x"], &["play"], &["mods", "install", "x"], &["share-log"], &[]] {
            assert!(!stays_here(out), "{out:?}");
        }
    }

    #[test]
    fn a_failure_keeps_the_last_lines() {
        assert_eq!(last_words("a\nb\nerror: c went wrong\n", ""), "a b error: c went wrong");
        assert_eq!(last_words("", "only out"), "only out");
        assert_eq!(last_words("", ""), "Horizon's launcher program failed without saying why.");
    }
}
