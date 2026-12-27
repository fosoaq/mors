//! The kit every Mors screen is drawn with, free of game types: what can be drawn (`Draw`), the
//! look (colours, type sizes), and the parts screens share (`Ui`: buttons, switches, fields,
//! lists), each drawn and hit-tested in one go, so what is seen and what is clicked never differ.
//!
//! Screens are laid out in design pixels: the screen's own pixels at 1080 lines, times the
//! player's size setting. They do not follow the game's GUI scale; the game side turns them into
//! its units (`Draw::scaled`) and draws text with a face of exactly the size it has on screen.

pub type Argb = u32;
/// `[x, y, width, height]`.
pub type Rect = [f32; 4];

// The look. Graphite, three raised shades instead of borders, one accent.
pub const BG: Argb = 0xF40D_0D10;
/// Panels over the world, which is blurred behind them.
pub const GLASS: Argb = 0xA811_1112;
/// The hairline round a panel.
pub const RIM: Argb = 0x16FF_FFFF;
pub const S1: Argb = 0xFF16_161A;
pub const S2: Argb = 0xFF1F_1F24;
pub const S3: Argb = 0xFF29_292F;
pub const S4: Argb = 0xFF36_363D;
pub const POP: Argb = 0xFF1C_1C21;
pub const HOVER: Argb = 0x12FF_FFFF;
pub const INK: Argb = 0xFFEC_EBE8;
pub const SOFT: Argb = 0xFFB9_B7B2;
pub const DIM: Argb = 0xFF9A_9893;
pub const FAINT: Argb = 0xFF75_736E;
pub const AMBER: Argb = 0xFFFF_9A4D;
pub const ON_ACCENT: Argb = 0xFF14_0B04;
pub const GOOD: Argb = 0xFF7F_CF9C;
pub const WARN: Argb = 0xFFE6_B25E;
pub const BAD: Argb = 0xFFFF_7A70;
pub const SHADE: Argb = 0x8000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Medium,
    Bold,
}

/// Mors' one font, as its files are named (`assets/mors/font`).
pub const FONT: &str = "onest";

/// A size of the menus' font, in design pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    pub size: u8,
    pub weight: Weight,
}

pub const fn medium(size: u8) -> Font {
    Font { size, weight: Weight::Medium }
}

pub const fn bold(size: u8) -> Font {
    Font { size, weight: Weight::Bold }
}

impl Font {
    /// A line's height; text is drawn from its top.
    pub fn line(self) -> f32 {
        (f32::from(self.size) * 1.28).round()
    }
}

/// What the game draws, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Rect {
        r: Rect,
        radius: f32,
        color: Argb,
    },
    /// A filled outline, clockwise (`paint` makes them).
    Shape {
        points: Vec<[f32; 2]>,
        color: Argb,
    },
    /// The world behind this rounded rect blurred, `alpha` of the way; drawn under everything.
    Frost {
        r: Rect,
        radius: f32,
        alpha: f32,
    },
    /// The rim of a rounded rect, `width` thick, inside it.
    Outline {
        r: Rect,
        radius: f32,
        width: f32,
        color: Argb,
    },
    /// The game's own font, in GUI pixels (the title's and the HUD's older parts).
    Text {
        at: [f32; 2],
        text: String,
        color: Argb,
    },
    /// The chosen font. `size` is the height in the units drawn in: a fraction once scaled.
    Type {
        at: [f32; 2],
        text: String,
        size: f32,
        weight: Weight,
        color: Argb,
    },
    /// A line icon (`mors:gui/icon/<name>`), square.
    Icon {
        name: &'static str,
        at: [f32; 2],
        size: f32,
        color: Argb,
    },
    /// What follows is cut to this rect, until `Unclip`.
    Clip(Rect),
    Unclip,
    /// The game's font scaled about its top left, with the game's shadow.
    Label {
        at: [f32; 2],
        text: String,
        color: Argb,
        scale: f32,
        shadow: bool,
    },
    /// The icon of the player's inventory slot (0..36), 16 × 16 GUI pixels times `scale`.
    Item {
        at: [f32; 2],
        slot: usize,
        scale: f32,
    },
    /// The icon of a block or an item by its id, square.
    Stack {
        id: String,
        at: [f32; 2],
        size: f32,
    },
    /// A player's face, by name or UUID (the default face until the skin is there).
    Head {
        who: String,
        at: [f32; 2],
        size: f32,
    },
    /// A player's whole model in a rect, turned (degrees).
    Skin {
        who: String,
        r: Rect,
        yaw: f32,
        pitch: f32,
    },
    /// Part of a picture (a mod texture, `mors:gui/...`) mapped onto a quad: corners clockwise
    /// from the top left, each with its picture coordinates (0..1); `tint` is ARGB.
    Picture {
        name: &'static str,
        quad: [[f32; 2]; 4],
        uv: [[f32; 2]; 4],
        tint: Argb,
    },
    /// A filled triangle, each corner its own ARGB colour (blended between them).
    Triangle {
        points: [[f32; 2]; 3],
        colors: [Argb; 3],
    },
}

