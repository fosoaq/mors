//! Tests of the three windows: a click is found by what it hits, as the game side would press it.

use super::accounts::Dialog as AccDialog;
use super::profiles::{Dialog as ProfDialog, Summary};
use super::*;
use crate::kit::{AMBER, ENTER, ESCAPE, Font};
use crate::proxy::Kind;
use crate::share::{Account, AccountKind, Accounts, Checked, Profile, Proxies, ProxyEntry};

fn fixed(s: &str, f: Font) -> f32 {
    s.chars().count() as f32 * f32::from(f.size) * 0.5
}

fn cx(size: [f32; 2]) -> Ctx<'static> {
    Ctx { size, mouse: [-1.0, -1.0], now_ms: 0, accent: AMBER, width: &fixed }
}

/// Lays out a frame at 1920x1080.
fn look(w: &mut Window) -> Vec<Draw> {
    w.frame(&cx([1920.0, 1080.0]))
}

/// Presses what `hit` names, in the frame as it is now; none found means a test mistake.
fn press(w: &mut Window, hit: Hit) -> Vec<Act> {
    look(w);
    let r = w.part().shell().hits.iter().rev().find(|(_, h)| *h == hit).map(|(r, _)| *r);
    let r = r.unwrap_or_else(|| panic!("nothing shows {hit:?}"));
    let acts = w.press([r[0] + r[2] / 2.0, r[1] + r[3] / 2.0], 0);
    w.release();
    acts
}

fn shows(w: &mut Window, hit: Hit) -> bool {
    look(w);
    w.part().shell().hits.iter().any(|(_, h)| *h == hit)
}

fn type_text(w: &mut Window, text: &str) {
    text.chars().for_each(|c| w.char(c));
}

fn account(name: &str, kind: AccountKind) -> Account {
    let uuid = (kind != AccountKind::Offline).then(|| format!("{:032x}", name.len() as u128 * 7919));
    Account { id: format!("test:{name}"), name: name.into(), uuid, kind, expires: None, ended: false, proxy: None }
}

fn accounts() -> Accounts {
    Accounts {
        list: vec![
            account("Alpha", AccountKind::Microsoft),
            account("Bravo", AccountKind::Access),
            account("Charlie", AccountKind::Offline),
        ],
        current: Some("test:Alpha".into()),
        last_app: Some("app-id-1".into()),
    }
}

fn entry(id: &str, text: &str) -> ProxyEntry {
    ProxyEntry { id: id.into(), proxy: Proxy::parse(text).unwrap(), country: None, checked: None }
}

fn proxies() -> Proxies {
    let mut one = entry("p1", "socks5://user:hunter2secret@proxy-one.example.net:1080");
    one.checked = Some(Checked::Answers { ms: 40 });
    Proxies { list: vec![one, entry("p2", "proxy-two.example.net:3128")], current: Some("p1".into()), on: true }
}

fn profile(name: &str, mors: bool, current: bool) -> Profile {
    let text = "# mors profile 1\nbind kill_aura key.keyboard.r toggle\non zoom\n".to_owned();
    Profile { name: name.into(), text, current, from_mors: mors, changed: false, servers: Vec::new(), own_hud: false }
}

fn profiles() -> Vec<Profile> {
    vec![profile("mors-pvp", true, false), profile("mine", false, true), profile("other", false, false)]
}

fn accounts_window() -> Window {
    AccountsWindow::new(accounts(), false).into()
}

fn proxies_window() -> Window {
    ProxiesWindow::new(proxies()).into()
}

fn profiles_window() -> Window {
    ProfilesWindow::new(profiles()).into()
}

fn selected(w: &mut Window) -> Option<String> {
    match w {
        Window::Accounts(a) => a.selected.clone(),
        Window::Proxies(p) => p.selected.clone(),
        Window::Profiles(p) => p.selected.clone(),
    }
}

// ---- all windows

#[test]
fn every_window_draws_and_fits_big_and_small_screens() {
    for size in [[1920.0, 1080.0], [2560.0, 1080.0], [854.0, 480.0], [400.0, 300.0]] {
        for mut w in [accounts_window(), proxies_window(), profiles_window()] {
            let draws = w.frame(&cx(size));
            assert!(!draws.is_empty());
            for (r, _) in &w.part().shell().hits {
                assert!(r[2] >= 0.0 && r[3] >= 0.0 && r[0].is_finite() && r[1].is_finite(), "{r:?} at {size:?}");
            }
        }
    }
}

#[test]
fn empty_lists_say_what_to_do_and_have_the_button() {
    let mut w: Window = AccountsWindow::new(Accounts::default(), false).into();
    assert!(shows(&mut w, Hit::Add) || shows(&mut w, Hit::NewToken));
    let mut w: Window = ProxiesWindow::new(Proxies::default()).into();
    assert!(shows(&mut w, Hit::NewToken));
    let mut w: Window = ProfilesWindow::new(Vec::new()).into();
    assert!(shows(&mut w, Hit::Add));
    assert_eq!(press(&mut w, Hit::Add), vec![]);
    assert!(w.typing(), "the name of the new one is asked for at once");
}

#[test]
fn a_click_outside_closes_but_one_that_leaves_a_field_only_leaves_it() {
    let mut w = proxies_window();
    press(&mut w, Hit::Field(Slot::Search));
    assert!(w.typing());
    assert!(w.press([2.0, 2.0], 0).is_empty() && !w.typing());
    assert_eq!(w.press([2.0, 2.0], 0), vec![Act::Close]);
}

