//! The launcher updates itself from the same signed manifest as Mors. A newer `launcher` named
//! there is an [`Offer`]. [`stage`] downloads it aside, checks it against the signed checksum and
//! unpacks it. What waits goes in when the launcher is closed ([`apply_on_quit`]), or at once when
//! the player asks ([`restart_into`]). What the window says about it is [`Situation::phase`].

use crate::{
    archive, content, github,
    home::{Home, remove_inside},
    manifest::LauncherRef,
    settings::Settings,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// This launcher's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The launcher's own changes, a `## <version>` section each, newest first.
const CHANGES: &str = include_str!("../CHANGES.md");

/// Set once this run has put another launcher in place, or started itself again: quitting must
/// then leave the files alone.
static SETTLED: AtomicBool = AtomicBool::new(false);

/// Whether `other` is newer than this launcher.
pub fn newer(other: &str) -> bool {
    github::version_key(other) > github::version_key(VERSION)
}

/// A newer launcher a release names.
#[derive(Clone, Debug)]
pub struct Offer {
    pub release: github::Release,
    pub launcher: LauncherRef,
}

/// What a release's notes (`body`) say about its launcher: the section headed `Launcher <version>`.
pub fn notes_in(body: &str, version: &str) -> Option<Vec<content::Block>> {
    section(body, &format!("launcher {version}")).map(|text| content::blocks(&text))
}

/// Every launcher version this one knows the changes of (its own first).
pub fn versions() -> Vec<&'static str> {
    CHANGES.lines().filter_map(|l| l.strip_prefix("## ")).map(str::trim).filter(|v| is_version(v)).collect()
}

/// A launcher that is downloaded, checked and unpacked, waiting to go in.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Staged {
    pub version: String,
    /// The archive it came from, as the signed manifest names it.
    pub sha256: String,
    /// The app (macOS) or program inside its folder.
    pub program: String,
    /// The player pressed Download for it, so it goes in even with updating by itself off.
    #[serde(default)]
    pub asked: bool,
}

impl Staged {
    pub fn path(&self, home: &Home) -> PathBuf {
        updates(home).join(&self.version).join(&self.program)
    }
}

fn updates(home: &Home) -> PathBuf {
    home.root.join("launcher-update")
}

const NOTE: &str = "ready.json";

fn read_note(dir: &Path) -> Option<Staged> {
    serde_json::from_slice(&fs::read(dir.join(NOTE)).ok()?).ok()
}

