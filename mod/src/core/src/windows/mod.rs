//! The windows Accounts, Proxies and Profiles: what they show, where, and what a click or a key
//! asks for (`Act`). Free of game types, files and threads: the game side hands in the lists
//! (`set_data`, again whenever they change: the launcher may change them at any time), carries out
//! the acts and tells what came of them (`say`, `busy`, and the sign-in's own answers).

pub mod accounts;
pub mod profiles;
pub mod proxies;

pub use accounts::AccountsWindow;
pub use profiles::ProfilesWindow;
pub use proxies::ProxiesWindow;

use crate::kit::{
    self, Align, Argb, BAD, BG, Ctx, DIM, Draw, ENTER, ESCAPE, Field, GOOD, INK, Look, POP, Rect, S1, Scroll, Ui, bold,
    ease, fade, medium, wrap,
};
use crate::lang::{tr, trf, trn};
use crate::proxy::Proxy;
use std::fmt;

/// What a window asks of the game side.
#[derive(Clone, PartialEq, Eq)]
pub enum Act {
    Close,
    /// Names, UUIDs and the sign-in page's code: never a token.
    CopyText(String),

    UseAccount(String),
    CheckAccount(String),
    RemoveAccount(String),
    /// Start the sign-in and open its page when there is one; then `sign_in_code`, `sign_in_done`.
    SignInMicrosoft,
    /// The sign-in's page once more.
    OpenLink(String),
    /// The sign-in is not wanted any more: nothing of it is to be answered.
    CancelSignIn,
    /// Account actions are answered by `sign_in_done` or the launcher's broker.
    AddToken {
        text: String,
    },
    AddAccess {
        token: String,
    },
    /// `app` is the ID of the app that issued the token, where the player gave one.
    AddRefresh {
        token: String,
        app: Option<String>,
    },
    AddOffline {
        name: String,
    },

    /// Makes it the current one and turns proxies on.
    UseProxy(String),
    SetProxyOn(bool),
    AddProxy(Proxy),
    /// Every proxy in the text (`proxies::found`).
    AddProxies(String),
    AddProxiesFromClipboard,
    EditProxy {
        id: String,
        proxy: Proxy,
    },
    RemoveProxy(String),
    CheckProxy(String),
    CheckAllProxies,

    UseProfile(String),
    /// A copy of the current one under this name.
    NewProfile(String),
    RenameProfile {
        from: String,
        to: String,
    },
    /// A copy of this one, under a free name near its own.
    CopyProfile(String),
    DeleteProfile(String),
    /// The player's changes to a profile from Mors undone.
    ResetProfile(String),
    ImportProfile,
    ExportProfile(String),
    OpenProfilesFolder,
    SetProfileServers {
        name: String,
        servers: Vec<String>,
    },
    SetProfileHud {
        name: String,
        own: bool,
    },
    RestoreProfile {
        name: String,
        version: u64,
    },
    /// The earlier versions of this profile are wanted: answer with `ProfilesWindow::set_versions`.
    ListVersions(String),
}

