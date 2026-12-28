//! Proxies: the one switch, the list with countries and pings, and the chosen one's fields.

use super::{
    Act, H, Hit, Pane, Part, ROW, Shell, Slide, Slot, Window, button_left_of, confirm, current, dialog, empty, heading,
    keep_selected, plate, quality, row_plate,
};
use crate::kit::{
    self, Align, BAD, Ctx, DIM, Draw, FAINT, Field, INK, Look, Rect, S1, S2, S3, Scroll, Ui, WARN, medium,
};
use crate::lang::{tr, trf, trn};
use crate::proxy::{Kind, Proxy};
use crate::share::{Checked, Proxies, ProxyEntry};
use std::net::Ipv6Addr;

const KINDS: [Kind; 3] = [Kind::Socks5, Kind::Socks4, Kind::Http];
/// The id of the one being written, which is in no list yet.
const DRAFT: &str = "";

/// The fields, by their `Slot::Side`.
const HOST: usize = 0;
const PORT: usize = 1;
const USER: usize = 2;
const PASSWORD: usize = 3;

/// A proxy's fields while they are shown.
pub(super) struct Edit {
    pub(super) kind: Kind,
    pub(super) fields: [Field; 4],
    /// What the fields were filled from: what differs was typed here.
    pub(super) base: Option<Proxy>,
    pub(super) error: Option<String>,
}

pub(super) enum Dialog {
    Remove(String),
    Many(Field),
}

pub struct ProxiesWindow {
    pub(super) shell: Shell,
    pub(super) data: Proxies,
    pub(super) selected: Option<String>,
    /// The one just added: selected as soon as the list has it.
    pub(super) wanted: Option<Proxy>,
    pub(super) edit: Option<Edit>,
    pub(super) draft: Option<Edit>,
    pub(super) switch: Slide,
    pub(super) dialog: Option<Dialog>,
}

/// The proxies in a text, in any of the forms `Proxy::parse` reads, and how many of its lines
/// (or words) are none.
pub fn found(text: &str) -> (Vec<Proxy>, usize) {
    let (mut list, mut bad) = (Vec::new(), 0);
    for word in text.split_whitespace() {
        match Proxy::parse(word) {
            Ok(p) if !list.contains(&p) => list.push(p),
            Ok(_) => {}
            Err(_) => bad += 1,
        }
    }
    (list, bad)
}

/// A typed line with its password as dots.
fn masked(line: &str) -> String {
    let password = Proxy::parse(line).map(|p| p.password).unwrap_or_default();
    if password.is_empty() {
        return line.to_owned();
    }
    let dots = "•".repeat(password.chars().count());
    if let Some(start) = line.trim_end().strip_suffix(&password) {
        return format!("{start}{dots}");
    }
    match line.rfind(&format!(":{password}@")) {
        Some(at) => format!("{}:{dots}{}", &line[..at], &line[at + 1 + password.len()..]),
        None => dots,
    }
}

fn texts(p: &Proxy) -> [String; 4] {
    [p.host.clone(), p.port.to_string(), p.user.clone(), p.password.clone()]
}

impl Edit {
    fn blank() -> Edit {
        Edit {
            kind: Kind::Socks5,
            fields: [Field::new(""), Field::new(""), Field::new(""), Field::secret("")],
            base: None,
            error: None,
        }
    }

    fn of(p: &Proxy) -> Edit {
        let mut e = Edit::blank();
        e.refill(p);
        e
    }

    /// The proxy is this now: what was not typed over follows it.
    fn refill(&mut self, p: &Proxy) {
        let old = self.base.as_ref().map(texts).unwrap_or_default();
        for ((f, old), new) in self.fields.iter_mut().zip(old).zip(texts(p)) {
            if f.text == old {
                f.text = new;
            }
        }
        if self.base.as_ref().is_none_or(|b| b.kind == self.kind) {
            self.kind = p.kind;
        }
        self.base = Some(p.clone());
    }