/// Written aside and renamed: a note that reads names a whole download.
fn write_note(dir: &Path, staged: &Staged) -> Result<(), String> {
    let partial = dir.join("ready.partial");
    fs::write(&partial, serde_json::to_vec(staged).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(partial, dir.join(NOTE)).map_err(|e| e.to_string())
}

/// The newest launcher that waits, newer than this one. Needs no network.
pub fn staged(home: &Home) -> Option<Staged> {
    fs::read_dir(updates(home))
        .ok()?
        .flatten()
        .filter_map(|e| read_note(&e.path()))
        .filter(|s| newer(&s.version) && s.path(home).exists())
        .max_by_key(|s| github::version_key(&s.version))
}

/// A version number and nothing else: it becomes a folder's name.
fn is_version(v: &str) -> bool {
    !v.is_empty() && v.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Downloads and unpacks the launcher `offer` names, once. `asked`: the player pressed Download.
/// One at a time: a second caller waits, then finds it done.
pub fn stage(home: &Home, offer: &Offer, asked: bool, progress: &mut dyn FnMut(u64, u64)) -> Result<Staged, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let r = &offer.launcher;
    if !is_version(&r.version) {
        return Err(format!("The manifest's launcher version does not read: {}", r.version));
    }
    let dir = updates(home).join(&r.version);
    if let Some(mut waiting) = read_note(&dir).filter(|s| s.sha256 == r.archive.sha256 && s.path(home).exists()) {
        if asked && !waiting.asked {
            waiting.asked = true;
            write_note(&dir, &waiting)?;
        }
        return Ok(waiting);
    }
    let asset = offer.release.asset(&r.archive.file)?;
    if asset.size != r.archive.size {
        return Err(MISMATCH.into());
    }
    // A folder of its own: nothing else downloads there.
    let downloads = home.downloads().join("launcher");
    fs::create_dir_all(&downloads).map_err(|e| format!("{}: {e}", downloads.display()))?;
    let file = downloads.join(&r.archive.file);
    // Half of this one is kept to go on with; an older one's remains go.
    for e in fs::read_dir(&downloads).into_iter().flatten().flatten() {
        if e.path() != file && e.path() != github::partial_of(&file) {
            let _ = remove_any(&e.path());
        }
    }
    let sha = github::download(asset, &file, progress)?;
    if sha != r.archive.sha256 {
        let _ = fs::remove_file(&file);
        return Err(MISMATCH.into());
    }
    remove_inside(&home.root, &dir).map_err(|e| e.to_string())?;
    archive::unpack(&file, &dir)?;
    let _ = fs::remove_file(&file);
    let ready =
        Staged { version: r.version.clone(), sha256: r.archive.sha256.clone(), program: r.program.clone(), asked };
    if !ready.path(home).exists() {
        return Err(format!("{} is not in the launcher's archive.", r.program));
    }
    write_note(&dir, &ready)?;
    Ok(ready)
}

pub const MISMATCH: &str = "The download does not match the signed release.";

/// What runs now: the app bundle on macOS (`…/Mors.app`), else the program itself.
pub fn installed_at() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(bundle_of(&exe).unwrap_or(exe))
}

/// `…/Mors.app/Contents/MacOS/mors-launcher` → `…/Mors.app`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS" && contents.file_name()? == "Contents" && app.extension()? == "app")
        .then(|| app.to_path_buf())
}

/// Whether this launcher can put another in its place: the folder it is in takes new files. Not
/// so in a disk image, or where macOS runs a freshly downloaded app from a read-only copy.
pub fn replaceable() -> bool {
    installed_at().is_some_and(|at| can_replace(&at))
}

fn can_replace(current: &Path) -> bool {
    let Some(parent) = current.parent() else { return false };
    let probe = parent.join(format!(".mors-write-test-{}", std::process::id()));
    let made = fs::create_dir(&probe).is_ok();
    if made {
        let _ = fs::remove_dir(&probe);
    }
    made
}

/// `Mors.app` → `Mors.app.old`, `mors-launcher.exe` → `mors-launcher.exe.old`.
fn sibling(current: &Path, suffix: &str) -> PathBuf {
    let mut name = current.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    current.with_file_name(name)
}

/// Puts the launcher at `staged` where `current` is. The new one is copied whole beside it first,
/// then two renames: stopped at any point, a whole launcher stays where it was or beside it.
fn swap(staged: &Path, current: &Path) -> Result<(), String> {
    // An app bundle keeps its own folder: the Dock and Finder follow a bundle by its identity,
    // not its path, so renaming it away left the Dock's icon pointing at the deleted old one.
    // Only what is inside is exchanged.
    if current.join("Contents").is_dir() && staged.join("Contents").is_dir() {
        return swap_inside(staged, current);
    }
    let fresh = sibling(current, "new");
    remove_any(&fresh).map_err(|e| format!("{}: {e}", fresh.display()))?;
    if let Err(e) = copy_all(staged, &fresh) {
        let _ = remove_any(&fresh);
        return Err(format!("{}: {e}", fresh.display()));
    }
    let old = sibling(current, "old");
    let _ = remove_any(&old);
    // A running program may be renamed (Windows too).
    if let Err(e) = fs::rename(current, &old) {
        let _ = remove_any(&fresh);
        return Err(format!("{}: {e}", current.display()));
    }
    if let Err(e) = fs::rename(&fresh, current) {
        let _ = fs::rename(&old, current);
        let _ = remove_any(&fresh);
        return Err(format!("{}: {e}", current.display()));
    }
    Ok(())
}