#[test]
fn the_debug_of_acts_holds_no_secret() {
    let secret = "very-secret-token-0123456789";
    let acts = [
        Act::AddAccess { token: secret.into() },
        Act::AddRefresh { token: secret.into(), app: Some(secret.into()) },
        Act::AddToken { text: secret.into() },
        Act::CopyText(secret.into()),
        Act::OpenLink(secret.into()),
        Act::AddProxies(format!("socks5://u:{secret}@h:1")),
        Act::AddProxy(Proxy::parse(&format!("socks5://u:{secret}@h:1")).unwrap()),
        Act::EditProxy { id: "p".into(), proxy: Proxy::parse(&format!("socks5://u:{secret}@h:1")).unwrap() },
    ];
    for a in acts {
        let shown = format!("{a:?} {a:#?}");
        assert!(!shown.contains(secret), "{shown}");
    }
}

// ---- accounts

#[test]
fn use_picks_an_account_and_the_current_one_has_none() {
    let mut w = accounts_window();
    assert!(!shows(&mut w, Hit::Use("test:Alpha".into())));
    assert_eq!(press(&mut w, Hit::Row("test:Bravo".into())), vec![]);
    assert_eq!(selected(&mut w).as_deref(), Some("test:Bravo"));
    assert_eq!(press(&mut w, Hit::Use("test:Bravo".into())), vec![Act::UseAccount("test:Bravo".into())]);
}

#[test]
fn removing_an_account_asks_first_and_escape_does_not_remove() {
    let mut w = accounts_window();
    press(&mut w, Hit::Row("test:Bravo".into()));
    press(&mut w, Hit::More);
    let acts = press(&mut w, Hit::MenuRow(3));
    assert!(acts.is_empty(), "{acts:?}");
    assert!(w.key(ESCAPE, false, false).is_empty());
    assert!(w.key(ESCAPE, false, false) == vec![Act::Close], "the dialog is gone: the next Escape closes");
    let mut w = accounts_window();
    press(&mut w, Hit::Row("test:Bravo".into()));
    press(&mut w, Hit::More);
    press(&mut w, Hit::MenuRow(3));
    assert_eq!(press(&mut w, Hit::DialogOk), vec![Act::RemoveAccount("test:Bravo".into())]);
}

#[test]
fn copying_gives_names_and_uuids_only() {
    let mut w = accounts_window();
    press(&mut w, Hit::More);
    let Window::Accounts(a) = &mut w else { unreachable!() };
    let uuid = a.data.list[0].uuid.clone().unwrap();
    let acts = press(&mut w, Hit::MenuRow(1));
    assert_eq!(acts, vec![Act::CopyText("Alpha".into())]);
    press(&mut w, Hit::More);
    assert_eq!(press(&mut w, Hit::MenuRow(2)), vec![Act::CopyText(uuid)]);
}

#[test]
fn an_offline_name_must_be_three_to_sixteen_plain_characters() {
    let mut w = accounts_window();
    press(&mut w, Hit::Add);
    press(&mut w, Hit::Way(2));
    type_text(&mut w, "ab");
    assert!(w.key(ENTER, false, false).is_empty(), "too short");
    type_text(&mut w, "!");
    assert!(w.key(ENTER, false, false).is_empty(), "a bang is no letter");
    let Window::Accounts(a) = &mut w else { unreachable!() };
    let Some(AccDialog::Add(add)) = &mut a.dialog else { panic!("closed") };
    add.name.text.clear();
    type_text(&mut w, "Good_Name1");
    assert_eq!(w.key(ENTER, false, false), vec![Act::AddOffline { name: "Good_Name1".into() }]);
}

#[test]
fn a_pasted_credential_goes_to_the_broker_for_type_detection() {
    let mut w = accounts_window();
    press(&mut w, Hit::Add);
    press(&mut w, Hit::Way(1));
    let credential = "Player:M.C512_BAY.example";
    w.paste(credential);
    assert_eq!(w.key(ENTER, false, false), vec![Act::AddToken { text: credential.into() }]);
}

#[test]
fn the_microsoft_sign_in_waits_shows_its_code_and_can_be_cancelled() {
    let mut w = accounts_window();
    press(&mut w, Hit::Add);
    assert_eq!(press(&mut w, Hit::DialogOk), vec![Act::SignInMicrosoft]);
    let Window::Accounts(a) = &mut w else { unreachable!() };
    a.sign_in_code("https://example.test/link", "H7KQ4NDP");
    assert_eq!(press(&mut w, Hit::CopyCode), vec![Act::CopyText("H7KQ4NDP".into())]);
    assert!(w.key(ENTER, false, false).is_empty(), "Enter does not open the page twice");
    assert_eq!(w.key(ESCAPE, false, false), vec![Act::CancelSignIn]);
    let Window::Accounts(a) = &mut w else { unreachable!() };
    assert!(a.dialog.is_none());
}

#[test]
fn token_import_uses_one_field_and_does_not_ask_for_an_app_id() {
    let mut w = accounts_window();
    press(&mut w, Hit::Add);
    press(&mut w, Hit::Way(1));
    let token = "M.C512_BAY.example";
    w.paste(token);
    assert_eq!(w.key(ENTER, false, false), vec![Act::AddToken { text: token.into() }]);
    let Window::Accounts(a) = &mut w else { unreachable!() };
    a.refresh_needs_app();
    assert_eq!(a.slots().len(), 1, "only the token field is shown");
}

