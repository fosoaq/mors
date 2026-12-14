//! The title screen's list sheets, Profiles, Accounts and Proxies: a list of what there is (click one
//! to use it, the cross on its right takes it away) and a field below to add one (Enter or the button).
//! Accounts and Proxies lead to each other by the link beside the close cross.
//! Free of game types: `frame` gives the drawing, `press`, `key` and `char` say what was asked,
//! and the game does it (`Act`).

use crate::gui::Draw;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Saved settings: use loads one, the field saves the current state under a name.
    Profiles,
    /// Who plays: a Microsoft account of the launcher, or an offline nick.
    Accounts,
    /// What servers are reached through.
    Proxies,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Profiles => "Profiles",
            Kind::Accounts => "Accounts",
            Kind::Proxies => "Proxies",
        }
    }
    /// The sheet the link in the header opens, and the link's words.
    fn link(self) -> Option<(Kind, &'static str)> {
        match self {
            Kind::Profiles => None,
            Kind::Accounts => Some((Kind::Proxies, "Proxy >")),
            Kind::Proxies => Some((Kind::Accounts, "< Accounts")),
        }
    }
    fn field(self) -> &'static str {
        match self {
            Kind::Profiles => "Save as…",
            Kind::Accounts => "Offline nick…",
            Kind::Proxies => "socks5://name:pass@host:port",
        }
    }
    fn add(self) -> &'static str {
        match self {
            Kind::Profiles => "Save",
            Kind::Accounts | Kind::Proxies => "Add",
        }
    }
    fn empty(self) -> &'static str {
        match self {
            Kind::Profiles => "No profiles yet. Name one below to save the current settings.",
            Kind::Accounts => "No accounts yet. Add an offline nick below.",
            Kind::Proxies => "No proxies yet. Add one below.",
        }
    }
    fn max_input(self) -> usize {
        match self {
            Kind::Profiles => 32,
            Kind::Accounts => 16,
            Kind::Proxies => 600,
        }
    }
}

/// One row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What the game is told when it is used or removed.
    pub key: String,
    pub label: String,
    /// A word at the right of the label ("Microsoft", "Offline").
    pub note: String,
    pub removable: bool,
    /// The one in use now.
    pub current: bool,
}

/// What a click or key asks the game for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    None,
    Close,
    Use(String),
    Remove(String),
    /// A new one, named in the field.
    Add(String),
    /// The other sheet.
    Open(Kind),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Row(usize),
    Remove(usize),
    Add,
    Close,
    Link(Kind),
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub kind: Kind,
    pub entries: Vec<Entry>,
    input: String,
    /// A line under the list: what the last action did.
    pub message: String,
    scroll: f32,
    /// The row whose cross was pressed once: the next press removes it.
    confirm: Option<usize>,
    hits: Vec<(Hit, [f32; 4])>,
}

const EDGE: u32 = 0x24FF_FFFF;
const FILL: u32 = 0xE80C_0C10;
const ROW: u32 = 0x18FF_FFFF;
const ROW_HOVER: u32 = 0x30FF_FFFF;
const TEXT: u32 = 0xFFB8_BCC6;
const BRIGHT: u32 = 0xFFFF_FFFF;
const FAINT: u32 = 0x80FF_FFFF;
const BAD: u32 = 0xFFFF_6B6B;
const ROW_H: f32 = 20.0;
const GAP: f32 = 3.0;

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}

impl Sheet {
    pub fn new(kind: Kind, entries: Vec<Entry>) -> Sheet {
        Sheet { kind, entries, input: String::new(), message: String::new(), scroll: 0.0, confirm: None, hits: Vec::new() }
    }

    pub fn set_entries(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
        self.confirm = None;
        self.scroll = self.scroll.min(self.max_scroll(self.list_h(f32::MAX)));
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.message = text.into();
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
    }

    /// The list's height: as many rows as there are (3 to 10), less on a small screen.
    fn list_h(&self, size_h: f32) -> f32 {
        let rows = self.entries.len().clamp(3, 10) as f32;
        (rows * (ROW_H + GAP) - GAP).min((size_h - 120.0).max(ROW_H * 3.0))
    }

    fn max_scroll(&self, list_h: f32) -> f32 {
        let all = self.entries.len() as f32 * (ROW_H + GAP);
        (all - list_h).max(0.0)
    }

