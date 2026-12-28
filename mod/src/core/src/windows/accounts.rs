//! Accounts: the list, the chosen one's turning skin, and adding one in four ways.

use super::{
    Act, H, Hit, Part, ROW, Shell, Slot, Window, button_left_of, choices_width, confirm, current, dialog, empty,
    heading, keep_selected, plate, row_plate, time_left,
};
use crate::kit::{self, Align, BAD, Ctx, DIM, Draw, Field, INK, Look, Rect, S1, Ui, bold, medium};
use crate::lang::{tr, trf};
use crate::share::{Account, AccountKind, Accounts};

const FILTERS: [&str; 4] = ["All", "Microsoft", "Tokens", "Offline"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "Access and Refresh keep their own paste fields for when the dialog offers them")]
pub(super) enum Way {
    Microsoft,
    Token,
    Access,
    Refresh,
    Offline,
}

const WAYS: [(Way, &str); 3] =
    [(Way::Microsoft, "Microsoft"), (Way::Token, "Token or cookie"), (Way::Offline, "Offline")];

/// The fields of the dialog, by their `Slot::Dialog`.
const TOKEN: usize = 0;
const APP: usize = 1;

pub(super) struct Add {
    pub(super) way: Way,
    pub(super) token: Field,
    pub(super) access: Field,
    pub(super) refresh: Field,
    pub(super) app: Field,
    pub(super) name: Field,
    /// The token turned out to be another app's.
    pub(super) error: Option<String>,
}

pub(super) enum Dialog {
    Add(Box<Add>),
    Remove(String),
}

#[derive(Clone, Copy, PartialEq)]
enum More {
    Check,
    CopyName,
    CopyUuid,
    Remove,
}

pub struct AccountsWindow {
    pub(super) shell: Shell,
    pub(super) data: Accounts,
    pub(super) selected: Option<String>,
    /// The name of the one just added: selected as soon as the list has it.
    pub(super) wanted: Option<String>,
    pub(super) filter: usize,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) turning: Option<[f32; 2]>,
    pub(super) dialog: Option<Dialog>,
    /// What was asked for and is not answered yet.
    pub(super) waiting: Option<Way>,
    /// The sign-in's page and the code it may ask for.
    pub(super) code: Option<(String, String)>,
}

fn kind_name(kind: &AccountKind) -> &'static str {
    match kind {
        AccountKind::Microsoft => "Microsoft",
        AccountKind::Access => "Access token",
        AccountKind::Refresh { .. } => "Refresh token",
        AccountKind::Offline => "Offline",
    }
}

/// What the skin and the face are looked up by.
fn who(a: &Account) -> String {
    a.uuid.clone().unwrap_or_else(|| a.name.clone())
}

fn valid_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn input(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(tr("Paste a token or cookie header first.").into_owned());
    }
    if text.len() > 64 * 1024 || text.contains('\0') {
        return Err(tr("That token or cookie header is too large.").into_owned());
    }
    Ok(text.to_owned())
}

impl AccountsWindow {
    pub fn new(data: Accounts, _app_needed: bool) -> AccountsWindow {
        let mut w = AccountsWindow {
            shell: Shell::default(),
            data: Accounts::default(),
            selected: None,
            wanted: None,
            filter: 0,
            yaw: -28.0,
            pitch: -8.0,
            turning: None,
            dialog: None,
            waiting: None,
            code: None,
        };
        w.set_data(data, false);
        w
    }

    /// The accounts as they are now; everything the player is doing stays.
    pub fn set_data(&mut self, data: Accounts, _app_needed: bool) {
        let before: Vec<&str> = self.data.list.iter().map(|a| a.id.as_str()).collect();
        let now: Vec<&str> = data.list.iter().map(|a| a.id.as_str()).collect();
        let was = self.selected.clone();
        keep_selected(&mut self.selected, &before, &now, data.current.as_deref());
        if was != self.selected {
            self.shell.menu = false;
        }
        if matches!(&self.dialog, Some(Dialog::Remove(id)) if !now.contains(&id.as_str())) {
            self.dialog = None;
        }
        self.data = data;
        self.take_wanted();
    }

    pub fn select(&mut self, id: &str) {
        if self.account(id).is_some() {
            self.selected = Some(id.to_owned());
        }
    }

    /// The sign-in has its page (which the game side opens) and the code for it.
    pub fn sign_in_code(&mut self, link: &str, code: &str) {
        if self.waiting == Some(Way::Microsoft) {
            self.code = Some((link.to_owned(), code.to_owned()));
        }
    }

