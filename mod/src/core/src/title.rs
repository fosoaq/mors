//! The title screen, free of game types: the panorama (a black hole, drawn as a cube of pictures
//! turning as vanilla's panorama does), the logo with "MORS" in Morse code under it and a Latin motto,
//! the main buttons, a row of icon buttons bottom right, the track playing and the version.
//! Pointed at, the motto turns into its translation. `frame` lays it out and returns what to
//! draw; with Mors' menu off, `original` draws only the icon buttons, over the game's own menu.
//! `press` answers with what the last frame had under the pointer.
//!
//! Minimal on purpose: quiet glass plates, no icons on the main buttons, one faint line for the
//! track. The panorama's faces are cut from NASA's black hole flyby (SVS 14576, public domain).

use crate::gui::Draw;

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
    motto("pallida mors aequo pulsat pede", "pale death knocks at every door alike", "бледная смерть стучится ко всем равно"),
    motto("quod sumus, hoc eritis", "what we are, you will be", "чем стали мы, тем станете и вы"),
    motto("mors omnibus communis", "death comes to all", "смерть — общий удел"),
];
/// In Russian, now and then: mors is also a cranberry drink. The joke is Russian in either
/// translation.
pub const JOKE: Motto = motto("mors certa, морс клюквенный", "смерть неизбежна, морс клюквенный", "смерть неизбежна, морс клюквенный");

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

const MAIN: [(Choice, &str); 2] = [(Choice::Singleplayer, "Singleplayer"), (Choice::Multiplayer, "Multiplayer")];
/// The corner's buttons: what, icon, tooltip, whether it works yet. The menu's switch is last,
/// so it keeps the very corner (its tooltip names the menu it goes to).
const CORNER: [(Choice, &str, &str, bool); 6] = [
    (Choice::Modules, "mors:gui/title/icon_modules", "Modules", true),
    (Choice::Hud, "mors:gui/title/icon_hud", "HUD editor", true),
    (Choice::Profiles, "mors:gui/title/icon_profiles", "Profiles: soon", false),
    (Choice::Accounts, "mors:gui/title/icon_accounts", "Accounts: soon", false),
    (Choice::Mods, "mors:gui/title/icon_mods", "Mods", true),
    (Choice::Menu, "mors:gui/title/icon_menu", "Original menu", true),
];
/// The switch's tooltip over the game's menu.
const BACK: &str = "Mors menu";
/// Over the game's menu the row stands this far off the bottom, above the game's own line there.
const ORIGINAL_BOTTOM: f32 = 12.0;
/// The motto answers the pointer after this long on it (passing over it changes nothing), and
/// takes this long to turn into its translation or back.
const MOTTO_WAIT_MS: u64 = 150;
const MOTTO_TURN_MS: f32 = 220.0;

const MARGIN: f32 = 8.0;
const BUTTON_H: f32 = 20.0;
const GAP: f32 = 4.0;
const ICON_BOX: f32 = 20.0;
/// One part's fade-in, and how far below its place it starts.
const INTRO_MS: f32 = 420.0;
const RISE: f32 = 4.0;
/// Not drawn for this long: the screen was left (Options, a world...).
const AWAY_MS: u64 = 400;

const SHADE: u32 = 0x3000_0000;
const EDGE: u32 = 0x24FF_FFFF;
const EDGE_HOVER: u32 = 0x44FF_FFFF;
const FILL: u32 = 0xB80C_0C10;
const FILL_HOVER: u32 = 0xC81C_1D24;
const TEXT: u32 = 0xFFB8_BCC6;
const BRIGHT: u32 = 0xFFFF_FFFF;
const FAINTER: u32 = 0x55FF_FFFF;
const MOTTO_HOVER: u32 = 0xA0FF_FFFF;
const TIP: u32 = 0xEE05_0507;

#[derive(Default)]
pub struct State {
    /// When the screen was first drawn this launch (the intro and the Morse lighting run once).
    first_ms: Option<u64>,
    last_ms: Option<u64>,
    motto: Option<&'static Motto>,
    /// Since when the pointer rests on the motto.
    motto_pointed_ms: Option<u64>,
    /// How far the motto has turned into its translation, 0..1.
    motto_turn: f32,
    hits: Vec<([f32; 4], Choice, bool)>,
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
        !matches!(self, Choice::Modules | Choice::Hud | Choice::Profiles | Choice::Accounts | Choice::Menu)
    }
}

