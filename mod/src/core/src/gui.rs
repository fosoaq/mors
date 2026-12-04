//! The click GUI, free of game types: panels per category, modules, their settings, search and
//! the description of the hovered module. `frame` lays it out and returns what to draw; the input
//! methods act on the registry with what the last frame put where.
//!
//! Panels dragged by their header, right click on it folds, module names centred and in the
//! accent when on, left click toggles, right click unfolds the settings under the module with an
//! accent bar, the description beside the hovered module, search on top. OLED black over the
//! game's own menu blur; no sounds.

use crate::{
    bind::{self, Bind, BindMode},
    matching,
    module::Category,
    registry::Registry,
    setting::{Kind, Value},
};
use std::collections::{HashMap, HashSet};

pub type Argb = u32;

/// What the game draws, in order (GUI pixels).
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Rect { r: [f32; 4], radius: f32, color: Argb },
    Text { at: [f32; 2], text: String, color: Argb },
    /// What follows is cut to this rect, until `Unclip`.
    Clip([f32; 4]),
    Unclip,
    /// HUD text: scaled about its top left, with the game's shadow.
    Label { at: [f32; 2], text: String, color: Argb, scale: f32, shadow: bool },
    /// The icon of the player's inventory slot (0..36), 16 × 16.
    Item { at: [f32; 2], slot: usize },
    /// Part of a picture (a mod texture, `mors:gui/...`) mapped onto a quad: corners clockwise
    /// from the top left, each with its picture coordinates (0..1); `tint` is ARGB.
    Picture { name: &'static str, quad: [[f32; 2]; 4], uv: [[f32; 2]; 4], tint: Argb },
    /// A filled triangle, each corner its own ARGB colour (blended between them).
    Triangle { points: [[f32; 2]; 3], colors: [Argb; 3] },
}

impl Draw {
    /// The same draw, `by` further right and down.
    pub fn moved(self, by: [f32; 2]) -> Draw {
        let add = |p: [f32; 2]| [p[0] + by[0], p[1] + by[1]];
        match self {
            Draw::Rect { r, radius, color } => Draw::Rect { r: [r[0] + by[0], r[1] + by[1], r[2], r[3]], radius, color },
            Draw::Text { at, text, color } => Draw::Text { at: add(at), text, color },
            Draw::Clip(r) => Draw::Clip([r[0] + by[0], r[1] + by[1], r[2], r[3]]),
            Draw::Unclip => Draw::Unclip,
            Draw::Label { at, text, color, scale, shadow } => Draw::Label { at: add(at), text, color, scale, shadow },
            Draw::Item { at, slot } => Draw::Item { at: add(at), slot },
            Draw::Picture { name, quad, uv, tint } => Draw::Picture { name, quad: quad.map(add), uv, tint },
            Draw::Triangle { points, colors } => Draw::Triangle { points: points.map(add), colors },
        }
    }
}

/// What a frame put where, for the clicks after it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Search,
    EditHud,
    Header(usize),
    Fold(usize),
    Module(usize),
    Bind(usize),
    Group(usize, &'static str),
    Setting(usize, usize),
    /// A slider over `[x0, x1]`; `part` 0 for the value, 1..=4 for a colour's H, S, V, A.
    Slider { i: usize, j: usize, part: u8, x0: f32, x1: f32 },
    Chip { i: usize, j: usize, k: usize },
    /// A list's field for a new entry.
    Add(usize, usize),
}

