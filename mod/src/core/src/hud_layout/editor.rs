//! Moving the HUD's elements about, in two places with the same code: over the open chat, where
//! only what hits an element is taken, and on its own, where everything is the editor's.
//!
//! What is dragged follows the pointer and is held only by the screen's margins and middle and by
//! a neighbour it stands against (see [`crate::snap`]); Shift drags freely. A field dragged onto
//! another joins it in one panel; inside a panel the fields are dragged about, and one dragged out
//! stands on its own again. A panel is moved by the dots at its left.

use super::{
    BORDER, COLOR, Choice, DEFAULT_SIZE, Drawn, Element, FILL, GAP, Held, Kind, LABELS, LAYOUT, Layout, MARGIN,
    PADDING, SIZES,
};
use crate::{
    gui::Outcome,
    kit::{self, Align, Argb, Ctx, Draw, Look, Rect, Ui, bold, ease, fade, inside, medium},
    lang::tr,
    snap::Snap,
};

/// How far the pointer goes before a press becomes a drag.
const SLACK: f32 = 4.0;
/// How far outside its panel a field is pulled before it comes away.
const TEAR: f32 = 16.0;
/// Over the element pointed at.
const HOVERED: Argb = 0x0EFF_FFFF;
/// How long a menu takes to come.
const MENU_MS: f32 = 160.0;
/// A menu's column and rows.
const WIDE: f32 = 264.0;
const ROW: f32 = 31.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Over the open chat: the keyboard and every press that hits nothing stay the chat's.
    #[default]
    Chat,
    /// On its own, opened from a menu.
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    /// A plate: takes the press, does nothing.
    Plate,
    OpenAdd,
    Done,
    Add(Kind),
    /// The info panel, ready made.
    Panel,
    AddTo(u32, Kind),
    Size(u32),
    Background(u32),
    Cycle(u32, &'static Choice),
    /// A field taken out of its panel and off the screen.
    Out(u32, Kind),
    AddField(u32),
    Reset(u32),
    Remove(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Menu {
    /// An element's settings; they stay where they opened, or the slider would run from the pointer.
    Of(u32, [f32; 2]),
    /// What can be added: on its own, or into a panel.
    Add(Option<u32>),
}

#[derive(Clone, Debug)]
enum Drag {
    /// The elements selected, from where each was.
    Move {
        from: [f32; 2],
        start: Vec<(u32, Rect)>,
        moved: bool,
    },
    /// A field inside its panel; `grab`: where in it it was taken hold of.
    Field {
        uid: u32,
        kind: Kind,
        from: [f32; 2],
        grab: [f32; 2],
        moved: bool,
    },
    /// A frame drawn over empty space.
    Frame {
        from: [f32; 2],
        to: [f32; 2],
    },
    Size(u32, Rect),
}

/// An element as last drawn.
#[derive(Clone, Debug)]
struct Seen {
    uid: u32,
    r: Rect,
    chips: Vec<(Kind, Rect)>,
    /// It has nothing to show now: only the editor on its own shows where it is.
    empty: bool,
    /// Fields only: another can join it.
    joins: bool,
    /// More than one field.
    panel: bool,
    column: bool,
    /// How wide the dots' place at its left is now.
    grip: f32,
    /// The module list: its shape is not its box.
    ragged: bool,
}

impl Seen {
    /// Where a panel's dots are.
    fn grip(&self) -> Option<Rect> {
        let [x, y, _, h] = self.r;
        (self.grip > 0.5).then_some([x, y, self.grip, h])
    }

    fn chip(&self, kind: Kind) -> Option<Rect> {
        self.chips.iter().find(|(k, _)| *k == kind).map(|c| c.1)
    }
}

/// What of an element is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Body,
    Field(Kind),
}

/// Where a dragged field would go in.
#[derive(Clone, Copy, Debug)]
struct Join {
    uid: u32,
    index: usize,
    caret: Rect,
}

/// A row of an element's settings.
enum Line {
    Title(&'static str),
    Size(u8),
    Slider(u8),
    Background(bool),
    Choice(&'static Choice, &'static str, &'static str),
    Heading(&'static str),
    Field(Kind),
    AddField,
    Reset,
    Remove,
}

#[derive(Debug, Default)]
pub struct Editor {
    mode: Mode,
    size: [f32; 2],
    seen: Vec<Seen>,
    hits: Vec<(Rect, Hit)>,
    selected: Vec<u32>,
    menu: Option<Menu>,
    drag: Option<Drag>,
    join: Option<Join>,
    guides: [Option<f32>; 2],
    snap: Snap,
    /// Where the pointer was at the last frame.
    mouse: [f32; 2],
    /// The menu drawn, and when it came.
    shown: Option<(Menu, u64)>,
    /// Elements added during the current editing session (kept visible even if currently empty).
    added: Vec<u32>,
    /// The button held went down on something of the editor's.
    held: bool,
    /// The layout changed: save it (once nothing is dragged).
    pub dirty: bool,
    /// "Done" was pressed.
    pub done: bool,
}

const USED: Outcome = Outcome { used: true, close: false };

impl Editor {
    /// Nothing selected, open or dragged: call it when the chat or the editor opens or closes.
    pub fn reset(&mut self) {
        *self = Editor { dirty: self.dirty, ..Editor::default() };
    }

    /// Whether an empty conditional element should be rendered and clickable in this session.
    fn show_empty(&self, uid: u32, mode: Mode) -> bool {
        mode == Mode::Full || self.added.contains(&uid)
    }

    /// Takes note of where the elements are: call it with what [`Layout::frame`] gave, before they
    /// are drawn.
    pub fn look(&mut self, layout: &Layout, drawn: &[Drawn]) {
        self.seen.clear();
        self.seen.extend(drawn.iter().filter_map(|d| {
            let e = layout.find(d.uid)?;
            Some(Seen {
                uid: d.uid,
                r: d.r,
                chips: d.chips.clone(),
                empty: d.draws.is_empty(),
                joins: e.joins(),
                panel: e.items.len() > 1,
                column: e.get(&LAYOUT) == "column",
                grip: d.grip,
                ragged: e.has(Kind::ModuleList),
            })
        }));
    }

    /// What lies over the elements: the panels' dots, guides, the hint and the open menu.
    pub fn frame(&mut self, layout: &Layout, cx: &Ctx, mode: Mode) -> Vec<Draw> {
        (self.mode, self.size, self.mouse) = (mode, cx.size, cx.mouse);
        self.selected.retain(|uid| layout.find(*uid).is_some());
        if matches!(self.menu, Some(Menu::Of(uid, _) | Menu::Add(Some(uid))) if layout.find(uid).is_none()) {
            self.menu = None;
        }

        let mut top = Ui::new(cx);
        let moving = matches!(self.drag, Some(Drag::Move { moved: true, .. } | Drag::Field { moved: true, .. }));
        if !moving {
            // Out of the way while something may be put where it lies.
            self.hint(&mut top);
        }
        let Ui { mut draws, mut hits, .. } = top;
        let mut menu: Ui<'_, Hit> = Ui::new(cx);
        match self.menu {
            Some(Menu::Of(uid, at)) => {
                if let Some(e) = layout.find(uid) {
                    settings(&mut menu, e, at);
                }
            }
            Some(Menu::Add(into)) => add(&mut menu, layout, into),
            None => {}
        }
        // A menu fades in, rising a little.
        self.shown = self.menu.map(|m| (m, self.shown.filter(|(was, _)| *was == m).map_or(cx.now_ms, |(_, at)| at)));
        let come = self.shown.map_or(1.0, |(_, at)| ease(cx.now_ms.saturating_sub(at) as f32 / MENU_MS));
        draws.extend(menu.draws.into_iter().map(|d| d.faded(come).moved([0.0, (1.0 - come) * 6.0])));
        hits.append(&mut menu.hits);
        self.hits = hits;

        let mut ui: Ui<'_, Hit> = Ui::new(cx);
        let over = match self.drag {
            None if kit::at(&self.hits, cx.mouse).is_none() => self.over(cx.mouse),
            _ => None,
        };
        for s in &self.seen {
            if s.empty && !self.show_empty(s.uid, mode) {
                continue;
            }
            if s.empty {
                ui.rect(s.r, 8.0, 0xA811_1112);
                outline(&mut ui, s.r, 1.0, 0x33FF_FFFF);
                let name =
                    layout.find(s.uid).map_or("", |e| if e.items.len() > 1 { "Panel" } else { e.items[0].name() });
                ui.line(s.r, &tr(name), medium(DEFAULT_SIZE), kit::DIM, Align::Middle);
            }
            let hovered = over.is_some_and(|(uid, _)| uid == s.uid);
            let carried = matches!(&self.drag, Some(Drag::Move { start, moved: true, .. }) if start.iter().any(|(u, _)| *u == s.uid));
            if hovered && !s.ragged {
                ui.rect(s.r, 8.0, HOVERED);
            }
            if let Some(g) = s.grip() {
                let ink = if carried {
                    cx.accent
                } else if inside(g, cx.mouse) && hovered {
                    0xFFFF_FFFF
                } else {
                    0x99FF_FFFF
                };
                let dot = (g[2] * 0.22).max(2.0);
                let apart = dot * 1.75;
                for n in 0..6 {
                    let x = g[0] + g[2] / 2.0 + 1.0 + ((n % 2) as f32 - 0.5) * apart - dot / 2.0;
                    let y = g[1] + g[3] / 2.0 + ((n / 2) as f32 - 1.0) * apart - dot / 2.0;
                    ui.rect([x, y, dot, dot], dot / 2.0, fade(ink, g[2] / 12.0));
                }
            }
            // The field pointed at inside its panel (the one in hand is lit by the panel).
            let lit = match (&self.drag, over) {
                (None, Some((uid, Part::Field(kind)))) if uid == s.uid => Some(kind),
                _ => None,
            };
            if let Some(r) = lit.and_then(|k| s.chip(k)) {
                ui.rect([r[0] + 1.0, r[1] + 2.0, r[2] - 2.0, r[3] - 4.0], 6.0, 0x14FF_FFFF);
            }
            // Only several taken together are marked.
            if self.selected.len() > 1 && self.selected.contains(&s.uid) {
                outline(&mut ui, s.r, 1.0, fade(cx.accent, 0.8));
            }
        }
        if let Some(join) = self.join {
            if let Some(s) = self.seen.iter().find(|s| s.uid == join.uid) {
                outline(&mut ui, s.r, 2.0, cx.accent);
            }
            ui.rect(join.caret, 1.0, cx.accent);
        }
        let guide = fade(cx.accent, 0.55);
        if let Some(x) = self.guides[0] {
            ui.rect([x.min(cx.size[0] - 1.0), 0.0, 1.0, cx.size[1]], 0.0, guide);
        }
        if let Some(y) = self.guides[1] {
            ui.rect([0.0, y.min(cx.size[1] - 1.0), cx.size[0], 1.0], 0.0, guide);
        }
        if let Some(Drag::Frame { from, to }) = self.drag {
            let r = between(from, to);
            ui.rect(r, 0.0, fade(cx.accent, 0.12));
            outline(&mut ui, r, 1.0, cx.accent);
        }
        ui.draws.extend(draws);
        ui.draws
    }

    /// The plate at the bottom right, above the chat line.
    fn hint(&self, ui: &mut Ui<'_, Hit>) {
        let hint_text = tr("Drag to move and to join. Right-click for settings.");
        let add_label = tr("Add element");
        let done_label = tr("Done");
        let font = medium(15);
        let full = self.mode == Mode::Full;
        let words = ui.width(&hint_text, font).ceil();
        let plus = ui.button_width(&add_label, Some("plus"));
        let done = ui.button_width(&done_label, None);
        let w = 16.0 + words + 10.0 + plus + if full { 10.0 + done } else { 0.0 } + 8.0;
        let r = [(ui.cx.size[0] - 16.0 - w).max(0.0), ui.cx.size[1] - 64.0 - 52.0, w, 52.0];
        ui.glass(r, 12.0);
        ui.hit(r, Hit::Plate);
        ui.line([r[0] + 16.0, r[1], words + 1.0, r[3]], &hint_text, font, kit::DIM, Align::Left);
        ui.button([r[0] + 26.0 + words, r[1] + 8.0, plus, 36.0], &add_label, Some("plus"), Look::Plain, Hit::OpenAdd);
        if full {
            ui.button([r[0] + 36.0 + words + plus, r[1] + 8.0, done, 36.0], &done_label, None, Look::Main, Hit::Done);
        }
    }

    /// What is under `p`, the topmost first.
    fn over(&self, p: [f32; 2]) -> Option<(u32, Part)> {
        self.seen.iter().rev().filter(|s| !(s.empty && !self.show_empty(s.uid, self.mode))).find_map(|s| {
            if !inside(s.r, p) {
                return None;
            }
            let field = s.panel.then(|| s.chips.iter().find(|(_, r)| inside(*r, p)).map(|c| c.0)).flatten();
            Some((s.uid, field.map_or(Part::Body, Part::Field)))
        })
    }

    pub fn press(&mut self, layout: &mut Layout, p: [f32; 2], button: u8) -> Outcome {
        self.held = true;
        if let Some((r, hit)) = kit::at(&self.hits, p) {
            if button == 0 {
                self.act(layout, hit, r, p);
            }
            return USED;
        }
        self.menu = None;
        match (self.over(p), button) {
            (Some((uid, part)), 0 | 1) => {
                // One of several selected takes the others along.
                if !self.selected.contains(&uid) {
                    self.selected = vec![uid];
                }
                if button == 1 {
                    if let Some(e) = layout.find(uid) {
                        self.menu = Some(Menu::Of(uid, self.beside(uid, menu_size(&lines(e), self.size[1]))));
                    }
                } else if let (Part::Field(kind), 1) = (part, self.selected.len()) {
                    let chip = self
                        .seen
                        .iter()
                        .find(|s| s.uid == uid)
                        .and_then(|s| s.chip(kind))
                        .unwrap_or([p[0], p[1], 0.0, 0.0]);
                    self.drag =
                        Some(Drag::Field { uid, kind, from: p, grab: [p[0] - chip[0], p[1] - chip[1]], moved: false });
                } else {
                    let start =
                        self.seen.iter().filter(|s| self.selected.contains(&s.uid)).map(|s| (s.uid, s.r)).collect();
                    self.drag = Some(Drag::Move { from: p, start, moved: false });
                }
                return USED;
            }
            (None, 0) => {
                self.selected.clear();
                if self.mode == Mode::Full {
                    self.drag = Some(Drag::Frame { from: p, to: p });
                }
            }
            _ => {}
        }
        self.held = self.mode == Mode::Full;
        Outcome { used: self.held, close: false }
    }

    /// Where an element's settings open: under its middle, over it when there is no room.
    fn beside(&self, uid: u32, menu: [f32; 2]) -> [f32; 2] {
        let r = self.seen.iter().find(|s| s.uid == uid).map_or([0.0; 4], |s| s.r);
        let under = r[1] + r[3] + 8.0;
        let y = if under + menu[1] > self.size[1] - MARGIN { r[1] - menu[1] - 8.0 } else { under };
        let fit = |v: f32, i: usize| v.clamp(MARGIN, (self.size[i] - menu[i] - MARGIN).max(MARGIN)).round();
        [fit(r[0] + (r[2] - menu[0]) / 2.0, 0), fit(y, 1)]
    }

    fn act(&mut self, layout: &mut Layout, hit: Hit, r: Rect, p: [f32; 2]) {
        match hit {
            Hit::Plate => {}
            Hit::OpenAdd => self.menu = if self.menu == Some(Menu::Add(None)) { None } else { Some(Menu::Add(None)) },
            Hit::Done => self.done = true,
            Hit::Add(kind) => self.place_new(layout, vec![kind]),
            Hit::Panel => {
                let missing = Kind::INFO.into_iter().filter(|k| !layout.shows(*k)).collect();
                self.place_new(layout, missing);
            }
            Hit::AddTo(uid, kind) => {
                if !layout.shows(kind)
                    && let Some(e) = layout.get(uid)
                {
                    e.items.push(kind);
                    if !self.added.contains(&uid) {
                        self.added.push(uid);
                    }
                    self.dirty = true;
                }
            }
            Hit::Size(uid) => {
                self.drag = Some(Drag::Size(uid, r));
                self.resize(layout, uid, r, p);
            }
            Hit::Background(uid) => {
                if let Some(e) = layout.get(uid) {
                    e.background = !e.background;
                    self.dirty = true;
                }
            }
            Hit::Cycle(uid, choice) => {
                if let Some(e) = layout.get(uid) {
                    e.cycle(choice);
                    self.dirty = true;
                }
            }
            Hit::Out(uid, kind) => {
                if let Some(e) = layout.get(uid) {
                    e.items.retain(|k| *k != kind);
                    let gone = e.items.is_empty();
                    if gone {
                        self.remove(layout, &[uid]);
                    }
                    self.dirty = true;
                }
            }
            Hit::AddField(uid) => self.menu = Some(Menu::Add(Some(uid))),
            Hit::Reset(uid) => {
                self.menu = None;
                if let Some(e) = layout.get(uid) {
                    (e.size, e.background) =
                        (DEFAULT_SIZE, Element::new(e.items.clone(), [0.0; 2], [0.0; 2]).background);
                    e.options.clear();
                    // What isn't on the screen from the start has no place to go back to.
                    let home = Layout::default().placed.into_iter().find(|h| h.has(e.items[0]));
                    if let Some(h) = home {
                        (e.ax, e.ay, e.dx, e.dy) = (h.ax, h.ay, h.dx, h.dy);
                    }
                    self.dirty = true;
                }
            }
            Hit::Remove(uid) => {
                self.menu = None;
                self.remove(layout, &[uid]);
            }
        }
    }

    /// A new element, where such things stand: most in the middle of the screen, under the
    /// crosshair.
    fn place_new(&mut self, layout: &mut Layout, items: Vec<Kind>) {
        self.menu = None;
        if items.is_empty() || items.iter().any(|k| layout.shows(*k)) {
            return;
        }
        let uid = layout.add(Element::placed_as(items, [0.0, self.free()]));
        if !self.added.contains(&uid) {
            self.added.push(uid);
        }
        self.dirty = true;
    }

    /// How far under the middle a new element goes: past the crosshair, and past what was added there before.
    fn free(&self) -> f32 {
        let [x, y] = self.size.map(|v| v / 2.0);
        let mut down = 48.0;
        while down < y - 60.0 && self.seen.iter().any(|s| inside(s.r, [x, y + down])) {
            down += 36.0;
        }
        down
    }

    fn remove(&mut self, layout: &mut Layout, uids: &[u32]) {
        let before = layout.placed.len();
        layout.placed.retain(|e| !uids.contains(&e.uid));
        self.seen.retain(|s| !uids.contains(&s.uid));
        self.selected.retain(|u| !uids.contains(u));
        self.added.retain(|u| !uids.contains(u));
        self.dirty |= layout.placed.len() != before;
    }

    fn resize(&mut self, layout: &mut Layout, uid: u32, track: Rect, p: [f32; 2]) {
        let (low, high) = (f32::from(*SIZES.start()), f32::from(*SIZES.end()));
        let size = (low + ((p[0] - track[0]) / track[2]).clamp(0.0, 1.0) * (high - low)).round() as u8;
        if let Some(e) = layout.get(uid).filter(|e| e.size != size) {
            e.size = size;
            self.dirty = true;
        }
    }

    /// The pointer moved with a button held, or a frame passed with one; `free` (Shift) drags
    /// without snapping or joining.
    pub fn drag(&mut self, layout: &mut Layout, p: [f32; 2], free: bool) -> Outcome {
        let far = |from: [f32; 2]| (p[0] - from[0]).hypot(p[1] - from[1]) >= SLACK;
        match &mut self.drag {
            Some(Drag::Move { from, start, moved }) => {
                if !*moved && !far(*from) {
                    return USED;
                }
                *moved = true;
                let by = [p[0] - from[0], p[1] - from[1]];
                let start = start.clone();
                self.follow(layout, &start, p, by, free);
            }
            Some(Drag::Field { uid, kind, from, grab, moved }) => {
                if !*moved && !far(*from) {
                    return USED;
                }
                *moved = true;
                let (uid, kind, grab) = (*uid, *kind, *grab);
                self.arrange(layout, uid, kind, grab, p);
            }
            Some(Drag::Frame { from, to }) => {
                *to = p;
                let r = between(*from, p);
                self.selected.clear();
                self.selected.extend(self.seen.iter().filter(|s| touch(s.r, r)).map(|s| s.uid));
            }
            Some(Drag::Size(uid, track)) => {
                let (uid, track) = (*uid, *track);
                self.resize(layout, uid, track, p);
            }
            None => return Outcome { used: self.held || self.mode == Mode::Full, close: false },
        }
        USED
    }

    /// A field in hand: moved along its panel, or pulled out of it to stand on its own.
    fn arrange(&mut self, layout: &mut Layout, uid: u32, kind: Kind, grab: [f32; 2], p: [f32; 2]) {
        let Some(s) = self.seen.iter().find(|s| s.uid == uid) else { return };
        let [x, y, w, h] = s.r;
        if inside([x - TEAR, y - TEAR, w + 2.0 * TEAR, h + 2.0 * TEAR], p) {
            layout.held = Some(Held { uid, kind, pointer: p, grab });
            let axis = usize::from(s.column);
            let middle = |k: Kind| s.chip(k).map(|r| r[axis] + r[axis + 2] / 2.0);
            let Some(e) = layout.get(uid) else { return };
            let Some(n) = e.items.iter().position(|k| *k == kind) else { return };
            // Past the middle of the next one: change places with it.
            if e.items.get(n + 1).and_then(|k| middle(*k)).is_some_and(|m| p[axis] > m) {
                e.items.swap(n, n + 1);
                self.dirty = true;
            } else if n > 0 && middle(e.items[n - 1]).is_some_and(|m| p[axis] < m) {
                e.items.swap(n, n - 1);
                self.dirty = true;
            }
            return;
        }
        let Some(chip) = s.chip(kind) else { return };
        layout.held = None;
        let Some(e) = layout.get(uid) else { return };
        e.items.retain(|k| *k != kind);
        let mut alone = e.clone();
        alone.items = vec![kind];
        // Kept where it was taken hold of; its size is its old place's until it is drawn.
        let r = [p[0] - grab[0], p[1] - grab[1], chip[2], chip[3]];
        alone.put([r[0], r[1]], self.size, [r[2], r[3]]);
        let new = layout.add(alone);
        self.seen.push(Seen {
            uid: new,
            r,
            chips: vec![(kind, r)],
            empty: false,
            joins: true,
            panel: false,
            column: false,
            grip: 0.0,
            ragged: false,
        });
        self.selected = vec![new];
        self.snap.clear();
        self.drag = Some(Drag::Move { from: p, start: vec![(new, r)], moved: true });
        self.dirty = true;
    }

    /// The dragged elements, `by` from where they were, as one box: kept on the screen, snapped,
    /// or, a lone field over another, about to join it.
    fn follow(&mut self, layout: &mut Layout, start: &[(u32, Rect)], p: [f32; 2], by: [f32; 2], free: bool) {
        let Some(all) = around(start) else { return };
        let room = [0, 1].map(|i| (self.size[i] - all[i + 2]).max(0.0));
        let mut at = [0, 1].map(|i| (all[i] + by[i]).clamp(0.0, room[i]));
        self.guides = [None; 2];
        self.join = match start {
            [(uid, _)] if !free => self.join_at(*uid, p),
            _ => None,
        };
        if free || self.join.is_some() {
            self.snap.clear();
        } else {
            let others: Vec<Rect> = self
                .seen
                .iter()
                .filter(|s| !start.iter().any(|(u, _)| *u == s.uid))
                .filter(|s| !(s.empty && self.mode == Mode::Chat))
                .map(|s| s.r)
                .collect();
            let (to, lines) = self.snap.apply([at[0], at[1], all[2], all[3]], self.size, MARGIN, GAP, &others);
            (at, self.guides) = ([0, 1].map(|i| to[i].clamp(0.0, room[i])), lines);
        }
        self.place(layout, start, [at[0] - all[0], at[1] - all[1]]);
    }

    /// The panel or lone field under the pointer that the dragged one would go into.
    fn join_at(&self, dragged: u32, p: [f32; 2]) -> Option<Join> {
        if !self.seen.iter().any(|s| s.uid == dragged && s.joins) {
            return None;
        }
        let s = self
            .seen
            .iter()
            .rev()
            .find(|s| s.uid != dragged && s.joins && !(s.empty && self.mode == Mode::Chat) && inside(s.r, p))?;
        let axis = usize::from(s.column);
        let index = s.chips.iter().filter(|(_, r)| r[axis] + r[axis + 2] / 2.0 < p[axis]).count();
        let edge = match s.chips.get(index) {
            Some((_, r)) => r[axis],
            None => s.r[axis] + s.r[axis + 2],
        };
        let edge = edge.clamp(s.r[axis] + 2.0, s.r[axis] + s.r[axis + 2] - 2.0);
        let [x, y, w, h] = s.r;
        let caret = if s.column { [x + 4.0, edge - 1.0, w - 8.0, 2.0] } else { [edge - 1.0, y + 4.0, 2.0, h - 8.0] };
        Some(Join { uid: s.uid, index, caret })
    }

    /// Puts each element `by` from its box in `start`.
    fn place(&mut self, layout: &mut Layout, start: &[(u32, Rect)], by: [f32; 2]) {
        for (uid, r) in start {
            let to = [r[0] + by[0], r[1] + by[1]];
            if let Some(e) = layout.get(*uid) {
                e.put(to, self.size, [r[2], r[3]]);
                self.dirty = true;
            }
            if let Some(s) = self.seen.iter_mut().find(|s| s.uid == *uid) {
                let moved = [to[0] - s.r[0], to[1] - s.r[1]];
                (s.r[0], s.r[1]) = (to[0], to[1]);
                for (_, c) in &mut s.chips {
                    (c[0], c[1]) = (c[0] + moved[0], c[1] + moved[1]);
                }
            }
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn release(&mut self, layout: &mut Layout) -> Outcome {
        if let (Some(join), Some(Drag::Move { start, moved: true, .. })) = (self.join.take(), &self.drag)
            && let [(uid, _)] = start[..]
            && let Some(n) = layout.placed.iter().position(|e| e.uid == uid)
            && layout.find(join.uid).is_some()
        {
            let moved = layout.placed.remove(n);
            if let Some(e) = layout.get(join.uid) {
                let at = join.index.min(e.items.len());
                e.items.splice(at..at, moved.items);
                for (k, v) in moved.options {
                    if !e.options.iter().any(|o| o.0 == k) {
                        e.options.push((k, v));
                    }
                }
            }
            self.seen.retain(|s| s.uid != uid);
            self.selected = vec![join.uid];
            self.dirty = true;
        }
        // One that was only pressed or moved stays unmarked.
        if self.selected.len() == 1 {
            self.selected.clear();
        }
        layout.held = None;
        self.drag = None;
        self.join = None;
        self.guides = [None; 2];
        self.snap.clear();
        Outcome { used: std::mem::take(&mut self.held) || self.mode == Mode::Full, close: false }
    }

    /// Esc closes the open menu, then asks to close. The arrows move what is selected, else what
    /// is pointed at (held ones repeat), and Delete removes it, but over the chat these are the
    /// chat line's.
    pub fn key(&mut self, layout: &mut Layout, key: &str, shift: bool) -> Outcome {
        let full = self.mode == Mode::Full;
        if key == kit::ESCAPE {
            let menu = self.menu.take().is_some();
            return Outcome { used: menu || full, close: !menu };
        }
        if !full {
            return Outcome::default();
        }
        let step = if shift { 10.0 } else { 1.0 };
        match key {
            "key.keyboard.left" => self.nudge(layout, [-step, 0.0]),
            "key.keyboard.right" => self.nudge(layout, [step, 0.0]),
            "key.keyboard.up" => self.nudge(layout, [0.0, -step]),
            "key.keyboard.down" => self.nudge(layout, [0.0, step]),
            // A Mac's Delete key is the game's Backspace.
            kit::DELETE | kit::BACKSPACE if self.drag.is_none() => {
                let gone = self.meant();
                self.remove(layout, &gone);
            }
            _ => {}
        }
        USED
    }

    /// What a key is about: the several taken together, else the one pointed at.
    fn meant(&self) -> Vec<u32> {
        if self.selected.is_empty() {
            self.over(self.mouse).map(|(uid, _)| uid).into_iter().collect()
        } else {
            self.selected.clone()
        }
    }

    fn nudge(&mut self, layout: &mut Layout, by: [f32; 2]) {
        if self.drag.is_some() {
            return;
        }
        let meant = self.meant();
        let start: Vec<(u32, Rect)> =
            self.seen.iter().filter(|s| meant.contains(&s.uid)).map(|s| (s.uid, s.r)).collect();
        if let Some(all) = around(&start) {
            let by = [0, 1].map(|i| (all[i] + by[i]).clamp(0.0, (self.size[i] - all[i + 2]).max(0.0)) - all[i]);
            self.place(layout, &start, by);
        }
    }
}

fn between(a: [f32; 2], b: [f32; 2]) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]
}

fn touch(a: Rect, b: Rect) -> bool {
    (0..2).all(|i| a[i] < b[i] + b[i + 2] && b[i] < a[i] + a[i + 2])
}

/// The box around all of them.
fn around(boxes: &[(u32, Rect)]) -> Option<Rect> {
    boxes.iter().map(|(_, r)| *r).reduce(|a, b| {
        let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
        [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
    })
}

/// A thin line around `r`.
fn outline(ui: &mut Ui<'_, Hit>, [x, y, w, h]: Rect, t: f32, color: Argb) {
    ui.draws.push(Draw::Outline { r: [x - t, y - t, w + 2.0 * t, h + 2.0 * t], radius: 8.0 + t, width: t, color });
}

/// The rows of an element's settings.
fn lines(e: &Element) -> Vec<Line> {
    let first = e.items[0];
    let panel = e.items.len() > 1;
    let choice = |c: &'static Choice| {
        let now = e.get(c);
        let (value, shown) = c.values.iter().find(|(v, _)| *v == now).copied().unwrap_or(c.values[0]);
        Line::Choice(c, value, shown)
    };
    let mut out = vec![
        Line::Title(if panel { "Panel" } else { first.name() }),
        Line::Size(e.size),
        Line::Slider(e.size),
        Line::Background(e.background),
    ];
    if e.background {
        out.push(choice(&FILL));
        if first != Kind::ModuleList {
            out.push(choice(&BORDER));
        }
    }
    if !matches!(first, Kind::Notices | Kind::Inventory) {
        out.push(choice(&COLOR));
    }
    if first.field() && e.items != [Kind::Watermark] {
        out.push(choice(&PADDING));
        out.push(choice(&LABELS));
    }
    if panel {
        out.push(choice(&LAYOUT));
    }
    for kind in &e.items {
        out.extend(kind.choices().iter().map(choice));
    }
    if panel {
        out.push(Line::Heading("Fields, drag them on the screen"));
        out.extend(e.items.iter().map(|k| Line::Field(*k)));
    }
    if e.joins() {
        out.push(Line::AddField);
    }
    out.push(Line::Reset);
    out.push(Line::Remove);
    out
}

fn height(line: &Line) -> f32 {
    match line {
        Line::Title(_) => 34.0,
        Line::Slider(_) => 22.0,
        Line::Heading(_) => 26.0,
        _ => ROW,
    }
}

/// The settings' size: one column, or as many as the screen's height asks for.
fn menu_size(lines: &[Line], screen: f32) -> [f32; 2] {
    let room = screen - 2.0 * MARGIN - 12.0;
    let (mut columns, mut at, mut tall) = (1.0, 0.0f32, 0.0f32);
    for l in lines {
        if at + height(l) > room && at > 0.0 {
            (columns, at) = (columns + 1.0, 0.0);
        }
        at += height(l);
        tall = tall.max(at);
    }
    [columns * WIDE, tall + 12.0]
}

/// An element's settings.
fn settings(ui: &mut Ui<'_, Hit>, e: &Element, [x, y]: [f32; 2]) {
    let lines = lines(e);
    let [w, h] = menu_size(&lines, ui.cx.size[1]);
    ui.rect([x, y, w, h], 12.0, kit::POP);
    ui.rim([x, y, w, h], 12.0);
    ui.hit([x, y, w, h], Hit::Plate);
    let room = ui.cx.size[1] - 2.0 * MARGIN - 12.0;
    let (mut column, mut at) = (0.0, 0.0f32);
    let uid = e.uid;
    for line in lines {
        let tall = height(&line);
        if at + tall > room && at > 0.0 {
            (column, at) = (column + 1.0, 0.0);
        }
        let r = [x + column * WIDE + 6.0, y + 6.0 + at, WIDE - 12.0, tall];
        at += tall;
        let (left, wide) = (r[0] + 8.0, r[2] - 16.0);
        let label = |ui: &mut Ui<'_, Hit>, text: &str| {
            ui.line([left, r[1], wide, r[3]], text, medium(15), kit::SOFT, Align::Left);
        };
        match line {
            Line::Title(name) => {
                ui.line([left, r[1], wide, r[3]], &tr(name), bold(16), kit::INK, Align::Left);
            }
            Line::Size(size) => {
                label(ui, &tr("Text size"));
                ui.line([left, r[1], wide, r[3]], &size.to_string(), medium(15), kit::INK, Align::Right);
            }
            Line::Slider(size) => {
                let (low, high) = (f32::from(*SIZES.start()), f32::from(*SIZES.end()));
                ui.slider([left, r[1] + 2.0, wide, 16.0], (f32::from(size) - low) / (high - low), Hit::Size(uid));
            }
            Line::Background(on) => {
                label(ui, &tr("Background"));
                ui.switch([left + wide - 30.0, r[1] + 6.0], f32::from(u8::from(on)), Hit::Background(uid));
            }
            Line::Choice(c, value, shown) => {
                if ui.hover(r) {
                    ui.rect(r, 7.0, kit::S2);
                }
                label(ui, &tr(c.label));
                if matches!(c.values, [(a, _), (b, _)] if (*a == "on" && *b == "off") || (*a == "off" && *b == "on")) {
                    ui.switch([left + wide - 30.0, r[1] + 6.0], f32::from(u8::from(value == "on")), Hit::Cycle(uid, c));
                } else {
                    let shown = tr(shown);
                    let vw = ui.width(&shown, medium(14)).ceil() + 18.0;
                    let pill = [left + wide - vw, r[1] + 4.0, vw, r[3] - 8.0];
                    ui.rect(pill, 7.0, kit::S3);
                    ui.line(pill, &shown, medium(14), kit::INK, Align::Middle);
                }
                ui.hit(r, Hit::Cycle(uid, c));
            }
            Line::Heading(text) => {
                ui.line([left, r[1] + 3.0, wide, r[3]], &tr(text), medium(13), kit::FAINT, Align::Left);
            }
            Line::Field(kind) => {
                label(ui, &tr(kind.name()));
                let cross = [left + wide - 24.0, r[1] + 3.0, 24.0, r[3] - 6.0];
                if ui.hover(cross) {
                    ui.rect(cross, 6.0, kit::S3);
                }
                ui.icon_in(cross, "x", 15.0, kit::DIM);
                ui.hit(cross, Hit::Out(uid, kind));
            }
            Line::AddField => row(ui, r, "plus", &tr("Add a field"), false, Hit::AddField(uid)),
            Line::Reset => row(ui, r, "rotate-ccw", &tr("Reset"), false, Hit::Reset(uid)),
            Line::Remove => row(ui, r, "trash-2", &tr("Remove"), true, Hit::Remove(uid)),
        }
    }
}

/// What isn't on the screen, over the hint's button, in as many columns as the height asks for.
/// `into`: the panel a field is added to.
fn add(ui: &mut Ui<'_, Hit>, layout: &Layout, into: Option<u32>) {
    let missing: Vec<Kind> =
        Kind::ALL.into_iter().filter(|k| !layout.shows(*k) && (into.is_none() || k.field())).collect();
    let mut rows: Vec<(&'static str, std::borrow::Cow<'static, str>, Hit)> = Vec::new();
    if into.is_none() && Kind::INFO.into_iter().filter(|k| !layout.shows(*k)).count() >= 2 {
        rows.push(("layers", tr("Info panel"), Hit::Panel));
    }
    rows.extend(missing.into_iter().map(|k| {
        (
            "plus",
            tr(k.name()),
            match into {
                Some(uid) => Hit::AddTo(uid, k),
                None => Hit::Add(k),
            },
        )
    }));
    if rows.is_empty() {
        rows.push(("check", tr("Everything is on the screen"), Hit::Plate));
    }
    let bottom = ui.cx.size[1] - 64.0 - 52.0 - 5.0;
    // Even columns of a dozen or so, more of them when the screen is low.
    let most = (((bottom - MARGIN - 12.0) / ROW) as usize).clamp(1, 13);
    let columns = rows.len().div_ceil(most);
    let per = rows.len().div_ceil(columns);
    let widest = rows.iter().map(|r| ui.width(&r.1, medium(15))).fold(0.0, f32::max);
    let col = (widest + 48.0).ceil().max(170.0);
    let size = [col * columns as f32 + 12.0, per as f32 * ROW + 12.0];
    let (x, y) = ((ui.cx.size[0] - 16.0 - size[0]).max(0.0), (bottom - size[1]).max(0.0));
    ui.rect([x, y, size[0], size[1]], 12.0, kit::POP);
    ui.rim([x, y, size[0], size[1]], 12.0);
    ui.hit([x, y, size[0], size[1]], Hit::Plate);
    for (n, (icon, text, hit)) in rows.into_iter().enumerate() {
        let cell = [x + 6.0 + (n / per) as f32 * col, y + 6.0 + (n % per) as f32 * ROW, col, ROW];
        row(ui, cell, icon, &text, false, hit);
    }
}

/// A menu's row, as the kit's menus have them.
fn row(ui: &mut Ui<'_, Hit>, r: Rect, icon: &'static str, text: &str, bad: bool, hit: Hit) {
    if hit != Hit::Plate && ui.hover(r) {
        ui.rect(r, 7.0, kit::S3);
    }
    ui.icon(icon, [r[0] + 10.0, r[1] + 7.0], 17.0, if bad { kit::BAD } else { kit::DIM });
    ui.line(
        [r[0] + 37.0, r[1], r[2] - 45.0, r[3]],
        text,
        medium(15),
        if bad { kit::BAD } else { kit::INK },
        Align::Left,
    );
    ui.hit(r, hit);
}
