//! The module menu, free of game types, drawn on the kit in design pixels: a panel per category
//! (modules in rows, their settings unfolding under them), three tools (logo, search, profile and
//! HUD buttons) that move like panels, and a window for list settings. `frame` lays it out and
//! returns what to draw; the input methods act on the registry with what the last frame put where.
//!
//! An enabled module's text turns accent (its row keeps its colour); left click toggles, right
//! click or the chevron unfolds. Panels and tools snap to each other and the screen's edges while
//! dragged (Shift moves freely); their places are kept relative to the nearest edge.
//!
//! Parts lie in layers: the one pressed comes to the front. One that lies over another is filled in, so
//! the two do not show through each other, and takes the pointer from what it covers. A panel's list
//! ends above a tool that stands under its head, as it does at the screen's edge.

mod places;
mod rows;
#[cfg(test)]
mod tests;
mod window;

use crate::lang::tr;
use crate::snap::Snap;
use crate::{
    bind::{Bind, BindMode},
    kit::{
        self, Align, Ctx, DIM, Edit, FAINT, Field, HOVER, INK, Look, POP, Rect, S3, SOFT, Scroll, bold, ease, fade,
        medium,
    },
    matching,
    module::Category,
    registry::Registry,
    setting::{Kind, Value},
};
use places::Place;
use rows::{BIND, Row};
use std::collections::{HashMap, HashSet};
use window::Window;

pub use crate::kit::{Argb, Draw};

/// What the game does after an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The input was the menu's (cancel the screen's own handling).
    pub used: bool,
    /// Close the menu.
    pub close: bool,
}

const USED: Outcome = Outcome { used: true, close: false };

// Sizes, design pixels.
pub(crate) const W: f32 = 222.0;
const HEADER: f32 = 36.0;
const ROW: f32 = 24.0;
/// Under a panel's last row.
const PAD: f32 = 5.0;
/// Panels start under the tools.
const TOP: f32 = 84.0;
/// Kept free under the panels.
const FOOT: f32 = 20.0;
const ANIM_MS: f32 = 140.0;
/// How fast a panel's list shortens to a tool in its way, or grows back (the time constant).
const SQUEEZE_MS: f32 = 70.0;
/// How long the menu takes to come, and from how far under its place.
const APPEAR_MS: f32 = 200.0;
const RISE: f32 = 12.0;
/// A press that moves less than this is a click.
const CLICK: f32 = 4.0;
const TIP_AFTER_MS: u64 = 450;
const LOGO_W: f32 = 150.0;
const SEARCH_W: f32 = 330.0;
/// The most characters the menu's search takes.
const SEARCH_MAX: usize = 40;
const MARK: &str = "# mors-gui 2";

type Ui<'a> = kit::Ui<'a, Hit>;

/// Something that moves: a panel (by its category's place in `Category::ALL`) or a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Panel(usize),
    Logo,
    Search,
    Group,
}

impl Part {
    fn tool(self) -> Option<usize> {
        match self {
            Part::Logo => Some(0),
            Part::Search => Some(1),
            Part::Group => Some(2),
            Part::Panel(_) => None,
        }
    }
}

/// What a panel is laid out against.
#[derive(Clone, Copy)]
struct PanelCtx<'a> {
    screen: [f32; 2],
    slots: &'a places::Slots,
    /// The panel's place among those shown, for `slots`.
    n: usize,
    searching: bool,
    /// The tools' rects: logo, search, buttons.
    tools: &'a [Rect; 3],
}