    /// A whole proxy written or pasted into the address fills the other fields too.
    fn spread(&mut self) {
        let text = self.fields[HOST].text.trim().to_owned();
        if !text.contains(':') || text.trim_matches(['[', ']']).parse::<Ipv6Addr>().is_ok() {
            return;
        }
        let Ok(p) = Proxy::parse(&text) else { return };
        if text.contains("://") {
            self.kind = p.kind;
        }
        self.fields[HOST].text = p.host;
        self.fields[PORT].text = p.port.to_string();
        if !p.user.is_empty() || !p.password.is_empty() {
            self.fields[USER].text = p.user;
            self.fields[PASSWORD].text = p.password;
        }
    }

    fn read(&self) -> Result<Proxy, String> {
        let [host, port, user, password] = &self.fields;
        let host = host.text.trim().trim_start_matches('[').trim_end_matches(']');
        if host.is_empty() {
            return Err(tr("Enter the address.").into_owned());
        }
        if host.contains(|c: char| c.is_whitespace() || "/@".contains(c))
            || (host.contains(':') && host.parse::<Ipv6Addr>().is_err())
        {
            return Err(tr("An address is a name or an IP, such as proxy.example.net.").into_owned());
        }
        let port = port
            .text
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| tr("The port is a number from 1 to 65535.").into_owned())?;
        let p = Proxy {
            kind: self.kind,
            host: host.to_owned(),
            port,
            user: user.text.trim().to_owned(),
            password: password.text.clone(),
        };
        // Kept as a line of text: what does not come back from it the same would be lost.
        if Proxy::parse(&p.url()).as_ref() != Ok(&p) {
            return Err(tr(
                "The login or the password cannot be kept: no spaces, no colon in the login, 255 characters at most.",
            )
            .into_owned());
        }
        Ok(p)
    }
}

impl ProxiesWindow {
    pub fn new(data: Proxies) -> ProxiesWindow {
        let mut w = ProxiesWindow {
            shell: Shell::default(),
            data: Proxies::default(),
            selected: None,
            wanted: None,
            edit: None,
            draft: None,
            switch: Slide::default(),
            dialog: None,
        };
        w.set_data(data);
        w
    }

    /// The proxies as they are now; everything the player is doing stays, typed fields too.
    pub fn set_data(&mut self, data: Proxies) {
        let before: Vec<&str> = self.data.list.iter().map(|p| p.id.as_str()).collect();
        let now: Vec<&str> = data.list.iter().map(|p| p.id.as_str()).collect();
        let was = self.selected.clone();
        if self.draft.is_none() || self.selected.as_deref() != Some(DRAFT) {
            keep_selected(&mut self.selected, &before, &now, data.current.as_deref());
        }
        if matches!(&self.dialog, Some(Dialog::Remove(id)) if !now.contains(&id.as_str())) {
            self.dialog = None;
        }
        self.data = data;
        if was == self.selected {
            let fresh = self.chosen().map(|e| e.proxy.clone());
            if let (Some(p), Some(e)) = (fresh, &mut self.edit) {
                e.refill(&p);
            }
        } else {
            self.show_fields();
        }
        self.take_wanted();
    }

    pub fn select(&mut self, id: &str) {
        if self.selected.as_deref() != Some(id) && (self.entry(id).is_some() || id == DRAFT && self.draft.is_some()) {
            self.selected = Some(id.to_owned());
            self.show_fields();
        }
    }

    /// The fields of what is selected now, as they are kept.
    fn show_fields(&mut self) {
        if matches!(self.shell.focus, Some(Slot::Side(_))) {
            self.shell.focus = None;
        }
        self.shell.side = Scroll::default();
        self.edit = self.chosen().map(|e| Edit::of(&e.proxy));
    }

    fn take_wanted(&mut self) {
        let Some(p) = &self.wanted else { return };
        let Some(id) = self.data.list.iter().find(|e| e.proxy == *p).map(|e| e.id.clone()) else { return };
        let drafted = self.selected.as_deref() == Some(DRAFT);
        if self.draft.as_ref().is_some_and(|d| d.read().as_ref() == Ok(p)) {
            self.draft = None;
        }
        self.wanted = None;
        // Not under the player's hands, if they went on to another one's fields.
        if drafted && self.draft.is_none() || !matches!(self.shell.focus, Some(Slot::Side(_))) {
            self.select(&id);
        }
    }

    fn entry(&self, id: &str) -> Option<&ProxyEntry> {
        self.data.list.iter().find(|p| p.id == id)
    }