/// Says what is asked, not with what: tokens, passwords, and the code and page of a sign-in must
/// not end up in a log.
impl fmt::Debug for Act {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = |f: &mut fmt::Formatter<'_>, name: &str, id: &str| f.debug_tuple(name).field(&id).finish();
        match self {
            Act::Close => f.write_str("Close"),
            Act::CopyText(_) => f.write_str("CopyText(..)"),
            Act::UseAccount(a) => id(f, "UseAccount", a),
            Act::CheckAccount(a) => id(f, "CheckAccount", a),
            Act::RemoveAccount(a) => id(f, "RemoveAccount", a),
            Act::SignInMicrosoft => f.write_str("SignInMicrosoft"),
            Act::OpenLink(_) => f.write_str("OpenLink(..)"),
            Act::CancelSignIn => f.write_str("CancelSignIn"),
            Act::AddToken { .. } => f.write_str("AddToken { .. }"),
            Act::AddAccess { .. } => f.write_str("AddAccess { .. }"),
            Act::AddRefresh { .. } => f.write_str("AddRefresh { .. }"),
            Act::AddOffline { name } => f.debug_struct("AddOffline").field("name", name).finish(),
            Act::UseProxy(p) => id(f, "UseProxy", p),
            Act::SetProxyOn(on) => f.debug_tuple("SetProxyOn").field(on).finish(),
            Act::AddProxy(p) => id(f, "AddProxy", &p.address()),
            Act::AddProxies(_) => f.write_str("AddProxies(..)"),
            Act::AddProxiesFromClipboard => f.write_str("AddProxiesFromClipboard"),
            Act::EditProxy { id, proxy } => {
                f.debug_struct("EditProxy").field("id", id).field("address", &proxy.address()).finish_non_exhaustive()
            }
            Act::RemoveProxy(p) => id(f, "RemoveProxy", p),
            Act::CheckProxy(p) => id(f, "CheckProxy", p),
            Act::CheckAllProxies => f.write_str("CheckAllProxies"),
            Act::UseProfile(p) => id(f, "UseProfile", p),
            Act::NewProfile(p) => id(f, "NewProfile", p),
            Act::RenameProfile { from, to } => {
                f.debug_struct("RenameProfile").field("from", from).field("to", to).finish()
            }
            Act::CopyProfile(p) => id(f, "CopyProfile", p),
            Act::DeleteProfile(p) => id(f, "DeleteProfile", p),
            Act::ResetProfile(p) => id(f, "ResetProfile", p),
            Act::ImportProfile => f.write_str("ImportProfile"),
            Act::ExportProfile(p) => id(f, "ExportProfile", p),
            Act::OpenProfilesFolder => f.write_str("OpenProfilesFolder"),
            Act::SetProfileServers { name, servers } => {
                f.debug_struct("SetProfileServers").field("name", name).field("servers", servers).finish()
            }
            Act::SetProfileHud { name, own } => {
                f.debug_struct("SetProfileHud").field("name", name).field("own", own).finish()
            }
            Act::ListVersions(p) => id(f, "ListVersions", p),
            Act::RestoreProfile { name, version } => {
                f.debug_struct("RestoreProfile").field("name", name).field("version", version).finish()
            }
        }
    }
}

/// One of the windows. Each has its own `set_data`; the rest is the same for all.
#[allow(clippy::large_enum_variant, reason = "one window is open at a time; boxing would only add indirection")]
pub enum Window {
    Accounts(AccountsWindow),
    Proxies(ProxiesWindow),
    Profiles(ProfilesWindow),
}

/// The place of a text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Search,
    Side(usize),
    Dialog(usize),
}

/// What is under the pointer. Things in lists go by their id: the list may have changed since
/// the frame that was clicked.
#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Outside,
    /// A window's or a dialog's plate: takes the click and does nothing.
    Body,
    Field(Slot),
    More,
    MenuShade,
    MenuRow(usize),
    DialogShade,
    DialogClose,
    DialogOk,
    Row(String),
    Use(String),
    /// The window's main button: a new account, proxy or profile.
    Add,
    /// A choice of a row of choices (accounts' filter, a proxy's type).
    Pick(usize),
    /// A way to add an account.
    Way(usize),
    Skin,
    NewToken,
    CopyCode,
    Power,
    CheckAll,
    Check,
    Remove,
    Folder,
    Import,
    Export,
    OwnHud,
    AllModules,
    Version(u64),
}

/// Something the wheel scrolls.
#[derive(Clone, Copy, PartialEq)]
enum Pane {
    List,
    Side,
    Dialog,
}

struct Toast {
    text: String,
    good: bool,
    /// Its first frame.
    since: Option<u64>,
}

