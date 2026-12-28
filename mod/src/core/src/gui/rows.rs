//! The settings under an unfolded module: which rows there are, and how each is drawn.

use super::{ANIM_MS, Anim, ClickGui, Hit, Popup, Typing, W};
use crate::lang::tr;
use crate::{
    bind::{self, Bind},
    kit::{self, Align, Argb, Ctx, DIM, FAINT, INK, Rect, S3, S4, SOFT, ease, fade, medium},
    module::Info,
    registry::Registry,
    setting::{Kind, Value},
};

type Ui<'a> = kit::Ui<'a, Hit>;

pub(super) const LINE: f32 = 26.0;
const GROUP: f32 = 28.0;
const SLIDER: f32 = 46.0;
const LABEL: f32 = 24.0;
const CHIP: f32 = 24.0;
const STRIP: f32 = 20.0;
const SWATCHES: f32 = 32.0;
/// Room inside the dark plate above the first row and under the last.
pub(super) const SET_TOP: f32 = 5.0;
pub(super) const SET_BOTTOM: f32 = 7.0;
/// The left edge of a setting inside the panel, and what is left of the right one.
const LEFT: f32 = 11.0;
const RIGHT: f32 = 8.0;
/// "Bind" is no setting: it stands in the place a setting's index would.
pub(super) const BIND: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Row {
    Group(usize, &'static str),
    Line(usize, usize),
    Slider(usize, usize),
    /// A multi's name above its chips.
    Label(usize, usize),
    /// Chips of a multi's options; how many lines.
    Chips(usize, usize, usize),
    /// A colour's four strips and the swatches.
    Picker(usize, usize),
    Bind(usize),
}

impl Row {
    pub(super) fn height(&self) -> f32 {
        match *self {
            Row::Group(..) => GROUP,
            Row::Slider(..) => SLIDER,
            Row::Label(..) => LABEL,
            Row::Chips(_, _, lines) => CHIP * lines.max(1) as f32 + 2.0,
            Row::Picker(..) => STRIP * 4.0 + SWATCHES + 4.0,
            Row::Line(..) | Row::Bind(..) => LINE,
        }
    }
}

/// Height of a module's whole settings block, plate padding included.
pub(super) fn block(rows: &[Row]) -> f32 {
    rows.iter().map(Row::height).sum::<f32>() + SET_TOP + SET_BOTTOM
}

/// The colours a swatch offers besides the accent.
const PRESETS: [u32; 8] =
    [0xFF4D_4DFF, 0xFFB3_47FF, 0xFFE1_4DFF, 0x7FCF_9CFF, 0x4DD0_FFFF, 0x6B7B_FFFF, 0xC77D_FFFF, 0xFFFF_FFFF];

pub(super) fn default_bind(info: &Info) -> Bind {
    Bind { key: info.default_bind.and_then(bind::key), mode: info.default_mode() }
}

pub(super) fn hsv(rgba: u32) -> [f32; 4] {
    let [r, g, b, a] = [rgba >> 24, rgba >> 16 & 0xff, rgba >> 8 & 0xff, rgba & 0xff].map(|c| c as f32 / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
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

pub(super) fn rgba([h, s, v, a]: [f32; 4]) -> u32 {
    let h6 = h.rem_euclid(1.0) * 6.0;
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

/// Where a slider's knob stands, 0..1 (`part` 0: the value; 1..=4: a colour's H, S, V, A).
pub(super) fn fraction(r: &Registry, i: usize, j: usize, part: u8) -> f32 {
    fraction_of(&r.info(i).settings[j].kind, &r.state(i).values[j], part)
}

/// The same for a value that is not the registry's yet.
pub(super) fn fraction_of(kind: &Kind, value: &Value, part: u8) -> f32 {
    match (kind, value) {
        (Kind::Int { min, max, .. }, Value::Int(n)) => (*n - min) as f32 / (*max - min).max(1) as f32,
        (Kind::Float { min, max, .. }, Value::Float(n)) => ((n - min) / (max - min).max(f64::EPSILON)) as f32,
        (Kind::Color, Value::Color(c)) if part >= 1 => hsv(*c)[part as usize - 1],
        _ => 0.0,
    }
}

/// The value a slider at `f` (0..1) means.
pub(super) fn slid(r: &Registry, i: usize, j: usize, part: u8, f: f32) -> Option<Value> {
    let f = f.clamp(0.0, 1.0);
    Some(match (&r.info(i).settings[j].kind, &r.state(i).values[j]) {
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
        _ => return None,
    })
}

/// A number setting's value as shown, with its unit.
/// What a list setting shows in the menu: how many are chosen; a list of free text shows its first entry
/// and how many more follow.
pub(super) fn list_summary(items: &[String], free: bool) -> String {
    match (items.first(), free) {
        (None, _) => "none".to_owned(),
        (Some(first), true) => {
            let mut short: String = first.chars().take(13).collect();
            if first.chars().count() > 13 {
                short.push('\u{2026}');
            }
            if items.len() > 1 { format!("{short} +{}", items.len() - 1) } else { short }
        }
        _ => format!("{} chosen", items.len()),
    }
}

fn shown_number(r: &Registry, i: usize, j: usize, value: &Value) -> String {
    let s = &r.info(i).settings[j];
    let unit = match s.kind {
        Kind::Int { unit, .. } | Kind::Float { unit, .. } => unit,
        _ => "",
    };
    let sep = if unit.is_empty() || unit == "%" || unit == "°" { "" } else { " " };
    format!("{}{sep}{}", s.show(value), tr(unit))
}

fn chip_places(names: &[&str], w: f32, width: &dyn Fn(&str, kit::Font) -> f32) -> Vec<(String, Rect)> {
    let font = medium(12);
    let (mut x, mut y) = (0.0, 1.0);
    names
        .iter()
        .map(|name| {
            let label = kit::elide(&tr(name), w - 16.0, font, width);
            let cw = width(&label, font) + 16.0;
            if x + cw > w && x > 0.0 {
                x = 0.0;
                y += CHIP;
            }
            let at = [x, y, cw, 20.0];
            x += cw + 4.0;
            (label, at)
        })
        .collect()
}

fn chip_lines(names: &[&str], w: f32, width: &dyn Fn(&str, kit::Font) -> f32) -> usize {
    chip_places(names, w, width).last().map_or(1, |(_, r)| ((r[1] - 1.0) / CHIP).round() as usize + 1)
}

impl ClickGui {
    /// The rows under module `i`, for the settings that are shown.
    pub(super) fn rows_of(&self, r: &Registry, i: usize, cx: &Ctx<'_>) -> Vec<Row> {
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
                Kind::Multi(options) => {
                    rows.push(Row::Label(i, j));
                    rows.push(Row::Chips(i, j, chip_lines(options, W - LEFT - RIGHT, cx.width)));
                }
                Kind::Color => {
                    rows.push(Row::Line(i, j));
                    if self.opened.contains(&(i, j)) {
                        rows.push(Row::Picker(i, j));
                    }
                }
                _ => rows.push(Row::Line(i, j)),
            }
        }
        rows.push(Row::Bind(i));
        rows
    }

    /// A switch's position, eased towards where it should be.
    fn switch_t(&mut self, i: usize, j: usize, on: bool) -> f32 {
        let step = self.dt / ANIM_MS;
        let t = self.anim.entry(Anim::Switch(i, j)).or_insert(if on { 1.0 } else { 0.0 });
        *t = if on { (*t + step).min(1.0) } else { (*t - step).max(0.0) };
        ease(*t)
    }

    /// Remembers where a popup's trigger is, for the popup to stand under.
    fn anchor_choice(&mut self, i: usize, j: usize, at: Rect) {
        if let Some(Popup::Choice { i: pi, j: pj, anchor }) = &mut self.popup
            && (*pi, *pj) == (i, j)
        {
            *anchor = at;
        }
    }

    fn editing_text(&self, i: usize, j: usize) -> Option<&kit::Field> {
        match &self.typing {
            Some(Typing::Text { i: ti, j: tj, field }) if (*ti, *tj) == (i, j) => Some(field),
            _ => None,
        }
    }

    /// One row at `[x, y, w]` (inside the panel's padding).
    pub(super) fn draw_row(&mut self, ui: &mut Ui<'_>, r: &Registry, row: Row, y: f32, accent: Argb) {
        let (x, w) = (self.row_x, W - LEFT - RIGHT);
        let area = [x - LEFT, y, W, row.height()];
        let over = ui.hover(area) && self.popup.is_none();
        let name_ink = if over { INK } else { SOFT };
        match row {
            Row::Group(i, g) => {
                let open = self.groups.contains(&(i, g));
                ui.icon(if open { "chevron-down" } else { "chevron-right" }, [x, y + 10.0], 12.0, FAINT);
                ui.line(
                    [x + 17.0, y + 4.0, w - 17.0, GROUP - 4.0],
                    &tr(g),
                    medium(13),
                    if over { SOFT } else { FAINT },
                    Align::Left,
                );
                ui.hit(area, Hit::Group(i, g));
            }
            Row::Label(i, j) => {
                let s = &r.info(i).settings[j];
                ui.line([x, y, w - 24.0, LABEL], &tr(s.name), medium(13), name_ink, Align::Left);
                self.reset_icon(ui, r, i, j, [x + w - 20.0, y], accent);
            }
            Row::Chips(i, j, _) => {
                let (Kind::Multi(options), Value::Multi(bits)) = (&r.info(i).settings[j].kind, &r.state(i).values[j])
                else {
                    return;
                };
                for (k, (label, c)) in chip_places(options, w, ui.cx.width).into_iter().enumerate() {
                    let on = bits >> k & 1 == 1;
                    let cr = [x + c[0], y + c[1], c[2], c[3]];
                    let plate = if on {
                        fade(accent, 0.22)
                    } else if ui.hover(cr) {
                        S4
                    } else {
                        S3
                    };
                    ui.rect(cr, 6.0, plate);
                    ui.line(
                        [cr[0] + 8.0, cr[1], cr[2] - 8.0, cr[3]],
                        &label,
                        medium(12),
                        if on { INK } else { DIM },
                        Align::Left,
                    );
                    ui.hit(cr, Hit::Chip { i, j, k });
                }
            }
            Row::Slider(i, j) => {
                let s = &r.info(i).settings[j];
                // A slider being dragged for a setting that is set on release shows where it is held.
                let value = match &self.held_value {
                    Some((hi, hj, v)) if (*hi, *hj) == (i, j) => v.clone(),
                    _ => r.state(i).values[j].clone(),
                };
                let text = shown_number(r, i, j, &value);
                let tw = ui.width(&text, medium(13));
                ui.line([x, y, w - tw - 26.0, 22.0], &tr(s.name), medium(13), name_ink, Align::Left);
                ui.line([x + w - tw, y, tw + 1.0, 22.0], &text, medium(13), INK, Align::Left);
                self.reset_icon(ui, r, i, j, [x + w - tw - 22.0, y], accent);
                ui.slider(
                    [x, y + 24.0, w, 18.0],
                    fraction_of(&s.kind, &value, 0),
                    Hit::Slider { i, j, part: 0, x0: x, x1: x + w },
                );
            }
            Row::Picker(i, j) => {
                let Value::Color(c) = r.state(i).values[j] else { return };
                let hsva = hsv(c);
                let bar = [x + 16.0, w - 16.0];
                for part in 1..=4u8 {
                    let y0 = y + f32::from(part - 1) * STRIP;
                    ui.text(
                        [x, y0 + (STRIP - medium(12).line()) / 2.0],
                        ["H", "S", "V", "A"][part as usize - 1],
                        medium(12),
                        FAINT,
                    );
                    // A strip of the colours this part runs through, under the knob.
                    let steps = 16;
                    let seg = bar[1] / steps as f32;
                    for k in 0..steps {
                        let mut at = hsva;
                        at[part as usize - 1] = (k as f32 + 0.5) / steps as f32;
                        if part != 4 {
                            at[3] = 1.0;
                        }
                        ui.rect([bar[0] + k as f32 * seg, y0 + 6.0, seg + 0.5, 8.0], 0.0, kit::argb(rgba(at)));
                    }
                    let kx = bar[0] + hsva[part as usize - 1] * bar[1];
                    ui.rect([kx - 6.0, y0 + 4.0, 12.0, 12.0], 6.0, INK);
                    ui.hit(
                        [bar[0] - 6.0, y0, bar[1] + 12.0, STRIP],
                        Hit::Slider { i, j, part, x0: bar[0], x1: bar[0] + bar[1] },
                    );
                }
                let accent_rgba = accent.rotate_left(8) & 0xFFFF_FF00;
                let mut sx = x;
                let sy = y + STRIP * 4.0 + 8.0;
                for base in std::iter::once(accent_rgba).chain(PRESETS) {
                    let color = base & 0xFFFF_FF00 | c & 0xFF;
                    let sr = [sx + 2.0, sy + 2.0, 18.0, 18.0];
                    let picked = color == c;
                    if picked || ui.hover(sr) {
                        ui.rect([sr[0] - 2.0, sr[1] - 2.0, 22.0, 22.0], 8.0, if picked { INK } else { S4 });
                    }
                    ui.rect(sr, 6.0, kit::argb(color | 0xFF));
                    ui.hit(sr, Hit::Swatch { i, j, rgba: color });
                    sx += 22.0;
                }
            }
            Row::Bind(i) => {
                let info = r.info(i);
                let bind = &r.state(i).bind;
                let text =
                    if self.typing == Some(Typing::Bind(i)) { tr("press a key…").into_owned() } else { bind.label() };
                ui.hit(area, Hit::Bind(i));
                let left = self.value_box(ui, [x, y, w], &text, over, self.typing == Some(Typing::Bind(i)));
                ui.line([x, y, left - x - 24.0, LINE], &tr("Key bind"), medium(13), name_ink, Align::Left);
                if *bind != default_bind(info) {
                    self.reset_button(ui, [left - 22.0, y], BIND, i, accent);
                }
            }
            Row::Line(i, j) => {
                let s = &r.info(i).settings[j];
                let v = &r.state(i).values[j];
                ui.hit(area, Hit::Setting(i, j));
                let left = match (&s.kind, v) {
                    (Kind::Bool, Value::Bool(on)) => {
                        let t = self.switch_t(i, j, *on);
                        ui.switch([x + w - 30.0, y + (LINE - 18.0) / 2.0], t, Hit::Setting(i, j));
                        x + w - 30.0
                    }
                    (Kind::Color, Value::Color(c)) => {
                        let sr = [x + w - 30.0, y + 5.0, 30.0, 16.0];
                        ui.rect(sr, 5.0, kit::argb(*c | 0xFF));
                        if *c & 0xFF != 0xFF {
                            // How see-through it is: the right part shows its alpha.
                            ui.rect([sr[0] + 15.0, sr[1], 15.0, sr[3]], 5.0, kit::argb(*c));
                        }
                        sr[0]
                    }
                    (Kind::Choice(options), Value::Choice(n)) => {
                        let text = tr(options.get(*n).copied().unwrap_or("?"));
                        let open = matches!(self.popup, Some(Popup::Choice { i: pi, j: pj, .. }) if (pi, pj) == (i, j));
                        let b = self.drop_box(ui, [x, y, w], &text, "chevron-down", open);
                        self.anchor_choice(i, j, b);
                        b[0]
                    }
                    (Kind::List, Value::List(items)) => {
                        let text = list_summary(items, s.ids.is_none());
                        self.drop_box(ui, [x, y, w], &text, "chevron-right", false)[0]
                    }
                    (Kind::Action(label), _) => self.drop_box(ui, [x, y, w], &tr(label), "chevron-right", false)[0],
                    (Kind::Text { .. }, Value::Text(t)) => match self.editing_text(i, j).cloned() {
                        Some(f) => self.edit_box(ui, [x, y, w], &f),
                        None => self.value_box(ui, [x, y, w], t, over, false),
                    },
                    _ => x + w,
                };
                ui.line([x, y, left - x - 24.0, LINE], &tr(s.name), medium(13), name_ink, Align::Left);
                self.reset_icon(ui, r, i, j, [left - 22.0, y], accent);
            }
        }
    }

    /// The small reset icon of setting `j` while it differs from its default.
    fn reset_icon(&mut self, ui: &mut Ui<'_>, r: &Registry, i: usize, j: usize, at: [f32; 2], accent: Argb) {
        if r.state(i).values[j] != r.info(i).settings[j].default {
            self.reset_button(ui, at, j, i, accent);
        }
    }

    fn reset_button(&mut self, ui: &mut Ui<'_>, at: [f32; 2], j: usize, i: usize, accent: Argb) {
        let hit = [at[0], at[1] + 2.0, 22.0, 22.0];
        let over = ui.hover(hit) && self.popup.is_none();
        ui.icon_in(hit, "rotate-ccw", 12.0, if over { accent } else { FAINT });
        ui.hit(hit, Hit::Reset(i, j));
    }

    /// A button showing the value with a small icon; its rect.
    fn drop_box(&mut self, ui: &mut Ui<'_>, [x, y, w]: [f32; 3], text: &str, icon: &'static str, open: bool) -> Rect {
        let bw = (ui.width(text, medium(13)) + 34.0).clamp(64.0, 132.0);
        let b = [x + w - bw, y + 3.0, bw, 20.0];
        ui.rect(b, 6.0, if open || ui.hover(b) && self.popup.is_none() { S4 } else { S3 });
        ui.line([b[0] + 8.0, b[1], bw - 28.0, 20.0], text, medium(13), INK, Align::Left);
        ui.icon(icon, [b[0] + bw - 19.0, b[1] + 4.0], 12.0, DIM);
        b
    }

    /// A value in a small plate; its left edge.
    fn value_box(&mut self, ui: &mut Ui<'_>, [x, y, w]: [f32; 3], text: &str, over: bool, active: bool) -> f32 {
        let bw = (ui.width(text, medium(13)) + 16.0).clamp(48.0, 132.0);
        let b = [x + w - bw, y + 3.0, bw, 20.0];
        ui.rect(b, 6.0, if active || over { S4 } else { S3 });
        ui.line([b[0] + 8.0, b[1], bw - 12.0, 20.0], text, medium(13), if active { INK } else { SOFT }, Align::Left);
        b[0]
    }

    /// A text setting being typed: the caret stays in sight, with what is selected.
    fn edit_box(&mut self, ui: &mut Ui<'_>, [x, y, w]: [f32; 3], f: &kit::Field) -> f32 {
        let font = medium(13);
        let bw = 132.0;
        let b = [x + w - bw, y + 3.0, bw, 20.0];
        ui.rect(b, 6.0, S4);
        let room = bw - 16.0;
        let chars: Vec<char> = f.text.chars().collect();
        let (caret, shown) = (f.caret().min(chars.len()), |a: usize, z: usize| -> String {
            if f.secret { "•".repeat(z - a) } else { chars[a..z].iter().collect() }
        });
        // The text before the caret loses its start until it fits; what follows fills the room left.
        let mut from = 0;
        while from < caret && ui.width(&shown(from, caret), font) > room {
            from += 1;
        }
        let mut to = caret;
        while to < chars.len() && ui.width(&shown(from, to + 1), font) <= room {
            to += 1;
        }
        let lead = ui.width(&shown(from, caret), font);
        if let Some((a, z)) = f.selection() {
            let (a, z) = (a.clamp(from, to), z.clamp(from, to));
            let (sa, sz) = (ui.width(&shown(from, a), font), ui.width(&shown(from, z), font));
            ui.rect([b[0] + 8.0 + sa, b[1] + 3.0, sz - sa, 14.0], 3.0, fade(ui.cx.accent, 0.35));
        }
        ui.text([b[0] + 8.0, (b[1] + (20.0 - font.line()) / 2.0).round()], &shown(from, to), font, INK);
        if (ui.cx.now_ms / 530).is_multiple_of(2) && f.selection().is_none() {
            ui.rect([b[0] + 9.0 + lead, b[1] + 4.0, 1.5, 12.0], 0.0, INK);
        }
        b[0]
    }

    /// A choice setting's dropdown, under (or over) its button.
    pub(super) fn dropdown(&self, ui: &mut Ui<'_>, r: &Registry, i: usize, j: usize, by: Rect) {
        let (Kind::Choice(options), Value::Choice(now)) = (&r.info(i).settings[j].kind, &r.state(i).values[j]) else {
            return;
        };
        let widest = options.iter().map(|o| ui.width(&tr(o), medium(13))).fold(0.0, f32::max);
        let w = (widest + 50.0).max(by[2]);
        let tall = options.len() as f32 * 26.0 + 8.0;
        let screen = ui.cx.size;
        let x = (by[0] + by[2] - w).clamp(8.0, (screen[0] - w - 8.0).max(8.0));
        let below = by[1] + by[3] + 4.0;
        let y = if below + tall > screen[1] - 8.0 { (by[1] - tall - 4.0).max(8.0) } else { below };
        ui.rect([x, y, w, tall], 10.0, kit::POP);
        for (k, name) in options.iter().enumerate() {
            let rr = [x + 4.0, y + 4.0 + k as f32 * 26.0, w - 8.0, 26.0];
            if ui.hover(rr) {
                ui.rect(rr, 6.0, S3);
            }
            ui.line(
                [rr[0] + 10.0, rr[1], rr[2] - 34.0, rr[3]],
                &tr(name),
                medium(13),
                if k == *now { INK } else { SOFT },
                Align::Left,
            );
            if k == *now {
                ui.icon("check", [rr[0] + rr[2] - 22.0, rr[1] + 7.0], 12.0, ui.cx.accent);
            }
            ui.hit(rr, Hit::Option { i, j, k });
        }
    }
}