    /// The sheet's drawing, centred in `size`.
    pub fn frame(&mut self, size: [f32; 2], mouse: [f32; 2], accent: u32, measure: &dyn Fn(&str) -> f32) -> Vec<Draw> {
        let mut out = Vec::new();
        self.hits.clear();
        let w = 380.0_f32.min(size[0] - 24.0).max(200.0);
        let list_h = self.list_h(size[1]);
        let h = 30.0 + list_h + 8.0 + ROW_H + 8.0 + 12.0 + 10.0;
        let (x, y) = ((size[0] - w) / 2.0, ((size[1] - h) / 2.0).max(8.0));
        let rect = |out: &mut Vec<Draw>, r: [f32; 4], radius: f32, color: u32| out.push(Draw::Rect { r, radius, color });
        let text = |out: &mut Vec<Draw>, at: [f32; 2], s: &str, color: u32| {
            out.push(Draw::Label { at: [at[0].round(), at[1].round()], text: s.to_string(), color, scale: 1.0, shadow: false })
        };
        rect(&mut out, [x, y, w, h], 7.0, EDGE);
        rect(&mut out, [x + 1.0, y + 1.0, w - 2.0, h - 2.0], 6.0, FILL);
        text(&mut out, [x + 12.0, y + 11.0], self.kind.title(), BRIGHT);
        let close = [x + w - 26.0, y + 6.0, 20.0, 18.0];
        let close_hover = inside(close, mouse);
        text(&mut out, [close[0] + 7.0, close[1] + 5.0], "x", if close_hover { BRIGHT } else { FAINT });
        self.hits.push((Hit::Close, close));
        if let Some((to, words)) = self.kind.link() {
            let link = [close[0] - measure(words) - 14.0, y + 6.0, measure(words) + 8.0, 18.0];
            text(&mut out, [link[0] + 4.0, link[1] + 5.0], words, if inside(link, mouse) { BRIGHT } else { FAINT });
            self.hits.push((Hit::Link(to), link));
        }

        let list = [x + 8.0, y + 30.0, w - 16.0, list_h];
        out.push(Draw::Clip(list));
        if self.entries.is_empty() {
            text(&mut out, [list[0] + 4.0, list[1] + 8.0], self.kind.empty(), FAINT);
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll(list_h));
        for (i, e) in self.entries.iter().enumerate() {
            let ry = list[1] + i as f32 * (ROW_H + GAP) - self.scroll;
            if ry + ROW_H < list[1] || ry > list[1] + list_h {
                continue;
            }
            let r = [list[0], ry, list[2], ROW_H];
            let visible = inside(list, mouse);
            let hovered = visible && inside(r, mouse);
            rect(&mut out, r, 4.0, if hovered { ROW_HOVER } else { ROW });
            if e.current {
                rect(&mut out, [r[0] + 6.0, r[1] + 8.0, 4.0, 4.0], 2.0, accent);
            }
            let mut label = e.label.clone();
            let room = r[2] - 40.0 - measure(&e.note) - 8.0 - if e.removable { 22.0 } else { 0.0 };
            while label.chars().count() > 1 && measure(&label) > room {
                label.pop();
            }
            text(&mut out, [r[0] + 16.0, r[1] + 6.0], &label, if hovered { BRIGHT } else { TEXT });
            let removable = if e.removable { 22.0 } else { 0.0 };
            text(&mut out, [r[0] + r[2] - 8.0 - removable - measure(&e.note), r[1] + 6.0], &e.note, FAINT);
            self.hits.push((Hit::Row(i), r));
            if e.removable {
                let c = [r[0] + r[2] - 20.0, r[1], 20.0, ROW_H];
                let sure = self.confirm == Some(i);
                let on = visible && inside(c, mouse);
                text(&mut out, [c[0] + if sure { -22.0 } else { 6.0 }, c[1] + 6.0], if sure { "sure?" } else { "x" }, if sure { BAD } else if on { BRIGHT } else { FAINT });
                self.hits.push((Hit::Remove(i), c));
            }
        }
        out.push(Draw::Unclip);

        let fy = list[1] + list_h + 8.0;
        let button_w = measure(self.kind.add()) + 20.0;
        let field = [x + 8.0, fy, w - 16.0 - button_w - GAP, ROW_H];
        rect(&mut out, field, 4.0, ROW);
        let mut shown = if self.input.is_empty() { self.kind.field().to_owned() } else { format!("{}_", self.input) };
        // A long one shows its end, where the typing is.
        while shown.chars().count() > 1 && measure(&shown) > field[2] - 12.0 {
            shown.remove(0);
        }
        text(&mut out, [field[0] + 6.0, field[1] + 6.0], &shown, if self.input.is_empty() { FAINT } else { BRIGHT });
        let button = [field[0] + field[2] + GAP, fy, button_w, ROW_H];
        let usable = !self.input.is_empty();
        let on = usable && inside(button, mouse);
        rect(&mut out, button, 4.0, if on { accent & 0x00FF_FFFF | 0x66000000 } else { ROW });
        text(&mut out, [button[0] + 10.0, button[1] + 6.0], self.kind.add(), if usable { BRIGHT } else { FAINT });
        self.hits.push((Hit::Add, button));
        if !self.message.is_empty() {
            text(&mut out, [x + 10.0, fy + ROW_H + 8.0], &self.message, FAINT);
        }
        out
    }