    fn chosen(&self) -> Option<&ProxyEntry> {
        self.selected.as_deref().and_then(|id| self.entry(id))
    }

    fn drafting(&self) -> bool {
        self.draft.is_some() && self.selected.as_deref() == Some(DRAFT)
    }

    fn fields(&self) -> Option<&Edit> {
        if self.drafting() { self.draft.as_ref() } else { self.edit.as_ref() }
    }

    fn fields_mut(&mut self) -> Option<&mut Edit> {
        if self.drafting() { self.draft.as_mut() } else { self.edit.as_mut() }
    }

    /// Keeps what the fields say, if it is a proxy and another one than before.
    fn commit(&mut self) -> Vec<Act> {
        if self.drafting() {
            return Vec::new();
        }
        let (Some(id), Some(e)) = (self.selected.clone(), &mut self.edit) else { return Vec::new() };
        let p = match e.read() {
            Ok(p) => p,
            Err(why) => {
                e.error = Some(why);
                return Vec::new();
            }
        };
        e.error = None;
        if e.base.as_ref() == Some(&p) {
            return Vec::new();
        }
        e.base = Some(p.clone());
        // Shown at once; the list as it really is comes back with the next `set_data`.
        if let Some(entry) = self.data.list.iter_mut().find(|x| x.id == id) {
            entry.proxy = p.clone();
            entry.checked = None;
            entry.country = None;
        }
        vec![Act::EditProxy { id, proxy: p }]
    }

    /// The new proxy's button.
    fn add_draft(&mut self) -> Vec<Act> {
        let Some(d) = &mut self.draft else { return Vec::new() };
        d.spread();
        match d.read() {
            Ok(p) => {
                d.error = None;
                self.wanted = Some(p.clone());
                if self.data.list.iter().any(|e| e.proxy == p) {
                    self.shell.focus = None;
                    self.take_wanted();
                    self.shell.say("That proxy is in the list already", true);
                    return Vec::new();
                }
                vec![Act::AddProxy(p)]
            }
            Err(why) => {
                d.error = Some(why);
                Vec::new()
            }
        }
    }

    fn start_draft(&mut self) {
        self.draft.get_or_insert_with(Edit::blank);
        self.select(DRAFT);
        self.shell.list = Scroll::default();
        self.shell.focus = Some(Slot::Side(HOST));
    }

    fn drop_draft(&mut self) {
        self.draft = None;
        self.selected = None;
        let now: Vec<&str> = self.data.list.iter().map(|p| p.id.as_str()).collect();
        keep_selected(&mut self.selected, &[], &now, self.data.current.as_deref());
        self.show_fields();
    }

    fn shown(&self) -> Vec<&ProxyEntry> {
        self.data
            .list
            .iter()
            .filter(|e| {
                self.shell.finds(&[&e.proxy.address(), e.country.as_deref().unwrap_or(""), e.proxy.kind.name()])
            })
            .collect()
    }

    /// The bar; where what is under it starts, and the Add button.
    fn draw_bar(&mut self, ui: &mut Ui<Hit>, inner: Rect) -> (f32, Rect) {
        let right = inner[0] + inner[2];
        let title = heading(ui, inner, "Proxies");
        let at = self.switch.step(self.data.on, ui.cx.now_ms);
        let x = inner[0] + title + 16.0;
        ui.switch([x, inner[1] + 9.0], at, Hit::Power);
        let words = match (self.data.on, self.data.current.as_deref().and_then(|c| self.entry(c))) {
            (true, Some(_)) => tr("Servers, pings and sign-in go through it"),
            (true, None) => tr("On, but none is chosen: press Use on one"),
            (false, _) => tr("Off: everything connects directly"),
        };
        let x = x + 40.0;
        let words_w = ui.width(&words, medium(15));
        let checks = if self.data.list.is_empty() { Look::Off } else { Look::Plain };
        let buttons =
            ui.button_width(&tr("Add"), Some("plus")) + ui.button_width(&tr("Check all"), Some("refresh-cw")) + 20.0;
        let search = (right - x - words_w - 10.0 - buttons).min(190.0);
        let one = search >= 110.0;
        let y = if one { inner[1] } else { inner[1] + H + 10.0 };
        let add = button_left_of(ui, right, y, "Add", Some("plus"), Look::Main, Hit::Add);
        let check = button_left_of(ui, add[0] - 10.0, y, "Check all", Some("refresh-cw"), checks, Hit::CheckAll);
        let field =
            if one { [check[0] - 10.0 - search, y, search, H] } else { [inner[0], y, check[0] - 10.0 - inner[0], H] };
        self.shell.draw_field(ui, field, Some("search"), &self.shell.search, "Search", Slot::Search);
        let end = if one { field[0] - 10.0 } else { right };
        ui.line([x, inner[1], (end - x).max(0.0), H], &words, medium(15), DIM, Align::Left);
        (y + H + 18.0, add)
    }

