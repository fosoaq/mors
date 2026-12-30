//! The title screen, free of game types: the panorama (a black hole, drawn as a cube of pictures
//! turning as vanilla's panorama does), the logo with "MORS" in Morse code under it and a Latin motto,
//! the main buttons, a row of icon buttons bottom right, the track playing and the version.
//! Pointed at, the motto shows its translation under it. `frame` lays it out and returns what to
//! draw; with Mors' menu off, `original` draws only the icon buttons, over the game's own menu.
//! `press` answers with what the last frame had under the pointer.
//!
//! Minimal on purpose: quiet glass plates with a line icon, one faint line for the track. Laid out
//! in the kit's design pixels. The panorama's faces are cut from NASA's black hole flyby (SVS 14576, public domain).

use crate::kit::{self, Align, Ctx, Draw, Ui, elide, fade as tone, medium};
use crate::lang::tr;

/// What a button asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Singleplayer,
    Multiplayer,
    Options,
    Quit,
    /// The click GUI.
    Modules,
    /// The HUD editor.
    Hud,
    Profiles,
    Accounts,
    Proxies,
    Mods,
    /// Between Mors' main menu and the game's own.
    Menu,
}

/// What the screen shows besides itself.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub version: String,
    /// The game's panorama speed (Accessibility: 1 vanilla's, 0 still).
    pub spin: f32,
    /// "Artist — Title" of what plays now.
    pub track: Option<String>,
    /// The game's language is Russian (the motto's translation, and its rare joke).
    pub russian: bool,
}

/// A motto and what it means.
#[derive(Debug, PartialEq, Eq)]
pub struct Motto {
    pub latin: &'static str,
    pub english: &'static str,
    pub russian: &'static str,
}

const fn motto(latin: &'static str, english: &'static str, russian: &'static str) -> Motto {
    Motto { latin, english, russian }
}

/// The mottos under the logo, one per launch.
pub const MOTTOS: [Motto; 8] = [
    motto("memento mori", "remember that you will die", "помни о смерти"),
    motto("mors certa, hora incerta", "death is certain, its hour is not", "смерть верна, час неведом"),
    motto("omnia mors aequat", "death makes all things equal", "смерть всех уравнивает"),
    motto("hodie mihi, cras tibi", "today it is me, tomorrow you", "сегодня мне, завтра тебе"),
    motto("mors ultima linea rerum est", "death is the last line of all things", "смерть — последняя черта всего"),
    motto(
        "pallida mors aequo pulsat pede",
        "pale death knocks at every door alike",
        "бледная смерть стучится ко всем равно",
    ),
    motto("quod sumus, hoc eritis", "what we are, you will be", "чем стали мы, тем станете и вы"),
    motto("mors omnibus communis", "death comes to all", "смерть — общий удел"),
];
/// In Russian, now and then: mors is also a cranberry drink. The joke is Russian in either
/// translation.
pub const JOKE: Motto =
    motto("mors certa, морс клюквенный", "смерть неизбежна, морс клюквенный", "смерть неизбежна, морс клюквенный");

/// "MORS" in Morse code.
pub const MORSE: &str = "-- --- .-. ...";
/// One Morse unit of the opening sound (`assets/mors/sounds/gui/morse.ogg`: 28 words a minute).
pub const MORSE_UNIT_MS: f32 = 1200.0 / 28.0;

/// The panorama's pictures (`assets/mors/textures/gui/title/`).
pub const PANORAMA: [(&str, Face); 6] = [
    ("mors:gui/title/panorama_front", Face::Front),
    ("mors:gui/title/panorama_right", Face::Right),
    ("mors:gui/title/panorama_back", Face::Back),
    ("mors:gui/title/panorama_left", Face::Left),
    ("mors:gui/title/panorama_up", Face::Up),
    ("mors:gui/title/panorama_down", Face::Down),
];
pub const LOGO: &str = "mors:gui/title/logo";
/// The logo for small sizes (the HUD's watermark): pictures have no mipmaps.
pub const LOGO_SMALL: &str = "mors:gui/title/logo_small";
/// The logo picture's height over its width.
pub const LOGO_RATIO: f32 = 212.0 / 1024.0;

/// The main buttons: what, icon, words. The last two share a row.
const MAIN: [(Choice, &str, &str); 4] = [
    (Choice::Singleplayer, "user", "Singleplayer"),
    (Choice::Multiplayer, "users", "Multiplayer"),
    (Choice::Options, "settings", "Options"),
    (Choice::Quit, "log-out", "Quit"),
];
/// The corner's buttons: what, icon, tooltip. The menu's switch is last, so it keeps the very
/// corner (its tooltip names the menu it goes to).
const CORNER: [(Choice, &str, &str); 7] = [
    (Choice::Modules, "layers", "Modules"),
    (Choice::Hud, "layout-dashboard", "HUD editor"),
    (Choice::Profiles, "sliders-horizontal", "Profiles"),
    (Choice::Accounts, "user", "Accounts"),
    (Choice::Proxies, "network", "Proxies"),
    (Choice::Mods, "puzzle", "Mods"),
    (Choice::Menu, "undo-2", "Original menu"),
];
/// The switch's tooltip over the game's menu.
const BACK: &str = "Mors menu";
/// Over the game's menu the row stands this far off the bottom, above the game's own line there.
const ORIGINAL_BOTTOM: f32 = 48.0;
/// The translation fades in under the motto, and out again, in this long.
const MOTTO_FADE_MS: f32 = 140.0;

