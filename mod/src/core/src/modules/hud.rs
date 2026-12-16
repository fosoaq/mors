//! HUD: what Mors writes on the screen while playing. Its components, where they stand and how they
//! look are `hud_layout`'s.

use crate::{module::{Category, Info}, setting::Setting};
use std::collections::VecDeque;

pub const ID: &str = "hud";

/// Server tick-rate estimator using a rolling window of `(game_time, monotonic_ms)` samples from
/// `SetTime` packets. Computing `(newest - oldest) / elapsed` lets network jitter cancel out
/// instead of biasing downward on per-packet clamping, and ignores duplicate / clock-only updates.
#[derive(Clone, Debug, Default)]
pub struct TpsTracker {
    samples: VecDeque<(i64, u64)>,
}

impl TpsTracker {
    const WINDOW_MS: u64 = 15_000;
    const MAX_SAMPLES: usize = 20;
    const MIN_STEP_MS: u64 = 250;
    const MAX_GAP_MS: u64 = 20_000;
    const STALL_MS: u64 = 2_500;

    pub fn reset(&mut self) {
        self.samples.clear();
    }

    pub fn sample(&mut self, game_time: i64, now_ms: u64) {
        if let Some(&(last_gt, last_ms)) = self.samples.back() {
            if now_ms < last_ms || game_time < last_gt {
                self.samples.clear();
                self.samples.push_back((game_time, now_ms));
                return;
            }
            if game_time == last_gt {
                // Clock-only or duplicate SetTime: no server ticks passed, do not corrupt rate.
                return;
            }
            let dt_ms = now_ms - last_ms;
            if dt_ms < Self::MIN_STEP_MS {
                return;
            }
            if dt_ms > Self::MAX_GAP_MS {
                self.samples.clear();
                self.samples.push_back((game_time, now_ms));
                return;
            }
            let dg = game_time - last_gt;
            if dg > 60 && (dg as f64) / (dt_ms as f64 / 1000.0) > 60.0 {
                // Discontinuous jump (dimension / server switch without Login).
                self.samples.clear();
                self.samples.push_back((game_time, now_ms));
                return;
            }
        }
        self.samples.push_back((game_time, now_ms));
        while self.samples.len() > Self::MAX_SAMPLES
            || (self.samples.len() > 2 && now_ms.saturating_sub(self.samples[0].1) > Self::WINDOW_MS)
        {
            self.samples.pop_front();
        }
    }

    pub fn tps(&self, now_ms: u64) -> Option<f32> {
        let &(g0, t0) = self.samples.front()?;
        let &(g1, t1) = self.samples.back()?;
        if self.samples.len() < 2 || g1 <= g0 {
            return None;
        }
        let span_ms = if now_ms.saturating_sub(t1) >= Self::STALL_MS {
            now_ms.saturating_sub(t0)
        } else {
            t1.saturating_sub(t0)
        };
        if span_ms < 400 {
            return None;
        }
        let rate = (g1 - g0) as f64 / (span_ms as f64 / 1000.0);
        Some((rate as f32).clamp(0.0, 20.0))
    }
}

pub fn info() -> Info {
    Info::new(ID, "HUD", Category::Client, "Information on the screen. Open the chat to drag its elements.")
        .on()
        .safe()
        .setting(Setting::bool("watermark", "Watermark", true))
        .setting(Setting::bool("module_list", "Module list", true))
        .setting(Setting::bool("notices", "Notices", true))
        .setting(Setting::color("accent", "Accent", 0xff9a4dff))
}

#[cfg(test)]
mod tests {
    use super::TpsTracker;

    #[test]
    fn jitter_cancels_out_on_steady_20_tps() {
        let mut t = TpsTracker::default();
        // Alternating early/late delivery around 1000 ms for 20 ticks/s.
        let mut gt = 1000;
        let times = [0, 820, 2000, 2810, 4000, 4830, 6000, 6820, 8000, 9000, 10000];
        for ms in times {
            t.sample(gt, ms);
            gt += 20;
        }
        let rate = t.tps(10000).unwrap();
        assert!((rate - 20.0).abs() < 0.05, "expected ~20.0, got {rate}");
    }

    #[test]
    fn ignores_duplicate_set_time_and_resets_on_world_switch() {
        let mut t = TpsTracker::default();
        t.sample(100, 0);
        t.sample(120, 1000);
        t.sample(120, 2000); // clock-only duplicate
        t.sample(140, 2000);
        assert!((t.tps(2000).unwrap() - 20.0).abs() < 0.05);
        // Server switch to lower game_time resets cleanly instead of clamping to 0.
        t.sample(50, 3000);
        assert!(t.tps(3000).is_none());
        t.sample(70, 4000);
        assert!((t.tps(4000).unwrap() - 20.0).abs() < 0.05);
    }

    #[test]
    fn tracks_lagging_server_and_live_stall() {
        let mut t = TpsTracker::default();
        t.sample(0, 0);
        t.sample(15, 1000);
        t.sample(30, 2000);
        assert!((t.tps(2000).unwrap() - 15.0).abs() < 0.1);
        // Live stall drops TPS while waiting for next SetTime.
        assert!(t.tps(6000).unwrap() < 6.0);
    }
}
