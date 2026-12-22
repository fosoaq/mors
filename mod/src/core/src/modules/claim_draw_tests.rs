use super::*;
use crate::{
    modules::{claim_book::Area, claim_esp},
    scene::Drawn,
};

const D: &str = "minecraft:overworld";

/// Areas of the player's, by their chunks' north-west and south-east corners.
#[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
fn state(areas: &[((i32, i32), (i32, i32))]) -> State {
    let mut s = State::default();
    let areas = areas.iter().map(|&(min, max)| {
        let chunks = ((max.0 - min.0 + 1) * (max.1 - min.1 + 1)) as usize;
        Area { dim: D.into(), min, max, chunks }
    });
    s.book.list(areas.collect());
    s.due(D, (0, 0), 20);
    s
}

fn registry(settings: &[(&str, &str)]) -> Registry {
    let mut r = Registry::new(vec![claim_esp::info()]);
    r.set_on(0, true);
    for (id, text) in settings {
        let j = r.info(0).index_of(id).expect("a setting of the module");
        let value = r.info(0).settings[j].parse(text).expect("a value it takes");
        r.set_value(0, j, value).unwrap();
    }
    r
}

fn drawn(r: &Registry, s: &State, camera: [f64; 3]) -> Scene {
    let mut scene = Scene::default();
    let eye = Eye { camera, feet: camera[1] - 1.62, reach: 576.0, heights: [-64.0, 320.0] };
    draw(r, s, D, eye, &mut scene);
    scene
}

fn line_ends(d: &Drawn) -> ([f64; 3], [f64; 3]) {
    match &d.shape {
        Shape::Line { from, to, .. } => (*from, *to),
        other => panic!("{other:?}"),
    }
}

fn lines_of(scene: &Scene) -> impl Iterator<Item = ([f64; 3], [f64; 3])> {
    scene.shapes.iter().filter(|d| matches!(d.shape, Shape::Line { .. })).map(line_ends)
}

/// A level line at `y`.
fn has_level(scene: &Scene, y: f64) -> bool {
    lines_of(scene).any(|(a, b)| (a[1] - y).abs() < 0.001 && (b[1] - y).abs() < 0.001)
}

const EYE: [f64; 3] = [8.0, 65.62, 8.0];

#[test]
fn a_wall_is_a_grid_with_a_frame() {
    let mut s = state(&[((0, 0), (0, 0))]);
    s.ground.see(D, Edge { along_x: true, line: 0, at: 0 }, [64; 16]);
    let scene = drawn(&registry(&[]), &s, EYE);
    // Each wall: the fine grid, and the chunk's lines bright and faint through blocks.
    assert_eq!(scene.panels.len(), 4 * 3);
    assert_eq!(scene.panels.iter().filter(|p| p.through_walls).count(), 4);
    // The fine grid counts steps of 4 by 8 blocks, from the wall's end and from height 0.
    let fine = &scene.panels[0];
    assert_eq!(fine.uv, [[0.0, 40.0], [0.0, -8.0], [4.0, -8.0], [4.0, 40.0]]);
    assert_eq!(scene.shapes.iter().filter(|d| matches!(d.shape, Shape::Quad { .. })).count(), 4);
    // The top of the world, not its bottom, and a line where the ground was seen.
    assert!(has_level(&scene, 320.0) && !has_level(&scene, -64.0) && has_level(&scene, 64.0 + SKIN));
}

#[test]
fn ground_never_seen_has_no_line() {
    let s = state(&[((0, 0), (0, 0))]);
    let scene = drawn(&registry(&[]), &s, EYE);
    assert!(!has_level(&scene, 64.0 + SKIN), "not one hanging at your feet");
    // A fence has to stand somewhere: there.
    let fence = drawn(&registry(&[("style", "Fence")]), &s, EYE);
    assert!(has_level(&fence, 64.0 + SKIN));
}