    /// How adding an account ended: its name, or why there is none.
    pub fn sign_in_done(&mut self, result: Result<String, String>) {
        let way = self.waiting.take();
        self.code = None;
        self.shell.busy = None;
        match result {
            Ok(name) => {
                self.shell.say(&trf("Added {name}", &[("name", &name)]), true);
                if matches!(&self.dialog, Some(Dialog::Add(a)) if Some(a.way) == way) {
                    self.dialog = None;
                    self.shell.focus = None;
                    self.wanted = Some(name);
                    self.take_wanted();
                }
            }
            Err(why) => match &mut self.dialog {
                Some(Dialog::Add(a)) if Some(a.way) == way => a.error = Some(why),
                // Cancelled: nobody waits for it any more.
                _ if way.is_none() => {}
                _ => self.shell.say(&why, false),
            },
        }
    }

    /// Older broker answers no longer prompt for an app ID; explain the fixed-app fallback.
    pub fn refresh_needs_app(&mut self) {
        self.waiting = None;
        self.shell.busy = None;
        if let Some(Dialog::Add(a)) = &mut self.dialog {
            a.error = Some(
                tr("Microsoft did not accept this token with the supported sign-in apps. Sign in again or paste a newer token.")
                    .into_owned(),
            );
        } else {
            self.shell.say("Microsoft did not accept this token with the supported sign-in apps.", false);
        }
    }

    fn take_wanted(&mut self) {
        let Some(name) = &self.wanted else { return };
        if let Some(a) = self.data.list.iter().rev().find(|a| a.name == *name) {
            self.selected = Some(a.id.clone());
            self.wanted = None;
        }
    }

    fn account(&self, id: &str) -> Option<&Account> {
        self.data.list.iter().find(|a| a.id == id)
    }

    fn chosen(&self) -> Option<&Account> {
        self.selected.as_deref().and_then(|id| self.account(id))
    }

    /// Only a new sign-in or token brings it back.
    fn over(&self, a: &Account) -> bool {
        a.ended || a.kind == AccountKind::Access && a.expires.is_some_and(|t| t <= self.shell.now)
    }

    fn is_current(&self, a: &Account) -> bool {
        self.data.current.as_deref() == Some(&a.id)
    }

    /// "Access token, 14 h left". Only an access token has a time: the others renew themselves.
    fn about(&self, ui: &mut Ui<Hit>, r: Rect, a: &Account, font: kit::Font) {
        let kind = kind_name(&a.kind);
        let left =
            a.expires.filter(|_| a.kind == AccountKind::Access).map(|t| time_left(t.saturating_sub(self.shell.now)));
        if self.over(a) {
            let w = ui.line(r, &format!("{}, ", tr(kind)), font, DIM, Align::Left);
            ui.line([r[0] + w, r[1], r[2] - w, r[3]], &tr("expired"), font, BAD, Align::Left);
        } else {
            let text = left.map_or(tr(kind).into_owned(), |l| format!("{}, {l}", tr(kind)));
            ui.line(r, &text, font, DIM, Align::Left);
        }
    }

    fn shown(&self) -> Vec<&Account> {
        self.data
            .list
            .iter()
            .filter(|a| match self.filter {
                1 => a.kind == AccountKind::Microsoft,
                2 => matches!(a.kind, AccountKind::Access | AccountKind::Refresh { .. }),
                3 => a.kind == AccountKind::Offline,
                _ => true,
            })
            .filter(|a| self.shell.finds(&[&a.name]))
            .collect()
    }

    fn more(&self) -> Vec<(&'static str, &'static str, More)> {
        let Some(a) = self.chosen() else { return Vec::new() };
        let mut rows = Vec::new();
        // There is nobody to ask about an offline name.
        if a.kind != AccountKind::Offline {
            rows.push(("refresh-cw", "Check", More::Check));
        }
        rows.push(("copy", "Copy name", More::CopyName));
        if a.uuid.is_some() {
            rows.push(("copy", "Copy UUID", More::CopyUuid));
        }
        rows.push(("trash-2", "Remove", More::Remove));
        rows
    }

    fn open_add(&mut self, way: Way, app: Option<String>) {
        let app = app.unwrap_or_default();
        self.dialog = Some(Dialog::Add(Box::new(Add {
            way,
            token: Field::secret(""),
            access: Field::secret(""),
            refresh: Field::secret(""),
            app: Field::new(&app),
            name: Field::new(""),
            error: None,
        })));
        self.focus_first();
    }

