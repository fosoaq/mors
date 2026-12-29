//! What each element shows: its size and draws from its own top left, in design pixels at the
//! text size the player gave it.

use super::{
    BORDER, COLOR, DEFAULT_SIZE, Element, FILL, Facts, Held, Kind, LABELS, LAYOUT, Motion, PADDING, SAMPLES, Stats,
    TunnelHud,
};
use crate::{
    kit::{self, Argb, Ctx, Draw, Font, Rect, Spring, bold, fade, medium},
    lang::{is_russian, tr, trf, trn},
    paint,
    registry::NoticeKind,
};
use std::{cell::RefCell, collections::HashMap};

/// The plate under everything, without its opacity.
const PLATE: Argb = 0x0011_1112;
/// The hairline around a plate.
pub(super) const EDGE: Argb = 0x16FF_FFFF;
const VALUE: Argb = 0xFFFF_FFFF;
const UNIT: Argb = 0xFF99_9999;
const DOT: Argb = 0x47FF_FFFF;
const TRACK: Argb = 0xFF3A_3A42;
/// The dots a panel is moved by: how wide their place is at the default text size.
pub(super) const GRIP: f32 = 16.0;
const GREEN: Argb = 0xFF3D_DC84;
const YELLOW: Argb = 0xFFFF_C940;
const RED: Argb = 0xFFFF_5252;

/// How wide the words that never change are (module names, key caps): measured once, and again
/// only when the screen or the font changes.
#[derive(Debug, Default)]
pub(super) struct Widths(RefCell<Known>);

#[derive(Debug, Default)]
struct Known {
    screen: [f32; 2],
    /// One word's width, asked every frame: another answer means another font or scale.
    probe: f32,
    russian: bool,
    of: HashMap<(String, Font), f32>,
}

impl Widths {
    pub(super) fn check(&self, cx: &Ctx) {
        let probe = (cx.width)("Mors", medium(DEFAULT_SIZE));
        let russian = is_russian();
        let mut k = self.0.borrow_mut();
        if k.screen != cx.size || k.probe != probe || k.russian != russian {
            *k = Known { screen: cx.size, probe, russian, of: HashMap::new() };
        }
    }

    fn of(&self, text: &str, font: Font, cx: &Ctx) -> f32 {
        let mut k = self.0.borrow_mut();
        if let Some(&w) = k.of.get(&(text.to_owned(), font)) {
            return w;
        }
        let w = (cx.width)(text, font);
        k.of.insert((text.to_owned(), font), w);
        w
    }
}

/// An element's size, draws and where its components are in it, from its own top left.
pub(super) struct Made {
    pub size: [f32; 2],
    pub draws: Vec<Draw>,
    pub chips: Vec<(Kind, Rect)>,
    pub grip: f32,
}

/// What a piece of a field's line is, which says how it looks.
#[derive(Clone, Copy)]
enum Tone {
    /// What the field tells: bold, in the element's colour.
    Value,
    /// A unit or a name for it: grey, and left out when units are off.
    Unit,
    /// Told too, but second to the value: grey.
    Soft,
    /// Bold in a colour that means something.
    Is(Argb),
}

type Segs = Vec<(String, Tone)>;

