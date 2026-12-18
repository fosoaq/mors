//! The broker against a stand-in for Microsoft, Xbox Live and Minecraft on this computer.

use super::*;
use mors_core::proxy::Proxy;
use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::Mutex,
};

const UUID: &str = "0123456789abcdef0123456789abcdef";

/// What the services know: which tokens work, and who asked for what.
#[derive(Default)]
struct Services {
    /// The refresh token Microsoft takes next (each works once), with the app it is for.
    refresh: (String, String),
    renewals: u32,
    /// The Minecraft tokens that work.
    tokens: Vec<String>,
    name: String,
    /// Xbox Live's own refusal.
    xerr: Option<u64>,
    paths: Vec<String>,
}

type Known = Arc<Mutex<Services>>;

fn serve(mut s: TcpStream, known: &Known) {
    let mut head = Vec::new();
    let mut b = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read_exact(&mut b).is_err() {
            return;
        }
        head.push(b[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let value = |name: &str| {
        head.lines()
            .find_map(|l| l.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_owned()))
    };
    let mut body = vec![0; value("content-length").map_or(0, |v| v.parse().unwrap())];
    s.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    let path = head.split(' ').nth(1).unwrap().to_owned();
    let mut k = known.lock().unwrap();
    k.paths.push(path.clone());
    let (status, answer) = match path.as_str() {
        "/token" => {
            let form = |name: &str| {
                body.split('&').find_map(|p| p.strip_prefix(&format!("{name}=")).map(str::to_owned)).unwrap()
            };
            if form("client_id") == "nobody" {
                (400, json!({ "error": "unauthorized_client" }))
            } else if (form("client_id"), form("refresh_token")) == (k.refresh.0.clone(), k.refresh.1.clone()) {
                k.renewals += 1;
                k.refresh.1 = format!("refresh{}", k.renewals);
                (200, json!({ "access_token": "ms", "refresh_token": k.refresh.1 }))
            } else {
                (400, json!({ "error": "invalid_grant" }))
            }
        }
        "/xbox" => (200, json!({ "Token": "user" })),
        "/xsts" => match k.xerr {
            Some(code) => (401, json!({ "XErr": code })),
            None => (200, json!({ "Token": "xsts", "DisplayClaims": { "xui": [{ "uhs": "hash" }] } })),
        },
        "/authentication/login_with_xbox" => {
            assert!(body.contains("XBL3.0 x=hash;xsts"));
            let token = format!("mc{}", k.renewals);
            k.tokens.push(token.clone());
            (200, json!({ "access_token": token, "expires_in": 86400 }))
        }
        "/minecraft/profile" => {
            let token = value("authorization").unwrap().strip_prefix("Bearer ").unwrap().to_owned();
            if k.tokens.contains(&token) { (200, json!({ "id": UUID, "name": k.name })) } else { (401, Value::Null) }
        }
        _ => (404, Value::Null),
    };
    let answer = answer.to_string();
    let _ = write!(s, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
}

struct Here {
    dir: PathBuf,
    shared: Shared,
    to: Endpoints,
    known: Known,
}

impl Here {
    fn new(name: &str) -> Here {
        let dir = std::env::temp_dir().join(format!("mors-broker-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let known: Known = Arc::new(Mutex::new(Services {
            refresh: ("app-1".into(), "first".into()),
            name: "Steve".into(),
            ..Default::default()
        }));
        let k = known.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                serve(s, &k);
            }
        });
        let to = Endpoints {
            microsoft: format!("{at}/token"),
            microsoft_legacy: format!("{at}/token"),
            xbox: format!("{at}/xbox"),
            xsts: format!("{at}/xsts"),
            minecraft: at,
        };
        Here { shared: Shared::at(&dir), dir, to, known }
    }

    fn broker(&self) -> Broker<'_> {
        Broker { shared: &self.shared, cli: None, to: self.to.clone() }
    }

    fn know(&self) -> std::sync::MutexGuard<'_, Services> {
        self.known.lock().unwrap()
    }

    fn only(&self) -> Account {
        let all = self.shared.accounts().unwrap().list;
        assert_eq!(all.len(), 1);
        all[0].clone()
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// `{"exp":<t>}` as a token says it.
fn jwt(t: u64) -> String {
    const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let json = format!("{{\"exp\":{t}}}");
    let part: String = json
        .as_bytes()
        .chunks(3)
        .flat_map(|c| {
            let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
            (0..=c.len()).map(move |i| CHARS[(n >> (18 - 6 * i) & 63) as usize] as char)
        })
        .collect();
    format!("head.{part}.sign")
}

#[test]
fn pasted_account_exports_are_detected_without_an_app_id() {
    let refresh = "M.C512_BAY.0.U.MsaArtifacts.sample";
    assert!(
        matches!(credential(&format!("Player:{refresh}")).unwrap(), Credential::Refresh(token) if token == refresh)
    );
    assert!(
        matches!(credential("Bearer eyJheader.payload.signature").unwrap(), Credential::Access(token) if token == "eyJheader.payload.signature")
    );
    assert!(
        matches!(credential(r#"{"refresh_token":"M.C512_BAY.sample"}"#).unwrap(), Credential::Refresh(token) if token == "M.C512_BAY.sample")
    );
}

#[test]
fn cookie_exports_keep_only_microsoft_login_cookies() {
    let text = concat!(
        "# Netscape HTTP Cookie File\n",
        ".login.live.com\tTRUE\t/\tTRUE\t0\t__Host-MSAAUTHP\t11-M.Csample\n",
        ".xboxlive.com\tTRUE\t/\tTRUE\t0\t_abck\tshould-not-leave\n",
    );
    let header = cookie_header(text).unwrap();
    assert!(header.contains("__Host-MSAAUTHP=11-M.Csample"));
    assert!(!header.contains("should-not-leave"));
}

fn say(f: Fail) -> String {
    f.into()
}

#[test]
fn an_access_token_is_asked_about_and_kept() {
    let h = Here::new("access");
    let until = now() + 5000;
    let token = jwt(until);
    assert!(matches!(h.broker().add_access(&token), Err(Fail::Ended(_))), "Minecraft does not know it");
    assert!(h.shared.accounts().unwrap().list.is_empty());
    h.know().tokens.push(token.clone());
    let a = h.broker().add_access(&format!(" {token}\n")).unwrap();
    assert_eq!((a.id.as_str(), a.name.as_str(), a.expires), (&*format!("token:{UUID}"), "Steve", Some(until)));
    let s = h.broker().session(&a.id).unwrap();
    assert!(s.token == token && s.uuid == UUID && s.name == "Steve");
    // Renamed meanwhile; then the token ends.
    h.know().name = "Alex".into();
    assert_eq!(h.broker().check(&a.id).unwrap(), "Alex");
    h.know().tokens.clear();
    assert!(matches!(h.broker().check(&a.id), Err(Fail::Ended(_))));
    assert!(h.only().ended);
    assert!(matches!(h.broker().session(&a.id), Err(Fail::Ended(_))));
    assert_eq!(h.broker().remove(&a.id).unwrap(), "Alex");
    assert_eq!(h.shared.token(&a.id).unwrap(), None);
    for bad in ["", "two words", "t\u{e9}"] {
        assert!(h.broker().add_access(bad).is_err());
    }
    assert!(matches!(h.broker().add_access(&jwt(now() - 5)), Err(Fail::Ended(_))));
}

#[test]
fn a_refresh_token_is_renewed_only_when_needed_and_the_new_one_kept() {
    let h = Here::new("refresh");
    let a = h.broker().add_refresh("app-1", "first").unwrap();
    assert_eq!(a.kind, AccountKind::Refresh { app: "app-1".into() });
    assert_eq!(h.shared.accounts().unwrap().last_app.as_deref(), Some("app-1"));
    assert_eq!(h.shared.token(&a.id).unwrap().as_deref(), Some("refresh1"));
    assert_eq!(h.broker().session(&a.id).unwrap().token, "mc1");
    assert_eq!(h.know().renewals, 1, "the Minecraft token still lasts");
    // It runs out; several ask at once, and the token works only once.
    h.shared.set_token(&session_key(&a.id), Some(&format!("{} mc1", now() + 5))).unwrap();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| assert_eq!(h.broker().session(&a.id).unwrap().token, "mc2"));
        }
    });
    assert_eq!(h.know().renewals, 2);
    assert_eq!(h.shared.token(&a.id).unwrap().as_deref(), Some("refresh2"));
    // Minecraft took the token back early: the check renews it.
    h.know().tokens.clear();
    assert_eq!(h.broker().check(&a.id).unwrap(), "Steve");
    assert_eq!(h.shared.token(&a.id).unwrap().as_deref(), Some("refresh3"));
    // Signed out everywhere.
    h.know().refresh.1 = "other".into();
    h.shared.set_token(&session_key(&a.id), None).unwrap();
    assert!(matches!(h.broker().session(&a.id), Err(Fail::Ended(_))));
    assert!(h.only().ended);
}

