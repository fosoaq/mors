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
    /// The way out of the screen from a margin: -1 or 1, and everything that way is the margin's.
    outward: f32,
}

impl Snap {
    pub fn clear(&mut self) {
        *self = Snap::default();
    }

    /// Where `want` goes, and the lines it is held by (across, down). `margin` is kept from the
    /// screen's edges and `gap` between neighbours.
    pub fn apply(&mut self, want: Rect, screen: [f32; 2], margin: f32, gap: f32, others: &[Rect]) -> ([f32; 2], [Option<f32>; 2]) {
        let mut at = [want[0], want[1]];
        let mut lines = [None; 2];
        for a in 0..2 {
            let pulls = pulls(a, want, screen[a], margin, gap, others);
            let far = |p: &Pull| if (want[a] - p.to) * p.outward > 0.0 { 0.0 } else { (p.to - want[a]).abs() };
            // What held it still does while it is there and the pointer has not pulled far enough.
            let held = self.stuck[a].and_then(|to| pulls.iter().find(|p| (p.to - to).abs() < 0.5 && far(p) <= RELEASE));
            let took = held.or_else(|| {
                pulls.iter().filter(|p| far(p) <= CAPTURE).min_by(|x, y| far(x).total_cmp(&far(y)).then(y.screen.cmp(&x.screen)))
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

fn pulls(a: usize, want: Rect, len: f32, margin: f32, gap: f32, others: &[Rect]) -> Vec<Pull> {
    let size = want[a + 2];
    let room = (len - size).max(0.0);
    let c = 1 - a;
    let mut out = vec![
        Pull { to: margin, line: margin, screen: true, outward: -1.0 },
        Pull { to: (len - size) / 2.0, line: len / 2.0, screen: true, outward: 0.0 },
        Pull { to: len - margin - size, line: len - margin, screen: true, outward: 1.0 },
    ];
    for o in others {
        // How far apart the two are across the other axis; negative: they stand side by side.
        let apart = (o[c] - (want[c] + want[c + 2])).max(want[c] - (o[c] + o[c + 2]));
        let (from, to) = (o[a], o[a] + o[a + 2]);
        if apart < 0.0 {
            out.push(Pull { to: to + gap, line: to, screen: false, outward: 0.0 });
            out.push(Pull { to: from - gap - size, line: from, screen: false, outward: 0.0 });
        } else if apart <= gap * 2.0 {
            out.push(Pull { to: from, line: from, screen: false, outward: 0.0 });
            out.push(Pull { to: to - size, line: to, screen: false, outward: 0.0 });
        }
    }
    out.retain(|p| (-0.5..=room + 0.5).contains(&p.to));
    out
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
        assert_eq!(put(&mut s, 0.0, 500.0, &[])[0], 8.0, "pushed into the edge it stops at the margin");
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
