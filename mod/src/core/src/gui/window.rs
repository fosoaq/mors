//! The window a list setting opens: a search, All / Chosen, and a row per entry with its icon and a
//! switch. The entries are what the game knows (blocks, items), the setting's defaults and what is
//! already chosen; with nothing known, a typed id can still be added.

use super::{Hit as Top, ClickGui};
use crate::{
    kit::{self, bold, medium, Align, Field, Look, Scroll, DIM, INK, S2, S3},
    matching,
    registry::Registry,
    setting::Value,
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
        Window { i, j, search: Field { focused: true, ..Field::default() }, chosen: false, scroll: Scroll::default() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Hit {
    /// The window's own plate: a click on it is no click on the shade.
    Pane,
    Close,
    Search,
    Tab(bool),
    Reset,
    Entry(String),
    /// The typed id, which nothing known matches.
    Typed(String),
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

/// What the typed text would be as an entry.
fn typed_id(text: &str) -> String {
    plain(text.trim()).to_lowercase().replace(' ', "_")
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
        let known: &[String] = if s.id.contains("block") {
            &self.known_blocks
        } else if s.id.contains("item") {
            &self.known_items
        } else {
            &[]
        };
        let default: &[String] = match &s.default {
            Value::List(v) => v,
            _ => &[],
        };
        let mut seen = HashSet::new();
        known.iter().chain(default).chain(chosen_of(r, i, j)).filter(|id| seen.insert(plain(id))).map(String::as_str).collect()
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
        ui.text([x + 22.0, y + 22.0], s.name, bold(20), INK);
        let close = [x + w - 22.0 - 32.0, y + 16.0, 32.0, 32.0];
        if ui.hover(close) {
            ui.rect(close, 8.0, S3);
        }
        ui.icon_in(close, "x", 17.0, DIM);
        ui.hit(close, Top::Win(Hit::Close));

        win.search.focused = true;
        ui.field([x + 22.0, y + 64.0, w - 44.0, 40.0], Some("search"), &win.search, "Search", Top::Win(Hit::Search));
        ui.choices([x + 22.0, y + 114.0, 200.0, 34.0], &["All", "Chosen"], usize::from(win.chosen), false, |n| Top::Win(Hit::Tab(n == 1)));
        let changed = r.state(i).values[j] != s.default;
        let rw = ui.button_width("Reset", Some("rotate-ccw"));
        ui.button([x + w - 22.0 - rw, y + 114.0, rw, 34.0], "Reset", Some("rotate-ccw"), if changed { Look::Plain } else { Look::Off }, Top::Win(Hit::Reset));

        let all = self.entries(r, i, j);
        let chosen = chosen_of(r, i, j);
        let query = win.search.text.trim().to_lowercase();
        let typed = typed_id(&query);
        let offer = !typed.is_empty() && !all.iter().any(|id| plain(id) == typed);
        let shown: Vec<&str> = all
            .iter()
            .copied()
            .filter(|id| !win.chosen || chosen.iter().any(|c| plain(c) == plain(id)))
            .filter(|id| query.is_empty() || matching::score(&query, plain(id)).is_some() || plain(id).contains(&typed))
            .collect();
        let lead = usize::from(offer);
        let list = [x + 22.0, y + 160.0, w - 44.0, h - 160.0 - 22.0];
        let off = win.scroll.lay((lead + shown.len()) as f32 * ROW, list[3]);
        ui.clip(list);
        if lead + shown.len() == 0 {
            ui.line([list[0], list[1] + 20.0, list[2], 24.0], if win.chosen { "Nothing chosen yet" } else { "Nothing here" }, medium(15), DIM, Align::Middle);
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
                ui.line([rr[0] + 46.0, rr[1], rr[2] - 60.0, ROW], &format!("Add {typed}"), medium(15), INK, Align::Left);
                ui.hit(rr, Top::Win(Hit::Typed(typed.clone())));
                continue;
            }
            let id = shown[n - lead];
            let on = chosen.iter().any(|c| plain(c) == plain(id));
            let full = if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") };
            ui.draws.push(kit::Draw::Stack { id: full, at: [rr[0] + 10.0, rr[1] + 7.0], size: 24.0 });
            ui.line([rr[0] + 46.0, rr[1], rr[2] - 110.0, ROW], &nice(id), medium(15), if on || over { INK } else { kit::SOFT }, Align::Left);
            ui.switch([rr[0] + rr[2] - 44.0, rr[1] + 10.0], if on { 1.0 } else { 0.0 }, Top::Win(Hit::Entry(id.to_owned())));
            ui.hit(rr, Top::Win(Hit::Entry(id.to_owned())));
        }
        ui.unclip();
        ui.scrollbar(list, &win.scroll);
        self.window = Some(win);
    }

    /// A press while the window is open; the shade closes it.
    pub(super) fn press_window(&mut self, r: &mut Registry, hit: Option<Top>, button: u8) -> super::Outcome {
        let Some(win) = self.window.as_mut() else { return super::Outcome::default() };
        let (i, j) = (win.i, win.j);
        match hit {
            Some(Top::Win(Hit::Entry(id))) if button == 0 => toggle(r, i, j, &id),
            Some(Top::Win(Hit::Typed(id))) if button == 0 => toggle(r, i, j, &id),
            Some(Top::Win(Hit::Tab(chosen))) => {
                win.chosen = chosen;
                win.scroll.at = 0.0;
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
        let typed = typed_id(&win.search.text);
        if !typed.is_empty() && !chosen_of(r, i, j).iter().any(|c| plain(c) == typed) && !self.entries(r, i, j).iter().any(|id| plain(id) == typed) {
            toggle(r, i, j, &typed);
        }
    }
}
