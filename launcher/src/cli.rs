//! Horizon's own launcher program, run on the launcher's data in Mors' home only.

use crate::home::Home;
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
}

#[derive(Deserialize)]
struct Accounts {
    accounts: Vec<Account>,
}

#[derive(Deserialize)]
struct Instance {
    id: String,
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

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(args)
            // Both set: the program keeps to Mors' folders and never reads Horizon's own
            // data location (`data_location::configured_roots`).
            .env("HORIZON_LAUNCHER_HOME", &self.launcher)
            .env("HORIZON_HOME", &self.game)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Starts `args`, handing each printed line to `each` until the program ends.
    fn stream(&self, args: &[&str], each: &mut dyn FnMut(Line)) -> Result<(String, String, bool), String> {
        let mut child = self
            .command(args)
            .spawn()
            .map_err(|e| format!("Horizon's launcher program did not start: {e}"))?;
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

    pub fn accounts(&self) -> Result<Vec<Account>, String> {
        let out = self.run(&["account", "list", "--json"], &mut |_| {})?;
        serde_json::from_str::<Accounts>(&out)
            .map(|a| a.accounts)
            .map_err(|e| format!("The account list did not read: {e}"))
    }

    /// Device-code sign-in: `on_code(link, code)` once the code is known; the account's name.
    pub fn sign_in(&self, on_code: &mut dyn FnMut(&str, &str), log: &mut dyn FnMut(String)) -> Result<String, String> {
        let mut name = None;
        let (out, err, ok) = self.stream(&["account", "sign-in"], &mut |line| match line {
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
        })?;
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

    pub fn remove(&self, version: &str, log: &mut dyn FnMut(String)) -> Result<(), String> {
        self.run(&["remove", version], log).map(drop)
    }

    /// Starts the game; its lines go to `tx` while it runs.
    pub fn play(&self, tx: mpsc::Sender<Line>) -> Result<Child, String> {
        let mut child = self
            .command(&["play", "--instance", INSTANCE])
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

/// The program's own words for a failure: its last lines.
fn last_words(err: &str, out: &str) -> String {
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
    fn a_failure_keeps_the_last_lines() {
        assert_eq!(last_words("a\nb\nerror: c went wrong\n", ""), "a b error: c went wrong");
        assert_eq!(last_words("", "only out"), "only out");
        assert_eq!(last_words("", ""), "Horizon's launcher program failed without saying why.");
    }
}