#[test]
fn the_grid_can_be_turned_off() {
    let s = state(&[((0, 0), (0, 0))]);
    let r = registry(&[("upright", "Off"), ("level", "Off"), ("fill_opacity", "0")]);
    let scene = drawn(&r, &s, EYE);
    assert!(scene.panels.is_empty());
    assert!(!scene.shapes.iter().any(|d| matches!(d.shape, Shape::Quad { .. })));
    assert!(!scene.shapes.is_empty(), "the frame stays");
}

#[test]
fn through_blocks_is_as_set() {
    let s = state(&[((0, 0), (0, 0))]);
    let hidden = drawn(&registry(&[("through", "Hidden")]), &s, EYE);
    assert!(hidden.shapes.iter().all(|d| !d.through_walls) && hidden.panels.iter().all(|p| !p.through_walls));
    let clear = drawn(&registry(&[("through", "Clear")]), &s, EYE);
    assert!(clear.shapes.iter().all(|d| d.through_walls) && clear.panels.iter().all(|p| p.through_walls));
}

#[test]
fn lines_have_no_panels_and_keep_the_chunk_sides_bolder() {
    let s = state(&[((0, 0), (0, 0))]);
    let scene = drawn(&registry(&[("style", "Lines"), ("ground_line", "off")]), &s, EYE);
    assert!(scene.panels.is_empty());
    // Every 8 blocks of height, in the whole world, and upright every 4.
    assert!(has_level(&scene, 72.0) && has_level(&scene, -56.0) && !has_level(&scene, 68.0));
    assert!(lines_of(&scene).any(|(a, b)| a[0] == 4.0 && b[0] == 4.0 && a[1] != b[1]));
    let width = |y: f64| {
        scene.shapes.iter().find_map(|d| match &d.shape {
            Shape::Line { from, to, width, .. } if from[1] == y && to[1] == y => Some(*width),
            _ => None,
        })
    };
    assert_eq!((width(64.0), width(72.0)), (Some(2.0), Some(1.0)));
}

#[test]
fn around_keeps_near_your_height() {
    let s = state(&[((0, 0), (0, 0))]);
    let scene = drawn(&registry(&[("height", "Around"), ("blocks", "10")]), &s, EYE);
    assert!(has_level(&scene, 54.0) && has_level(&scene, 74.0) && !has_level(&scene, 320.0));
}

#[test]
fn a_fence_stands_on_the_ground_as_it_was_seen() {
    let mut s = state(&[((0, 0), (0, 0))]);
    // The north side rises halfway along.
    let north = Edge { along_x: true, line: 0, at: 0 };
    let mut heights = [70_i16; 16];
    heights[8..].fill(73);
    s.ground.see(D, north, heights);
    let scene = drawn(&registry(&[("style", "Fence")]), &s, EYE);
    assert!(has_level(&scene, 70.0 + SKIN) && has_level(&scene, 73.0 + SKIN));
    assert!(has_level(&scene, 73.0) && has_level(&scene, 76.0), "the tops, three up");
    // The step between is joined, and posts reach the sky at the corners.
    assert!(lines_of(&scene).any(|(a, b)| a[0] == 8.0 && b[0] == 8.0 && a[1] == 70.0 + SKIN && b[1] == 73.0 + SKIN));
    assert!(lines_of(&scene).any(|(a, b)| a[1] == 70.0 && b[1] == 320.0));
    let without = drawn(&registry(&[("style", "Fence"), ("posts", "off")]), &s, EYE);
    assert!(!lines_of(&without).any(|(_, b)| b[1] == 320.0));
}

#[test]
fn under_a_roof_the_ground_is_the_floor() {
    let mut s = state(&[((0, 0), (0, 0))]);
    let north = Edge { along_x: true, line: 0, at: 0 };
    s.ground.see(D, north, [90; 16]);
    s.level.insert(north, [30; 16]);
    let r = registry(&[("style", "Fence")]);
    assert!(has_level(&drawn(&r, &s, EYE), 90.0 + SKIN));
    s.underground = true;
    assert!(has_level(&drawn(&r, &s, EYE), 30.0 + SKIN));
    let surface = registry(&[("style", "Fence"), ("follow", "Surface")]);
    assert!(has_level(&drawn(&surface, &s, EYE), 90.0 + SKIN));
}

