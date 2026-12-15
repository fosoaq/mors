//! What each component shows: its size and draws from its own top left, in design pixels at the
//! text size the player gave it.

use super::{Facts, Kind, Placed, DEFAULT_SIZE};
use crate::{
    kit::{self, fade, medium, Argb, Ctx, Draw, Font, Rect},
    registry::NoticeKind,
};
use std::{cell::RefCell, collections::HashMap};

const TEXT: Argb = 0xFFFF_FFFF;
const PLATE: Argb = 0x800A_0A0C;
/// Plates that carry more than a line of text.
const DEEP: Argb = 0x990A_0A0C;
const TRACK: Argb = 0xFF3A_3A42;

/// How wide the words that never change are (module names, key caps): measured once, and again
/// only when the screen or the font changes.
#[derive(Debug, Default)]
pub(super) struct Widths(RefCell<Known>);

#[derive(Debug, Default)]
struct Known {
    screen: [f32; 2],
    /// One word's width, asked every frame: another answer means another font or scale.
    probe: f32,
    of: HashMap<(&'static str, Font), f32>,
}

impl Widths {
    pub(super) fn check(&self, cx: &Ctx) {
        let probe = (cx.width)("Mors", medium(DEFAULT_SIZE));
        let mut k = self.0.borrow_mut();
        if k.screen != cx.size || k.probe != probe {
            *k = Known { screen: cx.size, probe, of: HashMap::new() };
        }
    }

    fn of(&self, text: &'static str, font: Font, cx: &Ctx) -> f32 {
        *self.0.borrow_mut().of.entry((text, font)).or_insert_with(|| (cx.width)(text, font))
    }
}

/// A component being laid out.
struct Part<'a> {
    cx: &'a Ctx<'a>,
    known: &'a Widths,
    font: Font,
    /// Everything that isn't text grows with it.
    k: f32,
    background: bool,
    /// Its lines keep to the right.
    right: bool,
    out: Vec<Draw>,
}

