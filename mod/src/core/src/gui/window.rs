//! The window a list setting opens: a search, All / Chosen, and a row per entry with its icon and a
//! switch. The entries are what the game knows (blocks, items), the setting's defaults and what is
//! already chosen; with nothing known, a typed id can still be added.
//!
//! A list of free text (lines, names) has nothing to pick from: its window is a field with an Add button
//! and a row per entry with a button that removes it.

use super::{ClickGui, Hit as Top};
use crate::lang::tr;
use crate::{
    kit::{self, Align, DIM, Field, INK, Look, S2, S3, Scroll, bold, medium},
    matching,
    registry::Registry,
    setting::{Ids, Value},
};
use std::collections::HashSet;

type Ui<'a> = kit::Ui<'a, Top>;

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 660.0;
const ROW: f32 = 38.0;

#[derive(Debug)]
pub(super) struct Window {
    pub i: usize,
    pub j: usize,
    pub search: Field,
    pub chosen: bool,
    pub scroll: Scroll,
}

impl Window {
    pub(super) fn new(i: usize, j: usize) -> Window {
        Window { i, j, search: Field::focused(), chosen: false, scroll: Scroll::default() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Hit {
    /// The window's own plate: a click on it is no click on the shade.
    Pane,
    Close,
    Search,
    Tab(bool),
    Clear,
    Reset,
    Entry(String),
    /// The typed id, which nothing known matches.
    Typed(String),
    /// A free-text list: the typed entry joins the list.
    Add,
    /// A free-text list: this entry leaves it.
    Remove(String),
}

/// An id without its namespace: lists keep the short form.
pub(super) fn plain(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

/// "oak_log" as "Oak log".
fn nice(id: &str) -> String {
    let s = plain(id).replace('_', " ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

fn chosen_of(r: &Registry, i: usize, j: usize) -> &[String] {
    match &r.state(i).values[j] {
        Value::List(v) => v,
        _ => &[],
    }
}

/// What the typed text would be as an entry: an id of the game in its lower case with underscores, a packet's
/// name as it is, a free line (a name, a message) untouched.
fn typed_id(text: &str, ids: Option<Ids>) -> String {
    let text = text.trim();
    match ids {
        None => text.to_owned(),
        Some(Ids::Packets) => text.replace(' ', ""),
        Some(_) => plain(text).to_lowercase().replace(' ', "_"),
    }
}

/// An entry as the list shows it.
fn label(id: &str, ids: Option<Ids>) -> String {
    match ids {
        Some(Ids::Sounds | Ids::Packets) | None => id.to_owned(),
        _ => nice(id),
    }
}

/// Whether the list holds free text (lines, names) rather than ids the game knows.
fn is_free(r: &Registry, i: usize, j: usize) -> bool {
    r.info(i).settings[j].ids.is_none()
}

/// An entry of a free-text list stays as typed (no namespace stripped); one already there is not added twice.
fn free_add(r: &mut Registry, i: usize, j: usize, text: &str) -> bool {
    let text = text.trim();
    let mut items = chosen_of(r, i, j).to_vec();
    if text.is_empty() || items.iter().any(|c| c == text) {
        return false;
    }
    items.push(text.to_owned());
    let _ = r.set_value(i, j, Value::List(items));
    true
}

fn free_remove(r: &mut Registry, i: usize, j: usize, text: &str) {
    let mut items = chosen_of(r, i, j).to_vec();
    items.retain(|c| c != text);
    let _ = r.set_value(i, j, Value::List(items));
}

/// Puts `id` in the list, or takes it out when it is there.
fn toggle(r: &mut Registry, i: usize, j: usize, id: &str) {
    let mut items = chosen_of(r, i, j).to_vec();
    let p = plain(id);
    match items.iter().position(|c| plain(c) == p) {
        Some(n) => {
            items.remove(n);
        }
        None => items.push(p.to_owned()),
    }
    let _ = r.set_value(i, j, Value::List(items));
}

impl ClickGui {
    /// Every entry the window can show, in a fixed order (known, defaults, the rest chosen).
    fn entries<'a>(&'a self, r: &'a Registry, i: usize, j: usize) -> Vec<&'a str> {
        let s = &r.info(i).settings[j];
        let known: Vec<&'a str> = match s.ids {
            Some(Ids::Blocks) => self.known_blocks.iter().map(String::as_str).collect(),
            Some(Ids::Items) => self.known_items.iter().map(String::as_str).collect(),
            Some(Ids::Mobs) => self.known_mobs.iter().map(String::as_str).collect(),
            Some(Ids::Sounds) => self.known_sounds.iter().map(String::as_str).collect(),
            Some(Ids::Enchantments) => crate::modules::villager_roller::NAMES.to_vec(),
            Some(Ids::Packets) => crate::packet_names::ALL.to_vec(),
            Some(Ids::Modules) => r.infos().map(|(_, m)| m.id).collect(),
            None => Vec::new(),
        };
        let default: &[String] = match &s.default {
            Value::List(v) => v,
            _ => &[],
        };
        let mut seen = HashSet::new();
        known
            .into_iter()
            .chain(default.iter().map(String::as_str))
            .chain(chosen_of(r, i, j).iter().map(String::as_str))
            .filter(|id| seen.insert(plain(id)))
            .collect()
    }

    /// The window over everything: shade, plate, controls and the list.
    pub(super) fn window_frame(&mut self, ui: &mut Ui<'_>, r: &Registry) {
        let Some(mut win) = self.window.take() else { return };
        let (i, j) = (win.i, win.j);
        let screen = ui.cx.size;
        let (w, h) = (WIDTH.min(screen[0] - 20.0), HEIGHT.min(screen[1] - 20.0));
        let (x, y) = (((screen[0] - w) / 2.0).round(), ((screen[1] - h) / 2.0).round());
        ui.shade(Top::Shade);
        ui.rect([x, y, w, h], 18.0, 0xFF12_1215);
        ui.hit([x, y, w, h], Top::Win(Hit::Pane));
        let s = &r.info(i).settings[j];
        ui.text([x + 22.0, y + 22.0], &tr(s.name), bold(20), INK);
        let close = [x + w - 22.0 - 32.0, y + 16.0, 32.0, 32.0];
        if ui.hover(close) {
            ui.rect(close, 8.0, S3);
        }
        ui.icon_in(close, "x", 17.0, DIM);
        ui.hit(close, Top::Win(Hit::Close));

        win.search.focused = true;
        if is_free(r, i, j) {
            self.free_frame(ui, r, &mut win, [x, y, w, h]);
            self.window = Some(win);
            return;
        }
        ui.field(
            [x + 22.0, y + 64.0, w - 44.0, 40.0],
            Some("search"),
            &win.search,
            &tr("Search"),
            Top::Win(Hit::Search),
        );
        let chosen = chosen_of(r, i, j);
        let chosen_label = if chosen.is_empty() {
            tr("Chosen").into_owned()
        } else {
            crate::lang::trf("Chosen ({n})", &[("n", &chosen.len().to_string())])
        };
        ui.choices(
            [x + 22.0, y + 114.0, 220.0, 34.0],
            &[&tr("All"), &chosen_label],
            usize::from(win.chosen),
            false,
            |n| Top::Win(Hit::Tab(n == 1)),
        );
        let changed = r.state(i).values[j] != s.default;
        let rw = ui.button_width(&tr("Reset"), Some("rotate-ccw"));
        ui.button(
            [x + w - 22.0 - rw, y + 114.0, rw, 34.0],
            &tr("Reset"),
            Some("rotate-ccw"),
            if changed { Look::Plain } else { Look::Off },
            Top::Win(Hit::Reset),
        );
        let cw = ui.button_width(&tr("Clear"), Some("trash-2"));
        ui.button(
            [x + w - 22.0 - rw - 8.0 - cw, y + 114.0, cw, 34.0],
            &tr("Clear"),
            Some("trash-2"),
            if chosen.is_empty() { Look::Off } else { Look::Bad },
            Top::Win(Hit::Clear),
        );

        let (ids, is_enchant) = (s.ids, s.ids == Some(Ids::Enchantments));
        let all = self.entries(r, i, j);
        let query = win.search.text.trim().to_lowercase();
        let typed = typed_id(win.search.text.as_str(), ids);
        let offer = !typed.is_empty() && !all.iter().any(|id| plain(id) == typed);
        let shown: Vec<&str> = all
            .iter()
            .copied()
            .filter(|id| !win.chosen || chosen.iter().any(|c| plain(c) == plain(id)))
            .filter(|id| {
                query.is_empty()
                    || matching::score(&query, plain(id)).is_some()
                    || plain(id).to_lowercase().contains(&typed.to_lowercase())
            })
            .collect();
        let lead = usize::from(offer);
        let list = [x + 22.0, y + 160.0, w - 44.0, h - 160.0 - 22.0];
        let off = win.scroll.lay((lead + shown.len()) as f32 * ROW, list[3]);
        ui.clip(list);
        if lead + shown.len() == 0 {
            ui.line(
                [list[0], list[1] + 20.0, list[2], 24.0],
                &tr(if win.chosen { "Nothing chosen yet" } else { "Nothing here" }),
                medium(15),
                DIM,
                Align::Middle,
            );
        }
        let first = (-off / ROW).floor().max(0.0) as usize;
        let last = ((list[3] - off) / ROW).ceil().max(0.0) as usize;
        for n in first..(lead + shown.len()).min(last + 1) {
            let rr = [list[0], list[1] + off + n as f32 * ROW, list[2] - 10.0, ROW];
            let over = ui.hover(rr);
            if over {
                ui.rect(rr, 8.0, S2);
            }
            if n < lead {
                ui.icon_in([rr[0] + 10.0, rr[1], 24.0, ROW], "plus", 17.0, ui.cx.accent);
                ui.line(
                    [rr[0] + 46.0, rr[1], rr[2] - 60.0, ROW],
                    &crate::lang::trf("Add {name}", &[("name", &typed)]),
                    medium(15),
                    INK,
                    Align::Left,
                );
                ui.hit(rr, Top::Win(Hit::Typed(typed.clone())));
                continue;
            }
            let id = shown[n - lead];
            let on = chosen.iter().any(|c| plain(c) == plain(id));
            let full = if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") };
            let stack = match ids {
                Some(Ids::Enchantments) => Some("minecraft:enchanted_book".to_owned()),
                Some(Ids::Blocks | Ids::Items) => Some(full),
                // A mob is shown by its spawn egg, when the game has one.
                Some(Ids::Mobs) => Some(format!("{full}_spawn_egg"))
                    .filter(|egg| self.known_items.iter().any(|i| *i == *egg || format!("minecraft:{i}") == *egg)),
                _ => None,
            };
            match (stack, ids) {
                (Some(id), _) => ui.draws.push(kit::Draw::Stack { id, at: [rr[0] + 10.0, rr[1] + 7.0], size: 24.0 }),
                (None, ids) => {
                    let icon = match ids {
                        Some(Ids::Sounds) => "volume-2",
                        Some(Ids::Packets) => "network",
                        Some(Ids::Modules) => "puzzle",
                        Some(Ids::Mobs) => "user",
                        _ => "pencil",
                    };
                    ui.icon_in([rr[0] + 10.0, rr[1], 24.0, ROW], icon, 17.0, DIM);
                }
            }
            let right_pad = if is_enchant { 116.0 } else { 64.0 };
            ui.line(
                [rr[0] + 46.0, rr[1], rr[2] - 46.0 - right_pad, ROW],
                &label(id, ids),
                medium(15),
                if on || over { INK } else { kit::SOFT },
                Align::Left,
            );
            if is_enchant && let Some(max) = crate::modules::villager_roller::max_enchant_level(id) {
                let tag = crate::lang::trf("Max {n}", &[("n", crate::modules::villager_roller::roman(max))]);
                ui.line([rr[0] + rr[2] - 110.0, rr[1], 56.0, ROW], &tag, medium(12), DIM, Align::Right);
            }
            ui.switch(
                [rr[0] + rr[2] - 44.0, rr[1] + 10.0],
                if on { 1.0 } else { 0.0 },
                Top::Win(Hit::Entry(id.to_owned())),
            );
            ui.hit(rr, Top::Win(Hit::Entry(id.to_owned())));
        }
        ui.unclip();
        ui.scrollbar(list, &win.scroll);
        self.window = Some(win);
    }

    /// The window of a list of free text: the field and its Add button, the count with Reset and Clear, and the
    /// entries, each with a button that removes it.
    fn free_frame(&mut self, ui: &mut Ui<'_>, r: &Registry, win: &mut Window, [x, y, w, h]: [f32; 4]) {
        let (i, j) = (win.i, win.j);
        let s = &r.info(i).settings[j];
        let typed = win.search.text.trim().to_owned();
        let fresh = !typed.is_empty() && !chosen_of(r, i, j).contains(&typed);
        let aw = ui.button_width(&tr("Add"), Some("plus"));
        ui.field(
            [x + 22.0, y + 64.0, w - 44.0 - aw - 8.0, 40.0],
            Some("pencil"),
            &win.search,
            &tr("New entry"),
            Top::Win(Hit::Search),
        );
        ui.button(
            [x + w - 22.0 - aw, y + 64.0, aw, 40.0],
            &tr("Add"),
            Some("plus"),
            if fresh { Look::Main } else { Look::Off },
            Top::Win(Hit::Add),
        );

        let chosen = chosen_of(r, i, j);
        let count = match chosen.len() {
            0 => tr("No entries yet").into_owned(),
            n => crate::lang::trn(n, "{n} entry", "{n} entries"),
        };
        ui.line([x + 22.0, y + 114.0, 220.0, 34.0], &count, medium(15), DIM, Align::Left);
        let changed = r.state(i).values[j] != s.default;
        let rw = ui.button_width(&tr("Reset"), Some("rotate-ccw"));
        ui.button(
            [x + w - 22.0 - rw, y + 114.0, rw, 34.0],
            &tr("Reset"),
            Some("rotate-ccw"),
            if changed { Look::Plain } else { Look::Off },
            Top::Win(Hit::Reset),
        );
        let cw = ui.button_width(&tr("Clear"), Some("trash-2"));
        ui.button(
            [x + w - 22.0 - rw - 8.0 - cw, y + 114.0, cw, 34.0],
            &tr("Clear"),
            Some("trash-2"),
            if chosen.is_empty() { Look::Off } else { Look::Bad },
            Top::Win(Hit::Clear),
        );

        let list = [x + 22.0, y + 160.0, w - 44.0, h - 160.0 - 22.0];
        let off = win.scroll.lay(chosen.len() as f32 * ROW, list[3]);
        ui.clip(list);
        if chosen.is_empty() {
            ui.line([list[0], list[1] + 20.0, list[2], 24.0], &tr("Nothing here"), medium(15), DIM, Align::Middle);
        }
        let first = (-off / ROW).floor().max(0.0) as usize;
        let last = ((list[3] - off) / ROW).ceil().max(0.0) as usize;
        for (n, text) in chosen.iter().enumerate().take(last + 1).skip(first) {
            let rr = [list[0], list[1] + off + n as f32 * ROW, list[2] - 10.0, ROW];
            let over = ui.hover(rr);
            if over {
                ui.rect(rr, 8.0, S2);
            }
            ui.line(
                [rr[0] + 12.0, rr[1], rr[2] - 64.0, ROW],
                text,
                medium(15),
                if over { INK } else { kit::SOFT },
                Align::Left,
            );
            let gone = [rr[0] + rr[2] - 38.0, rr[1] + 3.0, 32.0, ROW - 6.0];
            let on_gone = ui.hover(gone);
            if on_gone {
                ui.rect(gone, 8.0, S3);
            }
            ui.icon_in(gone, "x", 15.0, if on_gone { INK } else { DIM });
            ui.hit(gone, Top::Win(Hit::Remove(text.clone())));
        }
        ui.unclip();
        ui.scrollbar(list, &win.scroll);
    }

    /// A press while the window is open; the shade closes it.
    pub(super) fn press_window(&mut self, r: &mut Registry, hit: Option<Top>, button: u8) -> super::Outcome {
        let Some(win) = self.window.as_mut() else { return super::Outcome::default() };
        let (i, j) = (win.i, win.j);
        match hit {
            Some(Top::Win(Hit::Entry(id))) if button == 0 => toggle(r, i, j, &id),
            Some(Top::Win(Hit::Typed(id))) if button == 0 => toggle(r, i, j, &id),
            Some(Top::Win(Hit::Add)) if button == 0 => {
                if free_add(r, i, j, &win.search.text) {
                    win.search = Field::focused();
                }
            }
            Some(Top::Win(Hit::Remove(text))) if button == 0 => free_remove(r, i, j, &text),
            Some(Top::Win(Hit::Tab(chosen))) => {
                win.chosen = chosen;
                win.scroll.at = 0.0;
            }
            Some(Top::Win(Hit::Clear)) => {
                let _ = r.set_value(i, j, Value::List(Vec::new()));
            }
            Some(Top::Win(Hit::Reset)) => {
                let default = r.info(i).settings[j].default.clone();
                let _ = r.set_value(i, j, default);
            }
            Some(Top::Win(Hit::Close)) | Some(Top::Shade) | None => self.window = None,
            _ => {}
        }
        super::USED
    }

    /// Enter in the window's search adds the typed id when nothing known matches it.
    pub(super) fn add_typed(&mut self, r: &mut Registry) {
        let Some(win) = &self.window else { return };
        let (i, j) = (win.i, win.j);
        if is_free(r, i, j) {
            let text = win.search.text.clone();
            if free_add(r, i, j, &text)
                && let Some(win) = self.window.as_mut()
            {
                win.search = Field::focused();
            }
            return;
        }
        let ids = r.info(i).settings[j].ids;
        let typed = typed_id(&win.search.text, ids);
        if !typed.is_empty()
            && !chosen_of(r, i, j).iter().any(|c| plain(c) == typed)
            && !self.entries(r, i, j).iter().any(|id| plain(id) == typed)
        {
            toggle(r, i, j, &typed);
        }
    }
}
