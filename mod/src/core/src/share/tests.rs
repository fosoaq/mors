//! The folder as two programs use it: formats, the lock, what a crash leaves, the proxy that never
//! turns into a direct connection, profiles, and taking over the older files.

use super::{files::BRIEF, *};
use crate::profile::HEADER;
use std::{fs, process::Command, thread, time::Duration};

/// A folder of its own for each test, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("mors-share-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn shared(&self) -> Shared {
        Shared::at(self.0.join("shared"))
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn offline(name: &str) -> Account {
    Account {
        id: format!("offline:{name}"),
        name: name.into(),
        uuid: None,
        kind: AccountKind::Offline,
        expires: None,
        ended: false,
        proxy: None,
    }
}

fn text(s: &Shared, name: &str) -> String {
    s.profiles().unwrap().into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}")).text
}

fn names(s: &Shared) -> Vec<String> {
    s.profiles().unwrap().into_iter().map(|p| p.name).collect()
}

// ---- accounts

#[test]
fn accounts_round_trip_and_keep_a_newer_mors_lines() {
    let f = Folder::new("accounts");
    let s = f.shared();
    assert_eq!(s.accounts().unwrap(), Accounts::default());
    let refresh = Account {
        id: "token:0a".into(),
        name: "Имя с пробелом".into(),
        uuid: Some("0a".into()),
        kind: AccountKind::Refresh { app: "an app - id".into() },
        expires: Some(1_800_000_000),
        ended: true,
        proxy: Some("socks5-1.2.3.4:1080".into()),
    };
    s.add_account(refresh.clone(), Some("M.C5 token")).unwrap();
    s.add_account(offline("Steve"), None).unwrap();
    s.edit_accounts(|a| (a.current, a.last_app) = (Some("token:0a".into()), Some("x".into()))).unwrap();
    let list = f.read("shared/accounts.list");
    assert!(!list.contains("C5"), "no token in the list");
    f.write("shared/accounts.list", &format!("{list}account a b c\nnews 1 2\n"));
    s.edit_accounts(|a| a.list[1].name = "Alex".into()).unwrap();
    assert!(f.read("shared/accounts.list").ends_with("account a b c\nnews 1 2\n"));
    let all = s.accounts().unwrap();
    assert_eq!(all.list[0], refresh);
    assert_eq!((all.current.as_deref(), all.last_app.as_deref()), (Some("token:0a"), Some("x")));
    assert_eq!(s.token("token:0a").unwrap().as_deref(), Some("M.C5 token"));
    s.set_token(&session_key("token:0a"), Some("9 session")).unwrap();
    // Taken off the list: not the current one any more, and its tokens are gone.
    s.edit_accounts(|a| a.list.remove(0)).unwrap();
    assert_eq!(s.accounts().unwrap().current, None);
    assert!(!f.read("shared/private/accounts.list").contains("token"));
}

