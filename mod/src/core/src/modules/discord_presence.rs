//! Discord Presence: what you play shown in your Discord profile: two lines with placeholders.
//! Mors has no Discord application of its own: make one on Discord's developer portal (its name
//! is what Discord shows) and give its ID. Nothing is sent that names the server or the player
//! unless a line asks for it.
//!
//! The talk with the Discord app running here is its local socket (a pipe on Windows): frames of
//! an opcode, a length and JSON; a handshake with the ID, then `SET_ACTIVITY`. It runs on its
//! own thread; closing the connection takes the activity down.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::io::{self, Read, Write};
use std::sync::mpsc;
use std::time::Duration;

pub const ID: &str = "discord_presence";

pub fn info() -> Info {
    Info::new(ID, "Discord Presence", Category::Client, "Shows what you play in your Discord profile.")
        .safe()
        .setting(
            Setting::text("app_id", "Application ID", "")
                .help("From Discord's developer portal; its name is the game shown."),
        )
        .setting(
            Setting::text("line1", "First line", "Playing with Mors")
                .help("{server} {dimension} {player} {modules} {version}"),
        )
        .setting(Setting::text("line2", "Second line", "{dimension}"))
        .setting(Setting::bool("time", "Show the time played", true))
}

/// What the placeholders stand for.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub server: String,
    pub dimension: String,
    pub player: String,
    pub modules: usize,
}

/// A line with its placeholders filled, as Discord takes one: 2 to 128 characters, or none.
pub fn line(template: &str, f: &Facts) -> Option<String> {
    let dimension = f.dimension.trim_start_matches("minecraft:").replace('_', " ");
    let values = [
        ("{modules}", f.modules.to_string()),
        ("{version}", crate::runtime::VERSION.to_owned()),
        ("{dimension}", dimension),
        ("{server}", f.server.clone()),
        ("{player}", f.player.clone()),
    ];
    // One pass: what a server calls itself is never read as a placeholder.
    let mut filled = String::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        filled.push_str(&rest[..at]);
        rest = &rest[at..];
        match values.iter().find(|(key, _)| rest.starts_with(key)) {
            Some((key, value)) => {
                filled.push_str(value);
                rest = &rest[key.len()..];
            }
            None => {
                filled.push('{');
                rest = &rest[1..];
            }
        }
    }
    filled.push_str(rest);
    let out: String = filled.trim().chars().take(128).collect();
    (out.chars().count() >= 2).then_some(out)
}

/// A Discord application's ID: digits only.
pub fn app_id(text: &str) -> Option<&str> {
    let t = text.trim();
    ((15..=22).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit())).then_some(t)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    pub details: Option<String>,
    pub state: Option<String>,
    /// Seconds since 1970 the play started.
    pub start: Option<u64>,
}

fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `SET_ACTIVITY` command's JSON.
pub fn set_activity(a: &Activity, pid: u32, nonce: u64) -> String {
    let mut fields = Vec::new();
    if let Some(d) = &a.details {
        fields.push(format!("\"details\":{}", quoted(d)));
    }
    if let Some(s) = &a.state {
        fields.push(format!("\"state\":{}", quoted(s)));
    }
    if let Some(t) = a.start {
        fields.push(format!("\"timestamps\":{{\"start\":{t}}}"));
    }
    format!(
        "{{\"cmd\":\"SET_ACTIVITY\",\"args\":{{\"pid\":{pid},\"activity\":{{{}}}}},\"nonce\":\"{nonce}\"}}",
        fields.join(",")
    )
}

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
/// A reply longer than this is not Discord's.
const MOST: u32 = 1 << 16;

fn send(to: &mut impl Write, opcode: u32, json: &str) -> io::Result<()> {
    let mut frame = Vec::with_capacity(8 + json.len());
    frame.extend(opcode.to_le_bytes());
    frame.extend((json.len() as u32).to_le_bytes());
    frame.extend(json.as_bytes());
    to.write_all(&frame)
}

fn receive(from: &mut impl Read) -> io::Result<(u32, String)> {
    let mut head = [0u8; 8];
    from.read_exact(&mut head)?;
    let opcode = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
    if len > MOST {
        return Err(io::Error::other("an oversized reply"));
    }
    let mut body = vec![0; len as usize];
    from.read_exact(&mut body)?;
    Ok((opcode, String::from_utf8_lossy(&body).into_owned()))
}

/// A command sent and its reply read; a close from Discord is an error with its reason.
fn ask(pipe: &mut (impl Read + Write), opcode: u32, json: &str) -> io::Result<()> {
    send(pipe, opcode, json)?;
    let (reply, body) = receive(pipe)?;
    if reply == CLOSE || body.contains("\"evt\":\"ERROR\"") {
        return Err(io::Error::other(body.chars().take(200).collect::<String>()));
    }
    Ok(())
}