impl Part<'_> {
    /// A length at the default text size as it is at this one.
    fn px(&self, v: f32) -> f32 {
        (v * self.k).round()
    }

    fn line(&self) -> f32 {
        self.font.line()
    }

    fn width(&self, text: &str) -> f32 {
        (self.cx.width)(text, self.font)
    }

    fn rect(&mut self, r: Rect, radius: f32, color: Argb) {
        self.out.push(Draw::Rect { r, radius, color });
    }

    fn plate(&mut self, r: Rect, radius: f32, color: Argb) {
        if self.background {
            self.rect(r, radius, color);
        }
    }

    fn text_in(&mut self, at: [f32; 2], text: String, font: Font, color: Argb, shadow: bool) {
        self.out.push(Draw::Type { at, text, size: f32::from(font.size), weight: font.weight, color, shadow });
    }

    fn text(&mut self, at: [f32; 2], text: String, color: Argb) {
        self.text_in(at, text, self.font, color, true);
    }

    /// One line, its parts side by side.
    fn words(&mut self, parts: impl IntoIterator<Item = (String, Argb)>) -> [f32; 2] {
        let (pad, top, gap) = (self.px(6.0), self.px(3.0), self.px(8.0));
        // The plate lies under the text but is as wide as it.
        let from = self.out.len();
        let mut x = pad;
        for (text, color) in parts {
            let w = self.width(&text);
            self.text([x, top], text, color);
            x += w + gap;
        }
        let size = [(x - gap + pad).ceil(), self.line() + 2.0 * top];
        if self.background {
            self.out.insert(from, Draw::Rect { r: [0.0, 0.0, size[0], size[1]], radius: self.px(4.0), color: PLATE });
        }
        size
    }

    fn word(&mut self, text: String) -> [f32; 2] {
        self.words([(text, TEXT)])
    }

    /// Lines under each other, each on its own plate.
    fn lines(&mut self, rows: Vec<(String, Argb)>) -> [f32; 2] {
        let (pad, line) = (self.px(6.0), self.line());
        let widths: Vec<f32> = rows.iter().map(|(t, _)| (self.width(t) + 2.0 * pad).ceil()).collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        let count = rows.len() as f32;
        for (n, ((text, color), w)) in rows.into_iter().zip(widths).enumerate() {
            let (x, y) = (if self.right { widest - w } else { 0.0 }, n as f32 * line);
            self.plate([x, y, w, line], 0.0, PLATE);
            self.text([x + pad, y], text, color);
        }
        [widest, count * line]
    }

    /// The modules that are on, longest first, with an accent bar along the outer edge.
    fn modules(&mut self, names: &[&'static str]) -> [f32; 2] {
        if names.is_empty() {
            return [0.0; 2];
        }
        let (pad, bar, line) = (self.px(6.0), self.px(2.0), self.line());
        let mut names: Vec<(&'static str, f32)> = names.iter().map(|n| (*n, self.known.of(n, self.font, self.cx).ceil())).collect();
        names.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        let widest = names[0].1 + 2.0 * pad + bar;
        let tall = names.len() as f32 * line;
        self.out.reserve(2 * names.len() + 1);
        for (n, (name, w)) in names.into_iter().enumerate() {
            let (w, y) = (w + 2.0 * pad, n as f32 * line);
            let x = if self.right { widest - bar - w } else { bar };
            self.plate([x, y, w, line], 0.0, PLATE);
            self.text([x + pad, y], name.to_owned(), TEXT);
        }
        self.rect([if self.right { widest - bar } else { 0.0 }, 0.0, bar, tall], 0.0, self.cx.accent);
        [widest, tall]
    }

    fn notices(&mut self, notices: &[(String, NoticeKind, f32)]) -> [f32; 2] {
        let (from, pad, top, gap) = (self.px(24.0), self.px(10.0), self.px(3.0), self.px(4.0));
        let (row, accent) = (self.line() + 2.0 * top, self.cx.accent);
        let widths: Vec<f32> = notices.iter().map(|(t, ..)| (from + self.width(t) + pad).ceil()).collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        for (n, ((text, kind, a), w)) in notices.iter().zip(widths).enumerate() {
            let (x, y) = (if self.right { widest - w } else { 0.0 }, n as f32 * (row + gap));
            let color = match kind {
                NoticeKind::Info => kit::SOFT,
                NoticeKind::Good => kit::GOOD,
                NoticeKind::Warn => kit::WARN,
                NoticeKind::Bad => kit::BAD,
            };
            self.plate([x, y, w, row], self.px(4.0), fade(DEEP, *a));
            // A Morse sign: a dash for what is quiet (a module off), a dot for the rest, in the
            // accent for what turned on.
            let (w, h, ink) = match kind {
                NoticeKind::Info => (self.px(8.0), self.px(2.0), color),
                NoticeKind::Good => (self.px(4.0), self.px(4.0), accent),
                _ => (self.px(4.0), self.px(4.0), color),
            };
            self.rect([x + ((from - w) / 2.0).round(), y + ((row - h) / 2.0).round(), w, h], if w > h { 0.0 } else { h / 2.0 }, fade(ink, *a));
            self.text([x + from, y + top], text.clone(), fade(color, *a));
        }
        [widest, (notices.len() as f32 * (row + gap) - gap).max(0.0)]
    }

    /// A round plate, you in the middle, ahead up.
    fn radar(&mut self, others: &[([f32; 2], u8)]) -> [f32; 2] {
        const RANGE: f32 = 32.0;
        let (side, thin, dot, me) = (self.px(120.0), self.px(1.0).max(1.0), self.px(6.0), self.px(8.0));
        let (half, edge) = (side / 2.0, self.px(6.0));
        self.plate([0.0, 0.0, side, side], half, PLATE);
        self.rect([half - thin / 2.0, edge, thin, side - 2.0 * edge], 0.0, 0x40FF_FFFF);
        self.rect([edge, half - thin / 2.0, side - 2.0 * edge, thin], 0.0, 0x40FF_FFFF);
        let reach = half - edge;
        for (p, kind) in others {
            let (x, y) = (p[0] / RANGE * reach, -p[1] / RANGE * reach);
            if x.hypot(y) <= reach {
                let color = [kit::BAD, kit::WARN, kit::GOOD][usize::from(*kind).min(2)];
                self.rect([half + x - dot / 2.0, half + y - dot / 2.0, dot, dot], dot / 2.0, color);
            }
        }
        self.rect([half - me / 2.0, half - me / 2.0, me, me], me / 2.0, self.cx.accent);
        [side, side]
    }

    /// W over A S D, space under them, the mouse's two last; a held one in the accent.
    fn keys(&mut self, held: [bool; 7]) -> [f32; 2] {
        let (w, h, gap) = (self.px(37.0), self.px(30.0), self.px(3.0));
        let (all, col, row) = (3.0 * w + 2.0 * gap, w + gap, h + gap);
        let half = (all - gap) / 2.0;
        let font = medium((f32::from(self.font.size) * 12.0 / 14.0).round() as u8);
        let caps: [(&'static str, Rect); 7] = [
            ("W", [col, 0.0, w, h]),
            ("A", [0.0, row, w, h]),
            ("S", [col, row, w, h]),
            ("D", [2.0 * col, row, w, h]),
            ("Space", [0.0, 2.0 * row, all, h]),
            ("LMB", [0.0, 3.0 * row, half, h]),
            ("RMB", [half + gap, 3.0 * row, half, h]),
        ];
        for ((label, r), held) in caps.into_iter().zip(held) {
            if held {
                self.rect(r, self.px(4.0), self.cx.accent);
            } else {
                self.plate(r, self.px(4.0), PLATE);
            }
            let x = r[0] + (r[2] - self.known.of(label, font, self.cx)) / 2.0;
            let y = r[1] + (r[3] - font.line()) / 2.0;
            self.text_in([x.round(), y.round()], label.to_owned(), font, if held { kit::ON_ACCENT } else { TEXT }, !held);
        }
        [all, 3.0 * row + h]
    }

    fn target(&mut self, t: &super::Target) -> [f32; 2] {
        let (pad, face, bar) = (self.px(8.0), self.px(36.0), self.px(4.0));
        let name = kit::elide(&t.name, self.px(220.0), self.font, self.cx.width);
        let w = self.width(&name).ceil().max(self.px(120.0));
        let x = if t.face.is_some() { pad + face + self.px(10.0) } else { self.px(12.0) };
        let size = [x + w + self.px(14.0), face + 2.0 * pad];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(9.0), DEEP);
        if let Some(who) = &t.face {
            self.out.push(Draw::Head { who: who.clone(), at: [pad, pad], size: face });
        }
        let under = self.line() + self.px(5.0);
        let y = ((size[1] - under - bar) / 2.0).round();
        self.text([x, y], name, TEXT);
        // A mob's most health isn't told: the bar is full at 20, or at what it has if more.
        let share = (t.health / t.health.max(20.0)).clamp(0.0, 1.0);
        self.rect([x, y + under, w, bar], bar / 2.0, TRACK);
        if share > 0.0 {
            self.rect([x, y + under, (w * share).max(bar), bar], bar / 2.0, self.cx.accent);
        }
        size
    }

    /// The 27 slots as the inventory screen lays them.
    fn bag(&mut self, slots: &[Option<u32>]) -> [f32; 2] {
        // An icon is 16 pixels of its own: twice that at the default size.
        let (scale, cell, pad) = (2.0 * self.k, self.px(36.0), self.px(4.0));
        let size = [cell * 9.0 + 2.0 * pad, cell * 3.0 + 2.0 * pad];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(8.0), PLATE);
        for (i, count) in slots.iter().take(27).enumerate() {
            let Some(count) = count else { continue };
            let (x, y) = (pad + (i % 9) as f32 * cell, pad + (i / 9) as f32 * cell);
            let inset = (cell - 16.0 * scale) / 2.0;
            self.out.push(Draw::Item { at: [x + inset, y + inset], slot: 9 + i, scale });
            if *count > 1 {
                let text = count.to_string();
                let w = self.width(&text);
                self.text([(x + cell - w - self.px(1.0)).round(), y + cell - self.line()], text, TEXT);
            }
        }
        size
    }
}