#[test]
fn per_account_proxies_stay_isolated_persist_and_fail_closed() {
    let f = Folder::new("per-account-proxy");
    let s = f.shared();
    // Legacy 7-word account line reads with proxy: None.
    f.write("shared/accounts.list", "# mors accounts 1\naccount offline:Legacy offline - - ready Legacy\n");
    let loaded = s.accounts().unwrap();
    assert_eq!(loaded.list.len(), 1);
    assert_eq!(loaded.list[0].proxy, None);

    s.add_account(offline("Alice"), None).unwrap();
    s.add_account(offline("Bob"), None).unwrap();
    let p_a = Proxy::parse("socks5://user:pw1@10.0.0.1:1080").unwrap();
    let p_b = Proxy::parse("http://user:pw2@10.0.0.2:8080").unwrap();
    let (id_a, id_b) = s.edit_proxies(|all| (all.add(p_a.clone()), all.add(p_b.clone()))).unwrap();

    s.set_account_proxy("offline:Alice", Some(&id_a)).unwrap();
    s.set_account_proxy("offline:Bob", None).unwrap();
    assert_eq!(s.proxy_for_account(Some("offline:Alice")).unwrap().as_ref(), Some(&p_a));
    assert_eq!(s.proxy_for_account(Some("offline:Bob")).unwrap(), None);

    // Re-adding Alice (e.g. token refresh / MS merge) preserves her bound proxy.
    s.add_account(offline("Alice"), None).unwrap();
    assert_eq!(s.proxy_for_account(Some("offline:Alice")).unwrap().as_ref(), Some(&p_a));

    // Switching Bob to proxy B never changes Alice.
    s.set_account_proxy("offline:Bob", Some(&id_b)).unwrap();
    assert_eq!(s.proxy_for_account(Some("offline:Alice")).unwrap().as_ref(), Some(&p_a));
    assert_eq!(s.proxy_for_account(Some("offline:Bob")).unwrap().as_ref(), Some(&p_b));

    // Removing proxy A causes Alice to fail closed (never leaks direct) while Bob keeps working.
    s.edit_proxies(|all| all.list.retain(|e| e.id != id_a)).unwrap();
    assert!(s.proxy_for_account(Some("offline:Alice")).is_err());
    assert_eq!(s.proxy_for_account(Some("offline:Bob")).unwrap().as_ref(), Some(&p_b));
}

#[test]
fn many_at_once_lose_nothing() {
    let f = Folder::new("threads");
    let s = f.shared();
    thread::scope(|scope| {
        for n in 0..8 {
            let s = &s;
            scope.spawn(move || {
                for i in 0..10 {
                    s.add_account(offline(&format!("a{n}_{i}")), Some("t")).unwrap();
                }
            });
        }
    });
    assert_eq!(s.accounts().unwrap().list.len(), 80);
    assert_eq!(s.token("offline:a7_9").unwrap().as_deref(), Some("t"));
}

const ROLE: &str = "MORS_SHARE_TEST_ROLE";

/// What the other process of a test does: this same test program, asked for this one test.
#[test]
fn other_process() {
    let Ok(role) = std::env::var(ROLE) else { return };
    let s = Shared::at(std::env::var_os("MORS_SHARE_TEST_DIR").unwrap());
    match role.split_once(' ') {
        Some(("add", who)) => {
            for i in 0..20 {
                s.edit_accounts(|a| a.list.push(offline(&format!("{who}_{i}")))).unwrap();
            }
        }
        Some(("die", _)) => {
            let _lock = s.lock(WAIT).unwrap();
            fs::write(s.dir.join(".mors-new"), "half a fi").unwrap();
            std::process::abort();
        }
        Some(("migrate", from)) => s.migrate(Path::new(from)).unwrap(),
        _ => panic!("{role}"),
    }
}