    fn draw_row(&self, ui: &mut Ui<Hit>, r: Rect, e: &ProxyEntry) {
        let selected = self.selected.as_deref() == Some(&e.id);
        row_plate(ui, r, selected);
        ui.hit(r, Hit::Row(e.id.clone()));
        let right = r[0] + r[2] - 14.0;
        if self.data.on && self.data.current.as_deref() == Some(&e.id) {
            current(ui, [r[0], r[1], right - r[0], ROW]);
        } else if e.checked != Some(Checked::NoAnswer) && (selected || ui.hover(r)) {
            button_left_of(ui, right, r[1] + 11.0, "Use", None, Look::Plain, Hit::Use(e.id.clone()));
        }
        let ping = [right - 96.0 - 14.0 - 84.0, r[1], 84.0, ROW];
        match e.checked {
            Some(Checked::Answers { ms }) => {
                ui.line(ping, &trf("{ms} ms", &[("ms", &ms.to_string())]), medium(15), quality(ms), Align::Right);
            }
            Some(Checked::NoAnswer) => {
                ui.line(ping, &tr("No answer"), medium(15), BAD, Align::Right);
            }
            None => {}
        }
        let x = r[0] + 12.0;
        let room = ping[0] - 8.0 - x;
        ui.line(
            [x, r[1] + 9.0, room, 21.0],
            e.country.as_deref().unwrap_or(&e.proxy.host),
            medium(16),
            INK,
            Align::Left,
        );
        ui.line(
            [x, r[1] + 30.0, room, 19.0],
            &format!("{}, {}", e.proxy.kind.name(), e.proxy.address()),
            medium(14),
            DIM,
            Align::Left,
        );
    }

    fn draw_side(&mut self, ui: &mut Ui<Hit>, r: Rect) {
        ui.rect(r, 16.0, S1);
        let (x, w) = (r[0] + 20.0, r[2] - 40.0);
        let foot = r[1] + r[3] - 20.0 - H;
        let drafting = self.drafting();
        let view = [x, r[1] + 20.0, w, (foot - 14.0 - r[1] - 20.0).max(0.0)];
        let Some(e) = (if drafting { self.draft.as_ref() } else { self.edit.as_ref() }) else { return };
        let (note, ink) = match &e.error {
            Some(why) => (tr(why), BAD),
            None => (tr("If it does not answer, nothing is sent. Mors never falls back to your own address."), DIM),
        };
        let note_h = kit::wrap(&note, w, medium(14), ui.cx.width).len() as f32 * 20.0;
        let content = 52.0 + 3.0 * 71.0 + note_h;
        let mut scroll = self.shell.side;
        let top = view[1] + scroll.lay(content, view[3]);
        let scrolled = content > view[3];
        let w = if scrolled { w - 8.0 } else { w };
        ui.clip(view);
        let names = KINDS.map(Kind::name);
        ui.choices([x, top, w, H], &names, KINDS.iter().position(|k| *k == e.kind).unwrap_or(0), true, Hit::Pick);
        let mut y = top + H + 16.0;
        let field = |ui: &mut Ui<Hit>, x: f32, y: f32, w: f32, label: &str, n: usize, hint: &str| {
            self.shell.labelled(ui, [x, y], w, label, &e.fields[n], hint, Slot::Side(n), Some(view));
        };
        field(ui, x, y, w - 102.0, "Address", HOST, if drafting { "Address or the whole line" } else { "" });
        field(ui, x + w - 92.0, y, 92.0, "Port", PORT, "1080");
        y += 71.0;
        field(ui, x, y, w, "Login, if any", USER, "");
        y += 71.0;
        field(ui, x, y, w, "Password, if any", PASSWORD, "");
        y += 71.0;
        // At the foot when there is room, as what is under the fields.
        let y = if e.error.is_some() { y } else { y.max(view[1] + view[3] - note_h) };
        ui.paragraph([x, y], w, &note, medium(14), ink);
        ui.unclip();
        ui.scrollbar([view[0], view[1], view[2] + 8.0, view[3]], &scroll);
        self.shell.side = scroll;
        self.shell.panes.push((view, Pane::Side));
        let w = view[2];
        if drafting {
            ui.button([x, foot, w - H - 8.0, H], &tr("Add"), None, Look::Main, Hit::DialogOk);
        } else {
            ui.button([x, foot, w - H - 8.0, H], &tr("Check"), None, Look::Plain, Hit::Check);
        }
        ui.button([x + w - H, foot, H, H], "", Some("trash-2"), Look::Bad, Hit::Remove);
    }

