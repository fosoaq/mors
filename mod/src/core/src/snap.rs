//! Magnetic placing of what is dragged, shared by the module menu and the HUD's editor.
//!
//! Few things pull: the screen's margins and middle, and a neighbour the part actually stands
//! against (beside it, or in one column with it). A pull takes hold within [`CAPTURE`] and lets go
//! only past [`RELEASE`], so a part neither trembles at the edge of a pull nor hops between two.

use crate::kit::Rect;

/// How near a place has to be to take hold, design pixels.
pub const CAPTURE: f32 = 6.0;
/// How far the pointer pulls a held part before it comes away.
pub const RELEASE: f32 = 12.0;

/// What holds a part being dragged, across and down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Snap {
    stuck: [Option<f32>; 2],
}

/// A place a part may be drawn to on one axis: where it would start, the line that shows why, and
/// whether it comes from the screen (which wins over a neighbour as near).
#[derive(Clone, Copy)]
struct Pull {
    to: f32,
    line: f32,
    screen: bool,
    /// The way out of the screen from here: -1 or 1, and everything that way is this place's.
    outward: f32,
}

fn at_screen(to: f32, line: f32, outward: f32) -> Pull {
    Pull { to, line, screen: true, outward }
}

fn beside(to: f32, line: f32) -> Pull {
    Pull { to, line, screen: false, outward: 0.0 }
}

impl Snap {
    pub fn clear(&mut self) {
        *self = Snap::default();
    }

    /// Where `want` goes, and the lines it is held by (across, down). `margin` is kept from the
    /// screen's edges and `gap` between neighbours, but what is pushed into an edge goes to the
    /// very edge.
    pub fn apply(
        &mut self,
        want: Rect,
        screen: [f32; 2],
        margin: f32,
        gap: f32,
        others: &[Rect],
    ) -> ([f32; 2], [Option<f32>; 2]) {
        let pulls = [0, 1].map(|a| {
            let (len, size) = (screen[a], want[a + 2]);
            let mut out = vec![
                at_screen(0.0, 0.0, -1.0),
                at_screen(margin, margin, 0.0),
                at_screen((len - size) / 2.0, len / 2.0, 0.0),
                at_screen(len - margin - size, len - margin, 0.0),
                at_screen(len - size, len, 1.0),
            ];
            let c = 1 - a;
            for o in others {
                // How far apart the two are across the other axis; negative: they stand side by side.
                let apart = (o[c] - (want[c] + want[c + 2])).max(want[c] - (o[c] + o[c + 2]));
                let (from, to) = (o[a], o[a] + o[a + 2]);
                if apart < 0.0 {
                    out.push(beside(to + gap, to));
                    out.push(beside(from - gap - size, from));
                } else if apart <= gap * 2.0 {
                    out.push(beside(from, from));
                    out.push(beside(to - size, to));
                }
            }
            out
        });
        self.take(want, screen, pulls)
    }

    /// The same for a column of the module menu, which is tall and lives in a row of others:
    /// across, the screen's margins and the other columns (in line with one, or a gap beside it);
    /// down, the top margin, another's top or the room under another. Nothing pulls it to the
    /// middle or the bottom, which would be in reach all at once with the rest.
    pub fn apply_column(
        &mut self,
        want: Rect,
        screen: [f32; 2],
        margin: f32,
        gap: f32,
        others: &[Rect],
    ) -> ([f32; 2], [Option<f32>; 2]) {
        let w = want[2];
        let mut across =
            vec![at_screen(margin, margin, -1.0), at_screen(screen[0] - margin - w, screen[0] - margin, 1.0)];
        let mut down = vec![at_screen(margin, margin, -1.0)];
        for &[ox, oy, ow, oh] in others {
            across.extend([beside(ox, ox), beside(ox + ow + gap, ox + ow), beside(ox - gap - w, ox)]);
            // Over it or under it; beside it.
            if (ox - want[0]).abs() < w {
                down.push(beside(oy + oh + gap, oy + oh));
            } else {
                down.push(beside(oy, oy));
            }
        }
        self.take(want, screen, [across, down])
    }