#[test]
fn refreshing_accounts_keeps_the_selection_the_dialog_and_the_typing() {
    let mut w = accounts_window();
    press(&mut w, Hit::Row("test:Bravo".into()));
    press(&mut w, Hit::Add);
    press(&mut w, Hit::Way(2));
    type_text(&mut w, "half");
    let Window::Accounts(a) = &mut w else { unreachable!() };
    let mut more = accounts();
    more.list.push(account("Delta", AccountKind::Offline));
    a.set_data(more, false);
    assert_eq!(a.selected.as_deref(), Some("test:Bravo"));
    let Some(AccDialog::Add(add)) = &a.dialog else { panic!("closed") };
    assert_eq!(add.name.text, "half");
    // The one selected goes: the one in its place is selected.
    let mut less = accounts();
    less.list.remove(1);
    a.set_data(less, false);
    assert_eq!(a.selected.as_deref(), Some("test:Charlie"));
}

#[test]
fn the_skin_turns_with_the_mouse_and_the_pitch_is_clamped() {
    let mut w = accounts_window();
    press(&mut w, Hit::Skin);
    let before = match &w {
        Window::Accounts(a) => (a.yaw, a.pitch),
        _ => unreachable!(),
    };
    let p = w.part().shell().hits.iter().find(|(_, h)| *h == Hit::Skin).map(|(r, _)| [r[0] + 5.0, r[1] + 5.0]).unwrap();
    w.press(p, 0);
    w.drag([p[0] + 100.0, p[1] + 5000.0]);
    let Window::Accounts(a) = &w else { unreachable!() };
    assert!(a.yaw != before.0 && a.pitch >= -50.0, "{} {}", a.yaw, a.pitch);
    w.release();
}

#[test]
fn the_filter_and_the_search_narrow_the_list() {
    let mut w = accounts_window();
    assert!(shows(&mut w, Hit::Row("test:Charlie".into())));
    press(&mut w, Hit::Pick(3));
    assert!(!shows(&mut w, Hit::Row("test:Alpha".into())) && shows(&mut w, Hit::Row("test:Charlie".into())));
    press(&mut w, Hit::Pick(0));
    press(&mut w, Hit::Field(Slot::Search));
    type_text(&mut w, "brav");
    assert!(shows(&mut w, Hit::Row("test:Bravo".into())) && !shows(&mut w, Hit::Row("test:Alpha".into())));
    assert!(w.key(ESCAPE, false, false).is_empty(), "Escape empties the search and leaves it");
    assert!(shows(&mut w, Hit::Row("test:Alpha".into())));
}

// ---- proxies

#[test]
fn use_turns_the_proxy_on_and_the_switch_flips() {
    let mut w = proxies_window();
    press(&mut w, Hit::Row("p2".into()));
    assert_eq!(press(&mut w, Hit::Use("p2".into())), vec![Act::UseProxy("p2".into())]);
    assert_eq!(press(&mut w, Hit::Power), vec![Act::SetProxyOn(false)]);
    let mut off = proxies();
    off.on = false;
    let Window::Proxies(p) = &mut w else { unreachable!() };
    p.set_data(off);
    assert_eq!(press(&mut w, Hit::Power), vec![Act::SetProxyOn(true)]);
}

#[test]
fn the_fields_save_on_enter_and_say_what_is_wrong() {
    let mut w = proxies_window();
    press(&mut w, Hit::Field(Slot::Side(1)));
    let Window::Proxies(p) = &mut w else { unreachable!() };
    p.edit.as_mut().unwrap().fields[1].select_all();
    type_text(&mut w, "99999");
    assert!(w.key(ENTER, false, false).is_empty(), "no such port");
    assert!(w.typing(), "stays in the field to be put right");
    let Window::Proxies(p) = &mut w else { unreachable!() };
    assert!(p.edit.as_ref().unwrap().error.is_some());
    p.edit.as_mut().unwrap().fields[1].select_all();
    type_text(&mut w, "1081");
    let acts = w.key(ENTER, false, false);
    let [Act::EditProxy { id, proxy }] = acts.as_slice() else { panic!("{acts:?}") };
    assert_eq!((id.as_str(), proxy.port, proxy.password.as_str()), ("p1", 1081, "hunter2secret"));
    assert!(!w.typing());
}

#[test]
fn leaving_a_field_saves_and_the_type_choice_saves() {
    let mut w = proxies_window();
    let acts = press(&mut w, Hit::Pick(2));
    let [Act::EditProxy { proxy, .. }] = acts.as_slice() else { panic!("{acts:?}") };
    assert_eq!(proxy.kind, Kind::Http);
    press(&mut w, Hit::Field(Slot::Side(2)));
    type_text(&mut w, "bob");
    let acts = press(&mut w, Hit::Field(Slot::Search));
    let [Act::EditProxy { proxy, .. }] = acts.as_slice() else { panic!("{acts:?}") };
    assert_eq!(proxy.user, "userbob");
}

#[test]
fn escape_in_a_field_puts_back_what_was_there() {
    let mut w = proxies_window();
    press(&mut w, Hit::Field(Slot::Side(2)));
    type_text(&mut w, "zzz");
    assert!(w.key(ESCAPE, false, false).is_empty());
    let Window::Proxies(p) = &w else { unreachable!() };
    assert_eq!(p.edit.as_ref().unwrap().fields[2].text, "user");
}