    fn focus_first(&mut self) {
        self.shell.focus = match &self.dialog {
            Some(Dialog::Add(a)) if a.way != Way::Microsoft => Some(Slot::Dialog(TOKEN)),
            _ => None,
        };
    }

    /// The sign-in forgotten, if one runs.
    fn cancel(&mut self) -> Vec<Act> {
        if self.waiting != Some(Way::Microsoft) {
            return Vec::new();
        }
        self.waiting = None;
        self.code = None;
        self.shell.busy = None;
        vec![Act::CancelSignIn]
    }

    /// The dialog's button.
    fn submit(&mut self) -> Vec<Act> {
        let Some(Dialog::Add(a)) = &mut self.dialog else { return Vec::new() };
        if self.waiting.is_some() {
            // The sign-in runs already: its page again.
            return match (&self.code, a.way) {
                (Some((link, _)), Way::Microsoft) => vec![Act::OpenLink(link.clone())],
                _ => Vec::new(),
            };
        }
        let act = match a.way {
            Way::Microsoft => Ok(Act::SignInMicrosoft),
            Way::Token => input(&a.token.text).map(|text| Act::AddToken { text }),
            // Legacy dialog variants remain readable, but now use the same automatic detection.
            Way::Access => input(&a.access.text).map(|text| Act::AddToken { text }),
            Way::Refresh => input(&a.refresh.text).map(|text| Act::AddToken { text }),
            Way::Offline => {
                let name = a.name.text.trim();
                if !valid_name(name) {
                    Err(tr("A name is 3 to 16 letters, digits or _.").into_owned())
                } else if self
                    .data
                    .list
                    .iter()
                    .any(|x| x.kind == AccountKind::Offline && x.name.eq_ignore_ascii_case(name))
                {
                    Err(trf("{name} is in the list already.", &[("name", name)]))
                } else {
                    Ok(Act::AddOffline { name: name.to_owned() })
                }
            }
        };
        match act {
            Ok(act) => {
                a.error = None;
                self.waiting = Some(a.way);
                vec![act]
            }
            Err(why) => {
                a.error = Some(why);
                self.focus_first();
                Vec::new()
            }
        }
    }

    fn draw_bar(&self, ui: &mut Ui<Hit>, inner: Rect) -> f32 {
        let right = inner[0] + inner[2];
        let title = heading(ui, inner, "Accounts");
        let add = button_left_of(ui, right, inner[1], "Add account", Some("plus"), Look::Main, Hit::Add);
        let filters: Vec<String> = FILTERS.iter().map(|f| tr(f).into_owned()).collect();
        let filters: Vec<&str> = filters.iter().map(String::as_str).collect();
        let picks = choices_width(ui, &filters);
        let search = (inner[2] - title - add[2] - picks - 40.0).min(230.0);
        let (y, right) = if search >= 120.0 { (inner[1], add[0] - 10.0) } else { (inner[1] + H + 10.0, right) };
        let (picks, search) = if search >= 120.0 {
            (picks, search)
        } else {
            let picks = picks.min(inner[2] * 0.66);
            (picks, inner[2] - picks - 10.0)
        };
        ui.choices([right - search - 10.0 - picks, y, picks, H], &filters, self.filter, true, Hit::Pick);
        self.shell.draw_field(
            ui,
            [right - search, y, search, H],
            Some("search"),
            &self.shell.search,
            "Search",
            Slot::Search,
        );
        y + H + 18.0
    }

    fn draw_row(&self, ui: &mut Ui<Hit>, r: Rect, a: &Account) {
        let selected = self.selected.as_deref() == Some(&a.id);
        row_plate(ui, r, selected);
        ui.hit(r, Hit::Row(a.id.clone()));
        ui.draws.push(Draw::Head { who: who(a), at: [r[0] + 12.0, r[1] + 11.0], size: 36.0 });
        let right = r[0] + r[2] - 14.0;
        let mut used = 0.0;
        if self.is_current(a) {
            used = current(ui, [r[0], r[1], right - r[0], ROW]) + 14.0;
        } else if !self.over(a) && (selected || ui.hover(r)) {
            used = button_left_of(ui, right, r[1] + 11.0, "Use", None, Look::Plain, Hit::Use(a.id.clone()))[2] + 14.0;
        }
        let x = r[0] + 62.0;
        let room = right - used - x;
        ui.line([x, r[1] + 9.0, room, 21.0], &a.name, medium(16), INK, Align::Left);
        self.about(ui, [x, r[1] + 30.0, room, 19.0], a, medium(14));
    }