pub(super) fn facing(yaw: f32) -> &'static str {
    const NAMES: [&str; 8] = ["South", "South-west", "West", "North-west", "North", "North-east", "East", "South-east"];
    NAMES[((yaw.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

/// An item or effect id as words: `minecraft:diamond_helmet` → `Diamond Helmet`.
fn pretty(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for word in id.rsplit(':').next().unwrap_or(id).split('_') {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut c = word.chars();
        out.extend(c.next().into_iter().flat_map(char::to_uppercase));
        out.push_str(c.as_str());
    }
    out
}

/// White while it lasts, then yellow and red as durability goes.
fn wear(left: f32) -> Argb {
    if left > 0.5 {
        TEXT
    } else if left > 0.2 {
        kit::WARN
    } else {
        kit::BAD
    }
}

/// A block's coordinate, with a real minus sign.
fn block(v: f64) -> String {
    let v = v.floor() as i64;
    if v < 0 { format!("−{}", v.unsigned_abs()) } else { v.to_string() }
}

/// A component's size and its draws, from its own top left; no draws when it has nothing to show
/// now (the size is then its name's, for the editor to show instead).
pub(super) fn content(p: &Placed, facts: &Facts, cx: &Ctx, known: &Widths) -> ([f32; 2], Vec<Draw>) {
    let font = medium(p.size);
    let mut c = Part { cx, known, font, k: f32::from(p.size) / f32::from(DEFAULT_SIZE), background: p.background, right: p.right(), out: Vec::new() };
    let size = match p.kind {
        Kind::Watermark => {
            // The logo alone, as tall as a line of text, over a soft shadow.
            let (x, y, h) = (c.px(6.0), c.px(3.0), c.line());
            let w = (h / crate::title::LOGO_RATIO).round();
            let size = [w + 2.0 * x, h + 2.0 * y];
            c.plate([0.0, 0.0, size[0], size[1]], c.px(4.0), PLATE);
            c.out.push(crate::title::picture(crate::title::LOGO_SMALL, [x, y + c.px(1.0), w, h], 0x6000_0000));
            c.out.push(crate::title::picture(crate::title::LOGO_SMALL, [x, y, w, h], cx.accent));
            size
        }
        Kind::ModuleList => c.modules(&facts.modules),
        Kind::Notices => c.notices(&facts.notices),
        Kind::Coords => match facts.pos {
            Some([x, y, z]) => {
                let here = (format!("{}, {}, {}", block(x), block(y), block(z)), TEXT);
                // The other side of a portal: an eighth or eight times.
                let times = match facts.dim.as_str() {
                    "minecraft:overworld" => Some(0.125),
                    "minecraft:the_nether" => Some(8.0),
                    _ => None,
                };
                c.words([here].into_iter().chain(times.map(|t| (format!("{}, {}", block(x * t), block(z * t)), kit::SOFT))))
            }
            None => c.word("–, –, –".into()),
        },
        Kind::Fps => c.word(format!("{} fps", facts.fps)),
        Kind::Ping => c.word(facts.ping.map_or_else(|| "– ms".into(), |p| format!("{p} ms"))),
        Kind::Speed => c.word(format!("{:.1} blocks/s", facts.speed)),
        Kind::Facing => c.word(facing(facts.yaw).into()),
        Kind::Clock if facts.clock.is_empty() => [0.0; 2],
        Kind::Clock => c.word(facts.clock.clone()),
        Kind::Radar => c.radar(&facts.radar),
        Kind::Potions => {
            let rows = facts
                .potions
                .iter()
                .map(|(name, secs, level)| {
                    let mut text = pretty(name);
                    if *level > 1 {
                        text += &format!(" {level}");
                    }
                    if let Some(s) = secs {
                        text += &format!(" {}:{:02}", s / 60, s % 60);
                    }
                    (text, if secs.is_some_and(|s| s < 10) { kit::WARN } else { TEXT })
                })
                .collect();
            c.lines(rows)
        }
        Kind::Armor => {
            let rows = facts
                .armor
                .iter()
                .map(|(item, left)| match left {
                    Some(l) => (format!("{} {:.0}%", pretty(item), l * 100.0), wear(*l)),
                    None => (pretty(item), TEXT),
                })
                .collect();
            c.lines(rows)
        }
        Kind::Durability => match &facts.held {
            Some((item, left)) => c.words([(pretty(item), TEXT)].into_iter().chain(left.map(|l| (l.to_string(), kit::SOFT)))),
            None => [0.0; 2],
        },
        Kind::Totems => c.word(format!("{} {}", facts.totems, if facts.totems == 1 { "totem" } else { "totems" })),
        Kind::Server => c.word(facts.server.clone().unwrap_or_else(|| "Single player".into())),
        Kind::Tps => c.word(facts.tps.map_or_else(|| "– tps".into(), |t| format!("{t:.1} tps"))),
        Kind::Keystrokes => c.keys(facts.keys),
        Kind::Target => facts.target.as_ref().map_or([0.0; 2], |t| c.target(t)),
        Kind::Inventory => c.bag(&facts.bag),
        Kind::Lag => facts.lag.map_or([0.0; 2], |secs| c.words([(format!("Server silent for {secs:.1} s"), kit::BAD)])),
    };
    if c.out.is_empty() {
        let w = known.of(p.kind.name(), font, cx);
        return ([(w + 2.0 * c.px(6.0)).ceil(), c.line() + 2.0 * c.px(3.0)], c.out);
    }
    (size, c.out)
}
