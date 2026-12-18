//! Auto Run: holds forward and optional sprint/swim while enabled, climbs 1-block ledges via
//! smoothstep vertical eye interpolation (`Climb`), and can stop automatically when manual
//! forward/back keys are pressed.

use std::time::Instant;

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "auto_run";

pub fn info() -> Info {
    Info::new(
        ID,
        "Auto Run",
        Category::Movement,
        "Walks/sprints forward continuously with smoothstep auto-climb and liquid float.",
    )
    .alias("autorun")
    .alias("rust_run")
    .safe()
    .setting(Setting::bool("sprint", "Sprint", true).help("Hold sprint automatically while running."))
    .setting(
        Setting::bool("smooth_climb", "Smooth climb", true)
            .help("Auto-jump onto 1-block ledges and smooth the camera step."),
    )
    .setting(Setting::bool("stop_keys", "Stop on W/S", true).help("Turn off when you manually press forward or back."))
    .setting(Setting::bool("swim", "Float in liquids", true).help("Hold jump in water/lava unless sneaking."))
}

pub fn swim_jump(in_fluid: bool, diving: bool) -> bool {
    in_fluid && !diving
}

#[derive(Clone, Debug, Default)]
pub struct Climb {
    active: bool,
    start_y: f64,
    peak_y: f64,
    elapsed: f32,
}

const CLIMB_DURATION: f32 = 0.42;

impl Climb {
    pub fn begin(&mut self, real_eye_y: f64) {
        self.active = true;
        self.start_y = real_eye_y;
        self.peak_y = real_eye_y;
        self.elapsed = 0.0;
    }

    pub fn climbing(&self) -> bool {
        self.active
    }

    /// Computes smoothed camera eye height during a 1-block climb.
    pub fn eye(&mut self, real_eye_y: f64, dt: f32) -> f64 {
        if !self.active {
            return real_eye_y;
        }
        if real_eye_y < self.start_y - 0.05 {
            self.active = false;
            return real_eye_y;
        }
        let target_y = real_eye_y.min(self.start_y + 1.0);
        if target_y > self.peak_y {
            self.peak_y = target_y;
        }
        self.elapsed = (self.elapsed + dt.clamp(0.0, 0.25)).min(CLIMB_DURATION);
        let t = (self.elapsed / CLIMB_DURATION).clamp(0.0, 1.0);
        let smooth = f64::from(t * t * (3.0 - 2.0 * t));
        let drawn = self.start_y + (self.peak_y - self.start_y) * smooth;
        if t >= 1.0 && (drawn - real_eye_y).abs() < 0.02 {
            self.active = false;
            return real_eye_y;
        }
        drawn
    }
}

#[derive(Default)]
pub struct State {
    pub climb: Climb,
    pub climb_next: bool,
    pub stop_pending: bool,
    last_frame: Option<Instant>,
    was_auto_jump: bool,
}

impl State {
    pub fn request_climb(&mut self) {
        self.climb_next = true;
    }

    pub fn take_climb(&mut self) -> bool {
        std::mem::take(&mut self.climb_next)
    }

    pub fn stop_key_down(&mut self) {
        self.stop_pending = true;
    }

    /// Resolves queued manual stop-key press: returns true if Auto Run should turn off now.
    pub fn settle_stop(&mut self, stop_held: bool, had_forward: bool) -> bool {
        if !std::mem::take(&mut self.stop_pending) && !stop_held {
            return false;
        }
        // If held while another mod / freecam did not let movement see it, keep running.
        if stop_held && !had_forward {
            return false;
        }
        true
    }

    pub fn climb_frame(&mut self, real_eye_y: f64, auto_jump_active: bool) -> f64 {
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.0, |t| now.duration_since(t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        if auto_jump_active && !self.was_auto_jump && !self.climb.climbing() {
            self.climb.begin(real_eye_y);
        }
        self.was_auto_jump = auto_jump_active;
        self.climb.eye(real_eye_y, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jump_curve(t: f32) -> f64 {
        if t >= 0.4 {
            return 66.62;
        }
        let u = (t / 0.4).clamp(0.0, 1.0);
        65.62 + f64::from(u) * 1.25
    }

    #[test]
    fn climb_rises_smoothly_without_dipping_or_overshooting() {
        let mut c = Climb::default();
        c.begin(jump_curve(0.0));
        let dt = 1.0 / 60.0;
        let mut last = jump_curve(0.0);
        for i in 1..=60 {
            let y = c.eye(jump_curve(i as f32 * dt), dt);
            assert!(y >= last - 1e-9);
            assert!(y <= 66.62 + 1.0);
            last = y;
        }
        assert!((last - 66.62).abs() < 1e-6);
        assert!(!c.climbing());
    }

    #[test]
    fn failed_climb_follows_eye_down() {
        let mut c = Climb::default();
        c.begin(70.0);
        assert_eq!(c.eye(69.5, 0.1), 69.5);
        assert!(!c.climbing());
    }
}
