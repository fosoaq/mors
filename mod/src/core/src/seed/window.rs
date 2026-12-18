//! Kit overlay window for Seed Cracker: current seed (click to copy), multi-dimension clue
//! breakdown, manual seed entry (`Field`), and Paste / Apply / Rescan / Forget / Close actions.

use super::{SeedState, crack};
use crate::kit::{
    self, Align, BAD, BG, Ctx, DIM, Draw, ENTER, ESCAPE, Field, GOOD, INK, Look, Rect, S2, S3, SOFT, bold, medium,
};

type H<'a> = kit::Ui<'a, Hit>;

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 430.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Pane,
    Shade,
    Close,
    SeedCopy,
    Field,
    Paste,
    Apply,
    Rescan,
    Forget,
}

/// Action requested of the game side on the next frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeedAct {
    Close,
    CopySeed(i64),
    AskPaste,
    Rescan,
    Forget,
    Changed,
}

#[derive(Debug)]
pub struct SeedWindow {
    pub input: Field,
    pub feedback: Option<(String, bool)>,
    hits: Vec<(Rect, Hit)>,
}

impl Default for SeedWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl SeedWindow {
    pub fn new() -> Self {
        Self { input: Field { focused: true, ..Field::default() }, feedback: None, hits: Vec::new() }
    }

    pub fn frame(&mut self, cx: &Ctx<'_>, state: &SeedState) -> Vec<Draw> {
        let mut ui = H::new(cx);
        let screen = cx.size;
        let (w, h) = (WIDTH.min(screen[0] - 20.0), HEIGHT.min(screen[1] - 20.0));
        let (x, y) = (((screen[0] - w) / 2.0).round(), ((screen[1] - h) / 2.0).round());

        ui.shade(Hit::Shade);
        ui.rect([x, y, w, h], 18.0, BG);
        ui.rim([x, y, w, h], 18.0);
        ui.hit([x, y, w, h], Hit::Pane);

        ui.text([x + 24.0, y + 22.0], "Seed Cracker", bold(20), INK);
        let close = [x + w - 24.0 - 32.0, y + 16.0, 32.0, 32.0];
        if ui.hover(close) {
            ui.rect(close, 8.0, S3);
        }
        ui.icon_in(close, "x", 17.0, DIM);
        ui.hit(close, Hit::Close);

        // Current seed / status box.
        let card = [x + 24.0, y + 60.0, w - 48.0, 54.0];
        ui.rect(card, 12.0, S2);
        let seed_label = match (state.current_seed(), state.current) {
            (Some(seed), _) => format!("Seed: {seed}   (click to copy)"),
            (None, Some(hashed)) => format!("Seed unknown   (server hash: {hashed:016x})"),
            (None, None) => "Seed unknown   (join a world first)".to_owned(),
        };
        let seed_color = if state.current_seed().is_some() { GOOD } else { INK };
        ui.line([card[0] + 14.0, card[1] + 6.0, card[2] - 28.0, 22.0], &seed_label, bold(15), seed_color, Align::Left);
        if state.current_seed().is_some() {
            ui.hit(card, Hit::SeedCopy);
        }
        let sub = match state.current_world() {
            Some(world) if world.seed.is_some() => {
                format!("Source: {}", world.source.map_or("Unknown", |s| s.label()))
            }
            Some(_) => {
                let status = state.status_line();
                if status.is_empty() { "Scanning structures...".to_owned() } else { status }
            }
            None => "No active world session".to_owned(),
        };
        ui.line([card[0] + 14.0, card[1] + 28.0, card[2] - 28.0, 20.0], &sub, medium(13), DIM, Align::Left);

        // Clue breakdown panel.
        let info_box = [x + 24.0, y + 124.0, w - 48.0, 128.0];
        ui.rect(info_box, 12.0, S2);
        let mut cy = info_box[1] + 12.0;
        if let Some(world) = state.current_world() {
            let sum = world.summary();
            let (percent, _, bits, _) = state.progress_info();
            let lines = [
                format!("End: {} / 10 pillars  ·  {} cities  ·  {} gateways", sum.pillars, sum.cities, sum.gateways),
                format!(
                    "Overworld: {} temples  ·  {} monuments  ·  {} mineshafts",
                    sum.temples, sum.monuments, sum.mineshafts
                ),
                format!("Overworld+: {} portals  ·  {} strongholds", sum.portals, sum.strongholds),
                format!(
                    "Nether: {} fortresses  ·  {} bastions  ·  {} portals",
                    sum.fortresses, sum.bastions, sum.nether_portals
                ),
                format!(
                    "Progress: {percent} ({bits:.1} bits collected · pillar target {:.0}, lift target {:.0})",
                    crack::PILLAR_BITS_NEEDED,
                    crack::LIFT_ALL_BITS_NEEDED
                ),
            ];
            for (idx, line) in lines.iter().enumerate() {
                let color = if idx == 4 { cx.accent } else { SOFT };
                ui.text([info_box[0] + 14.0, cy], line, medium(14), color);
                cy += 21.0;
            }
        } else {
            ui.line(
                info_box,
                "Join a singleplayer world or multiplayer server to collect clues.",
                medium(14),
                DIM,
                Align::Middle,
            );
        }

        // Manual seed field + Paste + Apply row.
        ui.text([x + 24.0, y + 266.0], "Enter known seed (number or text):", medium(14), DIM);
        let fy = y + 290.0;
        let apply_w = 82.0;
        let paste_w = 82.0;
        let field_w = w - 48.0 - apply_w - paste_w - 16.0;
        self.input.focused = true;
        ui.field([x + 24.0, fy, field_w, 38.0], Some("hash"), &self.input, "-42 or level seed string", Hit::Field);
        ui.button([x + 24.0 + field_w + 8.0, fy, paste_w, 38.0], "Paste", None, Look::Plain, Hit::Paste);
        let apply_look = if self.input.text.trim().is_empty() { Look::Off } else { Look::Main };
        ui.button([x + 24.0 + field_w + paste_w + 16.0, fy, apply_w, 38.0], "Apply", None, apply_look, Hit::Apply);

        // Feedback line.
        if let Some((msg, good)) = &self.feedback {
            let color = if *good { GOOD } else { BAD };
            ui.line([x + 24.0, fy + 44.0, w - 48.0, 20.0], msg, medium(13), color, Align::Left);
        } else {
            ui.line(
                [x + 24.0, fy + 44.0, w - 48.0, 20.0],
                "Shared automatically with Seed ESP, Hunt, and Stealth Tunnel via seeds.txt.",
                medium(13),
                DIM,
                Align::Left,
            );
        }

        // Bottom actions.
        let by = y + h - 22.0 - 38.0;
        let bw = ((w - 48.0 - 16.0) / 3.0).floor();
        let has_world = state.current.is_some();
        ui.button(
            [x + 24.0, by, bw, 38.0],
            "Rescan Area",
            Some("rotate-ccw"),
            if has_world { Look::Plain } else { Look::Off },
            Hit::Rescan,
        );
        ui.button(
            [x + 24.0 + bw + 8.0, by, bw, 38.0],
            "Forget World",
            Some("trash-2"),
            if has_world { Look::Bad } else { Look::Off },
            Hit::Forget,
        );
        ui.button(
            [x + 24.0 + 2.0 * (bw + 8.0), by, w - 48.0 - 2.0 * (bw + 8.0), 38.0],
            "Close",
            None,
            Look::Plain,
            Hit::Close,
        );

        self.hits = ui.hits;
        ui.draws
    }