    fn take(&mut self, want: Rect, screen: [f32; 2], mut pulls: [Vec<Pull>; 2]) -> ([f32; 2], [Option<f32>; 2]) {
        let mut at = [want[0], want[1]];
        let mut lines = [None; 2];
        for a in 0..2 {
            let room = (screen[a] - want[a + 2]).max(0.0);
            let pulls = &mut pulls[a];
            pulls.retain(|p| (-0.5..=room + 0.5).contains(&p.to));
            let beyond = |p: &Pull| p.outward != 0.0 && (want[a] - p.to) * p.outward >= -0.5;
            let far = |p: &Pull| if beyond(p) { 0.0 } else { (p.to - want[a]).abs() };
            // What held it still does while it is there and the pointer has not pulled far enough,
            // unless the part is pushed past it into an edge.
            let pushed = pulls.iter().find(|p| beyond(p)).copied();
            let held = self.stuck[a].and_then(|to| pulls.iter().find(|p| (p.to - to).abs() < 0.5 && far(p) <= RELEASE));
            let took = pushed.or_else(|| {
                held.copied().or_else(|| {
                    pulls
                        .iter()
                        .filter(|p| far(p) <= CAPTURE)
                        .min_by(|x, y| far(x).total_cmp(&far(y)).then(y.screen.cmp(&x.screen)))
                        .copied()
                })
            });
            self.stuck[a] = took.map(|p| p.to);
            if let Some(p) = took {
                at[a] = p.to;
                lines[a] = Some(p.line);
            }
        }
        (at, lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [f32; 2] = [1920.0, 1080.0];

    fn put(snap: &mut Snap, x: f32, y: f32, others: &[Rect]) -> [f32; 2] {
        snap.apply([x, y, 100.0, 30.0], SCREEN, 8.0, 8.0, others).0
    }

    #[test]
    fn takes_hold_near_and_lets_go_only_far() {
        let mut s = Snap::default();
        assert_eq!(put(&mut s, 15.0, 500.0, &[])[0], 15.0, "too far to take hold");
        assert_eq!(put(&mut s, 12.0, 500.0, &[])[0], 8.0);
        assert_eq!(put(&mut s, 19.0, 500.0, &[])[0], 8.0, "held while the pull is short");
        assert_eq!(put(&mut s, 21.0, 500.0, &[])[0], 21.0, "comes away");
        assert_eq!(put(&mut s, 19.0, 500.0, &[])[0], 19.0, "and does not jump back");
        assert_eq!(put(&mut s, 908.0, 500.0, &[])[0], 910.0, "the middle");
        s.clear();
        assert_eq!(put(&mut s, 0.0, 500.0, &[])[0], 0.0, "pushed into the edge it goes to the edge");
        assert_eq!(put(&mut s, 1820.0, 1050.0, &[]), [1820.0, 1050.0], "the very corner");
        s.clear();
        assert_eq!(put(&mut s, 12.0, 500.0, &[])[0], 8.0);
        assert_eq!(put(&mut s, 0.0, 500.0, &[])[0], 0.0, "pushed on past the margin that held it");
    }

    #[test]
    fn a_tall_column_is_not_drawn_to_the_middle_or_the_bottom() {
        let mut s = Snap::default();
        let other = [300.0, 84.0, 222.0, 600.0];
        let put = |x: f32, y: f32, s: &mut Snap| s.apply_column([x, y, 222.0, 900.0], SCREEN, 10.0, 10.0, &[other]).0;
        // The bottom margin would be at 170 and the middle at 90: neither pulls.
        assert_eq!(put(900.0, 171.0, &mut s), [900.0, 171.0]);
        assert_eq!(put(900.0, 87.0, &mut s), [900.0, 84.0], "tops in a row");
        assert_eq!(put(530.0, 87.0, &mut s), [532.0, 84.0], "a gap beside it");
        s.clear();
        assert_eq!(
            s.apply_column([303.0, 690.0, 222.0, 108.0], SCREEN, 10.0, 10.0, &[other]).0,
            [300.0, 694.0],
            "in line under it"
        );
        s.clear();
        assert_eq!(put(905.0, 1500.0, &mut s), [905.0, 1500.0]);
    }

    #[test]
    fn a_neighbour_pulls_only_what_stands_against_it() {
        let other = [400.0, 400.0, 100.0, 30.0];
        let mut s = Snap::default();
        assert_eq!(put(&mut s, 505.0, 405.0, &[other]), [508.0, 400.0], "beside it, a gap away, tops in line");
        s.clear();
        assert_eq!(put(&mut s, 403.0, 437.0, &[other]), [400.0, 438.0], "under it, one column");
        s.clear();
        assert_eq!(put(&mut s, 403.0, 700.0, &[other]), [403.0, 700.0], "far below it pulls nothing");
    }
}