/// [`swap`] for a macOS app: `Contents` is copied beside, then two renames inside the same bundle,
/// which stays the same folder (a touch makes macOS read its icon and name again).
fn swap_inside(staged: &Path, current: &Path) -> Result<(), String> {
    let (fresh, old, live) = (current.join("Contents.new"), current.join("Contents.old"), current.join("Contents"));
    remove_any(&fresh).map_err(|e| format!("{}: {e}", fresh.display()))?;
    if let Err(e) = copy_all(&staged.join("Contents"), &fresh) {
        let _ = remove_any(&fresh);
        return Err(format!("{}: {e}", fresh.display()));
    }
    let _ = remove_any(&old);
    if let Err(e) = fs::rename(&live, &old) {
        let _ = remove_any(&fresh);
        return Err(format!("{}: {e}", live.display()));
    }
    if let Err(e) = fs::rename(&fresh, &live) {
        let _ = fs::rename(&old, &live);
        let _ = remove_any(&fresh);
        return Err(format!("{}: {e}", live.display()));
    }
    let _ = std::process::Command::new("touch").arg(current).status();
    Ok(())
}

/// Why updating at once did not finish.
#[derive(Debug)]
pub enum RestartError {
    /// The files stayed as they were.
    Replace(String),
    /// The new launcher is in place, but it did not start.
    Start(String),
}

/// Puts the waiting launcher in place of the running one and starts it. The caller quits next.
pub fn restart_into(staged: &Path) -> Result<(), RestartError> {
    let current =
        installed_at().ok_or_else(|| RestartError::Replace("Where the launcher runs from is unknown.".into()))?;
    swap(staged, &current).map_err(RestartError::Replace)?;
    SETTLED.store(true, Ordering::SeqCst);
    start(&current).map_err(RestartError::Start)
}

/// As the launcher closes: puts the waiting one in place, so the next start is the new one. A
/// failure is kept for that start to say.
pub fn apply_on_quit(home: &Home) {
    if SETTLED.load(Ordering::SeqCst) {
        return;
    }
    let Some(waiting) = staged(home) else { return };
    let mut settings = Settings::load(home);
    if !(settings.launcher_auto || waiting.asked) {
        return;
    }
    let Some(current) = installed_at().filter(|at| can_replace(at)) else { return };
    let failed = swap(&waiting.path(home), &current).err();
    if failed.is_none() {
        SETTLED.store(true, Ordering::SeqCst);
    }
    if settings.launcher_apply_error != failed {
        settings.launcher_apply_error = failed;
        let _ = settings.save(home);
    }
}

/// Starts the launcher again (after its data folder moved), the caller quits.
pub fn relaunch() -> Result<(), String> {
    SETTLED.store(true, Ordering::SeqCst);
    start(&installed_at().ok_or("Where the launcher runs from is unknown.")?)
}

/// Removes what a finished update left (`Mors.app.old`, downloads no newer than this one), on the
/// next start.
pub fn clean_up(home: &Home) {
    if let Some(current) = installed_at() {
        for left in ["old", "new"] {
            let _ = remove_any(&sibling(&current, left));
            let _ = remove_any(&current.join(format!("Contents.{left}")));
        }
    }
    if let Ok(entries) = fs::read_dir(updates(home)) {
        for e in entries.flatten() {
            if !newer(&e.file_name().to_string_lossy()) {
                let _ = remove_inside(&home.root, &e.path());
            }
        }
    }
}

