//! The world as modules see it: plain snapshots the game side fills each frame or tick.

/// What sort of entity it is, for target filters and colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Player,
    Hostile,
    Passive,
    Other,
}

impl Class {
    /// From the entity type's spawn category (`monster`, `creature`, `ambient`, `water_creature`…).
    pub fn of(player: bool, category: &str) -> Class {
        if player {
            Class::Player
        } else {
            match category {
                "monster" => Class::Hostile,
                "creature"
                | "ambient"
                | "water_creature"
                | "water_ambient"
                | "underground_water_creature"
                | "axolotls" => Class::Passive,
                _ => Class::Other,
            }
        }
    }
}

/// A living entity, where this frame draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub id: u32,
    pub class: Class,
    /// `minecraft:zombie`.
    pub kind: String,
    /// A player's name, or a mob's custom name.
    pub name: Option<String>,
    pub uuid: Option<u128>,
    /// Feet, interpolated for this frame.
    pub position: [f64; 3],
    /// Its box, interpolated like `position`.
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub health: f32,
    pub max_health: f32,
    pub invisible: bool,
    pub spectator: bool,
    pub alive: bool,
    /// A player's latency in ms and game mode (0 survival .. 3 spectator), from the player list.
    pub ping: Option<i32>,
    pub gamemode: Option<i32>,
}

impl Entity {
    pub fn center(&self) -> [f64; 3] {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) / 2.0)
    }

    pub fn distance(&self, from: [f64; 3]) -> f64 {
        let c = self.center();
        ((c[0] - from[0]).powi(2) + (c[1] - from[1]).powi(2) + (c[2] - from[2]).powi(2)).sqrt()
    }
}

/// Where the frame is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub camera: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// Camera-relative view matrix, column-major.
    pub view: [f32; 16],
    /// Projection matrix (reversed Z), column-major.
    pub projection: [f32; 16],
}

impl View {
    /// The unit vector the camera looks along (Minecraft's: yaw 0 faces +Z).
    pub fn forward(&self) -> [f64; 3] {
        let (yaw, pitch) = (f64::from(self.yaw).to_radians(), f64::from(self.pitch).to_radians());
        [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
    }

    /// The point's place on the screen in normalised device coordinates (x right, y up, both
    /// -1..1), or None behind the camera.
    pub fn project(&self, point: [f64; 3]) -> Option<[f64; 2]> {
        let rel = [
            (point[0] - self.camera[0]) as f32,
            (point[1] - self.camera[1]) as f32,
            (point[2] - self.camera[2]) as f32,
            1.0,
        ];
        let eye = mul(&self.view, rel);
        let clip = mul(&self.projection, eye);
        if clip[3] <= 1e-4 {
            return None;
        }
        Some([f64::from(clip[0] / clip[3]), f64::from(clip[1] / clip[3])])
    }
}

fn mul(m: &[f32; 16], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|row| (0..4).map(|col| m[col * 4 + row] * v[col]).sum())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const IDENTITY: [f32; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

    /// A simple perspective looking down -Z (OpenGL style), w = -z.
    pub fn perspective() -> [f32; 16] {
        [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., -1., 0., 0., 0.1, 0.]
    }

    pub fn view() -> View {
        View { camera: [0.0; 3], yaw: 0.0, pitch: 0.0, view: IDENTITY, projection: perspective() }
    }

    #[test]
    fn points_in_front_project_and_behind_do_not() {
        let v = view();
        assert_eq!(v.project([0.0, 0.0, -10.0]), Some([0.0, 0.0]));
        let [x, y] = v.project([5.0, 2.5, -10.0]).unwrap();
        assert!((x - 0.5).abs() < 1e-6 && (y - 0.25).abs() < 1e-6);
        assert_eq!(v.project([0.0, 0.0, 10.0]), None);
    }

    #[test]
    fn classes_and_the_look_direction() {
        assert_eq!(Class::of(true, "monster"), Class::Player);
        assert_eq!(Class::of(false, "monster"), Class::Hostile);
        assert_eq!(Class::of(false, "creature"), Class::Passive);
        assert_eq!(Class::of(false, "misc"), Class::Other);
        let f = View { yaw: 90.0, ..view() }.forward();
        assert!((f[0] + 1.0).abs() < 1e-9, "yaw 90 faces -X: {f:?}");
    }
}