/// What a frame put where, for the clicks after it.
#[derive(Clone, Debug, PartialEq)]
enum Hit {
    /// A plate that moves when dragged.
    Drag(Part),
    /// A panel's body: nothing, but it covers what lies under it.
    Plate,
    Search,
    EditHud,
    ResetLayout,
    Profile,
    Pick(usize),
    Fold(usize),
    Module(usize),
    Chevron(usize),
    Bind(usize),
    Group(usize, &'static str),
    Setting(usize, usize),
    Reset(usize, usize),
    /// A slider over `[x0, x1]`; `part` 0 for the value, 1..=4 for a colour's H, S, V, A.
    Slider {
        i: usize,
        j: usize,
        part: u8,
        x0: f32,
        x1: f32,
    },
    Chip {
        i: usize,
        j: usize,
        k: usize,
    },
    Option {
        i: usize,
        j: usize,
        k: usize,
    },
    Swatch {
        i: usize,
        j: usize,
        rgba: u32,
    },
    Win(window::Hit),
    /// The dark behind a window.
    Shade,
}

/// A field being typed into (the search is always the fallback).
#[derive(Clone, Debug, PartialEq)]
enum Typing {
    Text {
        i: usize,
        j: usize,
        field: Field,
    },
    /// The next key becomes the module's bind.
    Bind(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Popup {
    Choice { i: usize, j: usize, anchor: Rect },
    Profiles(Rect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Anim {
    Panel(usize),
    Module(usize),
    Switch(usize, usize),
    /// The plate under the module pointed at.
    Hover(usize),
    /// How far a part's plate is filled in, while it lies over another.
    Solid(Part),
}

/// A button went down on something that can be dragged: a click if it comes up near where it
/// went down, else the part moves.
#[derive(Clone, Debug)]
struct Press {
    part: Part,
    grab: [f32; 2],
    from: [f32; 2],
    then: Option<Hit>,
    moved: bool,
}

#[derive(Clone, Debug)]
pub struct Panel {
    pub category: Category,
    pub open: bool,
    place: Option<Place>,
    scroll: Scroll,
}

pub struct ClickGui {
    pub panels: Vec<Panel>,
    tools: [Option<Place>; 3],
    /// Back to front: the last is drawn over the rest and pointed at first. A press brings a part to the front.
    z: Vec<Part>,
    /// How much shorter each panel's list is than its room, for a tool in its way (eased), by panel.
    squeeze: HashMap<usize, f32>,
    /// The height a panel would have with no tool in its way, where a tool shortens it, by panel.
    reach: HashMap<usize, f32>,
    /// Modules whose settings are unfolded.
    expanded: HashSet<usize>,
    /// Setting groups unfolded, and colour pickers open.
    groups: HashSet<(usize, &'static str)>,
    opened: HashSet<(usize, usize)>,
    pub search: Field,
    typing: Option<Typing>,
    popup: Option<Popup>,
    window: Option<Window>,
    press: Option<Press>,
    slide: Option<(Hit, f32)>,
    /// What a slider being dragged holds for a setting that is set on release, and whose.
    held_value: Option<(usize, usize, Value)>,
    hits: Vec<(Rect, Hit)>,
    /// Each part's rect in the last frame, and whether the screen's edge cut it.
    rects: Vec<(Part, Rect, bool)>,
    screen: [f32; 2],
    guides: [Option<f32>; 2],
    snap: Snap,
    anim: HashMap<Anim, f32>,
    dt: f32,
    last_ms: Option<u64>,
    /// The menu is coming: from when, once a frame has told the time.
    appear: Option<Option<u64>>,
    /// The module pointed at and since when, for its description.
    hover: Option<(usize, u64)>,
    /// Where the settings' rows start across (set while a panel is drawn).
    row_x: f32,
    /// Places or folds changed since the last save.
    pub moved: bool,
    /// The menu's own bind was pressed again: the game closes it.
    pub close_asked: bool,
    /// The screen shows the HUD editor instead of the panels.
    pub editing: bool,
    /// Shift is held (the game sets it): free moves, fine sliders.
    pub shift: bool,
    /// A key was just chosen as a bind: the character that key types is not for the search.
    swallow_char: bool,
    /// Ids the game knows, to choose from in lists of blocks, items, mobs and sounds.
    pub known_blocks: Vec<String>,
    pub known_items: Vec<String>,
    pub known_mobs: Vec<String>,
    pub known_sounds: Vec<String>,
    /// The profiles there are and the one in use (the game fills them).
    pub profiles: Vec<String>,
    pub profile: String,
    /// A profile the player picked: the game loads it and clears this.
    pub profile_asked: Option<String>,
    /// An action setting the player clicked: `(module_id, setting_id)`, handled by the game.
    pub action_asked: Option<(&'static str, &'static str)>,
}

impl Default for ClickGui {
    fn default() -> Self {
        ClickGui::new()
    }
}

/// The wide plate's home when the player has not moved it: top left, centre, top right.
fn home(part: Part, size: [f32; 2], screen: [f32; 2]) -> Rect {
    let x = match part {
        Part::Search => (screen[0] - size[0]) / 2.0,
        Part::Group => screen[0] - size[0] - places::GAP,
        _ => places::GAP,
    };
    [x.round(), places::GAP, size[0], size[1]]
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    [x, y, ((a[0] + a[2]).min(b[0] + b[2]) - x).max(0.0), ((a[1] + a[3]).min(b[1] + b[3]) - y).max(0.0)]
}

fn category_icon(c: Category) -> &'static str {
    match c {
        Category::Combat => "swords",
        Category::Movement => "footprints",
        Category::Player => "user",
        Category::Render => "eye",
        Category::World => "globe",
        Category::Server => "server",
        Category::Client => "settings",
    }
}

impl ClickGui {
    pub fn new() -> ClickGui {
        ClickGui {
            panels: Category::ALL
                .iter()
                .map(|&category| Panel { category, open: true, place: None, scroll: Scroll::default() })
                .collect(),
            tools: [None; 3],
            z: [Part::Logo, Part::Search, Part::Group]
                .into_iter()
                .chain((0..Category::ALL.len()).map(Part::Panel))
                .collect(),
            squeeze: HashMap::new(),
            reach: HashMap::new(),
            expanded: HashSet::new(),
            groups: HashSet::new(),
            opened: HashSet::new(),
            search: Field::default(),
            typing: None,
            popup: None,
            window: None,
            press: None,
            slide: None,
            held_value: None,
            hits: Vec::new(),
            rects: Vec::new(),
            screen: [1920.0, 1080.0],
            guides: [None; 2],
            snap: Snap::default(),
            anim: HashMap::new(),
            dt: 0.0,
            last_ms: None,
            appear: None,
            hover: None,
            row_x: 0.0,
            moved: false,
            close_asked: false,
            editing: false,
            shift: false,
            swallow_char: false,
            known_blocks: Vec::new(),
            known_items: Vec::new(),
            known_mobs: Vec::new(),
            known_sounds: Vec::new(),
            profiles: Vec::new(),
            profile: String::new(),
            profile_asked: None,
            action_asked: None,
        }
    }

    /// Fresh on opening: no field, drag, popup or search left from last time.
    pub fn opened_now(&mut self) {
        self.typing = None;
        self.popup = None;
        self.window = None;
        self.press = None;
        self.slide = None;
        self.held_value = None;
        self.search = Field::default();
        self.guides = [None; 2];
        self.hover = None;
        self.last_ms = None;
        self.appear = Some(None);
        self.close_asked = false;
        self.editing = false;
        self.profile_asked = None;
        self.action_asked = None;
    }

    /// A key is being chosen or text typed: the game's binds must not act on it.
    pub fn capturing(&self) -> bool {
        self.typing.is_some() || self.window.is_some()
    }

    // ---- places, saved apart from profiles

    pub fn save(&self) -> String {
        let mut out = format!("{MARK}\n");
        for p in &self.panels {
            let place = p.place.map(|pl| format!(" {}", pl.show())).unwrap_or_default();
            out.push_str(&format!("panel {} {}{place}\n", p.category.name(), if p.open { "open" } else { "shut" }));
        }
        for (name, place) in ["logo", "search", "group"].iter().zip(&self.tools) {
            if let Some(pl) = place {
                out.push_str(&format!("tool {name} {}\n", pl.show()));
            }
        }
        out
    }

    /// Reads what `save` wrote. The first version's places were in other units: they are dropped.
    pub fn load(&mut self, text: &str) {
        if text.lines().next().map(str::trim) != Some(MARK) {
            return;
        }
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.as_slice() {
                ["panel", name, state, rest @ ..] => {
                    if let Some(p) = self.panels.iter_mut().find(|p| p.category.name() == *name) {
                        p.open = *state != "shut";
                        p.place = Place::parse(rest);
                    }
                }
                ["tool", name, rest @ ..] => {
                    if let Some(n) = ["logo", "search", "group"].iter().position(|t| t == name) {
                        self.tools[n] = Place::parse(rest);
                    }
                }
                _ => {}
            }
        }
    }

    /// Every place back to where it started (folds stay).
    fn reset_layout(&mut self) {
        self.tools = [None; 3];
        for p in &mut self.panels {
            p.place = None;
        }
        self.moved = true;
    }

    // ---- what is shown

    fn matches(&self, r: &Registry, i: usize) -> bool {
        let q = self.search.text.trim();
        if q.is_empty() {
            return true;
        }
        let info = r.info(i);
        // The English id, name and help are found whatever the language, and so is what is shown.
        let shown = |text: &str| matching::score(q, text).is_some() || matching::score(q, &tr(text)).is_some();
        let help = q.to_lowercase();
        shown(info.name)
            || matching::score(q, info.id).is_some()
            || info.help.to_lowercase().contains(&help)
            || tr(info.help).to_lowercase().contains(&help)
            || info.settings.iter().any(|s| shown(s.name))
    }

    fn modules_of(&self, r: &Registry, c: Category) -> Vec<usize> {
        let mut v: Vec<usize> = r
            .infos()
            .filter(|(i, info)| info.category == c && !r.state(*i).hidden && self.matches(r, *i))
            .map(|(i, _)| i)
            .collect();
        v.sort_by_cached_key(|&i| tr(r.info(i).name).to_lowercase());
        v
    }

    /// 0..1, eased, towards `target`; an entry at rest is forgotten. A fresh entry starts at the target.
    fn step(&mut self, key: Anim, target: bool) -> f32 {
        let d = self.dt / ANIM_MS;
        let t = self.anim.entry(key).or_insert(if target { 1.0 } else { 0.0 });
        *t = if target { (*t + d).min(1.0) } else { (*t - d).max(0.0) };
        let out = ease(*t);
        if !target && *t <= 0.0 && !matches!(key, Anim::Panel(_)) {
            self.anim.remove(&key);
        }
        out
    }

    fn rect_of(&self, part: Part) -> Option<Rect> {
        self.rects.iter().find(|(p, ..)| *p == part).map(|(_, r, _)| *r)
    }

    /// The part on top at `p`, as the last frame laid them.
    fn part_at(&self, p: [f32; 2]) -> Option<Part> {
        self.z.iter().rev().copied().find(|&q| self.rect_of(q).is_some_and(|r| kit::inside(r, p)))
    }

    fn raise(&mut self, part: Part) {
        if let Some(n) = self.z.iter().position(|&q| q == part) {
            let part = self.z.remove(n);
            self.z.push(part);
        }
    }

    /// Lays out and returns what to draw this frame.
    pub fn frame(&mut self, r: &Registry, cx: &Ctx<'_>) -> Vec<Draw> {
        let screen = cx.size;
        self.screen = screen;
        self.dt = self.last_ms.map_or(ANIM_MS, |l| cx.now_ms.saturating_sub(l) as f32).min(100.0);
        self.last_ms = Some(cx.now_ms);
        let accent = cx.accent | 0xFF00_0000;
        let mut ui: Ui<'_> = kit::Ui::new(cx);
        // A window or a menu over everything: nothing under it shows as pointed at.
        ui.block(self.popup.is_some() || self.window.is_some());
        let mut rects = Vec::new();
        let tip = self.parts_frame(&mut ui, r, accent, screen, &mut rects);
        self.rects = rects;
        for (a, g) in self.guides.iter().enumerate() {
            if let Some(line) = g {
                let at = if a == 0 { [line - 0.5, 0.0, 1.0, screen[1]] } else { [0.0, line - 0.5, screen[0], 1.0] };
                ui.rect(at, 0.0, fade(accent, 0.8));
            }
        }
        self.tip_frame(&mut ui, r, tip, cx.now_ms, screen);
        ui.block(false);
        match self.popup {
            Some(Popup::Choice { i, j, anchor }) => self.dropdown(&mut ui, r, i, j, anchor),
            Some(Popup::Profiles(by)) => {
                let rows: Vec<(&'static str, &str, bool)> = self
                    .profiles
                    .iter()
                    .map(|p| (if *p == self.profile { "check" } else { "" }, p.as_str(), false))
                    .collect();
                if rows.is_empty() {
                    self.popup = None;
                } else {
                    ui.menu(by, &rows, Hit::Pick);
                }
            }
            None => {}
        }
        self.window_frame(&mut ui, r);
        self.hits = ui.hits;
        let Some(since) = self.appear else { return ui.draws };
        let since = since.unwrap_or(cx.now_ms);
        let come = ease(cx.now_ms.saturating_sub(since) as f32 / APPEAR_MS);
        self.appear = (come < 1.0).then_some(Some(since));
        ui.draws.into_iter().map(|d| d.faded(come).moved([0.0, ((1.0 - come) * RISE).round()])).collect()
    }

    /// The tools' places and sizes.
    fn tool_rects(&self, ui: &Ui<'_>, screen: [f32; 2]) -> [Rect; 3] {
        let at = |part: Part, size: [f32; 2]| {
            let place =
                self.tools[part.tool().unwrap_or(0)].unwrap_or_else(|| Place::of(home(part, size, screen), screen));
            let [x, y] = place.at(size, screen);
            [x, y, size[0], size[1]]
        };
        let lh = (LOGO_W * crate::title::LOGO_RATIO).round();
        let buttons = self.group_buttons(ui);
        let total = buttons.iter().map(|(t, i, _)| ui.button_width(t, Some(i))).sum::<f32>() + 6.0 * 2.0 + 12.0;
        [at(Part::Logo, [LOGO_W, lh]), at(Part::Search, [SEARCH_W + 12.0, 48.0]), at(Part::Group, [total, 48.0])]
    }

    /// The profile, Edit HUD and Reset layout buttons: label, icon, and what a press on them is.
    fn group_buttons(&self, ui: &Ui<'_>) -> [(String, &'static str, Hit); 3] {
        let who = if self.profile.is_empty() {
            tr("Profile").into_owned()
        } else {
            kit::elide(&self.profile, 150.0, medium(15), ui.cx.width)
        };
        [
            (who, "sliders-horizontal", Hit::Profile),
            (tr("Edit HUD").into_owned(), "layout-dashboard", Hit::EditHud),
            (tr("Reset layout").into_owned(), "rotate-ccw", Hit::ResetLayout),
        ]
    }

    /// A part's plate: glass, filled in once it lies over a part drawn before it, so the two do not show through each
    /// other.
    fn plate(&mut self, ui: &mut Ui<'_>, part: Part, r: Rect, radius: f32, rects: &[(Part, Rect, bool)]) {
        let over = rects.iter().any(|(_, back, _)| places::overlap(*back, r));
        let solid = self.step(Anim::Solid(part), over);
        ui.glass_over(r, radius, solid);
    }

    /// Every part, back to front; the module pointed at, if any, with its row.
    fn parts_frame(
        &mut self,
        ui: &mut Ui<'_>,
        r: &Registry,
        accent: kit::Argb,
        screen: [f32; 2],
        rects: &mut Vec<(Part, Rect, bool)>,
    ) -> Option<(usize, Rect)> {
        let tools = self.tool_rects(ui, screen);
        let searching = !self.search.text.trim().is_empty();
        let shown: Vec<(usize, Vec<usize>)> = (0..self.panels.len())
            .filter_map(|p| {
                let mods = self.modules_of(r, self.panels[p].category);
                (!(searching && mods.is_empty())).then_some((p, mods))
            })
            .collect();
        let slots = places::slots(shown.len(), screen);
        self.reach.clear();
        let mut tip = None;
        let blocked = self.popup.is_some() || self.window.is_some();
        let order = self.z.clone();
        for (rank, part) in order.iter().enumerate() {
            // What lay over this part in the last frame takes the pointer from it.
            let covered =
                order[rank + 1..].iter().any(|&q| self.rect_of(q).is_some_and(|front| kit::inside(front, ui.cx.mouse)));
            ui.block(blocked || covered);
            match *part {
                Part::Logo => self.logo_frame(ui, tools[0], rects),
                Part::Search => self.search_frame(ui, tools[1], rects),
                Part::Group => self.group_frame(ui, tools[2], rects),
                Part::Panel(p) => {
                    if let Some(n) = shown.iter().position(|(q, _)| *q == p) {
                        let ctx = PanelCtx { screen, slots: &slots, n, searching, tools: &tools };
                        self.panel(ui, r, accent, p, &shown[n].1, &ctx, rects, &mut tip);
                    }
                }
            }
        }
        tip
    }

    /// The logo, no plate.
    fn logo_frame(&mut self, ui: &mut Ui<'_>, l: Rect, rects: &mut Vec<(Part, Rect, bool)>) {
        ui.draws.push(crate::title::picture(crate::title::LOGO, l, 0xFFFF_FFFF));
        ui.hit(l, Hit::Drag(Part::Logo));
        rects.push((Part::Logo, l, false));
    }

    fn search_frame(&mut self, ui: &mut Ui<'_>, s: Rect, rects: &mut Vec<(Part, Rect, bool)>) {
        self.plate(ui, Part::Search, s, 14.0, rects);
        ui.hit(s, Hit::Drag(Part::Search));
        self.search.focused = self.typing.is_none() && self.window.is_none();
        ui.field(
            [s[0] + 6.0, s[1] + 6.0, SEARCH_W, 36.0],
            Some("search"),
            &self.search,
            &tr("Search modules and settings"),
            Hit::Search,
        );
        rects.push((Part::Search, s, false));
    }

    /// Profile, Edit HUD, Reset layout.
    fn group_frame(&mut self, ui: &mut Ui<'_>, g: Rect, rects: &mut Vec<(Part, Rect, bool)>) {
        let buttons = self.group_buttons(ui);
        let widths: Vec<f32> = buttons.iter().map(|(t, i, _)| ui.button_width(t, Some(i))).collect();
        self.plate(ui, Part::Group, g, 14.0, rects);
        ui.hit(g, Hit::Drag(Part::Group));
        let mut x = g[0] + 6.0;
        for ((label, icon, hit), w) in buttons.into_iter().zip(widths) {
            let b = [x, g[1] + 6.0, w, 36.0];
            ui.button(b, &label, Some(icon), Look::Quiet, hit.clone());
            if hit == Hit::Profile
                && let Some(Popup::Profiles(by)) = &mut self.popup
            {
                *by = b;
            }
            x += w + 6.0;
        }
        rects.push((Part::Group, g, false));
    }

    /// How much shorter than its room a panel's list is, `target` being what the tools in its way ask: eased, so a
    /// tool dragged across does not make the panel jump.
    fn squeezed(&mut self, p: usize, target: f32) -> f32 {
        let now = self.squeeze.get(&p).copied().unwrap_or(0.0);
        let next = if (target - now).abs() < 0.5 {
            target
        } else {
            now + (target - now) * (1.0 - (-self.dt / SQUEEZE_MS).exp())
        };
        if next > 0.0 {
            self.squeeze.insert(p, next);
        } else {
            self.squeeze.remove(&p);
        }
        next
    }

    #[allow(clippy::too_many_arguments)]
    fn panel(
        &mut self,
        ui: &mut Ui<'_>,
        r: &Registry,
        accent: kit::Argb,
        p: usize,
        mods: &[usize],
        ctx: &PanelCtx<'_>,
        rects: &mut Vec<(Part, Rect, bool)>,
        tip: &mut Option<(usize, Rect)>,
    ) {
        let PanelCtx { screen, slots, n, searching, tools } = *ctx;
        let cat = self.panels[p].category;
        let open = self.panels[p].open || searching;
        let t = self.step(Anim::Panel(p), open);

        // What each module takes: its row, and its settings by how far they are unfolded.
        let mut body = 0.0;
        let mut prep: Vec<(f32, Vec<Row>)> = Vec::with_capacity(mods.len());
        for &i in mods {
            let live = self.expanded.contains(&i) || self.anim.contains_key(&Anim::Module(i));
            let e = if live { self.step(Anim::Module(i), self.expanded.contains(&i)) } else { 0.0 };
            let rows = if e > 0.0 { self.rows_of(r, i, ui.cx) } else { Vec::new() };
            body += ROW + if e > 0.0 { rows::block(&rows) * e } else { 0.0 };
            prep.push((e, rows));
        }
        let total = body + PAD;
        let least = HEADER + ROW * 3.0;
        let want = (HEADER + total).min((screen[1] - TOP - FOOT).max(least));
        let place = self.panels[p].place;
        // Only as much as must stay on the screen holds it from the bottom: a folded one goes
        // down to its head.
        let kept = if open { want.min(least) } else { HEADER };
        let [x, y] = match place {
            Some(pl) => pl.at([W, kept], screen),
            None => slots.at.get(n).copied().unwrap_or([places::GAP, TOP]),
        };
        let room = match (place, slots.high) {
            (None, Some(high)) => high,
            _ => screen[1] - y - FOOT,
        }
        .max(least);
        // A tool that stands under the head, in the panel's way, ends the list above it, as the screen's edge does.
        let before = tools
            .iter()
            .filter(|tool| tool[0] < x + W && tool[0] + tool[2] > x && tool[1] >= y + HEADER)
            .map(|tool| tool[1] - places::GAP - y)
            .fold(room, f32::min)
            .max(least);
        let cap = room - self.squeezed(p, room - before);
        let free_h = (HEADER + total).min(room);
        let full_h = (HEADER + total).min(cap);
        let h = HEADER + (full_h - HEADER) * t;
        if full_h + 0.5 < free_h {
            self.reach.insert(p, HEADER + (free_h - HEADER) * t);
        }
        let cut = y + full_h >= screen[1] - FOOT - 0.5;
        let panel = [x, y, W, h];

        // Header.
        self.plate(ui, Part::Panel(p), panel, 12.0, rects);
        rects.push((Part::Panel(p), panel, cut));
        ui.hit(panel, Hit::Plate);
        let head = [x, y, W, HEADER];
        ui.hit(head, Hit::Drag(Part::Panel(p)));
        ui.icon(category_icon(cat), [x + 11.0, y + 10.0], 16.0, accent);
        let name = tr(cat.name());
        let nw = ui.text([x + 36.0, y + (HEADER - bold(15).line()) / 2.0], &name, bold(15), INK);
        let on = mods.iter().filter(|&&i| r.state(i).on).count();
        ui.text(
            [x + 36.0 + nw + 8.0, y + (HEADER - medium(12).line()) / 2.0 + 1.0],
            &format!("{on}/{}", mods.len()),
            medium(12),
            DIM,
        );
        let fold = [x + W - 8.0 - 22.0, y + 7.0, 22.0, 22.0];
        if ui.hover(fold) {
            ui.rect(fold, 6.0, S3);
        }
        ui.icon_in(
            fold,
            if open { "chevron-down" } else { "chevron-right" },
            14.0,
            if ui.hover(fold) { INK } else { FAINT },
        );
        ui.hit(fold, Hit::Fold(p));

        let view = [x, y + HEADER, W, h - HEADER];
        if view[3] <= 0.5 {
            return;
        }
        let off = self.panels[p].scroll.lay(total, full_h - HEADER);
        ui.clip(view);
        self.row_x = x + 11.0;
        let (top, bottom) = (view[1], view[1] + view[3]);
        let mut cy = y + HEADER + off;
        for (k, &i) in mods.iter().enumerate() {
            if cy > bottom {
                break;
            }
            let (e, rows) = (&prep[k].0, &prep[k].1);
            let row = [x, cy, W, ROW];
            if cy + ROW > top {
                self.module_row(ui, r, accent, i, row, tip);
            }
            cy += ROW;
            if *e > 0.0 {
                let full = rows::block(rows);
                let shown = full * e;
                if cy + shown > top {
                    if *e < 1.0 {
                        ui.clip(intersect(view, [x, cy, W, shown]));
                    }
                    ui.rect([x + 4.0, cy, W - 8.0, full], 7.0, 0x4400_0000);
                    let mut sy = cy + rows::SET_TOP;
                    for row in rows {
                        if sy > bottom {
                            break;
                        }
                        if sy + row.height() > top {
                            self.draw_row(ui, r, *row, sy, accent);
                        }
                        sy += row.height();
                    }
                    if *e < 1.0 {
                        ui.clip(view);
                    }
                }
                cy += shown;
            }
        }
        ui.unclip();
        ui.scrollbar(view, &self.panels[p].scroll);
    }

    fn module_row(
        &mut self,
        ui: &mut Ui<'_>,
        r: &Registry,
        accent: kit::Argb,
        i: usize,
        row: Rect,
        tip: &mut Option<(usize, Rect)>,
    ) {
        let info = r.info(i);
        let state = r.state(i);
        let over = ui.hover(row) && self.press.is_none();
        let open = self.expanded.contains(&i);
        // A rounded plate inside the panel: faint under an enabled one, rising under the pointer.
        let plate = [row[0] + 4.0, row[1] + 1.0, row[2] - 8.0, row[3] - 2.0];
        if state.on {
            ui.rect(plate, 6.0, 0x08FF_FFFF);
        }
        if over {
            self.anim.entry(Anim::Hover(i)).or_insert(0.4);
            *tip = Some((i, row));
        }
        if self.anim.contains_key(&Anim::Hover(i)) {
            let lit = self.step(Anim::Hover(i), over);
            ui.rect(plate, 6.0, fade(HOVER, lit));
        }
        let chevron = [row[0] + W - 6.0 - 18.0, row[1] + 3.0, 18.0, 18.0];
        let bind = state.bind.key.as_deref().map(crate::bind::label);
        let bw = bind.as_deref().map_or(0.0, |b| ui.width(b, medium(12)));
        let name_w = W - 11.0 - 28.0 - if bw > 0.0 { bw + 8.0 } else { 0.0 };
        let ink = if state.on {
            accent
        } else if over {
            0xFFFF_FFFF
        } else {
            SOFT
        };
        ui.line([row[0] + 11.0, row[1], name_w, ROW], &tr(info.name), medium(14), ink, Align::Left);
        if let Some(b) = bind {
            ui.text([chevron[0] - 4.0 - bw, row[1] + (ROW - medium(12).line()) / 2.0], &b, medium(12), DIM);
        }
        ui.hit(row, Hit::Module(i));
        if over || open {
            let on_chevron = ui.hover(chevron);
            if on_chevron {
                ui.rect(chevron, 5.0, 0x24FF_FFFF);
            }
            ui.icon_in(
                chevron,
                if open { "chevron-down" } else { "chevron-right" },
                12.0,
                if on_chevron { 0xFFFF_FFFF } else { FAINT },
            );
            ui.hit(chevron, Hit::Chevron(i));
        }
    }

    /// The hovered module's description beside its panel, after a short wait.
    fn tip_frame(&mut self, ui: &mut Ui<'_>, r: &Registry, tip: Option<(usize, Rect)>, now: u64, screen: [f32; 2]) {
        let Some((i, row)) = tip else {
            self.hover = None;
            return;
        };
        if !matches!(self.hover, Some((h, _)) if h == i) {
            self.hover = Some((i, now));
        }
        let since = self.hover.map_or(now, |(_, s)| s);
        let help = tr(r.info(i).help);
        if now.saturating_sub(since) < TIP_AFTER_MS || help.is_empty() {
            return;
        }
        let font = medium(13);
        let lines = kit::wrap(&help, 250.0, font, ui.cx.width);
        let tw = lines.iter().map(|l| ui.width(l, font)).fold(0.0, f32::max) + 24.0;
        let step = font.line() + 2.0;
        let th = lines.len() as f32 * step + 16.0;
        let mut x = row[0] + W + 8.0;
        if x + tw > screen[0] - 8.0 {
            x = row[0] - 8.0 - tw;
        }
        let y = row[1].min(screen[1] - th - 8.0).max(8.0);
        ui.rect([x.max(8.0), y, tw, th], 10.0, POP);
        ui.rim([x.max(8.0), y, tw, th], 10.0);
        for (n, l) in lines.iter().enumerate() {
            ui.text([x.max(8.0) + 12.0, y + 8.0 + n as f32 * step], l, font, SOFT);
        }
    }

    // ---- input

    fn hit_at(&self, p: [f32; 2]) -> Option<Hit> {
        kit::at(&self.hits, p).map(|(_, h)| h)
    }

    /// A mouse button went down (0 left, 1 right, 2 middle).
    pub fn press(&mut self, r: &mut Registry, p: [f32; 2], button: u8) -> Outcome {
        // A key being chosen takes a mouse button too (mouse4, mouse5...); left and right still click.
        if let Some(Typing::Bind(i)) = self.typing
            && button >= 2
        {
            r.set_bind(i, Bind { key: Some(format!("key.mouse.{}", button + 1)), mode: r.state(i).bind.mode });
            self.typing = None;
            return USED;
        }
        let hit = self.hit_at(p);
        // A menu or dropdown: a click on its entry picks, any other click only closes it.
        if let Some(popup) = self.popup.take() {
            match (popup, hit) {
                (Popup::Choice { .. }, Some(Hit::Option { i, j, k })) if button == 0 => {
                    let _ = r.set_value(i, j, Value::Choice(k));
                }
                (Popup::Profiles(_), Some(Hit::Pick(k))) if button == 0 => {
                    self.profile_asked = self.profiles.get(k).cloned()
                }
                _ => {}
            }
            return USED;
        }
        if self.window.is_some() {
            return self.press_window(r, hit, button);
        }
        // What is pressed comes to the front: a part half under another is made out by grabbing it.
        if button < 2
            && let Some(part) = self.part_at(p)
        {
            self.raise(part);
        }
        if !matches!((&hit, &self.typing), (Some(Hit::Setting(i, j)), Some(Typing::Text { i: ti, j: tj, .. })) if (i, j) == (ti, tj))
        {
            self.commit(r);
        }
        let Some(hit) = hit else { return USED };
        let drag_part = match &hit {
            Hit::Drag(part) => Some(*part),
            Hit::Search => Some(Part::Search),
            Hit::EditHud | Hit::ResetLayout | Hit::Profile => Some(Part::Group),
            _ => None,
        };
        if let Some(part) = drag_part {
            if button == 1
                && let Hit::Drag(Part::Panel(n)) = hit
            {
                self.fold(n);
            } else if button == 0 {
                let origin = self.rect_of(part).map_or([0.0, 0.0], |rr| [rr[0], rr[1]]);
                let then = (!matches!(hit, Hit::Drag(_))).then(|| hit.clone());
                self.press =
                    Some(Press { part, grab: [p[0] - origin[0], p[1] - origin[1]], from: p, then, moved: false });
            }
            return USED;
        }
        match (hit, button) {
            (Hit::Fold(n), _) => self.fold(n),
            (Hit::Module(i), 0) => r.toggle(i),
            (Hit::Module(i), 1) | (Hit::Chevron(i), 0 | 1) => {
                if !self.expanded.remove(&i) {
                    self.expanded.insert(i);
                    self.anim.entry(Anim::Module(i)).or_insert(0.0);
                }
            }
            (Hit::Bind(i), 0) => self.typing = Some(Typing::Bind(i)),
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
            (Hit::Setting(i, j), 0) => self.click_setting(r, i, j),
            (Hit::Reset(i, j), 0) => {
                if j == BIND {
                    r.set_bind(i, rows::default_bind(r.info(i)));
                } else {
                    let default = r.info(i).settings[j].default.clone();
                    let _ = r.set_value(i, j, default);
                }
            }
            (h @ Hit::Slider { .. }, 0) => {
                self.slide = Some((h.clone(), p[0]));
                self.slide_to(r, &h, p[0]);
            }
            (Hit::Chip { i, j, k }, 0) => {
                if let Value::Multi(bits) = r.state(i).values[j] {
                    let _ = r.set_value(i, j, Value::Multi(bits ^ (1 << k)));
                }
            }
            (Hit::Swatch { i, j, rgba }, 0) => {
                let _ = r.set_value(i, j, Value::Color(rgba));
            }
            _ => {}
        }
        USED
    }

    fn fold(&mut self, n: usize) {
        if let Some(p) = self.panels.get_mut(n) {
            p.open = !p.open;
            self.moved = true;
        }
    }

    fn click_setting(&mut self, r: &mut Registry, i: usize, j: usize) {
        let kind = r.info(i).settings[j].kind.clone();
        let value = r.state(i).values[j].clone();
        match (kind, value) {
            (Kind::Bool, Value::Bool(b)) => {
                let _ = r.set_value(i, j, Value::Bool(!b));
            }
            (Kind::Choice(options), _) if !options.is_empty() => {
                self.popup = Some(Popup::Choice { i, j, anchor: [0.0; 4] });
            }
            (Kind::Color, _) => {
                if !self.opened.remove(&(i, j)) {
                    self.opened.insert((i, j));
                }
            }
            (Kind::List, _) => self.window = Some(Window::new(i, j)),
            (Kind::Action(_), _) => self.action_asked = Some((r.info(i).id, r.info(i).settings[j].id)),
            (Kind::Text { .. }, Value::Text(t)) => {
                let mut field = Field::new(&t);
                field.focused = true;
                field.select_all();
                self.typing = Some(Typing::Text { i, j, field });
            }
            _ => {}
        }
    }

    /// Moves a slider to the pointer's `x`; with Shift, by a tenth of what the pointer moved.
    fn slide_to(&mut self, r: &mut Registry, hit: &Hit, x: f32) {
        let Hit::Slider { i, j, part, x0, x1 } = *hit else { return };
        let span = (x1 - x0).max(1.0);
        let f = match (self.shift, &self.slide) {
            (true, Some((_, last))) => {
                let held = self.held_value.as_ref().filter(|(hi, hj, _)| (*hi, *hj) == (i, j)).map(|(.., v)| v);
                let now = match held {
                    Some(v) => rows::fraction_of(&r.info(i).settings[j].kind, v, part),
                    None => rows::fraction(r, i, j, part),
                };
                now + (x - last) * 0.1 / span
            }
            _ => (x - x0) / span,
        };
        if let Some(v) = rows::slid(r, i, j, part, f) {
            if r.info(i).settings[j].on_release {
                self.held_value = Some((i, j, v));
            } else {
                let _ = r.set_value(i, j, v);
            }
        }
    }

    /// A part or a slider is held by the pointer.
    pub fn held(&self) -> bool {
        self.press.is_some() || self.slide.is_some()
    }

    /// The mouse moved with a button down.
    pub fn drag(&mut self, r: &mut Registry, p: [f32; 2]) -> Outcome {
        if let Some(press) = &mut self.press {
            if !press.moved {
                if (p[0] - press.from[0]).hypot(p[1] - press.from[1]) < CLICK {
                    return USED;
                }
                press.moved = true;
            }
            let (part, grab) = (press.part, press.grab);
            self.move_part(part, [p[0] - grab[0], p[1] - grab[1]]);
            return USED;
        }
        if let Some((hit, _)) = self.slide.clone() {
            self.slide_to(r, &hit, p[0]);
            self.slide = Some((hit, p[0]));
            return USED;
        }
        Outcome::default()
    }

    /// `part` dragged so its top left would be `at`: pulled to what is near unless Shift is held.
    fn move_part(&mut self, part: Part, at: [f32; 2]) {
        let Some((_, mut rect, _)) = self.rects.iter().find(|(q, ..)| *q == part).copied() else { return };
        // A column is held by its head and no more of it than must stay on the screen: an open
        // one grows shorter as it goes down.
        if let Part::Panel(n) = part {
            rect[3] = rect[3].min(if self.panels[n].open { HEADER + ROW * 3.0 } else { HEADER });
        }
        let screen = self.screen;
        let free = |a: usize, v: f32| v.clamp(0.0, (screen[a] - rect[a + 2]).max(0.0));
        let want = [free(0, at[0]), free(1, at[1]), rect[2], rect[3]];
        let (to, guides) = if self.shift {
            self.snap.clear();
            ([want[0], want[1]], [None; 2])
        } else {
            // A panel a tool shortens counts as tall as it would be without it: it is the tool that moves.
            let others: Vec<Rect> = self
                .rects
                .iter()
                .filter(|(q, ..)| *q != part)
                .map(|(q, rr, _)| match q {
                    Part::Panel(n) if part.tool().is_some() => {
                        self.reach.get(n).map_or(*rr, |h| [rr[0], rr[1], rr[2], *h])
                    }
                    _ => *rr,
                })
                .collect();
            match part {
                Part::Panel(_) => self.snap.apply_column(want, screen, places::GAP, places::GAP, &others),
                _ => self.snap.apply(want, screen, places::GAP, places::GAP, &others),
            }
        };
        let to = [free(0, to[0]), free(1, to[1])];
        self.guides = guides;
        let moved = [to[0], to[1], rect[2], rect[3]];
        let place = Place::of(moved, screen);
        match part {
            Part::Panel(n) => self.panels[n].place = Some(Place::hung(moved, screen)),
            other => self.tools[other.tool().unwrap_or(0)] = Some(place),
        }
        self.moved = true;
    }

    pub fn release(&mut self, r: &mut Registry) -> Outcome {
        let mut used = self.slide.take().is_some();
        if let Some((i, j, v)) = self.held_value.take() {
            let _ = r.set_value(i, j, v);
        }
        self.guides = [None; 2];
        self.snap.clear();
        if let Some(press) = self.press.take() {
            used = true;
            if !press.moved
                && let Some(hit) = press.then
            {
                match hit {
                    Hit::EditHud => self.editing = true,
                    Hit::ResetLayout => self.reset_layout(),
                    Hit::Profile if !self.profiles.is_empty() => {
                        self.popup = Some(Popup::Profiles([0.0; 4]));
                    }
                    _ => {}
                }
            }
        }
        Outcome { used, close: false }
    }

    /// The wheel over the menu: the list window, a slider, or the panel under the pointer scrolls.
    pub fn scroll(&mut self, r: &mut Registry, p: [f32; 2], delta: f32) -> Outcome {
        if let Some(win) = &mut self.window {
            win.scroll.wheel(delta);
            return USED;
        }
        match self.hit_at(p) {
            Some(Hit::Slider { i, j, part: 0, .. }) => {
                let fine = if self.shift { 0.1 } else { 1.0 };
                let value = match (&r.info(i).settings[j].kind, &r.state(i).values[j]) {
                    (Kind::Int { min, max, step, .. }, Value::Int(n)) => {
                        Value::Int((n + step.max(&1) * delta.signum() as i64).clamp(*min, *max))
                    }
                    (Kind::Float { min, max, step, .. }, Value::Float(n)) => {
                        let s = if *step > 0.0 { *step } else { (max - min) / 100.0 };
                        Value::Float(((n + s * fine * f64::from(delta.signum())).clamp(*min, *max) * 1e6).round() / 1e6)
                    }
                    _ => return USED,
                };
                let _ = r.set_value(i, j, value);
            }
            _ => {
                if let Some(Part::Panel(n)) = self.part_at(p) {
                    self.panels[n].scroll.wheel(delta);
                }
            }
        }
        USED
    }

    /// A key went down (the game's name for it); `mods` holds what is held with it. Esc closes what is on top
    /// first.
    pub fn key(&mut self, r: &mut Registry, key: &str) -> Outcome {
        // A new key: the character the last bind key typed is over.
        self.swallow_char = false;
        let mods = kit::mods();
        match &mut self.typing {
            Some(Typing::Bind(i)) => {
                let i = *i;
                let new = match key {
                    kit::ESCAPE | kit::DELETE | kit::BACKSPACE => None,
                    k => Some(k.to_owned()),
                };
                r.set_bind(i, Bind { key: new, mode: r.state(i).bind.mode });
                self.typing = None;
                // The game sends the key's character after the key: it is no search.
                self.swallow_char = true;
                return USED;
            }
            Some(Typing::Text { field, .. }) => {
                match key {
                    kit::ENTER => self.commit(r),
                    kit::ESCAPE => self.typing = None,
                    k => {
                        if let Edit::Copy(text) = field.edit(k, mods) {
                            kit::put_copied(text);
                        }
                    }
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
            kit::ESCAPE if self.popup.is_some() => self.popup = None,
            kit::ESCAPE if self.window.is_some() => self.window = None,
            kit::ESCAPE if !self.search.text.is_empty() => self.search = Field::default(),
            kit::ESCAPE => return Outcome { used: true, close: true },
            kit::ENTER if self.window.is_some() => self.add_typed(r),
            _ => {
                let field = match &mut self.window {
                    Some(win) => &mut win.search,
                    None => &mut self.search,
                };
                match field.edit(key, mods) {
                    Edit::Ignored => return Outcome::default(),
                    Edit::Copy(text) => kit::put_copied(text),
                    Edit::Done => {}
                }
            }
        }
        USED
    }

    /// A character typed: into the open field, the window's search, else the menu's search.
    pub fn char(&mut self, c: char) -> Outcome {
        if c.is_control() {
            return Outcome::default();
        }
        if self.swallow_char {
            return USED;
        }
        match (&mut self.typing, &mut self.window) {
            (Some(Typing::Text { field, .. }), _) => field.char(c),
            (Some(Typing::Bind(_)), _) => {}
            (None, Some(win)) => win.search.char(c),
            (None, None) => {
                if self.search.text.chars().count() < SEARCH_MAX || self.search.selection().is_some() {
                    self.search.char(c);
                }
            }
        }
        USED
    }

    /// Pasted text goes where typed characters go.
    pub fn paste(&mut self, text: &str) -> Outcome {
        match (&mut self.typing, &mut self.window) {
            (Some(Typing::Text { field, .. }), _) => field.paste(text),
            (Some(Typing::Bind(_)), _) => return USED,
            (None, Some(win)) => win.search.paste(text),
            (None, None) => {
                self.search.paste(text);
                if self.search.text.chars().count() > SEARCH_MAX {
                    self.search.text = self.search.text.chars().take(SEARCH_MAX).collect();
                    self.search.to_end();
                }
            }
        }
        USED
    }

    /// The open text field, written into its setting.
    fn commit(&mut self, r: &mut Registry) {
        if let Some(Typing::Text { i, j, field }) = self.typing.take()
            && let Ok(v) = r.info(i).settings[j].parse(&field.text)
        {
            let _ = r.set_value(i, j, v);
        }
    }
}
