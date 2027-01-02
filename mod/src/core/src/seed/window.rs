//! Kit overlay window for Seed Cracker: current seed (click to copy), multi-dimension clue
//! breakdown, manual seed entry (`Field`), and Paste / Apply / Rescan / Forget / Close actions.

use super::{SeedState, Stage, advise};
use crate::kit::{
    self, Align, BAD, BG, Ctx, DIM, Draw, ENTER, ESCAPE, Field, GOOD, INK, Look, Rect, S2, S3, bold, medium,
};
use crate::lang::{tr, trf};

type H<'a> = kit::Ui<'a, Hit>;

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 490.0;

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
        Self { input: Field::focused(), feedback: None, hits: Vec::new() }
    }

    pub fn frame(&mut self, cx: &Ctx<'_>, state: &SeedState) -> Vec<Draw> {
        let mut ui = H::new(cx);
        let screen = cx.size;
        let (w, h) = (WIDTH.min(screen[0] - 20.0), HEIGHT.min(screen[1] - 20.0));
        let (x, y) = (((screen[0] - w) / 2.0).round(), ((screen[1] - h) / 2.0).round());
        let advice = advise(state);

        ui.shade(Hit::Shade);
        ui.rect([x, y, w, h], 18.0, BG);
        ui.rim([x, y, w, h], 18.0);
        ui.hit([x, y, w, h], Hit::Pane);

        ui.text([x + 24.0, y + 22.0], &tr("Seed Cracker"), bold(20), INK);
        let close = [x + w - 24.0 - 32.0, y + 16.0, 32.0, 32.0];
        if ui.hover(close) {
            ui.rect(close, 8.0, S3);
        }
        ui.icon_in(close, "x", 17.0, DIM);
        ui.hit(close, Hit::Close);

        // The seed (or what is known), what is happening, and how far along it is.
        let card = [x + 24.0, y + 60.0, w - 48.0, 76.0];
        ui.rect(card, 12.0, S2);
        let seed_label = match (state.current_seed(), state.current) {
            (Some(seed), _) => trf("Seed: {seed}   (click to copy)", &[("seed", &seed.to_string())]),
            (None, Some(hashed)) => trf("Seed unknown   (server hash: {hash})", &[("hash", &format!("{hashed:016x}"))]),
            (None, None) => tr("Seed unknown").into_owned(),
        };
        let known = state.current_seed().is_some();
        ui.line(
            [card[0] + 14.0, card[1] + 6.0, card[2] - 28.0, 22.0],
            &seed_label,
            bold(15),
            if known { GOOD } else { INK },
            Align::Left,
        );
        if known {
            ui.hit(card, Hit::SeedCopy);
        }
        let sub = match state.current_world() {
            Some(world) if world.seed.is_some() => {
                trf("Source: {source}", &[("source", &tr(world.source.map_or("Unknown", |s| s.label())))])
            }
            _ => advice.headline.clone(),
        };
        let sub_color = match advice.stage {
            Stage::NoSeed | Stage::Hidden => BAD,
            Stage::Known => GOOD,
            _ => DIM,
        };
        ui.line([card[0] + 14.0, card[1] + 30.0, card[2] - 28.0, 20.0], &sub, medium(13), sub_color, Align::Left);
        let bar = [card[0] + 14.0, card[1] + card[3] - 16.0, card[2] - 28.0, 6.0];
        ui.rect(bar, 3.0, S3);
        let filled = (bar[2] * advice.percent.min(100) as f32 / 100.0).round();
        if filled >= 6.0 {
            ui.rect([bar[0], bar[1], filled, bar[3]], 3.0, if known { GOOD } else { cx.accent });
        }

        // What is done, what is left, and what to do next.
        let info_box = [x + 24.0, y + 146.0, w - 48.0, 178.0];
        ui.rect(info_box, 12.0, S2);
        let mut cy = info_box[1] + 12.0;
        let tx = info_box[0] + 14.0;
        if let Some(world) = state.current_world().filter(|_| !state.hidden) {
            for step in &advice.steps {
                if step.done {
                    ui.icon("check", [tx, cy + 1.0], 14.0, GOOD);
                } else {
                    ui.rect([tx + 1.0, cy + 2.0, 12.0, 12.0], 6.0, S3);
                }
                ui.text([tx + 24.0, cy], &step.text, medium(14), if step.done { GOOD } else { INK });
                cy += 22.0;
            }
            if !advice.next.is_empty() {
                cy += 4.0;
                cy += ui.paragraph([tx, cy], info_box[2] - 28.0, &advice.next, medium(13), cx.accent);
            }
            let sum = world.summary();
            let counts = [
                trf(
                    "End: {pillars}/10 pillars · {cities} cities · {gateways} gateways",
                    &[
                        ("pillars", &sum.pillars.to_string()),
                        ("cities", &sum.cities.to_string()),
                        ("gateways", &sum.gateways.to_string()),
                    ],
                ),
                trf(
                    "Overworld: {temples} temples · {monuments} monuments · {mineshafts} mineshafts · {portals} portals",
                    &[
                        ("temples", &sum.temples.to_string()),
                        ("monuments", &sum.monuments.to_string()),
                        ("mineshafts", &sum.mineshafts.to_string()),
                        ("portals", &sum.portals.to_string()),
                    ],
                ),
                trf(
                    "Nether: {fortresses} fortresses · {bastions} bastions · {portals} portals",
                    &[
                        ("fortresses", &sum.fortresses.to_string()),
                        ("bastions", &sum.bastions.to_string()),
                        ("portals", &sum.nether_portals.to_string()),
                    ],
                ),
            ];
            let mut by = info_box[1] + info_box[3] - 12.0 - counts.len() as f32 * 17.0;
            by = by.max(cy + 6.0);
            for line in &counts {
                ui.line([tx, by, info_box[2] - 28.0, 16.0], line, medium(12), DIM, Align::Left);
                by += 17.0;
            }
        } else {
            let text = if state.hidden {
                advice.headline.as_str()
            } else {
                "Join a singleplayer world or multiplayer server to collect clues."
            };
            let text = tr(text);
            ui.paragraph([tx, cy + 6.0], info_box[2] - 28.0, &text, medium(14), DIM);
            if state.hidden {
                ui.paragraph([tx, cy + 56.0], info_box[2] - 28.0, &advice.next, medium(13), cx.accent);
            }
        }

        // Manual seed field + Paste + Apply row.
        ui.text([x + 24.0, y + 336.0], &tr("Enter known seed (number or text):"), medium(14), DIM);
        let fy = y + 360.0;
        let apply_w = 82.0;
        let paste_w = 82.0;
        let field_w = w - 48.0 - apply_w - paste_w - 16.0;
        self.input.focused = true;
        ui.field([x + 24.0, fy, field_w, 38.0], Some("hash"), &self.input, &tr("-42 or level seed string"), Hit::Field);
        ui.button([x + 24.0 + field_w + 8.0, fy, paste_w, 38.0], &tr("Paste"), None, Look::Plain, Hit::Paste);
        let apply_look = if self.input.text.trim().is_empty() { Look::Off } else { Look::Main };
        ui.button([x + 24.0 + field_w + paste_w + 16.0, fy, apply_w, 38.0], &tr("Apply"), None, apply_look, Hit::Apply);

        // Feedback line.
        if let Some((msg, good)) = &self.feedback {
            let color = if *good { GOOD } else { BAD };
            ui.line([x + 24.0, fy + 44.0, w - 48.0, 20.0], msg, medium(13), color, Align::Left);
        } else {
            ui.line(
                [x + 24.0, fy + 44.0, w - 48.0, 20.0],
                &tr("Kept for every account and window, and used by Seed ESP, Xray and Infinity Miner."),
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
            &tr("Rescan Area"),
            Some("rotate-ccw"),
            if has_world { Look::Plain } else { Look::Off },
            Hit::Rescan,
        );
        ui.button(
            [x + 24.0 + bw + 8.0, by, bw, 38.0],
            &tr("Forget World"),
            Some("trash-2"),
            if has_world { Look::Bad } else { Look::Off },
            Hit::Forget,
        );
        ui.button(
            [x + 24.0 + 2.0 * (bw + 8.0), by, w - 48.0 - 2.0 * (bw + 8.0), 38.0],
            &tr("Close"),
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
                    self.feedback =
                        Some((trf("Copied seed {seed} to clipboard.", &[("seed", &seed.to_string())]), true));
                    vec![SeedAct::CopySeed(seed)]
                } else {
                    Vec::new()
                }
            }
            Some(Hit::Paste) => vec![SeedAct::AskPaste],
            Some(Hit::Apply) => self.apply(state),
            Some(Hit::Rescan) => {
                if state.rescan_current() {
                    self.feedback = Some((tr("Cleared clues and queued a fresh area scan.").into_owned(), true));
                    vec![SeedAct::Rescan, SeedAct::Changed]
                } else {
                    Vec::new()
                }
            }
            Some(Hit::Forget) => {
                if state.forget_current() {
                    self.feedback = Some((tr("Forgot seed and clues for this world.").into_owned(), false));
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
        self.input.deselect();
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
            self.input.deselect();
            vec![SeedAct::Changed]
        } else {
            Vec::new()
        }
    }
}