/// What every window keeps.
#[derive(Default)]
struct Shell {
    /// Unix seconds.
    now: u64,
    hits: Vec<(Rect, Hit)>,
    panes: Vec<(Rect, Pane)>,
    focus: Option<Slot>,
    menu: bool,
    search: Field,
    list: Scroll,
    side: Scroll,
    dialog: Scroll,
    toast: Option<Toast>,
    busy: Option<String>,
}

const DIALOG: Argb = 0xFF12_1215;
const TAB: &str = "key.keyboard.tab";
const PAD_ENTER: &str = "key.keyboard.keypad.enter";
/// What the bar and the rows measure: a button's height, a row's, what follows the bar.
const H: f32 = 36.0;
const ROW: f32 = 58.0;

/// A window's own part; `Window` does what they have in common.
trait Part {
    fn shell(&mut self) -> &mut Shell;
    fn frame(&mut self, cx: &Ctx) -> Vec<Draw>;
    fn click(&mut self, hit: Hit, p: [f32; 2]) -> Vec<Act>;
    fn field(&mut self, slot: Slot) -> Option<&mut Field>;
    /// The fields there are now, in Tab's order.
    fn slots(&self) -> Vec<Slot>;
    fn limit(&self, slot: Slot) -> usize;
    /// The field takes several lines: Enter is one more.
    fn many_lines(&self, _slot: Slot) -> bool {
        false
    }
    /// Its text changed.
    fn typed(&mut self, _slot: Slot) {}
    /// It was left: what is in it is kept, if it can be.
    fn leave(&mut self, _slot: Slot) -> Vec<Act> {
        Vec::new()
    }
    /// Escape in it: what was there before.
    fn revert(&mut self, _slot: Slot) {}
    fn enter(&mut self, slot: Option<Slot>) -> Vec<Act>;
    fn dialog_open(&self) -> bool;
    fn close_dialog(&mut self) -> Vec<Act>;
    /// Escape with nothing else open: whether there was something left to close before the window.
    fn step_back(&mut self) -> bool {
        false
    }
    fn closing(&mut self) -> Vec<Act> {
        Vec::new()
    }
    fn drag(&mut self, _p: [f32; 2]) {}
    fn release(&mut self) {}
}

impl Window {
    fn part(&mut self) -> &mut dyn Part {
        match self {
            Window::Accounts(w) => w,
            Window::Proxies(w) => w,
            Window::Profiles(w) => w,
        }
    }

    /// The time (Unix seconds), for what is left of a token and how old a version is.
    pub fn set_now(&mut self, now: u64) {
        self.part().shell().now = now;
    }

    /// A short line over the window's foot that goes by itself; it also ends `busy`.
    pub fn say(&mut self, text: &str, good: bool) {
        self.part().shell().say(text, good);
    }

    /// What is being done right now ("Checking 3 of 5"), until `say` or none.
    pub fn busy(&mut self, text: Option<&str>) {
        self.part().shell().busy = text.filter(|t| !t.is_empty()).map(|t| tr(t).into_owned());
    }

    /// Whether a text field has the keys.
    pub fn typing(&mut self) -> bool {
        self.part().shell().focus.is_some()
    }

    pub fn frame(&mut self, cx: &Ctx) -> Vec<Draw> {
        self.part().frame(cx)
    }

    /// A mouse button went down (0 is the left one).
    pub fn press(&mut self, p: [f32; 2], button: u8) -> Vec<Act> {
        let part = self.part();
        if button != 0 {
            return Vec::new();
        }
        let Some((_, hit)) = kit::at(&part.shell().hits, p) else { return Vec::new() };
        let was = part.shell().focus;
        let mut acts = if was.map(Hit::Field).as_ref() == Some(&hit) { Vec::new() } else { leave(part) };
        match hit {
            Hit::Body => {}
            // The click that leaves a field only leaves it.
            Hit::Outside if was.is_some() => {}
            Hit::Outside => acts.extend(close(part)),
            Hit::Field(slot) => {
                part.shell().focus = Some(slot);
                if let Some(f) = part.field(slot) {
                    f.deselect();
                }
            }
            Hit::More => part.shell().menu = true,
            Hit::MenuShade => part.shell().menu = false,
            Hit::DialogShade | Hit::DialogClose => acts.extend(end_dialog(part)),
            hit => {
                part.shell().menu = false;
                acts.extend(part.click(hit, p));
            }
        }
        acts
    }

