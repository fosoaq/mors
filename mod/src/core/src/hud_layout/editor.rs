//! Moving the HUD's components about, in two places with the same code: over the open chat, where
//! only what hits a component is taken, and on its own, where everything is the editor's.
//!
//! What is dragged snaps to the screen's margins and centre and to the other components (their
//! edges, their centres, flush beside them), with thin accent guides where it did. Shift drags
//! freely.

use super::{Drawn, Kind, Layout, Placed, DEFAULT_SIZE, MARGIN, SIZES};
use crate::{
    gui::Outcome,
    kit::{self, bold, fade, inside, medium, Align, Argb, Ctx, Draw, Look, Rect, Ui},
};

/// How near it snaps.
const SNAP: f32 = 9.0;
/// How near a component must be, across, to be lined up with at all.
const ABREAST: f32 = 90.0;
/// How far the pointer goes before a press becomes a drag.
const SLACK: f32 = 4.0;
const HOVERED: Argb = 0x8CFF_FFFF;
const MENU: [f32; 2] = [250.0, 200.0];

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
    Size(Kind),
    Background(Kind),
    Reset(Kind),
    Remove(Kind),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Menu {
    /// A component's settings; they stay where they opened, or the slider would run from the pointer.
    Of(Kind, [f32; 2]),
    Add,
}

#[derive(Clone, Debug)]
enum Drag {
    /// The components selected, from where each was.
    Move { from: [f32; 2], start: Vec<(Kind, Rect)>, moved: bool },
    /// A frame drawn over empty space.
    Frame { from: [f32; 2], to: [f32; 2] },
    Size(Kind, Rect),
}

/// A component as last drawn.
#[derive(Clone, Copy, Debug)]
struct Seen {
    kind: Kind,
    r: Rect,
    /// It has nothing to show now: only the editor on its own shows where it is.
    empty: bool,
}

#[derive(Debug, Default)]
pub struct Editor {
    mode: Mode,
    size: [f32; 2],
    seen: Vec<Seen>,
    hits: Vec<(Rect, Hit)>,
    selected: Vec<Kind>,
    menu: Option<Menu>,
    drag: Option<Drag>,
    guides: [Option<f32>; 2],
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

    /// Takes note of where the components are: call it with what [`Layout::frame`] gave, before they
    /// are drawn.
    pub fn look(&mut self, layout: &Layout, drawn: &[Drawn]) {
        self.seen.clear();
        self.seen.extend(drawn.iter().filter_map(|(n, r, draws)| Some(Seen { kind: layout.placed.get(*n)?.kind, r: *r, empty: draws.is_empty() })));
    }

