//! Files put in place whole, the lock both programs take, and how a line holds any text.

use super::Shared;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, ErrorKind, Read, Write},
    path::Path,
    time::{Duration, Instant},
};

/// How long a change waits for the other program's. It only writes small files under the lock, so
/// more than this means the holder is stuck.
pub const WAIT: Duration = Duration::from_secs(5);
/// For the game's tick: it tries again later instead of standing still.
pub const BRIEF: Duration = Duration::from_millis(20);
pub const BUSY: &str = "Mors' files are in use by another program. Try again.";

/// Where a file is written before it takes its place. One name is enough (a writer holds the
/// lock), and what a crash left under it is replaced by the next write.
const PARTIAL: &str = ".mors-new";

/// Held until dropped. The system lets go of it when its program ends, however it ends.
pub struct Lock {
    _file: Option<File>,
}

impl Shared {
    /// Alone with the folder, made when it is not there yet.
    pub(super) fn lock(&self, wait: Duration) -> Result<Lock, String> {
        fs::create_dir_all(&self.dir).map_err(|e| said(&self.dir, &e))?;
        take(&self.dir.join(".lock"), true, wait)
    }

    /// Together with other readers, so two files read one after the other belong together. None
    /// when there is no folder: nothing was ever kept.
    pub(super) fn read_lock(&self, wait: Duration) -> Result<Option<Lock>, String> {
        match fs::metadata(&self.dir) {
            Ok(_) => take(&self.dir.join(".lock"), false, wait).map(Some),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(said(&self.dir, &e)),
        }
    }

    /// A lock of its own name, for work longer than a write (renewing a sign-in): the lists stay
    /// free meanwhile. `name` is a plain word.
    pub fn hold(&self, name: &str, wait: Duration) -> Result<Lock, String> {
        fs::create_dir_all(&self.dir).map_err(|e| said(&self.dir, &e))?;
        take(&self.dir.join(format!(".lock-{name}")), true, wait)
    }
}

fn take(path: &Path, alone: bool, wait: Duration) -> Result<Lock, String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| said(path, &e))?;
    let until = Instant::now() + wait;
    loop {
        match if alone { file.try_lock() } else { file.try_lock_shared() } {
            Ok(()) => return Ok(Lock { _file: Some(file) }),
            Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(Duration::from_millis(3)),
            Err(TryLockError::WouldBlock) => return Err(BUSY.into()),
            // A disk that knows no locks (some network ones): files are still put in place whole.
            Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Unsupported => return Ok(Lock { _file: None }),
            Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Interrupted => {}
            Err(TryLockError::Error(e)) => return Err(said(path, &e)),
        }
    }
}

/// An error with the file's name, never with what is in it.
pub fn said(path: &Path, e: &io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// A file's text; none when it is not there.
pub fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(said(path, &e)),
    }
}

/// `read` of a file that may be anything: at most `max` bytes.
pub fn read_small(path: &Path, max: u64) -> Result<String, String> {
    let file = File::open(path).map_err(|e| said(path, &e))?;
    if !file.metadata().map_err(|e| said(path, &e))?.is_file() {
        return Err("That is not a file.".into());
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).map_err(|e| said(path, &e))?;
    if bytes.len() as u64 > max {
        return Err("That file is too big for a profile.".into());
    }
    String::from_utf8(bytes).map_err(|_| "That is not a Mors profile.".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Plain,
    /// As `Plain`, and on the disk before this returns: the lists, written seldom.
    Safe,
    /// As `Safe`, and only the player can read it, from the moment it exists.
    Private,
}

/// Puts `text` in place whole: whoever reads sees the old file or the new one. Under the lock.
pub fn put(path: &Path, text: impl AsRef<[u8]>, how: How) -> Result<(), String> {
    let dir = path.parent().ok_or("No folder to write to.")?;
    if how == How::Private { private_dir(dir) } else { fs::create_dir_all(dir) }.map_err(|e| said(dir, &e))?;
    let partial = dir.join(PARTIAL);
    let written = write(&partial, text.as_ref(), how).and_then(|()| replace(&partial, path));
    written.map_err(|e| {
        let _ = fs::remove_file(&partial);
        said(path, &e)
    })
}

fn write(partial: &Path, text: &[u8], how: How) -> io::Result<()> {
    // Made anew each time: one that was there could be open to others.
    match fs::remove_file(partial) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if how == How::Private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let mut file = options.open(partial)?;
    file.write_all(text)?;
    if how == How::Plain { Ok(()) } else { file.sync_all() }
}

fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            // Windows, while another program (a virus scanner) has the old file open.
            Err(e) if cfg!(windows) && e.kind() == ErrorKind::PermissionDenied && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

/// A folder only the player can open. (On Windows the player's own data folder already is one.)
pub fn private_dir(dir: &Path) -> io::Result<()> {
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent)?;
    }
    #[allow(unused_mut)]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(dir) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        done => done,
    }
}