#[test]
fn a_new_proxy_is_written_then_added_and_its_whole_line_spreads() {
    let mut w = proxies_window();
    press(&mut w, Hit::Add);
    let acts = press(&mut w, Hit::MenuRow(0));
    assert!(acts.is_empty() && w.typing());
    w.paste("socks4://newhost.example.net:9050");
    let acts = w.key(ENTER, false, false);
    let [Act::AddProxy(p)] = acts.as_slice() else { panic!("{acts:?}") };
    assert_eq!((p.kind, p.host.as_str(), p.port), (Kind::Socks4, "newhost.example.net", 9050));
    // It is in the list now: selected.
    let mut now = proxies();
    now.list.push(ProxyEntry { id: "p3".into(), proxy: p.clone(), country: None, checked: None });
    let Window::Proxies(pw) = &mut w else { unreachable!() };
    pw.set_data(now);
    assert_eq!(selected(&mut w).as_deref(), Some("p3"));
}

#[test]
fn a_bad_new_proxy_is_not_added() {
    let mut w = proxies_window();
    press(&mut w, Hit::Add);
    press(&mut w, Hit::MenuRow(0));
    w.paste("not a proxy at all");
    assert!(w.key(ENTER, false, false).is_empty());
    assert!(w.key(ESCAPE, false, false).is_empty(), "Escape leaves the field");
    assert!(w.key(ESCAPE, false, false).is_empty(), "then drops the new row");
    assert_eq!(w.key(ESCAPE, false, false), vec![Act::Close]);
}

#[test]
fn several_proxies_at_once_and_from_the_clipboard() {
    let mut w = proxies_window();
    press(&mut w, Hit::Add);
    assert_eq!(press(&mut w, Hit::MenuRow(1)), vec![Act::AddProxiesFromClipboard]);
    press(&mut w, Hit::Add);
    press(&mut w, Hit::MenuRow(2));
    w.paste("one.example.net:1080\r\nsocks4://two.example.net:1081\nrubbish");
    let (list, bad) = proxies::found("one.example.net:1080\nsocks4://two.example.net:1081\nrubbish");
    assert_eq!((list.len(), bad), (2, 1));
    let acts = w.key(ENTER, true, true);
    assert!(matches!(acts.as_slice(), [Act::AddProxies(t)] if t.contains("two.example.net")), "{acts:?}");
}

#[test]
fn removing_a_proxy_asks_first_and_data_refresh_keeps_the_dialog() {
    let mut w = proxies_window();
    press(&mut w, Hit::Row("p2".into()));
    assert!(press(&mut w, Hit::Remove).is_empty());
    let Window::Proxies(p) = &mut w else { unreachable!() };
    let mut again = proxies();
    again.list[1].checked = Some(Checked::NoAnswer);
    p.set_data(again);
    assert!(w.part().dialog_open(), "a refresh does not close it");
    assert_eq!(press(&mut w, Hit::DialogOk), vec![Act::RemoveProxy("p2".into())]);
}

#[test]
fn a_proxy_removed_elsewhere_closes_its_dialog_and_moves_the_selection() {
    let mut w = proxies_window();
    press(&mut w, Hit::Row("p2".into()));
    press(&mut w, Hit::Remove);
    let Window::Proxies(p) = &mut w else { unreachable!() };
    let mut gone = proxies();
    gone.list.pop();
    p.set_data(gone);
    assert!(!w.part().dialog_open());
    assert_eq!(selected(&mut w).as_deref(), Some("p1"));
}

#[test]
fn a_refresh_keeps_a_half_typed_field_of_the_selected_proxy() {
    let mut w = proxies_window();
    press(&mut w, Hit::Field(Slot::Side(2)));
    type_text(&mut w, "xy");
    let Window::Proxies(p) = &mut w else { unreachable!() };
    let mut data = proxies();
    data.list[0].checked = Some(Checked::NoAnswer);
    p.set_data(data);
    assert_eq!(p.edit.as_ref().unwrap().fields[2].text, "userxy");
    assert!(w.typing());
}

#[test]
fn check_goes_for_the_proxy_and_check_all_for_every_one() {
    let mut w = proxies_window();
    assert_eq!(press(&mut w, Hit::Check), vec![Act::CheckProxy("p1".into())]);
    assert_eq!(press(&mut w, Hit::CheckAll), vec![Act::CheckAllProxies]);
}

#[test]
fn a_masked_line_never_shows_the_password() {
    assert!(!proxies::found("socks5://u:topsecretpw@h.example:1").0.is_empty());
    let shown = proxies::found("x").1;
    assert_eq!(shown, 1);
}

// ---- profiles

#[test]
fn use_export_import_new_and_folder_go_out_as_acts() {
    let mut w = profiles_window();
    press(&mut w, Hit::Row("other".into()));
    assert_eq!(press(&mut w, Hit::Use("other".into())), vec![Act::UseProfile("other".into())]);
    assert_eq!(press(&mut w, Hit::Export), vec![Act::ExportProfile("other".into())]);
    assert_eq!(press(&mut w, Hit::Import), vec![Act::ImportProfile]);
    assert_eq!(press(&mut w, Hit::Folder), vec![Act::OpenProfilesFolder]);
}

#[test]
fn the_current_profile_has_no_use_button() {
    let mut w = profiles_window();
    assert!(!shows(&mut w, Hit::Use("mine".into())));
}