/// `color` with its alpha times `p`. Never fully clear: the game draws text of alpha 0 solid.
fn fade(color: u32, p: f32) -> u32 {
    let a = ((color >> 24) as f32 * p.clamp(0.0, 1.0)).round().clamp(4.0, 255.0) as u32;
    (a << 24) | (color & 0x00FF_FFFF)
}

/// `text` cut short with "…" to fit `max` px.
fn fit(text: &str, max: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    let cut = |c: &[char]| format!("{}…", c.iter().collect::<String>().trim_end());
    while chars.len() > 1 && measure(&cut(&chars)) > max {
        chars.pop();
    }
    cut(&chars)
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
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
        (z2 > 0.05).then(|| [w / 2.0 + f * x1 / z2, h / 2.0 - f * y2 / z2])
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
                let (Some(a), Some(b), Some(c), Some(d)) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)) else {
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
                out.push(Draw::Picture { name, quad: [a, b, c, d], uv: [[u0, v0], [u1, v0], [u1, v1], [u0, v1]], tint: 0xFFFF_FFFF });
            }
        }
    }
    out
}

struct Page<'a> {
    out: Vec<Draw>,
    mouse: [f32; 2],
    hits: Vec<([f32; 4], Choice, bool)>,
    measure: &'a dyn Fn(&str) -> f32,
}

impl Page<'_> {
    fn rect(&mut self, r: [f32; 4], radius: f32, color: u32) {
        self.out.push(Draw::Rect { r, radius, color });
    }

    fn text(&mut self, at: [f32; 2], text: &str, color: u32) {
        self.out.push(Draw::Label { at: [at[0].round(), at[1].round()], text: text.to_string(), color, scale: 1.0, shadow: false });
    }

    /// A quiet glass plate: a faint edge round a dark fill.
    fn plate(&mut self, [x, y, w, h]: [f32; 4], hovered: bool, p: f32) {
        self.rect([x, y, w, h], 5.0, fade(if hovered { EDGE_HOVER } else { EDGE }, p));
        self.rect([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 4.0, fade(if hovered { FILL_HOVER } else { FILL }, p));
    }

    /// A main button: its plate and centred label, kept clear of `reserve` px at the right end
    /// (cut short with "…" if it must be); `p` how far it has faded in.
    fn button(&mut self, r: [f32; 4], label: &str, choice: Choice, p: f32, reserve: f32) -> bool {
        let hovered = p >= 1.0 && inside(r, self.mouse);
        self.plate(r, hovered, p);
        let room = r[2] - 14.0 - reserve;
        let label = fit(label, room, self.measure);
        let tw = (self.measure)(&label);
        let x = (r[0] + (r[2] - tw) / 2.0).min(r[0] + r[2] - 7.0 - reserve - tw).max(r[0] + 7.0);
        self.text([x, r[1] + (r[3] - 8.0) / 2.0], &label, fade(if hovered { BRIGHT } else { TEXT }, p));
        self.hits.push((r, choice, true));
        hovered
    }

    /// A small tooltip whose right edge is at `right`, above `y`.
    fn tip(&mut self, right: f32, y: f32, text: &str) {
        let w = (self.measure)(text) + 10.0;
        let r = [right - w, y - 16.0, w, 13.0];
        self.rect(r, 3.0, TIP);
        self.text([r[0] + 5.0, r[1] + 3.0], text, TEXT);
    }
}

impl Page<'_> {
    /// The corner's icon buttons ending at `right`, `bottom`, the last in the very corner: in
    /// one row, or in rows of `columns` upwards. `mors`: Mors' own menu is the one showing.
    fn corner(&mut self, right: f32, bottom: f32, columns: usize, p: f32, mors: bool) {
        let mut tip = None;
        for (k, (choice, icon, label, works)) in CORNER.into_iter().rev().enumerate() {
            let (column, row) = (k % columns, k / columns);
            // In one row the switch stands a little apart from the client's own buttons.
            let apart = if columns >= CORNER.len() && k > 0 { GAP } else { 0.0 };
            let x = right - ICON_BOX - column as f32 * (ICON_BOX + GAP) - apart;
            let y = bottom - ICON_BOX - row as f32 * (ICON_BOX + GAP) + (1.0 - p) * RISE;
            let r = [x, y, ICON_BOX, ICON_BOX];
            let hovered = p >= 1.0 && inside(r, self.mouse);
            self.plate(r, hovered && works, p);
            let ink = if !works { 0x50FF_FFFF } else if hovered { BRIGHT } else { 0xB0FF_FFFF };
            self.out.push(picture(icon, [x + 5.0, y + 5.0, ICON_BOX - 10.0, ICON_BOX - 10.0], fade(ink, p)));
            self.hits.push((r, choice, works));
            if hovered {
                let label = if choice == Choice::Menu && !mors { BACK } else { label };
                tip = Some((r[0] + r[2], r[1], label));
            }
        }
        if let Some((right, y, label)) = tip {
            self.tip(right, y, label);
        }
    }
}