    /// What lies over the components: outlines, guides, the hint and the open menu.
    pub fn frame(&mut self, layout: &Layout, cx: &Ctx, mode: Mode) -> Vec<Draw> {
        (self.mode, self.size) = (mode, cx.size);
        let here = |k: &Kind| layout.placed.iter().any(|p| p.kind == *k);
        self.selected.retain(here);
        if matches!(self.menu, Some(Menu::Of(k, _)) if !here(&k)) {
            self.menu = None;
        }

        let mut top = Ui::new(cx);
        let moving = matches!(self.drag, Some(Drag::Move { moved: true, .. }));
        if !moving {
            // Out of the way while something may be put where it lies.
            self.hint(&mut top);
        }
        match self.menu {
            Some(Menu::Of(kind, at)) => {
                if let Some(p) = layout.placed.iter().find(|p| p.kind == kind) {
                    settings(&mut top, p, at);
                }
            }
            Some(Menu::Add) => add(&mut top, layout),
            None => {}
        }
        let Ui { draws, hits, .. } = top;
        self.hits = hits;

        let mut ui: Ui<'_, Hit> = Ui::new(cx);
        let over = match self.drag {
            None if kit::at(&self.hits, cx.mouse).is_none() => self.over(cx.mouse),
            _ => None,
        };
        for s in &self.seen {
            if s.empty && mode == Mode::Full {
                ui.rect(s.r, 4.0, 0x800A_0A0C);
                ui.line(s.r, s.kind.name(), medium(DEFAULT_SIZE), kit::DIM, Align::Middle);
            }
            if self.selected.contains(&s.kind) && !(s.empty && mode == Mode::Chat) {
                outline(&mut ui, s.r, 1.5, cx.accent);
            } else if over == Some(s.kind) {
                outline(&mut ui, s.r, 1.0, HOVERED);
            }
        }
        let guide = fade(cx.accent, 0.8);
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
        const WORDS: &str = "Drag elements. Right-click one for its settings.";
        let font = medium(15);
        let full = self.mode == Mode::Full;
        let words = ui.width(WORDS, font).ceil();
        let plus = ui.button_width("Add element", Some("plus"));
        let done = ui.button_width("Done", None);
        let w = 16.0 + words + 10.0 + plus + if full { 10.0 + done } else { 0.0 } + 8.0;
        let r = [(ui.cx.size[0] - 16.0 - w).max(0.0), ui.cx.size[1] - 64.0 - 52.0, w, 52.0];
        ui.rect(r, 12.0, kit::GLASS);
        ui.hit(r, Hit::Plate);
        ui.block(matches!(self.menu, Some(Menu::Of(_, at)) if inside([at[0], at[1], MENU[0], MENU[1]], ui.cx.mouse)));
        ui.line([r[0] + 16.0, r[1], words + 1.0, r[3]], WORDS, font, kit::DIM, Align::Left);
        ui.button([r[0] + 26.0 + words, r[1] + 8.0, plus, 36.0], "Add element", Some("plus"), Look::Plain, Hit::OpenAdd);
        if full {
            ui.button([r[0] + 36.0 + words + plus, r[1] + 8.0, done, 36.0], "Done", None, Look::Main, Hit::Done);
        }
        ui.block(false);
    }