fn process(s: &Shared, role: &str) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "share::tests::other_process"])
        .env(ROLE, role)
        .env("MORS_SHARE_TEST_DIR", &s.dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn two_programs_lose_nothing() {
    let f = Folder::new("processes");
    let s = f.shared();
    let all: Vec<_> = ["x", "y", "z"].iter().map(|n| process(&s, &format!("add {n}"))).collect();
    for mut p in all {
        assert!(p.wait().unwrap().success());
    }
    assert_eq!(s.accounts().unwrap().list.len(), 60);
}

#[test]
fn a_program_that_dies_with_the_lock_leaves_no_trouble() {
    let f = Folder::new("dies");
    let s = f.shared();
    s.add_account(offline("Steve"), None).unwrap();
    assert!(!process(&s, "die now").wait().unwrap().success());
    s.add_account(offline("Alex"), None).unwrap();
    assert_eq!(s.accounts().unwrap().list.len(), 2);
    assert!(!s.dir.join(".mors-new").exists());
}

#[test]
fn a_stuck_holder_is_an_error_not_a_wait_for_ever() {
    let f = Folder::new("stuck");
    let s = f.shared();
    let held = s.lock(WAIT).unwrap();
    assert_eq!(s.lock(BRIEF).err().as_deref(), Some(files::BUSY));
    drop(held);
    assert!(s.lock(BRIEF).is_ok());
    let _renewing = s.hold("renew", WAIT).unwrap();
    assert!(s.lock(BRIEF).is_ok(), "a lock of another name is another lock");
}

#[test]
fn the_stamp_moves_with_every_change() {
    let f = Folder::new("stamp");
    let s = f.shared();
    let mut seen = vec![s.stamp()];
    let mut moved = |what: &str| {
        let now = s.stamp();
        assert_eq!(now, s.stamp());
        assert!(!seen.contains(&now), "{what}");
        seen.push(now);
    };
    // The same length each time, one right after the other.
    for name in ["aaa", "bbb", "ccc"] {
        s.edit_accounts(|a| a.list = vec![offline(name)]).unwrap();
        moved(name);
    }
    s.edit_friends(|all| all.push(Friend { name: "Notch".into(), uuid: None })).unwrap();
    moved("friends");
    s.write_profile("A", HEADER).unwrap();
    moved("profile");
    s.use_profile("A").unwrap();
    moved("choice");
    s.use_profile("A").unwrap();
    moved("the same choice again");
    s.save_hud("A", "# mors-hud 2\n").unwrap();
    moved("hud");
    s.accounts().unwrap();
    s.profiles().unwrap();
    assert_eq!(s.stamp(), *seen.last().unwrap(), "reading changes nothing");
}

// ---- proxies: an error, never a direct connection

fn with_proxy(f: &Folder) -> Shared {
    let s = f.shared();
    s.edit_proxies(|all| {
        let id = all.add(Proxy::parse("socks5://bob:secret@203.0.113.7:1080").unwrap());
        (all.current, all.on) = (Some(id), true);
    })
    .unwrap();
    s
}

#[test]
fn the_proxy_in_use_has_its_password_and_the_list_has_not() {
    let f = Folder::new("proxy");
    let s = f.shared();
    assert_eq!(s.proxy_in_use(), Ok(None), "no folder, no proxy");
    let s2 = with_proxy(&f);
    assert_eq!(s2.proxy_in_use().unwrap().unwrap().password, "secret");
    assert!(!f.read("shared/proxies.list").contains("secret"));
    s.edit_proxies(|all| all.on = false).unwrap();
    assert_eq!(s.proxy_in_use(), Ok(None));
    assert!(s.proxies().unwrap().current.is_some(), "kept for later");
}

#[test]
fn a_proxy_that_cant_be_known_fails_the_connection() {
    type Break = fn(&Folder);
    let cases: [(&str, Break); 9] = [
        ("the list is garbage", |f| drop(f.write("shared/proxies.list", "garbage"))),
        ("the list is empty", |f| drop(f.write("shared/proxies.list", ""))),
        ("the list is no text", |f| fs::write(f.0.join("shared/proxies.list"), [0xff, 0xfe, 0]).unwrap()),
        ("a newer Mors wrote it", |f| drop(f.write("shared/proxies.list", "# mors proxies 2\non no\n"))),
        ("the passwords are gone", |f| fs::remove_file(f.0.join("shared/private/proxies.list")).unwrap()),
        ("the passwords are garbage", |f| drop(f.write("shared/private/proxies.list", "# mors secrets 1\nsecret x\n"))),
        ("the chosen one is gone", |f| f.shared().edit_proxies(|all| all.list.clear()).unwrap()),
        ("none is chosen", |f| f.shared().edit_proxies(|all| all.current = None).unwrap()),
        ("its line does not read", |f| {
            let text = f.read("shared/proxies.list").replace(" 1080 ", " 108000 ");
            f.write("shared/proxies.list", &text);
        }),
    ];
    for (what, broken) in cases {
        let f = Folder::new("closed");
        let s = with_proxy(&f);
        broken(&f);
        let said = s.proxy_in_use();
        assert!(said.is_err(), "{what}: {said:?}");
        assert!(!said.unwrap_err().contains("secret"), "{what}");
    }
}

#[test]
fn a_folder_that_cant_be_read_is_no_direct_connection() {
    let f = Folder::new("nofolder");
    let file = f.write("shared", "a file where the folder should be");
    assert!(Shared::at(file).proxy_in_use().is_err());
}

#[test]
fn an_edit_of_a_damaged_list_starts_closed() {
    let f = Folder::new("damaged");
    let s = with_proxy(&f);
    f.write("shared/proxies.list", "garbage");
    s.edit_proxies(|_| ()).unwrap();
    assert!(s.proxy_in_use().is_err(), "still on, none chosen");
    assert_eq!(f.read("shared/proxies.list.damaged"), "garbage");
    // A lost password stays lost through other changes, until it is typed again.
    let f = Folder::new("lost");
    let s = with_proxy(&f);
    fs::remove_file(f.0.join("shared/private/proxies.list")).unwrap();
    s.edit_proxies(|all| all.list[0].country = Some("Netherlands".into())).unwrap();
    assert!(s.proxy_in_use().unwrap_err().contains("password"));
    s.edit_proxies(|all| all.list[0].proxy.password = "new".into()).unwrap();
    assert_eq!(s.proxy_in_use().unwrap().unwrap().password, "new");
}

// ---- profiles

#[test]
fn names_a_file_can_have() {
    for good in ["PvP", "My profile 2", "Бой", "v1.2", "コン", "Console"] {
        assert!(valid_name(good), "{good}");
        assert_eq!(clean_name(good), good);
    }
    let long = "я".repeat(300);
    for bad in
        ["", " ", ".hidden", "a/b", "a\\b", "a:b", "what?", "dot.", " x", "x ", "con", "COM1", "nul.txt", "a\nb", &long]
    {
        assert!(!valid_name(bad), "{bad:?}");
        assert!(valid_name(&clean_name(bad)), "{bad:?} gives {:?}", clean_name(bad));
    }
    assert_eq!(clean_name("../a: b"), "a b");
    assert_eq!((mors_name("pvp"), mors_name("build")), ("PvP".to_owned(), "Build".to_owned()));
}

#[test]
fn profiles_are_made_renamed_copied_and_deleted() {
    let f = Folder::new("profiles");
    let s = f.shared();
    let none = s.profiles().unwrap();
    assert_eq!(none.len(), 1);
    assert!(none[0].current && none[0].name == DEFAULT_PROFILE);
    s.write_profile("My PvP", &format!("{HEADER}\non sprint\nset auto_login password hunter2\nfriend Notch\n"))
        .unwrap();
    assert_eq!(text(&s, "My PvP"), format!("{HEADER}\non sprint\n"));
    assert!(s.write_profile("x", "garbage").is_err() && s.write_profile("a/b", HEADER).is_err());
    s.use_profile("My PvP").unwrap();
    s.rename_profile("My PvP", "my pvp").unwrap();
    assert_eq!(names(&s), ["my pvp"]);
    s.rename_profile("my pvp", "Duels").unwrap();
    assert_eq!(names(&s), ["Duels"]);
    assert!(s.profiles().unwrap()[0].current, "the current one goes by its new name");
    assert_eq!(s.copy_profile("Duels", "duels").unwrap(), "duels 2");
    assert!(s.rename_profile("duels 2", "DUELS").is_err());
    let state = s.state(None, None).unwrap();
    assert_eq!(state.content.unwrap().secrets[0].value, "hunter2", "its password came along");
    s.delete_profile("Duels").unwrap();
    assert!(s.profiles().unwrap().iter().any(|p| p.current && p.name == DEFAULT_PROFILE));
    let private = f.read("shared/private/settings.list");
    assert!(
        !private.contains("secret Duels ") && !private.contains("pvp") && private.contains("hunter2"),
        "only the copy has one now"
    );
    assert!(s.use_profile("Duels").is_err() && s.delete_profile("Duels").is_err());
}

#[test]
fn a_profile_has_its_servers_and_hud_in_its_file() {
    let f = Folder::new("comments");
    let s = f.shared();
    s.write_profile("A", &format!("{HEADER}\n# about: For fights.\non sprint\n")).unwrap();
    s.set_profile_servers("A", &["Example.net".into(), "10.0.0.1:25566".into(), "example.net:25565".into()]).unwrap();
    assert!(s.set_profile_servers("A", &["two words".into()]).is_err());
    s.save_hud("A", "# mors-hud 2\nfps 0 0 8 8 14 off\n").unwrap();
    assert!(s.dir.join("hud.txt").exists(), "for all, while it has none of its own");
    s.set_profile_hud("A", true).unwrap();
    s.save_hud("A", "# mors-hud 2\nfps 1 1 8 8 14 off\n").unwrap();
    let a = s.profiles().unwrap().remove(0);
    assert_eq!(a.servers, ["example.net", "10.0.0.1:25566"]);
    assert!(a.own_hud && a.text.contains("# about: For fights."));
    assert_eq!(s.hud("A").unwrap().unwrap(), "# mors-hud 2\nfps 1 1 8 8 14 off\n");
    assert!(s.hud("other").unwrap().unwrap().contains("fps 0 0"));
    s.set_profile_hud("A", false).unwrap();
    assert!(s.hud("A").unwrap().unwrap().contains("fps 0 0"));
    // An older reader sees a plain profile.
    let mut r = crate::Registry::new(crate::modules::all());
    assert!(crate::profile::load(&mut r, &a.text).is_empty());
    for (address, name) in [
        ("EU.Example.net.", "A"),
        ("10.0.0.1:25566", "A"),
        ("10.0.0.1", "Default"),
        ("badexample.net", "Default"),
        ("110.0.0.1:25566", "Default"),
    ] {
        assert_eq!(s.state(None, Some(address)).unwrap().name, name, "{address}");
    }
}

#[test]
fn what_is_sent_to_others_has_no_secrets_and_what_comes_brings_none() {
    let f = Folder::new("files");
    let s = f.shared();
    s.write_profile("Mine", &format!("{HEADER}\non auto_login\nset auto_login password hunter2\nset swarm key k3y\n"))
        .unwrap();
    // Put there by hand, as an older Mors wrote it.
    f.write(
        "shared/profiles/Hand.mors",
        &format!("{HEADER}\nset swarm key k3y\nset auto_login password hunter2\nfriend Notch\non sprint\n"),
    );
    assert_eq!(s.export_profile("Hand").unwrap(), format!("{HEADER}\non sprint\n"));
    assert_eq!(s.export_profile("Mine").unwrap(), format!("{HEADER}\non auto_login\n"));
    let file = f.write(
        "mine.TXT",
        &format!("\u{feff}{HEADER}\r\non sprint\r\nset auto_login password theirs\r\nfriend Them\r\n"),
    );
    assert_eq!(s.import_profile(&file).unwrap(), "mine 2");
    assert_eq!(text(&s, "mine 2"), format!("{HEADER}\non sprint\n"));
    let private = f.read("shared/private/settings.list");
    assert!(private.contains("hunter2") && !private.contains("theirs"));
    assert!(s.friends().unwrap().is_empty());
    let not = f.write("not.mors", "# something else\n");
    let newer = f.write("newer.mors", "# mors profile 2\n");
    let other = f.write("profile.json", HEADER);
    let big = f.write("big.mors", &format!("{HEADER}\n{}", "# x\n".repeat(300_000)));
    for (file, says) in [(&not, "not a Mors profile"), (&newer, "newer"), (&other, ".mors"), (&big, "too big")] {
        let said = s.import_profile(file).unwrap_err();
        assert!(said.contains(says), "{said}");
    }
    assert!(s.import_profile(&f.0).is_err());
}

fn at(path: &Path, ago: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(ago)).unwrap();
}