// The page is laid out as the game's own screens are, in GUI pixels (here four design pixels each,
// `kit::fit_by_gui`): a button 20 high, a gap of 4, a margin of 8, and a width that follows the screen.
const MARGIN: f32 = 32.0;
const BUTTON_H: f32 = 80.0;
const GAP: f32 = 16.0;
const ICON_BOX: f32 = 80.0;
const ICON_GAP: f32 = 16.0;

/// The main buttons' width: three tenths of the screen, between 120 and 170 GUI pixels.
fn button_w(w: f32) -> f32 {
    (w * 0.3).clamp(480.0, 680.0)
}
/// The page fades in this fast, all of it at once; its buttons answer from the first frame.
const INTRO_MS: f32 = 120.0;
/// A plate lights up under the pointer in this long.
const HOVER_MS: f32 = 80.0;
/// Not drawn for this long: the screen was left (Options, a world...).
const AWAY_MS: u64 = 400;

const SHADE: u32 = 0x3000_0000;
const FILL: u32 = 0xBD0E_0E12;
const FILL_HOVER: u32 = 0xE626_262C;
const TEXT: u32 = 0xFFD8_D6D2;
const BRIGHT: u32 = 0xFFFF_FFFF;
const CORNER_INK: u32 = 0xA0FF_FFFF;
const TRACK_INK: u32 = 0x80FF_FFFF;
const VERSION_INK: u32 = 0x66FF_FFFF;
const MOTTO_INK: u32 = 0x9EFF_FFFF;
const MOTTO_HOVER: u32 = 0xD8FF_FFFF;
const MOTTO_MEANING: u32 = 0x90FF_FFFF;

#[derive(Default)]
pub struct State {
    /// When the screen was first drawn this launch (the intro and the Morse lighting run once).
    first_ms: Option<u64>,
    last_ms: Option<u64>,
    motto: Option<&'static Motto>,
    /// How far the translation under the motto has come in, 0..1.
    motto_shown: f32,
    hits: Vec<([f32; 4], Choice)>,
    /// How lit each button is, 0..1.
    lit: Vec<(Choice, f32)>,
    /// The opening sound is due (taken by the game side once).
    pub sound_due: bool,
    /// The click GUI over the page (`Some(true)`: the HUD editor): the game can't open Mors' own
    /// screen over the title, so the page hosts the menu itself.
    pub overlay: Option<bool>,
    /// The game was still loading under Mors' splash: the logo is already up.
    splashed: bool,
    /// The camera's turn, degrees, and when it last turned.
    yaw: f32,
    turned_ms: Option<u64>,
}

impl Choice {
    /// Whether the title's own request does it (`ClientHost::request_title`), not the page.
    pub fn request(self) -> bool {
        !matches!(
            self,
            Choice::Modules | Choice::Hud | Choice::Profiles | Choice::Accounts | Choice::Proxies | Choice::Menu
        )
    }
}

/// A rectangle as a picture quad: corners clockwise from the top left, the whole picture.
pub fn picture(name: &'static str, [x, y, w, h]: [f32; 4], tint: u32) -> Draw {
    Draw::Picture {
        name,
        quad: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
        uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        tint,
    }
}

/// The cube's faces, in the camera's frame of x right, y up, z forward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Front,
    Right,
    Back,
    Left,
    Up,
    Down,
}

impl Face {
    /// The point of the cube at picture coordinates `u` right, `v` down, both in -1..1 (the same
    /// mapping the faces were cut with from the flyby's equirectangular frame).
    fn point(self, u: f32, v: f32) -> [f32; 3] {
        match self {
            Face::Front => [u, -v, 1.0],
            Face::Right => [1.0, -v, -u],
            Face::Back => [-u, -v, -1.0],
            Face::Left => [-1.0, -v, u],
            Face::Up => [u, 1.0, v],
            Face::Down => [u, -1.0, -v],
        }
    }
}

/// Cells per face side: small enough that the pictures' straight cuts don't show.
const CELLS: usize = 16;
/// The camera: its vertical field of view and its look a little down.
const FOV_DEG: f32 = 72.0;
const PITCH_DEG: f32 = -7.0;
/// Degrees a second the camera turns at the game's panorama speed 1, as vanilla's cube
/// (`PanoramaRenderer`: 0.1 degrees a tick).
const SPIN_DEG_S: f32 = 2.0;