#[cfg(unix)]
mod ipc {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};

    pub type Pipe = UnixStream;

    /// Where a Discord app may have its socket.
    fn folders() -> Vec<PathBuf> {
        let roots: Vec<PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .chain([PathBuf::from("/tmp")])
            .collect();
        // Flatpak's and Snap's keep theirs a folder down.
        roots.iter().flat_map(|r| ["", "app/com.discordapp.Discord", "snap.discord"].map(|s| r.join(s))).collect()
    }

    unsafe extern "C" {
        safe fn getuid() -> u32;
    }

    /// A socket of this user's own, in a folder of theirs or the system's. `/tmp` is open to
    /// everyone on the machine: another user's socket there would be told what we play.
    pub fn ours(path: &Path, me: u32) -> bool {
        let socket = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket() && m.uid() == me);
        socket && path.parent().and_then(|p| std::fs::metadata(p).ok()).is_some_and(|m| m.uid() == me || m.uid() == 0)
    }

    /// The user at the other end of a connected socket: who is really listening, whatever the
    /// path has become since it was looked at.
    #[cfg(target_os = "linux")]
    pub fn peer(pipe: &UnixStream) -> Option<u32> {
        /// `struct ucred`.
        #[repr(C)]
        #[derive(Default)]
        struct Credentials {
            pid: i32,
            uid: u32,
            gid: u32,
        }
        const SOL_SOCKET: i32 = 1;
        const SO_PEERCRED: i32 = 17;
        unsafe extern "C" {
            fn getsockopt(socket: i32, level: i32, name: i32, value: *mut Credentials, len: *mut u32) -> i32;
        }
        let mut got = Credentials::default();
        let full = std::mem::size_of::<Credentials>() as u32;
        let mut len = full;
        // SAFETY: the descriptor is open, and `value` has the `len` bytes the call may write.
        let done = unsafe { getsockopt(pipe.as_raw_fd(), SOL_SOCKET, SO_PEERCRED, &mut got, &mut len) };
        (done == 0 && len == full).then_some(got.uid)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn peer(pipe: &UnixStream) -> Option<u32> {
        unsafe extern "C" {
            fn getpeereid(socket: i32, uid: *mut u32, gid: *mut u32) -> i32;
        }
        let (mut uid, mut gid) = (0, 0);
        // SAFETY: the descriptor is open, and both pointers are to a `uid_t` / `gid_t`.
        let done = unsafe { getpeereid(pipe.as_raw_fd(), &mut uid, &mut gid) };
        (done == 0).then_some(uid)
    }

    pub fn open_in(folder: &Path) -> Option<Pipe> {
        (0..10)
            .map(|i| folder.join(format!("discord-ipc-{i}")))
            .filter(|p| ours(p, getuid()))
            // Nothing is said before the listener itself is known to be this user's.
            .find_map(|p| UnixStream::connect(p).ok().filter(|c| peer(c) == Some(getuid())))
    }

    pub fn open() -> Option<Pipe> {
        let pipe = folders().iter().find_map(|f| open_in(f))?;
        let wait = Some(std::time::Duration::from_secs(5));
        pipe.set_read_timeout(wait).ok()?;
        pipe.set_write_timeout(wait).ok()?;
        Some(pipe)
    }
}

#[cfg(windows)]
mod ipc {
    use std::os::windows::fs::OpenOptionsExt;

    pub type Pipe = std::fs::File;

    /// `SECURITY_IDENTIFICATION`: whoever holds the pipe may learn who asks, never act as them.
    /// Pipe names are the machine's, and who serves one isn't checked here (that takes the
    /// Windows API): another user of the same PC could take the name first and read the activity.
    const IDENTIFY_ONLY: u32 = 0x0001_0000;

    pub fn open() -> Option<Pipe> {
        (0..10).find_map(|i| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .security_qos_flags(IDENTIFY_ONLY)
                .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                .ok()
        })
    }
}

/// How the connection is doing, for the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Shown,
    NoDiscord,
    Refused(String),
}

/// Keeps `wanted` shown over `pipe` until the channel closes.
fn serve(
    mut pipe: impl Read + Write,
    id: &str,
    wanted: &mpsc::Receiver<Activity>,
    first: Activity,
    status: &mpsc::Sender<Status>,
) -> io::Result<()> {
    ask(&mut pipe, HANDSHAKE, &format!("{{\"v\":1,\"client_id\":{}}}", quoted(id)))?;
    let mut activity = first;
    let mut nonce = 0;
    loop {
        nonce += 1;
        ask(&mut pipe, FRAME, &set_activity(&activity, std::process::id(), nonce))?;
        let _ = status.send(Status::Shown);
        let Ok(next) = wanted.recv() else { return Ok(()) };
        activity = next;
        // Only the newest of what waited.
        while let Ok(newer) = wanted.try_recv() {
            activity = newer;
        }
    }
}

