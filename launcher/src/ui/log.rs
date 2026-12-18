//! A log on the Play page (the game's, the mods' build): every line, drawn as it is scrolled to,
//! selected with the mouse and copied with the system's shortcut. The wheel over it first brings
//! the whole log into view, then turns the log.

use super::{Launcher, theme::*};
use gpui::{
    App, Context, DispatchPhase, FollowMode, HighlightStyle, HitboxBehavior, ListAlignment, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, SharedString, StyledText, Window, canvas,
    div, list, point, prelude::*, px, rgb,
};
use mors_launcher::game::Level;
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

/// The lines a log keeps; the file has them all.
const KEPT: usize = 20_000;
const SIZE: f32 = 11.5;
const LINE: f32 = 19.;
/// A pause this long ends one turn of the wheel: the next may go to the other of page and log.
const TURN: Duration = Duration::from_millis(180);

#[derive(Clone)]
struct Line {
    level: Level,
    text: SharedString,
}

/// A place in the shown lines: the line and the byte in it.
type Place = (usize, usize);

#[derive(Clone, Copy, PartialEq, Debug)]
struct Selection {
    from: Place,
    to: Place,
}

impl Selection {
    fn ends(&self) -> (Place, Place) {
        (self.from.min(self.to), self.from.max(self.to))
    }

    /// What of line `i`, `len` bytes long, is selected.
    fn part(&self, i: usize, len: usize) -> Option<Range<usize>> {
        let (a, b) = self.ends();
        if i < a.0 || i > b.0 {
            return None;
        }
        let start = if i == a.0 { a.1 } else { 0 };
        let end = if i == b.0 { b.1 } else { len };
        (start < end).then_some(start..end)
    }
}

/// What a press selects as it is dragged: letters, words (double click), lines (triple click).
#[derive(Clone, Copy, PartialEq)]
enum By {
    Letter,
    Word,
    Line,
}

struct Drag {
    start: (Place, Place),
    by: By,
    at: Point<Pixels>,
}

#[derive(Clone, Copy, PartialEq)]
enum Turns {
    Page,
    Log,
}

/// Which log of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Game,
    Build,
}

pub struct LogPane {
    all: Vec<Line>,
    /// The lines the filter and the search leave; the list draws from them.
    shown: Rc<RefCell<Vec<Line>>>,
    level_of: fn(&str) -> Level,
    floor: Level,
    query: String,
    pub warnings: usize,
    pub errors: usize,
    list: ListState,
    selection: Rc<Cell<Option<Selection>>>,
    drag: Option<Drag>,
    turns: Option<(Turns, Instant)>,
}