/// The panorama as picture quads filling `size`, the camera turned `yaw_deg` from the black hole.
pub fn panorama(size: [f32; 2], yaw_deg: f32) -> Vec<Draw> {
    let yaw = yaw_deg.to_radians();
    let pitch = PITCH_DEG.to_radians();
    let [w, h] = size;
    let f = (h / 2.0) / (FOV_DEG.to_radians() / 2.0).tan();
    let (sy, cy, sp, cp) = (yaw.sin(), yaw.cos(), pitch.sin(), pitch.cos());
    // World to camera: turn by -yaw about y, then by -pitch about x; then onto the screen.
    let project = |[x, y, z]: [f32; 3]| -> Option<[f32; 2]> {
        let (x1, z1) = (x * cy - z * sy, x * sy + z * cy);
        let (y2, z2) = (y * cp - z1 * sp, y * sp + z1 * cp);
        (z2 > 0.05).then_some([w / 2.0 + f * x1 / z2, h / 2.0 - f * y2 / z2])
    };
    let mut out = Vec::new();
    let step = 2.0 / CELLS as f32;
    for (name, face) in PANORAMA {
        let corners: Vec<Option<[f32; 2]>> = (0..=CELLS)
            .flat_map(|j| (0..=CELLS).map(move |i| (i, j)))
            .map(|(i, j)| project(face.point(-1.0 + i as f32 * step, -1.0 + j as f32 * step)))
            .collect();
        let at = |i: usize, j: usize| corners[j * (CELLS + 1) + i];
        for j in 0..CELLS {
            for i in 0..CELLS {
                let (Some(a), Some(b), Some(c), Some(d)) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1))
                else {
                    continue;
                };
                let xs = [a[0], b[0], c[0], d[0]];
                let ys = [a[1], b[1], c[1], d[1]];
                let off = xs.iter().all(|&x| x < 0.0)
                    || xs.iter().all(|&x| x > w)
                    || ys.iter().all(|&y| y < 0.0)
                    || ys.iter().all(|&y| y > h);
                if off {
                    continue;
                }
                let (u0, u1) = (i as f32 / CELLS as f32, (i + 1) as f32 / CELLS as f32);
                let (v0, v1) = (j as f32 / CELLS as f32, (j + 1) as f32 / CELLS as f32);
                out.push(Draw::Picture {
                    name,
                    quad: [a, b, c, d],
                    uv: [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
                    tint: 0xFFFF_FFFF,
                });
            }
        }
    }
    out
}

type Page<'a> = Ui<'a, Choice>;

impl State {
    /// How lit `choice`'s plate is now: towards the pointer being on it, over `HOVER_MS`.
    fn lit(&mut self, choice: Choice, on: bool, step_ms: f32) -> f32 {
        let n = self.lit.iter().position(|(c, _)| *c == choice).unwrap_or_else(|| {
            self.lit.push((choice, 0.0));
            self.lit.len() - 1
        });
        let step = step_ms / HOVER_MS;
        let v = &mut self.lit[n].1;
        *v = (*v + if on { step } else { -step }).clamp(0.0, 1.0);
        *v
    }

    /// A main button: a glass plate, its icon (accent under the pointer) and its words.
    fn button(
        &mut self,
        page: &mut Page<'_>,
        r: kit::Rect,
        (choice, icon, label): (Choice, &'static str, &str),
        p: f32,
        step_ms: f32,
    ) {
        let lit = self.lit(choice, page.hover(r), step_ms);
        page.rect(r, 16.0, tone(kit::mix(FILL, FILL_HOVER, lit), p));
        // The icon and the label as one group, in the middle of the button.
        let label = elide(&tr(label), (r[2] - 42.0 - 24.0 - 16.0).max(0.0), medium(40), page.cx.width);
        let tw = page.width(&label, medium(40));
        let left = r[0] + ((r[2] - (42.0 + 24.0 + tw)) / 2.0).max(8.0).round();
        page.icon(icon, [left, r[1] + (r[3] - 42.0) / 2.0], 42.0, tone(kit::mix(kit::DIM, page.cx.accent, lit), p));
        page.line(
            [left + 66.0, r[1], tw + 2.0, r[3]],
            &label,
            medium(40),
            tone(kit::mix(TEXT, BRIGHT, lit), p),
            Align::Left,
        );
        page.hit(r, choice);
    }

    /// The corner's icon buttons ending at `right`, `bottom`, the last in the very corner: in
    /// one row, or in rows of `columns` upwards. `mors`: Mors' own menu is the one showing.
    #[allow(clippy::too_many_arguments)]
    fn corner(
        &mut self,
        page: &mut Page<'_>,
        right: f32,
        bottom: f32,
        columns: usize,
        p: f32,
        mors: bool,
        step_ms: f32,
    ) {
        let mut tip = None;
        for (k, (choice, icon, label)) in CORNER.into_iter().rev().enumerate() {
            let (column, row) = (k % columns, k / columns);
            let r = [
                right - ICON_BOX - column as f32 * (ICON_BOX + ICON_GAP),
                bottom - ICON_BOX - row as f32 * (ICON_BOX + ICON_GAP),
                ICON_BOX,
                ICON_BOX,
            ];
            let lit = self.lit(choice, page.hover(r), step_ms);
            // Over the game's own menu the icons need a plate to be seen on any panorama.
            let plate = if mors { tone(FILL_HOVER, lit) } else { kit::mix(FILL, FILL_HOVER, lit) };
            if plate >> 24 != 0 {
                page.rect(r, 16.0, tone(plate, p));
            }
            page.icon_in(r, icon, 52.0, tone(kit::mix(CORNER_INK, BRIGHT, lit), p));
            page.hit(r, choice);
            if page.hover(r) {
                tip = Some((r[0] + r[2], r[1], if choice == Choice::Menu && !mors { BACK } else { label }));
            }
        }
        if let Some((right, y, label)) = tip {
            let label = tr(label);
            let w = page.width(&label, medium(34)) + 28.0;
            let r = [right - w, y - 62.0, w, 52.0];
            page.rect(r, 10.0, kit::POP);
            page.line([r[0] + 14.0, r[1], r[2], r[3]], &label, medium(34), kit::INK, Align::Left);
        }
    }
}

/// How many of the corner's buttons stand in a row over the game's menu, whose own buttons reach
/// 100 GUI px either side of the middle down to 116 under a quarter of the height (`gui` design
/// pixels in a GUI pixel): all of them, unless the row would run into those; then as few even
/// rows as fit beside them.
fn original_columns([w, h]: [f32; 2], gui: f32) -> usize {
    let n = CORNER.len();
    let step = ICON_BOX + ICON_GAP;
    let (buttons_right, buttons_bottom) = (w / 2.0 + 101.0 * gui, h / 4.0 + (48.0 + 117.0) * gui);
    if w - MARGIN - n as f32 * step >= buttons_right || h - ORIGINAL_BOTTOM - ICON_BOX >= buttons_bottom + ICON_GAP {
        return n;
    }
    let fit = (((w - MARGIN - buttons_right) / step).floor().max(1.0) as usize).min(n);
    n.div_ceil(n.div_ceil(fit))
}

impl State {
    /// What the last frame's hit under `at` asks for.
    pub fn press(&self, at: [f32; 2]) -> Option<Choice> {
        kit::at(&self.hits, at).map(|(_, c)| c)
    }