#[test]
fn earlier_versions_are_kept_one_for_a_burst_and_twenty_at_most() {
    let f = Folder::new("versions");
    let s = f.shared();
    let put = |n: u32| s.write_profile("A", &format!("{HEADER}\nset hud n {n}\n")).unwrap();
    put(0);
    at(&s.dir.join("profiles/A.mors"), 3 * 86400);
    for n in 1..5 {
        put(n);
    }
    let kept = s.profile_versions("A");
    assert_eq!(kept.len(), 1, "one burst");
    s.restore_profile("A", kept[0]).unwrap();
    assert!(text(&s, "A").contains("n 0"));
    assert_eq!(s.profile_versions("A").len(), 2, "what it was before can come back too");
    assert!(s.restore_profile("A", 5).is_err());
    for n in 10..40 {
        for v in fs::read_dir(s.dir.join("profiles/.versions/A")).unwrap() {
            at(&v.unwrap().path(), 601);
        }
        put(n);
    }
    let kept = s.profile_versions("A");
    assert_eq!(kept.len(), 20);
    assert!(kept.is_sorted_by(|a, b| a > b));
}

#[test]
fn profiles_from_mors_update_until_the_player_changes_them() {
    let f = Folder::new("mors");
    let s = f.shared();
    let v = |n: u32| format!("{HEADER}\n# about: Version {n}.\non sprint\nset hud n {n}\n");
    assert!(s.take_from_mors("default", &v(1)).unwrap());
    assert!(s.take_from_mors("pvp", &v(1)).unwrap());
    assert_eq!(names(&s), ["Default", "PvP"]);
    let all = s.profiles().unwrap();
    assert!(all.iter().all(|p| p.from_mors && !p.changed) && all[0].current);
    assert_eq!(s.from_mors("pvp"), Some(v(1)), "as it came: its checksum is compared");
    // Servers are the player's and no change.
    s.set_profile_servers("PvP", &["example.net".into()]).unwrap();
    assert!(s.take_from_mors("pvp", &v(2)).unwrap());
    let pvp = s.profiles().unwrap().remove(1);
    assert!(
        !pvp.changed && pvp.servers == ["example.net"] && pvp.text.contains("Version 2") && pvp.text.contains("n 2")
    );
    // Changed and renamed: new texts wait until the player goes back to Mors' version.
    s.write_profile("PvP", &format!("{HEADER}\non zoom\n")).unwrap();
    s.rename_profile("PvP", "Mine").unwrap();
    assert!(!s.take_from_mors("pvp", &v(3)).unwrap());
    let mine = s.profiles().unwrap().remove(1);
    assert!(mine.changed && mine.from_mors && mine.text.contains("zoom"));
    s.back_to_mors("Mine").unwrap();
    let mine = s.profiles().unwrap().remove(1);
    assert!(!mine.changed && mine.text.contains("n 3"));
    // Deleted, it stays away; its name is free for the player.
    s.delete_profile("Mine").unwrap();
    assert!(!s.take_from_mors("pvp", &v(4)).unwrap());
    assert_eq!(names(&s), ["Default"]);
    s.write_profile("Mine", HEADER).unwrap();
    assert!(s.profiles().unwrap().iter().any(|p| p.name == "Mine" && !p.from_mors));
}