#[test]
fn the_new_refresh_token_is_kept_even_when_the_rest_fails() {
    let h = Here::new("rotated");
    let a = h.broker().add_refresh("app-1", "first").unwrap();
    h.shared.set_token(&session_key(&a.id), None).unwrap();
    h.know().xerr = Some(2148916235);
    let said = say(h.broker().session(&a.id).err().unwrap());
    assert!(said.contains("country"), "{said}");
    assert_eq!(h.shared.token(&a.id).unwrap().as_deref(), Some("refresh2"));
    assert!(!h.only().ended, "that was not the sign-in's end");
    h.know().xerr = None;
    assert_eq!(h.broker().session(&a.id).unwrap().token, "mc3");
}

#[test]
fn another_apps_token_needs_its_app() {
    let h = Here::new("app");
    for app in ["app-2", "nobody", "", "no/app"] {
        assert_eq!(h.broker().add_refresh(app, "first").err(), Some(Fail::NeedsApp), "{app}");
    }
    assert!(h.shared.accounts().unwrap().list.is_empty());
    assert_eq!(h.shared.accounts().unwrap().last_app, None);
}

#[test]
fn sign_in_never_goes_through_the_proxy() {
    // Proxies sold for games commonly refuse Microsoft's addresses: a dead one in use changes nothing.
    let h = Here::new("proxy");
    h.know().tokens.push("t".into());
    h.broker().add_access("t").unwrap();
    let id = h.only().id;
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    h.shared
        .edit_proxies(|all| {
            let id = all.add(Proxy::parse(&format!("127.0.0.1:{gone}:bob:secret")).unwrap());
            (all.current, all.on) = (Some(id), true);
        })
        .unwrap();
    h.know().paths.clear();
    h.broker().check(&id).unwrap();
    assert!(!h.know().paths.is_empty(), "the check was asked of the endpoints");
    assert!(!h.only().ended);
}

