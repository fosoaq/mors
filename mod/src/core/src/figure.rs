//! A player from their skin, without the game's entity renderer (there is no world on the title
//! screen): the face, and the whole figure turned and seen straight on. Seen without perspective
//! every side of a box is a parallelogram, so a textured quad shows it exactly.

use crate::kit::Rect;

/// A piece of the skin on the screen: corners clockwise from the picture's top left, the same
/// corners in the skin (0..1), and how light the side is (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub quad: [[f32; 2]; 4],
    pub uv: [[f32; 2]; 4],
    pub light: f32,
}

const SKIN: f32 = 64.0;

/// The face and the hat over it, in a square of `size` at `at`.
pub fn face(at: [f32; 2], size: f32) -> [Piece; 2] {
    [8.0, 40.0].map(|u| {
        // The hat stands out a little, as it does on the model.
        let out = if u > 8.0 { size * 0.03 } else { 0.0 };
        let (x0, y0, x1, y1) = (at[0] - out, at[1] - out, at[0] + size + out, at[1] + size + out);
        Piece { quad: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], uv: uv(u, 8.0, 8.0, 8.0), light: 1.0 }
    })
}

fn uv(u: f32, v: f32, w: f32, h: f32) -> [[f32; 2]; 4] {
    let (u0, v0, u1, v1) = (u / SKIN, v / SKIN, (u + w) / SKIN, (v + h) / SKIN);
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

/// A box of the model: its size, its middle (y down from the figure's middle), where its
/// unfolded sides start in the skin, and those of the layer over it with how far that stands out.
struct Part {
    size: [f32; 3],
    at: [f32; 2],
    uv: [f32; 2],
    over: [f32; 2],
    out: f32,
}

fn parts(slim: bool) -> [Part; 6] {
    let arm = if slim { 3.0 } else { 4.0 };
    let reach = 4.0 + arm / 2.0;
    let part = |size, at, uv, over, out| Part { size, at, uv, over, out };
    [
        part([8.0, 8.0, 8.0], [0.0, -12.0], [0.0, 0.0], [32.0, 0.0], 0.5),
        part([8.0, 12.0, 4.0], [0.0, -2.0], [16.0, 16.0], [16.0, 32.0], 0.25),
        // The player's right is on the left of the picture.
        part([arm, 12.0, 4.0], [-reach, -2.0], [40.0, 16.0], [40.0, 32.0], 0.25),
        part([arm, 12.0, 4.0], [reach, -2.0], [32.0, 48.0], [48.0, 48.0], 0.25),
        part([4.0, 12.0, 4.0], [-2.0, 10.0], [0.0, 16.0], [0.0, 32.0], 0.25),
        part([4.0, 12.0, 4.0], [2.0, 10.0], [16.0, 48.0], [0.0, 48.0], 0.25),
    ]
}

/// The figure standing in `r`, turned by `yaw` (degrees, 0 faces the viewer, positive to the
/// picture's right) and tipped by `pitch`; back to front.
pub fn figure(r: Rect, yaw: f32, pitch: f32, slim: bool) -> Vec<Piece> {
    // 32 high and 16 wide, with room for the tips of a tilted one.
    let scale = (r[3] / 36.0).min(r[2] / 22.0);
    let middle = [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
    let ((sy, cy), (sp, cp)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
    // x right, y down, z towards the viewer.
    let turn = |[x, y, z]: [f32; 3]| {
        let (x, z) = (x * cy + z * sy, z * cy - x * sy);
        [x, y * cp - z * sp, y * sp + z * cp]
    };
    let mut out: Vec<(f32, Piece)> = Vec::with_capacity(48);
    for (n, p) in parts(slim).iter().enumerate() {
        for (layer, at_uv, grown) in [(0, p.uv, 0.0), (1, p.over, p.out)] {
            let [w, h, d] = p.size;
            let (x, y, z) = (w / 2.0 + grown, h / 2.0 + grown, d / 2.0 + grown);
            let [u, v] = at_uv;
            // Each side: its corners from the picture's top left clockwise, its place in the skin,
            // its light.
            let sides: [([[f32; 3]; 4], [f32; 4], f32); 6] = [
                ([[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]], [u + d, v + d, w, h], 1.0),
                ([[x, -y, -z], [-x, -y, -z], [-x, y, -z], [x, y, -z]], [u + d + w + d, v + d, w, h], 0.8),
                ([[-x, -y, -z], [-x, -y, z], [-x, y, z], [-x, y, -z]], [u, v + d, d, h], 0.72),
                ([[x, -y, z], [x, -y, -z], [x, y, -z], [x, y, z]], [u + d + w, v + d, d, h], 0.86),
                ([[-x, -y, -z], [x, -y, -z], [x, -y, z], [-x, -y, z]], [u + d, v, w, d], 1.0),
                ([[-x, y, z], [x, y, z], [x, y, -z], [-x, y, -z]], [u + d + w, v, w, d], 0.6),
            ];
            for (corners, [su, sv, sw, sh], light) in sides {
                let seen = corners.map(|[cx, cy, cz]| turn([cx + p.at[0], cy + p.at[1], cz]));
                let quad = seen.map(|[x, y, _]| [middle[0] + x * scale, middle[1] + y * scale]);
                let (a, b) = (
                    [quad[1][0] - quad[0][0], quad[1][1] - quad[0][1]],
                    [quad[3][0] - quad[0][0], quad[3][1] - quad[0][1]],
                );
                // The base's far sides are hidden by its near ones; the layer over it may have
                // holes, so its inside shows.
                let facing = a[0] * b[1] - a[1] * b[0] > 1e-3;
                if !facing && layer == 0 {
                    continue;
                }
                let depth = seen.iter().map(|c| c[2]).sum::<f32>() / 4.0;
                // Nearer boxes whole over farther ones; within a box the far inside, the body,
                // then the near side of the layer.
                let box_depth = turn([p.at[0], p.at[1], 0.0])[2] + if n == 0 { 0.5 * pitch.signum() } else { 0.0 };
                let order = box_depth * 100.0
                    + if !facing {
                        -40.0
                    } else if layer == 0 {
                        0.0
                    } else {
                        40.0
                    }
                    + depth;
                out.push((
                    order,
                    Piece { quad, uv: uv(su, sv, sw, sh), light: if facing { light } else { light * 0.7 } },
                ));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = [100.0, 50.0, 300.0, 320.0];

    fn has(pieces: &[Piece], u: f32, v: f32) -> bool {
        pieces.iter().any(|p| p.uv[0] == [u / SKIN, v / SKIN])
    }

    #[test]
    fn it_faces_the_viewer_and_turns() {
        let front = figure(R, 0.0, 0.0, false);
        assert!(has(&front, 8.0, 8.0), "the face");
        assert!(!has(&front, 24.0, 8.0), "not the back of the head");
        let back = figure(R, 180.0, 0.0, false);
        assert!(has(&back, 24.0, 8.0) && !has(&back, 8.0, 8.0));
        let right = figure(R, 90.0, 0.0, false);
        assert!(
            has(&right, 0.0, 8.0) && !has(&right, 16.0, 8.0),
            "turned to the picture's right its own right side shows"
        );
    }

    #[test]
    fn it_stays_in_its_place_however_it_is_turned() {
        for yaw in (0..360).step_by(15) {
            for pitch in [-40.0, 0.0, 40.0] {
                for p in figure(R, yaw as f32, pitch, yaw % 30 == 0) {
                    for [x, y] in p.quad {
                        assert!(
                            (R[0]..=R[0] + R[2]).contains(&x) && (R[1] - 12.0..=R[1] + R[3] + 12.0).contains(&y),
                            "{x} {y} at {yaw}/{pitch}"
                        );
                    }
                    assert!(p.uv.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
                }
            }
        }
    }

    #[test]
    fn slim_arms_are_three_wide() {
        let arm = |slim| {
            figure(R, 0.0, 0.0, slim)
                .into_iter()
                .find(|p| p.uv[0] == [44.0 / SKIN, 20.0 / SKIN])
                .map(|p| p.quad[1][0] - p.quad[0][0])
                .unwrap()
        };
        assert!((arm(true) / arm(false) - 0.75).abs() < 1e-3);
    }
}