#[test]
fn a_profile_from_mors_never_takes_the_players_name() {
    let f = Folder::new("names");
    let s = f.shared();
    s.write_profile("pvp", &format!("{HEADER}\non zoom\n")).unwrap();
    s.take_from_mors("pvp", &format!("{HEADER}\non sprint\n")).unwrap();
    assert_eq!(names(&s), ["Mors PvP", "Default", "pvp"]);
    assert!(text(&s, "pvp").contains("zoom"));
}

// ---- taking over the older files

fn old(f: &Folder) -> PathBuf {
    let mors = format!("{HEADER}\n# about: From Mors.\non better_chat\n");
    let changed = format!("{HEADER}\non kill_aura\nfriend Alex\n");
    f.write(
        "old/profiles/default.txt",
        &format!("{HEADER}\non sprint\nset auto_login password hunter2\nfriend Notch 069a\nfriend Jeb\n"),
    );
    f.write("old/profiles/duels_2.txt", &format!("{HEADER}\non zoom\nfriend notch\n"));
    f.write("old/profiles/mors-default.txt", &mors);
    f.write("old/profiles/mors-pvp.txt", &changed);
    f.write("old/profiles/.current.txt", "duels_2");
    f.write(
        "old/profiles/.official.json",
        &format!(
            "{{\"files\": {{\"mors-default.txt\": \"{}\", \"mors-pvp.txt\": \"{}\"}}}}",
            sha256::hex(mors.as_bytes()),
            "0".repeat(64)
        ),
    );
    f.write("old/profiles/.proxies.txt", "1.1.1.1:1\n* socks5://bob:secret@2.2.2.2:2\n");
    f.write("old/accounts.txt", "Steve\nnot valid\nAlex_1");
    f.write("old/hud.txt", "# mors-hud 1\nfps 0 0 2 2\n");
    f.write("old/waypoints.txt", "not ours to touch");
    f.0.join("old")
}