    pub fn release(&mut self) {
        self.part().release();
    }

    /// The mouse moved with its button down.
    pub fn drag(&mut self, p: [f32; 2]) {
        self.part().drag(p);
    }

    /// The wheel, in notches (up is positive).
    pub fn scroll(&mut self, p: [f32; 2], notches: f32) {
        let part = self.part();
        let dialog = part.dialog_open();
        let shell = part.shell();
        if shell.menu {
            return;
        }
        let pane = shell
            .panes
            .iter()
            .rev()
            .find(|(r, pane)| kit::inside(*r, p) && (*pane == Pane::Dialog) == dialog)
            .map(|(_, pane)| *pane);
        match pane {
            Some(Pane::List) => shell.list.wheel(notches),
            Some(Pane::Side) => shell.side.wheel(notches),
            Some(Pane::Dialog) => shell.dialog.wheel(notches),
            None => {}
        }
    }

    /// A key by the game's name; `command` is Cmd on a Mac and Ctrl elsewhere. What Cmd+V pastes
    /// comes through `paste`.
    pub fn key(&mut self, key: &str, shift: bool, command: bool) -> Vec<Act> {
        let part = self.part();
        let focus = part.shell().focus;
        match key {
            ESCAPE => return escape(part),
            _ if part.shell().menu => {}
            ENTER | PAD_ENTER => {
                if let Some(slot) = focus.filter(|s| part.many_lines(*s) && !command) {
                    if let Some(f) = part.field(slot) {
                        replace_selected(f);
                        f.text.push('\n');
                    }
                    part.typed(slot);
                } else {
                    return part.enter(focus);
                }
            }
            TAB => return tab(part, shift),
            "key.keyboard.a" if command => {
                if let Some(f) = focus.and_then(|s| part.field(s)) {
                    f.select_all();
                }
            }
            "key.keyboard.f" if command && !part.dialog_open() && part.slots().contains(&Slot::Search) => {
                let acts = leave(part);
                set_focus(part, Some(Slot::Search));
                return acts;
            }
            _ => {
                if let Some(slot) = focus {
                    let many = part.many_lines(slot);
                    if part.field(slot).is_some_and(|f| if many { f.key_at_end(key) } else { f.key(key) }) {
                        part.typed(slot);
                    }
                }
            }
        }
        Vec::new()
    }

    pub fn char(&mut self, c: char) {
        let part = self.part();
        let Some(slot) = part.shell().focus.filter(|_| !c.is_control()) else { return };
        let limit = part.limit(slot);
        if let Some(f) = part.field(slot)
            && (f.all_selected() || f.text.chars().count() < limit)
        {
            f.char(c);
            part.typed(slot);
        }
    }

    pub fn paste(&mut self, text: &str) {
        let part = self.part();
        let Some(slot) = part.shell().focus else { return };
        let (limit, lines) = (part.limit(slot), part.many_lines(slot));
        if let Some(f) = part.field(slot) {
            if lines {
                replace_selected(f);
                f.text.extend(
                    text.replace("\r\n", "\n")
                        .chars()
                        .map(|c| if c == '\r' { '\n' } else { c })
                        .filter(|c| *c == '\n' || !c.is_control()),
                );
            } else {
                f.paste(text);
            }
            if let Some((cut, _)) = f.text.char_indices().nth(limit) {
                f.text.truncate(cut);
            }
            part.typed(slot);
        }
    }
}