#[test]
fn a_far_claim_is_drawn_within_reach() {
    let s = state(&[((1000, 0), (1001, 1))]);
    let scene = drawn(&registry(&[]), &s, EYE);
    assert!(!scene.shapes.is_empty() && !scene.panels.is_empty());
    let within = |p: &[f64; 3]| (0..3).map(|i| (p[i] - EYE[i]).powi(2)).sum::<f64>().sqrt() <= 576.0 + 1e-6;
    assert!(lines_of(&scene).all(|(a, b)| within(&a) && within(&b)));
    assert!(scene.panels.iter().all(|p| p.corners.iter().all(within)));
    let near = drawn(&registry(&[("distance", "1024")]), &s, EYE);
    assert!(near.shapes.is_empty() && near.panels.is_empty());
}

#[test]
fn only_the_land_asked_for_is_shown() {
    let s = state(&[((0, 0), (0, 0))]);
    let scene = drawn(&registry(&[("show_yours", "off")]), &s, EYE);
    assert!(scene.shapes.is_empty() && scene.panels.is_empty());
    let mut off = registry(&[]);
    off.set_on(0, false);
    assert!(drawn(&off, &s, EYE).shapes.is_empty());
}

#[test]
fn the_sides_between_your_chunks_are_drawn_when_asked() {
    let mut s = state(&[((0, 0), (1, 0))]);
    s.ground.see(D, Edge { along_x: false, line: 1, at: 0 }, [64; 16]);
    // The side at x = 16 runs along z.
    let at_16 = |scene: &Scene| {
        lines_of(scene).any(|(a, b)| (a[0] - 16.0).abs() < 0.01 && (b[0] - 16.0).abs() < 0.01 && a[2] != b[2])
    };
    let style = [("style", "Fence"), ("posts", "off"), ("upright", "Off")];
    assert!(!at_16(&drawn(&registry(&style), &s, EYE)));
    let mut inner = style.to_vec();
    inner.push(("inner", "on"));
    assert!(at_16(&drawn(&registry(&inner), &s, EYE)));
}

#[test]
fn a_crowd_of_claims_fits_the_frame() {
    let mut areas = Vec::new();
    for x in (-12..12).step_by(2) {
        for z in (-12..12).step_by(2) {
            areas.push(((x, z), (x, z)));
        }
    }
    let s = state(&areas);
    for style in ["Wall", "Lines", "Fence"] {
        let scene = drawn(&registry(&[("style", style), ("level", "2"), ("upright", "2")]), &s, EYE);
        let lines = lines_of(&scene).count();
        let quads = scene.panels.len() + scene.shapes.len() - lines;
        // A check before each shape lets a faint pair through at the edge.
        assert!(lines <= MAX_LINES + 1 && quads <= MAX_QUADS + 1, "{style}: {lines} lines, {quads} quads");
        // What is beside the player is there.
        assert!(lines_of(&scene).any(|(a, _)| (a[0] - EYE[0]).hypot(a[2] - EYE[2]) < 32.0), "{style}");
    }
}

#[test]
fn an_area_of_unknown_shape_is_dashed() {
    let mut s = State::default();
    s.book.list(vec![Area { dim: D.into(), min: (0, 0), max: (1, 1), chunks: 3 }]);
    s.due(D, (0, 0), 20);
    let scene = drawn(&registry(&[]), &s, EYE);
    assert!(scene.panels.is_empty());
    assert!(has_level(&scene, -64.0) && has_level(&scene, 320.0));
}

#[test]
fn colours_fade_and_dim() {
    assert_eq!(hidden(0xccc0_4040), 0x3390_3030);
    assert_eq!(faded(0xff11_2233, 0.5), 0x8011_2233);
    assert_eq!(Panel::color(0x0011_2233, 1, 1.0), 0x3f11_2233);
    assert_eq!(Panel::color(0x0011_2233, 4, 0.0), 0xc011_2233);
}