    /// The component under `p`, the topmost first.
    fn over(&self, p: [f32; 2]) -> Option<Kind> {
        self.seen.iter().rev().find(|s| inside(s.r, p) && !(s.empty && self.mode == Mode::Chat)).map(|s| s.kind)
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
            (Some(kind), 0 | 1) => {
                // One of several selected takes the others along.
                if !self.selected.contains(&kind) {
                    self.selected = vec![kind];
                }
                if button == 0 {
                    let start = self.seen.iter().filter(|s| self.selected.contains(&s.kind)).map(|s| (s.kind, s.r)).collect();
                    self.drag = Some(Drag::Move { from: p, start, moved: false });
                } else {
                    self.menu = Some(Menu::Of(kind, self.beside(kind)));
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

    /// Where a component's settings open: under its middle, over it when there is no room.
    fn beside(&self, kind: Kind) -> [f32; 2] {
        let r = self.seen.iter().find(|s| s.kind == kind).map_or([0.0; 4], |s| s.r);
        let under = r[1] + r[3] + 8.0;
        let y = if under + MENU[1] > self.size[1] - MARGIN { r[1] - MENU[1] - 8.0 } else { under };
        let fit = |v: f32, i: usize| v.clamp(MARGIN, (self.size[i] - MENU[i] - MARGIN).max(MARGIN)).round();
        [fit(r[0] + (r[2] - MENU[0]) / 2.0, 0), fit(y, 1)]
    }

    fn act(&mut self, layout: &mut Layout, hit: Hit, r: Rect, p: [f32; 2]) {
        match hit {
            Hit::Plate => {}
            Hit::OpenAdd => self.menu = if self.menu == Some(Menu::Add) { None } else { Some(Menu::Add) },
            Hit::Done => self.done = true,
            Hit::Add(kind) => {
                self.menu = None;
                if layout.of(kind).is_none() {
                    layout.placed.push(Placed::new(kind, [0.5, 0.5], [0.0, self.free()]));
                    self.selected = vec![kind];
                    self.dirty = true;
                }
            }
            Hit::Size(kind) => {
                self.drag = Some(Drag::Size(kind, r));
                self.resize(layout, kind, r, p);
            }
            Hit::Background(kind) => {
                if let Some(c) = layout.of(kind) {
                    c.background = !c.background;
                    self.dirty = true;
                }
            }
            Hit::Reset(kind) => {
                self.menu = None;
                if let Some(c) = layout.of(kind) {
                    // What isn't on the screen from the start has no place to go back to.
                    let home = Layout::default().of(kind).copied();
                    *c = home.unwrap_or_else(|| Placed::new(kind, [c.ax, c.ay], [c.dx, c.dy]));
                    self.dirty = true;
                }
            }
            Hit::Remove(kind) => {
                self.menu = None;
                self.remove(layout, &[kind]);
            }
        }
    }

    /// How far under the middle a new component goes: past the crosshair, and past what was added there before.
    fn free(&self) -> f32 {
        let [x, y] = self.size.map(|v| v / 2.0);
        let mut down = 48.0;
        while down < y - 60.0 && self.seen.iter().any(|s| inside(s.r, [x, y + down])) {
            down += 34.0;
        }
        down
    }

    fn remove(&mut self, layout: &mut Layout, kinds: &[Kind]) {
        let before = layout.placed.len();
        layout.placed.retain(|p| !kinds.contains(&p.kind));
        self.seen.retain(|s| !kinds.contains(&s.kind));
        self.selected.retain(|k| !kinds.contains(k));
        self.dirty |= layout.placed.len() != before;
    }

    fn resize(&mut self, layout: &mut Layout, kind: Kind, track: Rect, p: [f32; 2]) {
        let (low, high) = (f32::from(*SIZES.start()), f32::from(*SIZES.end()));
        let size = (low + ((p[0] - track[0]) / track[2]).clamp(0.0, 1.0) * (high - low)).round() as u8;
        if let Some(c) = layout.of(kind).filter(|c| c.size != size) {
            c.size = size;
            self.dirty = true;
        }
    }

    /// The pointer moved with a button held; `free` (Shift) drags without snapping.
    pub fn drag(&mut self, layout: &mut Layout, p: [f32; 2], free: bool) -> Outcome {
        match &mut self.drag {
            Some(Drag::Move { from, start, moved }) => {
                let by = [p[0] - from[0], p[1] - from[1]];
                if !*moved && by[0].hypot(by[1]) < SLACK {
                    return USED;
                }
                *moved = true;
                // Lent out and given back: `follow` needs the whole editor.
                let start = std::mem::take(start);
                self.follow(layout, &start, by, free);
                if let Some(Drag::Move { start: kept, .. }) = &mut self.drag {
                    *kept = start;
                }
            }
            Some(Drag::Frame { from, to }) => {
                *to = p;
                let r = between(*from, p);
                self.selected.clear();
                self.selected.extend(self.seen.iter().filter(|s| touch(s.r, r)).map(|s| s.kind));
            }
            Some(Drag::Size(kind, track)) => {
                let (kind, track) = (*kind, *track);
                self.resize(layout, kind, track, p);
            }
            None => return Outcome { used: self.held || self.mode == Mode::Full, close: false },
        }
        USED
    }

    /// The dragged components, `by` from where they were, as one box: kept on the screen, snapped.
    fn follow(&mut self, layout: &mut Layout, start: &[(Kind, Rect)], by: [f32; 2], free: bool) {
        let Some(all) = around(start) else { return };
        self.guides = [None, None];
        let mut at = [0.0; 2];
        for i in 0..2 {
            let room = (self.size[i] - all[i + 2]).max(0.0);
            let raw = (all[i] + by[i]).clamp(0.0, room);
            at[i] = raw;
            if !free {
                // Only what is beside it: lining up with a box on the far side of the screen pulls for nothing.
                let (lo, hi) = (all[1 - i] + by[1 - i] - ABREAST, all[1 - i] + by[1 - i] + all[3 - i] + ABREAST);
                let others = self
                    .seen
                    .iter()
                    .filter(|s| !start.iter().any(|(k, _)| *k == s.kind))
                    .filter(|s| !(s.empty && self.mode == Mode::Chat))
                    .filter(|s| s.r[1 - i] < hi && s.r[1 - i] + s.r[3 - i] > lo);
                if let Some((to, guide)) = snap(raw, all[i + 2], self.size[i], others.map(|s| (s.r[i], s.r[i + 2]))).filter(|(to, _)| (0.0..=room).contains(to)) {
                    at[i] = to;
                    self.guides[i] = Some(guide);
                }
            }
        }
        self.place(layout, start, [at[0] - all[0], at[1] - all[1]]);
    }

    /// Puts each component `by` from its box in `start`.
    fn place(&mut self, layout: &mut Layout, start: &[(Kind, Rect)], by: [f32; 2]) {
        for (kind, r) in start {
            let to = [r[0] + by[0], r[1] + by[1]];
            if let Some(c) = layout.of(*kind) {
                c.put(to, self.size, [r[2], r[3]]);
                self.dirty = true;
            }
            if let Some(s) = self.seen.iter_mut().find(|s| s.kind == *kind) {
                (s.r[0], s.r[1]) = (to[0], to[1]);
            }
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn release(&mut self) -> Outcome {
        self.drag = None;
        self.guides = [None, None];
        Outcome { used: std::mem::take(&mut self.held) || self.mode == Mode::Full, close: false }
    }

    /// Esc closes the open menu, then asks to close. The arrows move what is selected (held ones
    /// repeat) and Delete removes it, but over the chat these are the chat line's.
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
                let gone = std::mem::take(&mut self.selected);
                self.remove(layout, &gone);
            }
            _ => {}
        }
        USED
    }

    fn nudge(&mut self, layout: &mut Layout, by: [f32; 2]) {
        if self.drag.is_some() {
            return;
        }
        let start: Vec<(Kind, Rect)> = self.seen.iter().filter(|s| self.selected.contains(&s.kind)).map(|s| (s.kind, s.r)).collect();
        if let Some(all) = around(&start) {
            let by = [0, 1].map(|i| (all[i] + by[i]).clamp(0.0, (self.size[i] - all[i + 2]).max(0.0)) - all[i]);
            self.place(layout, &start, by);
        }
    }
}

/// Where a box `size` long that begins at `raw` snaps on one axis of the screen (`len`), and where
/// the guide is drawn: the nearest of the margins, the centre, and the other boxes (start, length).
pub(super) fn snap(raw: f32, size: f32, len: f32, others: impl Iterator<Item = (f32, f32)>) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    // `along`: what of the box comes to the guide, its start (0), middle or end (1).
    let mut offer = |guide: f32, along: f32| {
        let to = guide - size * along;
        if (to - raw).abs() <= SNAP && best.is_none_or(|b| (to - raw).abs() < (b.0 - raw).abs()) {
            best = Some((to, guide));
        }
    };
    offer(len / 2.0, 0.5);
    offer(MARGIN, 0.0);
    offer(len - MARGIN, 1.0);
    for (start, long) in others {
        let end = start + long;
        offer(start, 0.0);
        offer(end, 1.0);
        offer(start + long / 2.0, 0.5);
        offer(end + MARGIN, 0.0);
        offer(start - MARGIN, 1.0);
    }
    best
}

fn between(a: [f32; 2], b: [f32; 2]) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]
}