fn replace_selected(f: &mut Field) {
    if f.all_selected() {
        f.text.clear();
    }
    f.to_end();
}

/// The field that has the keys let go of.
fn leave(part: &mut dyn Part) -> Vec<Act> {
    match part.shell().focus.take() {
        Some(slot) => {
            if let Some(f) = part.field(slot) {
                f.deselect();
            }
            part.leave(slot)
        }
        None => Vec::new(),
    }
}

/// Gives a field the keys, all of it selected; none takes them away without keeping anything.
fn set_focus(part: &mut dyn Part, slot: Option<Slot>) {
    part.shell().focus = slot;
    if let Some(f) = slot.and_then(|s| part.field(s)) {
        f.select_all();
    }
}

fn end_dialog(part: &mut dyn Part) -> Vec<Act> {
    part.shell().focus = None;
    part.shell().dialog = Scroll::default();
    part.close_dialog()
}

fn close(part: &mut dyn Part) -> Vec<Act> {
    let mut acts = leave(part);
    acts.extend(part.closing());
    acts.push(Act::Close);
    acts
}

/// What lies on top goes first: a menu, a dialog, a field's keys, a new row, the window.
fn escape(part: &mut dyn Part) -> Vec<Act> {
    if std::mem::take(&mut part.shell().menu) {
        return Vec::new();
    }
    if part.dialog_open() {
        return end_dialog(part);
    }
    if let Some(slot) = part.shell().focus.take() {
        if slot == Slot::Search {
            part.shell().search.text.clear();
        }
        if let Some(f) = part.field(slot) {
            f.deselect();
        }
        part.revert(slot);
        return Vec::new();
    }
    if part.step_back() {
        return Vec::new();
    }
    close(part)
}

fn tab(part: &mut dyn Part, back: bool) -> Vec<Act> {
    let slots = part.slots();
    if slots.is_empty() {
        return Vec::new();
    }
    let at = part.shell().focus.and_then(|s| slots.iter().position(|x| *x == s));
    let next = match (at, back) {
        (Some(i), false) => (i + 1) % slots.len(),
        (Some(i), true) => (i + slots.len() - 1) % slots.len(),
        (None, false) => 0,
        (None, true) => slots.len() - 1,
    };
    let acts = leave(part);
    set_focus(part, Some(slots[next]));
    acts
}

impl Shell {
    fn say(&mut self, text: &str, good: bool) {
        self.busy = None;
        self.toast = (!text.is_empty()).then(|| Toast { text: tr(text).into_owned(), good, since: None });
    }