    fn draw_many(&self, ui: &mut Ui<Hit>, f: &Field) {
        let (list, bad) = found(&f.text);
        let focused = self.shell.focus == Some(Slot::Dialog(0));
        dialog(ui, 560.0, "Add proxies", &|ui, at, w| {
            let font = medium(15);
            let step = font.line() + 3.0;
            let rows = ((ui.cx.size[1] - 300.0) / step).floor().clamp(2.0, 9.0);
            let r = [at[0], at[1], w, rows * step + 18.0];
            ui.rect(r, 9.0, if focused { S3 } else { S2 });
            ui.clip([r[0] + 12.0, r[1] + 8.0, w - 24.0, r[3] - 16.0]);
            let lines: Vec<&str> = f.text.split('\n').collect();
            let from = lines.len().saturating_sub(rows as usize);
            let caret = focused && ui.cx.now_ms / 530 % 2 == 0;
            for (n, line) in lines[from..].iter().enumerate() {
                let row = [r[0] + 12.0, r[1] + 9.0 + n as f32 * step, w - 24.0, step];
                let end = if f.text.is_empty() {
                    ui.line(row, &tr("One on a line: socks5://name:password@host:port"), font, FAINT, Align::Left);
                    0.0
                } else {
                    let shown = masked(line);
                    if f.all_selected() && focused {
                        let wide = ui.width(&shown, font).min(row[2]);
                        ui.rect([row[0], row[1], wide, step], 3.0, kit::fade(ui.cx.accent, 0.35));
                    }
                    ui.line(row, &shown, font, INK, Align::Left)
                };
                if caret && !f.all_selected() && from + n + 1 == lines.len() {
                    ui.rect([row[0] + end + 1.0, row[1] + 2.0, 1.5, step - 4.0], 0.0, INK);
                }
            }
            ui.unclip();
            ui.hit(r, Hit::Field(Slot::Dialog(0)));
            let mut y = r[1] + r[3] + 12.0;
            let proxies = |n: usize| trn(n, "{n} proxy", "{n} proxies");
            let (text, ink) = match (list.len(), bad) {
                (0, 0) => (tr("Also reads host:port and host:port:name:password.").into_owned(), DIM),
                (n, 0) => (trf("{what} found", &[("what", &proxies(n))]), DIM),
                (n, bad) => (
                    trf(
                        "{what} found, {bad} not understood",
                        &[("what", &proxies(n)), ("bad", &trn(bad, "{n} line", "{n} lines"))],
                    ),
                    WARN,
                ),
            };
            ui.line([at[0], y, w, 22.0], &text, font, ink, Align::Left);
            y += 22.0 + 16.0;
            let look = if list.is_empty() { Look::Off } else { Look::Main };
            ui.button([at[0], y, w, H], &tr("Add"), None, look, Hit::DialogOk);
            y + H - at[1]
        });
    }

    fn submit_many(&mut self) -> Vec<Act> {
        let Some(Dialog::Many(f)) = &self.dialog else { return Vec::new() };
        let text = f.text.trim().to_owned();
        let Some(first) = found(&text).0.into_iter().next() else { return Vec::new() };
        self.wanted = Some(first);
        self.dialog = None;
        self.shell.focus = None;
        vec![Act::AddProxies(text)]
    }
}