/// How many of the corner's buttons stand in a row over the game's menu of `size` GUI px, whose
/// own buttons reach 100 px either side of the middle down to 116 under a quarter of the height:
/// all of them, unless the row would run into those; then as few even rows as fit beside them.
fn original_columns([w, h]: [f32; 2]) -> usize {
    let n = CORNER.len();
    let row = n as f32 * ICON_BOX + n as f32 * GAP;
    let left = w - MARGIN - row;
    let top = h - ORIGINAL_BOTTOM - ICON_BOX;
    let (buttons_right, buttons_bottom) = ((w / 2.0).floor() + 100.0, (h / 4.0).floor() + 48.0 + 116.0);
    if left >= buttons_right + GAP || top >= buttons_bottom + GAP {
        return n;
    }
    let room = w - MARGIN - buttons_right - GAP;
    let fit = (((room + GAP) / (ICON_BOX + GAP)).floor().max(1.0) as usize).min(n);
    n.div_ceil(n.div_ceil(fit))
}

impl State {
    /// What the last frame's hit under `at` asks for; nothing for a button that doesn't work yet.
    pub fn press(&self, at: [f32; 2]) -> Option<Choice> {
        self.hits.iter().find(|(r, _, _)| inside(*r, at)).and_then(|(_, c, works)| works.then_some(*c))
    }

    /// Whether the last frame had a button under `at`, working or not.
    pub fn covers(&self, at: [f32; 2]) -> bool {
        self.hits.iter().any(|(r, _, _)| inside(*r, at))
    }

    /// The game's own menu is showing: only the corner's buttons over it, in their places at once.
    pub fn original(&mut self, size: [f32; 2], mouse: [f32; 2], measure: &dyn Fn(&str) -> f32) -> Vec<Draw> {
        let mut page = Page { out: Vec::new(), mouse, hits: Vec::new(), measure };
        page.corner(size[0] - MARGIN, size[1] - ORIGINAL_BOTTOM, original_columns(size), 1.0, false);
        self.hits = page.hits;
        page.out
    }

