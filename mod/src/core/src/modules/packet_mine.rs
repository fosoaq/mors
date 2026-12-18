//! Packet Mine: a click on a block queues it, and it is mined by packets in the background while
//! you look and do elsewhere (queue, range, render). The game's own dig of the click is never
//! sent.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "packet_mine";

pub fn info() -> Info {
    Info::new(ID, "Packet Mine", Category::World, "Mines the blocks you click in the background.")
        .setting(Setting::float("range", "Range", 5.0, 1.0, 6.0, 0.1).unit(" m"))
        .setting(Setting::int("queue", "Queue", 5, 1, 20).help("How many blocks may wait."))
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
}

/// The queue and the dig at its front.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub queue: Vec<[i32; 3]>,
    /// The front block's progress, once its start went.
    pub done: Option<f32>,
}

impl State {
    /// A clicked block joins the queue (once).
    pub fn add(&mut self, p: [i32; 3], max: usize) {
        if !self.queue.contains(&p) && self.queue.len() < max {
            self.queue.push(p);
        }
    }
}

pub fn draw(r: &Registry, s: &State, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let c = r.color(ID, "color");
    for (i, p) in s.queue.iter().enumerate() {
        let min = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
        let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
        scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 1.5 }, true);
        if i == 0
            && let Some(d) = s.done
        {
            let h = 0.5 * f64::from(d.clamp(0.0, 1.0));
            let mid = [min[0] + 0.5, min[1] + 0.5, min[2] + 0.5];
            scene.add(
                Shape::Fill {
                    min: [mid[0] - h, mid[1] - h, mid[2] - h],
                    max: [mid[0] + h, mid[1] + h, mid[2] + h],
                    color: argb(c, Some(0x60)),
                },
                true,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn queue_once() {
        let mut s = super::State::default();
        s.add([1, 2, 3], 2);
        s.add([1, 2, 3], 2);
        s.add([4, 5, 6], 2);
        s.add([7, 8, 9], 2);
        assert_eq!(s.queue, vec![[1, 2, 3], [4, 5, 6]]);
    }
}