impl Draw {
    /// The same draw, every place and size taken through `x * k + by`.
    fn mapped(self, k: f32, by: [f32; 2]) -> Draw {
        let p = |p: [f32; 2]| [p[0] * k + by[0], p[1] * k + by[1]];
        let q = |r: Rect| [r[0] * k + by[0], r[1] * k + by[1], r[2] * k, r[3] * k];
        match self {
            Draw::Rect { r, radius, color } => Draw::Rect { r: q(r), radius: radius * k, color },
            Draw::Shape { points, color } => Draw::Shape { points: points.into_iter().map(p).collect(), color },
            Draw::Frost { r, radius, alpha } => Draw::Frost { r: q(r), radius: radius * k, alpha },
            Draw::Outline { r, radius, width, color } => {
                Draw::Outline { r: q(r), radius: radius * k, width: width * k, color }
            }
            Draw::Text { at, text, color } => Draw::Text { at: p(at), text, color },
            Draw::Type { at, text, size, weight, color } => {
                Draw::Type { at: p(at), text, size: size * k, weight, color }
            }
            Draw::Icon { name, at, size, color } => Draw::Icon { name, at: p(at), size: size * k, color },
            Draw::Clip(r) => Draw::Clip(q(r)),
            Draw::Unclip => Draw::Unclip,
            Draw::Label { at, text, color, scale, shadow } => {
                Draw::Label { at: p(at), text, color, scale: scale * k, shadow }
            }
            Draw::Item { at, slot, scale } => Draw::Item { at: p(at), slot, scale: scale * k },
            Draw::Stack { id, at, size } => Draw::Stack { id, at: p(at), size: size * k },
            Draw::Head { who, at, size } => Draw::Head { who, at: p(at), size: size * k },
            Draw::Skin { who, r, yaw, pitch } => Draw::Skin { who, r: q(r), yaw, pitch },
            Draw::Picture { name, quad, uv, tint } => Draw::Picture { name, quad: quad.map(p), uv, tint },
            Draw::Triangle { points, colors } => Draw::Triangle { points: points.map(p), colors },
        }
    }

    /// The same draw with `a` of its opacity.
    pub fn faded(mut self, a: f32) -> Draw {
        match &mut self {
            Draw::Rect { color, .. }
            | Draw::Shape { color, .. }
            | Draw::Outline { color, .. }
            | Draw::Text { color, .. }
            | Draw::Type { color, .. }
            | Draw::Icon { color, .. }
            | Draw::Label { color, .. }
            | Draw::Picture { tint: color, .. } => *color = fade(*color, a),
            Draw::Frost { alpha, .. } => *alpha *= a.clamp(0.0, 1.0),
            Draw::Triangle { colors, .. } => *colors = colors.map(|c| fade(c, a)),
            Draw::Clip(_)
            | Draw::Unclip
            | Draw::Item { .. }
            | Draw::Stack { .. }
            | Draw::Head { .. }
            | Draw::Skin { .. } => {}
        }
        self
    }

    /// The same draw, `by` further right and down.
    pub fn moved(self, by: [f32; 2]) -> Draw {
        self.mapped(1.0, by)
    }

    /// Design pixels as the game's GUI pixels.
    pub fn scaled(self, k: f32) -> Draw {
        self.mapped(k, [0.0, 0.0])
    }
}

/// How design pixels lie on a screen: `k` turns them into the game's GUI pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub k: f32,
    /// The screen in design pixels.
    pub size: [f32; 2],
}

/// `gui` is the screen in GUI pixels, `scale` the game's GUI scale (screen pixels in one GUI
/// pixel), `percent` the player's size setting. A small window keeps text readable: a design
/// pixel is never less than 0.8 of a screen pixel.
pub fn fit(gui: [f32; 2], scale: f32, percent: f32) -> Fit {
    let scale = scale.max(1.0);
    let ui = (gui[1] * scale / 1080.0 * percent / 100.0).max(0.8);
    let k = ui / scale;
    Fit { k, size: [gui[0] / k, gui[1] / k] }
}

/// `fit` for a screen that grows and shrinks with the game's GUI scale, as the game's own do: a
/// design pixel is a GUI pixel of scale 4 (what 1080 lines get), times `percent`.
pub fn fit_by_gui(gui: [f32; 2], scale: f32, percent: f32) -> Fit {
    let scale = scale.max(1.0);
    let ui = scale / 4.0 * percent / 100.0;
    let k = ui / scale;
    Fit { k, size: [gui[0] / k, gui[1] / k] }
}

/// One frame's outside: the screen, the pointer, the clock, the accent, how wide text is.
pub struct Ctx<'a> {
    pub size: [f32; 2],
    pub mouse: [f32; 2],
    pub now_ms: u64,
    pub accent: Argb,
    pub width: &'a dyn Fn(&str, Font) -> f32,
}

pub fn inside(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

/// A value drawn to where it should be, fast at first and without overshooting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub at: f32,
    pub speed: f32,
}

impl Spring {
    pub fn still(at: f32) -> Spring {
        Spring { at, speed: 0.0 }
    }

    /// `dt` seconds towards `to`; the larger `pull`, the sooner there.
    pub fn step(&mut self, to: f32, pull: f32, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, 0.1);
        let off = self.at - to;
        let push = (self.speed + pull * off) * dt;
        let keep = (-pull * dt).exp();
        self.speed = (self.speed - pull * push) * keep;
        self.at = to + (off + push) * keep;
        if (self.at - to).abs() < 0.01 && self.speed.abs() < 0.1 {
            *self = Spring::still(to);
        }
        self.at
    }
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// `c` with its alpha times `a`.
pub fn fade(c: Argb, a: f32) -> Argb {
    let alpha = ((c >> 24) as f32 * a.clamp(0.0, 1.0)).round() as u32;
    alpha << 24 | (c & 0x00FF_FFFF)
}

