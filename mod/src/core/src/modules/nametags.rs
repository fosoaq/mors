//! Nametags: names over players (and named mobs) with health and distance, through walls (ping,
//! game mode, friends left out).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene},
    setting::Setting,
    world::{Class, Entity},
};

pub const ID: &str = "nametags";

pub fn info() -> Info {
    Info::new(ID, "Nametags", Category::Render, "Names with health and distance over players.")
        .safe()
        .setting(Setting::bool("health", "Health", true))
        .setting(Setting::bool("distance", "Distance", true))
        .setting(Setting::bool("ping", "Ping", true))
        .setting(Setting::bool("gamemode", "Game mode", false))
        .setting(Setting::bool("ignore_friends", "Ignore friends", false))
        .setting(Setting::bool("mobs", "Named mobs", false))
        .setting(Setting::float("range", "Range", 128.0, 8.0, 512.0, 8.0).unit(" m"))
}

/// The colour of a health share: green full, yellow half, red low (RGB).
pub fn health_color(share: f32) -> u32 {
    if share > 0.66 {
        0x5dff7a
    } else if share > 0.33 {
        0xffd45d
    } else {
        0xff5d5d
    }
}

pub fn draw(r: &Registry, entities: &[Entity], eye: [f64; 3], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    for e in entities {
        let named = e.class == Class::Player || (r.bool(ID, "mobs") && e.name.is_some());
        let d = e.distance(eye);
        if !named || !e.alive || e.spectator || d > r.float(ID, "range") {
            continue;
        }
        let Some(name) = e.name.clone() else { continue };
        let friend = r.is_friend(&name, None);
        if friend && r.bool(ID, "ignore_friends") {
            continue;
        }
        let mut line = vec![(name, if friend { 0xff5dffa0 } else { 0xffffffff })];
        if r.bool(ID, "health") && e.max_health > 0.0 {
            let share = (e.health / e.max_health).clamp(0.0, 1.0);
            line.push((format!(" {:.0}", e.health.max(0.0)), 0xff00_0000 | health_color(share)));
        }
        if r.bool(ID, "gamemode")
            && let Some(mode) = e.gamemode
        {
            let m = ["S", "C", "A", "Sp"].get(mode as usize).copied().unwrap_or("?");
            line.insert(0, (format!("[{m}] "), 0xffe8b923));
        }
        if r.bool(ID, "ping")
            && let Some(ping) = e.ping
        {
            line.push((format!(" {ping}ms"), 0xff14aaaa));
        }
        if r.bool(ID, "distance") {
            line.push((format!(" {d:.0}m"), 0xffa0a4b4));
        }
        scene.labels.push(Label {
            at: [e.center()[0], e.max[1] + 0.5, e.center()[2]],
            lines: line,
            background: true,
            scale: 1.0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::esp::tests::entity;

    #[test]
    fn players_get_a_tag_with_health_and_distance() {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let mut scene = Scene::default();
        let hurt = Entity { health: 5.0, ..entity(Class::Player, [10.0, 0.0, 0.0]) };
        draw(&r, &[hurt, entity(Class::Hostile, [5.0, 0.0, 0.0])], [0.0; 3], &mut scene);
        assert_eq!(scene.labels.len(), 1);
        let text: String = scene.labels[0].lines.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(text, "Steve 5 10m");
        assert_eq!(scene.labels[0].lines[1].1, 0xffff5d5d, "low health is red");
    }
}
