//! ESP: players and mobs boxed or glowing through walls, coloured by what they are.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
    world::{Class, Entity},
};

pub const ID: &str = "esp";
pub const TARGETS: &[&str] = &["Players", "Hostile", "Passive", "Other"];

pub fn info() -> Info {
    Info::new(ID, "ESP", Category::Render, "Shows players and mobs through walls.")
        .bind("p")
        .safe()
        .setting(Setting::choice("style", "Style", &["Box", "Glow", "Both"], "Both"))
        .setting(Setting::multi("targets", "Targets", TARGETS, &["Players", "Hostile"]))
        .setting(Setting::bool("invisible", "Invisible", true).help("Also players and mobs hidden by Invisibility."))
        .setting(Setting::float("range", "Range", 128.0, 8.0, 512.0, 8.0).unit(" m"))
        .setting(Setting::int("fill", "Fill", 30, 0, 255).help("How opaque the box's sides are (0 for none)."))
        .setting(Setting::color("players", "Players", 0xff5d6cff).group("Colours"))
        .setting(Setting::color("friends", "Friends", 0x5dffa0ff).group("Colours"))
        .setting(Setting::color("hostile", "Hostile", 0xffb347ff).group("Colours"))
        .setting(Setting::color("passive", "Passive", 0x7fd0ffff).group("Colours"))
        .setting(Setting::color("other", "Other", 0xc8c8c8ff).group("Colours"))
}

/// Whether ESP shows `e`, seen from `eye`.
pub fn shown(r: &Registry, e: &Entity, eye: [f64; 3]) -> bool {
    if !e.alive || e.spectator {
        return false;
    }
    if e.invisible && !r.bool(ID, "invisible") {
        return false;
    }
    let wanted = match e.class {
        Class::Player => "Players",
        Class::Hostile => "Hostile",
        Class::Passive => "Passive",
        Class::Other => "Other",
    };
    r.has(ID, "targets", wanted) && e.distance(eye) <= r.float(ID, "range")
}

/// The colour (RGBA) ESP gives `e`.
pub fn color(r: &Registry, e: &Entity) -> u32 {
    let setting = match e.class {
        Class::Player if e.name.as_deref().is_some_and(|n| r.is_friend(n, None)) => "friends",
        Class::Player => "players",
        Class::Hostile => "hostile",
        Class::Passive => "passive",
        Class::Other => "other",
    };
    r.color(ID, setting)
}

fn glow(r: &Registry) -> bool {
    matches!(r.choice(ID, "style"), "Glow" | "Both")
}

fn boxes(r: &Registry) -> bool {
    matches!(r.choice(ID, "style"), "Box" | "Both")
}

/// The frame's boxes.
pub fn draw(r: &Registry, entities: &[Entity], eye: [f64; 3], scene: &mut Scene) {
    if !r.is_on(ID) || !boxes(r) {
        return;
    }
    let fill = r.int(ID, "fill").clamp(0, 255) as u8;
    for e in entities.iter().filter(|e| shown(r, e, eye)) {
        let c = color(r, e);
        scene.add(Shape::Outline { min: e.min, max: e.max, color: argb(c, Some(0xff)), width: 1.5 }, true);
        if fill > 0 {
            scene.add(Shape::Fill { min: e.min, max: e.max, color: argb(c, Some(fill)) }, true);
        }
    }
}

/// The outline colour (RGB) for entity `id`, when ESP makes it glow.
pub fn outline(r: &Registry, e: &Entity, eye: [f64; 3]) -> Option<u32> {
    (r.is_on(ID) && glow(r) && shown(r, e, eye)).then(|| color(r, e) >> 8)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn entity(class: Class, at: [f64; 3]) -> Entity {
        Entity {
            id: 1,
            class,
            kind: "minecraft:zombie".into(),
            name: (class == Class::Player).then(|| "Steve".to_string()),
            uuid: None,
            position: at,
            min: at,
            max: [at[0] + 0.6, at[1] + 1.8, at[2] + 0.6],
            health: 20.0,
            max_health: 20.0,
            invisible: false,
            spectator: false,
            alive: true,
            ping: None,
            gamemode: None,
        }
    }

    fn registry() -> Registry {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        r
    }

    #[test]
    fn targets_range_and_friends() {
        let mut r = registry();
        let player = entity(Class::Player, [10.0, 64.0, 0.0]);
        let cow = entity(Class::Passive, [5.0, 64.0, 0.0]);
        let far = entity(Class::Hostile, [500.0, 64.0, 0.0]);
        let eye = [0.0, 65.0, 0.0];
        assert!(shown(&r, &player, eye));
        assert!(!shown(&r, &cow, eye), "passive is off by default");
        assert!(!shown(&r, &far, eye), "beyond the range");
        assert_eq!(color(&r, &player), 0xff5d6cff);
        r.add_friend("steve", None);
        assert_eq!(color(&r, &player), 0x5dffa0ff);
        let spectator = Entity { spectator: true, ..player.clone() };
        assert!(!shown(&r, &spectator, eye));
    }

    #[test]
    fn boxes_and_glow_by_style() {
        let mut r = registry();
        let player = entity(Class::Player, [10.0, 64.0, 0.0]);
        let mut scene = Scene::default();
        draw(&r, std::slice::from_ref(&player), [0.0; 3], &mut scene);
        assert_eq!(scene.shapes.len(), 2, "an outline and a fill");
        assert_eq!(outline(&r, &player, [0.0; 3]), Some(0xff5d6c));
        r.set_text(0, "style", "box").unwrap();
        assert_eq!(outline(&r, &player, [0.0; 3]), None);
    }
}