    /// Whether the last frame had a button under `at`.
    pub fn covers(&self, at: [f32; 2]) -> bool {
        kit::at(&self.hits, at).is_some()
    }

    /// The time since the last frame, for what moves.
    fn step(&mut self, now_ms: u64) -> f32 {
        let step = self.last_ms.map_or(0, |l| now_ms.saturating_sub(l).min(100));
        self.last_ms = Some(now_ms);
        step as f32
    }

    /// The game's own menu is showing: only the corner's buttons over it, in their places at once.
    /// `gui`: design pixels in one of the game's GUI pixels.
    pub fn original(&mut self, cx: &Ctx<'_>, gui: f32) -> Vec<Draw> {
        let step = self.step(cx.now_ms);
        let mut page = Page::new(cx);
        self.corner(
            &mut page,
            cx.size[0] - MARGIN,
            cx.size[1] - ORIGINAL_BOTTOM,
            original_columns(cx.size, gui),
            1.0,
            false,
            step,
        );
        self.hits = page.hits;
        page.draws
    }

    /// The motto of this launch, picked by `seed` the first time.
    fn motto(&mut self, seed: u64, russian: bool) -> &'static Motto {
        self.motto.get_or_insert_with(|| {
            // splitmix64: a spread of the launch's clock.
            let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            if russian && z.is_multiple_of(12) { &JOKE } else { &MOTTOS[(z >> 8) as usize % MOTTOS.len()] }
        })
    }

    /// The motto centred at `y`: pointed at, it brightens and its translation fades in under it
    /// (the motto stays where it is); once the pointer leaves, the translation fades out.
    /// `step_ms` since the last frame.
    fn motto_line(&mut self, page: &mut Page<'_>, motto: &Motto, russian: bool, y: f32, p: f32, step_ms: f32) {
        let w = page.cx.size[0];
        let meaning = if russian { motto.russian } else { motto.english };
        let (latin_w, meaning_w) = (page.width(motto.latin, medium(40)), page.width(meaning, medium(34)));
        // The pointed zone is as wide as the longer line, and takes in the translation while it
        // shows, so the pointer going down to it doesn't lose it.
        let wide = latin_w.max(meaning_w) + 24.0;
        let below = if self.motto_shown > 0.0 { 48.0 } else { 0.0 };
        let pointed = page.hover([(w - wide) / 2.0, y - 6.0, wide, 56.0 + below]);
        let step = step_ms / MOTTO_FADE_MS;
        self.motto_shown = (self.motto_shown + if pointed { step } else { -step }).clamp(0.0, 1.0);
        let shown = kit::ease(self.motto_shown);
        page.text(
            [((w - latin_w) / 2.0).round(), y],
            motto.latin,
            medium(40),
            tone(kit::mix(MOTTO_INK, MOTTO_HOVER, shown), p),
        );
        if self.motto_shown > 0.0 {
            page.text([((w - meaning_w) / 2.0).round(), y + 48.0], meaning, medium(34), tone(MOTTO_MEANING, p * shown));
        }
    }

    /// The camera turned for this frame (vanilla's speed times `spin`); away from the screen it
    /// waits where it was.
    fn turn(&mut self, now_ms: u64, spin: f32) {
        let dt = self.turned_ms.map_or(0.0, |t| now_ms.saturating_sub(t).min(250) as f32 / 1000.0);
        self.turned_ms = Some(now_ms);
        self.yaw = (self.yaw - dt * SPIN_DEG_S * spin.max(0.0)) % 360.0;
    }