impl Part for ProxiesWindow {
    fn shell(&mut self) -> &mut Shell {
        &mut self.shell
    }

    fn frame(&mut self, cx: &Ctx) -> Vec<Draw> {
        self.shell.panes.clear();
        let mut ui = Ui::new(cx);
        ui.block(self.shell.menu || self.dialog.is_some());
        let (win, inner) = plate(&mut ui, 1240.0, 660.0);
        let (top, add) = self.draw_bar(&mut ui, inner);
        let tall = (inner[1] + inner[3] - top).max(0.0);
        if self.data.list.is_empty() && self.draft.is_none() {
            let text = "No proxies yet. Add one, or paste a whole list.";
            empty(&mut ui, [inner[0], top, inner[2], tall], text, Some(("Add a proxy", Hit::NewToken)));
        } else {
            let side = 340.0_f32.min((inner[2] * 0.42).round());
            let gap = if side < 340.0 { 14.0 } else { 22.0 };
            let view = [inner[0], top, inner[2] - side - gap, tall];
            let shown: Vec<ProxyEntry> = self.shown().into_iter().cloned().collect();
            let first = usize::from(self.draft.is_some());
            if shown.is_empty() && first == 0 {
                empty(&mut ui, view, "No proxy like that", None);
            }
            for (i, r) in self.shell.rows(&mut ui, view, shown.len() + first) {
                if i < first {
                    row_plate(&mut ui, r, self.drafting());
                    ui.hit(r, Hit::Row(DRAFT.into()));
                    ui.line(
                        [r[0] + 12.0, r[1] + 9.0, r[2] - 24.0, 21.0],
                        &tr("New proxy"),
                        medium(16),
                        INK,
                        Align::Left,
                    );
                    ui.line(
                        [r[0] + 12.0, r[1] + 30.0, r[2] - 24.0, 19.0],
                        &tr("Not added yet"),
                        medium(14),
                        DIM,
                        Align::Left,
                    );
                } else {
                    self.draw_row(&mut ui, r, &shown[i - first]);
                }
            }
            self.shell.end_rows(&mut ui, view);
            if self.fields().is_some() {
                self.draw_side(&mut ui, [view[0] + view[2] + gap, top, side, tall]);
            }
        }
        match &self.dialog {
            Some(Dialog::Remove(id)) => {
                if let Some(e) = self.entry(id) {
                    let text = if self.data.on && self.data.current.as_deref() == Some(id) {
                        "It is the one in use. It goes from the launcher too."
                    } else {
                        "It goes from the launcher too."
                    };
                    confirm(&mut ui, &trf("Remove {name}?", &[("name", &e.proxy.host)]), text, "Remove");
                }
            }
            Some(Dialog::Many(f)) => self.draw_many(&mut ui, f),
            None => {}
        }
        if self.shell.menu {
            let words = [tr("One proxy"), tr("From the clipboard"), tr("Write or paste a list")];
            let rows = [("plus", &*words[0], false), ("copy", &*words[1], false), ("pencil", &*words[2], false)];
            self.shell.draw_menu(&mut ui, add, &rows);
        }
        self.shell.draw_toast(&mut ui, win);
        self.shell.hits = ui.hits;
        ui.draws
    }