fn taken_over(f: &Folder, s: &Shared) {
    let all = s.profiles().unwrap();
    let said: Vec<_> = all.iter().map(|p| (p.name.as_str(), p.from_mors, p.changed, p.current)).collect();
    assert_eq!(
        said,
        [
            ("Mors Default", true, false, false),
            ("PvP", true, true, false),
            ("Default", false, false, false),
            ("duels_2", false, false, true)
        ]
    );
    assert_eq!(text(s, "Default"), format!("{HEADER}\non sprint\n"));
    let friends: Vec<String> = s.friends().unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(friends.len(), 3, "{friends:?}");
    assert_eq!(s.proxy_in_use().unwrap().unwrap().password, "secret");
    assert_eq!(s.proxies().unwrap().list.len(), 2);
    let accounts: Vec<String> = s.accounts().unwrap().list.into_iter().map(|a| a.id).collect();
    assert_eq!(accounts, ["offline:Steve", "offline:Alex_1"]);
    assert!(s.hud("Default").unwrap().unwrap().contains("fps"));
    assert!(f.read("shared/backup-before-0.18/profiles/default.txt").contains("hunter2"));
    assert!(f.read("shared/backup-before-0.18/profiles/.proxies.txt").contains("secret"));
    assert!(!f.0.join("shared/backup-before-0.18/profiles/default.txt.2").exists());
    assert!(!f.0.join("old/profiles/.proxies.txt").exists() && !f.0.join("old/accounts.txt").exists());
    assert_eq!(f.read("old/waypoints.txt"), "not ours to touch");
    assert!(f.read("shared/private/settings.list").contains("hunter2"));
}