    /// What shows while the game still loads (before the title takes clicks): the panorama, the
    /// logo and the Morse line running as a loading indicator, nothing to press. The title's
    /// first frame goes on from here, so nothing jumps.
    pub fn splash(&mut self, size: [f32; 2], accent: u32, now_ms: u64, spin: f32) -> Vec<Draw> {
        let first = *self.first_ms.get_or_insert(now_ms);
        self.splashed = true;
        self.turn(now_ms, spin);
        let [w, h] = size;
        let mut out = panorama(size, self.yaw);
        out.push(Draw::Rect { r: [0.0, 0.0, w, h], radius: 0.0, color: SHADE });
        // One symbol after another lights and dims again, round and round.
        let t = now_ms.saturating_sub(first) as f32;
        let count = MORSE.chars().filter(|c| *c != ' ').count() as f32;
        let head = (t / 110.0) % (count + 4.0);
        head_draws(&mut out, size, accent, 1.0, &|k| (1.0 - (head - k as f32).abs() / 2.5).clamp(0.0, 1.0));
        out
    }

    /// Lays out the page for `cx`.
    pub fn frame(&mut self, cx: &Ctx<'_>, facts: &Facts) -> Vec<Draw> {
        let now_ms = cx.now_ms;
        if !self.sound_due && self.last_ms.is_none() {
            // The page's first frame this launch (after the splash, if there was one).
            self.sound_due = true;
            self.first_ms = Some(now_ms);
        }
        let first = *self.first_ms.get_or_insert(now_ms);
        // Back after a while away: no intro again, everything in place at once.
        if self.last_ms.is_some_and(|l| now_ms.saturating_sub(l) > AWAY_MS) {
            self.first_ms = Some(now_ms.saturating_sub(10_000));
            self.motto_shown = 0.0;
            self.lit.clear();
        }
        let step = self.step(now_ms);
        let elapsed = now_ms.saturating_sub(self.first_ms.unwrap_or(first)) as f32;
        let p = (elapsed / INTRO_MS).clamp(0.0, 1.0);
        let motto = self.motto(first, facts.russian);

        let [w, h] = cx.size;
        self.turn(now_ms, facts.spin);
        let mut page = Page::new(cx);
        page.draws = panorama(cx.size, self.yaw);
        page.rect([0.0, 0.0, w, h], 0.0, SHADE);

        // The logo (already up after the splash), "MORS" in Morse under it, lit as the opening
        // sound plays it, and the motto.
        let logo = if self.splashed { 1.0 } else { p };
        let starts = morse_starts();
        let my = head_draws(&mut page.draws, cx.size, cx.accent, logo, &|k| {
            kit::ease((elapsed - starts[k] * MORSE_UNIT_MS) / 90.0)
        });
        self.motto_line(&mut page, motto, facts.russian, my + 28.0, p, step);

        // The main buttons, in the black hole's shadow below the disk: wide enough for every
        // label (a half-width button in Russian can need more than the default minimum).
        let need = |(_, _, label): &(Choice, &str, &str)| page.width(&tr(label), medium(40)) + 42.0 + 24.0 + 48.0;
        let full_need = need(&MAIN[0]).max(need(&MAIN[1]));
        let half_need = need(&MAIN[2]).max(need(&MAIN[3]));
        let bw = button_w(w).max(full_need).max(half_need * 2.0 + GAP).min(w - 2.0 * MARGIN).round();
        let x = ((w - bw) / 2.0).round();
        let tall = 3.0 * BUTTON_H + 2.0 * GAP;
        let y = (h * 0.55).max(my + 120.0).min(h - MARGIN - ICON_BOX - 48.0 - tall).round();
        let half = ((bw - GAP) / 2.0).floor();
        for (k, main) in MAIN.into_iter().enumerate() {
            let r = match k {
                0 | 1 => [x, y + k as f32 * (BUTTON_H + GAP), bw, BUTTON_H],
                _ => [x + (k - 2) as f32 * (bw - half), y + 2.0 * (BUTTON_H + GAP), half, BUTTON_H],
            };
            self.button(&mut page, r, main, p, step);
        }

        self.corner(&mut page, w - MARGIN, h - MARGIN, CORNER.len(), p, true, step);

        // The track playing, and the version.
        if let Some(track) = &facts.track {
            let shown = elide(track, w * 0.34, medium(34), cx.width);
            let tw = page.width(&shown, medium(34));
            page.text([((w - tw) / 2.0).round(), h - MARGIN - 38.0], &shown, medium(34), tone(TRACK_INK, p));
        }
        page.text(
            [MARGIN + 6.0, h - MARGIN - 38.0],
            &format!("Mors {}", facts.version),
            medium(34),
            tone(VERSION_INK, p),
        );

        self.hits = page.hits;
        page.draws
    }
}

/// When each Morse symbol's tone starts in the opening sound, in units.
fn morse_starts() -> Vec<f32> {
    let mut unit = 0.0;
    let mut out = Vec::new();
    for c in MORSE.chars() {
        match c {
            '.' => {
                out.push(unit);
                unit += 2.0;
            }
            '-' => {
                out.push(unit);
                unit += 4.0;
            }
            _ => unit += 2.0,
        }
    }
    out
}