    /// The chosen one: its skin, its name, what can be done with it. The "more" button's rect.
    fn draw_side(&self, ui: &mut Ui<Hit>, r: Rect, a: &Account) -> Rect {
        ui.rect(r, 16.0, S1);
        let x = r[0] + 20.0;
        let w = r[2] - 40.0;
        let foot = r[1] + r[3] - 20.0 - H;
        let tall = (r[3] - 144.0).clamp(0.0, 320.0);
        if tall > 60.0 {
            let skin = [x, r[1] + 20.0, w, tall];
            ui.draws.push(Draw::Skin { who: who(a), r: skin, yaw: self.yaw, pitch: self.pitch });
            ui.hit(skin, Hit::Skin);
        }
        let y = (r[1] + 20.0 + tall).min(foot - 62.0);
        ui.line([x, y, w, 28.0], &a.name, bold(20), INK, Align::Left);
        self.about(ui, [x, y + 29.0, w, 21.0], a, medium(15));
        let more = [x + w - H, foot, H, H];
        ui.button(more, "", Some("ellipsis"), Look::Plain, Hit::More);
        let main = [x, foot, w - H - 8.0, H];
        if self.over(a) {
            let label = if a.kind == AccountKind::Microsoft { "Sign in again" } else { "New token" };
            ui.button(main, &tr(label), None, Look::Main, Hit::NewToken);
        } else if self.is_current(a) {
            current(ui, [main[0], main[1], main[2] - 8.0, H]);
        } else {
            ui.button(main, &tr("Use"), None, Look::Main, Hit::Use(a.id.clone()));
        }
        more
    }

    fn draw_add(&self, ui: &mut Ui<Hit>, a: &Add) {
        let names: Vec<String> = WAYS.iter().map(|w| tr(w.1).into_owned()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let way = WAYS.iter().position(|w| w.0 == a.way).unwrap_or(0);
        dialog(ui, 500.0, "Add account", &|ui, at, w| {
            let [x, mut y] = at;
            ui.choices([x, y, w, H], &names, way, true, Hit::Way);
            y += H + 20.0;
            let note =
                |ui: &mut Ui<Hit>, y: f32, text: &str| ui.paragraph([x, y], w, &tr(text), medium(15), DIM) + 14.0;
            let mut label = "Add";
            match a.way {
                Way::Microsoft => match &self.code {
                    Some((_, code)) => {
                        y += note(ui, y, "Finish in the browser. This window closes by itself.");
                        let words = ui.line(
                            [x, y, w - H - 12.0, H],
                            &tr("If the page asks for a code: "),
                            medium(15),
                            DIM,
                            Align::Left,
                        );
                        ui.line([x + words, y, w - H - 12.0 - words, H], code, bold(15), INK, Align::Left);
                        ui.button([x + w - H, y, H, H], "", Some("copy"), Look::Quiet, Hit::CopyCode);
                        y += H + 16.0;
                        label = "Open the page again";
                    }
                    None => {
                        y += note(
                            ui,
                            y,
                            "Opens Microsoft's page in your browser. The password never passes through Mors.",
                        );
                        label = "Sign in with Microsoft";
                    }
                },
                Way::Token => {
                    y += self.shell.labelled(
                        ui,
                        [x, y],
                        w,
                        "Token or cookie",
                        &a.token,
                        "Paste a token or cookie header",
                        Slot::Dialog(TOKEN),
                        None,
                    ) + 12.0;
                    y += note(
                        ui,
                        y,
                        "Paste a Minecraft access token or Microsoft refresh token. Cookie .txt files can be dropped into the launcher.",
                    );
                }
                Way::Access => {
                    y += self.shell.labelled(
                        ui,
                        [x, y],
                        w,
                        "Token or cookie",
                        &a.access,
                        "Paste a token or cookie header",
                        Slot::Dialog(TOKEN),
                        None,
                    ) + 12.0;
                    y += note(ui, y, "Paste an access or refresh token; Mors detects its type.");
                }
                Way::Refresh => {
                    y += self.shell.labelled(
                        ui,
                        [x, y],
                        w,
                        "Token or cookie",
                        &a.refresh,
                        "Paste a token or cookie header",
                        Slot::Dialog(TOKEN),
                        None,
                    ) + 12.0;
                    y += note(ui, y, "Paste an access or refresh token; Mors detects its type.");
                }
                Way::Offline => {
                    y += self.shell.labelled(
                        ui,
                        [x, y],
                        w,
                        "Name",
                        &a.name,
                        "3 to 16 letters, digits or _",
                        Slot::Dialog(TOKEN),
                        None,
                    ) + 12.0;
                    y += note(ui, y, "For servers that do not check accounts.");
                }
            }
            if let Some(why) = &a.error {
                y += ui.paragraph([x, y], w, &tr(why), medium(15), BAD) + 14.0;
            }
            let waits = match self.waiting {
                None => None,
                Some(Way::Microsoft) if self.code.is_some() => None,
                Some(Way::Microsoft) => Some("Opening the browser"),
                Some(Way::Offline) => Some("Adding"),
                Some(_) => Some("Checking the token"),
            };
            match waits {
                Some(words) => ui.button(
                    [x, y, w, H],
                    &self.shell.busy.clone().unwrap_or_else(|| tr(words).into_owned()),
                    None,
                    Look::Off,
                    Hit::DialogOk,
                ),
                None => ui.button([x, y, w, H], &tr(label), None, Look::Main, Hit::DialogOk),
            }
            y + H - at[1]
        });
    }
}

impl Part for AccountsWindow {
    fn shell(&mut self) -> &mut Shell {
        &mut self.shell
    }