/// An element being laid out.
struct Part<'a> {
    cx: &'a Ctx<'a>,
    known: &'a Widths,
    e: &'a Element,
    facts: &'a Facts,
    stats: &'a Stats,
    motion: &'a mut Motion,
    held: Option<Held>,
    grip: f32,
    font: Font,
    /// Everything that isn't text grows with it.
    k: f32,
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

    fn strong(&self) -> Font {
        bold(self.font.size)
    }

    fn width(&self, text: &str) -> f32 {
        (self.cx.width)(text, self.font)
    }

    fn rect(&mut self, r: Rect, radius: f32, color: Argb) {
        self.out.push(Draw::Rect { r, radius, color });
    }

    fn fill(&self) -> Argb {
        let alpha = match self.e.get(&FILL) {
            "solid" => 0xEB,
            "light" => 0x6B,
            _ => 0x9E,
        };
        alpha << 24 | PLATE
    }

    /// The background of a part, with its hairline.
    fn plate(&mut self, r: Rect, radius: f32) {
        if !self.e.background {
            return;
        }
        let color = self.fill();
        self.backed(r, radius, color, 1.0);
        if self.e.get(&BORDER) == "on" {
            self.out.push(Draw::Outline { r, radius, width: self.px(1.0).max(1.0), color: EDGE });
        }
    }

    /// A rounded rect over the blurred world.
    fn backed(&mut self, r: Rect, radius: f32, color: Argb, alpha: f32) {
        self.out.push(Draw::Frost { r, radius, alpha });
        self.rect(r, radius, color);
    }

    /// Where an element of this size will stand.
    fn origin(&self, size: [f32; 2]) -> [f32; 2] {
        let at = self.e.at(self.cx.size, size);
        [0, 1].map(|i| at[i].clamp(0.0, (self.cx.size[i] - size[i]).max(0.0)).round())
    }

    fn text_in(&mut self, at: [f32; 2], text: String, font: Font, color: Argb) {
        self.out.push(Draw::Type { at, text, size: f32::from(font.size), weight: font.weight, color });
    }

    fn text(&mut self, at: [f32; 2], text: String, color: Argb) {
        self.text_in(at, text, self.font, color);
    }

    /// The element's colour at `x`, the screen's way across.
    fn ink(&self, x: f32) -> Argb {
        match self.e.get(&COLOR) {
            "accent" => self.cx.accent,
            "rainbow" => rainbow(self.cx.now_ms, x),
            _ => VALUE,
        }
    }

    /// What a field tells; none when there is nothing to.
    fn segs(&self, kind: Kind) -> Option<Segs> {
        use Tone::{Is, Soft, Unit, Value};
        let f = self.facts;
        let value = |t: String| (t, Value);
        let unit = |t: &str| (t.to_owned(), Unit);
        let get = |k: &str, d: &'static str| self.e.opt(k, d) == d;
        Some(match kind {
            Kind::Fps => vec![value(f.fps.to_string()), unit("fps")],
            Kind::Ping => match f.ping {
                Some(ms) => {
                    let tone = if !get("ping.colors", "on") {
                        Value
                    } else {
                        Is(if ms <= 80 {
                            GREEN
                        } else if ms <= 150 {
                            YELLOW
                        } else {
                            RED
                        })
                    };
                    vec![(ms.to_string(), tone), unit(&tr("ms"))]
                }
                None => vec![value("–".into()), unit(&tr("ms"))],
            },
            Kind::Name if f.name.is_empty() => return None,
            Kind::Name => vec![value(f.name.clone())],
            Kind::Server => {
                let at = f.server.clone().unwrap_or_else(|| tr("Singleplayer").into_owned());
                let at = match at.rsplit_once(':') {
                    Some((host, port)) if !get("server.port", "on") && port.parse::<u16>().is_ok() => host.to_owned(),
                    _ => at,
                };
                vec![value(at)]
            }
            Kind::Coords => {
                let Some([x, y, z]) = f.pos else { return Some(vec![unit("XYZ"), value("–".into())]) };
                let mut segs = vec![unit("XYZ"), value(format!("{}, {}, {}", block(x), block(y), block(z)))];
                // The other side of a portal: an eighth or eight times.
                let times = match f.dim.as_str() {
                    "minecraft:overworld" => Some(0.125),
                    "minecraft:the_nether" => Some(8.0),
                    _ => None,
                };
                if let Some(t) = times.filter(|_| get("coords.other", "on")) {
                    segs.push((format!("{}, {}", block(x * t), block(z * t)), Soft));
                }
                segs
            }
            Kind::Speed if self.e.opt("speed.unit", "bps") == "kmh" => {
                vec![value(format!("{:.1}", f.speed * 3.6)), unit(&tr("km/h"))]
            }
            Kind::Speed => vec![value(format!("{:.1}", f.speed)), unit(&tr("b/s"))],
            Kind::Facing => vec![value(tr(facing(f.yaw)).into_owned())],
            Kind::Rotation => {
                let yaw = (f.yaw + 180.0).rem_euclid(360.0) - 180.0;
                vec![value(format!("{yaw:.1}")), unit(&tr("yaw")), value(format!("{:.1}", f.pitch)), unit(&tr("pitch"))]
            }
            Kind::Biome if f.biome.is_empty() => return None,
            Kind::Biome => vec![value(pretty(&f.biome))],
            Kind::Weather => {
                vec![value(tr(["Clear|weather", "Rain", "Thunder"][usize::from(f.weather?.min(2))]).into_owned())]
            }
            Kind::Clock if f.clock.is_empty() => return None,
            Kind::Clock => match (self.e.opt("clock.hours", "24"), f.clock.split_once(':')) {
                ("12", Some((h, m))) => {
                    let h: u32 = h.parse().ok()?;
                    vec![value(format!("{}:{m}", (h + 11) % 12 + 1)), unit(if h < 12 { "am" } else { "pm" })]
                }
                _ => vec![value(f.clock.clone())],
            },
            Kind::WorldTime => {
                let t = f.day_time?;
                if self.e.opt("worldtime.as", "clock") == "day" {
                    vec![unit(&tr("day")), value((t.div_euclid(24000) + 1).to_string())]
                } else {
                    // Tick 0 is six in the morning.
                    let t = (t + 6000).rem_euclid(24000);
                    vec![value(format!("{:02}:{:02}", t / 1000, t % 1000 * 60 / 1000))]
                }
            }
            Kind::Session => {
                let s = f.session;
                let time = if s >= 3600 {
                    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
                } else {
                    format!("{}:{:02}", s / 60, s % 60)
                };
                vec![value(time), unit(&tr("played"))]
            }
            Kind::Tps => match f.tps {
                Some(t) => {
                    let tone = if !get("tps.colors", "on") || t >= 18.0 {
                        Value
                    } else if t >= 14.0 {
                        Is(YELLOW)
                    } else {
                        Is(RED)
                    };
                    vec![(format!("{t:.1}"), tone), unit("tps")]
                }
                None => vec![value("–".into()), unit("tps")],
            },
            Kind::Players => vec![value(f.players?.to_string()), unit(&tr("online"))],
            Kind::Brand => vec![value(f.brand.clone()?)],
            Kind::GameMode if f.game_mode.is_empty() => return None,
            Kind::GameMode => vec![value(tr(f.game_mode).into_owned())],
            Kind::Cps => {
                vec![value(format!("{} | {}", self.stats.clicks[0].len(), self.stats.clicks[1].len())), unit("cps")]
            }
            Kind::Durability => {
                let (item, wears) = match f.held.as_ref() {
                    Some((i, w)) => (f.held_name.as_deref().unwrap_or(i.as_str()), *w),
                    None if f.preview => ("minecraft:diamond_pickaxe", Some((0.8, 1240))),
                    None => return None,
                };
                let mut segs = Vec::new();
                if get("durability.name", "on") {
                    segs.push((pretty(item), Value));
                }
                if let Some((share, uses)) = wears {
                    segs.push((uses.to_string(), Is(wear(share))));
                }
                if segs.is_empty() {
                    return None;
                }
                segs
            }
            Kind::Totems => vec![value(f.totems.to_string()), (trn(f.totems as usize, "totem", "totems"), Unit)],
            Kind::Counter => {
                let which = self.e.opt("counter.item", "held");
                let (id, label) = match which {
                    "held" => {
                        let id = f.held.as_ref()?.0.clone();
                        let label = pretty(f.held_name.as_deref().unwrap_or(&id));
                        (id, label)
                    }
                    other => {
                        let shown = Kind::Counter
                            .choices()
                            .first()
                            .and_then(|c| c.values.iter().find(|(v, _)| *v == other).map(|(_, s)| *s));
                        let label = shown.map_or_else(|| pretty(other), |s| tr(s).into_owned());
                        (format!("minecraft:{other}"), label)
                    }
                };
                let count: u32 = f.stacks.iter().filter(|(i, _)| *i == id).map(|(_, n)| n).sum();
                vec![value(count.to_string()), (label, Soft)]
            }
            Kind::LookingAt => {
                let (block, far) = match f.looking.as_ref() {
                    Some((b, d)) => (b.as_str(), *d),
                    None if f.preview => ("minecraft:stone", 3.2),
                    None => return None,
                };
                let mut segs = vec![value(pretty(block))];
                if get("looking.distance", "on") {
                    segs.push((trf("{d} m", &[("d", &format!("{far:.1}"))]), Soft));
                }
                segs
            }
            Kind::Breaking => {
                let (block, done) = match f.breaking.as_ref() {
                    Some((b, d)) => (b.as_str(), *d),
                    None if f.preview => ("minecraft:stone", 0.65),
                    None => return None,
                };
                vec![(pretty(block), Soft), value(format!("{:.0}%", done.clamp(0.0, 1.0) * 100.0))]
            }
            Kind::Lag => {
                let secs = match f.lag {
                    Some(s) => s,
                    None if f.preview => 4.0,
                    None => return None,
                };
                vec![(trf("Server silent for {s} s", &[("s", &format!("{secs:.1}"))]), Is(RED))]
            }
            Kind::Memory => {
                let mb = f.memory? as f64 / (1024.0 * 1024.0);
                if mb >= 1024.0 {
                    vec![value(format!("{:.1}", mb / 1024.0)), unit(&tr("GB"))]
                } else {
                    vec![value(format!("{mb:.0}")), unit(&tr("MB"))]
                }
            }
            Kind::Music => {
                let track = match f.music.as_deref() {
                    Some(t) => std::borrow::Cow::Borrowed(t),
                    None if f.preview => tr("Track"),
                    None => return None,
                };
                vec![unit(&tr("Playing")), value(kit::elide(&track, self.px(280.0), self.strong(), self.cx.width))]
            }
            _ => return None,
        })
    }

    /// A field's line: its pieces and their widths, and the whole width. A number has the room it
    /// would take if every digit were a zero, so a value that changes does not move what stands
    /// after its field; what is left over stays at the field's end.
    #[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
    fn chip(&self, kind: Kind) -> Option<(Vec<(String, Tone, f32)>, f32)> {
        if kind == Kind::Watermark {
            return Some((Vec::new(), (self.line() / crate::title::LOGO_RATIO).round()));
        }
        let labels = self.e.get(&LABELS) == "on";
        let mut wide = 0.0;
        let mut pieces = Vec::new();
        for (text, tone) in self.segs(kind)? {
            if !labels && matches!(tone, Tone::Unit) {
                continue;
            }
            let font = if matches!(tone, Tone::Value | Tone::Is(_)) { self.strong() } else { self.font };
            let w = (self.cx.width)(&text, font).ceil();
            let number = text.chars().all(|c| c.is_ascii_digit() || " .,:%|−-".contains(c));
            let room = if number {
                let zeros: String = text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
                (self.cx.width)(&zeros, font).ceil().max(w)
            } else {
                w
            };
            if !pieces.is_empty() {
                wide += self.px(5.0);
            }
            wide += room;
            pieces.push((text, tone, w));
        }
        (!pieces.is_empty()).then_some((pieces, wide))
    }

    fn put_chip(&mut self, kind: Kind, pieces: Vec<(String, Tone, f32)>, [x, y]: [f32; 2], left: f32) {
        if kind == Kind::Watermark {
            // The logo alone, as tall as a line of text.
            let (h, w) = (self.line(), (self.line() / crate::title::LOGO_RATIO).round());
            let tint = match self.e.opt("color", "") {
                "" => self.cx.accent,
                _ => self.ink(left + x),
            };
            self.out.push(crate::title::picture(crate::title::LOGO_SMALL, [x, y, w, h], tint));
            return;
        }
        let mut at = x;
        for (text, tone, w) in pieces {
            let (font, color) = match tone {
                Tone::Value => (self.strong(), self.ink(left + at)),
                Tone::Is(c) => (self.strong(), c),
                Tone::Unit | Tone::Soft => (self.font, UNIT),
            };
            self.text_in([at, y], text, font, color);
            at += w + self.px(5.0);
        }
    }

    /// The fields side by side or one under another, on one plate. While it is being edited a
    /// panel of several has its dots at the left, and its fields glide to their places.
    fn panel(&mut self, items: &[Kind]) -> Made {
        let (pad_x, pad_y, gap) = match self.e.get(&PADDING) {
            "compact" => (self.px(7.0), self.px(2.0), self.px(12.0)),
            "roomy" => (self.px(14.0), self.px(8.0), self.px(20.0)),
            _ => (self.px(10.0), self.px(5.0), self.px(16.0)),
        };
        let column = self.e.get(&LAYOUT) == "column" && items.len() > 1;
        let chips: Vec<_> = items.iter().filter_map(|k| self.chip(*k).map(|(p, w)| (*k, p, w))).collect();
        if chips.is_empty() {
            return Made { size: [0.0; 2], draws: Vec::new(), chips: Vec::new(), grip: 0.0 };
        }
        let line = self.line();
        let step = line + self.px(2.0);
        let count = chips.len() as f32;
        let several = self.e.items.len() > 1;
        let grip = if several { (self.px(GRIP) * self.grip).round() } else { 0.0 };
        let size = if column {
            let widest = chips.iter().map(|c| c.2).fold(0.0, f32::max);
            [widest + 2.0 * pad_x + grip, count * step - self.px(2.0) + 2.0 * pad_y]
        } else {
            [chips.iter().map(|c| c.2).sum::<f32>() + gap * (count - 1.0) + 2.0 * pad_x + grip, line + 2.0 * pad_y]
        };
        self.plate([0.0, 0.0, size[0], size[1]], self.px(8.0));
        // Where it will stand, for colours that run across the screen.
        let left = if self.right { self.cx.size[0] - size[0] } else { 0.0 };
        // Each field's place, and where it is from that place while it glides or is carried.
        let mut places = Vec::with_capacity(chips.len());
        let mut fields = Vec::with_capacity(chips.len());
        let mut x = pad_x;
        for (n, (kind, pieces, w)) in chips.into_iter().enumerate() {
            let home = if column {
                let y = pad_y + n as f32 * step;
                let x = if self.right { size[0] - grip - pad_x - w } else { pad_x };
                places.push((kind, [grip, y - self.px(1.0), size[0] - grip, step]));
                [x, y]
            } else {
                if n > 0 {
                    let d = self.px(3.0);
                    self.rect(
                        [x + grip + ((gap - d) / 2.0).round(), ((size[1] - d) / 2.0).round(), d, d],
                        d / 2.0,
                        DOT,
                    );
                    x += gap;
                }
                let from = (x - gap / 2.0).max(0.0);
                let to = (x + w + gap / 2.0).min(size[0] - grip);
                places.push((kind, [from + grip, 0.0, to - from, size[1]]));
                let home = [x, pad_y];
                x += w;
                home
            };
            fields.push((kind, pieces, w, home));
        }
        let carried = self.held.filter(|h| fields.iter().any(|f| f.0 == h.kind));
        // The one carried is drawn over the others.
        fields.sort_by_key(|f| carried.is_some_and(|h| h.kind == f.0));
        let origin = self.origin(size);
        for (kind, pieces, w, home) in fields {
            let at = if let Some(h) = carried.filter(|h| h.kind == kind) {
                let most = [(size[0] - grip - w).max(0.0), (size[1] - line).max(0.0)];
                let at = [0, 1].map(|i| {
                    (h.pointer[i] - h.grab[i] - origin[i] - if i == 0 { grip } else { 0.0 }).clamp(0.0, most[i])
                });
                self.motion.fields.insert((self.e.uid, kind), at.map(Spring::still));
                let lit = fade(self.cx.accent, 0.16);
                self.rect(
                    [at[0] + grip - self.px(5.0), at[1] - self.px(2.0), w + self.px(10.0), line + self.px(4.0)],
                    self.px(5.0),
                    lit,
                );
                at
            } else if several {
                let dt = self.motion.dt;
                let springs = self.motion.fields.entry((self.e.uid, kind)).or_insert_with(|| home.map(Spring::still));
                [0, 1].map(|i| springs[i].step(home[i], 20.0, dt))
            } else {
                home
            };
            self.put_chip(kind, pieces, [(at[0] + grip).round(), at[1].round()], left);
        }
        Made { size, draws: std::mem::take(&mut self.out), chips: places, grip }
    }

    /// The modules that are on, on one plate shaped to their names, with an accent bar along the
    /// outer edge. Corners lying against the screen's edges are square.
    fn modules(&mut self) -> [f32; 2] {
        let facts = self.facts;
        if facts.modules.is_empty() {
            return [0.0; 2];
        }
        let bar = if self.e.opt("modules.bar", "on") == "on" { self.px(2.0) } else { 0.0 };
        let (pad, line) = (self.px(8.0), self.line() + self.px(4.0));
        let strong = self.strong();
        let mut names: Vec<(std::borrow::Cow<'static, str>, f32)> = facts
            .modules
            .iter()
            .map(|n| {
                let shown = tr(n);
                let w = self.known.of(&shown, strong, self.cx).ceil();
                (shown, w)
            })
            .collect();
        if self.e.opt("modules.sort", "length") == "name" {
            names.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        } else {
            names.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        let widest = names.iter().map(|n| n.1).fold(0.0, f32::max) + 2.0 * pad + bar;
        let tall = names.len() as f32 * line;
        let rows: Vec<Rect> = names
            .iter()
            .enumerate()
            .map(|(n, (_, w))| {
                let w = w + 2.0 * pad;
                [if self.right { widest - bar - w } else { bar }, n as f32 * line, w, line]
            })
            .collect();
        let radius = self.px(7.0);
        // The bar is part of the shape: each row reaches to the outer edge.
        let shape: Vec<Rect> = rows
            .iter()
            .map(|r| if self.right { [r[0], r[1], widest - r[0], r[3]] } else { [0.0, r[1], r[0] + r[2], r[3]] })
            .collect();
        let origin = self.origin([widest, tall]);
        let edge = |p: [f32; 2]| (0..2).any(|i| p[i] + origin[i] <= 0.5 || p[i] + origin[i] >= self.cx.size[i] - 0.5);
        if self.e.background {
            for (n, r) in shape.iter().enumerate() {
                // Down into the row it joins, so no notch of sharp world shows between them.
                let up = if n > 0 && shape[n - 1][2] >= r[2] { radius } else { 0.0 };
                let down = if shape.get(n + 1).is_some_and(|next| next[2] >= r[2]) { radius } else { 0.0 };
                self.out.push(Draw::Frost { r: [r[0], r[1] - up, r[2], r[3] + up + down], radius, alpha: 1.0 });
            }
            let points = paint::round(&paint::stack(&shape), |p| if edge(p) { 0.0 } else { radius }, 0.5);
            let color = self.fill();
            self.out.push(Draw::Shape { points, color });
        }
        let count = rows.len();
        for (n, ((name, _), row)) in names.into_iter().zip(rows).enumerate() {
            let color = match self.e.get(&COLOR) {
                "rainbow" => rainbow(self.cx.now_ms, n as f32 * 24.0),
                _ => self.ink(0.0),
            };
            self.text_in([row[0] + pad, row[1] + self.px(2.0)], name.into_owned(), strong, color);
            if bar > 0.0 {
                let color = match self.e.get(&COLOR) {
                    "rainbow" => color,
                    _ => self.cx.accent,
                };
                let (x, outer) = if self.right { (widest - bar, widest) } else { (0.0, 0.0) };
                // Short of a rounded end, which it would stick out of.
                let top = if n == 0 && !edge([outer, 0.0]) { radius / 2.0 } else { 0.0 };
                let foot = if n + 1 == count && !edge([outer, tall]) { radius / 2.0 } else { 0.0 };
                self.rect([x, row[1] + top, bar, line - top - foot], 0.0, color);
            }
        }
        [widest, tall]
    }

    /// Who is watching out of sight, one under another.
    fn vanished(&mut self) -> [f32; 2] {
        let facts = self.facts;
        if facts.vanished.is_empty() {
            return [0.0; 2];
        }
        let (pad_x, pad_y, step, between) = (self.px(10.0), self.px(5.0), self.line() + self.px(2.0), self.px(12.0));
        let strong = self.strong();
        let rows: Vec<(&String, String, Argb, f32, f32)> = facts
            .vanished
            .iter()
            .map(|(name, gone, secs)| {
                let how = tr(if *gone { "vanished" } else { "spectator" });
                let how = match secs {
                    Some(s) => format!("{how} {}:{:02}", s / 60, s % 60),
                    None => how.into_owned(),
                };
                let (a, b) = ((self.cx.width)(name, strong).ceil(), self.width(&how).ceil());
                (name, how, if *gone { RED } else { YELLOW }, a, b)
            })
            .collect();
        let names = rows.iter().map(|r| r.3).fold(0.0, f32::max);
        let hows = rows.iter().map(|r| r.4).fold(0.0, f32::max);
        let dot = self.px(5.0);
        let from = pad_x + dot + self.px(6.0);
        let size = [from + names + between + hows + pad_x, rows.len() as f32 * step - self.px(2.0) + 2.0 * pad_y];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(8.0));
        for (n, (name, how, color, _, b)) in rows.into_iter().enumerate() {
            let y = pad_y + n as f32 * step;
            self.rect([pad_x, y + ((self.line() - dot) / 2.0).round(), dot, dot], dot / 2.0, color);
            let ink = self.ink(0.0);
            self.text_in([from, y], name.clone(), strong, ink);
            self.text([size[0] - pad_x - b, y], how, UNIT);
        }
        size
    }

    /// Live Stealth Tunnel status card, customizable from the HUD editor.
    fn stealth_tunnel(&mut self) -> [f32; 2] {
        let sample;
        let info = match &self.facts.stealth_tunnel {
            Some(t) => t,
            None if self.facts.preview => {
                sample = TunnelHud {
                    phase: "Digging",
                    tone: 0,
                    strict: true,
                    target: "HomeBase".into(),
                    dist: Some(120.0),
                    in_nether: true,
                    locked_y: Some(120),
                    segment: (12, 24),
                    queued: 24,
                    sealed: 48,
                    dug: 50,
                    tool_dur: Some((1980, 2031)),
                    shulkers: 3,
                    pause_reason: None,
                };
                &sample
            }
            None => return [0.0; 2],
        };

        let show = |k: &str| self.e.opt(k, "on") == "on";
        let dot_color = match info.tone {
            3 => RED,
            2 => YELLOW,
            1 => 0xFF81_8CF8,
            _ => 0xFF22_D3EE,
        };
        let mode = tr(if info.strict { "STRICT" } else { "RELAXED" });
        let header = format!("{} [{mode}] · {}", tr("Stealth Tunnel"), tr(info.phase));

        let mut lines: Vec<(String, Argb, bool)> = vec![(header, dot_color, true)];

        if show("tunnel.target") {
            let t =
                if info.target.is_empty() { tr("Straight") } else { std::borrow::Cow::Borrowed(info.target.as_str()) };
            let line = match info.dist {
                Some(d) if info.in_nether && show("tunnel.overworld") => trf(
                    "Target: {target}  ({d}m · {ow}m OW)",
                    &[("target", &t), ("d", &format!("{d:.0}")), ("ow", &format!("{:.0}", d * 8.0))],
                ),
                Some(d) => trf("Target: {target}  ({d}m)", &[("target", &t), ("d", &format!("{d:.0}"))]),
                None => trf("Target: {target}", &[("target", &t)]),
            };
            lines.push((line, self.ink(0.0), false));
        }

        let mut stats_parts: Vec<String> = Vec::new();
        if show("tunnel.y") {
            let y = info.locked_y.map_or_else(|| "–".into(), |v| v.to_string());
            stats_parts.push(format!("Y {y}"));
        }
        if show("tunnel.progress") {
            stats_parts.push(trf(
                "Segment {a}/{b}",
                &[("a", &info.segment.0.to_string()), ("b", &info.segment.1.to_string())],
            ));
            stats_parts.push(trf("Unsealed {n}", &[("n", &info.queued.to_string())]));
            stats_parts.push(trf("Sealed {a}/{b}", &[("a", &info.sealed.to_string()), ("b", &info.dug.to_string())]));
        }
        if show("tunnel.pick")
            && let Some((cur, max)) = info.tool_dur
        {
            if cur == u32::MAX {
                stats_parts.push(tr("Pick ∞").into_owned());
            } else {
                stats_parts.push(trf("Pick {cur}/{max}", &[("cur", &cur.to_string()), ("max", &max.to_string())]));
            }
        }
        if show("tunnel.shulkers") && info.shulkers > 0 {
            stats_parts.push(trf("Shulkers {n}", &[("n", &info.shulkers.to_string())]));
        }
        if !stats_parts.is_empty() {
            lines.push((stats_parts.join(" · "), UNIT, false));
        }

        if let Some(reason) = &info.pause_reason {
            lines.push((reason.clone(), RED, false));
        }

        let (pad_x, pad_y, step) = (self.px(10.0), self.px(6.0), self.line() + self.px(2.0));
        let dot = self.px(6.0);
        let strong = self.strong();
        let header_w = dot + self.px(6.0) + (self.cx.width)(&lines[0].0, strong).ceil();
        let body_w = lines.iter().skip(1).map(|(t, _, _)| self.width(t).ceil()).fold(0.0, f32::max);
        let w = header_w.max(body_w) + 2.0 * pad_x;
        let h = lines.len() as f32 * step - self.px(2.0) + 2.0 * pad_y;
        self.plate([0.0, 0.0, w, h], self.px(8.0));

        for (i, (text, color, is_head)) in lines.into_iter().enumerate() {
            let y = pad_y + i as f32 * step;
            if is_head {
                self.rect([pad_x, y + ((self.line() - dot) / 2.0).round(), dot, dot], dot / 2.0, color);
                self.text_in([pad_x + dot + self.px(6.0), y], text, strong, color);
            } else {
                self.text([pad_x, y], text, color);
            }
        }
        [w, h]
    }

    fn notices(&mut self) -> [f32; 2] {
        let facts = self.facts;
        let (from, pad, top, gap) = (self.px(24.0), self.px(10.0), self.px(5.0), self.px(4.0));
        let (row, accent) = (self.line() + 2.0 * top, self.cx.accent);
        let widths: Vec<f32> = facts.notices.iter().map(|(t, ..)| (from + self.width(t) + pad).ceil()).collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        let count = facts.notices.len();
        for (n, ((text, kind, a), w)) in facts.notices.iter().zip(widths).enumerate() {
            let (x, y) = (if self.right { widest - w } else { 0.0 }, n as f32 * (row + gap));
            let color = match kind {
                NoticeKind::Info => kit::SOFT,
                NoticeKind::Good => kit::GOOD,
                NoticeKind::Warn => kit::WARN,
                NoticeKind::Bad => kit::BAD,
            };
            let fill = self.fill();
            if self.e.background {
                let radius = self.px(8.0);
                self.backed([x, y, w, row], radius, fade(fill, *a), *a);
                if self.e.get(&BORDER) == "on" {
                    self.out.push(Draw::Outline {
                        r: [x, y, w, row],
                        radius,
                        width: self.px(1.0).max(1.0),
                        color: fade(EDGE, *a),
                    });
                }
            }
            // A Morse sign: a dash for what is quiet (a module off), a dot for the rest, in the
            // accent for what turned on.
            let (w, h, ink) = match kind {
                NoticeKind::Info => (self.px(8.0), self.px(2.0), color),
                NoticeKind::Good => (self.px(4.0), self.px(4.0), accent),
                _ => (self.px(4.0), self.px(4.0), color),
            };
            self.rect(
                [x + ((from - w) / 2.0).round(), y + ((row - h) / 2.0).round(), w, h],
                if w > h { 0.0 } else { h / 2.0 },
                fade(ink, *a),
            );
            self.text([x + from, y + top], text.clone(), fade(color, *a));
        }
        [widest, (count as f32 * (row + gap) - gap).max(0.0)]
    }

    /// A round plate, you in the middle, ahead up.
    fn radar(&mut self) -> [f32; 2] {
        let range: f32 = self.e.opt("radar.range", "32").parse().unwrap_or(32.0);
        let (side, thin, dot, me) = (self.px(128.0), self.px(1.0).max(1.0), self.px(6.0), self.px(8.0));
        let (half, edge) = (side / 2.0, self.px(6.0));
        self.plate([0.0, 0.0, side, side], half);
        self.rect([half - thin / 2.0, edge, thin, side - 2.0 * edge], 0.0, 0x30FF_FFFF);
        self.rect([edge, half - thin / 2.0, side - 2.0 * edge, thin], 0.0, 0x30FF_FFFF);
        let reach = half - edge;
        let facts = self.facts;
        for (p, kind) in &facts.radar {
            let (x, y) = (p[0] / range * reach, -p[1] / range * reach);
            if x.hypot(y) <= reach {
                let color = [RED, YELLOW, GREEN][usize::from(*kind).min(2)];
                self.rect([half + x - dot / 2.0, half + y - dot / 2.0, dot, dot], dot / 2.0, color);
            }
        }
        self.rect([half - me / 2.0, half - me / 2.0, me, me], me / 2.0, self.cx.accent);
        [side, side]
    }

    /// The sides of the world sliding past a mark in the middle.
    fn compass(&mut self) -> [f32; 2] {
        const SIDES: [(&str, bool, f32); 8] = [
            ("S|compass", true, 0.0),
            ("SW|compass", false, 45.0),
            ("W|compass", true, 90.0),
            ("NW|compass", false, 135.0),
            ("N|compass", true, 180.0),
            ("NE|compass", false, 225.0),
            ("E|compass", true, 270.0),
            ("SE|compass", false, 315.0),
        ];
        /// Degrees seen on each side of the middle.
        const SEEN: f32 = 80.0;
        let (w, h) = (self.px(240.0), self.line() + self.px(10.0));
        self.plate([0.0, 0.0, w, h], self.px(8.0));
        let reach = w / 2.0 - self.px(14.0);
        for (key, cardinal, at) in SIDES {
            let off = (at - self.facts.yaw + 180.0).rem_euclid(360.0) - 180.0;
            if off.abs() > SEEN {
                continue;
            }
            let name = tr(key);
            let font = if cardinal { self.strong() } else { self.font };
            let x = w / 2.0 + off / SEEN * reach - self.known.of(&name, font, self.cx) / 2.0;
            let color = if cardinal { self.ink(x) } else { UNIT };
            // Fading towards the ends.
            let near = 1.0 - (off.abs() / SEEN).powi(3);
            self.text_in([x.round(), self.px(5.0)], name.into_owned(), font, fade(color, near.max(0.15)));
        }
        let (mark, tall) = (self.px(2.0).max(1.0), self.px(4.0));
        self.rect([(w - mark) / 2.0, 0.0, mark, tall], 0.0, self.cx.accent);
        self.rect([(w - mark) / 2.0, h - tall, mark, tall], 0.0, self.cx.accent);
        [w, h]
    }

    /// Effects, one under another on one plate.
    fn potions(&mut self) -> [f32; 2] {
        let facts = self.facts;
        if facts.potions.is_empty() {
            return [0.0; 2];
        }
        let (pad_x, pad_y, step) = (self.px(10.0), self.px(5.0), self.line() + self.px(2.0));
        let strong = self.strong();
        let rows: Vec<(String, String, Argb, f32, f32)> = facts
            .potions
            .iter()
            .map(|(name, secs, level)| {
                let mut text = pretty(name);
                if *level > 1 {
                    text += &format!(" {level}");
                }
                let time = secs.map_or_else(|| "∞".to_owned(), |s| format!("{}:{:02}", s / 60, s % 60));
                let color = if secs.is_some_and(|s| s < 10) { RED } else { VALUE };
                let (a, b) = (self.width(&text).ceil(), (self.cx.width)(&time, strong).ceil());
                (text, time, color, a, b)
            })
            .collect();
        let names = rows.iter().map(|r| r.3).fold(0.0, f32::max);
        let times = rows.iter().map(|r| r.4).fold(0.0, f32::max);
        let size = [names + self.px(12.0) + times + 2.0 * pad_x, rows.len() as f32 * step - self.px(2.0) + 2.0 * pad_y];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(8.0));
        for (n, (name, time, color, _, b)) in rows.into_iter().enumerate() {
            let y = pad_y + n as f32 * step;
            self.text([pad_x, y], name, UNIT);
            let color = if color == VALUE { self.ink(0.0) } else { color };
            self.text_in([size[0] - pad_x - b, y], time, strong, color);
        }
        size
    }

    /// Armor, head to feet: each piece's icon and what is left of it.
    fn armor(&mut self) -> [f32; 2] {
        let facts = self.facts;
        if facts.armor.is_empty() {
            return [0.0; 2];
        }
        let left = self.e.opt("armor.wear", "percent") == "left";
        let (pad, icon, between) = (self.px(8.0), self.line(), self.px(7.0));
        let step = icon + self.px(3.0);
        let strong = self.strong();
        let rows: Vec<(&String, String, Argb, f32)> = facts
            .armor
            .iter()
            .map(|(item, wears)| {
                let (text, color) = match wears {
                    Some((share, uses)) => {
                        (if left { uses.to_string() } else { format!("{:.0}%", share * 100.0) }, wear(*share))
                    }
                    None => ("—".to_owned(), UNIT),
                };
                let w = (self.cx.width)(&text, strong).ceil();
                (item, text, color, w)
            })
            .collect();
        let widest = rows.iter().map(|r| r.3).fold(self.px(36.0), f32::max);
        let size = [icon + between + widest + 2.0 * pad, rows.len() as f32 * step - self.px(3.0) + 2.0 * pad];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(8.0));
        for (n, (item, text, color, _)) in rows.into_iter().enumerate() {
            let y = pad + n as f32 * step;
            self.out.push(Draw::Stack { id: item.clone(), at: [pad, y], size: icon });
            let color = if color == VALUE { self.ink(0.0) } else { color };
            self.text_in([pad + icon + between, y], text, strong, color);
        }
        size
    }

    /// W over A S D, space under them, the mouse's two last; a held one in the accent.
    fn keys(&mut self) -> [f32; 2] {
        let (w, h, gap) = (self.px(40.0), self.px(34.0), self.px(3.0));
        let (all, col, row) = (3.0 * w + 2.0 * gap, w + gap, h + gap);
        let half = (all - gap) / 2.0;
        let font = bold((f32::from(self.font.size) * 14.0 / 16.0).round() as u8);
        let (space, mouse) = (self.e.opt("keys.space", "on") == "on", self.e.opt("keys.mouse", "on") == "on");
        let mouse_y = if space { 3.0 } else { 2.0 } * row;
        let caps: [(&'static str, Rect, bool); 7] = [
            ("W", [col, 0.0, w, h], true),
            ("A", [0.0, row, w, h], true),
            ("S", [col, row, w, h], true),
            ("D", [2.0 * col, row, w, h], true),
            ("Space", [0.0, 2.0 * row, all, h], space),
            ("LMB", [0.0, mouse_y, half, h], mouse),
            ("RMB", [half + gap, mouse_y, half, h], mouse),
        ];
        let cps = self.e.opt("keys.cps", "off") == "on";
        let mut bottom = 0.0f32;
        for (i, (label, r, there)) in caps.into_iter().enumerate() {
            if !there {
                continue;
            }
            bottom = bottom.max(r[1] + r[3]);
            let held = self.facts.keys[i];
            if held {
                self.rect(r, self.px(6.0), self.cx.accent);
            } else {
                self.plate(r, self.px(6.0));
            }
            let color = if held { kit::ON_ACCENT } else { self.ink(r[0]) };
            let y = r[1] + (r[3] - font.line()) / 2.0;
            let label = tr(label);
            if cps && i >= 5 {
                let text = format!("{label} {}", self.stats.clicks[i - 5].len());
                let x = r[0] + (r[2] - (self.cx.width)(&text, font)) / 2.0;
                self.text_in([x.round(), y.round()], text, font, color);
            } else {
                let x = r[0] + (r[2] - self.known.of(&label, font, self.cx)) / 2.0;
                self.text_in([x.round(), y.round()], label.into_owned(), font, color);
            }
        }
        [all, bottom]
    }

    fn target(&mut self) -> [f32; 2] {
        let Some(t) = &self.facts.target else { return [0.0; 2] };
        let (pad, face, bar) = (self.px(8.0), self.px(38.0), self.px(4.0));
        let strong = self.strong();
        let name = kit::elide(&t.name, self.px(220.0), strong, self.cx.width);
        let w = (self.cx.width)(&name, strong).ceil().max(self.px(128.0));
        let x = if t.face.is_some() { pad + face + self.px(10.0) } else { self.px(12.0) };
        let size = [x + w + self.px(12.0), face + 2.0 * pad];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(10.0));
        if let Some(who) = &t.face {
            self.out.push(Draw::Head { who: who.clone(), at: [pad, pad], size: face });
        }
        let under = self.line() + self.px(5.0);
        let y = ((size[1] - under - bar) / 2.0).round();
        let color = self.ink(x);
        self.text_in([x, y], name, strong, color);
        // A mob's most health isn't told: the bar is full at 20, or at what it has if more.
        let share = (t.health / t.health.max(20.0)).clamp(0.0, 1.0);
        self.rect([x, y + under, w, bar], bar / 2.0, TRACK);
        if share > 0.0 {
            self.rect([x, y + under, (w * share).max(bar), bar], bar / 2.0, self.cx.accent);
        }
        size
    }

    /// The 27 slots as the inventory screen lays them.
    fn bag(&mut self) -> [f32; 2] {
        // An icon is 16 pixels of its own: twice that at the default size.
        let (scale, cell, pad) = (2.0 * self.k, self.px(36.0), self.px(5.0));
        let size = [cell * 9.0 + 2.0 * pad, cell * 3.0 + 2.0 * pad];
        self.plate([0.0, 0.0, size[0], size[1]], self.px(10.0));
        let facts = self.facts;
        let strong = self.strong();
        for (i, count) in facts.bag.iter().take(27).enumerate() {
            let Some(count) = count else { continue };
            let (x, y) = (pad + (i % 9) as f32 * cell, pad + (i / 9) as f32 * cell);
            let inset = (cell - 16.0 * scale) / 2.0;
            self.out.push(Draw::Item { at: [x + inset, y + inset], slot: 9 + i, scale });
            if *count > 1 {
                let text = count.to_string();
                let w = (self.cx.width)(&text, strong);
                self.text_in([(x + cell - w - self.px(1.0)).round(), y + cell - self.line()], text, strong, VALUE);
            }
        }
        size
    }

    /// The last quarter minute of frame rates.
    fn graph(&mut self) -> [f32; 2] {
        let (pad, w, h) = (self.px(8.0), self.px(196.0), self.px(70.0));
        self.plate([0.0, 0.0, w, h], self.px(8.0));
        let strong = self.strong();
        let text = self.facts.fps.to_string();
        let tw = (self.cx.width)(&text, strong);
        let color = self.ink(0.0);
        self.text_in([pad, pad - self.px(2.0)], text, strong, color);
        self.text([pad + tw + self.px(5.0), pad - self.px(2.0)], "fps".into(), UNIT);
        let top = pad + self.line();
        let tall = h - top - pad + self.px(2.0);
        let each = (w - 2.0 * pad) / SAMPLES as f32;
        let most = self.stats.fps.iter().copied().max().unwrap_or(0).max(60) as f32;
        let empty = SAMPLES - self.stats.fps.len().min(SAMPLES);
        for (n, fps) in self.stats.fps.iter().enumerate() {
            let bar = (*fps as f32 / most * tall).max(1.0);
            let x = pad + (empty + n) as f32 * each;
            self.out.push(Draw::Rect {
                r: [x, top + tall - bar, (each - 1.0).max(1.0), bar],
                radius: 0.0,
                color: fade(self.cx.accent, 0.85),
            });
        }
        [w, h]
    }
}