fn touch(a: Rect, b: Rect) -> bool {
    (0..2).all(|i| a[i] < b[i] + b[i + 2] && b[i] < a[i] + a[i + 2])
}

/// The box around all of them.
fn around(boxes: &[(Kind, Rect)]) -> Option<Rect> {
    boxes.iter().map(|(_, r)| *r).reduce(|a, b| {
        let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
        [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
    })
}

/// A thin line around `r`.
fn outline(ui: &mut Ui<'_, Hit>, [x, y, w, h]: Rect, t: f32, color: Argb) {
    ui.rect([x - t, y - t, w + 2.0 * t, t], 0.0, color);
    ui.rect([x - t, y + h, w + 2.0 * t, t], 0.0, color);
    ui.rect([x - t, y, t, h], 0.0, color);
    ui.rect([x + w, y, t, h], 0.0, color);
}

/// A component's settings.
fn settings(ui: &mut Ui<'_, Hit>, p: &Placed, [x, y]: [f32; 2]) {
    let [w, h] = MENU;
    let (left, wide) = (x + 14.0, w - 28.0);
    ui.rect([x, y, w, h], 12.0, kit::POP);
    ui.hit([x, y, w, h], Hit::Plate);
    ui.line([left, y + 12.0, wide, 22.0], p.kind.name(), bold(15), kit::INK, Align::Left);
    ui.line([left, y + 42.0, wide, 24.0], "Text size", medium(15), kit::SOFT, Align::Left);
    ui.line([left, y + 42.0, wide, 24.0], &p.size.to_string(), medium(15), kit::INK, Align::Right);
    let (low, high) = (f32::from(*SIZES.start()), f32::from(*SIZES.end()));
    ui.slider([left, y + 66.0, wide, 16.0], (f32::from(p.size) - low) / (high - low), Hit::Size(p.kind));
    ui.line([left, y + 86.0, wide, 34.0], "Background", medium(15), kit::SOFT, Align::Left);
    ui.switch([left + wide - 30.0, y + 94.0], f32::from(u8::from(p.background)), Hit::Background(p.kind));
    row(ui, [x + 6.0, y + 124.0, w - 12.0, 34.0], "rotate-ccw", "Reset", false, Hit::Reset(p.kind));
    row(ui, [x + 6.0, y + 158.0, w - 12.0, 34.0], "trash-2", "Remove", true, Hit::Remove(p.kind));
}

/// What isn't on the screen, over the hint's button, in as many columns as the height asks for.
fn add(ui: &mut Ui<'_, Hit>, layout: &Layout) {
    const ROW: f32 = 34.0;
    let missing: Vec<Kind> = Kind::ALL.into_iter().filter(|k| !layout.placed.iter().any(|p| p.kind == *k)).collect();
    let bottom = ui.cx.size[1] - 64.0 - 52.0 - 5.0;
    let rows = (((bottom - MARGIN - 12.0) / ROW) as usize).max(1).min(missing.len().max(1));
    let none = "Everything is on the screen";
    let widest = missing.iter().map(|k| ui.width(k.name(), medium(15))).fold(if missing.is_empty() { ui.width(none, medium(15)) } else { 0.0 }, f32::max);
    let col = (widest + 48.0).ceil().max(188.0);
    let size = [col * missing.len().div_ceil(rows).max(1) as f32 + 12.0, rows as f32 * ROW + 12.0];
    let (x, y) = ((ui.cx.size[0] - 16.0 - size[0]).max(0.0), (bottom - size[1]).max(0.0));
    ui.rect([x, y, size[0], size[1]], 12.0, kit::POP);
    ui.hit([x, y, size[0], size[1]], Hit::Plate);
    let cell = |n: usize| [x + 6.0 + (n / rows) as f32 * col, y + 6.0 + (n % rows) as f32 * ROW, col, ROW];
    if missing.is_empty() {
        row(ui, cell(0), "check", none, false, Hit::Plate);
    }
    for (n, kind) in missing.into_iter().enumerate() {
        row(ui, cell(n), "plus", kind.name(), false, Hit::Add(kind));
    }
}

/// A menu's row, as the kit's menus have them.
fn row(ui: &mut Ui<'_, Hit>, r: Rect, icon: &'static str, text: &str, bad: bool, hit: Hit) {
    if hit != Hit::Plate && ui.hover(r) {
        ui.rect(r, 7.0, kit::S3);
    }
    ui.icon(icon, [r[0] + 10.0, r[1] + 8.5], 17.0, if bad { kit::BAD } else { kit::DIM });
    ui.line([r[0] + 37.0, r[1], r[2] - 45.0, r[3]], text, medium(15), if bad { kit::BAD } else { kit::INK }, Align::Left);
    ui.hit(r, hit);
}