/// A field taking typed text.
#[derive(Clone, Debug, PartialEq)]
enum Field {
    /// A text setting being edited.
    Text { i: usize, j: usize, text: String },
    /// A new entry for a list setting.
    Add { i: usize, j: usize, text: String },
    /// The next key becomes the module's bind.
    Bind(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Anim {
    Panel(usize),
    Module(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub category: Category,
    pub x: f32,
    pub y: f32,
    pub open: bool,
    scroll: f32,
    /// Put there by the player (dragged, or loaded): kept. Otherwise laid out with the others.
    pub placed: bool,
    /// Its body's height when the layout had to shorten it to fit below another panel (it scrolls).
    limit: Option<f32>,
}

/// What the game does after an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The input was the menu's (cancel the screen's own handling).
    pub used: bool,
    /// Close the menu.
    pub close: bool,
}

const USED: Outcome = Outcome { used: true, close: false };

// Sizes, GUI pixels.
const W: f32 = 112.0;
const HEADER: f32 = 17.0;
const ROW: f32 = 15.0;
const SET: f32 = 13.0;
const SLIDE: f32 = 17.0;
const PAD: f32 = 5.0;
const GAP: f32 = 8.0;
/// Room kept free at the bottom for the Edit HUD button (15 high, 5 from the edge).
const FOOT: f32 = 24.0;
const TEXT_H: f32 = 8.0;
const SEARCH_W: f32 = 170.0;
/// Panels start under the search bar.
const TOP: f32 = 28.0;
const TIP_W: f32 = 150.0;
const ANIM_MS: f32 = 160.0;

// Colours, ARGB.
const PANEL_BG: Argb = 0xEE05_0507;
const HEADER_BG: Argb = 0xFF0A_0A0E;
const SETTINGS_BG: Argb = 0xFF0C_0C11;
const HOVER: Argb = 0x18FF_FFFF;
const TEXT: Argb = 0xFFE8_EAF0;
const DIM: Argb = 0xFF8A_8F9C;
const FAINT: Argb = 0xFF55_5A66;
const TRACK: Argb = 0xFF20_222B;
const FIELD_BG: Argb = 0xFF15_161D;

pub struct ClickGui {
    pub panels: Vec<Panel>,
    /// Modules whose settings are unfolded.
    expanded: HashSet<usize>,
    /// Setting groups unfolded, and colour pickers / list editors open.
    groups: HashSet<(usize, &'static str)>,
    opened: HashSet<(usize, usize)>,
    pub search: String,
    field: Option<Field>,
    drag: Option<(usize, f32, f32)>,
    slide: Option<Hit>,
    hits: Vec<([f32; 4], Hit)>,
    anim: HashMap<Anim, f32>,
    last_ms: Option<u64>,
    /// Places moved since the last save.
    pub moved: bool,
    /// The menu's own bind was pressed again: the game closes it.
    pub close_asked: bool,
    /// The screen shows the HUD editor instead of the panels.
    pub editing: bool,
    /// The screen size the unplaced panels were last laid out for: they stay put while the menu
    /// is open (a module unfolding grows its panel; panels never jump under the cursor).
    laid_for: Option<[f32; 2]>,
    /// Each panel's rect in the last frame, for bringing the clicked one to the front.
    panel_rects: Vec<[f32; 4]>,
}

impl Default for ClickGui {
    fn default() -> Self {
        ClickGui::new()
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

fn with_alpha(c: Argb, a: f32) -> Argb {
    let alpha = ((c >> 24) as f32 * a.clamp(0.0, 1.0)) as u32;
    alpha << 24 | (c & 0x00FF_FFFF)
}

/// RGBA (settings) as ARGB (drawing).
fn argb(rgba: u32) -> Argb {
    (rgba & 0xff) << 24 | rgba >> 8
}

fn hsv(rgba: u32) -> [f32; 4] {
    let [r, g, b, a] = [rgba >> 24, rgba >> 16 & 0xff, rgba >> 8 & 0xff, rgba & 0xff].map(|c| c as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    [h, if max == 0.0 { 0.0 } else { d / max }, max, a]
}

fn rgba([h, s, v, a]: [f32; 4]) -> u32 {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let c = v * s;
    let x = c * (1.0 - ((h6 % 2.0) - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let ch = |f: f32| ((f + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    ch(r) << 24 | ch(g) << 16 | ch(b) << 8 | (a.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// `text` cut to `max` pixels with an ellipsis.
fn elide(text: &str, max: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while !out.is_empty() && measure(&format!("{out}…")) > max {
        out.pop();
    }
    format!("{out}…")
}

/// `text` in lines no wider than `max`.
fn wrap(text: &str, max: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if measure(&next) > max && !line.is_empty() {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// What a Multi's options or a List's entries show as chips.
fn chip_names(r: &Registry, i: usize, j: usize) -> Vec<String> {
    match (&r.info(i).settings[j].kind, &r.state(i).values[j]) {
        (Kind::Multi(options), _) => options.iter().map(|o| o.to_string()).collect(),
        (_, Value::List(items)) => items.iter().map(|it| bind::short(it).replace("minecraft:", "")).collect(),
        _ => Vec::new(),
    }
}

/// Where chips go in `[x, y, w]`, wrapping: each label (cut to fit) and its `[x, y, width]`.
fn chip_places(names: &[String], [x, y, w]: [f32; 3], measure: &dyn Fn(&str) -> f32) -> Vec<(String, [f32; 3])> {
    let (mut cx, mut cy) = (x, y);
    names
        .iter()
        .map(|name| {
            let label = elide(name, w - 8.0, measure);
            let cw = measure(&label) + 8.0;
            if cx + cw > x + w && cx > x {
                cx = x;
                cy += 12.0;
            }
            let at = [cx, cy, cw];
            cx += cw + 3.0;
            (label, at)
        })
        .collect()
}

/// How many lines the chips take in a width.
fn chip_lines(names: &[String], w: f32, measure: &dyn Fn(&str) -> f32) -> usize {
    chip_places(names, [0.0, 0.0, w], measure).last().map_or(1, |(_, [_, y, _])| (y / 12.0).round() as usize + 1)
}

/// The game's key names the menu reads.
const ESCAPE: &str = "key.keyboard.escape";
const ENTER: &str = "key.keyboard.enter";
const BACKSPACE: &str = "key.keyboard.backspace";
const DELETE: &str = "key.keyboard.delete";

impl ClickGui {
    pub fn new() -> ClickGui {
        let panels = Category::ALL
            .iter()
            .enumerate()
            .map(|(n, &category)| Panel { category, x: 10.0 + n as f32 * (W + GAP), y: 30.0, open: true, scroll: 0.0, placed: false, limit: None })
            .collect();
        ClickGui {
            panels,
            expanded: HashSet::new(),
            groups: HashSet::new(),
            opened: HashSet::new(),
            search: String::new(),
            field: None,
            drag: None,
            slide: None,
            hits: Vec::new(),
            anim: HashMap::new(),
            last_ms: None,
            moved: false,
            close_asked: false,
            editing: false,
            laid_for: None,
            panel_rects: Vec::new(),
        }
    }

    /// Fresh on opening: no field, drag or search left from last time.
    pub fn opened_now(&mut self) {
        self.field = None;
        self.drag = None;
        self.slide = None;
        self.search.clear();
        self.last_ms = None;
        self.close_asked = false;
        self.laid_for = None;
        self.editing = false;
    }

    /// A key is being chosen: the game's binds must not act on it.
    pub fn capturing(&self) -> bool {
        self.field.is_some()
    }

    // ---- places, saved apart from profiles

    pub fn save(&self) -> String {
        let mut out = String::from("# mors-gui 1\n");
        for p in self.panels.iter().filter(|p| p.placed) {
            out.push_str(&format!("panel {} {} {} {}\n", p.category.name(), p.x.round(), p.y.round(), u8::from(p.open)));
        }
        out
    }

    pub fn load(&mut self, text: &str) {
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            let ["panel", name, x, y, open] = f.as_slice() else { continue };
            let Some(p) = self.panels.iter_mut().find(|p| p.category.name() == *name) else { continue };
            if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
                p.x = x;
                p.y = y;
                p.open = *open != "0";
                p.placed = true;
            }
        }
    }

    // ---- what is shown

    fn matches(&self, r: &Registry, i: usize) -> bool {
        let info = r.info(i);
        self.search.trim().is_empty()
            || matching::score(&self.search, info.name).is_some()
            || matching::score(&self.search, info.id).is_some()
            || info.help.to_lowercase().contains(&self.search.trim().to_lowercase())
    }

    fn modules_of(&self, r: &Registry, c: Category) -> Vec<usize> {
        let mut v: Vec<usize> =
            r.infos().filter(|(i, info)| info.category == c && !r.state(*i).hidden && self.matches(r, *i)).map(|(i, _)| i).collect();
        v.sort_by_key(|&i| r.info(i).name);
        v
    }

    fn step(&mut self, key: Anim, target: bool, dt: f32) -> f32 {
        let t = self.anim.entry(key).or_insert(if target { 1.0 } else { 0.0 });
        let d = dt / ANIM_MS;
        *t = if target { (*t + d).min(1.0) } else { (*t - d).max(0.0) };
        ease(*t)
    }

    /// Lays out and returns what to draw this frame. `screen`: width and height; `accent`: RGBA.
    pub fn frame(
        &mut self,
        r: &Registry,
        screen: [f32; 2],
        mouse: [f32; 2],
        accent: u32,
        now_ms: u64,
        measure: &dyn Fn(&str) -> f32,
    ) -> Vec<Draw> {
        let dt = self.last_ms.map_or(ANIM_MS, |l| now_ms.saturating_sub(l) as f32).min(100.0);
        self.last_ms = Some(now_ms);
        let accent = argb(accent) | 0xFF00_0000;
        let mut out = Vec::new();
        let mut hits = Vec::new();
        let searching = !self.search.trim().is_empty();

        // The search bar, top centre.
        let sr = [(screen[0] - SEARCH_W) / 2.0, 6.0, SEARCH_W, 16.0];
        out.push(Draw::Rect { r: sr, radius: 4.0, color: PANEL_BG });
        let (shown, color) = if searching { (self.search.clone(), TEXT) } else { ("Search modules…".to_owned(), FAINT) };
        out.push(Draw::Text { at: [sr[0] + 7.0, sr[1] + 4.0], text: elide(&shown, SEARCH_W - 14.0, measure), color });
        if searching {
            out.push(Draw::Rect { r: [sr[0] + 6.0, sr[3] + sr[1] - 2.0, SEARCH_W - 12.0, 1.0], radius: 0.0, color: accent });
        }
        hits.push((sr, Hit::Search));
        let label = "Edit HUD";
        let bw = measure(label) + 16.0;
        let br = [(screen[0] - bw) / 2.0, screen[1] - 20.0, bw, 15.0];
        let over = inside(br, mouse);
        out.push(Draw::Rect { r: br, radius: 4.0, color: if over { HEADER_BG } else { PANEL_BG } });
        out.push(Draw::Text { at: [br[0] + 8.0, br[1] + 4.0], text: label.into(), color: if over { accent } else { DIM } });
        hits.push((br, Hit::EditHud));

        // A panel is as tall as its modules, down to the screen's bottom: no scrolling while it fits.
        let max_body = (screen[1] - TOP - HEADER - FOOT).max(ROW * 3.0);
        // Laid out on opening, on a new window size and while searching (the panels shown change).
        if self.laid_for != Some(screen) || searching {
            self.flow(r, screen, max_body, searching, measure);
            self.laid_for = if searching { None } else { Some(screen) };
        }
        self.panel_rects = vec![[0.0; 4]; self.panels.len()];

        let mut tip: Option<(String, [f32; 2], f32)> = None;
        for p in 0..self.panels.len() {
            let category = self.panels[p].category;
            let modules = self.modules_of(r, category);
            if searching && modules.is_empty() {
                continue;
            }
            // Kept on the screen.
            let (x, y) = {
                let pn = &mut self.panels[p];
                pn.x = pn.x.clamp(0.0, (screen[0] - W).max(0.0));
                pn.y = pn.y.clamp(0.0, (screen[1] - HEADER).max(0.0));
                (pn.x, pn.y)
            };
            let open = self.panels[p].open || searching;
            let t = self.step(Anim::Panel(p), open, dt);

            // Body height (before clipping), and its rows.
            let mut body = Vec::new();
            let mut h = 0.0;
            for &i in &modules {
                let e = self.step(Anim::Module(i), self.expanded.contains(&i), dt);
                let rows = if e > 0.0 { self.settings_rows(r, i, measure) } else { Vec::new() };
                let full: f32 = rows.iter().map(|row| row.height()).sum();
                body.push((i, rows, full * e));
                h += ROW + full * e;
            }
            let room = (screen[1] - FOOT - y - HEADER).max(ROW * 3.0);
            let room = if self.panels[p].placed { room } else { self.panels[p].limit.map_or(room, |l| room.min(l)) };
            let visible_h = (h.min(room) * t).max(0.0);
            let max_scroll = (h - room).max(0.0);
            let scroll = self.panels[p].scroll.clamp(0.0, max_scroll);
            self.panels[p].scroll = scroll;

            // Header.
            let hr = [x, y, W, HEADER];
            self.panel_rects[p] = [x, y, W, HEADER + visible_h];
            let radius = 4.0;
            out.push(Draw::Rect { r: [x, y, W, HEADER + visible_h], radius, color: PANEL_BG });
            out.push(Draw::Rect { r: hr, radius, color: HEADER_BG });
            out.push(Draw::Rect { r: [x, y + HEADER - 1.0, W, 1.0], radius: 0.0, color: accent });
            out.push(Draw::Text { at: [x + PAD + 1.0, y + (HEADER - TEXT_H) / 2.0], text: category.name().to_owned(), color: TEXT });
            let on = modules.iter().filter(|&&i| r.state(i).on).count();
            let count = format!("{on}/{}", modules.len());
            let cw = measure(&count);
            out.push(Draw::Text { at: [x + W - PAD - 9.0 - cw, y + (HEADER - TEXT_H) / 2.0], text: count, color: FAINT });
            let fold = [x + W - PAD - 6.0, y + HEADER / 2.0 - 0.5, 6.0, 1.0];
            out.push(Draw::Rect { r: fold, radius: 0.0, color: DIM });
            if !open {
                out.push(Draw::Rect { r: [fold[0] + 2.5, fold[1] - 2.5, 1.0, 6.0], radius: 0.0, color: DIM });
            }
            hits.push((hr, Hit::Header(p)));
            hits.push(([x + W - 18.0, y, 18.0, HEADER], Hit::Fold(p)));

            if visible_h <= 0.5 {
                continue;
            }
            let clip = [x, y + HEADER, W, visible_h];
            out.push(Draw::Clip(clip));
            let mut cy = y + HEADER - scroll;
            for (i, rows, shown_h) in body {
                let row = [x, cy, W, ROW];
                let hovered = inside(clip, mouse) && inside(row, mouse);
                if hovered {
                    out.push(Draw::Rect { r: row, radius: 0.0, color: HOVER });
                    tip = Some((r.info(i).help.to_owned(), [x + W + 4.0, cy], x));
                }
                let state = r.state(i);
                let name = r.info(i).name;
                let color = if state.on { accent } else if hovered { TEXT } else { DIM };
                let name = elide(name, W - 18.0, measure);
                let nw = measure(&name);
                out.push(Draw::Text { at: [x + (W - nw) / 2.0, cy + (ROW - TEXT_H) / 2.0], text: name, color });
                if self.expanded.contains(&i) {
                    out.push(Draw::Rect { r: [x + W - 8.0, cy + ROW / 2.0 - 0.5, 4.0, 1.0], radius: 0.0, color: FAINT });
                } else if !r.info(i).settings.is_empty() {
                    out.push(Draw::Rect { r: [x + W - 7.0, cy + ROW / 2.0 - 0.5, 1.0, 1.0], radius: 0.0, color: FAINT });
                }
                if inside(clip, [x + 1.0, cy + 1.0]) || inside(clip, [x + 1.0, cy + ROW - 1.0]) {
                    hits.push((self.cut(row, clip), Hit::Module(i)));
                }
                cy += ROW;
                if shown_h > 0.0 {
                    let srect = [x, cy, W, shown_h];
                    out.push(Draw::Rect { r: srect, radius: 0.0, color: SETTINGS_BG });
                    out.push(Draw::Rect { r: [x, cy, 2.0, shown_h], radius: 0.0, color: accent });
                    let mut sy = cy;
                    for row in &rows {
                        if sy >= cy + shown_h {
                            break;
                        }
                        self.draw_row(r, row, [x + 6.0, sy, W - 10.0], mouse, clip, accent, measure, &mut out, &mut hits);
                        sy += row.height();
                    }
                    cy += shown_h;
                }
            }
            out.push(Draw::Unclip);
            if max_scroll > 0.0 && t > 0.99 {
                let bar = room * room / h;
                let by = y + HEADER + (room - bar) * scroll / max_scroll;
                out.push(Draw::Rect { r: [x + W - 2.0, by, 1.5, bar], radius: 0.0, color: with_alpha(accent, 0.6) });
            }
        }

        // The hovered module's description, beside its panel (left of it near the right edge).
        if let Some((help, [mut tx, ty], panel_x)) = tip.filter(|(h, ..)| !h.is_empty()) {
            let lines = wrap(&help, TIP_W - 10.0, measure);
            let tw = lines.iter().map(|l| measure(l)).fold(0.0f32, f32::max) + 10.0;
            if tx + tw > screen[0] {
                tx = panel_x - 4.0 - tw;
            }
            let th = lines.len() as f32 * 10.0 + 6.0;
            out.push(Draw::Rect { r: [tx, ty, tw, th], radius: 3.0, color: 0xF208_080B });
            out.push(Draw::Rect { r: [tx, ty, 1.5, th], radius: 0.0, color: accent });
            for (n, l) in lines.into_iter().enumerate() {
                out.push(Draw::Text { at: [tx + 6.0, ty + 4.0 + n as f32 * 10.0], text: l, color: TEXT });
            }
        }
        self.hits = hits;
        out
    }

    /// A panel's height as laid out (its body unfolded in full, up to `max_body`).
    fn panel_height(&self, r: &Registry, p: usize, max_body: f32, searching: bool, measure: &dyn Fn(&str) -> f32) -> Option<f32> {
        let modules = self.modules_of(r, self.panels[p].category);
        if searching && modules.is_empty() {
            return None;
        }
        let open = self.panels[p].open || searching;
        let body: f32 = modules
            .iter()
            .map(|&i| ROW + if self.expanded.contains(&i) { self.settings_rows(r, i, measure).iter().map(Row::height).sum() } else { 0.0 })
            .sum();
        let cap = self.panels[p].limit.map_or(max_body, |l| l.min(max_body));
        Some(HEADER + if open { body.min(cap) } else { 0.0 })
    }

    /// Panels the player hasn't placed, each in the leftmost column with room for it (under
    /// what is already there, around the panels the player placed); with room nowhere, where it
    /// overflows least.
    fn flow(&mut self, r: &Registry, screen: [f32; 2], max_body: f32, searching: bool, measure: &dyn Fn(&str) -> f32) {
        // Too many panels for the screen at full height: their bodies are shortened (they
        // scroll), a row at a time, until each one fits beside the others.
        let mut cap = max_body;
        loop {
            if self.flow_at(r, screen, max_body, cap, searching, measure) || cap <= ROW * 3.0 {
                return;
            }
            cap = (cap - ROW).max(ROW * 3.0);
        }
    }

    /// `flow` with unplaced bodies at most `cap` high; whether every panel fit.
    fn flow_at(&mut self, r: &Registry, screen: [f32; 2], max_body: f32, cap: f32, searching: bool, measure: &dyn Fn(&str) -> f32) -> bool {
        let mut taken: Vec<[f32; 4]> = (0..self.panels.len())
            .filter(|&p| self.panels[p].placed)
            .filter_map(|p| self.panel_height(r, p, max_body, searching, measure).map(|h| [self.panels[p].x, self.panels[p].y, W, h]))
            .collect();
        let overlaps = |a: [f32; 4], b: &[f32; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
        let columns = (((screen[0] - GAP) / (W + GAP)).floor() as usize).max(1);
        let bottom = screen[1] - FOOT;
        let mut all = true;
        for p in 0..self.panels.len() {
            if self.panels[p].placed {
                continue;
            }
            self.panels[p].limit = (cap < max_body).then_some(cap);
            let Some(h) = self.panel_height(r, p, max_body, searching, measure) else { continue };
            let mut best: Option<[f32; 2]> = None;
            let mut fits = false;
            for c in 0..columns {
                let x = GAP + c as f32 * (W + GAP);
                let mut y = TOP;
                while let Some(t) = taken.iter().find(|t| overlaps([x, y, W, h], t)) {
                    y = t[1] + t[3] + GAP;
                }
                if y + h <= bottom {
                    best = Some([x, y]);
                    fits = true;
                    break;
                }
                if best.is_none_or(|b| y < b[1]) {
                    best = Some([x, y]);
                }
            }
            all &= fits;
            let [x, y] = best.unwrap_or([GAP, TOP]);
            self.panels[p].x = x;
            self.panels[p].y = y;
            taken.push([x, y, W, h]);
        }
        all
    }

    fn cut(&self, r: [f32; 4], clip: [f32; 4]) -> [f32; 4] {
        let y0 = r[1].max(clip[1]);
        let y1 = (r[1] + r[3]).min(clip[1] + clip[3]);
        [r[0], y0, r[2], (y1 - y0).max(0.0)]
    }

    /// The rows under an unfolded module.
    fn settings_rows(&self, r: &Registry, i: usize, measure: &dyn Fn(&str) -> f32) -> Vec<Row> {
        let info = r.info(i);
        let mut rows = Vec::new();
        let mut group = "";
        for (j, s) in info.settings.iter().enumerate() {
            if !r.visible(i, j) {
                continue;
            }
            if s.group != group {
                group = s.group;
                if !group.is_empty() {
                    rows.push(Row::Group(i, group));
                }
            }
            if !group.is_empty() && !self.groups.contains(&(i, group)) {
                continue;
            }
            match &s.kind {
                Kind::Int { .. } | Kind::Float { .. } => rows.push(Row::Slider(i, j)),
                Kind::Multi(_) => {
                    rows.push(Row::Label(i, j));
                    rows.push(Row::Chips(i, j, chip_lines(&chip_names(r, i, j), W - 10.0, measure)));
                }
                Kind::Color => {
                    rows.push(Row::Line(i, j));
                    if self.opened.contains(&(i, j)) {
                        for part in 1..=4 {
                            rows.push(Row::Hsva(i, j, part));
                        }
                    }
                }
                Kind::List => {
                    rows.push(Row::Line(i, j));
                    if self.opened.contains(&(i, j)) {
                        let names = chip_names(r, i, j);
                        if !names.is_empty() {
                            rows.push(Row::Chips(i, j, chip_lines(&names, W - 10.0, measure)));
                        }
                        rows.push(Row::Add(i, j));
                    }
                }
                _ => rows.push(Row::Line(i, j)),
            }
        }
        rows.push(Row::Bind(i));
        rows
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &self,
        r: &Registry,
        row: &Row,
        [x, y, w]: [f32; 3],
        mouse: [f32; 2],
        clip: [f32; 4],
        accent: Argb,
        measure: &dyn Fn(&str) -> f32,
        out: &mut Vec<Draw>,
        hits: &mut Vec<([f32; 4], Hit)>,
    ) {
        let h = row.height();
        let rect = [x - 6.0, y, w + 10.0, h];
        let shown = |hit| inside(clip, [x, y + h / 2.0]).then_some(hit);
        let mut hit = |rr: [f32; 4], what: Hit| {
            if let Some(what) = shown(what) {
                hits.push((self.cut(rr, clip), what));
            }
        };
        let ty = y + (h.min(SET) - TEXT_H) / 2.0;
        let text = |out: &mut Vec<Draw>, at: [f32; 2], s: String, c: Argb| out.push(Draw::Text { at, text: s, color: c });
        let hovered = inside(clip, mouse) && inside(rect, mouse);
        match *row {
            Row::Group(i, g) => {
                let open = self.groups.contains(&(i, g));
                text(out, [x, ty], elide(&format!("{} {g}", if open { "▾" } else { "▸" }), w, measure), DIM);
                hit(rect, Hit::Group(i, g));
            }
            Row::Label(i, j) => {
                text(out, [x, ty], elide(r.info(i).settings[j].name, w, measure), TEXT);
            }
            Row::Line(i, j) => {
                let s = &r.info(i).settings[j];
                let v = &r.state(i).values[j];
                let name_color = if hovered { TEXT } else { DIM };
                let room = (w - measure(s.name).min(w * 0.5) - 6.0).max(10.0);
                match (&s.kind, v) {
                    (Kind::Bool, Value::Bool(on)) => {
                        text(out, [x, ty], elide(s.name, w - 22.0, measure), name_color);
                        let tr = [x + w - 16.0, y + h / 2.0 - 3.5, 16.0, 7.0];
                        out.push(Draw::Rect { r: tr, radius: 3.5, color: if *on { accent } else { TRACK } });
                        let kx = if *on { tr[0] + 10.0 } else { tr[0] + 1.0 };
                        out.push(Draw::Rect { r: [kx, tr[1] + 1.0, 5.0, 5.0], radius: 2.5, color: TEXT });
                    }
                    (Kind::Color, Value::Color(c)) => {
                        text(out, [x, ty], elide(s.name, w - 22.0, measure), name_color);
                        out.push(Draw::Rect { r: [x + w - 16.0, y + 2.5, 16.0, h - 5.0], radius: 2.0, color: argb(*c) });
                    }
                    (_, _) => {
                        let shown = match (&self.field, &s.kind, v) {
                            (Some(Field::Text { i: fi, j: fj, text: t }), ..) if (*fi, *fj) == (i, j) => format!("{t}_"),
                            (_, Kind::List, Value::List(items)) => format!("{} {}", items.len(), if self.opened.contains(&(i, j)) { "▾" } else { "▸" }),
                            _ => s.show(v),
                        };
                        let editing = matches!(&self.field, Some(Field::Text { i: fi, j: fj, .. }) if (*fi, *fj) == (i, j));
                        let vs = elide(&shown, room, measure);
                        let vw = measure(&vs);
                        text(out, [x, ty], elide(s.name, (w - vw - 6.0).max(10.0), measure), name_color);
                        if editing {
                            out.push(Draw::Rect { r: [x + w - vw - 3.0, y + 1.0, vw + 4.0, h - 2.0], radius: 2.0, color: FIELD_BG });
                        }
                        text(out, [x + w - vw, ty], vs, if editing { TEXT } else { accent });
                    }
                }
                hit(rect, Hit::Setting(i, j));
            }
            Row::Slider(i, j) => {
                let s = &r.info(i).settings[j];
                let v = &r.state(i).values[j];
                let vs = elide(&s.show(v), w * 0.5, measure);
                let vw = measure(&vs);
                text(out, [x, y + 2.0], elide(s.name, (w - vw - 6.0).max(10.0), measure), if hovered { TEXT } else { DIM });
                text(out, [x + w - vw, y + 2.0], vs, TEXT);
                let f = match (&s.kind, v) {
                    (Kind::Int { min, max, .. }, Value::Int(n)) => (*n - min) as f32 / (*max - min).max(1) as f32,
                    (Kind::Float { min, max, .. }, Value::Float(n)) => ((n - min) / (max - min).max(f64::EPSILON)) as f32,
                    _ => 0.0,
                };
                self.slider_bar(out, [x, y + h - 4.0, w], f, accent);
                hit(rect, Hit::Slider { i, j, part: 0, x0: x, x1: x + w });
            }
            Row::Hsva(i, j, part) => {
                let Value::Color(c) = r.state(i).values[j] else { return };
                let hsva = hsv(c);
                let name = ["H", "S", "V", "A"][part as usize - 1];
                text(out, [x, ty], name.to_owned(), FAINT);
                let bar = [x + 10.0, y + h / 2.0 - 1.0, w - 10.0];
                // A strip of the colours this part runs through, under the knob.
                let steps = 12;
                for k in 0..steps {
                    let mut at = hsva;
                    at[part as usize - 1] = (k as f32 + 0.5) / steps as f32;
                    at[3] = if part == 4 { at[3] } else { 1.0 };
                    let seg = bar[2] / steps as f32;
                    out.push(Draw::Rect { r: [bar[0] + k as f32 * seg, bar[1] - 1.0, seg + 0.5, 4.0], radius: 0.0, color: argb(rgba(at)) });
                }
                let f = hsva[part as usize - 1];
                out.push(Draw::Rect { r: [bar[0] + f * bar[2] - 1.0, bar[1] - 2.5, 2.0, 7.0], radius: 1.0, color: TEXT });
                hit(rect, Hit::Slider { i, j, part, x0: bar[0], x1: bar[0] + bar[2] });
            }
            Row::Chips(i, j, _) => {
                let s = &r.info(i).settings[j];
                let names = chip_names(r, i, j);
                for (k, (label, [cx, cyy, cw])) in chip_places(&names, [x, y + 1.0, w], measure).into_iter().enumerate() {
                    let on = match (&s.kind, &r.state(i).values[j]) {
                        (Kind::Multi(_), Value::Multi(bits)) => bits >> k & 1 == 1,
                        _ => true,
                    };
                    let cr = [cx, cyy, cw, 11.0];
                    out.push(Draw::Rect { r: cr, radius: 2.0, color: if on { with_alpha(accent, 0.25) } else { TRACK } });
                    text(out, [cx + 4.0, cyy + 2.0], label, if on { TEXT } else { DIM });
                    hit(cr, Hit::Chip { i, j, k });
                }
            }
            Row::Add(i, j) => {
                let fr = [x, y + 1.0, w, h - 2.0];
                out.push(Draw::Rect { r: fr, radius: 2.0, color: FIELD_BG });
                let (t, c) = match &self.field {
                    Some(Field::Add { i: fi, j: fj, text }) if (*fi, *fj) == (i, j) => (format!("{text}_"), TEXT),
                    _ => ("+ add".to_owned(), FAINT),
                };
                text(out, [x + 3.0, ty], elide(&t, w - 6.0, measure), c);
                hit(fr, Hit::Add(i, j));
            }
            Row::Bind(i) => {
                text(out, [x, ty], "Bind".to_owned(), if hovered { TEXT } else { DIM });
                let shown = if self.field == Some(Field::Bind(i)) { "press a key…".to_owned() } else { r.state(i).bind.show() };
                let shown = elide(&shown, w - measure("Bind") - 6.0, measure);
                let vw = measure(&shown);
                text(out, [x + w - vw, ty], shown, accent);
                hit(rect, Hit::Bind(i));
            }
        }
    }

    fn slider_bar(&self, out: &mut Vec<Draw>, [x, y, w]: [f32; 3], f: f32, accent: Argb) {
        let f = f.clamp(0.0, 1.0);
        out.push(Draw::Rect { r: [x, y, w, 2.0], radius: 1.0, color: TRACK });
        out.push(Draw::Rect { r: [x, y, w * f, 2.0], radius: 1.0, color: accent });
        out.push(Draw::Rect { r: [x + w * f - 2.0, y - 1.5, 4.0, 5.0], radius: 2.0, color: TEXT });
    }

    fn hit_at(&self, p: [f32; 2]) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| inside(*r, p)).map(|(_, h)| *h)
    }

    // ---- input

    /// A mouse button went down (0 left, 1 right, 2 middle).
    pub fn press(&mut self, r: &mut Registry, p: [f32; 2], button: u8) -> Outcome {
        // A key being chosen takes a mouse button too (mouse4, mouse5...); left and right still click.
        if let Some(Field::Bind(i)) = self.field
            && button >= 2
        {
            r.set_bind(i, Bind { key: Some(format!("key.mouse.{}", button + 1)), mode: r.state(i).bind.mode });
            self.field = None;
            return USED;
        }
        let Some(mut hit) = self.hit_at(p) else {
            self.commit(r);
            return Outcome { used: true, close: false };
        };
        // The clicked panel to the front (it may lie over another after unfolding a module).
        if let Some(n) = self.panel_rects.iter().rposition(|rr| inside(*rr, p))
            && n + 1 < self.panels.len()
        {
            let panel = self.panels.remove(n);
            self.panels.push(panel);
            self.remap_anim(n);
            let last = self.panels.len() - 1;
            let rect = self.panel_rects.remove(n);
            self.panel_rects.push(rect);
            hit = match hit {
                Hit::Header(m) if m == n => Hit::Header(last),
                Hit::Fold(m) if m == n => Hit::Fold(last),
                Hit::Header(m) if m > n => Hit::Header(m - 1),
                Hit::Fold(m) if m > n => Hit::Fold(m - 1),
                other => other,
            };
        }
        if !matches!(hit, Hit::Add(..) | Hit::Setting(..)) {
            self.commit(r);
        }
        match (hit, button) {
            (Hit::Search, _) => {}
            (Hit::EditHud, 0) => self.editing = true,
            (Hit::Header(n), 0) => {
                let panel = &self.panels[n];
                self.drag = Some((n, p[0] - panel.x, p[1] - panel.y));
            }
            (Hit::Header(n), 1) | (Hit::Fold(n), _) => {
                self.panels[n].open = !self.panels[n].open;
                self.moved = true;
            }
            (Hit::Module(i), 0) => r.toggle(i),
            (Hit::Module(i), 1) => {
                if !self.expanded.remove(&i) {
                    self.expanded.insert(i);
                }
            }
            (Hit::Bind(i), 0) => self.field = Some(Field::Bind(i)),
            (Hit::Bind(i), 1) => {
                let mut b = r.state(i).bind.clone();
                b.mode = if b.mode == BindMode::Toggle { BindMode::Hold } else { BindMode::Toggle };
                r.set_bind(i, b);
            }
            (Hit::Group(i, g), _) => {
                if !self.groups.remove(&(i, g)) {
                    self.groups.insert((i, g));
                }
            }
            (Hit::Setting(i, j), _) => self.click_setting(r, i, j, button),
            (h @ Hit::Slider { .. }, 0) => {
                self.slide = Some(h);
                self.slide_to(r, h, p[0]);
            }
            (Hit::Chip { i, j, k }, b) => match (&r.info(i).settings[j].kind, r.state(i).values[j].clone()) {
                (Kind::Multi(_), Value::Multi(bits)) => {
                    let _ = r.set_value(i, j, Value::Multi(bits ^ (1 << k)));
                }
                // A list's entry goes on a right click (a left one could be a slip).
                (Kind::List, Value::List(mut items)) if b == 1 && k < items.len() => {
                    items.remove(k);
                    let _ = r.set_value(i, j, Value::List(items));
                }
                _ => {}
            },
            (Hit::Add(i, j), _) => {
                if !matches!(self.field, Some(Field::Add { i: fi, j: fj, .. }) if (fi, fj) == (i, j)) {
                    self.commit(r);
                    self.field = Some(Field::Add { i, j, text: String::new() });
                }
            }
            _ => {}
        }
        USED
    }

    fn remap_anim(&mut self, moved_from: usize) {
        // The panel that went to the end keeps its fold state; the others shift down one.
        let last = self.panels.len() - 1;
        let old: HashMap<Anim, f32> = std::mem::take(&mut self.anim);
        for (k, v) in old {
            let k = match k {
                Anim::Panel(n) if n == moved_from => Anim::Panel(last),
                Anim::Panel(n) if n > moved_from => Anim::Panel(n - 1),
                other => other,
            };
            self.anim.insert(k, v);
        }
    }

    fn click_setting(&mut self, r: &mut Registry, i: usize, j: usize, button: u8) {
        let kind = r.info(i).settings[j].kind.clone();
        let value = r.state(i).values[j].clone();
        match (kind, value) {
            (Kind::Bool, Value::Bool(b)) => {
                let _ = r.set_value(i, j, Value::Bool(!b));
            }
            (Kind::Choice(options), Value::Choice(n)) if !options.is_empty() => {
                let len = options.len();
                let next = if button == 1 { (n + len - 1) % len } else { (n + 1) % len };
                let _ = r.set_value(i, j, Value::Choice(next));
            }
            (Kind::Color | Kind::List, _) => {
                if !self.opened.remove(&(i, j)) {
                    self.opened.insert((i, j));
                }
            }
            (Kind::Text { .. }, Value::Text(t)) => {
                if !matches!(self.field, Some(Field::Text { i: fi, j: fj, .. }) if (fi, fj) == (i, j)) {
                    self.commit(r);
                    self.field = Some(Field::Text { i, j, text: t });
                }
            }
            _ => {}
        }
    }

    fn slide_to(&mut self, r: &mut Registry, hit: Hit, mx: f32) {
        let Hit::Slider { i, j, part, x0, x1 } = hit else { return };
        let f = ((mx - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0);
        let value = match (&r.info(i).settings[j].kind, &r.state(i).values[j]) {
            (Kind::Int { min, max, step, .. }, _) => {
                let raw = *min as f64 + f as f64 * (*max - *min) as f64;
                let step = (*step).max(1) as f64;
                Value::Int(((raw / step).round() * step).clamp(*min as f64, *max as f64) as i64)
            }
            (Kind::Float { min, max, step, .. }, _) => {
                let raw = min + f as f64 * (max - min);
                let v = if *step > 0.0 { (raw / step).round() * step } else { raw };
                Value::Float((v.clamp(*min, *max) * 1e6).round() / 1e6)
            }
            (Kind::Color, Value::Color(c)) if part >= 1 => {
                let mut hsva = hsv(*c);
                hsva[part as usize - 1] = f;
                Value::Color(rgba(hsva))
            }
            _ => return,
        };
        let _ = r.set_value(i, j, value);
    }

    /// The mouse moved with a button down.
    pub fn drag(&mut self, r: &mut Registry, p: [f32; 2]) -> Outcome {
        if let Some((n, dx, dy)) = self.drag {
            if let Some(panel) = self.panels.get_mut(n) {
                panel.x = p[0] - dx;
                panel.y = p[1] - dy;
                panel.placed = true;
                panel.limit = None;
                self.moved = true;
            }
            return USED;
        }
        if let Some(hit) = self.slide {
            self.slide_to(r, hit, p[0]);
            return USED;
        }
        Outcome::default()
    }

    pub fn release(&mut self) -> Outcome {
        let used = self.drag.take().is_some() | self.slide.take().is_some();
        Outcome { used, close: false }
    }

    /// The wheel over the menu: panels scroll, sliders step.
    pub fn scroll(&mut self, r: &mut Registry, p: [f32; 2], delta: f32) -> Outcome {
        match self.hit_at(p) {
            Some(Hit::Slider { i, j, part: 0, .. }) => {
                let value = match (&r.info(i).settings[j].kind, &r.state(i).values[j]) {
                    (Kind::Int { min, max, step, .. }, Value::Int(n)) => Value::Int((n + step.max(&1) * delta.signum() as i64).clamp(*min, *max)),
                    (Kind::Float { min, max, step, .. }, Value::Float(n)) => {
                        let s = if *step > 0.0 { *step } else { (max - min) / 100.0 };
                        Value::Float(((n + s * delta.signum() as f64).clamp(*min, *max) * 1e6).round() / 1e6)
                    }
                    _ => return USED,
                };
                let _ = r.set_value(i, j, value);
            }
            _ => {
                let panel = self.panel_rects.iter().rposition(|rr| inside(*rr, p));
                if let Some(pn) = panel.and_then(|n| self.panels.get_mut(n)) {
                    pn.scroll = (pn.scroll - delta * 18.0).max(0.0);
                }
            }
        }
        USED
    }

    /// A key went down (the game's name for it). Esc closes the menu unless something takes it.
    pub fn key(&mut self, r: &mut Registry, key: &str) -> Outcome {
        match &mut self.field {
            Some(Field::Bind(i)) => {
                let i = *i;
                let new = match key {
                    ESCAPE | DELETE | BACKSPACE => None,
                    k => Some(k.to_owned()),
                };
                r.set_bind(i, Bind { key: new, mode: r.state(i).bind.mode });
                self.field = None;
                return USED;
            }
            Some(Field::Text { text, .. } | Field::Add { text, .. }) => {
                match key {
                    ENTER => self.commit(r),
                    ESCAPE => self.field = None,
                    BACKSPACE => {
                        text.pop();
                    }
                    _ => {}
                }
                return USED;
            }
            None => {}
        }
        // The key that opened the menu closes it.
        if let Some(c) = r.index(crate::modules::click_gui::ID)
            && r.state(c).bind.key.as_deref() == Some(key)
        {
            self.close_asked = true;
            return USED;
        }
        match key {
            ESCAPE if !self.search.is_empty() => self.search.clear(),
            ESCAPE => return Outcome { used: true, close: true },
            BACKSPACE => {
                self.search.pop();
            }
            _ => return Outcome::default(),
        }
        USED
    }

    /// A character typed: into the open field, else the search.
    pub fn char(&mut self, c: char) -> Outcome {
        if c.is_control() {
            return Outcome::default();
        }
        match &mut self.field {
            Some(Field::Text { text, .. } | Field::Add { text, .. }) => text.push(c),
            Some(Field::Bind(_)) => {}
            None => {
                if self.search.chars().count() < 32 {
                    self.search.push(c);
                }
            }
        }
        USED
    }

    /// The open text field, written into its setting.
    fn commit(&mut self, r: &mut Registry) {
        match self.field.take() {
            Some(Field::Text { i, j, text }) => {
                let _ = r.set_value(i, j, Value::Text(text));
            }
            Some(Field::Add { i, j, text }) => {
                let id = r.info(i).settings[j].id;
                let entries: Vec<&str> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                if !entries.is_empty() {
                    let _ = r.set_text(i, id, &format!("+{}", entries.join(",")));
                }
            }
            other => self.field = other.filter(|f| matches!(f, Field::Bind(_))),
        }
    }
}

/// One line under an unfolded module.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Group(usize, &'static str),
    Label(usize, usize),
    Line(usize, usize),
    Slider(usize, usize),
    /// A colour's H, S, V or A (1..=4).
    Hsva(usize, usize, u8),
    /// Chips of a Multi's options or a List's entries; how many.
    Chips(usize, usize, usize),
    Add(usize, usize),
    Bind(usize),
}

impl Row {
    fn height(&self) -> f32 {
        match *self {
            Row::Slider(..) => SLIDE,
            Row::Chips(_, _, lines) => 12.0 * lines.max(1) as f32 + 2.0,
            _ => SET,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    fn gui_and_registry() -> (ClickGui, Registry) {
        (ClickGui::new(), Registry::new(crate::modules::all()))
    }

    fn frame(g: &mut ClickGui, r: &Registry, now: u64) -> Vec<Draw> {
        g.frame(r, [960.0, 540.0], [0.0, 0.0], 0x9aa8ffff, now, &measure)
    }

    /// Where the frame put a hit like `want`.
    fn spot(g: &ClickGui, want: impl Fn(&Hit) -> bool) -> [f32; 2] {
        let (r, _) = g.hits.iter().find(|(_, h)| want(h)).expect("hit drawn");
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn toggles_unfolds_and_edits() {
        let (mut g, mut r) = gui_and_registry();
        frame(&mut g, &r, 0);
        // One drawn in this frame (a long panel shortens its body to fit the screen).
        let (i, _) = r.infos().find(|(i, info)| info.settings.iter().any(|s| s.kind == Kind::Bool) && g.hits.iter().any(|(_, h)| *h == Hit::Module(*i))).unwrap();
        let was = r.state(i).on;
        let at = spot(&g, |h| *h == Hit::Module(i));
        g.press(&mut r, at, 0);
        assert_ne!(r.state(i).on, was, "left click toggles");
        g.press(&mut r, at, 1);
        for now in [1000, 1100, 1200] {
            frame(&mut g, &r, now);
        }
        // A long panel may put the settings below its fold: scroll the panel itself to them
        // (a scroll over the rows could land on a slider and change it instead).
        let panel = g.panel_rects.iter().rposition(|rr| inside(*rr, at)).expect("the module's panel");
        let switch = |g: &ClickGui| {
            g.hits.iter().find_map(|(_, h)| match *h {
                Hit::Setting(a, j) if a == i && r.info(i).settings[j].kind == Kind::Bool => Some(j),
                _ => None,
            })
        };
        for now in 1200..1400 {
            if switch(&g).is_some() {
                break;
            }
            g.panels[panel].scroll += 18.0;
            frame(&mut g, &r, now * 10);
        }
        let j = switch(&g).expect("a switch of the module in view");
        let before = r.state(i).values[j].clone();
        let at = spot(&g, |h| *h == Hit::Setting(i, j));
        g.press(&mut r, at, 0);
        assert_ne!(r.state(i).values[j], before, "a switch flips");
        // A long module's bind row may sit below the panel's fold: scroll down to it too.
        for now in 1400..1600 {
            if g.hits.iter().any(|(_, h)| *h == Hit::Bind(i)) {
                break;
            }
            g.panels[panel].scroll += 18.0;
            frame(&mut g, &r, now * 10);
        }
        let bind = spot(&g, |h| *h == Hit::Bind(i));
        g.press(&mut r, bind, 0);
        assert!(g.capturing());
        g.key(&mut r, "key.keyboard.g");
        assert_eq!(r.state(i).bind.key.as_deref(), Some("key.keyboard.g"));
        g.press(&mut r, bind, 0);
        g.key(&mut r, ESCAPE);
        assert_eq!(r.state(i).bind.key, None, "Esc clears the bind, not closes");
    }

    #[test]
    fn sliders_search_and_escape() {
        let (mut g, mut r) = gui_and_registry();
        let (i, j) = r
            .infos()
            .find_map(|(i, info)| info.settings.iter().position(|s| matches!(s.kind, Kind::Float { .. }) && s.group.is_empty()).map(|j| (i, j)))
            .unwrap();
        g.expanded.insert(i);
        frame(&mut g, &r, 0);
        let Kind::Float { max, .. } = r.info(i).settings[j].kind else { unreachable!() };
        let (rect, hit) = *g.hits.iter().find(|(_, h)| matches!(h, Hit::Slider { i: a, j: b, .. } if (*a, *b) == (i, j))).unwrap();
        g.press(&mut r, [rect[0] + rect[2] - 1.0, rect[1] + 2.0], 0);
        g.drag(&mut r, [rect[0] + rect[2] + 50.0, rect[1] + 2.0]);
        assert_eq!(r.state(i).values[j], Value::Float(max), "dragged past the end: the most");
        assert!(g.release().used);
        let _ = hit;

        g.char('z');
        g.char('z');
        g.char('q');
        frame(&mut g, &r, 100);
        assert!(!g.hits.iter().any(|(_, h)| matches!(h, Hit::Module(_))), "nothing matches zzq");
        assert_eq!(g.key(&mut r, ESCAPE), USED, "Esc clears the search first");
        assert_eq!(g.key(&mut r, "key.keyboard.right.shift"), USED);
        assert!(g.close_asked, "the menu's bind closes it");
        assert_eq!(g.key(&mut r, ESCAPE), Outcome { used: true, close: true });
    }

    #[test]
    fn panels_drag_fold_and_save() {
        let (mut g, mut r) = gui_and_registry();
        frame(&mut g, &r, 0);
        let first = g.panels[0].category;
        let x0 = g.panels[0].x;
        let at = spot(&g, |h| *h == Hit::Header(0));
        g.press(&mut r, at, 0);
        g.drag(&mut r, [at[0] + 100.0, at[1] + 50.0]);
        g.release();
        let moved = g.panels.iter().find(|p| p.category == first).unwrap().clone();
        assert_eq!(g.panels.last().unwrap().category, first, "a dragged panel comes to the front");
        assert!((moved.x - (x0 + 100.0)).abs() < 0.01 && moved.placed);
        frame(&mut g, &r, 100);
        g.press(&mut r, [moved.x + 5.0, moved.y + 5.0], 1);
        let text = g.save();
        let mut h = ClickGui::new();
        h.load(&text);
        let p = h.panels.iter().find(|p| p.category == first).unwrap();
        assert!(!p.open && p.placed && (p.y - (TOP + 50.0)).abs() < 0.01);
    }

    #[test]
    fn laid_out_around_a_placed_panel() {
        let (mut g, r) = gui_and_registry();
        g.load("panel Combat 8 142 1\n");
        // A 1280x720 window at GUI scale 3: room for three columns only.
        g.frame(&r, [427.0, 240.0], [0.0, 0.0], 0x9aa8ffff, 0, &measure);
        let max_body = 240.0 - TOP - HEADER - FOOT;
        let rect = |p: &Panel| [p.x, p.y, W, g.panel_height(&r, g.panels.iter().position(|q| q == p).unwrap(), max_body, false, &measure).unwrap()];
        let rects: Vec<[f32; 4]> = g.panels.iter().map(rect).collect();
        for (a, ra) in rects.iter().enumerate() {
            for rb in &rects[a + 1..] {
                let apart = ra[0] + ra[2] <= rb[0] || rb[0] + rb[2] <= ra[0] || ra[1] + ra[3] <= rb[1] || rb[1] + rb[3] <= ra[1];
                assert!(apart, "{ra:?} and {rb:?} overlap");
            }
        }
    }

    #[test]
    fn colours_round_trip() {
        for c in [0xff3b3bff_u32, 0x40c8ffff, 0x7f7f7f80, 0x00000000] {
            assert_eq!(rgba(hsv(c)), c);
        }
        assert_eq!(elide("abcdefghij", 30.0, &measure), "abcd…");
        assert_eq!(wrap("one two three", 50.0, &measure), vec!["one two", "three"]);
    }
}