#[test]
fn older_files_are_taken_over_once() {
    let f = Folder::new("migrate");
    let (from, s) = (old(&f), f.shared());
    s.migrate(&from).unwrap();
    taken_over(&f, &s);
    let stamp = s.stamp();
    s.migrate(&from).unwrap();
    assert_eq!(s.stamp(), stamp, "nothing left to do");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &str| fs::metadata(f.0.join(p)).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            (mode("shared/backup-before-0.18"), mode("shared/backup-before-0.18/profiles/.proxies.txt")),
            (0o700, 0o600)
        );
    }
}

#[test]
fn two_programs_take_them_over_at_once() {
    let f = Folder::new("migrate2");
    let (from, s) = (old(&f), f.shared());
    let all: Vec<_> = (0..3).map(|_| process(&s, &format!("migrate {}", from.display()))).collect();
    s.migrate(&from).unwrap();
    for mut p in all {
        assert!(p.wait().unwrap().success());
    }
    taken_over(&f, &s);
}

#[test]
fn a_run_that_stopped_halfway_is_finished() {
    let f = Folder::new("halfway");
    let (from, s) = (old(&f), f.shared());
    s.migrate(&from).unwrap();
    // Everything was written, but only some of the old files were gone yet.
    old(&f);
    for gone in ["default.txt", ".proxies.txt"] {
        fs::remove_file(from.join("profiles").join(gone)).unwrap();
    }
    s.migrate(&from).unwrap();
    taken_over(&f, &s);
    // And one that had done nothing but the backup.
    let f = Folder::new("halfway2");
    let (from, s) = (old(&f), f.shared());
    f.write("shared/backup-before-0.18/accounts.txt", "Steve\nnot valid\nAlex_1");
    s.migrate(&from).unwrap();
    taken_over(&f, &s);
}