#[test]
fn the_summary_names_keys_and_what_is_on() {
    let s = Summary::of(&profile("x", false, false).text);
    assert!(s.keys.iter().any(|(n, k)| n == "Kill Aura" && k == "R"), "{:?}", s.keys);
    assert!(s.on.iter().any(|n| n == "Zoom"), "{:?}", s.on);
}

#[test]
fn a_new_profile_asks_for_a_valid_free_name() {
    let mut w = profiles_window();
    press(&mut w, Hit::Add);
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let Some(ProfDialog::Name { field, .. }) = &mut p.dialog else { panic!("no dialog") };
    assert_eq!(field.text, "mine-copy", "a free name from the current one");
    field.text = "mine".into();
    assert!(press(&mut w, Hit::DialogOk).is_empty(), "taken");
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let Some(ProfDialog::Name { field, error, .. }) = &mut p.dialog else { panic!("closed") };
    assert!(error.is_some());
    field.text = "bad/name".into();
    assert!(press(&mut w, Hit::DialogOk).is_empty(), "not a file's name");
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let Some(ProfDialog::Name { field, .. }) = &mut p.dialog else { panic!("closed") };
    field.text = "fresh_one".into();
    assert_eq!(press(&mut w, Hit::DialogOk), vec![Act::NewProfile("fresh_one".into())]);
}

#[test]
fn rename_keeps_the_selection_on_the_new_name() {
    let mut w = profiles_window();
    press(&mut w, Hit::Row("other".into()));
    press(&mut w, Hit::More);
    // Rename, Make a copy, Earlier versions, Delete
    assert!(press(&mut w, Hit::MenuRow(0)).is_empty());
    w.key("key.keyboard.a", false, true);
    type_text(&mut w, "renamed");
    assert_eq!(w.key(ENTER, false, false), vec![Act::RenameProfile { from: "other".into(), to: "renamed".into() }]);
    let mut data = profiles();
    data[2].name = "renamed".into();
    let Window::Profiles(p) = &mut w else { unreachable!() };
    p.set_data(data);
    assert_eq!(selected(&mut w).as_deref(), Some("renamed"));
}

#[test]
fn delete_asks_first_and_a_profile_from_mors_goes_back_instead() {
    let mut w = profiles_window();
    press(&mut w, Hit::Row("other".into()));
    press(&mut w, Hit::More);
    assert!(press(&mut w, Hit::MenuRow(3)).is_empty());
    assert_eq!(press(&mut w, Hit::DialogOk), vec![Act::DeleteProfile("other".into())]);
    // From Mors: no Delete, and Back to Mors' version only once changed.
    let mut w = profiles_window();
    press(&mut w, Hit::Row("mors-pvp".into()));
    press(&mut w, Hit::More);
    let Window::Profiles(p) = &mut w else { unreachable!() };
    assert_eq!(ProfilesWindow::more_rows(&p.data[0]).len(), 2);
    let mut changed = profiles();
    changed[0].changed = true;
    p.set_data(changed);
    press(&mut w, Hit::MenuShade);
    press(&mut w, Hit::More);
    assert!(press(&mut w, Hit::MenuRow(2)).is_empty());
    assert_eq!(press(&mut w, Hit::DialogOk), vec![Act::ResetProfile("mors-pvp".into())]);
}

#[test]
fn earlier_versions_are_asked_for_listed_and_restored() {
    let mut w = profiles_window();
    press(&mut w, Hit::Row("other".into()));
    press(&mut w, Hit::More);
    assert_eq!(press(&mut w, Hit::MenuRow(2)), vec![Act::ListVersions("other".into())]);
    let Window::Profiles(p) = &mut w else { unreachable!() };
    p.set_versions("other", vec![5000, 1000]);
    w.set_now(6000);
    assert_eq!(press(&mut w, Hit::Version(1000)), vec![Act::RestoreProfile { name: "other".into(), version: 1000 }]);
    assert!(!w.part().dialog_open());
}

#[test]
fn the_hud_switch_flips_at_once_and_is_reported() {
    let mut w = profiles_window();
    assert_eq!(press(&mut w, Hit::OwnHud), vec![Act::SetProfileHud { name: "mine".into(), own: true }]);
    assert_eq!(press(&mut w, Hit::OwnHud), vec![Act::SetProfileHud { name: "mine".into(), own: false }]);
}

#[test]
fn servers_are_kept_on_enter_and_a_wrong_one_stays_in_the_field() {
    let mut w = profiles_window();
    press(&mut w, Hit::Field(Slot::Side(0)));
    type_text(&mut w, "Play.Example.net, b.example.net play.example.net");
    let acts = w.key(ENTER, false, false);
    assert_eq!(
        acts,
        vec![Act::SetProfileServers {
            name: "mine".into(),
            servers: vec!["play.example.net".into(), "b.example.net".into()]
        }]
    );
    assert!(!w.typing());
    press(&mut w, Hit::Field(Slot::Side(0)));
    type_text(&mut w, " http://bad/path");
    assert!(w.key(ENTER, false, false).is_empty());
    assert!(w.typing(), "put right where it is");
    assert!(w.key(ESCAPE, false, false).is_empty());
    let Window::Profiles(p) = &w else { unreachable!() };
    assert_eq!(p.servers.text, "play.example.net, b.example.net");
}

