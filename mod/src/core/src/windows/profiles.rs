//! Profiles: the list, what the chosen one holds (keys, what is on), and the two options that
//! belong to it. Changes are kept at once by the game side; there is no Save.

use super::{
    Act, H, Hit, Pane, Part, ROW, Shell, Slide, Slot, Window, button_left_of, confirm, current, dialog, empty, heading,
    keep_selected, plate, row_plate, time_ago,
};
use crate::kit::{Align, BAD, Ctx, DIM, Draw, Field, INK, Look, Rect, S1, S2, S3, SOFT, Ui, bold, medium};
use crate::lang::{tr, trf};
use crate::profile;
use crate::registry::Registry;
use crate::share::Profile;
use std::collections::HashMap;

/// The servers field, by its `Slot::Side`.
const SERVERS: usize = 0;
/// How many modules are named under "Always on" before "and N more".
const SHOWN: usize = 16;
/// How many earlier versions the dialog lists.
const VERSIONS: usize = 10;

/// What a profile's text sets, read once when it arrives.
#[derive(Clone, Default)]
pub(super) struct Summary {
    /// Module name, key as shown.
    pub(super) keys: Vec<(String, String)>,
    pub(super) on: Vec<String>,
}

impl Summary {
    /// The profile over the defaults, as the game would load it.
    pub(super) fn of(text: &str) -> Summary {
        let mut r = Registry::new(crate::modules::all());
        profile::load(&mut r, text);
        let mut s = Summary::default();
        for (i, m) in r.infos() {
            let st = r.state(i);
            if st.bind.key.is_some() {
                s.keys.push((m.name.to_owned(), st.bind.label()));
            }
            if st.on && !st.hidden {
                s.on.push(m.name.to_owned());
            }
        }
        s
    }
}

pub(super) enum Dialog {
    /// A new profile (`from` none) or a new name for one.
    Name {
        from: Option<String>,
        field: Field,
        error: Option<String>,
    },
    Delete(String),
    Reset(String),
    Versions(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum More {
    Rename,
    Copy,
    Versions,
    Delete,
    Reset,
}

pub struct ProfilesWindow {
    pub(super) shell: Shell,
    pub(super) data: Vec<Profile>,
    pub(super) sums: Vec<Summary>,
    pub(super) selected: Option<String>,
    /// Selected as soon as the list has it: what was just made or renamed.
    pub(super) wanted: Option<String>,
    pub(super) servers: Field,
    /// What the field was filled from: what differs was typed here.
    pub(super) servers_base: String,
    pub(super) servers_error: Option<String>,
    pub(super) expanded: bool,
    pub(super) hud: Slide,
    /// The profile the switch was last drawn for: another one starts where it belongs.
    pub(super) hud_for: Option<String>,
    pub(super) dialog: Option<Dialog>,
    pub(super) versions: HashMap<String, Vec<u64>>,
    pub(super) more: Rect,
}

fn joined(servers: &[String]) -> String {
    servers.join(", ")
}

/// The addresses in a text, each once, or why it is not a list of them.
fn addresses(text: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|w| !w.is_empty()) {
        if word.chars().count() > 253 || word.contains(|c: char| c.is_control() || "/@\\".contains(c)) {
            return Err("A server is an address such as play.example.net, one or several, with a comma between.".into());
        }
        let word = word.to_lowercase();
        if !out.contains(&word) {
            out.push(word);
        }
    }
    Ok(out)
}

/// Whether the name does as a file's name, and is free (a name differing in case is taken, too).
fn name_problem(name: &str, taken: impl Iterator<Item = impl AsRef<str>>, own: Option<&str>) -> Option<&'static str> {
    if !profile::valid_name(name) {
        return Some("A name can't hold / \\ : * ? < > | or a quote, or be longer than 64 letters.");
    }
    let clash = taken.into_iter().any(|t| t.as_ref().eq_ignore_ascii_case(name) && Some(t.as_ref()) != own);
    clash.then_some("There is a profile with that name already.")
}