fn ms(name: &str, uuid: &str, selected: bool, state: &str) -> cli::Account {
    cli::Account {
        name: name.into(),
        uuid: uuid.into(),
        selected,
        authentication: cli::Authentication { state: state.into(), message: String::new() },
    }
}

#[test]
fn the_programs_accounts_are_in_the_list() {
    let h = Here::new("merge");
    h.shared
        .add_account(
            Account {
                id: "offline:Me".into(),
                name: "Me".into(),
                uuid: None,
                kind: AccountKind::Offline,
                expires: None,
                ended: false,
                proxy: None,
            },
            None,
        )
        .unwrap();
    merge_microsoft(&h.shared, &[ms("A", "0A-0b", false, "ready"), ms("B", "0c", true, "expired")]).unwrap();
    let all = h.shared.accounts().unwrap();
    assert_eq!(
        all.list.iter().map(|a| (a.id.as_str(), a.ended)).collect::<Vec<_>>(),
        [("offline:Me", false), ("ms:0a0b", false), ("ms:0c", true)]
    );
    assert_eq!(all.current.as_deref(), Some("ms:0c"));
    merge_microsoft(&h.shared, &[ms("A2", "0A-0b", true, "ready")]).unwrap();
    let all = h.shared.accounts().unwrap();
    assert_eq!(all.list.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Me", "A2"]);
    assert_eq!(all.current.as_deref(), Some("ms:0a0b"));
}

#[test]
fn the_page_opens_without_otc_query_parameter() {
    assert_eq!(with_code("https://www.microsoft.com/link", "AB12"), "https://www.microsoft.com/link");
    assert_eq!(with_code("https://microsoft.com/link/", "AB12"), "https://microsoft.com/link");
    assert_eq!(with_code("https://login.example/device", "AB12"), "https://login.example/device");
}

#[test]
fn a_token_says_when_it_runs_out() {
    assert_eq!(expiry(&jwt(1_900_000_000)), Some(1_900_000_000));
    assert_eq!(expiry("opaque"), None);
    assert_eq!(expiry("a.b!.c"), None);
}

// ---- the whole command, with a script in the place of Horizon's program

/// What the other process of a test does: this test program, as the broker with `MORS_TEST_BROKER`.
#[test]
fn as_the_broker() {
    let Ok(line) = std::env::var("MORS_TEST_BROKER") else { return };
    let home = Home::locate();
    println!();
    match run(&broker(&home), &line.split(' ').collect::<Vec<_>>()) {
        Ok(()) => {}
        Err(f) => println!("failed {}", say(f)),
    }
}

#[cfg(unix)]
fn program(name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("mors-broker-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let script = dir.join("program");
    let session = dir.join("session.json");
    fs::write(
        &script,
        format!(
            r#"#!/bin/sh
case "$1 $2" in
"account list") echo '{{"accounts":[{{"name":"Steve","uuid":"{UUID}","selected":true,"authentication":{{"state":"ready"}}}}]}}' ;;
"account session")
  echo '{{"name":"Steve","uuid":"{UUID}","access_token":"mc-token"}}' > '{file}'
  echo '{{"session_file":"{file}"}}' ;;
"account sign-in")
  echo 'To sign in, open https://www.microsoft.com/link in a browser and enter the code AB12CD34' >&2
  [ -e '{wait}' ] && exec sleep 30
  echo 'Signed in as Steve.' ;;
*) echo "error: not asked for: $*" >&2; exit 1 ;;
esac
"#,
            file = session.display(),
            wait = dir.join("wait").display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        dir.join("state.json"),
        json!({ "cli": { "version": "x", "sha256": "x", "program": script }, "client": null }).to_string(),
    )
    .unwrap();
    dir
}