/// The logo (alpha `p`) and "MORS" in Morse under it, symbol `k` lit `lit(k)` (0..1); the Morse
/// line's bottom. The splash and the page draw it alike, so the page takes over in place.
fn head_draws(out: &mut Vec<Draw>, [w, h]: [f32; 2], accent: u32, p: f32, lit: &dyn Fn(usize) -> f32) -> f32 {
    let lw = (w * 0.24).clamp(360.0, 680.0);
    let lh = lw * LOGO_RATIO;
    let ly = (h * 0.11).round();
    out.push(picture(LOGO, [((w - lw) / 2.0).round(), ly, lw, lh], tone(BRIGHT, p)));
    let (dot, dash, gap, letter) = (8.0, 24.0, 8.0, 20.0);
    let symbols: Vec<char> = MORSE.chars().collect();
    let width: f32 = symbols
        .iter()
        .enumerate()
        .map(|(k, &c)| {
            let len = match c {
                '.' => dot,
                '-' => dash,
                _ => letter - gap,
            };
            len + if k + 1 < symbols.len() { gap } else { 0.0 }
        })
        .sum();
    let my = (ly + lh + 32.0).round();
    let mut x = ((w - width) / 2.0).round();
    let mut k = 0;
    for &c in &symbols {
        let len = match c {
            '.' => dot,
            '-' => dash,
            _ => {
                x += letter;
                continue;
            }
        };
        out.push(Draw::Rect {
            r: [x, my, len, dot],
            radius: 4.0,
            color: tone(accent | 0xFF00_0000, p * (0.15 + 0.85 * lit(k))),
        });
        x += len + gap;
        k += 1;
    }
    my + dot
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::kit::tests::fixed;

    fn cx(size: [f32; 2], mouse: [f32; 2], now_ms: u64) -> Ctx<'static> {
        Ctx { size, mouse, now_ms, accent: kit::AMBER, width: &fixed }
    }

    const HD: [f32; 2] = [1920.0, 1080.0];
    const AWAY: [f32; 2] = [0.0, 0.0];

    fn facts() -> Facts {
        Facts { version: "0.12.0".into(), spin: 1.0, track: Some("Artist — Track".into()), russian: false }
    }

    fn centre(s: &State, c: Choice) -> [f32; 2] {
        let (r, _) = s.hits.iter().find(|(_, h)| *h == c).expect("drawn");
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn buttons_answer_from_the_first_frame() {
        let mut s = State::default();
        s.frame(&cx(HD, AWAY, 1_000), &facts());
        assert!(s.sound_due, "the opening sound is asked for the first time");
        for c in MAIN.iter().map(|m| m.0).chain(CORNER.iter().map(|c| c.0)) {
            assert_eq!(s.press(centre(&s, c)), Some(c), "{c:?}");
        }
        assert_eq!(s.press([1.0, 1.0]), None);
    }

    #[test]
    fn everything_fits_any_screen() {
        let mut s = State::default();
        for size in [[800.0, 600.0], [1280.0, 720.0], HD, [2520.0, 1080.0], [1080.0, 1080.0]] {
            s.frame(&cx(size, AWAY, 9_000), &facts());
            for (n, (r, c)) in s.hits.iter().enumerate() {
                assert!(
                    r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= size[0] && r[1] + r[3] <= size[1],
                    "{c:?} {r:?} in {size:?}"
                );
                for (o, other) in &s.hits[..n] {
                    let apart =
                        r[0] >= o[0] + o[2] || r[0] + r[2] <= o[0] || r[1] >= o[1] + o[3] || r[1] + r[3] <= o[1];
                    assert!(apart, "{c:?} on {other:?} in {size:?}");
                }
            }
        }
    }

    #[test]
    fn a_button_lights_up_fast_under_the_pointer() {
        let mut s = State::default();
        s.frame(&cx(HD, AWAY, 9_000), &facts());
        let at = centre(&s, Choice::Multiplayer);
        s.frame(&cx(HD, at, 9_040), &facts());
        let half = s.lit.iter().find(|l| l.0 == Choice::Multiplayer).unwrap().1;
        assert!((half - 0.5).abs() < 0.01, "{half}");
        s.frame(&cx(HD, at, 9_080), &facts());
        assert!(s.lit.iter().all(|(c, v)| *v == if *c == Choice::Multiplayer { 1.0 } else { 0.0 }));
    }

    #[test]
    fn panorama_covers_the_screen() {
        let size = [640.0, 360.0];
        for t in [0.0, 37.0, 90.0, 133.0, 180.0, 251.0, -300.0] {
            let draws = panorama(size, t);
            assert!(draws.len() > 50);
            // Every screen point lands in some quad's bounding box (no holes at the edges).
            for (px, py) in [(1.0, 1.0), (639.0, 1.0), (320.0, 180.0), (1.0, 359.0), (639.0, 359.0)] {
                let covered = draws.iter().any(|d| match d {
                    Draw::Picture { quad, .. } => {
                        let (x0, x1) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
                        let (y0, y1) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
                        px >= x0 && px <= x1 && py >= y0 && py <= y1
                    }
                    _ => false,
                });
                assert!(covered, "({px}, {py}) at {t}°");
            }
        }
    }

    #[test]
    fn the_front_face_is_ahead() {
        // At rest the screen's centre shows the front face's middle, a little above it (the camera
        // looks down).
        let draws = panorama([640.0, 360.0], 0.0);
        let centre = draws.iter().find_map(|d| match d {
            Draw::Picture { name, quad, uv, .. } if *name == PANORAMA[0].0 => {
                let inside = quad[0][0] <= 320.0 && quad[1][0] >= 320.0 && quad[0][1] <= 180.0 && quad[3][1] >= 180.0;
                inside.then_some(uv[0])
            }
            _ => None,
        });
        let [u, v] = centre.expect("front face at the centre");
        assert!((0.4..=0.55).contains(&u), "{u}");
        assert!((0.5..=0.65).contains(&v), "{v}");
    }

    #[test]
    fn the_camera_turns_at_the_games_speed() {
        let mut s = State::default();
        let f = Facts { spin: 1.0, ..facts() };
        for k in 0..=100 {
            s.frame(&cx(HD, AWAY, 1_000 + k * 100), &f);
        }
        assert!((s.yaw + 20.0).abs() < 0.01, "10 s at 2°/s: {}", s.yaw);
        // A long while away turns it no further than one short step.
        s.frame(&cx(HD, AWAY, 60_000), &f);
        assert!(s.yaw > -20.6);
        let still = Facts { spin: 0.0, ..facts() };
        let y = s.yaw;
        s.frame(&cx(HD, AWAY, 60_100), &still);
        assert_eq!(s.yaw, y);
    }

    #[test]
    fn the_splash_hands_over_in_place() {
        let mut s = State::default();
        let size = HD;
        let splash = s.splash(size, 0xFFFF_9A4D, 1_000, 1.0);
        assert!(s.press([320.0, 200.0]).is_none() && s.hits.is_empty(), "nothing to press while loading");
        let s1 = s.splash(size, 0xFFFF_9A4D, 2_000, 1.0);
        assert!(s.yaw < 0.0, "the camera turns under the splash too");
        let logo = |d: &[Draw]| {
            d.iter()
                .find_map(|d| match d {
                    Draw::Picture { name, quad, tint, .. } if *name == LOGO => Some((quad[0], *tint)),
                    _ => None,
                })
                .unwrap()
        };
        let yaw = s.yaw;
        let page = s.frame(&cx(size, AWAY, 2_016), &facts());
        assert_eq!(logo(&page), logo(&s1), "the logo stays where the splash had it, fully shown");
        assert!(s.yaw <= yaw && s.yaw > yaw - 1.0, "the turn goes on");
        assert!(s.sound_due, "the page's first frame asks for the opening sound");
        assert_eq!(logo(&splash).0, logo(&page).0);
    }

    #[test]
    fn a_motto_per_launch() {
        let mut s = State::default();
        let a = s.motto(1, false);
        assert_eq!(s.motto(2, false), a, "kept for the launch");
        let mut seen = std::collections::HashSet::new();
        for seed in 0..200 {
            seen.insert(State::default().motto(seed, false).latin);
        }
        assert!(seen.len() >= 6, "the launches see different mottos");
        assert!(!seen.contains(JOKE.latin), "the joke is for Russian only");
        assert!((0..400).any(|seed| *State::default().motto(seed, true) == JOKE));
    }

    /// Whether `draws` has a line of text `text`, and its alpha.
    fn line(draws: &[Draw], text: &str) -> Option<u32> {
        draws.iter().find_map(|d| match d {
            Draw::Type { text: t, color, .. } if t == text => Some(color >> 24),
            _ => None,
        })
    }

    #[test]
    fn the_translation_comes_in_under_the_motto_while_pointed_at() {
        for russian in [false, true] {
            let mut s = State::default();
            let f = Facts { russian, ..facts() };
            let away = AWAY;
            s.frame(&cx(HD, away, 1_000), &f);
            let m = s.motto.unwrap();
            let meaning = if russian { m.russian } else { m.english };
            let mut now = 1_000;
            let mut run = |s: &mut State, mouse, ms: u64| {
                let mut last = Vec::new();
                for _ in 0..ms / 16 {
                    now += 16;
                    last = s.frame(&cx(HD, mouse, now), &f);
                }
                last
            };
            // Where the motto stands once the intro is over.
            let rest = run(&mut s, away, 2_000);
            let at = rest
                .iter()
                .find_map(|d| match d {
                    Draw::Type { at, text, .. } if text == m.latin => Some([960.0, at[1] + 8.0]),
                    _ => None,
                })
                .unwrap();
            assert!(line(&rest, meaning).is_none(), "no translation unless pointed at");
            let pointed = run(&mut s, at, 400);
            assert!(line(&pointed, m.latin).is_some(), "the motto stays where it was");
            assert_eq!(line(&pointed, meaning), Some(0x90), "the translation shows in full");
            // The pointer going down to the translation keeps it.
            let down = [at[0], at[1] + 30.0];
            assert!(line(&run(&mut s, down, 200), meaning).is_some());
            let left = run(&mut s, away, 400);
            assert!(line(&left, meaning).is_none(), "gone once the pointer has left");
            assert!(line(&left, m.latin).is_some());
        }
    }

    #[test]
    fn over_the_games_menu_only_the_corner_and_clear_of_its_buttons() {
        let mut s = State::default();
        // Screens in the game's GUI pixels, with its GUI scale: its smallest, and larger ones.
        for (gui, scale) in [
            ([320.0, 240.0], 2.0),
            ([427.0, 240.0], 3.0),
            ([640.0, 360.0], 3.0),
            ([480.0, 270.0], 4.0),
            ([860.0, 360.0], 4.0),
        ] {
            let fit = kit::fit_by_gui(gui, scale, 100.0);
            let [w, h] = fit.size;
            let per = 1.0 / fit.k;
            let draws = s.original(&cx(fit.size, AWAY, 1_000), per);
            assert!(draws.iter().all(|d| !matches!(d, Draw::Type { .. })), "no motto or version");
            assert_eq!(s.hits.len(), CORNER.len());
            let game = [w / 2.0 - 100.0 * per, h / 4.0 + 48.0 * per, 200.0 * per, 116.0 * per];
            for (r, c) in &s.hits {
                assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= w && r[1] + r[3] <= h, "{c:?} {r:?} in {gui:?}");
                let apart = r[0] >= game[0] + game[2]
                    || r[0] + r[2] <= game[0]
                    || r[1] >= game[1] + game[3]
                    || r[1] + r[3] <= game[1];
                assert!(apart, "{c:?} {r:?} on the game's buttons in {gui:?}");
            }
            assert_eq!(s.press(centre(&s, Choice::Modules)), Some(Choice::Modules));
            assert!(s.covers(centre(&s, Choice::Accounts)));
        }
    }

    #[test]
    fn the_switch_names_the_menu_it_goes_to() {
        let mut s = State::default();
        s.frame(&cx(HD, AWAY, 9_000), &facts());
        let there = centre(&s, Choice::Menu);
        let tip = |d: Vec<Draw>, want: &str| d.iter().any(|d| matches!(d, Draw::Type { text, .. } if text == want));
        assert!(tip(s.frame(&cx(HD, there, 9_016), &facts()), "Original menu"));
        s.original(&cx(HD, AWAY, 9_032), 4.0);
        let over = centre(&s, Choice::Menu);
        assert!(tip(s.original(&cx(HD, over, 9_048), 4.0), BACK));
    }

    #[test]
    fn every_text_of_the_title_has_its_russian() {
        let mut s = State::default();
        let f = Facts { russian: true, ..facts() };
        crate::lang::tests_force::set(Some(true));
        let draws = s.frame(&cx(HD, AWAY, 9_000), &f);
        let texts = |d: &[Draw]| -> Vec<String> {
            d.iter()
                .filter_map(|d| match d {
                    Draw::Type { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        let main = texts(&draws);
        for (choice, _, label) in MAIN {
            let want = tr(label);
            assert!(!main.iter().any(|t| t == label), "main button {label} stayed English");
            assert!(main.iter().any(|t| t == &*want), "main button {label} elided or missing");
            let r = s.hits.iter().find(|(_, c)| *c == choice).unwrap().0;
            let text_x = draws
                .iter()
                .find_map(|d| match d {
                    Draw::Type { at, text, .. } if text == &*want => Some(at[0]),
                    _ => None,
                })
                .unwrap();
            let tw = fixed(&want, medium(40));
            assert!(text_x - 66.0 >= r[0] + 16.0, "{choice:?} icon crowds left edge");
            assert!(text_x + tw <= r[0] + r[2] - 16.0, "{choice:?} text overflows right edge");
        }
        // Wide Cyrillic metrics (like Inter Medium at 1280x720) still keep half-width labels inside their plate.
        let wide = |text: &str, font: kit::Font| text.chars().count() as f32 * font.size as f32 * 0.72;
        let wide_cx = Ctx { size: [1280.0, 720.0], mouse: AWAY, now_ms: 9_000, accent: kit::AMBER, width: &wide };
        let mut ws = State::default();
        let wide_draws = ws.frame(&wide_cx, &f);
        for (choice, _, label) in MAIN {
            let want = tr(label);
            let r = ws.hits.iter().find(|(_, c)| *c == choice).unwrap().0;
            let text_x = wide_draws
                .iter()
                .find_map(|d| match d {
                    Draw::Type { at, text, .. } if text == &*want => Some(at[0]),
                    _ => None,
                })
                .expect("Russian label fits without eliding");
            let tw = wide(&want, medium(40));
            assert!(text_x - 66.0 >= r[0] + 16.0 && text_x + tw <= r[0] + r[2] - 16.0, "{choice:?} overflowed {r:?}");
        }
        for (choice, _, label) in CORNER {
            let at = centre(&s, choice);
            let tip_texts = texts(&s.frame(&cx(HD, at, 9_016), &f));
            assert!(!tip_texts.iter().any(|t| t == label), "corner tooltip {label} stayed English");
            assert!(tip_texts.iter().any(|t| t == &*tr(label)), "missing Russian tooltip for {label}");
        }
        s.original(&cx(HD, AWAY, 9_032), 4.0);
        let over = centre(&s, Choice::Menu);
        let back_texts = texts(&s.original(&cx(HD, over, 9_048), 4.0));
        assert!(back_texts.iter().any(|t| t == &*tr(BACK)), "missing Russian for {BACK}");
        assert!(!back_texts.iter().any(|t| t == BACK));
        crate::lang::tests_force::set(None);
    }
}
