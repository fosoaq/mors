//! The title screen, free of game types: the wordmark, the main buttons, two side panels and the
//! row of small buttons. `frame` lays it out and returns what to draw; `press` answers with what
//! the last frame had under the pointer.
//!
//! Layout and look after Autism's main menu (GPL-3.0-or-later,
//! `autismclient/gui/screen/AutismTitleScreen.java`): five rows under the logo, panels with corner
//! marks at the sides when they fit, small buttons bottom right, everything fading in from a few
//! pixels below, one part after another.

use crate::gui::Draw;

/// What a button asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Singleplayer,
    Multiplayer,
    Options,
    Quit,
    Mods,
    /// Back to the game's own title screen (the module off).
    Vanilla,
}

/// What the panels and corners show.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub player: String,
    pub version: String,
    pub game: String,
    /// Name, modules on, modules.
    pub categories: Vec<(&'static str, usize, usize)>,
}

const MAIN: [(Choice, &str); 4] =
    [(Choice::Singleplayer, "Singleplayer"), (Choice::Multiplayer, "Multiplayer"), (Choice::Options, "Options"), (Choice::Quit, "Quit Game")];
const SMALL: [(Choice, &str); 2] = [(Choice::Mods, "Mods"), (Choice::Vanilla, "Vanilla menu")];
const NOTICE: &str = "Not affiliated with Mojang or Microsoft";

const MARGIN: f32 = 8.0;
/// One part's fade-in.
const INTRO_MS: f32 = 340.0;
/// Not drawn for this long: the screen was left, so the next frame starts the fade-in again.
const AWAY_MS: u64 = 400;
const LINE: f32 = 11.0;
const SHADE: u32 = 0x4000_0000;
const PANEL: u32 = 0xB400_0000;
const BUTTON: u32 = 0xC000_0000;
const HOVER: u32 = 0xE016_1616;
const EDGE: u32 = 0x40FF_FFFF;
const BODY: u32 = 0xFFE6_E6E6;
const MUTED: u32 = 0xFF9A_9A9A;

#[derive(Default)]
pub struct State {
    opened_ms: u64,
    last_ms: Option<u64>,
    hits: Vec<([f32; 4], Choice)>,
}

/// `color` with its alpha times `p`. Never fully clear: the game draws text of alpha 0 solid.
fn fade(color: u32, p: f32) -> u32 {
    let a = ((color >> 24) as f32 * p).round().clamp(4.0, 255.0) as u32;
    (a << 24) | (color & 0x00FF_FFFF)
}

struct Page<'a> {
    out: Vec<Draw>,
    accent: u32,
    elapsed: f32,
    measure: &'a dyn Fn(&str) -> f32,
}

impl Page<'_> {
    /// How far the part that starts `delay` ms in has come (eased), and how far below its place it is.
    fn intro(&self, delay: f32) -> Option<(f32, f32)> {
        let t = ((self.elapsed - delay) / INTRO_MS).min(1.0);
        (t > 0.0).then(|| {
            let p = 1.0 - (1.0 - t).powi(3);
            (p, ((1.0 - p) * 5.0).round())
        })
    }

    fn rect(&mut self, r: [f32; 4], color: u32) {
        self.out.push(Draw::Rect { r, radius: 0.0, color });
    }

    fn text(&mut self, at: [f32; 2], text: &str, color: u32) {
        self.out.push(Draw::Label { at, text: text.to_string(), color, scale: 1.0, shadow: true });
    }

    /// A box with a thin edge and an accent mark in each corner.
    fn panel(&mut self, [x, y, w, h]: [f32; 4], fill: u32, p: f32) {
        self.rect([x, y, w, h], fade(fill, p));
        for r in [[x, y, w, 1.0], [x, y + h - 1.0, w, 1.0], [x, y + 1.0, 1.0, h - 2.0], [x + w - 1.0, y + 1.0, 1.0, h - 2.0]] {
            self.rect(r, fade(EDGE, p));
        }
        let c = fade(self.accent, p);
        for (cx, cy, dx, dy) in [(x, y, 1.0, 1.0), (x + w, y, -1.0, 1.0), (x, y + h, 1.0, -1.0), (x + w, y + h, -1.0, -1.0)] {
            self.rect([f32::min(cx, cx + 5.0 * dx), f32::min(cy, cy + dy), 5.0, 1.0], c);
            self.rect([f32::min(cx, cx + dx), f32::min(cy, cy + 5.0 * dy), 1.0, 5.0], c);
        }
    }

    fn button(&mut self, r: [f32; 4], label: &str, hovered: bool, p: f32) {
        let [x, y, w, h] = r;
        self.panel(r, if hovered { HOVER } else { BUTTON }, p);
        if hovered {
            self.rect([x + 1.0, y + 1.0, 2.0, h - 2.0], fade(self.accent, p));
        }
        let tw = (self.measure)(label);
        let color = if hovered { self.accent } else { BODY };
        self.text([(x + (w - tw) / 2.0).round(), (y + (h - 8.0) / 2.0).round()], label, fade(color, p));
    }
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