fn start(current: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") && current.extension().is_some_and(|e| e == "app") {
        let mut open = Command::new("open");
        open.arg("-n");
        // A data folder named by the environment stays named for the next run.
        if let Some(home) = std::env::var_os("MORS_LAUNCHER_HOME") {
            let mut pair = std::ffi::OsString::from("MORS_LAUNCHER_HOME=");
            pair.push(home);
            open.arg("--env").arg(pair);
        }
        // `open` answers once the system has taken the app on, or says why it won't.
        let status = open.arg(current).status().map_err(|e| e.to_string())?;
        status.success().then_some(()).ok_or_else(|| format!("open: {status}"))
    } else {
        Command::new(current).spawn().map(drop).map_err(|e| e.to_string())
    }
}

fn remove_any(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Copies a file or a folder (an .app) with its links and permissions.
pub fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(fs::read_link(from)?, to);
        #[cfg(not(unix))]
        return fs::copy(from, to).map(drop);
    }
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to)?;
        fs::set_permissions(to, meta.permissions())
    }
}

// ---------- what changed ----------

/// The text under the heading that reads `title` (any rank, any case), up to the next heading of
/// its rank or above.
fn section(markdown: &str, title: &str) -> Option<String> {
    let rank = |l: &str| l.chars().take_while(|&c| c == '#').count();
    let mut lines = markdown.lines();
    let heading =
        lines.by_ref().find(|l| rank(l) > 0 && l.trim_start_matches('#').trim().eq_ignore_ascii_case(title))?;
    let top = rank(heading);
    let text = lines.take_while(|l| !(1..=top).contains(&rank(l))).collect::<Vec<_>>().join("\n");
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

/// What `version` of the launcher changed, as built into this one.
pub fn changes_in(version: &str) -> Option<Vec<content::Block>> {
    section(CHANGES, version).map(|text| content::blocks(&text))
}

/// Whether this start is the first of a newer launcher: the one before wrote an older version.
/// Launchers up to 0.5.0 wrote none, so there it is a computer that used the launcher before.
pub fn arrived(last_run: Option<&str>, used_before: bool) -> bool {
    match last_run {
        Some(v) => newer_than(VERSION, v),
        None => used_before,
    }
}

fn newer_than(a: &str, b: &str) -> bool {
    github::version_key(a) > github::version_key(b)
}

// ---------- what the window says ----------

/// What the window knows about newer launchers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Situation<'a> {
    /// The newest launcher a release names, when newer than this one: version and checksum.
    pub offered: Option<(&'a str, &'a str)>,
    /// The one that waits: version and checksum.
    pub staged: Option<(&'a str, &'a str)>,
    /// The version downloading now.
    pub downloading: Option<&'a str>,
    /// The last download or install did not finish.
    pub failed: bool,
    /// The launcher can't replace itself where it is.
    pub blocked: bool,
    /// Updating by itself is on.
    pub auto: bool,
    /// The player pressed Download.
    pub asked: bool,
}

