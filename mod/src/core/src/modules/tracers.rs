//! Tracers: lines from the crosshair to the players and mobs ESP would show (the point aimed at:
//! head, body, feet; a stem through the target; friends left out).

use crate::{
    module::{Category, Info},
    modules::esp,
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
    world::{Class, Entity, View},
};

pub const ID: &str = "tracers";
pub const POINTS: &[&str] = &["head", "body", "feet"];

pub fn info() -> Info {
    Info::new(ID, "Tracers", Category::Render, "Lines from the crosshair to players and mobs.")
        .safe()
        .setting(Setting::multi("targets", "Targets", esp::TARGETS, &["Players"]))
        .setting(Setting::float("range", "Range", 256.0, 8.0, 512.0, 8.0).unit(" m"))
        .setting(Setting::float("width", "Width", 1.5, 0.5, 4.0, 0.5))
        .setting(Setting::int("alpha", "Opacity", 200, 20, 255))
        .setting(Setting::bool("by_distance", "Colour by distance", false).help("Red near, green far."))
        .setting(Setting::choice("point", "To", POINTS, "body"))
        .setting(Setting::bool("stem", "Stem", true).help("A line from the target's feet to its head."))
        .setting(Setting::bool("ignore_friends", "Ignore friends", false))
}

pub fn draw(r: &Registry, entities: &[Entity], view: &View, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let f = view.forward();
    let start = [view.camera[0] + f[0], view.camera[1] + f[1], view.camera[2] + f[2]];
    let alpha = r.int(ID, "alpha").clamp(0, 255) as u8;
    let width = r.float(ID, "width") as f32;
    let range = r.float(ID, "range");
    for e in entities {
        let wanted = match e.class {
            Class::Player => "Players",
            Class::Hostile => "Hostile",
            Class::Passive => "Passive",
            Class::Other => "Other",
        };
        let d = e.distance(view.camera);
        if !e.alive || e.spectator || !r.has(ID, "targets", wanted) || d > range {
            continue;
        }
        let rgba = if r.bool(ID, "by_distance") {
            let t = (d / 64.0).min(1.0);
            let red = (255.0 * (1.0 - t)) as u32;
            let green = (255.0 * t) as u32;
            red << 24 | green << 16 | 0x40ff
        } else if r.index(esp::ID).is_some() {
            esp::color(r, e)
        } else {
            0xffffffff
        };
        if r.bool(ID, "ignore_friends") && e.name.as_deref().is_some_and(|n| r.is_friend(n, None)) {
            continue;
        }
        let c = e.center();
        let to = match r.choice(ID, "point") {
            "head" => [c[0], e.max[1] - 0.2, c[2]],
            "feet" => [c[0], e.min[1], c[2]],
            _ => c,
        };
        let color = argb(rgba, Some(alpha));
        scene.add(Shape::Line { from: start, to, color, width }, true);
        if r.bool(ID, "stem") {
            scene.add(Shape::Line { from: [c[0], e.min[1], c[2]], to: [c[0], e.max[1], c[2]], color, width }, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{modules::esp::tests::entity, world::tests::view};

    #[test]
    fn a_line_to_each_target_from_in_front_of_the_eye() {
        let mut r = Registry::new(vec![esp::info(), info()]);
        r.set_on(1, true);
        let mut scene = Scene::default();
        let es = [entity(Class::Player, [3.0, 0.0, 3.0]), entity(Class::Hostile, [1.0, 0.0, 1.0])];
        draw(&r, &es, &view(), &mut scene);
        assert_eq!(scene.shapes.len(), 2, "players only by default: the line and the stem");
        let crate::scene::Shape::Line { from, .. } = scene.shapes[0].shape else { panic!() };
        assert!((from[2] - 1.0).abs() < 1e-9, "one block ahead: {from:?}");
    }
}