    pub fn press(&mut self, p: [f32; 2]) -> Act {
        let Some(&(hit, _)) = self.hits.iter().rev().find(|(_, r)| inside(*r, p)) else {
            self.confirm = None;
            return Act::None;
        };
        match hit {
            Hit::Close => Act::Close,
            Hit::Row(i) => {
                self.confirm = None;
                Act::Use(self.entries[i].key.clone())
            }
            Hit::Remove(i) => {
                if self.confirm == Some(i) {
                    self.confirm = None;
                    Act::Remove(self.entries[i].key.clone())
                } else {
                    self.confirm = Some(i);
                    Act::None
                }
            }
            Hit::Add => self.submit(),
            Hit::Link(kind) => Act::Open(kind),
        }
    }

    fn submit(&mut self) -> Act {
        let name = self.input.trim().to_owned();
        if name.is_empty() { Act::None } else { Act::Add(name) }
    }

    pub fn key(&mut self, key: &str) -> Act {
        match key.strip_prefix("key.keyboard.").unwrap_or(key) {
            "escape" => Act::Close,
            "enter" | "keypad.enter" => self.submit(),
            "backspace" => {
                self.input.pop();
                Act::None
            }
            _ => Act::None,
        }
    }

    pub fn char(&mut self, c: char) {
        if !c.is_control() && self.input.chars().count() < self.kind.max_input() {
            self.input.push(c);
        }
    }

    /// Pasted text, as if typed; what a line break or a space would carry is dropped.
    pub fn paste(&mut self, text: &str) {
        for c in text.trim().chars() {
            self.char(c);
        }
    }

    pub fn scroll(&mut self, delta: f32) {
        self.scroll = (self.scroll - delta * 14.0).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(k: &str, removable: bool) -> Entry {
        Entry { key: k.into(), label: k.into(), note: String::new(), removable, current: false }
    }

    fn sheet() -> Sheet {
        let mut s = Sheet::new(Kind::Profiles, vec![entry("pvp", true), entry("legit", true)]);
        s.frame([800.0, 450.0], [0.0, 0.0], 0xFFFF9A4D, &|t| t.chars().count() as f32 * 6.0);
        s
    }

    fn centre(s: &Sheet, hit: Hit) -> [f32; 2] {
        let r = s.hits.iter().find(|(h, _)| *h == hit).unwrap().1;
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn a_click_uses_the_row() {
        let mut s = sheet();
        let at = centre(&s, Hit::Row(1));
        assert_eq!(s.press(at), Act::Use("legit".into()));
        assert_eq!(s.press([0.0, 0.0]), Act::None);
    }

    #[test]
    fn removing_asks_twice() {
        let mut s = sheet();
        let cross = centre(&s, Hit::Remove(0));
        assert_eq!(s.press(cross), Act::None);
        s.frame([800.0, 450.0], cross, 0xFFFF9A4D, &|t| t.chars().count() as f32 * 6.0);
        assert_eq!(s.press(cross), Act::Remove("pvp".into()));
    }

    #[test]
    fn typing_then_enter_adds() {
        let mut s = sheet();
        for c in "my pvp".chars() {
            s.char(c);
        }
        assert_eq!(s.key("key.keyboard.enter"), Act::Add("my pvp".into()));
        s.key("key.keyboard.backspace");
        assert_eq!(s.key("key.keyboard.enter"), Act::Add("my pv".into()));
        assert_eq!(s.key("key.keyboard.escape"), Act::Close);
    }

    #[test]
    fn accounts_and_proxies_lead_to_each_other() {
        let mut s = Sheet::new(Kind::Accounts, Vec::new());
        s.frame([800.0, 450.0], [0.0, 0.0], 0xFFFF9A4D, &|t| t.chars().count() as f32 * 6.0);
        let link = centre(&s, Hit::Link(Kind::Proxies));
        assert_eq!(s.press(link), Act::Open(Kind::Proxies));
    }

    #[test]
    fn the_field_has_a_limit() {
        let mut s = Sheet::new(Kind::Accounts, Vec::new());
        for _ in 0..40 {
            s.char('a');
        }
        assert_eq!(s.input.chars().count(), 16);
    }
}