    /// Whether what is typed into the search is in one of `texts`.
    fn finds(&self, texts: &[&str]) -> bool {
        let q = self.search.text.trim().to_lowercase();
        q.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&q))
    }

    fn draw_field(&self, ui: &mut Ui<Hit>, r: Rect, icon: Option<&'static str>, f: &Field, hint: &str, slot: Slot) {
        let mut f = f.clone();
        f.focused = self.focus == Some(slot);
        // A token is thousands of characters: as dots, the first of them are as good as all.
        if f.secret
            && let Some((cut, _)) = f.text.char_indices().nth(80)
        {
            f.text.truncate(cut);
        }
        ui.field(r, icon, &f, &tr(hint), Hit::Field(slot));
    }

    /// A field with its words above; how high both are.
    #[allow(
        clippy::too_many_arguments,
        reason = "a pure function over independent values; a parameter struct would only add noise"
    )]
    fn labelled(
        &self,
        ui: &mut Ui<Hit>,
        at: [f32; 2],
        w: f32,
        label: &str,
        f: &Field,
        hint: &str,
        slot: Slot,
        view: Option<Rect>,
    ) -> f32 {
        ui.line([at[0], at[1], w, 18.0], &tr(label), medium(14), DIM, Align::Left);
        let r = [at[0], at[1] + 23.0, w, H];
        match view {
            Some(view) => self.field_in(ui, view, r, f, hint, slot),
            None => self.draw_field(ui, r, None, f, hint, slot),
        }
        59.0
    }

    /// A field in something scrolled and cut to `view`. Clips don't nest, and a field cuts its own
    /// text: so the outer one is lifted while all of the field is in sight.
    fn field_in(&self, ui: &mut Ui<Hit>, view: Rect, r: Rect, f: &Field, hint: &str, slot: Slot) {
        let (top, foot) = (r[1].max(view[1]), (r[1] + r[3]).min(view[1] + view[3]));
        if top >= foot {
            return;
        }
        ui.unclip();
        if foot - top < r[3] {
            ui.clip([r[0], top, r[2], foot - top]);
            self.draw_field(ui, r, None, f, hint, slot);
            ui.unclip();
        } else {
            self.draw_field(ui, r, None, f, hint, slot);
        }
        ui.clip(view);
    }

    /// Cuts to `view` and gives the rows in sight, by their place among `n`. Ends with `end_rows`.
    fn rows(&mut self, ui: &mut Ui<Hit>, view: Rect, n: usize) -> Vec<(usize, Rect)> {
        let top = view[1] + self.list.lay(n as f32 * ROW, view[3]);
        self.panes.push((view, Pane::List));
        ui.clip(view);
        let w = if self.list.content > view[3] { view[2] - 10.0 } else { view[2] };
        (0..n)
            .map(|i| (i, [view[0], top + i as f32 * ROW, w, ROW]))
            .filter(|(_, r)| r[1] + ROW > view[1] && r[1] < view[1] + view[3])
            .collect()
    }

    fn end_rows(&self, ui: &mut Ui<Hit>, view: Rect) {
        ui.unclip();
        ui.scrollbar(view, &self.list);
    }

    /// The open menu under its button.
    fn draw_menu(&self, ui: &mut Ui<Hit>, by: Rect, rows: &[(&'static str, &str, bool)]) {
        ui.block(false);
        ui.hit([0.0, 0.0, ui.cx.size[0], ui.cx.size[1]], Hit::MenuShade);
        ui.menu(by, rows, Hit::MenuRow);
    }

    /// What was said last, or what is being done, over the window's foot.
    fn draw_toast(&mut self, ui: &mut Ui<Hit>, win: Rect) {
        let now = ui.cx.now_ms;
        let mut line = None;
        if let Some(t) = &mut self.toast {
            let age = now.saturating_sub(*t.since.get_or_insert(now));
            // What went wrong is longer and worth reading to its end.
            let life = if t.good { 2200 } else { 3000 + t.text.chars().count() as u64 * 40 };
            if age < life {
                let a = ease(age as f32 / 140.0).min((life - age) as f32 / 140.0).min(1.0);
                line = Some((t.text.clone(), if t.good { INK } else { BAD }, a));
            }
        }
        if line.is_none() {
            self.toast = None;
            line = self.busy.clone().map(|b| (b, DIM, 1.0));
        }
        let Some((text, ink, a)) = line else { return };
        let font = medium(15);
        let room = (win[2] - 84.0).max(60.0);
        let lines = wrap(&text, room, font, ui.cx.width);
        let w = lines.iter().map(|l| ui.width(l, font)).fold(0.0, f32::max).min(room) + 36.0;
        let step = font.line() + 2.0;
        let h = lines.len() as f32 * step + 20.0;
        let r = [(win[0] + (win[2] - w) / 2.0).round(), (win[1] + win[3] - h - 24.0 + (1.0 - a) * 10.0).round(), w, h];
        ui.rect(r, 11.0, fade(POP, a));
        for (n, l) in lines.iter().enumerate() {
            ui.line([r[0] + 18.0, r[1] + 10.0 + n as f32 * step, w - 36.0, step], l, font, fade(ink, a), Align::Middle);
        }
    }
}

/// The window's plate in the middle of the screen, no larger than it: the plate, the room in it.
fn plate(ui: &mut Ui<Hit>, w: f32, h: f32) -> (Rect, Rect) {
    let [sw, sh] = ui.cx.size;
    let (w, h) = (w.min(sw - 24.0).max(120.0), h.min(sh - 24.0).max(120.0));
    let r = [((sw - w) / 2.0).round(), ((sh - h) / 2.0).round(), w, h];
    ui.hit([0.0, 0.0, sw, sh], Hit::Outside);
    ui.rect(r, 20.0, BG);
    ui.hit(r, Hit::Body);
    let pad = if w < 760.0 || h < 480.0 { 14.0 } else { 24.0 };
    (r, [r[0] + pad, r[1] + pad, w - 2.0 * pad, h - 2.0 * pad])
}

/// The window's name at the bar's left end; how wide it is.
fn heading(ui: &mut Ui<Hit>, inner: Rect, text: &str) -> f32 {
    ui.line([inner[0], inner[1], inner[2], H], &tr(text), bold(22), INK, Align::Left)
}

/// A button whose right end is `right`; its rect.
fn button_left_of(
    ui: &mut Ui<Hit>,
    right: f32,
    y: f32,
    label: &str,
    icon: Option<&'static str>,
    look: Look,
    hit: Hit,
) -> Rect {
    let label = tr(label);
    let w = if label.is_empty() { H } else { ui.button_width(&label, icon) };
    let r = [right - w, y, w, H];
    ui.button(r, &label, icon, look, hit);
    r
}

/// How wide `Ui::choices` is when it is not told.
fn choices_width(ui: &Ui<Hit>, names: &[&str]) -> f32 {
    names.iter().map(|n| (ui.width(n, medium(14)) + 26.0).round()).sum::<f32>() + 6.0
}

/// "Current" with its check, at the right end of `r`; how wide it is.
fn current(ui: &mut Ui<Hit>, r: Rect) -> f32 {
    let accent = ui.cx.accent;
    let w = ui.line(r, &tr("Current"), medium(15), accent, Align::Right);
    ui.icon_in([r[0] + r[2] - w - 24.0, r[1], 17.0, r[3]], "check", 17.0, accent);
    w + 24.0
}

fn row_plate(ui: &mut Ui<Hit>, r: Rect, selected: bool) {
    if selected {
        ui.rect(r, 11.0, kit::S2);
    } else if ui.hover(r) {
        ui.rect(r, 11.0, S1);
    }
}

/// What an empty list says, with the button that helps.
fn empty(ui: &mut Ui<Hit>, view: Rect, text: &str, button: Option<(&str, Hit)>) {
    let w = view[2].min(420.0);
    let font = medium(15);
    let lines = wrap(&tr(text), w, font, ui.cx.width);
    let step = font.line() + 2.0;
    let tall = lines.len() as f32 * step + if button.is_some() { 16.0 + H } else { 0.0 };
    let mut y = (view[1] + ((view[3] - tall) / 2.0).max(0.0)).round();
    for l in &lines {
        ui.line([view[0], y, view[2], step], l, font, DIM, Align::Middle);
        y += step;
    }
    if let Some((label, hit)) = button {
        let label = tr(label);
        let w = ui.button_width(&label, Some("plus"));
        ui.button([(view[0] + (view[2] - w) / 2.0).round(), y + 16.0, w, H], &label, Some("plus"), Look::Main, hit);
    }
}

/// A dialog over everything, as high as its body (which says how high that is).
#[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
fn dialog(ui: &mut Ui<Hit>, w: f32, title: &str, body: &dyn Fn(&mut Ui<Hit>, [f32; 2], f32) -> f32) {
    ui.block(false);
    ui.shade(Hit::DialogShade);
    let [sw, sh] = ui.cx.size;
    let w = w.min(sw - 24.0).max(120.0);
    let tall = body(&mut Ui::new(ui.cx), [0.0, 0.0], w - 44.0) + 96.0;
    let (x, y) = (((sw - w) / 2.0).round(), ((sh - tall) / 2.0).max(8.0).round());
    ui.rect([x, y, w, tall], 18.0, DIALOG);
    ui.hit([x, y, w, tall], Hit::Body);
    ui.line([x + 22.0, y + 22.0, w - 88.0, H], &tr(title), bold(22), INK, Align::Left);
    ui.button([x + w - 22.0 - H, y + 22.0, H, H], "", Some("x"), Look::Quiet, Hit::DialogClose);
    body(ui, [x + 22.0, y + 74.0], w - 44.0);
}

/// Asks before something is taken away. Only a click says yes: Enter is pressed too easily.
fn confirm(ui: &mut Ui<Hit>, title: &str, text: &str, yes: &str) {
    dialog(ui, 440.0, title, &|ui, at, w| {
        let h = ui.paragraph(at, w, &tr(text), medium(15), DIM) + 16.0;
        let half = ((w - 8.0) / 2.0).floor();
        ui.button([at[0], at[1] + h, half, H], &tr("Cancel"), None, Look::Plain, Hit::DialogClose);
        ui.button([at[0] + w - half, at[1] + h, half, H], &tr(yes), None, Look::Bad, Hit::DialogOk);
        h + H
    });
}

/// After the list changed: the selected one if it is still there, else the one now in its place,
/// else the current one or the first.
fn keep_selected(selected: &mut Option<String>, before: &[&str], now: &[&str], current: Option<&str>) {
    if selected.as_deref().is_some_and(|s| now.contains(&s)) {
        return;
    }
    let place = selected
        .as_deref()
        .and_then(|s| before.iter().position(|b| *b == s))
        .and_then(|i| now.get(i.min(now.len().saturating_sub(1))));
    let pick = place.copied().or(current.filter(|c| now.contains(c))).or(now.first().copied());
    *selected = pick.map(str::to_owned);
}

/// A switch on its way (100 ms).
#[derive(Default)]
struct Slide {
    at: f32,
    last: Option<u64>,
}

impl Slide {
    fn step(&mut self, on: bool, now_ms: u64) -> f32 {
        let to = if on { 1.0 } else { 0.0 };
        let by = self.last.map_or(1.0, |l| now_ms.saturating_sub(l) as f32 / 100.0);
        self.last = Some(now_ms);
        self.at = if self.at < to { (self.at + by).min(to) } else { (self.at - by).max(to) };
        self.at
    }
}

/// "14 h left".
fn time_left(secs: u64) -> String {
    match secs {
        0..60 => tr("less than a minute left").into_owned(),
        60..3600 => trf("{n} min left", &[("n", &(secs / 60).to_string())]),
        3600..172_800 => trf("{n} h left", &[("n", &(secs / 3600).to_string())]),
        _ => trn((secs / 86_400) as usize, "{n} day left", "{n} days left"),
    }
}

/// "3 h 12 min ago": no clock time, as nothing here knows the time zone.
fn time_ago(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
    let days = trn(d as usize, "{n} day", "{n} days");
    let (h, m) = (h.to_string(), m.to_string());
    match (d, h.as_str(), m.as_str()) {
        (0, "0", "0") => tr("Just now").into_owned(),
        (0, "0", m) => trf("{m} min ago", &[("m", m)]),
        (0, h, "0") => trf("{h} h ago", &[("h", h)]),
        (0, h, m) => trf("{h} h {m} min ago", &[("h", h), ("m", m)]),
        (1..7, h, _) if h != "0" => trf("{days} {h} h ago", &[("days", &days), ("h", h)]),
        _ => trf("{days} ago", &[("days", &days)]),
    }
}

fn quality(ms: u32) -> Argb {
    match ms {
        0..60 => GOOD,
        60..130 => INK,
        _ => kit::WARN,
    }
}

#[cfg(test)]
mod tests;