/// Any text as one word of a line: blanks, control characters and `%` as `%` and their hex code,
/// nothing at all as `%`, and a lone `-` (which stands for none) as `%2d`.
pub fn word(text: &str) -> String {
    match text {
        "" => return "%".into(),
        "-" => return "%2d".into(),
        _ => {}
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '%' || c.is_whitespace() || c.is_control() {
            for b in c.encode_utf8(&mut [0; 4]).bytes() {
                out.push_str(&format!("%{b:02x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn unword(word: &str) -> Option<String> {
    if word == "%" {
        return Some(String::new());
    }
    let mut out = Vec::with_capacity(word.len());
    let mut bytes = word.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let hex = [bytes.next()?, bytes.next()?];
        if !hex.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
    }
    String::from_utf8(out).ok()
}

pub fn option(text: Option<&str>) -> String {
    text.map_or_else(|| "-".into(), word)
}

/// The outer none: not a word. The inner: `-`.
pub fn unoption(text: &str) -> Option<Option<String>> {
    if text == "-" { Some(None) } else { unword(text).map(Some) }
}

/// Why a file of Mors' own can't be taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// It is there but does not read (a disk that failed): a change may put it aside. Not so for
    /// one a newer Mors wrote.
    pub damaged: bool,
    pub say: String,
}

impl From<Fault> for String {
    fn from(f: Fault) -> String {
        f.say
    }
}

impl From<String> for Fault {
    fn from(say: String) -> Fault {
        Fault { damaged: false, say }
    }
}

pub fn damaged(path: &Path) -> Fault {
    Fault { damaged: true, say: format!("{} can't be read.", path.display()) }
}

/// Puts a damaged file aside, so a change can start a new one. The last such file is kept.
pub fn aside(path: &Path) -> Result<(), String> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".damaged");
    replace(path, &path.with_file_name(name)).map_err(|e| said(path, &e))
}

/// A list's first line: `# mors proxies 1`.
pub fn head(kind: &str) -> String {
    format!("# mors {kind} 1\n")
}

/// A list's lines after its first one; none when there is no such file.
pub fn read_list(path: &Path, kind: &str) -> Result<Vec<String>, Fault> {
    let text = match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| damaged(path))?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(said(path, &e).into()),
    };
    let mut lines = text.lines();
    let version = lines
        .next()
        .and_then(|l| l.trim().strip_prefix("# mors ")?.strip_prefix(kind)?.strip_prefix(' ')?.parse::<u32>().ok());
    match version {
        Some(1) => Ok(lines.filter(|l| !l.trim().is_empty()).map(String::from).collect()),
        None | Some(0) => Err(damaged(path)),
        Some(_) => Err(format!("{}: a newer version of Mors wrote it. Update Mors.", path.display()).into()),
    }
}

/// Secrets by their names, one a line (`secret <name>… <value>`). Read whole or not at all.
pub type Secrets = Vec<(Vec<String>, String)>;

pub fn read_secrets(path: &Path, names: usize) -> Result<Secrets, Fault> {
    read_list(path, "secrets")?
        .iter()
        .map(|line| {
            let mut words = line.split(' ').filter(|w| !w.is_empty());
            let mut all: Vec<String> = (words.next() == Some("secret"))
                .then(|| words.map(unword).collect())
                .flatten()
                .ok_or_else(|| damaged(path))?;
            let value = all.pop().filter(|_| all.len() == names).ok_or_else(|| damaged(path))?;
            Ok((all, value))
        })
        .collect()
}

/// `read_secrets` for a change: a damaged file is put aside.
pub fn secrets_to_change(path: &Path, names: usize) -> Result<Secrets, String> {
    match read_secrets(path, names) {
        Err(f) if f.damaged => aside(path).map(|()| Vec::new()),
        other => other.map_err(String::from),
    }
}

pub fn put_secrets(path: &Path, secrets: &[(Vec<String>, String)]) -> Result<(), String> {
    let mut text = head("secrets");
    for (names, value) in secrets {
        text.push_str("secret");
        for w in names.iter().chain([value]) {
            text.push(' ');
            text.push_str(&word(w));
        }
        text.push('\n');
    }
    if read(path).ok().flatten().as_deref() == Some(&text) {
        return Ok(());
    }
    put(path, text, How::Private)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_text_is_one_word() {
        for text in ["", "-", "a b", "100%", "таб\tи\nстрока", "%2d", "🙂 \u{a0}x"] {
            let w = word(text);
            assert!(!w.is_empty() && w != "-" && !w.contains(char::is_whitespace), "{w}");
            assert_eq!(unword(&w).as_deref(), Some(text));
            assert_eq!(unoption(&option(Some(text))), Some(Some(text.to_owned())));
        }
        assert_eq!(unoption("-"), Some(None));
        assert_eq!(unword("%4"), None);
        assert_eq!(unword("%ff"), None);
        assert_eq!(unword("%+1"), None);
    }

    #[test]
    fn a_first_line_says_whose_and_how_new() {
        let dir = std::env::temp_dir().join(format!("mors-files-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.list");
        let read = |text: &str| {
            fs::write(&path, text).unwrap();
            read_list(&path, "proxies")
        };
        assert_eq!(read("# mors proxies 1\na\n\nb\n").unwrap(), ["a", "b"]);
        assert!(!read("# mors proxies 2\n").unwrap_err().damaged);
        for bad in ["", "# mors accounts 1\n", "x", "# mors proxies\n"] {
            assert!(read(bad).unwrap_err().damaged, "{bad}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_private_from_the_start() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mors-private-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("private").join("s.list");
        put_secrets(&path, &[(vec!["a b".into()], "pass word".into())]).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
        // What a crash left half written, open to all, is not written into.
        let partial = path.with_file_name(PARTIAL);
        fs::write(&partial, "old").unwrap();
        put_secrets(&path, &[(vec!["a b".into()], "other".into())]).unwrap();
        assert_eq!(mode(&path), 0o600);
        assert!(!partial.exists());
        assert_eq!(read_secrets(&path, 1).unwrap(), [(vec!["a b".to_string()], "other".to_string())]);
        assert!(read_secrets(&path, 2).unwrap_err().damaged);
        fs::remove_dir_all(dir).unwrap();
    }
}