/// RGBA (settings) as ARGB (drawing).
pub fn argb(rgba: u32) -> Argb {
    rgba.rotate_right(8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The one action that matters here: accent, dark text.
    Main,
    Plain,
    /// No plate until pointed at.
    Quiet,
    /// Takes something away.
    Bad,
    /// Can't be pressed.
    Off,
}

/// One frame being laid out: its draws, and what is where for the clicks after it. `H` names
/// what was hit. Later parts lie over earlier ones, for the eye and the pointer alike.
pub struct Ui<'a, H> {
    pub cx: &'a Ctx<'a>,
    pub draws: Vec<Draw>,
    pub hits: Vec<(Rect, H)>,
    clip: Option<Rect>,
    /// Hits before this one are covered (by `shade`): nothing under it shows as pointed at.
    blocked: bool,
}

impl<'a, H: Clone> Ui<'a, H> {
    pub fn new(cx: &'a Ctx<'a>) -> Ui<'a, H> {
        Ui { cx, draws: Vec::new(), hits: Vec::new(), clip: None, blocked: false }
    }

    /// While set, nothing drawn shows as pointed at (a window or a menu lies over it).
    pub fn block(&mut self, on: bool) {
        self.blocked = on;
    }

    pub fn hover(&self, r: Rect) -> bool {
        !self.blocked && inside(r, self.cx.mouse) && self.clip.is_none_or(|c| inside(c, self.cx.mouse))
    }

    /// A place to click, cut to the clip.
    pub fn hit(&mut self, r: Rect, h: H) {
        let r = match self.clip {
            Some(c) => {
                let (x, y) = (r[0].max(c[0]), r[1].max(c[1]));
                [x, y, (r[0] + r[2]).min(c[0] + c[2]) - x, (r[1] + r[3]).min(c[1] + c[3]) - y]
            }
            None => r,
        };
        if r[2] > 0.0 && r[3] > 0.0 {
            self.hits.push((r, h));
        }
    }

    pub fn rect(&mut self, r: Rect, radius: f32, color: Argb) {
        self.draws.push(Draw::Rect { r, radius, color });
    }

    /// A panel over the world: blurred behind, tinted, with its hairline.
    pub fn glass(&mut self, r: Rect, radius: f32) {
        self.glass_over(r, radius, 0.0);
    }

    /// The same, filled in `solid` (0..1) of the way with the raised shade: a plate that lies over another one,
    /// so what is under it does not show through.
    pub fn glass_over(&mut self, r: Rect, radius: f32, solid: f32) {
        if solid < 1.0 {
            self.draws.push(Draw::Frost { r, radius, alpha: 1.0 });
        }
        self.rect(r, radius, GLASS);
        if solid > 0.0 {
            self.rect(r, radius, fade(S1, solid));
        }
        self.rim(r, radius);
    }

    pub fn rim(&mut self, r: Rect, radius: f32) {
        self.draws.push(Draw::Outline { r, radius, width: 1.0, color: RIM });
    }

    /// Cuts what follows to `r`. Clips do not nest.
    pub fn clip(&mut self, r: Rect) {
        self.clip = Some(r);
        self.draws.push(Draw::Clip(r));
    }

    pub fn unclip(&mut self) {
        self.clip = None;
        self.draws.push(Draw::Unclip);
    }

    pub fn width(&self, text: &str, font: Font) -> f32 {
        (self.cx.width)(text, font)
    }

    /// Text from its line's top left; how wide it is.
    pub fn text(&mut self, at: [f32; 2], text: &str, font: Font, color: Argb) -> f32 {
        let w = self.width(text, font);
        self.draws.push(Draw::Type {
            at,
            text: text.to_owned(),
            size: f32::from(font.size),
            weight: font.weight,
            color,
        });
        w
    }

    /// A line in the middle of `r`'s height, cut with "…" when it is too long; how wide it is.
    pub fn line(&mut self, r: Rect, text: &str, font: Font, color: Argb, align: Align) -> f32 {
        let shown = elide(text, r[2], font, self.cx.width);
        let w = self.width(&shown, font);
        let x = match align {
            Align::Left => r[0],
            Align::Middle => r[0] + (r[2] - w) / 2.0,
            Align::Right => r[0] + r[2] - w,
        };
        self.text([x.round(), (r[1] + (r[3] - font.line()) / 2.0).round()], &shown, font, color);
        w
    }

    /// Text in lines no wider than `w`; how high they are together.
    pub fn paragraph(&mut self, at: [f32; 2], w: f32, text: &str, font: Font, color: Argb) -> f32 {
        let step = font.line() + 2.0;
        let lines = wrap(text, w, font, self.cx.width);
        for (n, l) in lines.iter().enumerate() {
            self.text([at[0], at[1] + n as f32 * step], l, font, color);
        }
        lines.len() as f32 * step
    }

    pub fn icon(&mut self, name: &'static str, at: [f32; 2], size: f32, color: Argb) {
        self.draws.push(Draw::Icon { name, at, size, color });
    }

    /// An icon in the middle of `r`.
    pub fn icon_in(&mut self, r: Rect, name: &'static str, size: f32, color: Argb) {
        self.icon(name, [(r[0] + (r[2] - size) / 2.0).round(), (r[1] + (r[3] - size) / 2.0).round()], size, color);
    }

    /// How wide `button` wants to be.
    pub fn button_width(&self, label: &str, icon: Option<&str>) -> f32 {
        let text = if label.is_empty() { 0.0 } else { self.width(label, medium(15)) };
        let icon = if icon.is_some() { 17.0 } else { 0.0 };
        let gap = if text > 0.0 && icon > 0.0 { 9.0 } else { 0.0 };
        (text + icon + gap + if label.is_empty() { 19.0 } else { 30.0 }).round()
    }

    pub fn button(&mut self, r: Rect, label: &str, icon: Option<&'static str>, look: Look, h: H) {
        let over = self.hover(r) && look != Look::Off;
        let accent = self.cx.accent;
        let (plate, ink) = match look {
            Look::Main => (Some(if over { lighter(accent) } else { accent }), ON_ACCENT),
            Look::Plain => (Some(if over { S4 } else { S3 }), INK),
            Look::Quiet => (over.then_some(S2), if over { INK } else { DIM }),
            Look::Bad => (Some(if over { S4 } else { S3 }), BAD),
            Look::Off => (Some(S2), FAINT),
        };
        if let Some(c) = plate {
            self.rect(r, 9.0, c);
        }
        let font = if look == Look::Main { bold(15) } else { medium(15) };
        let tw = if label.is_empty() { 0.0 } else { self.width(label, font).min(r[2] - 16.0) };
        let iw = if icon.is_some() { 17.0 } else { 0.0 };
        let gap = if tw > 0.0 && iw > 0.0 { 9.0 } else { 0.0 };
        let mut x = r[0] + (r[2] - tw - iw - gap) / 2.0;
        if let Some(i) = icon {
            self.icon(i, [x.round(), (r[1] + (r[3] - 17.0) / 2.0).round()], 17.0, ink);
            x += iw + gap;
        }
        if tw > 0.0 {
            self.line([x, r[1], tw + 1.0, r[3]], label, font, ink, Align::Left);
        }
        if look != Look::Off {
            self.hit(r, h);
        }
    }

    /// A switch, `on` 0..1 (a running animation is in between); 30 × 18 from its top left.
    pub fn switch(&mut self, at: [f32; 2], on: f32, h: H) {
        let r = [at[0], at[1], 30.0, 18.0];
        let on = on.clamp(0.0, 1.0);
        self.rect(r, 9.0, mix(0xFF3A_3A42, self.cx.accent, on));
        self.rect([r[0] + 2.0 + 12.0 * on, r[1] + 2.0, 14.0, 14.0], 7.0, mix(0xFFCF_CDC8, 0xFF1A_0E05, on));
        self.hit([r[0] - 4.0, r[1] - 6.0, r[2] + 8.0, r[3] + 12.0], h);
    }

    /// A slider's track and knob over `r` (its height is the place to click), `at` 0..1.
    pub fn slider(&mut self, r: Rect, at: f32, h: H) {
        let y = r[1] + r[3] / 2.0;
        let x = r[2] * at.clamp(0.0, 1.0);
        self.rect([r[0], y - 1.5, r[2], 3.0], 1.5, 0xFF3A_3A42);
        self.rect([r[0], y - 1.5, x, 3.0], 1.5, self.cx.accent);
        self.rect([r[0] + x - 5.5, y - 5.5, 11.0, 11.0], 5.5, INK);
        self.hit(r, h);
    }

    /// A text field with an icon before it and a hint while it is empty.
    pub fn field(&mut self, r: Rect, icon: Option<&'static str>, f: &Field, hint: &str, h: H) {
        self.rect(r, 9.0, if f.focused { S3 } else { S2 });
        let mut x = r[0] + 12.0;
        if let Some(i) = icon {
            self.icon(i, [x, (r[1] + (r[3] - 17.0) / 2.0).round()], 17.0, FAINT);
            x += 26.0;
        }
        let room = r[0] + r[2] - 12.0 - x;
        let font = medium(15);
        let shown = f.shown();
        let caret = f.focused && (self.cx.now_ms / 530).is_multiple_of(2);
        if shown.is_empty() {
            self.line([x, r[1], room, r[3]], hint, font, FAINT, Align::Left);
            if caret {
                self.rect([x, r[1] + 9.0, 1.5, r[3] - 18.0], 0.0, INK);
            }
        } else {
            // The caret stays in sight while typing; a field not in use shows the start.
            let own = self.clip;
            if own.is_none() {
                self.clip([x, r[1], room, r[3]]);
            }
            let at = self.width(&f.shown_to(f.caret()), font);
            let from = if f.focused && at > room - 3.0 { x + room - 3.0 - at } else { x };
            if let Some((a, b)) = f.selection().filter(|_| f.focused) {
                let (sa, sb) = (self.width(&f.shown_to(a), font), self.width(&f.shown_to(b), font));
                self.rect([from + sa, r[1] + 8.0, sb - sa, r[3] - 16.0], 3.0, fade(self.cx.accent, 0.35));
            }
            self.text([from.round(), (r[1] + (r[3] - font.line()) / 2.0).round()], &shown, font, INK);
            if caret && f.selection().is_none() {
                self.rect([from + at + 1.0, r[1] + 9.0, 1.5, r[3] - 18.0], 0.0, INK);
            }
            if own.is_none() {
                self.unclip();
            }
        }
        self.hit(r, h);
    }

    /// Choices side by side, one picked; `r`'s width is shared evenly when `even`. How wide it is.
    pub fn choices(&mut self, r: Rect, names: &[&str], picked: usize, even: bool, h: impl Fn(usize) -> H) -> f32 {
        let font = medium(14);
        let widths: Vec<f32> = names
            .iter()
            .map(|n| if even { (r[2] - 6.0) / names.len() as f32 } else { (self.width(n, font) + 26.0).round() })
            .collect();
        let all = widths.iter().sum::<f32>() + 6.0;
        self.rect([r[0], r[1], all, r[3]], 10.0, S2);
        let mut x = r[0] + 3.0;
        for (n, (name, w)) in names.iter().zip(&widths).enumerate() {
            let cell = [x, r[1] + 3.0, *w, r[3] - 6.0];
            if n == picked {
                self.rect(cell, 7.0, S3);
            }
            let ink = if n == picked || self.hover(cell) { INK } else { DIM };
            self.line(cell, name, font, ink, Align::Middle);
            self.hit(cell, h(n));
            x += w;
        }
        all
    }

    /// The thin accent bar of a scrolled list at `r`'s right edge; none when all of it shows.
    pub fn scrollbar(&mut self, r: Rect, s: &Scroll) {
        if s.content > r[3] + 0.5 {
            let h = (r[3] * r[3] / s.content).max(24.0);
            let y = r[1] + (r[3] - h) * (s.at / (s.content - r[3])).clamp(0.0, 1.0);
            self.rect([r[0] + r[2] - 3.0, y, 3.0, h], 1.5, self.cx.accent);
        }
    }

    /// The whole screen darkened under a window; a click on it is `h`.
    pub fn shade(&mut self, h: H) {
        let r = [0.0, 0.0, self.cx.size[0], self.cx.size[1]];
        self.rect(r, 0.0, SHADE);
        self.hit(r, h);
    }

    /// A menu under `by` (a button's rect), kept on the screen: icon ("" for none), words, whether
    /// it takes something away. Draw it last.
    pub fn menu(&mut self, by: Rect, rows: &[(&'static str, &str, bool)], h: impl Fn(usize) -> H) {
        let w = rows.iter().map(|(_, t, _)| self.width(t, medium(15))).fold(150.0, f32::max) + 60.0;
        let tall = rows.len() as f32 * 34.0 + 12.0;
        let x = (by[0] + by[2] - w).clamp(8.0, (self.cx.size[0] - w - 8.0).max(8.0));
        let below = by[1] + by[3] + 5.0;
        let y = if below + tall > self.cx.size[1] - 8.0 { (by[1] - tall - 5.0).max(8.0) } else { below };
        self.rect([x, y, w, tall], 12.0, POP);
        for (n, (icon, text, bad)) in rows.iter().enumerate() {
            let r = [x + 6.0, y + 6.0 + n as f32 * 34.0, w - 12.0, 34.0];
            if self.hover(r) {
                self.rect(r, 7.0, S3);
            }
            if !icon.is_empty() {
                self.icon(icon, [r[0] + 10.0, r[1] + 8.5], 17.0, if *bad { BAD } else { DIM });
            }
            self.line(
                [r[0] + 37.0, r[1], r[2] - 45.0, r[3]],
                text,
                medium(15),
                if *bad { BAD } else { INK },
                Align::Left,
            );
            self.hit(r, h(n));
        }
    }
}

/// What is under `p`: the last (topmost) hit there.
pub fn at<H: Clone>(hits: &[(Rect, H)], p: [f32; 2]) -> Option<(Rect, H)> {
    hits.iter().rev().find(|(r, _)| inside(*r, p)).cloned()
}

/// Between two colours, `t` 0..1.
pub fn mix(a: Argb, b: Argb, t: f32) -> Argb {
    let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
    let mut out = [0; 4];
    for (o, (x, y)) in out.iter_mut().zip(a.into_iter().zip(b)) {
        *o = (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    }
    u32::from_be_bytes(out)
}

fn lighter(c: Argb) -> Argb {
    mix(c, 0xFFFF_FFFF, 0.22)
}

/// `text` cut to `max` with an ellipsis.
pub fn elide(text: &str, max: f32, font: Font, width: &dyn Fn(&str, Font) -> f32) -> String {
    if width(text, font) <= max + 0.5 {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while !out.is_empty() && width(&format!("{}…", out.trim_end()), font) > max {
        out.pop();
    }
    format!("{}…", out.trim_end())
}

/// `text` in lines no wider than `max`.
pub fn wrap(text: &str, max: f32, font: Font, width: &dyn Fn(&str, Font) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if width(&next, font) > max && !line.is_empty() {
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

/// The game's key names the kit reads.
pub const ESCAPE: &str = "key.keyboard.escape";
pub const ENTER: &str = "key.keyboard.enter";
pub const BACKSPACE: &str = "key.keyboard.backspace";
pub const DELETE: &str = "key.keyboard.delete";
pub const LEFT: &str = "key.keyboard.left";
pub const RIGHT: &str = "key.keyboard.right";
pub const HOME: &str = "key.keyboard.home";
pub const END: &str = "key.keyboard.end";

/// The modifier keys held with a key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    /// Option on a Mac.
    pub alt: bool,
    pub ctrl: bool,
    /// Command on a Mac.
    pub sup: bool,
}

impl Mods {
    /// The key of a shortcut (Command on a Mac, Ctrl elsewhere).
    pub fn command(self) -> bool {
        self.ctrl || self.sup
    }

    /// Moves and erases by a word: Option on a Mac, Ctrl elsewhere.
    fn word(self) -> bool {
        self.alt || self.ctrl
    }
}

thread_local! {
    /// The modifiers held with the key the UI is handling now, and what Copy or Cut left for the clipboard. Keys
    /// come one at a time on the UI thread: the game sets the first before it hands a key to a window, and takes
    /// the second after, so no window needs to pass them on.
    static MODS: std::cell::Cell<Mods> = const { std::cell::Cell::new(Mods { shift: false, alt: false, ctrl: false, sup: false }) };
    static COPIED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The game says which modifiers are held with the key it is about to hand over.
pub fn set_mods(mods: Mods) {
    MODS.set(mods);
}

/// The modifiers held with the key being handled.
pub fn mods() -> Mods {
    MODS.get()
}

/// Leaves `text` for the clipboard.
pub fn put_copied(text: String) {
    COPIED.set(Some(text));
}

/// What a field copied or cut since the last call: for the game to put on the clipboard.
pub fn take_copied() -> Option<String> {
    COPIED.take()
}

/// What a field did with a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Not a key of a text field.
    Ignored,
    Done,
    /// The text the clipboard should now hold (Copy, Cut).
    Copy(String),
}

/// One line of typed text with a caret and a selection, edited like any text field of the system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    pub focused: bool,
    /// Shown as dots.
    pub secret: bool,
    /// The caret as a count of characters from the start; none: after the last one.
    caret: Option<usize>,
    /// Where the selection began: it runs from here to the caret.
    anchor: Option<usize>,
}

/// What a character is to a word's edge: a blank, a letter or digit, or a sign.
fn class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

impl Field {
    pub fn new(text: &str) -> Field {
        Field { text: text.to_owned(), ..Field::default() }
    }

    /// An empty field that has the keys.
    pub fn focused() -> Field {
        Field { focused: true, ..Field::default() }
    }

    pub fn secret(text: &str) -> Field {
        Field { secret: true, ..Field::new(text) }
    }

    pub fn shown(&self) -> String {
        if self.secret { "•".repeat(self.text.chars().count()) } else { self.text.clone() }
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// The caret's place, in characters.
    pub fn caret(&self) -> usize {
        self.caret.map_or(self.len(), |c| c.min(self.len()))
    }

    /// The selected characters, from and to (empty: none).
    pub fn selection(&self) -> Option<(usize, usize)> {
        let (a, c) = (self.anchor?.min(self.len()), self.caret());
        (a != c).then(|| (a.min(c), a.max(c)))
    }

    /// The start of what is shown up to the `n`th character.
    pub fn shown_to(&self, n: usize) -> String {
        if self.secret { "•".repeat(n) } else { self.text.chars().take(n).collect() }
    }

    fn byte(&self, n: usize) -> usize {
        self.text.char_indices().nth(n).map_or(self.text.len(), |(b, _)| b)
    }

    fn put_caret(&mut self, at: usize, extend: bool) {
        if extend {
            let from = self.caret();
            self.anchor.get_or_insert(from);
        } else {
            self.anchor = None;
        }
        self.set_caret(at);
    }

    /// The caret at `at`; at the end it is none, so text another part appends is still after it.
    fn set_caret(&mut self, at: usize) {
        self.caret = (at < self.len()).then_some(at);
    }

    /// The selection gone; whether there was one.
    fn clear_selected(&mut self) -> bool {
        let Some((from, to)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let (a, b) = (self.byte(from), self.byte(to));
        self.text.replace_range(a..b, "");
        self.set_caret(from);
        self.anchor = None;
        true
    }

    fn insert(&mut self, text: &str) {
        self.clear_selected();
        let at = self.caret();
        let b = self.byte(at);
        self.text.insert_str(b, text);
        self.set_caret(at + text.chars().count());
    }

    pub fn char(&mut self, c: char) {
        if !c.is_control() {
            self.insert(c.encode_utf8(&mut [0; 4]));
        }
    }

    /// Pasted text: its line breaks gone.
    pub fn paste(&mut self, text: &str) {
        let clean: String = text.trim().chars().filter(|c| !c.is_control()).collect();
        self.insert(&clean);
    }

    pub fn select_all(&mut self) {
        self.anchor = (self.len() > 0).then_some(0);
        self.caret = None;
    }

    /// Nothing selected; the caret stays.
    pub fn deselect(&mut self) {
        self.anchor = None;
    }

    /// The caret after the last character, nothing selected.
    pub fn to_end(&mut self) {
        self.anchor = None;
        self.caret = None;
    }

    /// Where a word's edge is, going `back` or on from the caret.
    fn edge(&self, back: bool) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = self.caret();
        if back {
            while i > 0 && class(chars[i - 1]) == 0 {
                i -= 1;
            }
            if i > 0 {
                let k = class(chars[i - 1]);
                while i > 0 && class(chars[i - 1]) == k {
                    i -= 1;
                }
            }
        } else {
            while i < chars.len() && class(chars[i]) == 0 {
                i += 1;
            }
            if i < chars.len() {
                let k = class(chars[i]);
                while i < chars.len() && class(chars[i]) == k {
                    i += 1;
                }
            }
        }
        i
    }

    /// Where Left or Right (by a word or the whole line with the modifiers) takes the caret.
    fn step(&self, back: bool, m: Mods) -> usize {
        let at = self.caret();
        if m.sup {
            if back { 0 } else { self.len() }
        } else if m.word() {
            self.edge(back)
        } else if back {
            at.saturating_sub(1)
        } else {
            (at + 1).min(self.len())
        }
    }

    /// A key with its modifiers: moves the caret, selects, erases, copies. Paste is the game's (it holds the
    /// clipboard): it calls `paste`.
    pub fn edit(&mut self, key: &str, m: Mods) -> Edit {
        let letter = key.strip_prefix("key.keyboard.").filter(|k| k.len() == 1);
        if m.command() && !m.alt {
            match letter {
                Some("a") => {
                    self.select_all();
                    return Edit::Done;
                }
                Some("c" | "x") => {
                    let cut = letter == Some("x");
                    let Some((from, to)) = self.selection().filter(|_| !self.secret) else { return Edit::Done };
                    let text: String = self.text.chars().skip(from).take(to - from).collect();
                    if cut {
                        self.clear_selected();
                    }
                    return Edit::Copy(text);
                }
                Some("v") => return Edit::Done,
                _ => {}
            }
        }
        match key {
            BACKSPACE | DELETE => {
                if !self.clear_selected() {
                    let back = key == BACKSPACE;
                    let to = if m.sup && back {
                        0
                    } else if m.sup {
                        self.len()
                    } else if m.word() {
                        self.edge(back)
                    } else if back {
                        self.caret().saturating_sub(1)
                    } else {
                        (self.caret() + 1).min(self.len())
                    };
                    let at = self.caret();
                    let (a, b) = (self.byte(at.min(to)), self.byte(at.max(to)));
                    self.text.replace_range(a..b, "");
                    self.set_caret(at.min(to));
                }
            }
            LEFT | RIGHT => {
                let back = key == LEFT;
                match self.selection() {
                    Some((from, to)) if !m.shift && !m.word() && !m.sup => {
                        self.anchor = None;
                        self.set_caret(if back { from } else { to });
                    }
                    _ => self.put_caret(self.step(back, m), m.shift),
                }
            }
            HOME => self.put_caret(0, m.shift),
            END => self.put_caret(self.len(), m.shift),
            _ => return Edit::Ignored,
        }
        Edit::Done
    }

    /// Whether the key was the field's, with the modifiers the game says are held (`mods`): the system's text
    /// editing. A copy goes to `take_copied`.
    pub fn key(&mut self, key: &str) -> bool {
        match self.edit(key, mods()) {
            Edit::Ignored => false,
            Edit::Done => true,
            Edit::Copy(text) => {
                put_copied(text);
                true
            }
        }
    }

    /// The same for a field that only grows and shrinks at its end (its drawing has no caret to move): erasing
    /// by character, word or line, and nothing else.
    pub fn key_at_end(&mut self, key: &str) -> bool {
        matches!(key, BACKSPACE | DELETE) && self.edit(key, mods()) != Edit::Ignored
    }

    /// Everything is selected.
    pub fn all_selected(&self) -> bool {
        self.selection() == Some((0, self.len()))
    }
}

/// A scrolled list's place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub at: f32,
    /// How high all of it is, as last laid out.
    pub content: f32,
}

impl Scroll {
    /// Laid out: `content` high in `view`. Where its top lies (0 or less), to add to what is drawn.
    pub fn lay(&mut self, content: f32, view: f32) -> f32 {
        self.content = content;
        self.at = self.at.clamp(0.0, (content - view).max(0.0));
        -self.at.round()
    }

    /// The wheel, in notches (up is positive).
    pub fn wheel(&mut self, notches: f32) {
        self.at = (self.at - notches * 48.0).max(0.0);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Every character half the size wide.
    pub fn fixed(s: &str, f: Font) -> f32 {
        s.chars().count() as f32 * f32::from(f.size) * 0.5
    }

    pub fn ctx(mouse: [f32; 2]) -> Ctx<'static> {
        Ctx { size: [1920.0, 1080.0], mouse, now_ms: 0, accent: AMBER, width: &fixed }
    }

    #[test]
    fn a_design_pixel_is_a_screen_pixel_at_1080_lines_whatever_the_gui_scale() {
        for scale in [1.0, 2.0, 3.0, 4.0] {
            let f = fit([1920.0 / scale, 1080.0 / scale], scale, 100.0);
            assert!((f.k * scale - 1.0).abs() < 1e-5 && (f.size[0] - 1920.0).abs() < 0.1, "{f:?}");
        }
        let f = fit([860.0, 360.0], 4.0, 100.0);
        assert!((f.size[1] - 1080.0).abs() < 0.1 && (f.k * 4.0 - 4.0 / 3.0).abs() < 1e-4, "1440 lines: a third larger");
        assert!((fit([480.0, 270.0], 4.0, 50.0).k * 4.0 - 0.8).abs() < 1e-5, "never too small to read");
    }

    #[test]
    fn the_topmost_hit_wins_and_a_clip_cuts_hits() {
        let cx = ctx([50.0, 50.0]);
        let mut ui: Ui<'_, u8> = Ui::new(&cx);
        ui.button([0.0, 0.0, 100.0, 100.0], "Under", None, Look::Plain, 1);
        ui.button([40.0, 40.0, 20.0, 20.0], "", Some("x"), Look::Plain, 2);
        ui.clip([200.0, 0.0, 50.0, 50.0]);
        ui.hit([200.0, 40.0, 50.0, 40.0], 3);
        ui.hit([200.0, 60.0, 50.0, 40.0], 4);
        ui.unclip();
        ui.button([300.0, 0.0, 50.0, 50.0], "No", None, Look::Off, 5);
        assert_eq!(at(&ui.hits, [50.0, 50.0]).map(|h| h.1), Some(2));
        assert_eq!(at(&ui.hits, [10.0, 10.0]).map(|h| h.1), Some(1));
        assert_eq!(at(&ui.hits, [210.0, 45.0]).map(|h| h.1), Some(3));
        assert_eq!(at(&ui.hits, [210.0, 70.0]), None);
        assert_eq!(at(&ui.hits, [310.0, 10.0]), None, "a button that is off takes no click");
    }

    #[test]
    fn a_field_types_pastes_and_replaces_what_is_selected() {
        let mut f = Field::new("");
        "abc".chars().for_each(|c| f.char(c));
        assert!(f.key(BACKSPACE) && f.text == "ab" && !f.key(ENTER));
        f.paste(" 1.2.3.4:1080\n");
        assert_eq!(f.text, "ab1.2.3.4:1080");
        f.select_all();
        f.char('z');
        assert_eq!(f.text, "z");
        assert_eq!(Field::secret("héy").shown(), "•••");
    }

    #[test]
    fn a_field_moves_its_caret_selects_and_erases_by_word_and_line() {
        let option = Mods { alt: true, ..Mods::default() };
        let command = Mods { sup: true, ..Mods::default() };
        let shift = Mods { shift: true, ..Mods::default() };
        let mut f = Field::new("one two  three");
        assert_eq!(f.edit(BACKSPACE, option), Edit::Done);
        assert_eq!(f.text, "one two  ", "a word back from the end");
        f.edit(BACKSPACE, option);
        assert_eq!(f.text, "one ");
        f.edit(LEFT, option);
        assert_eq!(f.caret(), 0);
        f.edit(RIGHT, option);
        assert_eq!(f.caret(), 3, "to the end of the word");
        f.edit(END, shift);
        assert_eq!((f.selection(), f.all_selected()), (Some((3, 4)), false));
        f.edit(DELETE, Mods::default());
        assert_eq!(f.text, "one", "Delete erases the selection");
        f.edit(HOME, Mods::default());
        f.edit(DELETE, option);
        assert_eq!(f.text, "", "Option+Delete erases a word on");
        let mut f = Field::new("a b");
        f.edit(LEFT, Mods::default());
        f.edit(BACKSPACE, command);
        assert_eq!(f.text, "b", "Command+Backspace erases to the start");
        f.edit("key.keyboard.a", command);
        assert!(f.all_selected());
        assert_eq!(f.edit("key.keyboard.x", command), Edit::Copy("b".into()));
        assert_eq!(f.text, "");
        // A secret field copies nothing; é is one character.
        let mut s = Field::secret("héy");
        s.select_all();
        assert_eq!(s.edit("key.keyboard.c", command), Edit::Done);
        s.to_end();
        s.edit(LEFT, Mods::default());
        s.char('!');
        assert_eq!(s.text, "hé!y");
        assert_eq!(s.shown_to(2), "••");
    }

    #[test]
    fn the_games_modifiers_and_the_clipboard_reach_every_field() {
        let mut f = Field::new("one two");
        set_mods(Mods { alt: true, ..Mods::default() });
        assert!(f.key(BACKSPACE));
        assert_eq!(f.text, "one ");
        let mut end_only = Field::new("a b");
        assert!(end_only.key_at_end(BACKSPACE) && !end_only.key_at_end(LEFT));
        assert_eq!(end_only.text, "a ");
        set_mods(Mods { sup: true, ..Mods::default() });
        f.key("key.keyboard.a");
        assert!(f.key("key.keyboard.c"));
        assert_eq!(take_copied().as_deref(), Some("one "));
        assert_eq!(take_copied(), None);
        set_mods(Mods::default());
    }

    #[test]
    fn scrolling_stops_at_both_ends() {
        let mut s = Scroll::default();
        s.lay(500.0, 200.0);
        s.wheel(-100.0);
        assert_eq!(s.lay(500.0, 200.0), -300.0);
        s.wheel(100.0);
        assert_eq!(s.lay(500.0, 200.0), 0.0);
        s.wheel(-1.0);
        assert_eq!(s.lay(100.0, 200.0), 0.0, "all of it shows");
    }

    #[test]
    fn text_is_cut_and_wrapped_to_its_room() {
        assert_eq!(elide("abcdef", 30.0, medium(10), &fixed), "abcdef");
        assert_eq!(elide("abcdefgh", 30.0, medium(10), &fixed), "abcde…");
        assert_eq!(wrap("one two three", 40.0, medium(10), &fixed), ["one two", "three"]);
    }

    #[test]
    fn the_font_has_its_files() {
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/mors/font");
        for f in [
            format!("{FONT}_medium_10.json"),
            format!("{FONT}_medium_56.json"),
            format!("{FONT}_bold_10.json"),
            format!("{FONT}_bold_56.json"),
            format!("{FONT}_game.json"),
            format!("{FONT}_medium.ttf"),
            format!("{FONT}_bold.ttf"),
            format!("licences/{FONT}.txt"),
        ] {
            assert!(std::path::Path::new(assets).join(&f).exists(), "{f}");
        }
    }

    #[test]
    fn no_other_font_is_left_in_the_assets() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/mors/font");
        for e in std::fs::read_dir(dir).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            assert!(name == "licences" || name.starts_with(FONT), "{name}");
        }
    }

    #[test]
    fn a_menu_stays_on_the_screen() {
        let cx = ctx([0.0, 0.0]);
        let mut ui: Ui<'_, usize> = Ui::new(&cx);
        ui.menu(
            [1900.0, 1060.0, 20.0, 20.0],
            &[("x", "Remove", true), ("", "A longer entry of the menu", false)],
            |n| n,
        );
        for (r, _) in &ui.hits {
            assert!(r[0] >= 8.0 && r[0] + r[2] <= 1912.0 && r[1] + r[3] <= 1060.0, "{r:?}");
        }
    }
}