    pub fn press(&mut self, at: [f32; 2], button: u8, state: &mut SeedState) -> Vec<SeedAct> {
        if button != 0 {
            return Vec::new();
        }
        let hit = kit::at(&self.hits, at).map(|(_, h)| h);
        match hit {
            Some(Hit::SeedCopy) => {
                if let Some(seed) = state.current_seed() {
                    self.feedback = Some((format!("Copied seed {seed} to clipboard."), true));
                    vec![SeedAct::CopySeed(seed)]
                } else {
                    Vec::new()
                }
            }
            Some(Hit::Paste) => vec![SeedAct::AskPaste],
            Some(Hit::Apply) => self.apply(state),
            Some(Hit::Rescan) => {
                if state.rescan_current() {
                    self.feedback = Some(("Cleared clues and queued fresh chunk scan.".to_owned(), true));
                    vec![SeedAct::Rescan, SeedAct::Changed]
                } else {
                    Vec::new()
                }
            }
            Some(Hit::Forget) => {
                if state.forget_current() {
                    self.feedback = Some(("Forgot seed and clues for this world.".to_owned(), false));
                    vec![SeedAct::Forget, SeedAct::Changed]
                } else {
                    Vec::new()
                }
            }
            Some(Hit::Close) | Some(Hit::Shade) | None => vec![SeedAct::Close],
            Some(Hit::Pane) | Some(Hit::Field) => Vec::new(),
        }
    }

    pub fn paste(&mut self, text: &str, state: &mut SeedState) {
        let clean: String = text.trim().chars().filter(|c| !c.is_control()).take(64).collect();
        self.input.text = clean;
        self.input.all = false;
        state.unchecked = None;
    }

    pub fn key(&mut self, key: &str, command: bool, state: &mut SeedState) -> Vec<SeedAct> {
        if key == ESCAPE {
            return vec![SeedAct::Close];
        }
        if key == ENTER || key == "key.keyboard.keypad.enter" {
            return self.apply(state);
        }
        if key == "key.keyboard.v" && command {
            return vec![SeedAct::AskPaste];
        }
        if key == "key.keyboard.a" && command {
            self.input.select_all();
            return Vec::new();
        }
        let prev = self.input.text.clone();
        self.input.key(key);
        if self.input.text != prev {
            state.unchecked = None;
        }
        Vec::new()
    }

    pub fn char(&mut self, c: char, state: &mut SeedState) {
        if self.input.text.chars().count() < 64 {
            let prev = self.input.text.len();
            self.input.char(c);
            if self.input.text.len() != prev {
                state.unchecked = None;
            }
        }
    }

    fn apply(&mut self, state: &mut SeedState) -> Vec<SeedAct> {
        if self.input.text.trim().is_empty() {
            return Vec::new();
        }
        let reply = state.apply_text(&self.input.text, false);
        self.feedback = Some((reply.message, reply.good));
        if reply.cleared_input {
            self.input.text.clear();
            self.input.all = false;
            vec![SeedAct::Changed]
        } else {
            Vec::new()
        }
    }
}