impl ProfilesWindow {
    pub fn new(data: Vec<Profile>) -> ProfilesWindow {
        let mut w = ProfilesWindow {
            shell: Shell::default(),
            data: Vec::new(),
            sums: Vec::new(),
            selected: None,
            wanted: None,
            servers: Field::new(""),
            servers_base: String::new(),
            servers_error: None,
            expanded: false,
            hud: Slide::default(),
            hud_for: None,
            dialog: None,
            versions: HashMap::new(),
            more: [0.0; 4],
        };
        w.set_data(data);
        w
    }

    /// The profiles as they are now; everything the player is doing stays, a half-typed field too.
    pub fn set_data(&mut self, data: Vec<Profile>) {
        let before: Vec<&str> = self.data.iter().map(|p| p.name.as_str()).collect();
        let now: Vec<&str> = data.iter().map(|p| p.name.as_str()).collect();
        let was = self.selected.clone();
        let current = data.iter().find(|p| p.current).map(|p| p.name.as_str());
        keep_selected(&mut self.selected, &before, &now, current);
        if matches!(&self.dialog, Some(Dialog::Delete(n) | Dialog::Reset(n) | Dialog::Versions(n)) if !now.contains(&n.as_str()))
        {
            self.dialog = None;
        }
        if matches!(&self.dialog, Some(Dialog::Name { from: Some(n), .. }) if !now.contains(&n.as_str())) {
            self.dialog = None;
        }
        // Only what changed is read again.
        let old: HashMap<&str, (&Profile, &Summary)> =
            self.data.iter().zip(&self.sums).map(|(p, s)| (p.name.as_str(), (p, s))).collect();
        let sums = data
            .iter()
            .map(|p| match old.get(p.name.as_str()) {
                Some((o, s)) if o.text == p.text => (*s).clone(),
                _ => Summary::of(&p.text),
            })
            .collect();
        self.sums = sums;
        self.versions.retain(|n, _| now.contains(&n.as_str()));
        self.data = data;
        if was == self.selected {
            let fresh = self.chosen().map(|p| joined(&p.servers));
            if let Some(fresh) = fresh
                && self.servers.text == self.servers_base
            {
                self.servers.text = fresh.clone();
                self.servers_base = fresh;
            }
        } else {
            self.show_fields();
        }
        self.take_wanted();
    }

    pub fn select(&mut self, name: &str) {
        if self.selected.as_deref() != Some(name) && self.data.iter().any(|p| p.name == name) {
            self.selected = Some(name.to_owned());
            self.show_fields();
        }
    }

    /// The earlier versions of a profile (Unix seconds, newest first); the answer to
    /// `Act::ListVersions`, and welcome at any time.
    pub fn set_versions(&mut self, name: &str, versions: Vec<u64>) {
        self.versions.insert(name.to_owned(), versions);
    }

    fn take_wanted(&mut self) {
        let Some(name) = self.wanted.clone() else { return };
        if self.data.iter().any(|p| p.name == name) {
            self.wanted = None;
            self.select(&name);
        }
    }

    fn show_fields(&mut self) {
        if matches!(self.shell.focus, Some(Slot::Side(_))) {
            self.shell.focus = None;
        }
        self.shell.side = Default::default();
        self.expanded = false;
        self.servers_error = None;
        let text = self.chosen().map(|p| joined(&p.servers)).unwrap_or_default();
        self.servers = Field::new(&text);
        self.servers_base = text;
    }

    fn at(&self, name: &str) -> Option<usize> {
        self.data.iter().position(|p| p.name == name)
    }

    fn chosen(&self) -> Option<&Profile> {
        self.selected.as_deref().and_then(|n| self.at(n)).map(|i| &self.data[i])
    }