    fn frame(&mut self, cx: &Ctx) -> Vec<Draw> {
        self.shell.panes.clear();
        let mut ui = Ui::new(cx);
        ui.block(self.shell.menu || self.dialog.is_some());
        let (win, inner) = plate(&mut ui, 1120.0, 660.0);
        let top = self.draw_bar(&mut ui, inner);
        let tall = (inner[1] + inner[3] - top).max(0.0);
        let mut more = None;
        if self.data.list.is_empty() {
            let text = "No accounts yet. Sign in with Microsoft, or add a token or an offline name.";
            empty(&mut ui, [inner[0], top, inner[2], tall], text, Some(("Add account", Hit::Add)));
        } else {
            let side = 340.0_f32.min((inner[2] * 0.42).round());
            let gap = if side < 340.0 { 14.0 } else { 22.0 };
            let view = [inner[0], top, inner[2] - side - gap, tall];
            let shown: Vec<Account> = self.shown().into_iter().cloned().collect();
            if shown.is_empty() {
                let text = if self.shell.search.text.trim().is_empty() {
                    "No accounts of this kind"
                } else {
                    "No account by that name"
                };
                empty(&mut ui, view, text, None);
            }
            for (i, r) in self.shell.rows(&mut ui, view, shown.len()) {
                self.draw_row(&mut ui, r, &shown[i]);
            }
            self.shell.end_rows(&mut ui, view);
            if let Some(a) = self.chosen() {
                more = Some(self.draw_side(&mut ui, [view[0] + view[2] + gap, top, side, tall], a));
            }
        }
        match &self.dialog {
            Some(Dialog::Add(a)) => self.draw_add(&mut ui, a),
            Some(Dialog::Remove(id)) => {
                if let Some(a) = self.account(id) {
                    let text = match a.kind {
                        AccountKind::Microsoft => {
                            "Its sign-in is forgotten, in the launcher too. To use it again you sign in again."
                        }
                        AccountKind::Offline => "It goes from the launcher too.",
                        _ => "Its token is deleted, in the launcher too. To use it again you need a token.",
                    };
                    confirm(&mut ui, &trf("Remove {name}?", &[("name", &a.name)]), text, "Remove");
                }
            }
            None => {}
        }
        if let (true, Some(by)) = (self.shell.menu, more) {
            let words: Vec<_> = self.more().into_iter().map(|(icon, words, what)| (icon, tr(words), what)).collect();
            let rows: Vec<_> =
                words.iter().map(|(icon, words, what)| (*icon, &**words, *what == More::Remove)).collect();
            self.shell.draw_menu(&mut ui, by, &rows);
        }
        // The dialog's button tells what is being done.
        if !(self.waiting.is_some() && self.dialog.is_some() && self.shell.toast.is_none()) {
            self.shell.draw_toast(&mut ui, win);
        }
        self.shell.hits = ui.hits;
        ui.draws
    }