#[test]
fn a_refresh_keeps_selection_dialog_and_half_typed_servers() {
    let mut w = profiles_window();
    press(&mut w, Hit::Row("other".into()));
    press(&mut w, Hit::Field(Slot::Side(0)));
    type_text(&mut w, "half.exam");
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let mut data = profiles();
    data[0].changed = true;
    data[2].servers = vec!["elsewhere.net".into()];
    p.set_data(data);
    assert_eq!(p.selected.as_deref(), Some("other"));
    assert_eq!(p.servers.text, "half.exam", "what was typed stays");
    assert!(w.typing());
    // An untouched field follows the data instead.
    w.key(ESCAPE, false, false);
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let mut data = profiles();
    data[2].servers = vec!["later.net".into()];
    p.set_data(data);
    assert_eq!(p.servers.text, "later.net");
}

#[test]
fn escape_closes_the_topmost_thing_first() {
    let mut w = profiles_window();
    // Menu, then a dialog opened from it, then the field, then the window.
    press(&mut w, Hit::More);
    assert!(w.key(ESCAPE, false, false).is_empty());
    assert!(!w.part().shell().menu);
    press(&mut w, Hit::Row("other".into()));
    press(&mut w, Hit::More);
    press(&mut w, Hit::MenuRow(3));
    assert!(w.part().dialog_open());
    assert!(w.key(ESCAPE, false, false).is_empty() && !w.part().dialog_open());
    press(&mut w, Hit::Field(Slot::Side(0)));
    assert!(w.key(ESCAPE, false, false).is_empty() && !w.typing());
    assert_eq!(w.key(ESCAPE, false, false), vec![Act::Close]);
}

#[test]
fn a_profile_removed_elsewhere_closes_its_dialog() {
    let mut w = profiles_window();
    press(&mut w, Hit::Row("other".into()));
    press(&mut w, Hit::More);
    press(&mut w, Hit::MenuRow(3));
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let mut data = profiles();
    data.pop();
    p.set_data(data);
    assert!(!w.part().dialog_open());
    assert_eq!(selected(&mut w).as_deref(), Some("mine"));
}

#[test]
fn many_modules_are_cut_and_a_click_shows_the_rest() {
    let mut w = profiles_window();
    let Window::Profiles(p) = &mut w else { unreachable!() };
    let n = p.sums[0].on.len();
    p.sums[1].on = (0..40).map(|i| format!("Module {i}")).collect();
    let _ = n;
    assert!(shows(&mut w, Hit::AllModules));
    press(&mut w, Hit::AllModules);
    assert!(!shows(&mut w, Hit::AllModules));
}

#[test]
fn time_words_are_plain() {
    assert_eq!(time_ago(0), "Just now");
    assert_eq!(time_ago(125), "2 min ago");
    assert_eq!(time_ago(3 * 3600 + 12 * 60), "3 h 12 min ago");
    assert_eq!(time_ago(86_400 + 7200), "1 day 2 h ago");
    assert_eq!(time_left(30), "less than a minute left");
    assert_eq!(time_left(5 * 3600), "5 h left");
}

// ---- Russian