    fn about(p: &Profile) -> &'static str {
        match (p.from_mors, p.changed) {
            (true, false) => "From Mors",
            (true, true) => "From Mors, changed by you",
            _ => "Yours|profile",
        }
    }

    pub(super) fn more_rows(p: &Profile) -> Vec<(&'static str, &'static str, More)> {
        let mut rows = Vec::new();
        // A profile from Mors keeps its name: it is found again by it.
        if !p.from_mors {
            rows.push(("pencil", "Rename", More::Rename));
        }
        rows.push(("copy", "Make a copy", More::Copy));
        rows.push(("history", "Earlier versions", More::Versions));
        if !p.from_mors {
            rows.push(("trash-2", "Delete", More::Delete));
        } else if p.changed {
            rows.push(("undo-2", "Back to Mors\u{2019} version", More::Reset));
        }
        rows
    }

    /// Keeps the servers as typed, if they are addresses and others than before.
    fn commit_servers(&mut self) -> Vec<Act> {
        let Some(i) = self.selected.as_deref().and_then(|n| self.at(n)) else { return Vec::new() };
        let list = match addresses(&self.servers.text) {
            Ok(l) => l,
            Err(why) => {
                self.servers_error = Some(why);
                return Vec::new();
            }
        };
        self.servers_error = None;
        if list == self.data[i].servers {
            return Vec::new();
        }
        self.servers_base = self.servers.text.clone();
        // Shown at once; the list as it really is comes back with the next `set_data`.
        self.data[i].servers = list.clone();
        vec![Act::SetProfileServers { name: self.data[i].name.clone(), servers: list }]
    }

    fn free_name(&self, base: &str) -> String {
        let base: String =
            base.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(24).collect();
        let base = if base.is_empty() { "profile".to_owned() } else { base };
        (1..)
            .map(|n| if n == 1 { format!("{base}-copy") } else { format!("{base}-copy{n}") })
            .find(|n| name_problem(n, self.data.iter().map(|p| p.name.as_str()), None).is_none())
            .unwrap_or_default()
    }

    fn open_name(&mut self, from: Option<String>) {
        let text = match &from {
            Some(f) => f.clone(),
            None => self.free_name(self.data.iter().find(|p| p.current).map_or("profile", |p| p.name.as_str())),
        };
        let mut field = Field::new(&text);
        field.select_all();
        self.dialog = Some(Dialog::Name { from, field, error: None });
        self.shell.focus = Some(Slot::Dialog(0));
    }

    fn submit_name(&mut self) -> Vec<Act> {
        let Some(Dialog::Name { from, field, error }) = &mut self.dialog else { return Vec::new() };
        let name = field.text.trim().to_owned();
        let taken = self.data.iter().map(|p| p.name.as_str());
        if let Some(why) = name_problem(&name, taken, from.as_deref()) {
            *error = Some(why.to_owned());
            return Vec::new();
        }
        let from = from.clone();
        self.dialog = None;
        self.shell.focus = None;
        if from.as_deref() == Some(name.as_str()) {
            return Vec::new();
        }
        self.wanted = Some(name.clone());
        match from {
            Some(from) => vec![Act::RenameProfile { from, to: name }],
            None => vec![Act::NewProfile(name)],
        }
    }

    /// The bar's right end: Open folder, Import, New.
    fn draw_bar(&self, ui: &mut Ui<Hit>, inner: Rect) -> f32 {
        let right = inner[0] + inner[2];
        let title = heading(ui, inner, "Profiles");
        let wide = inner[2]
            > title
                + 40.0
                + ui.button_width(&tr("Open folder"), Some("folder-open"))
                + ui.button_width(&tr("Import"), Some("download"))
                + ui.button_width(&tr("New"), Some("plus"))
                + 20.0;
        let label = |s: &'static str| if wide { s } else { "" };
        let add = button_left_of(ui, right, inner[1], label("New"), Some("plus"), Look::Main, Hit::Add);
        let import =
            button_left_of(ui, add[0] - 10.0, inner[1], label("Import"), Some("download"), Look::Plain, Hit::Import);
        button_left_of(
            ui,
            import[0] - 10.0,
            inner[1],
            label("Open folder"),
            Some("folder-open"),
            Look::Quiet,
            Hit::Folder,
        );
        inner[1] + H + 18.0
    }

    fn draw_row(&self, ui: &mut Ui<Hit>, r: Rect, p: &Profile) {
        let selected = self.selected.as_deref() == Some(&p.name);
        row_plate(ui, r, selected);
        ui.hit(r, Hit::Row(p.name.clone()));
        let right = r[0] + r[2] - 14.0;
        let mut room = r[2] - 24.0;
        if p.current {
            room -= current(ui, [r[0], r[1], right - r[0], ROW]) + 8.0;
        } else if selected || ui.hover(r) {
            let b = button_left_of(ui, right, r[1] + 11.0, "Use", None, Look::Plain, Hit::Use(p.name.clone()));
            room -= b[2] + 8.0;
        }
        let x = r[0] + 12.0;
        ui.line([x, r[1] + 9.0, room, 21.0], &p.name, medium(16), INK, Align::Left);
        ui.line([x, r[1] + 30.0, room, 19.0], &tr(Self::about(p)), medium(14), DIM, Align::Left);
    }

    /// What is inside, from `top`; how high it is. Drawn into a scratch `Ui` to measure.
    #[allow(
        clippy::too_many_arguments,
        reason = "a pure function over independent values; a parameter struct would only add noise"
    )]
    fn body(&self, ui: &mut Ui<Hit>, x: f32, top: f32, w: f32, view: Rect, p: &Profile, s: &Summary, hud: f32) -> f32 {
        let mut y = top;
        let label = |ui: &mut Ui<Hit>, y: f32, text: &str| {
            ui.line([x, y, w, 18.0], &tr(text), medium(14), DIM, Align::Left);
            26.0
        };
        y += label(ui, y, "On keys");
        if s.keys.is_empty() {
            y += ui.paragraph([x, y], w, &tr("No keys are set. Bind them in the module menu."), medium(15), DIM) + 8.0;
        } else {
            let (mut cx, mut cy) = (x, y);
            for (name, key) in &s.keys {
                let name = &*tr(name);
                let chip = ui.width(key, medium(14)) + 18.0;
                let item = chip + 9.0 + ui.width(name, medium(15));
                if cx > x && cx + item > x + w {
                    cx = x;
                    cy += 34.0;
                }
                ui.rect([cx, cy, chip, 26.0], 7.0, S3);
                ui.line([cx, cy, chip, 26.0], key, medium(14), INK, Align::Middle);
                ui.line([cx + chip + 9.0, cy, w, 26.0], name, medium(15), SOFT, Align::Left);
                cx += item + 22.0;
            }
            y = cy + 34.0;
        }
        y += 14.0;
        y += label(ui, y, "Always on");
        if s.on.is_empty() {
            y += ui.paragraph([x, y], w, &tr("Nothing is on until you turn it on."), medium(15), DIM) + 8.0;
        } else {
            let shown = if self.expanded { s.on.len() } else { s.on.len().min(SHOWN) };
            let (mut cx, mut cy) = (x, y);
            let mut chip = |ui: &mut Ui<Hit>, text: &str, hit: Option<Hit>| {
                let cw = ui.width(text, medium(14)) + 24.0;
                if cx > x && cx + cw > x + w {
                    cx = x;
                    cy += 36.0;
                }
                let r = [cx, cy, cw, 28.0];
                match hit {
                    Some(hit) => {
                        ui.rect(r, 8.0, if ui.hover(r) { S3 } else { S2 });
                        ui.hit(r, hit);
                        ui.line(r, text, medium(14), INK, Align::Middle);
                    }
                    None => {
                        ui.rect(r, 8.0, S2);
                        ui.line(r, text, medium(14), SOFT, Align::Middle);
                    }
                }
                cx += cw + 8.0;
            };
            for name in &s.on[..shown] {
                chip(ui, &tr(name), None);
            }
            if shown < s.on.len() {
                chip(ui, &trf("and {n} more", &[("n", &(s.on.len() - shown).to_string())]), Some(Hit::AllModules));
            }
            y = cy + 36.0;
        }
        y += 14.0;
        // Each option: its words, and its control at the right (below when it is narrow).
        let narrow = w < 470.0;
        let words = |ui: &mut Ui<Hit>, y: f32, room: f32, title: &str, sub: &str| {
            ui.line([x, y, room, 21.0], &tr(title), medium(15), INK, Align::Left);
            ui.line([x, y + 22.0, room, 19.0], &tr(sub), medium(14), DIM, Align::Left);
        };
        let room = if narrow { w } else { w - 250.0 };
        words(ui, y, room, "Turns on by itself on a server", "Back to the previous one when you leave");
        let field = if narrow { [x, y + 48.0, w, H] } else { [x + w - 230.0, y + 3.0, 230.0, H] };
        self.shell.field_in(ui, view, field, &self.servers, "Server address", Slot::Side(SERVERS));
        y += if narrow { 48.0 + H + 4.0 } else { 52.0 };
        if let Some(why) = &self.servers_error {
            y += ui.paragraph([x, y], w, &tr(why), medium(14), BAD) + 4.0;
        }
        y += 14.0;
        words(ui, y, w - 60.0, "Own HUD layout", "Off: the HUD is the same in every profile");
        ui.switch([x + w - 38.0, y + 12.0], hud, Hit::OwnHud);
        let _ = p;
        y + 52.0 - top
    }

    fn draw_side(&mut self, ui: &mut Ui<Hit>, r: Rect, cx: &Ctx) {
        ui.rect(r, 16.0, S1);
        let Some(p) = self.chosen().cloned() else { return };
        let Some(s) = self.at(&p.name).map(|i| self.sums[i].clone()) else { return };
        let pad = if r[2] < 520.0 { 16.0 } else { 24.0 };
        let (x, w) = (r[0] + pad, r[2] - 2.0 * pad);
        let y = r[1] + pad;
        // Header: the name, then from the right Current or Use, Export, the menu.
        let right = x + w;
        let more = button_left_of(ui, right, y, "", Some("ellipsis"), Look::Plain, Hit::More);
        self.more = more;
        let export = button_left_of(ui, more[0] - 8.0, y, "Export", Some("upload"), Look::Plain, Hit::Export);
        let mut room = export[0] - 12.0;
        if p.current {
            room -= current(ui, [x, y, export[0] - 8.0 - x, H]) + 12.0;
        } else {
            let b = button_left_of(ui, export[0] - 8.0, y, "Use", None, Look::Main, Hit::Use(p.name.clone()));
            room = b[0] - 12.0;
        }
        ui.line([x, y, (room - x).max(40.0), H], &p.name, bold(22), INK, Align::Left);
        ui.line([x, y + H + 2.0, w, 20.0], &tr(Self::about(&p)), medium(14), DIM, Align::Left);
        let head = y + H + 2.0 + 20.0 + 14.0;
        let view = [x, head, w, (r[1] + r[3] - pad - head).max(0.0)];
        let hud = {
            if self.hud_for.as_deref() != Some(&p.name) {
                self.hud = Slide { at: f32::from(p.own_hud), last: None };
                self.hud_for = Some(p.name.clone());
            }
            self.hud.step(p.own_hud, ui.cx.now_ms)
        };
        let measure = |w: f32| self.body(&mut Ui::new(cx), x, 0.0, w, view, &p, &s, hud);
        let mut bw = w;
        let mut content = measure(bw);
        if content > view[3] {
            bw -= 12.0;
            content = measure(bw);
        }
        let mut scroll = self.shell.side;
        let top = view[1] + scroll.lay(content, view[3]);
        ui.clip(view);
        self.body(ui, x, top, bw, view, &p, &s, hud);
        ui.unclip();
        ui.scrollbar([view[0], view[1], view[2] + 8.0, view[3]], &scroll);
        self.shell.side = scroll;
        self.shell.panes.push((view, Pane::Side));
    }

    fn draw_name(&self, ui: &mut Ui<Hit>, from: &Option<String>, f: &Field, error: &Option<String>) {
        let title = if from.is_some() { "Rename profile" } else { "New profile" };
        let (text, yes) = if from.is_some() {
            ("A new name for the profile and its file.", "Rename")
        } else {
            ("A copy of the profile in use, under a name of its own.", "Make")
        };
        dialog(ui, 460.0, title, &|ui, at, w| {
            let mut y = at[1] + ui.paragraph([at[0], at[1]], w, &tr(text), medium(15), DIM) + 12.0;
            self.shell.draw_field(ui, [at[0], y, w, H], None, f, "Name", Slot::Dialog(0));
            y += H + 8.0;
            if let Some(why) = error {
                y += ui.paragraph([at[0], y], w, &tr(why), medium(14), BAD) + 4.0;
            }
            y += 8.0;
            ui.button([at[0], y, w, H], &tr(yes), None, Look::Main, Hit::DialogOk);
            y + H - at[1]
        });
    }

    fn draw_versions(&self, ui: &mut Ui<Hit>, name: &str) {
        let list = self.versions.get(name).map(Vec::as_slice).unwrap_or_default();
        let now = self.shell.now;
        dialog(ui, 420.0, "Earlier versions", &|ui, at, w| {
            if list.is_empty() {
                return ui.paragraph(
                    at,
                    w,
                    &tr("There are none yet. Each time you change this profile, the one before is kept."),
                    medium(15),
                    DIM,
                );
            }
            for (n, v) in list.iter().take(VERSIONS).enumerate() {
                let r = [at[0], at[1] + n as f32 * 40.0, w, 38.0];
                if ui.hover(r) {
                    ui.rect(r, 9.0, S2);
                }
                ui.hit(r, Hit::Version(*v));
                ui.line(
                    [r[0] + 12.0, r[1], w - 100.0, r[3]],
                    &time_ago(now.saturating_sub(*v)),
                    medium(15),
                    INK,
                    Align::Left,
                );
                ui.line([r[0], r[1], w - 12.0, r[3]], &tr("Restore"), medium(14), DIM, Align::Right);
            }
            list.len().min(VERSIONS) as f32 * 40.0
        });
    }
}