impl State {
    /// `screen`: width and height; `accent`: ARGB, opaque.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        [sw, sh]: [f32; 2],
        mouse: [f32; 2],
        accent: u32,
        now_ms: u64,
        panels: bool,
        facts: &Facts,
        measure: &dyn Fn(&str) -> f32,
    ) -> Vec<Draw> {
        if self.last_ms.is_none_or(|l| now_ms.saturating_sub(l) > AWAY_MS) {
            self.opened_ms = now_ms;
        }
        self.last_ms = Some(now_ms);
        self.hits.clear();
        let mut page = Page { out: Vec::new(), accent, elapsed: now_ms.saturating_sub(self.opened_ms) as f32, measure };

        let compact = sh < 320.0;
        let (row_h, gap) = if compact { (18.0, 3.0) } else { (22.0, 5.0) };
        let row_w = if compact { 180.0f32 } else { 220.0 }.min(sw - 2.0 * MARGIN);
        let logo_scale = if compact { 4.0 } else { 6.0 };
        let logo_h = 8.0 * logo_scale;
        let to_rows = if compact { 12.0 } else { 20.0 };
        let stack = logo_h + to_rows + MAIN.len() as f32 * (row_h + gap) - gap;
        let bottom = 40.0;
        let top = ((sh - stack - bottom) / 2.0).max(MARGIN).floor();

        if let Some((p, dy)) = page.intro(0.0) {
            let w = (page.measure)("MORS") * logo_scale;
            let at = [((sw - w) / 2.0).round(), top + dy];
            page.out.push(Draw::Label { at, text: "MORS".into(), color: fade(page.accent, p), scale: logo_scale, shadow: true });
        }

        // The panorama a little darker, so the text reads on snow and sky too.
        page.rect([0.0, 0.0, sw, sh], SHADE);

        let row_x = ((sw - row_w) / 2.0).floor();
        for (n, (choice, label)) in MAIN.into_iter().enumerate() {
            let Some((p, dy)) = page.intro(60.0 + 40.0 * n as f32) else { continue };
            let y = top + logo_h + to_rows + n as f32 * (row_h + gap);
            // Clickable at its resting place from the moment it shows.
            let hit = [row_x, y, row_w, row_h];
            page.button([row_x, y + dy, row_w, row_h], label, inside(hit, mouse), p);
            self.hits.push((hit, choice));
        }

        // The small buttons, bottom right, above the notice.
        let small_h = 16.0;
        let mut right = sw - MARGIN;
        let small_y = sh - small_h - 16.0;
        for (choice, label) in SMALL.into_iter().rev() {
            let w = (page.measure)(label) + 14.0;
            right -= w;
            if let Some((p, dy)) = page.intro(300.0) {
                let hit = [right, small_y, w, small_h];
                page.button([right, small_y + dy, w, small_h], label, inside(hit, mouse), p);
                self.hits.push((hit, choice));
            }
            right -= 4.0;
        }

        if let Some((p, _)) = page.intro(320.0) {
            page.text([2.0, sh - 10.0], &facts.game, fade(MUTED, p));
            let w = (page.measure)(NOTICE);
            page.text([sw - w - 2.0, sh - 10.0], NOTICE, fade(MUTED, p));
        }

        if panels {
            let room = row_x - 2.0 * MARGIN;
            self.side_panels(&mut page, [sw, sh], top, room, facts);
        }
        page.out
    }

    /// Left: who and what. Right: how many modules are on, by category. Only where they fit.
    fn side_panels(&self, page: &mut Page<'_>, [sw, sh]: [f32; 2], top: f32, room: f32, facts: &Facts) {
        let status = [("USER", facts.player.as_str()), ("MORS", facts.version.as_str())];
        let label_w = status.iter().map(|(l, _)| (page.measure)(l)).fold(0.0, f32::max);
        let value_w = status.iter().map(|(_, v)| (page.measure)(v)).fold(0.0, f32::max);
        let status_w = label_w + value_w + 20.0;
        let on: usize = facts.categories.iter().map(|c| c.1).sum();
        let total: usize = facts.categories.iter().map(|c| c.2).sum();
        let head = format!("{on} / {total} on");
        let counts: Vec<String> = facts.categories.iter().map(|c| format!("{}/{}", c.1, c.2)).collect();
        let list_w = facts
            .categories
            .iter()
            .zip(&counts)
            .map(|(c, n)| (page.measure)(c.0) + (page.measure)(n) + 22.0)
            .fold((page.measure)(&head) + 14.0, f32::max)
            .max(80.0);
        let list_h = 20.0 + facts.categories.len() as f32 * LINE + 4.0;
        if status_w <= room
            && let Some((p, dy)) = page.intro(200.0)
        {
            let y = top + dy;
            page.panel([MARGIN, y, status_w, 8.0 + status.len() as f32 * LINE], PANEL, p);
            for (n, (label, value)) in status.into_iter().enumerate() {
                let ly = y + 6.0 + n as f32 * LINE;
                page.text([MARGIN + 6.0, ly], label, fade(page.accent, p));
                page.text([MARGIN + 14.0 + label_w, ly], value, fade(BODY, p));
            }
        }
        if list_w <= room
            && sh >= top + list_h + 40.0
            && let Some((p, dy)) = page.intro(260.0)
        {
            let (x, y) = (sw - MARGIN - list_w, top + dy);
            page.panel([x, y, list_w, list_h], PANEL, p);
            page.text([x + 7.0, y + 7.0], &head, fade(page.accent, p));
            page.rect([x + 5.0, y + 18.0, list_w - 10.0, 1.0], fade(EDGE, p));
            for (n, ((name, here, _), count)) in facts.categories.iter().zip(&counts).enumerate() {
                let ly = y + 22.0 + n as f32 * LINE;
                page.text([x + 7.0, ly], name, fade(BODY, p));
                let color = if *here > 0 { page.accent } else { MUTED };
                let cw = (page.measure)(count);
                page.text([x + list_w - 7.0 - cw, ly], count, fade(color, p));
            }
        }
    }

    /// The button under `at` in the last frame drawn.
    pub fn press(&self, at: [f32; 2]) -> Option<Choice> {
        self.hits.iter().find(|(r, _)| inside(*r, at)).map(|(_, c)| *c)
    }

    /// The centre of a button of the last frame drawn (tests click there).
    pub fn centre(&self, choice: Choice) -> Option<[f32; 2]> {
        self.hits.iter().find(|(_, c)| *c == choice).map(|([x, y, w, h], _)| [x + w / 2.0, y + h / 2.0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(s: &str) -> f32 {
        6.0 * s.chars().count() as f32
    }

    fn facts() -> Facts {
        Facts { player: "Steve".into(), version: "1.0.0".into(), game: "Horizon 26.3".into(), categories: vec![("Combat", 1, 40), ("Client", 3, 9)] }
    }

    fn draw(state: &mut State, size: [f32; 2], now: u64, panels: bool) -> Vec<Draw> {
        state.frame(size, [0.0, 0.0], 0xFF9AA8FF, now, panels, &facts(), &measure)
    }

    fn texts(draws: &[Draw]) -> Vec<String> {
        draws.iter().filter_map(|d| if let Draw::Label { text, .. } = d { Some(text.clone()) } else { None }).collect()
    }

    const ALL: [Choice; 6] = [Choice::Singleplayer, Choice::Multiplayer, Choice::Options, Choice::Quit, Choice::Mods, Choice::Vanilla];

    #[test]
    fn every_button_answers_where_it_is_drawn_at_common_sizes() {
        for size in [[427.0, 240.0], [640.0, 360.0], [960.0, 540.0], [320.0, 240.0]] {
            let mut s = State::default();
            for now in (1000..=2000).step_by(100) {
                draw(&mut s, size, now, true);
            }
            for c in ALL {
                let at = s.centre(c).unwrap_or_else(|| panic!("{c:?} missing at {size:?}"));
                assert_eq!(s.press(at), Some(c), "{c:?} covered at {size:?}");
                assert!(at[0] > 0.0 && at[0] < size[0] && at[1] > 0.0 && at[1] < size[1]);
            }
            assert_eq!(s.press([1.0, 1.0]), None);
        }
    }

    #[test]
    fn nothing_answers_before_it_shows_and_leaving_replays_the_fade_in() {
        let mut s = State::default();
        let mut now = 5000;
        draw(&mut s, [640.0, 360.0], now, true);
        assert!(ALL.iter().all(|c| s.centre(*c).is_none()));
        while now < 6000 {
            now += 16;
            draw(&mut s, [640.0, 360.0], now, true);
        }
        assert!(s.centre(Choice::Quit).is_some());
        draw(&mut s, [640.0, 360.0], now + AWAY_MS + 1, true);
        assert!(s.centre(Choice::Quit).is_none());
    }

    #[test]
    fn side_panels_show_only_when_asked_and_when_they_fit() {
        let shown = |size, panels| {
            let mut s = State::default();
            draw(&mut s, size, 0, panels);
            // Frames close enough together that the fade-in goes on.
            let mut last = Vec::new();
            for now in (100..=1000).step_by(100) {
                last = draw(&mut s, size, now, panels);
            }
            texts(&last)
        };
        assert!(shown([640.0, 360.0], true).iter().any(|t| t == "4 / 49 on"));
        assert!(!shown([640.0, 360.0], false).iter().any(|t| t == "4 / 49 on"));
        assert!(!shown([320.0, 240.0], true).iter().any(|t| t == "4 / 49 on"));
    }
}