fn rainbow(now_ms: u64, x: f32) -> Argb {
    let hue = ((now_ms % 7200) as f32 / 20.0 + x * 0.4).rem_euclid(360.0) / 60.0;
    let (c, m) = (0.55, 0.42);
    let other = c * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let [r, g, b] = match hue as u32 {
        0 => [c, other, 0.0],
        1 => [other, c, 0.0],
        2 => [0.0, c, other],
        3 => [0.0, other, c],
        4 => [other, 0.0, c],
        _ => [c, 0.0, other],
    }
    .map(|v| ((v + m) * 255.0).round() as u32);
    0xFF00_0000 | r << 16 | g << 8 | b
}

pub(super) fn facing(yaw: f32) -> &'static str {
    const NAMES: [&str; 8] = ["South", "South-west", "West", "North-west", "North", "North-east", "East", "South-east"];
    NAMES[((yaw.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

/// An item or effect id as words: `minecraft:diamond_helmet` → `Diamond Helmet`. Already-localized names pass through.
fn pretty(id: &str) -> String {
    if !id.contains(':') && !id.contains('_') {
        return id.to_owned();
    }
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
        VALUE
    } else if left > 0.2 {
        YELLOW
    } else {
        RED
    }
}

/// A block's coordinate, with a real minus sign.
fn block(v: f64) -> String {
    let v = v.floor() as i64;
    if v < 0 { format!("−{}", v.unsigned_abs()) } else { v.to_string() }
}

/// An element's size and its draws; no draws when it has nothing to show now (the size is then
/// its name's, for the editor to show instead). `items`: the ones of it that are not turned off.
#[allow(clippy::too_many_arguments)]
pub(super) fn content(
    e: &Element,
    items: &[Kind],
    facts: &Facts,
    stats: &Stats,
    cx: &Ctx,
    known: &Widths,
    motion: &mut Motion,
    held: Option<Held>,
) -> Made {
    let font = medium(e.size);
    let grip = motion.grip.at.clamp(0.0, 1.0);
    let mut c = Part {
        cx,
        known,
        e,
        facts,
        stats,
        motion,
        held,
        grip,
        font,
        k: f32::from(e.size) / f32::from(DEFAULT_SIZE),
        right: e.right(),
        out: Vec::new(),
    };
    let first = items[0];
    let mut made = if first.field() {
        c.panel(items)
    } else {
        let size = match first {
            Kind::ModuleList => c.modules(),
            Kind::Notices => c.notices(),
            Kind::Vanished => c.vanished(),
            Kind::Radar => c.radar(),
            Kind::Compass => c.compass(),
            Kind::Potions => c.potions(),
            Kind::Armor => c.armor(),
            Kind::Keystrokes => c.keys(),
            Kind::Target => c.target(),
            Kind::Inventory => c.bag(),
            Kind::FpsGraph => c.graph(),
            Kind::StealthTunnel => c.stealth_tunnel(),
            _ => [0.0; 2],
        };
        let chips = vec![(first, [0.0, 0.0, size[0], size[1]])];
        Made { size, draws: std::mem::take(&mut c.out), chips, grip: 0.0 }
    };
    if made.draws.is_empty() {
        let name = tr(if items.len() > 1 { "Panel" } else { first.name() });
        let size = [(known.of(&name, font, cx) + 2.0 * c.px(10.0)).ceil(), c.line() + 2.0 * c.px(5.0)];
        made = Made { size, draws: Vec::new(), chips: vec![(first, [0.0, 0.0, size[0], size[1]])], grip: 0.0 };
    }
    made
}