impl Part for ProfilesWindow {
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
        if self.data.is_empty() {
            let text = "No profiles yet. Make one from what you have set up now.";
            empty(&mut ui, [inner[0], top, inner[2], tall], text, Some(("New profile", Hit::Add)));
        } else {
            let list = 330.0_f32.min((inner[2] * 0.42).round());
            let gap = if list < 330.0 { 14.0 } else { 22.0 };
            let view = [inner[0], top, list, tall];
            let data = self.data.clone();
            for (i, r) in self.shell.rows(&mut ui, view, data.len()) {
                self.draw_row(&mut ui, r, &data[i]);
            }
            self.shell.end_rows(&mut ui, view);
            let side = [inner[0] + list + gap, top, inner[2] - list - gap, tall];
            self.draw_side(&mut ui, side, cx);
        }
        match &self.dialog {
            Some(Dialog::Name { from, field, error }) => self.draw_name(&mut ui, from, field, error),
            Some(Dialog::Delete(n)) => confirm(
                &mut ui,
                &trf("Delete {name}?", &[("name", n)]),
                "The file goes, and its earlier versions with it.",
                "Delete",
            ),
            Some(Dialog::Reset(n)) => confirm(
                &mut ui,
                &trf("Back to Mors\u{2019} version of {name}?", &[("name", n)]),
                "Your changes to it are undone. They stay among its earlier versions.",
                "Go back",
            ),
            Some(Dialog::Versions(n)) => self.draw_versions(&mut ui, n),
            None => {}
        }
        if self.shell.menu
            && let Some(p) = self.chosen()
        {
            let words: Vec<_> =
                Self::more_rows(p).into_iter().map(|(icon, words, what)| (icon, tr(words), what)).collect();
            let rows: Vec<_> =
                words.iter().map(|(icon, words, what)| (*icon, &**words, matches!(what, More::Delete))).collect();
            self.shell.draw_menu(&mut ui, self.more, &rows);
        }
        self.shell.draw_toast(&mut ui, win);
        self.shell.hits = ui.hits;
        ui.draws
    }

    fn click(&mut self, hit: Hit, _p: [f32; 2]) -> Vec<Act> {
        match hit {
            Hit::Row(name) => self.select(&name),
            Hit::Use(name) => {
                self.select(&name);
                return vec![Act::UseProfile(name)];
            }
            Hit::Add => self.open_name(None),
            Hit::Import => return vec![Act::ImportProfile],
            Hit::Folder => return vec![Act::OpenProfilesFolder],
            Hit::Export => return self.chosen().map(|p| Act::ExportProfile(p.name.clone())).into_iter().collect(),
            Hit::AllModules => self.expanded = true,
            Hit::OwnHud => {
                let Some(i) = self.selected.as_deref().and_then(|n| self.at(n)) else { return Vec::new() };
                let own = !self.data[i].own_hud;
                self.data[i].own_hud = own;
                return vec![Act::SetProfileHud { name: self.data[i].name.clone(), own }];
            }
            Hit::MenuRow(n) => {
                let Some(p) = self.chosen().cloned() else { return Vec::new() };
                match Self::more_rows(&p).get(n).map(|r| r.2) {
                    Some(More::Rename) => self.open_name(Some(p.name)),
                    Some(More::Copy) => return vec![Act::CopyProfile(p.name)],
                    Some(More::Versions) => {
                        self.dialog = Some(Dialog::Versions(p.name.clone()));
                        return vec![Act::ListVersions(p.name)];
                    }
                    Some(More::Delete) => self.dialog = Some(Dialog::Delete(p.name)),
                    Some(More::Reset) => self.dialog = Some(Dialog::Reset(p.name)),
                    None => {}
                }
            }
            Hit::Version(version) => {
                if let Some(Dialog::Versions(name)) = self.dialog.take() {
                    return vec![Act::RestoreProfile { name, version }];
                }
            }
            Hit::DialogOk => match &self.dialog {
                Some(Dialog::Name { .. }) => return self.submit_name(),
                Some(Dialog::Delete(n)) => {
                    let n = n.clone();
                    self.dialog = None;
                    return vec![Act::DeleteProfile(n)];
                }
                Some(Dialog::Reset(n)) => {
                    let n = n.clone();
                    self.dialog = None;
                    return vec![Act::ResetProfile(n)];
                }
                _ => {}
            },
            _ => {}
        }
        Vec::new()
    }

    fn field(&mut self, slot: Slot) -> Option<&mut Field> {
        match slot {
            Slot::Side(SERVERS) => Some(&mut self.servers),
            Slot::Dialog(0) => match &mut self.dialog {
                Some(Dialog::Name { field, .. }) => Some(field),
                _ => None,
            },
            _ => None,
        }
    }

    fn slots(&self) -> Vec<Slot> {
        match &self.dialog {
            Some(Dialog::Name { .. }) => vec![Slot::Dialog(0)],
            Some(_) => Vec::new(),
            None if self.chosen().is_some() => vec![Slot::Side(SERVERS)],
            None => Vec::new(),
        }
    }

    fn limit(&self, slot: Slot) -> usize {
        match slot {
            Slot::Dialog(_) => 32,
            _ => 400,
        }
    }

    fn typed(&mut self, slot: Slot) {
        match slot {
            Slot::Dialog(_) => {
                if let Some(Dialog::Name { error, .. }) = &mut self.dialog {
                    *error = None;
                }
            }
            _ => self.servers_error = None,
        }
    }

    fn leave(&mut self, slot: Slot) -> Vec<Act> {
        if slot == Slot::Side(SERVERS) { self.commit_servers() } else { Vec::new() }
    }

    fn revert(&mut self, slot: Slot) {
        if slot == Slot::Side(SERVERS) {
            self.servers.text = self.chosen().map(|p| joined(&p.servers)).unwrap_or_default();
            self.servers_base = self.servers.text.clone();
            self.servers_error = None;
        }
    }

    fn enter(&mut self, slot: Option<Slot>) -> Vec<Act> {
        match (&self.dialog, slot) {
            (Some(Dialog::Name { .. }), _) => self.submit_name(),
            (Some(_), _) => Vec::new(),
            (None, Some(slot @ Slot::Side(_))) => {
                let acts = self.leave(slot);
                // Kept: done with it. What is wrong is put right where it is.
                if self.servers_error.is_none() {
                    self.shell.focus = None;
                }
                acts
            }
            _ => Vec::new(),
        }
    }

    fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    fn close_dialog(&mut self) -> Vec<Act> {
        self.dialog = None;
        Vec::new()
    }
}

impl From<ProfilesWindow> for Window {
    fn from(w: ProfilesWindow) -> Window {
        Window::Profiles(w)
    }
}