    fn click(&mut self, hit: Hit, _p: [f32; 2]) -> Vec<Act> {
        match hit {
            Hit::Row(id) => self.select(&id),
            Hit::Use(id) => {
                self.select(&id);
                return vec![Act::UseProxy(id)];
            }
            Hit::Power => {
                let on = !self.data.on;
                let known = self.data.current.as_deref().is_some_and(|c| self.entry(c).is_some());
                if on && !known {
                    // Nothing to turn on but the one that is looked at.
                    return match self.chosen() {
                        Some(e) => vec![Act::UseProxy(e.id.clone())],
                        None => {
                            self.shell.say("Add a proxy first", false);
                            Vec::new()
                        }
                    };
                }
                return vec![Act::SetProxyOn(on)];
            }
            Hit::CheckAll => return vec![Act::CheckAllProxies],
            Hit::Check => {
                // What is in the fields is what is meant: not the one kept before.
                if self.fields().is_some_and(|e| e.error.is_none()) {
                    return self.chosen().map(|e| Act::CheckProxy(e.id.clone())).into_iter().collect();
                }
            }
            Hit::Add => self.shell.menu = true,
            Hit::NewToken => self.start_draft(),
            Hit::Pick(n) => {
                if let Some(e) = self.fields_mut() {
                    e.kind = KINDS[n];
                    e.error = None;
                }
                return self.commit();
            }
            Hit::Remove if self.drafting() => self.drop_draft(),
            Hit::Remove => self.dialog = self.chosen().map(|e| Dialog::Remove(e.id.clone())),
            Hit::DialogOk => {
                return match &self.dialog {
                    Some(Dialog::Remove(id)) => {
                        let id = id.clone();
                        self.dialog = None;
                        vec![Act::RemoveProxy(id)]
                    }
                    Some(Dialog::Many(_)) => self.submit_many(),
                    None => self.add_draft(),
                };
            }
            Hit::MenuRow(0) => self.start_draft(),
            Hit::MenuRow(1) => return vec![Act::AddProxiesFromClipboard],
            Hit::MenuRow(_) => {
                self.dialog = Some(Dialog::Many(Field::new("")));
                self.shell.focus = Some(Slot::Dialog(0));
            }
            _ => {}
        }
        Vec::new()
    }

    fn field(&mut self, slot: Slot) -> Option<&mut Field> {
        match slot {
            Slot::Search => Some(&mut self.shell.search),
            Slot::Side(n) => self.fields_mut().and_then(|e| e.fields.get_mut(n)),
            Slot::Dialog(_) => match &mut self.dialog {
                Some(Dialog::Many(f)) => Some(f),
                _ => None,
            },
        }
    }

    fn slots(&self) -> Vec<Slot> {
        match &self.dialog {
            Some(Dialog::Many(_)) => vec![Slot::Dialog(0)],
            Some(Dialog::Remove(_)) => Vec::new(),
            None if self.fields().is_some() => {
                vec![Slot::Side(HOST), Slot::Side(PORT), Slot::Side(USER), Slot::Side(PASSWORD), Slot::Search]
            }
            None => vec![Slot::Search],
        }
    }

    fn limit(&self, slot: Slot) -> usize {
        match slot {
            Slot::Search => 64,
            Slot::Side(PORT) => 5,
            // Room for a whole line pasted into the address.
            Slot::Side(HOST) => 800,
            Slot::Side(_) => 255,
            Slot::Dialog(_) => 200_000,
        }
    }

    fn many_lines(&self, slot: Slot) -> bool {
        matches!(slot, Slot::Dialog(_))
    }

    fn typed(&mut self, slot: Slot) {
        match slot {
            Slot::Search => self.shell.list = Scroll::default(),
            Slot::Side(_) => {
                if let Some(e) = self.fields_mut() {
                    e.error = None;
                }
            }
            Slot::Dialog(_) => {}
        }
    }

    fn leave(&mut self, slot: Slot) -> Vec<Act> {
        let Slot::Side(n) = slot else { return Vec::new() };
        if n == HOST
            && let Some(e) = self.fields_mut()
        {
            e.spread();
        }
        self.commit()
    }

    fn revert(&mut self, slot: Slot) {
        if let (Slot::Side(_), false, Some(e)) = (slot, self.drafting(), self.chosen()) {
            self.edit = Some(Edit::of(&e.proxy));
        }
    }

    fn enter(&mut self, slot: Option<Slot>) -> Vec<Act> {
        match (&self.dialog, slot) {
            (Some(Dialog::Many(_)), _) => self.submit_many(),
            (Some(_), _) => Vec::new(),
            (None, Some(Slot::Side(_))) if self.drafting() => self.add_draft(),
            (None, Some(slot @ Slot::Side(_))) => {
                let acts = self.leave(slot);
                // Kept: done with it. What is wrong is put right where it is.
                if self.edit.as_ref().is_some_and(|e| e.error.is_none()) {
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

    fn step_back(&mut self) -> bool {
        let open = self.drafting();
        if open {
            self.drop_draft();
        }
        open
    }
}

impl From<ProxiesWindow> for Window {
    fn from(w: ProxiesWindow) -> Window {
        Window::Proxies(w)
    }
}