    /// The motto of this launch, picked by `seed` the first time.
    fn motto(&mut self, seed: u64, russian: bool) -> &'static Motto {
        *self.motto.get_or_insert_with(|| {
            // splitmix64: a spread of the launch's clock.
            let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            if russian && z % 12 == 0 { &JOKE } else { &MOTTOS[(z >> 8) as usize % MOTTOS.len()] }
        })
    }

    /// The motto centred at `y`: pointed at, it brightens, and after a moment fades out and its
    /// translation in; back the same way once the pointer leaves. `step_ms` since the last frame.
    #[allow(clippy::too_many_arguments)]
    fn motto_line(&mut self, page: &mut Page<'_>, motto: &Motto, russian: bool, [w, y]: [f32; 2], p: f32, now_ms: u64, step_ms: u64) {
        let meaning = if russian { motto.russian } else { motto.english };
        let (latin_w, meaning_w) = ((page.measure)(motto.latin), (page.measure)(meaning));
        // The longer of the two is pointed at, so a shorter one never slips from under the
        // pointer and turns back.
        let wide = latin_w.max(meaning_w) + 8.0;
        let pointed = p >= 1.0 && inside([(w - wide) / 2.0, y - 3.0, wide, 14.0], page.mouse);
        self.motto_pointed_ms = if pointed { self.motto_pointed_ms.or(Some(now_ms)) } else { None };
        let turn = self.motto_pointed_ms.is_some_and(|since| now_ms.saturating_sub(since) >= MOTTO_WAIT_MS);
        let step = step_ms as f32 / MOTTO_TURN_MS;
        self.motto_turn = (self.motto_turn + if turn { step } else { -step }).clamp(0.0, 1.0);
        // One text at a time: two crossing lines would read as neither.
        let (text, tw, shown) = if self.motto_turn < 0.5 {
            (motto.latin, latin_w, 1.0 - 2.0 * self.motto_turn)
        } else {
            (meaning, meaning_w, 2.0 * self.motto_turn - 1.0)
        };
        let color = if pointed || self.motto_turn > 0.0 { MOTTO_HOVER } else { FAINTER };
        page.text([(w - tw) / 2.0, y], text, fade(color, p * shown));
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

    /// Lays out the page for a screen of `size` GUI px with the pointer at `mouse`; `accent` is
    /// ARGB, `now_ms` the wall clock.
    pub fn frame(&mut self, size: [f32; 2], mouse: [f32; 2], accent: u32, now_ms: u64, facts: &Facts, measure: &dyn Fn(&str) -> f32) -> Vec<Draw> {
        if !self.sound_due && self.last_ms.is_none() {
            // The page's first frame this launch (after the splash, if there was one).
            self.sound_due = true;
            self.first_ms = Some(now_ms);
        }
        let first = *self.first_ms.get_or_insert(now_ms);
        // Back after a while away: no intro again, everything in place at once.
        let away = self.last_ms.is_some_and(|l| now_ms.saturating_sub(l) > AWAY_MS);
        if away {
            self.first_ms = Some(now_ms.saturating_sub(10_000));
            self.motto_pointed_ms = None;
            self.motto_turn = 0.0;
        }
        let step_ms = self.last_ms.map_or(0, |l| now_ms.saturating_sub(l).min(100));
        self.last_ms = Some(now_ms);
        let elapsed = now_ms.saturating_sub(self.first_ms.unwrap_or(first)) as f32;
        let intro = |delay: f32| ease((elapsed - delay) / INTRO_MS);
        let motto = self.motto(first, facts.russian);

        let [w, h] = size;
        self.turn(now_ms, facts.spin);
        let mut page = Page { out: panorama(size, self.yaw), mouse, hits: Vec::new(), measure };
        page.rect([0.0, 0.0, w, h], 0.0, SHADE);

        // The logo (already up after the splash), "MORS" in Morse under it, lit as the opening
        // sound plays it, and the motto.
        let p = if self.splashed { 1.0 } else { intro(0.0) };
        let starts = morse_starts();
        let my = head_draws(&mut page.out, size, accent, p, &|k| ease((elapsed - starts[k] * MORSE_UNIT_MS) / 90.0));
        let pm = intro(650.0);
        self.motto_line(&mut page, motto, facts.russian, [w, my + 8.0 + (1.0 - pm) * RISE], pm, now_ms, step_ms);

        // The main buttons, in the black hole's shadow below the disk.
        let bw = (w * 0.3).clamp(120.0, 170.0);
        let bx = ((w - bw) / 2.0).round();
        let rows = MAIN.len() as f32 + 1.0;
        let mut by = (h * 0.55).max(my + 30.0).min(h - MARGIN - 24.0 - rows * (BUTTON_H + GAP)).round();
        for (k, (choice, label)) in MAIN.into_iter().enumerate() {
            let p = intro(250.0 + k as f32 * 70.0);
            page.button([bx, by + (1.0 - p) * RISE, bw, BUTTON_H], label, choice, p, 0.0);
            by += BUTTON_H + GAP;
        }
        let p = intro(250.0 + MAIN.len() as f32 * 70.0);
        let half = ((bw - GAP) / 2.0).floor();
        page.button([bx, by + (1.0 - p) * RISE, half, BUTTON_H], "Options", Choice::Options, p, 0.0);
        page.button([bx + bw - half, by + (1.0 - p) * RISE, half, BUTTON_H], "Quit", Choice::Quit, p, 0.0);

        // The corner's icon buttons.
        let p = intro(600.0);
        page.corner(w - MARGIN, h - MARGIN, CORNER.len(), p, true);

        // The track playing, and the version.
        let p = intro(700.0);
        if let Some(track) = &facts.track {
            let shown = fit(track, w * 0.4, measure);
            let tw = measure(&shown);
            page.text([(w - tw) / 2.0, h - MARGIN - 8.0], &shown, fade(FAINTER, p));
        }
        page.text([MARGIN, h - MARGIN - 8.0], &format!("Mors {}", facts.version), fade(0x44FF_FFFF, p));

        self.hits = page.hits;
        page.out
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
/// line's y. The splash and the page draw it alike, so the page takes over in place.
fn head_draws(out: &mut Vec<Draw>, [w, h]: [f32; 2], accent: u32, p: f32, lit: &dyn Fn(usize) -> f32) -> f32 {
    let lw = (w * 0.24).clamp(90.0, 170.0);
    let lh = lw * LOGO_RATIO;
    let ly = (h * 0.11).round() + (1.0 - p) * RISE;
    out.push(picture(LOGO, [((w - lw) / 2.0).round(), ly, lw, lh], fade(BRIGHT, p)));
    let (dot, dash, gap, letter) = (2.0, 6.0, 2.0, 5.0);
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
    let my = (ly + lh + 7.0).round();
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
        out.push(Draw::Rect { r: [x, my, len, dot], radius: 1.0, color: fade(accent | 0xFF00_0000, 0.15 + 0.85 * lit(k)) });
        x += len + gap;
        k += 1;
    }
    my
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    fn facts() -> Facts {
        Facts { version: "0.12.0".into(), spin: 1.0, track: Some("Artist — Track".into()), russian: false }
    }

    fn centre(s: &State, c: Choice) -> [f32; 2] {
        let (r, _, _) = s.hits.iter().find(|(_, h, _)| *h == c).expect("drawn");
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn buttons_answer_once_shown() {
        let mut s = State::default();
        s.frame([640.0, 360.0], [0.0, 0.0], 0xFF9A_A8FF, 1_000, &facts(), &measure);
        assert!(s.sound_due, "the opening sound is asked for the first time");
        // After the intro.
        s.frame([640.0, 360.0], [0.0, 0.0], 0xFF9A_A8FF, 3_000, &facts(), &measure);
        for c in [Choice::Singleplayer, Choice::Multiplayer, Choice::Options, Choice::Quit, Choice::Modules, Choice::Hud, Choice::Mods, Choice::Menu] {
            assert_eq!(s.press(centre(&s, c)), Some(c), "{c:?}");
        }
        assert_eq!(s.press(centre(&s, Choice::Accounts)), None, "not there yet");
        assert_eq!(s.press([1.0, 1.0]), None);
    }

    #[test]
    fn everything_fits_a_small_screen() {
        let mut s = State::default();
        for size in [[427.0, 240.0], [640.0, 360.0], [960.0, 540.0]] {
            s.frame(size, [0.0, 0.0], 0xFF9A_A8FF, 9_000, &facts(), &measure);
            for (r, c, _) in &s.hits {
                assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= size[0] && r[1] + r[3] <= size[1], "{c:?} {r:?} in {size:?}");
            }
            // The main buttons don't run into the corner's row.
            let main = s.hits.iter().filter(|(_, c, _)| matches!(c, Choice::Options | Choice::Quit)).map(|(r, _, _)| r[1] + r[3]).fold(0.0, f32::max);
            let corner = s.hits.iter().filter(|(_, c, _)| *c == Choice::Mods).map(|(r, _, _)| r[1]).fold(f32::MAX, f32::min);
            let quit = s.hits.iter().find(|(_, c, _)| *c == Choice::Quit).unwrap().0;
            let mods = s.hits.iter().find(|(_, c, _)| *c == Choice::Mods).unwrap().0;
            let overlap_x = quit[0] < mods[0] + mods[2] && mods[0] < quit[0] + quit[2];
            assert!(!overlap_x || main <= corner, "{size:?}");
        }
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
            s.frame([640.0, 360.0], [0.0, 0.0], 0, 1_000 + k * 100, &f, &measure);
        }
        assert!((s.yaw + 20.0).abs() < 0.01, "10 s at 2°/s: {}", s.yaw);
        // A long while away turns it no further than one short step.
        s.frame([640.0, 360.0], [0.0, 0.0], 0, 60_000, &f, &measure);
        assert!(s.yaw > -20.6);
        let still = Facts { spin: 0.0, ..facts() };
        let y = s.yaw;
        s.frame([640.0, 360.0], [0.0, 0.0], 0, 60_100, &still, &measure);
        assert_eq!(s.yaw, y);
    }

    #[test]
    fn the_splash_hands_over_in_place() {
        let mut s = State::default();
        let size = [640.0, 360.0];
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
        let page = s.frame(size, [0.0, 0.0], 0xFFFF_9A4D, 2_016, &facts(), &measure);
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

    /// The motto's line in `draws`: the text under the Morse line.
    fn motto_shown(draws: &[Draw], s: &State, russian: bool) -> String {
        let m = s.motto.expect("picked");
        let meaning = if russian { m.russian } else { m.english };
        draws
            .iter()
            .find_map(|d| match d {
                Draw::Label { text, .. } if text == m.latin || text == meaning => Some(text.clone()),
                _ => None,
            })
            .expect("the motto is drawn")
    }

    #[test]
    fn the_motto_turns_into_its_translation_under_the_pointer() {
        for russian in [false, true] {
            let mut s = State::default();
            let f = Facts { russian, ..facts() };
            let size = [640.0, 360.0];
            let away = [0.0, 0.0];
            s.frame(size, away, 0, 1_000, &f, &measure);
            let m = s.motto.unwrap();
            let mut now = 1_000;
            let mut run = |s: &mut State, mouse, ms: u64| {
                let mut last = Vec::new();
                for _ in 0..ms / 16 {
                    now += 16;
                    last = s.frame(size, mouse, 0, now, &f, &measure);
                }
                last
            };
            // Where it stands once the intro is over.
            let at = run(&mut s, away, 2_000)
                .iter()
                .find_map(|d| match d {
                    Draw::Label { at, text, .. } if text == m.latin => Some([320.0, at[1] + 4.0]),
                    _ => None,
                })
                .unwrap();
            let passing = run(&mut s, at, 96);
            assert_eq!(motto_shown(&passing, &s, russian), m.latin, "passing over changes nothing");
            run(&mut s, away, 96);
            let rested = run(&mut s, at, 600);
            assert_eq!(motto_shown(&rested, &s, russian), if russian { m.russian } else { m.english });
            let left = run(&mut s, away, 600);
            assert_eq!(motto_shown(&left, &s, russian), m.latin);
        }
    }

    #[test]
    fn over_the_games_menu_only_the_corner_and_clear_of_its_buttons() {
        let mut s = State::default();
        // The smallest GUI the game makes, the test window's, and larger ones.
        for size in [[320.0, 240.0], [427.0, 240.0], [640.0, 360.0], [960.0, 540.0], [860.0, 360.0]] {
            let draws = s.original(size, [0.0, 0.0], &measure);
            assert!(draws.iter().all(|d| !matches!(d, Draw::Label { .. })), "no logo, motto or version");
            assert_eq!(s.hits.len(), CORNER.len());
            let (w, h) = (size[0], size[1]);
            let game = [(w / 2.0).floor() - 100.0, (h / 4.0).floor() + 48.0, 200.0, 116.0];
            for (r, c, _) in &s.hits {
                assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= w && r[1] + r[3] <= h - 10.0, "{c:?} {r:?} over the bottom line in {size:?}");
                let apart = r[0] >= game[0] + game[2] || r[0] + r[2] <= game[0] || r[1] >= game[1] + game[3] || r[1] + r[3] <= game[1];
                assert!(apart, "{c:?} {r:?} on the game's buttons in {size:?}");
                for (o, other, _) in &s.hits {
                    let apart = r[0] >= o[0] + o[2] || r[0] + r[2] <= o[0] || r[1] >= o[1] + o[3] || r[1] + r[3] <= o[1];
                    assert!(c == other || apart, "{c:?} on {other:?} in {size:?}");
                }
            }
            assert_eq!(s.press(centre(&s, Choice::Modules)), Some(Choice::Modules));
            assert!(s.covers(centre(&s, Choice::Accounts)), "a dimmed one still takes its click");
        }
    }

    #[test]
    fn the_switch_keeps_the_corner_in_both_menus() {
        let mut s = State::default();
        let size = [640.0, 360.0];
        s.frame(size, [0.0, 0.0], 0, 1_000, &facts(), &measure);
        s.frame(size, [0.0, 0.0], 0, 9_000, &facts(), &measure);
        let in_mors = centre(&s, Choice::Menu);
        s.original(size, [0.0, 0.0], &measure);
        assert_eq!(s.press(in_mors), Some(Choice::Menu), "a second click in place goes back");
        let tip = |d: Vec<Draw>, want: &str| d.iter().any(|d| matches!(d, Draw::Label { text, .. } if text == want));
        let over = centre(&s, Choice::Menu);
        assert!(tip(s.original(size, over, &measure), BACK));
        assert!(tip(s.frame(size, in_mors, 0, 9_016, &facts(), &measure), "Original menu"));
    }
}