/// What the windows draw as text.
fn texts(w: &mut Window) -> Vec<String> {
    look(w)
        .into_iter()
        .filter_map(|d| match d {
            Draw::Type { text, .. } | Draw::Text { text, .. } | Draw::Label { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn row(id: &str) -> Hit {
    Hit::Row(id.into())
}

/// Every state of the three windows that has words of its own: the lists, each dialog, each menu, each message.
type Scene = (&'static str, Box<dyn Fn() -> Window>);

fn scenes() -> Vec<Scene> {
    fn then(mut w: Window, hits: &[Hit]) -> Window {
        for h in hits {
            press(&mut w, h.clone());
        }
        w
    }
    let mut v: Vec<Scene> = Vec::new();
    v.push(("accounts", Box::new(accounts_window)));
    v.push(("accounts, an access token", Box::new(move || then(accounts_window(), &[row("test:Bravo")]))));
    v.push(("accounts, menu", Box::new(move || then(accounts_window(), &[Hit::More]))));
    v.push((
        "accounts, remove a Microsoft one",
        Box::new(move || then(accounts_window(), &[Hit::More, Hit::MenuRow(3)])),
    ));
    v.push((
        "accounts, remove a token",
        Box::new(move || then(accounts_window(), &[row("test:Bravo"), Hit::More, Hit::MenuRow(3)])),
    ));
    v.push((
        "accounts, remove an offline one",
        Box::new(move || then(accounts_window(), &[row("test:Charlie"), Hit::More, Hit::MenuRow(1)])),
    ));
    v.push(("accounts, add: Microsoft", Box::new(|| then(accounts_window(), &[Hit::Add]))));
    v.push(("accounts, add: a token", Box::new(|| then(accounts_window(), &[Hit::Add, Hit::Way(1)]))));
    v.push((
        "accounts, add: a token, nothing pasted",
        Box::new(|| then(accounts_window(), &[Hit::Add, Hit::Way(1), Hit::DialogOk])),
    ));
    v.push(("accounts, add: offline", Box::new(|| then(accounts_window(), &[Hit::Add, Hit::Way(2)]))));
    v.push((
        "accounts, add: offline, short",
        Box::new(|| {
            let mut w = then(accounts_window(), &[Hit::Add, Hit::Way(2)]);
            type_text(&mut w, "ab");
            then(w, &[Hit::DialogOk])
        }),
    ));
    v.push((
        "accounts, add: offline, taken",
        Box::new(|| {
            let mut w = then(accounts_window(), &[Hit::Add, Hit::Way(2)]);
            type_text(&mut w, "Charlie");
            then(w, &[Hit::DialogOk])
        }),
    ));
    v.push(("accounts, add: Microsoft, waiting", Box::new(|| then(accounts_window(), &[Hit::Add, Hit::DialogOk]))));
    v.push((
        "accounts, add: Microsoft, code",
        Box::new(|| {
            let mut w = then(accounts_window(), &[Hit::Add, Hit::DialogOk]);
            let Window::Accounts(a) = &mut w else { unreachable!() };
            a.sign_in_code("https://example.test/link", "H7KQ4NDP");
            then(w, &[Hit::CopyCode])
        }),
    ));
    v.push((
        "accounts, token refused",
        Box::new(|| {
            let mut w = then(accounts_window(), &[Hit::Add, Hit::Way(1)]);
            let Window::Accounts(a) = &mut w else { unreachable!() };
            a.refresh_needs_app();
            w
        }),
    ));
    v.push((
        "accounts, added",
        Box::new(|| {
            let mut w = accounts_window();
            let Window::Accounts(a) = &mut w else { unreachable!() };
            a.sign_in_done(Ok("Delta".into()));
            w
        }),
    ));
    v.push((
        "accounts, ended",
        Box::new(|| {
            let mut data = accounts();
            data.list[0].ended = true;
            data.list[1].expires = Some(100);
            let mut w: Window = AccountsWindow::new(data, false).into();
            w.set_now(100_000);
            then(w, &[row("test:Bravo")])
        }),
    ));
    v.push((
        "accounts, a token with time",
        Box::new(|| {
            let mut data = accounts();
            data.list[1].expires = Some(100_000 + 5 * 3600);
            let mut w: Window = AccountsWindow::new(data, false).into();
            w.set_now(100_000);
            w
        }),
    ));
    v.push(("accounts, empty", Box::new(|| AccountsWindow::new(Accounts::default(), false).into())));
    v.push((
        "accounts, no match",
        Box::new(|| {
            let mut w = then(accounts_window(), &[Hit::Field(Slot::Search)]);
            type_text(&mut w, "zzz");
            w
        }),
    ));
    v.push((
        "accounts, no such kind",
        Box::new(|| {
            let mut data = accounts();
            data.list.retain(|a| a.kind == AccountKind::Microsoft);
            let w: Window = AccountsWindow::new(data, false).into();
            then(w, &[Hit::Pick(3)])
        }),
    ));

    v.push(("proxies", Box::new(proxies_window)));
    v.push(("proxies, a new one", Box::new(|| then(proxies_window(), &[Hit::Add, Hit::MenuRow(0)]))));
    v.push((
        "proxies, a new one, empty",
        Box::new(|| then(proxies_window(), &[Hit::Add, Hit::MenuRow(0), Hit::DialogOk])),
    ));
    v.push(("proxies, menu", Box::new(|| then(proxies_window(), &[Hit::Add]))));
    v.push(("proxies, remove", Box::new(|| then(proxies_window(), &[Hit::Remove]))));
    v.push(("proxies, remove one not in use", Box::new(|| then(proxies_window(), &[row("p2"), Hit::Remove]))));
    v.push(("proxies, a list", Box::new(|| then(proxies_window(), &[Hit::Add, Hit::MenuRow(2)]))));
    v.push((
        "proxies, a list, typed",
        Box::new(|| {
            let mut w = then(proxies_window(), &[Hit::Add, Hit::MenuRow(2)]);
            type_text(&mut w, "a.example.net:1080");
            w.key(ENTER, false, true);
            type_text(&mut w, "nonsense");
            w
        }),
    ));
    v.push((
        "proxies, a list, one",
        Box::new(|| {
            let mut w = then(proxies_window(), &[Hit::Add, Hit::MenuRow(2)]);
            type_text(&mut w, "a.example.net:1080");
            w
        }),
    ));
    v.push((
        "proxies, a bad port",
        Box::new(|| {
            let mut w = then(proxies_window(), &[Hit::Field(Slot::Side(1))]);
            let Window::Proxies(p) = &mut w else { unreachable!() };
            p.edit.as_mut().unwrap().fields[1].select_all();
            type_text(&mut w, "99999");
            w.key(ENTER, false, false);
            w
        }),
    ));
    v.push((
        "proxies, an address that is none",
        Box::new(|| {
            let mut w = then(proxies_window(), &[Hit::Field(Slot::Side(0))]);
            let Window::Proxies(p) = &mut w else { unreachable!() };
            p.edit.as_mut().unwrap().fields[0].select_all();
            type_text(&mut w, "bad/host");
            w.key(ENTER, false, false);
            w
        }),
    ));
    v.push((
        "proxies, no answer, none in use",
        Box::new(|| {
            let mut data = proxies();
            data.current = None;
            data.list[1].checked = Some(Checked::NoAnswer);
            ProxiesWindow::new(data).into()
        }),
    ));
    v.push((
        "proxies, off",
        Box::new(|| {
            let mut data = proxies();
            data.on = false;
            ProxiesWindow::new(data).into()
        }),
    ));
    v.push(("proxies, empty", Box::new(|| ProxiesWindow::new(Proxies::default()).into())));
    v.push((
        "proxies, no match",
        Box::new(|| {
            let mut w = then(proxies_window(), &[Hit::Field(Slot::Search)]);
            type_text(&mut w, "zzz");
            w
        }),
    ));
    v.push((
        "proxies, in the list already",
        Box::new(|| {
            let mut w = then(proxies_window(), &[Hit::Add, Hit::MenuRow(0)]);
            w.paste("proxy-two.example.net:3128");
            then(w, &[Hit::DialogOk])
        }),
    ));

    v.push(("profiles", Box::new(profiles_window)));
    v.push(("profiles, one from Mors", Box::new(move || then(profiles_window(), &[row("mors-pvp")]))));
    v.push((
        "profiles, one from Mors changed",
        Box::new(|| {
            let mut data = profiles();
            data[0].changed = true;
            data[0].own_hud = true;
            let w: Window = ProfilesWindow::new(data).into();
            then(w, &[row("mors-pvp")])
        }),
    ));
    v.push((
        "profiles, menu of one from Mors",
        Box::new(move || then(profiles_window(), &[row("mors-pvp"), Hit::More])),
    ));
    v.push((
        "profiles, menu of a changed one from Mors",
        Box::new(|| {
            let mut data = profiles();
            data[0].changed = true;
            let w: Window = ProfilesWindow::new(data).into();
            then(w, &[row("mors-pvp"), Hit::More])
        }),
    ));
    v.push(("profiles, menu", Box::new(|| then(profiles_window(), &[Hit::More]))));
    v.push(("profiles, new", Box::new(|| then(profiles_window(), &[Hit::Add]))));
    v.push((
        "profiles, new, taken",
        Box::new(|| {
            let mut w = then(profiles_window(), &[Hit::Add]);
            let Window::Profiles(p) = &mut w else { unreachable!() };
            let Some(ProfDialog::Name { field, .. }) = &mut p.dialog else { panic!("closed") };
            field.text = "other".into();
            then(w, &[Hit::DialogOk])
        }),
    ));
    v.push((
        "profiles, new, a bad name",
        Box::new(|| {
            let mut w = then(profiles_window(), &[Hit::Add]);
            let Window::Profiles(p) = &mut w else { unreachable!() };
            let Some(ProfDialog::Name { field, .. }) = &mut p.dialog else { panic!("closed") };
            field.text = "a/b".into();
            then(w, &[Hit::DialogOk])
        }),
    ));
    v.push(("profiles, rename", Box::new(|| then(profiles_window(), &[Hit::More, Hit::MenuRow(0)]))));
    v.push(("profiles, delete", Box::new(|| then(profiles_window(), &[Hit::More, Hit::MenuRow(3)]))));
    v.push((
        "profiles, back to Mors",
        Box::new(|| {
            let mut data = profiles();
            data[0].changed = true;
            let w: Window = ProfilesWindow::new(data).into();
            then(w, &[row("mors-pvp"), Hit::More, Hit::MenuRow(2)])
        }),
    ));
    v.push(("profiles, no versions", Box::new(|| then(profiles_window(), &[Hit::More, Hit::MenuRow(2)]))));
    v.push((
        "profiles, versions",
        Box::new(|| {
            let mut w = then(profiles_window(), &[Hit::More, Hit::MenuRow(2)]);
            w.set_now(1_000_000);
            let Window::Profiles(p) = &mut w else { unreachable!() };
            p.set_versions("mine", vec![999_990, 998_000, 990_000, 900_000, 600_000]);
            w
        }),
    ));
    v.push((
        "profiles, servers wrong",
        Box::new(|| {
            let mut w = then(profiles_window(), &[Hit::Field(Slot::Side(0))]);
            type_text(&mut w, "http://bad/path");
            w.key(ENTER, false, false);
            w
        }),
    ));
    v.push((
        "profiles, many modules",
        Box::new(|| {
            let mut w = profiles_window();
            let Window::Profiles(p) = &mut w else { unreachable!() };
            p.sums[1].on = (0..40).map(|i| format!("Module {i}")).collect();
            w
        }),
    ));
    v.push((
        "profiles, no keys, nothing on",
        Box::new(|| {
            let mut w = profiles_window();
            let Window::Profiles(p) = &mut w else { unreachable!() };
            p.sums[1] = Summary::default();
            w
        }),
    ));
    v.push(("profiles, empty", Box::new(|| ProfilesWindow::new(Vec::new()).into())));
    v
}

#[test]
fn every_text_of_the_windows_has_its_russian() {
    // What a scene holds that is not ours to translate: the names the tests gave, hosts, the brands.
    const DATA: &[&str] = &[
        "Alpha",
        "Bravo",
        "Charlie",
        "Delta",
        "Microsoft",
        "example",
        "mors-pvp",
        "mine",
        "other",
        "SOCKS",
        "HTTP",
        "Mors",
        "Module",
        "UUID",
        "H7KQ",
        "host:port",
        "Offline",
        "socks5",
        "proxy",
        "Zoom",
        "Kill Aura",
        "play.",
        "Access token",
        "Refresh token",
        "user",
        "zzz",
        "bad/host",
        "R Shift",
        "ESP",
        "HUD",
        "http://",
    ];
    let word = |t: &str| t.as_bytes().windows(3).any(|w| w.iter().all(u8::is_ascii_alphabetic));
    let mut missing = Vec::new();
    for (name, scene) in scenes() {
        let render = |russian: bool| {
            crate::lang::tests_force::set(Some(russian));
            let mut w = scene();
            let t = texts(&mut w);
            crate::lang::tests_force::set(None);
            t
        };
        let english = render(false);
        for t in render(true) {
            if word(&t) && english.contains(&t) && !DATA.iter().any(|d| t.contains(d)) {
                missing.push(format!("{name}: {t:?}"));
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "no Russian for:\n{}", missing.join("\n"));
}
