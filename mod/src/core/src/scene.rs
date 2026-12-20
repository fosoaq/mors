//! What modules draw in the world this frame, as plain shapes; the game side turns them into
//! the view's lines and quads, and the labels into HUD text at their points.

/// ARGB.
pub type Argb = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line {
        from: [f64; 3],
        to: [f64; 3],
        color: Argb,
        width: f32,
    },
    Outline {
        min: [f64; 3],
        max: [f64; 3],
        color: Argb,
        width: f32,
    },
    Fill {
        min: [f64; 3],
        max: [f64; 3],
        color: Argb,
    },
    /// One quad, any way turned.
    Quad {
        corners: [[f64; 3]; 4],
        color: Argb,
    },
    /// A beam up from `base`, `height` blocks.
    Beam {
        base: [f64; 3],
        height: f64,
        color: Argb,
    },
}

/// A shape and whether walls hide it.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub shape: Shape,
    pub through_walls: bool,
}

/// Text over a point, drawn on the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub at: [f64; 3],
    pub lines: Vec<(String, Argb)>,
    pub background: bool,
    /// Bigger when nearer, as nametags.
    pub scale: f32,
}

/// Which of Mors' own shaders a sprite is drawn with (`assets/mors/shaders/pipeline/`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    /// A ring on the ground, its rim where `uv` is 1 from the centre; walls hide it.
    Ring,
    /// A soft light, added to the picture.
    Glow,
    /// A soft light with a white-hot core, added to the picture.
    Spark,
    /// Skybox's aurora and plasma: the whole sky, before the terrain.
    SkyAurora,
    SkyPlasma,
}

impl Look {
    pub const ALL: [Look; 5] = [Look::Ring, Look::Glow, Look::Spark, Look::SkyAurora, Look::SkyPlasma];

    /// Added to the picture (lights), or laid over it by its alpha.
    pub fn additive(self) -> bool {
        matches!(self, Look::Glow | Look::Spark)
    }

    /// The pipeline's id (and its shader's), in Mors' namespace.
    pub fn id(self) -> &'static str {
        match self {
            Look::Ring => "mors:ring",
            Look::Glow => "mors:glow",
            Look::Spark => "mors:spark",
            Look::SkyAurora => "mors:sky_aurora",
            Look::SkyPlasma => "mors:sky_plasma",
        }
    }
}

/// A square drawn by one of Mors' shaders: corners top left, bottom left, bottom right, top
/// right, which the shader sees as `uv` (-r, -r), (-r, r), (r, r), (r, -r), r = `reach`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub look: Look,
    pub corners: [[f64; 3]; 4],
    /// ARGB: the alpha is the sprite's strength.
    pub color: Argb,
    pub reach: f32,
}

impl Sprite {
    /// Lying flat, centred on `at`, `half` blocks from the centre to a side.
    pub fn flat(look: Look, at: [f64; 3], half: f64, color: Argb) -> Sprite {
        let [x, y, z] = at;
        Sprite {
            look,
            corners: [
                [x - half, y, z - half],
                [x - half, y, z + half],
                [x + half, y, z + half],
                [x + half, y, z - half],
            ],
            color,
            reach: 1.0,
        }
    }

    /// Facing `eye`, centred on `at`, `half` blocks from the centre to a side.
    pub fn facing(look: Look, eye: [f64; 3], at: [f64; 3], half: f64, color: Argb) -> Sprite {
        let f = norm(sub(at, eye)).unwrap_or([0.0, 0.0, 1.0]);
        // Straight up or down: any side will do.
        let right = norm(cross(f, [0.0, 1.0, 0.0])).unwrap_or([1.0, 0.0, 0.0]);
        let up = cross(right, f);
        let corner = |sx: f64, sy: f64| [0, 1, 2].map(|i| at[i] + (right[i] * sx + up[i] * sy) * half);
        Sprite {
            look,
            corners: [corner(-1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0)],
            color,
            reach: 1.0,
        }
    }
}

impl Sprite {
    /// The shader sees `uv` up to `reach` at the edges.
    pub fn reaching(mut self, reach: f32) -> Sprite {
        self.reach = reach;
        self
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    (l > 1e-9).then(|| a.map(|v| v / l))
}

/// A flat piece with a grid, drawn by Mors' grid shader: `uv` counts grid steps, a line stands at
/// every whole number. Corners run as a [`Sprite`]'s.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub corners: [[f64; 3]; 4],
    pub uv: [[f32; 2]; 4],
    /// ARGB, made by [`Panel::color`]: the alpha holds the lines' width and opacity.
    pub color: Argb,
    pub through_walls: bool,
}

impl Panel {
    /// The grid's pipeline where walls hide it, and the one seen through them; both draw with the
    /// shader of the first.
    pub const PIPELINE: &'static str = "mors:claim_grid";
    pub const THROUGH_PIPELINE: &'static str = "mors:claim_grid_through";

    /// `rgb` for lines `width` pixels wide (1 to 4) and `opacity` (0 to 1) opaque, as the shader
    /// reads them.
    pub fn color(rgb: u32, width: i64, opacity: f64) -> Argb {
        let alpha = (width.clamp(1, 4) - 1) as u32 * 64 + (opacity.clamp(0.0, 1.0) * 63.0).round() as u32;
        alpha << 24 | (rgb & 0x00ff_ffff)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub shapes: Vec<Drawn>,
    pub labels: Vec<Label>,
    pub sprites: Vec<Sprite>,
    pub panels: Vec<Panel>,
}

impl Scene {
    pub fn add(&mut self, shape: Shape, through_walls: bool) {
        self.shapes.push(Drawn { shape, through_walls });
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
        self.labels.clear();
        self.sprites.clear();
        self.panels.clear();
    }
}

/// The 12 edges of a box.
pub fn box_edges(min: [f64; 3], max: [f64; 3]) -> [([f64; 3], [f64; 3]); 12] {
    let c = |i: usize| {
        [
            if i & 1 == 0 { min[0] } else { max[0] },
            if i & 2 == 0 { min[1] } else { max[1] },
            if i & 4 == 0 { min[2] } else { max[2] },
        ]
    };
    [
        (c(0), c(1)),
        (c(2), c(3)),
        (c(4), c(5)),
        (c(6), c(7)),
        (c(0), c(2)),
        (c(1), c(3)),
        (c(4), c(6)),
        (c(5), c(7)),
        (c(0), c(4)),
        (c(1), c(5)),
        (c(2), c(6)),
        (c(3), c(7)),
    ]
}

/// The six faces of a box: west, east, north, south, bottom, top.
pub fn box_faces(min: [f64; 3], max: [f64; 3]) -> [[[f64; 3]; 4]; 6] {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    [
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
    ]
}

/// RGBA (settings) to ARGB (drawing), with the alpha replaced when `alpha` is given.
pub fn argb(rgba: u32, alpha: Option<u8>) -> Argb {
    let a = alpha.map_or(rgba & 0xff, u32::from);
    a << 24 | rgba >> 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_and_colours() {
        let edges = box_edges([0.0; 3], [1.0; 3]);
        for (a, b) in edges {
            let differ = (0..3).filter(|&i| a[i] != b[i]).count();
            assert_eq!(differ, 1, "an edge runs along one axis");
        }
        assert_eq!(argb(0x11223344, None), 0x44112233);
        assert_eq!(argb(0x112233ff, Some(0x40)), 0x40112233);
    }
}