/// The connection's thread, as the game sees it. Dropped, it closes and Discord takes the
/// activity down.
pub struct Link {
    to: mpsc::Sender<Activity>,
    from: mpsc::Receiver<Status>,
    pub id: String,
}

impl Link {
    pub fn open(id: &str, first: Activity) -> Self {
        let (to, wanted) = mpsc::channel::<Activity>();
        let (status, from) = mpsc::channel();
        let owned = id.to_owned();
        std::thread::spawn(move || {
            let mut activity = first;
            loop {
                let said = match ipc::open() {
                    None => Status::NoDiscord,
                    Some(pipe) => match serve(pipe, &owned, &wanted, activity.clone(), &status) {
                        Ok(()) => return,
                        Err(e) => Status::Refused(e.to_string()),
                    },
                };
                let _ = status.send(said);
                // Again in a while (Discord started later, or restarted), unless dropped.
                match wanted.recv_timeout(Duration::from_secs(30)) {
                    Ok(next) => activity = next,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self { to, from, id: id.to_owned() }
    }

    pub fn show(&self, activity: Activity) {
        let _ = self.to.send(activity);
    }

    /// What the thread said since last asked.
    pub fn status(&self) -> Option<Status> {
        self.from.try_iter().last()
    }
}

#[derive(Default)]
pub struct State {
    pub link: Option<Link>,
    /// What was last asked to be shown, and the ticks before it may change again.
    pub shown: Activity,
    pub wait: u32,
    pub ticks: u64,
    /// When this play started (seconds since 1970).
    pub since: Option<u64>,
    /// The last status told to the player.
    pub told: Option<Status>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_ids_and_the_command() {
        let f = Facts {
            server: "play.{player}.net".into(),
            dimension: "minecraft:the_nether".into(),
            player: "Bo".into(),
            modules: 3,
        };
        assert_eq!(line("{dimension}, {modules} on", &f).as_deref(), Some("the nether, 3 on"));
        assert_eq!(line("{server} {nope} {", &f).as_deref(), Some("play.{player}.net {nope} {"));
        assert_eq!(line("x", &f), None);
        assert_eq!(line(&"a".repeat(200), &f).map(|l| l.len()), Some(128));
        assert_eq!(app_id(" 123456789012345678 "), Some("123456789012345678"));
        assert_eq!(app_id("abc"), None);
        let a = Activity { details: Some("say \"hi\"\n".into()), state: None, start: Some(5) };
        assert_eq!(
            set_activity(&a, 7, 1),
            r#"{"cmd":"SET_ACTIVITY","args":{"pid":7,"activity":{"details":"say \"hi\"\u000a","timestamps":{"start":5}}},"nonce":"1"}"#
        );
    }

    #[cfg(unix)]
    #[test]
    fn talks_to_a_discord() {
        use std::os::unix::net::UnixListener;
        // Short: a socket's path has little room.
        let folder = std::path::PathBuf::from(format!("/tmp/mors-ipc-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let listener = UnixListener::bind(folder.join("discord-ipc-3")).unwrap();
        let discord = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            for _ in 0..3 {
                got.push(receive(&mut c).unwrap());
                send(&mut c, FRAME, "{\"cmd\":\"DISPATCH\"}").unwrap();
            }
            got
        });
        use std::os::unix::fs::MetadataExt;
        let me = std::fs::metadata(&folder).unwrap().uid();
        let socket = folder.join("discord-ipc-3");
        // Another user's socket, a link to one and a plain file are all passed by.
        assert!(ipc::ours(&socket, me) && !ipc::ours(&socket, me + 1));
        std::os::unix::fs::symlink(&socket, folder.join("discord-ipc-0")).unwrap();
        std::fs::write(folder.join("discord-ipc-1"), "").unwrap();
        assert!(!ipc::ours(&folder.join("discord-ipc-0"), me) && !ipc::ours(&folder.join("discord-ipc-1"), me));
        let pipe = ipc::open_in(&folder).unwrap();
        assert_eq!(ipc::peer(&pipe), Some(me));
        let (to, wanted) = mpsc::channel();
        let (status, said) = mpsc::channel();
        to.send(Activity { state: Some("second".into()), ..Default::default() }).unwrap();
        drop(to);
        serve(pipe, "42", &wanted, Activity { state: Some("first".into()), ..Default::default() }, &status).unwrap();
        let got = discord.join().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(got[0], (HANDSHAKE, "{\"v\":1,\"client_id\":\"42\"}".to_owned()));
        assert!(got[1].1.contains("first") && got[2].1.contains("second"));
        assert_eq!(said.try_iter().count(), 2);
    }
}
