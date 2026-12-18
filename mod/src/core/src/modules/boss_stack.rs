//! Boss Stack: boss bars with the same title drawn once, with a count beside it, and the bars
//! drawn closer together (stack, bar spacing; hiding the name has no hook here: the game draws a
//! bar's title with the bar).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "boss_stack";

pub fn info() -> Info {
    Info::new(ID, "Boss Stack", Category::Render, "Stacks boss bars with the same title and shows how many.")
        .setting(Setting::bool("stack", "Stack", true).help("Bars with the same title drawn once, with a count."))
        .setting(
            Setting::int("spacing", "Spacing reduction", 0, 0, 10).unit(" px").help("Bars drawn this much closer."),
        )
}

/// The game's spacing between two bars (`BossHealthOverlay`: 10 + font height).
pub const INCREMENT: i32 = 19;

/// One frame's bars, as the game asks about them in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Each drawn bar: its id, its title's key, where it was drawn, how many it stands for.
    pub bars: Vec<(u128, String, [i32; 2], u32)>,
    /// Ids seen this frame (drawn or stacked).
    seen: Vec<u128>,
    /// Last finished frame's drawn bars with more than one, for the count labels.
    pub counts: Vec<([i32; 2], u32)>,
    /// HUD frames drawn, and the HUD frame the game last asked about a bar in.
    pub hud_frames: u64,
    asked: u64,
}

/// What to do with a bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    pub cancel: bool,
    pub increment: i32,
}

impl Frame {
    /// The game asks about bar `id` titled `key`, drawn at `at` unless cancelled.
    pub fn bar(&mut self, id: u128, key: String, at: [i32; 2], stack: bool, spacing: i32) -> Answer {
        // The game starts over each frame: a bar already seen begins the next one.
        if self.seen.contains(&id) {
            self.finish();
        }
        self.seen.push(id);
        self.asked = self.hud_frames;
        let increment = (INCREMENT - spacing).max(0);
        if stack && let Some(b) = self.bars.iter_mut().find(|b| b.1 == key) {
            b.3 += 1;
            // No room left for a bar not drawn.
            return Answer { cancel: true, increment: 0 };
        }
        self.bars.push((id, key, at, 1));
        Answer { cancel: false, increment }
    }

    /// The counts to draw this HUD frame: none once the game stopped asking (no bars left).
    pub fn labels(&mut self) -> Vec<([i32; 2], u32)> {
        self.hud_frames += 1;
        if self.hud_frames - self.asked > 3 { Vec::new() } else { self.counts.clone() }
    }

    /// The frame is over: its counts kept for drawing.
    pub fn finish(&mut self) {
        self.counts = self.bars.iter().filter(|b| b.3 > 1).map(|b| (b.2, b.3)).collect();
        self.bars.clear();
        self.seen.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_titles_stack_and_count() {
        let mut f = Frame::default();
        let a = f.bar(1, "Wither".into(), [10, 12], true, 0);
        assert_eq!(a, Answer { cancel: false, increment: 19 });
        assert!(f.bar(2, "Wither".into(), [10, 31], true, 0).cancel);
        let c = f.bar(3, "Dragon".into(), [10, 31], true, 4);
        assert_eq!(c, Answer { cancel: false, increment: 15 });
        assert!(f.bar(4, "Wither".into(), [10, 46], true, 0).cancel);
        // The next frame starts with bar 1 again.
        f.bar(1, "Wither".into(), [10, 12], true, 0);
        assert_eq!(f.labels(), vec![([10, 12], 3)]);
        // No bars asked about for a few HUD frames: nothing drawn.
        (0..4).for_each(|_| {
            f.labels();
        });
        assert!(f.labels().is_empty());
    }

    #[test]
    fn without_stack_every_bar_is_drawn() {
        let mut f = Frame::default();
        assert!(!f.bar(1, "W".into(), [0, 12], false, 2).cancel);
        assert_eq!(f.bar(2, "W".into(), [0, 29], false, 2), Answer { cancel: false, increment: 17 });
    }
}