#[cfg(unix)]
fn as_game(dir: &std::path::Path, line: &str, stdin: &str) -> String {
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "broker::tests::as_the_broker", "--nocapture"])
        .env("MORS_TEST_BROKER", line)
        .env("MORS_LAUNCHER_HOME", dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // Held open, as the game holds it.
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(stdin.as_bytes()).unwrap();
    let mut out = String::new();
    child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    drop(pipe);
    assert!(child.wait().unwrap().success());
    out
}

#[cfg(unix)]
#[test]
fn the_game_signs_in_and_gets_its_session() {
    let dir = program("command");
    let out = as_game(&dir, "sign-in", "");
    assert!(out.contains("\ncode https://www.microsoft.com/link AB12CD34\n"), "{out}");
    assert!(out.contains(&format!("\nid ms:{UUID}\ndone Steve\n")), "{out}");
    let out = as_game(&dir, &format!("session ms:{UUID}"), "");
    assert!(out.contains(&format!("\nname Steve\nuuid {UUID}\ntoken mc-token\n")), "{out}");
    assert!(!dir.join("session.json").exists(), "read once");
    assert!(as_game(&dir, "accounts", "").contains(&format!("\naccount ms:{UUID} Steve\n")));
    assert!(as_game(&dir, "nonsense", "").contains("\nfailed broker accounts"));
    // The player gives up: the program that waits for the code is stopped.
    fs::write(dir.join("wait"), "").unwrap();
    let started = std::time::Instant::now();
    assert!(as_game(&dir, "sign-in", "cancel\n").contains("\nfailed Sign-in cancelled.\n"));
    assert!(started.elapsed() < Duration::from_secs(15));
    fs::remove_dir_all(dir).unwrap();
}