impl LogPane {
    pub fn new(level_of: fn(&str) -> Level) -> LogPane {
        let list = ListState::new(0, ListAlignment::Top, px(900.));
        list.set_follow_mode(FollowMode::Tail);
        LogPane {
            all: Vec::new(),
            shown: Default::default(),
            level_of,
            floor: Level::Info,
            query: String::new(),
            warnings: 0,
            errors: 0,
            list,
            selection: Default::default(),
            drag: None,
            turns: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn nothing_shown(&self) -> bool {
        self.shown.borrow().is_empty()
    }

    pub fn following(&self) -> bool {
        self.list.is_following_tail()
    }

    pub fn follow(&mut self, on: bool) {
        if on {
            self.selection.set(None);
            self.list.set_follow_mode(FollowMode::Tail);
        } else {
            self.list.pause_following_tail();
        }
    }

    /// Something is selected (or being): new lines wait, so the text under the pointer stays.
    pub fn held(&self) -> bool {
        self.selection.get().is_some() || self.drag.is_some()
    }

    fn fits(&self, line: &Line) -> bool {
        line.level >= self.floor && (self.query.is_empty() || line.text.to_lowercase().contains(&self.query))
    }

    pub fn clear(&mut self) {
        self.set(Vec::new());
    }

    /// Other lines in place of these.
    pub fn set(&mut self, lines: Vec<String>) {
        self.all.clear();
        (self.warnings, self.errors) = (0, 0);
        self.take(lines);
        self.show_again();
    }

    pub fn push(&mut self, lines: Vec<String>) {
        let was = self.all.len();
        self.take(lines);
        if self.all.len() < was || self.all.len() > KEPT {
            let gone = self.all.len() - KEPT.min(self.all.len());
            let left: usize = self.all[..gone].iter().filter(|l| self.fits(l)).count();
            for line in self.all.drain(..gone) {
                self.warnings -= usize::from(line.level == Level::Warn);
                self.errors -= usize::from(line.level == Level::Error);
            }
            self.let_go(left, was.saturating_sub(gone));
        } else {
            self.let_go(0, was);
        }
    }

    fn take(&mut self, lines: Vec<String>) {
        for text in lines.iter().flat_map(|l| l.lines()) {
            let level = (self.level_of)(text);
            self.warnings += usize::from(level == Level::Warn);
            self.errors += usize::from(level == Level::Error);
            self.all.push(Line { level, text: text.trim_end().to_owned().into() });
        }
    }

    /// The first `gone` shown lines leave, the lines from `new` on come.
    fn let_go(&mut self, gone: usize, new: usize) {
        let fresh: Vec<Line> = self.all[new.min(self.all.len())..].iter().filter(|l| self.fits(l)).cloned().collect();
        let mut shown = self.shown.borrow_mut();
        let gone = gone.min(shown.len());
        if gone > 0 {
            shown.drain(..gone);
            self.list.splice(0..gone, 0);
            self.selection.set(None);
        }
        if !fresh.is_empty() {
            let end = shown.len();
            self.list.splice(end..end, fresh.len());
            shown.extend(fresh);
        }
    }

    pub fn filter(&mut self, floor: Level, query: &str) {
        let query = query.to_lowercase();
        if self.floor != floor || self.query != query {
            (self.floor, self.query) = (floor, query);
            self.show_again();
        }
    }

    fn show_again(&mut self) {
        let shown: Vec<Line> = self.all.iter().filter(|l| self.fits(l)).cloned().collect();
        self.selection.set(None);
        self.drag = None;
        self.list.reset_with_uniform_height(shown.len(), px(LINE));
        *self.shown.borrow_mut() = shown;
        // A new log, and what a search found, open at the newest line.
        self.list.set_follow_mode(FollowMode::Tail);
    }

    pub fn select_all(&mut self) {
        let shown = self.shown.borrow();
        let Some(last) = shown.last() else { return };
        self.selection.set(Some(Selection { from: (0, 0), to: (shown.len() - 1, last.text.len()) }));
        self.list.pause_following_tail();
    }

    /// Takes the selection away; whether there was one.
    pub fn deselect(&mut self) -> bool {
        self.drag = None;
        self.selection.take().is_some()
    }

    pub fn selected(&self) -> Option<String> {
        let s = self.selection.get()?;
        let shown = self.shown.borrow();
        let (a, b) = s.ends();
        let lines = (a.0..=b.0).filter_map(|i| {
            let text = &shown.get(i)?.text;
            Some(s.part(i, text.len()).map_or("", |r| &text[r]))
        });
        Some(lines.collect::<Vec<_>>().join("\n")).filter(|t| !t.is_empty())
    }

    /// What Copy takes: the selection, or with none every line the filter shows.
    pub fn copied(&self) -> String {
        self.selected()
            .unwrap_or_else(|| self.shown.borrow().iter().map(|l| l.text.as_ref()).collect::<Vec<_>>().join("\n"))
    }

    /// The text at `at`: above or below what is in view, its first or last line.
    fn place(&self, at: Point<Pixels>, window: &Window) -> Option<Place> {
        let shown = self.shown.borrow();
        let view = self.list.viewport_bounds();
        let y = at.y.clamp(view.top(), view.bottom() - px(1.));
        let mut i = self.list.logical_scroll_top().item_ix.min(shown.len().checked_sub(1)?);
        let mut row = self.list.bounds_for_item(i)?;
        while row.bottom() <= y && i + 1 < shown.len() {
            let Some(next) = self.list.bounds_for_item(i + 1) else { break };
            (i, row) = (i + 1, next);
        }
        let text = shown[i].text.clone();
        if y > row.bottom() {
            return Some((i, text.len()));
        }
        // Laid out as the row is, so the same letters stand under the pointer.
        let style = gpui::TextStyle { font_family: MONO.into(), ..Default::default() };
        let run = style.to_run(text.len());
        let lines =
            window.text_system().shape_text(text.clone(), px(SIZE), &[run], Some(view.size.width), None).ok()?;
        let inside = point(at.x - row.left(), y - row.top());
        let byte = lines.first()?.closest_index_for_position(inside, px(LINE)).unwrap_or_else(|nearest| nearest);
        Some((i, byte.min(text.len())))
    }

    /// The word or line around `place`.
    fn around(&self, place: Place, by: By) -> (Place, Place) {
        let shown = self.shown.borrow();
        let Some(line) = shown.get(place.0) else { return (place, place) };
        let (a, b) = match by {
            By::Letter => (place.1, place.1),
            By::Line => (0, line.text.len()),
            By::Word => word(&line.text, place.1),
        };
        ((place.0, a), (place.0, b))
    }

    fn press(&mut self, ev: &MouseDownEvent, window: &Window) {
        let Some(place) = self.place(ev.position, window) else { return };
        let by = match ev.click_count {
            0 | 1 => By::Letter,
            2 => By::Word,
            _ => By::Line,
        };
        if let (true, Some(old)) = (ev.modifiers.shift, self.selection.get()) {
            self.drag = Some(Drag { start: (old.from, old.from), by, at: ev.position });
        } else {
            self.selection.set(None);
            self.drag = Some(Drag { start: self.around(place, by), by, at: ev.position });
        }
        self.reach(ev.position, window);
        self.list.pause_following_tail();
    }

    /// The selection from where the press began to `at`.
    fn reach(&mut self, at: Point<Pixels>, window: &Window) {
        let Some(place) = self.place(at, window) else { return };
        let Some(drag) = &mut self.drag else { return };
        drag.at = at;
        let (start, by) = (drag.start, drag.by);
        let here = self.around(place, by);
        let s = if here.0 < start.0 {
            Selection { from: start.1, to: here.0 }
        } else {
            Selection { from: start.0, to: here.1 }
        };
        self.selection.set((s.from != s.to).then_some(s));
    }

    /// Held outside the log, the pointer scrolls it, faster the farther it is.
    fn pull(&mut self, window: &Window) {
        let Some(at) = self.drag.as_ref().map(|d| d.at) else { return };
        let view = self.list.viewport_bounds();
        let by = if at.y < view.top() {
            at.y - view.top()
        } else if at.y > view.bottom() {
            at.y - view.bottom()
        } else {
            return;
        };
        self.list.scroll_by(by.clamp(px(-60.), px(60.)) * 0.5);
        self.reach(at, window);
    }

    fn at_top(&self) -> bool {
        let top = self.list.logical_scroll_top();
        top.item_ix == 0 && top.offset_in_item <= px(0.5)
    }
}

/// The word of `text` around byte `at`: letters, digits and what joins them in paths and names; or
/// the one sign there.
fn word(text: &str, at: usize) -> (usize, usize) {
    let joins = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let at = if at < text.len() { at } else { text.char_indices().last().map_or(0, |(i, _)| i) };
    let Some(c) = text[at..].chars().next() else { return (0, 0) };
    if !joins(c) {
        return (at, at + c.len_utf8());
    }
    let start = text[..at].char_indices().rev().take_while(|(_, c)| joins(*c)).last().map_or(at, |(i, _)| i);
    let end = text[at..].char_indices().find(|(_, c)| !joins(*c)).map_or(text.len(), |(i, _)| at + i);
    (start, end)
}

impl Launcher {
    pub fn pane(&mut self, which: Which) -> &mut LogPane {
        match which {
            Which::Game => &mut self.log,
            Which::Build => &mut self.nb.pane,
        }
    }

    /// The log on the screen now, if one is.
    pub fn open_pane(&mut self) -> Option<&mut LogPane> {
        if self.page != super::Page::Play || self.settings_open {
            return None;
        }
        match self.play_tab {
            super::PlayTab::Shots => None,
            super::PlayTab::Log => Some(self.pane(Which::Game)),
            super::PlayTab::Build => Some(self.pane(Which::Build)),
        }
    }

    /// The wheel over a log. A turn goes whole to the page or whole to the log: down, to the page
    /// until it shows all of the log; up, to the log until its first line.
    fn turn(&mut self, which: Which, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let by = ev.delta.pixel_delta(px(20.)).y;
        if by == px(0.) {
            return;
        }
        let (at, max) = (self.page_scroll.offset(), self.page_scroll.max_offset().y);
        let whole = at.y <= px(1.) - max;
        let pane = self.pane(which);
        let target = match pane.turns {
            Some((target, last)) if last.elapsed() < TURN => target,
            _ if !whole || (by > px(0.) && pane.at_top()) => Turns::Page,
            _ => Turns::Log,
        };
        pane.turns = Some((target, Instant::now()));
        match target {
            Turns::Log => pane.list.scroll_by(-by),
            Turns::Page => self.page_scroll.set_offset(point(at.x, (at.y + by).clamp(-max, px(0.)))),
        }
        cx.notify();
    }

    /// The log itself: `height` points tall, `empty` in place of no lines.
    pub fn log_panel(
        &mut self,
        which: Which,
        height: f32,
        empty: SharedString,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let me = cx.entity();
        let pane = self.pane(which);
        let (shown, selection, state) = (pane.shown.clone(), pane.selection.clone(), pane.list.clone());
        let nothing = pane.nothing_shown();
        let lines = list(state, move |i, _, _| {
            let shown = shown.borrow();
            let Some(line) = shown.get(i) else { return div().into_any_element() };
            let color = match line.level {
                Level::Error => BAD,
                Level::Warn => WARN,
                Level::Info => DIM,
            };
            let part = selection.get().and_then(|s| s.part(i, line.text.len()));
            let marked = part.map(|r| {
                (
                    r,
                    HighlightStyle {
                        color: Some(rgb(INK).into()),
                        background_color: Some(dim_rgba(ACCENT, 0x50).into()),
                        ..Default::default()
                    },
                )
            });
            div()
                .w_full()
                .min_h(px(LINE))
                .text_color(rgb(color))
                .child(StyledText::new(line.text.clone()).with_highlights(marked))
                .into_any_element()
        });
        // Over the window, not only the log: a selection goes on past the log's edge, and the
        // wheel is taken before the page and the list see it.
        let watch = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let who = me.clone();
                window.on_mouse_event(move |ev: &ScrollEvent, phase, window: &mut Window, cx: &mut App| {
                    if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                        who.update(cx, |this, cx| this.turn(which, ev, cx));
                        cx.stop_propagation();
                    }
                });
                let who = me.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window: &mut Window, cx: &mut App| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    who.update(cx, |this, cx| {
                        let pane = this.pane(which);
                        if pane.drag.is_none() {
                            return;
                        }
                        if ev.pressed_button == Some(MouseButton::Left) {
                            pane.reach(ev.position, window);
                        } else {
                            pane.drag = None;
                        }
                        cx.notify();
                    });
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _: &mut Window, cx: &mut App| {
                    if phase == DispatchPhase::Capture {
                        me.update(cx, |this, _| this.pane(which).drag = None);
                    }
                });
            },
        );
        div()
            .id(match which {
                Which::Game => "log",
                Which::Build => "build-log",
            })
            .relative()
            .w_full()
            .h(px(height))
            .flex_none()
            .rounded(px(12.))
            .bg(rgb(S1()))
            .px(px(16.))
            .py(px(12.))
            .font_family(MONO)
            .text_size(px(SIZE))
            .line_height(px(LINE))
            .when(!nothing, |d| d.cursor_text())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.pane(which).press(ev, window);
                    this.pull_while_held(which, window, cx);
                    cx.notify();
                }),
            )
            .child(watch.absolute().top_0().left_0().size_full())
            .when(nothing, |d| d.child(text(12.5, FAINT).font_family(UI).child(empty)))
            .when(!nothing, |d| d.child(lines.size_full()))
            .into_any_element()
    }

    fn pull_while_held(&mut self, which: Which, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let held = this.update_in(cx, |this, window, cx| {
                    let pane = this.pane(which);
                    pane.pull(window);
                    let held = pane.drag.is_some();
                    cx.notify();
                    held
                });
                if !matches!(held, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mors_launcher::game;

    fn pane(lines: &[&str]) -> LogPane {
        let mut p = LogPane::new(game::level);
        p.set(lines.iter().map(|l| l.to_string()).collect());
        p
    }

    fn shown(p: &LogPane) -> Vec<String> {
        p.shown.borrow().iter().map(|l| l.text.to_string()).collect()
    }

    #[test]
    fn a_word_is_a_name_or_a_path_part() {
        assert_eq!(word("at mors_core::a-b.rs x", 5), (3, 12));
        assert_eq!(word("at mors_core::a-b.rs x", 14), (14, 20));
        assert_eq!(word("a: b", 1), (1, 2));
        assert_eq!(word("путь", 8), (0, 8));
        assert_eq!(word("", 0), (0, 0));
    }

    #[test]
    fn a_selection_copies_from_either_end() {
        let p = pane(&["first line", "second", "third one"]);
        p.selection.set(Some(Selection { from: (2, 5), to: (0, 6) }));
        assert_eq!(p.copied(), "line\nsecond\nthird");
        p.selection.set(None);
        assert_eq!(p.copied(), "first line\nsecond\nthird one");
    }

    #[test]
    fn new_lines_pass_the_filter_and_old_ones_leave() {
        let mut p = pane(&["[main/INFO]: a", "[main/WARN]: b"]);
        p.filter(Level::Warn, "");
        p.push(vec!["[main/INFO]: c".into(), "[main/ERROR]: d".into()]);
        assert_eq!(shown(&p), ["[main/WARN]: b", "[main/ERROR]: d"]);
        assert_eq!((p.warnings, p.errors), (1, 1));
        p.push((0..KEPT).map(|i| format!("[main/ERROR]: {i}")).collect());
        assert_eq!(p.all.len(), KEPT);
        assert_eq!((p.warnings, p.errors), (0, KEPT));
        assert_eq!(p.shown.borrow().len(), KEPT);
        assert_eq!(p.list.item_count(), KEPT);
        p.filter(Level::Info, "/error]: 19999");
        assert_eq!(shown(&p), ["[main/ERROR]: 19999"]);
    }
}