    fn click(&mut self, hit: Hit, p: [f32; 2]) -> Vec<Act> {
        match hit {
            Hit::Row(id) => self.select(&id),
            Hit::Use(id) => {
                self.select(&id);
                return vec![Act::UseAccount(id)];
            }
            Hit::Pick(n) => {
                self.filter = n;
                self.shell.list = kit::Scroll::default();
            }
            Hit::Add => self.open_add(Way::Microsoft, None),
            Hit::NewToken => {
                let (way, app) = match self.chosen().map(|a| a.kind.clone()) {
                    Some(AccountKind::Access | AccountKind::Refresh { .. }) => (Way::Token, None),
                    _ => (Way::Microsoft, None),
                };
                self.open_add(way, app);
            }
            Hit::Skin => self.turning = Some(p),
            Hit::Way(n) => {
                let acts = self.cancel();
                if let Some(Dialog::Add(a)) = &mut self.dialog {
                    a.way = WAYS[n].0;
                    a.error = None;
                }
                self.focus_first();
                return acts;
            }
            Hit::CopyCode => {
                if let Some((_, code)) = self.code.clone() {
                    self.shell.say("Code copied", true);
                    return vec![Act::CopyText(code)];
                }
            }
            Hit::DialogOk => {
                if let Some(Dialog::Remove(id)) = &self.dialog {
                    let id = id.clone();
                    self.dialog = None;
                    return vec![Act::RemoveAccount(id)];
                }
                return self.submit();
            }
            Hit::MenuRow(n) => {
                let Some(a) = self.chosen().cloned() else { return Vec::new() };
                match self.more().get(n).map(|m| m.2) {
                    Some(More::Check) => return vec![Act::CheckAccount(a.id)],
                    Some(More::CopyName) => {
                        self.shell.say("Name copied", true);
                        return vec![Act::CopyText(a.name)];
                    }
                    Some(More::CopyUuid) => {
                        self.shell.say("UUID copied", true);
                        return vec![Act::CopyText(a.uuid.unwrap_or_default())];
                    }
                    Some(More::Remove) => self.dialog = Some(Dialog::Remove(a.id)),
                    None => {}
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn field(&mut self, slot: Slot) -> Option<&mut Field> {
        match (slot, &mut self.dialog) {
            (Slot::Search, _) => Some(&mut self.shell.search),
            (Slot::Dialog(n), Some(Dialog::Add(a))) => match (a.way, n) {
                (Way::Token, TOKEN) => Some(&mut a.token),
                (Way::Access, TOKEN) => Some(&mut a.access),
                (Way::Refresh, TOKEN) => Some(&mut a.refresh),
                (Way::Refresh, APP) => Some(&mut a.app),
                (Way::Offline, TOKEN) => Some(&mut a.name),
                _ => None,
            },
            _ => None,
        }
    }

    fn slots(&self) -> Vec<Slot> {
        match &self.dialog {
            Some(Dialog::Add(a)) => match a.way {
                Way::Microsoft => Vec::new(),
                _ => vec![Slot::Dialog(TOKEN)],
            },
            Some(_) => Vec::new(),
            None => vec![Slot::Search],
        }
    }

    fn limit(&self, slot: Slot) -> usize {
        match (slot, &self.dialog) {
            (Slot::Dialog(TOKEN), Some(Dialog::Add(a))) if a.way == Way::Offline => 16,
            // A cut token is no token: the room is far above any real one.
            (Slot::Dialog(TOKEN), _) => 32_768,
            _ => 64,
        }
    }

    fn typed(&mut self, slot: Slot) {
        match (slot, &mut self.dialog) {
            (Slot::Dialog(_), Some(Dialog::Add(a))) => a.error = None,
            _ => self.shell.list = kit::Scroll::default(),
        }
    }

    fn enter(&mut self, _slot: Option<Slot>) -> Vec<Act> {
        // Enter does not open the page a second time: the first Enter may still be held.
        if self.waiting.is_some() { Vec::new() } else { self.submit() }
    }

    fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    fn close_dialog(&mut self) -> Vec<Act> {
        self.dialog = None;
        self.cancel()
    }

    fn closing(&mut self) -> Vec<Act> {
        self.cancel()
    }

    fn drag(&mut self, p: [f32; 2]) {
        if let Some(from) = self.turning {
            self.turning = Some(p);
            self.yaw = (self.yaw + (p[0] - from[0]) * 0.7) % 360.0;
            self.pitch = (self.pitch - (p[1] - from[1]) * 0.4).clamp(-50.0, 40.0);
        }
    }

    fn release(&mut self) {
        self.turning = None;
    }
}

impl From<AccountsWindow> for Window {
    fn from(w: AccountsWindow) -> Window {
        Window::Accounts(w)
    }
}