/// The one thing to say about a newer launcher, with its version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase<'a> {
    Nothing,
    /// Out, and not downloading by itself.
    Offered(&'a str),
    Downloading(&'a str),
    Ready(&'a str),
    Failed(&'a str),
    Blocked(&'a str),
}

impl<'a> Situation<'a> {
    /// The offered launcher, when what waits is not it: a newer one, or the same remade.
    fn missing(&self) -> Option<&'a str> {
        let (version, sha) = self.offered?;
        match self.staged {
            Some((have, _)) if newer_than(have, version) => None,
            Some((have, have_sha)) if have == version && have_sha == sha => None,
            _ => Some(version),
        }
    }

    /// The version to download now, if it is time.
    pub fn wanted(&self) -> Option<&'a str> {
        self.missing()
            .filter(|_| (self.auto || self.asked) && !self.blocked && !self.failed && self.downloading.is_none())
    }

    pub fn phase(&self) -> Phase<'a> {
        let newest = self.missing().or(self.staged.map(|s| s.0));
        if let Some(version) = self.downloading {
            return Phase::Downloading(version);
        }
        let Some(version) = newest else { return Phase::Nothing };
        if self.blocked {
            Phase::Blocked(version)
        } else if self.failed {
            Phase::Failed(version)
        } else if self.missing().is_none() {
            Phase::Ready(version)
        } else if self.auto || self.asked {
            // The download starts at once.
            Phase::Downloading(version)
        } else {
            Phase::Offered(version)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mors-self-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app(at: &Path, says: &str) {
        fs::create_dir_all(at.join("Contents/MacOS")).unwrap();
        fs::write(at.join("Contents/MacOS/x"), says).unwrap();
    }

    fn says(at: &Path) -> String {
        fs::read_to_string(at.join("Contents/MacOS/x")).unwrap()
    }

    #[test]
    fn the_bundle_of_a_mac_program() {
        assert_eq!(
            bundle_of(Path::new("/Users/a/Applications/Mors.app/Contents/MacOS/mors-launcher")),
            Some(PathBuf::from("/Users/a/Applications/Mors.app"))
        );
        assert_eq!(bundle_of(Path::new("/opt/mors/mors-launcher")), None);
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        assert!(newer("99.0.0"));
        assert!(!newer(VERSION));
        assert!(!newer("0.0.1"));
    }

    #[cfg(unix)]
    #[test]
    fn a_swap_keeps_the_bundle_folder_itself() {
        use std::os::unix::fs::MetadataExt;
        let dir = scratch("swap");
        let (current, next) = (dir.join("Mors.app"), dir.join("staged/Mors.app"));
        app(&current, "old");
        app(&next, "new");
        let before = fs::metadata(&current).unwrap().ino();
        swap(&next, &current).unwrap();
        // The Dock follows the folder: it must stay the same one.
        assert_eq!(fs::metadata(&current).unwrap().ino(), before);
        assert_eq!(says(&current), "new");
        assert_eq!(fs::read_to_string(current.join("Contents.old/MacOS/x")).unwrap(), "old");
        assert_eq!(says(&next), "new");
        assert!(!current.join("Contents.new").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_swap_that_cannot_copy_changes_nothing() {
        let dir = scratch("swap-missing");
        let current = dir.join("Mors.app");
        app(&current, "old");
        assert!(swap(&dir.join("not-there.app"), &current).is_err());
        assert_eq!(says(&current), "old");
        assert!(!sibling(&current, "old").exists() && !sibling(&current, "new").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_not_replaceable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("ro");
        let current = dir.join("Mors.app");
        app(&current, "old");
        assert!(can_replace(&current));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        // A CI container that runs as root can create entries despite the mode bits.
        // The helper correctly reports actual write access, so this permission-only test does not
        // apply to that privileged environment.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            if fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) {
                eprintln!("skipping chmod-only write denial: this process runs as root");
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
                fs::remove_dir_all(dir).unwrap();
                return;
            }
        }
        assert!(!can_replace(&current));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_a_whole_newer_download_waits() {
        let home = Home::at(scratch("staged"));
        let put = |version: &str, note: bool| {
            let dir = updates(&home).join(version);
            app(&dir.join("Mors.app"), version);
            if note {
                write_note(
                    &dir,
                    &Staged { version: version.into(), sha256: "s".into(), program: "Mors.app".into(), asked: false },
                )
                .unwrap();
            }
        };
        assert_eq!(staged(&home), None);
        put("0.0.1", true);
        put("98.0.0", false);
        assert_eq!(staged(&home), None);
        put("97.0.0", true);
        put("99.0.0", true);
        assert_eq!(staged(&home).unwrap().version, "99.0.0");
        clean_up(&home);
        assert!(!updates(&home).join("0.0.1").exists() && updates(&home).join("99.0.0").exists());
        fs::remove_dir_all(&home.root).unwrap();
    }

    #[test]
    fn a_version_is_only_numbers() {
        assert!(is_version("0.14.0"));
        for bad in ["", "..", "1..2", "../x", "1.0-rc1", "1/2"] {
            assert!(!is_version(bad), "{bad}");
        }
    }

    #[test]
    fn this_launcher_says_what_it_changed() {
        assert!(changes_in(VERSION).is_some_and(|b| !b.is_empty()), "CHANGES.md has no section for {VERSION}");
    }

    #[test]
    fn the_history_starts_with_this_version_and_each_has_its_changes() {
        let all = versions();
        assert_eq!(all.first(), Some(&VERSION));
        assert!(all.len() > 10 && all.iter().all(|v| changes_in(v).is_some()));
        assert!(all.windows(2).all(|w| newer_than(w[0], w[1])), "newest first, each once");
    }

    #[test]
    fn notes_come_from_their_own_section() {
        let body = "## What's new in 0.14.0\n\n- game\n\n## Launcher 0.7.0\n\n- one\n- two\n\n## Download\n\ntext";
        assert_eq!(section(body, "launcher 0.7.0").as_deref(), Some("- one\n- two"));
        assert_eq!(section(body, "launcher 0.8.0"), None);
        assert!(!content::changes(body).contains("one"));
    }

    #[test]
    fn the_first_start_of_a_newer_launcher() {
        assert!(arrived(Some("0.0.1"), true));
        assert!(!arrived(Some(VERSION), true));
        assert!(!arrived(Some("99.0.0"), true));
        assert!(arrived(None, true), "0.5.0 and older wrote no version");
        assert!(!arrived(None, false), "a first install is no update");
    }

    #[test]
    fn what_the_window_says() {
        let out = Situation { offered: Some(("0.7.0", "a")), auto: true, ..Default::default() };
        assert_eq!(out.wanted(), Some("0.7.0"));
        assert_eq!(out.phase(), Phase::Downloading("0.7.0"));

        let off = Situation { auto: false, ..out };
        assert_eq!(off.wanted(), None);
        assert_eq!(off.phase(), Phase::Offered("0.7.0"));
        assert_eq!(Situation { asked: true, ..off }.wanted(), Some("0.7.0"));

        let running = Situation { downloading: Some("0.7.0"), ..out };
        assert_eq!(running.wanted(), None, "one download at a time");
        assert_eq!(running.phase(), Phase::Downloading("0.7.0"));

        let ready = Situation { staged: Some(("0.7.0", "a")), ..out };
        assert_eq!((ready.wanted(), ready.phase()), (None, Phase::Ready("0.7.0")));
        // Offline, or the newest release names no launcher: what waits still does.
        assert_eq!(Situation { offered: None, ..ready }.phase(), Phase::Ready("0.7.0"));
        // The same version remade, and a newer one, come down again.
        assert_eq!(Situation { offered: Some(("0.7.0", "b")), ..ready }.wanted(), Some("0.7.0"));
        assert_eq!(Situation { offered: Some(("0.8.0", "c")), ..ready }.wanted(), Some("0.8.0"));
        assert_eq!(Situation { offered: Some(("0.6.0", "c")), ..ready }.wanted(), None);

        let failed = Situation { failed: true, ..out };
        assert_eq!((failed.wanted(), failed.phase()), (None, Phase::Failed("0.7.0")));
        let blocked = Situation { blocked: true, ..out };
        assert_eq!((blocked.wanted(), blocked.phase()), (None, Phase::Blocked("0.7.0")));
        assert_eq!(Situation { blocked: true, auto: true, ..Default::default() }.phase(), Phase::Nothing);
    }

    #[test]
    fn a_folder_copies_whole() {
        let dir = scratch("copy");
        let from = dir.join("A.app/Contents/MacOS");
        fs::create_dir_all(&from).unwrap();
        fs::write(from.join("x"), b"hi").unwrap();
        copy_all(&dir.join("A.app"), &dir.join("B.app")).unwrap();
        assert_eq!(fs::read(dir.join("B.app/Contents/MacOS/x")).unwrap(), b"hi");
        fs::remove_dir_all(dir).unwrap();
    }
}