#[test]
fn the_same_folder_takes_over_its_own_files() {
    let f = Folder::new("own");
    let from = old(&f);
    let s = Shared::open(&from);
    if std::env::var_os(SHARED_ENV).is_none() {
        assert_eq!(s.dir, from);
        assert_eq!(names(&s), ["Mors Default", "PvP", "Default", "duels_2"]);
        assert!(s.hud("Default").unwrap().is_some());
    }
}

#[test]
fn an_old_proxy_that_does_not_read_still_fails() {
    let f = Folder::new("oldproxy");
    f.write("old/profiles/.proxies.txt", "* nonsense\n");
    let s = f.shared();
    s.migrate(&f.0.join("old")).unwrap();
    assert!(s.proxy_in_use().is_err());
    s.edit_proxies(|all| all.on = false).unwrap();
    assert_eq!(s.proxy_in_use(), Ok(None));
}

#[test]
fn until_the_older_files_are_here_nothing_connects() {
    let f = Folder::new("unfinished");
    let (from, s) = (old(&f), f.shared());
    // The backup can't be written.
    let in_the_way = f.write("shared/backup-before-0.18", "x");
    assert!(s.migrate(&from).is_err());
    assert!(s.proxy_in_use().is_err());
    assert!(from.join("profiles/.proxies.txt").exists());
    fs::remove_file(in_the_way).unwrap();
    assert_eq!(s.proxy_in_use().unwrap().unwrap().host, "2.2.2.2", "tried again, and done");
    taken_over(&f, &s);
}

#[test]
fn seeds_from_two_windows_meet_in_one_file() {
    use crate::seed::{Source, World};
    let dir = Folder::new("seeds");
    let shared = dir.shared();
    assert_eq!(shared.seeds().unwrap().len(), 0);
    let stamp = shared.seeds_stamp();

    let mut first = World::default();
    first.cities.insert([1, 2]);
    first.pillars[0] = Some(3);
    let mut second = World::default();
    second.cities.insert([5, 6]);
    second.set_seed(77, Source::Cracked);

    shared.merge_seeds(&[(10, first.clone())].into()).unwrap();
    let all = shared.merge_seeds(&[(10, second.clone()), (0, first.clone()), (11, first.clone())].into()).unwrap();
    assert_eq!(all.keys().copied().collect::<Vec<_>>(), vec![10, 11], "a zero hash is not kept");
    assert_eq!(all[&10].cities.len(), 2);
    assert_eq!((all[&10].seed, all[&10].pillars[0]), (Some(77), Some(3)));
    assert_eq!(shared.seeds().unwrap(), all);
    assert_ne!(shared.seeds_stamp(), stamp);

    // Nothing new: the file is left as it is.
    let kept = shared.seeds_stamp();
    shared.merge_seeds(&all).unwrap();
    assert_eq!(shared.seeds_stamp(), kept);

    // A clear made in one window is obeyed by the one that still holds the old clues.
    shared.merge_seeds(&[(10, World::cleared(500))].into()).unwrap();
    let back = shared.merge_seeds(&[(10, first)].into()).unwrap();
    assert_eq!((back[&10].reset, back[&10].cities.len(), back[&10].seed), (500, 0, None));
}
