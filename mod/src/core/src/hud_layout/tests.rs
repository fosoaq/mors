use super::*;
use crate::{
    gui::Outcome,
    kit::{self, Argb, tests::ctx},
};
use std::cell::Cell;

const SCREEN: [f32; 2] = [1920.0, 1080.0];

fn only(items: &[(&[Kind], [f32; 2], [f32; 2])]) -> Layout {
    Layout::new(items.iter().map(|(k, a, d)| Element::new(k.to_vec(), *a, *d)).collect())
}

fn at(kind: Kind, x: f32, y: f32) -> Layout {
    only(&[(&[kind], [0.0, 0.0], [x, y])])
}

fn facts() -> Facts {
    Facts {
        modules: vec!["ESP", "Inventory Move", "Sprint"],
        fps: 240,
        ping: Some(40),
        name: "RedFern".into(),
        clock: "15:42".into(),
        ..Facts::default()
    }
}

fn one(e: Element, facts: &Facts) -> Drawn {
    Layout::new(vec![e]).frame(facts, &ctx([0.0; 2])).remove(0)
}

fn texts(draws: &[Draw]) -> Vec<&str> {
    draws.iter().filter_map(|d| if let Draw::Type { text, .. } = d { Some(text.as_str()) } else { None }).collect()
}

fn drawn(layout: &Layout, kind: Kind) -> Drawn {
    let uid = layout.placed.iter().find(|e| e.has(kind)).expect("placed").uid;
    layout.frame(&facts(), &ctx([0.0; 2])).into_iter().find(|d| d.uid == uid).expect("drawn")
}

fn rect(layout: &Layout, kind: Kind) -> Rect {
    drawn(layout, kind).r
}

fn chip(layout: &Layout, kind: Kind) -> Rect {
    drawn(layout, kind).chips.iter().find(|c| c.0 == kind).expect("a chip").1
}

/// A frame of the HUD and the editor over it.
fn show(ed: &mut Editor, layout: &Layout, mode: Mode, mouse: [f32; 2]) -> Vec<Draw> {
    let cx = ctx(mouse);
    ed.look(layout, &layout.frame(&facts(), &cx));
    ed.frame(layout, &cx, mode)
}

fn middle(r: Rect) -> [f32; 2] {
    [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
}

/// The middle of a word the editor wrote.
fn word(draws: &[Draw], what: &str) -> [f32; 2] {
    draws
        .iter()
        .rev()
        .find_map(|d| match d {
            Draw::Type { at, text, .. } if text == what => Some([at[0] + 2.0, at[1] + 8.0]),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {what:?} in {:?}", texts(draws)))
}

/// Press on `from`, move to `to`, let go, with a frame after each as the game has.
fn drag(ed: &mut Editor, layout: &mut Layout, from: [f32; 2], to: [f32; 2], free: bool) {
    show(ed, layout, Mode::Full, from);
    ed.press(layout, from, 0);
    ed.drag(layout, [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0], free);
    show(ed, layout, Mode::Full, from);
    ed.drag(layout, to, free);
    show(ed, layout, Mode::Full, to);
    ed.release(layout);
    show(ed, layout, Mode::Full, to);
}

#[test]
fn places_keep_to_their_edge_when_the_screen_changes() {
    let mut e = Element::new([Kind::Fps], [0.0; 2], [0.0; 2]);
    e.put([1800.0, 1040.0], SCREEN, [60.0, 24.0]);
    assert_eq!((e.ax, e.ay), (1.0, 1.0), "bottom right");
    assert_eq!(e.at([2560.0, 1440.0], [60.0, 24.0]), [2560.0 - 120.0, 1440.0 - 40.0]);
    e.put([930.0, 500.0], SCREEN, [60.0, 24.0]);
    assert_eq!(e.at([3840.0, 1080.0], [60.0, 24.0]), [1890.0, 500.0], "the middle stays the middle");
    // A screen too small for where it stands still shows it.
    let r = rect(&at(Kind::Fps, 5000.0, 5000.0), Kind::Fps);
    assert_eq!([r[0] + r[2], r[1] + r[3]], SCREEN);
}

#[test]
fn saved_and_loaded_with_panels_and_settings() {
    let mut layout = Layout::default();
    let panel = &mut layout.placed[1];
    panel.size = 22;
    panel.set(&LAYOUT, "column");
    panel.set(&COLOR, "rainbow");
    panel.set(&Kind::Ping.choices()[0], "off");
    layout.placed[2].background = false;
    let text = layout.save();
    assert!(text.starts_with("# mors-hud 5\n"), "{text}");
    assert!(
        text.contains("fps,ping,name,server 0 0 10 46 22 on layout=column color=rainbow ping.colors=off\n"),
        "{text}"
    );
    assert_eq!(Layout::load(&text), layout);
    assert_eq!(Layout::load(""), Layout::default());
    assert!(Layout::load(&Layout::new(vec![]).save()).placed.is_empty(), "everything removed stays removed");

    // Each component once; only fields share a panel; what makes no sense is left out.
    let odd = Layout::load(
        "# mors-hud 3\nfps,modules,ping 0 0 8 8 99 off color=plaid junk=1 labels=off\nping 1 1 0 0 16 on\nname NaN 0 0 0\nnothing 0 0 0 0\nmodules 0.4 2 3 4\n",
    );
    // (The vanished & stealth tunnel cards move onto an older file's screen.)
    assert_eq!(odd.placed.len(), 4, "{odd:?}");
    assert_eq!(odd.placed[2].items, [Kind::Vanished]);
    assert_eq!(odd.placed[3].items, [Kind::StealthTunnel]);
    assert_eq!(odd.placed[0].items, [Kind::Fps, Kind::Ping]);
    assert_eq!((odd.placed[0].size, odd.placed[0].background), (32, false));
    assert_eq!(odd.placed[0].options, [("labels".to_owned(), "off".to_owned())]);
    assert_eq!((odd.placed[1].ax, odd.placed[1].ay, odd.placed[1].size), (0.5, 1.0, DEFAULT_SIZE));
}

#[test]
fn old_files_keep_their_places_and_get_the_plates() {
    let first = "# mors-hud 1\nwatermark 0 0 4 4\nmodules 1 0 -4 4\nkeystrokes 0.5 1 -60 -30\n";
    for text in [first, first.split_once('\n').unwrap().1] {
        let layout = Layout::load(text);
        let mut kept = only(&[
            (&[Kind::Watermark], [0.0, 0.0], [8.0, 8.0]),
            (&[Kind::ModuleList], [1.0, 0.0], [-8.0, 8.0]),
            (&[Kind::Keystrokes], [0.5, 1.0], [-120.0, -60.0]),
        ]);
        kept.add(vanished_home());
        kept.add(stealth_tunnel_home());
        assert_eq!(layout, kept);
        assert_eq!(Layout::load(&layout.save()), layout, "moved over once only");
    }
    let second = Layout::load("# mors-hud 2\nfps 0 0 8 8 14 off\nping 0 0 8 40 20 off\n");
    assert_eq!(
        (second.placed[0].size, second.placed[0].background),
        (DEFAULT_SIZE, true),
        "the old default size and plate"
    );
    assert_eq!(second.placed[1].size, 20, "a chosen size stays");
    assert!(Layout::load("# mors-hud 1\n# empty\n").placed.is_empty());
}

#[test]
fn a_panel_holds_its_fields_side_by_side_or_in_a_column() {
    let mut e = Element::new(Kind::INFO, [0.0; 2], [0.0; 2]);
    let row = one(e.clone(), &facts());
    assert_eq!(texts(&row.draws), ["240", "fps", "40", "ms", "RedFern", "Singleplayer"]);
    assert_eq!(row.chips.iter().map(|c| c.0).collect::<Vec<_>>(), Kind::INFO);
    assert_eq!(row.r[3], 30.0);
    assert!(
        row.chips.windows(2).all(|w| w[0].1[0] + w[0].1[2] <= w[1].1[0] + 0.5),
        "one after another: {:?}",
        row.chips
    );
    assert!(
        matches!(row.draws[..3], [Draw::Frost { .. }, Draw::Rect { .. }, Draw::Outline { .. }]),
        "a blurred, tinted plate with its rim first"
    );

    e.set(&LAYOUT, "column");
    let column = one(e.clone(), &facts());
    assert!(column.r[2] < row.r[2] && column.r[3] > row.r[3] * 2.0);
    assert!(column.chips.windows(2).all(|w| w[0].1[1] < w[1].1[1]));

    e.set(&LABELS, "off");
    assert_eq!(texts(&one(e.clone(), &facts()).draws), ["240", "40", "RedFern", "Singleplayer"]);
    // Turned off by its module's setting, it is not there.
    let hidden = Facts { hidden: vec![Kind::Ping], ..facts() };
    assert_eq!(texts(&one(e, &hidden).draws), ["240", "RedFern", "Singleplayer"]);
}

#[test]
fn stealth_tunnel_hud_respects_options_and_preview() {
    // Hidden when inactive and not previewing.
    let e = stealth_tunnel_home();
    assert_eq!(e.ax, 0.0);
    assert_eq!(e.ay, 0.0);
    assert!(e.dy >= MARGIN + 30.0, "must sit below the watermark");
    let hidden = one(e.clone(), &facts());
    assert!(hidden.draws.is_empty());

    // Shows sample card in HUD editor preview.
    let prev = one(e.clone(), &Facts { preview: true, ..facts() });
    let t = texts(&prev.draws);
    assert!(t.iter().any(|s| s.contains("Stealth Tunnel [STRICT]")), "{t:?}");
    assert!(t.iter().any(|s| s.contains("OW)")), "{t:?}");

    // Toggling options off hides those specific fields!
    let mut custom = e;
    for ch in Kind::StealthTunnel.choices() {
        if ch.key == "tunnel.overworld" || ch.key == "tunnel.shulkers" {
            custom.set(ch, "off");
        }
    }
    let filtered = one(custom, &Facts { preview: true, ..facts() });
    let tf = texts(&filtered.draws);
    assert!(!tf.iter().any(|s| s.contains("OW)")), "overworld equiv should be hidden: {tf:?}");
    assert!(!tf.iter().any(|s| s.contains("Shulkers")), "shulkers should be hidden: {tf:?}");
}

#[test]
fn the_ping_has_the_colour_of_how_good_it_is() {
    let color = |ping, e: Element| {
        let d = one(e, &Facts { ping: Some(ping), ..facts() });
        d.draws.iter().find_map(|d| if let Draw::Type { color, .. } = d { Some(*color) } else { None }).unwrap()
    };
    let mut e = Element::new([Kind::Ping], [0.0; 2], [0.0; 2]);
    assert_eq!(
        [color(30, e.clone()), color(120, e.clone()), color(400, e.clone())],
        [0xFF3D_DC84, 0xFFFF_C940, 0xFFFF_5252]
    );
    e.set(&Kind::Ping.choices()[0], "off");
    assert_eq!(color(400, e), 0xFFFF_FFFF);
}

#[test]
fn a_changing_number_does_not_move_what_is_after_it() {
    let uneven = |s: &str, f: kit::Font| {
        s.chars().map(|c| if c == '1' { 3.0 } else { 9.0 }).sum::<f32>() * f32::from(f.size) / 16.0
    };
    let cx = Ctx { width: &uneven, ..ctx([0.0; 2]) };
    let width = |fps| only(&[(&Kind::INFO, [0.0; 2], [0.0; 2])]).frame(&Facts { fps, ..facts() }, &cx)[0].r[2];
    assert_eq!(width(111), width(240));
}

#[test]
fn the_module_list_is_longest_first_and_keeps_to_its_side() {
    let facts = Facts { modules: vec!["iiii", "WW", "Wi"], ..Facts::default() };
    // Widths of their own: more letters aren't always wider.
    let wide = |s: &str, _: kit::Font| s.chars().map(|c| if c == 'W' { 20.0 } else { 3.0 }).sum::<f32>();
    let cx = Ctx { width: &wide, ..ctx([0.0; 2]) };
    for (ax, right) in [(0.0, false), (1.0, true)] {
        let d = only(&[(&[Kind::ModuleList], [ax, 0.0], [0.0, 0.0])]).frame(&facts, &cx).remove(0);
        assert_eq!(texts(&d.draws), ["WW", "Wi", "iiii"]);
        let plates: Vec<&Vec<[f32; 2]>> = d
            .draws
            .iter()
            .filter_map(|d| if let Draw::Shape { points, color: 0x9E11_1112 } = d { Some(points) } else { None })
            .collect();
        assert_eq!(plates.len(), 1, "one plate for all the rows");
        assert_eq!(d.draws.iter().filter(|d| matches!(d, Draw::Frost { .. })).count(), 3);
        assert_eq!(d.r[2..], [58.0, 72.0]);
        // Square against the screen's edges, round away from them.
        let (edge, inner) = if right { (d.r[0] + d.r[2], d.r[0]) } else { (d.r[0], d.r[0] + d.r[2]) };
        assert!(plates[0].contains(&[edge, 0.0]) && plates[0].contains(&[inner, 0.0]), "{:?}", plates[0]);
        assert!(!plates[0].contains(&[inner, 24.0]), "{:?}", plates[0]);
        let bar = d
            .draws
            .iter()
            .find_map(|d| if let Draw::Rect { r, color: kit::AMBER, .. } = d { Some(*r) } else { None })
            .unwrap();
        assert_eq!(bar, [if right { edge - 2.0 } else { edge }, 0.0, 2.0, 24.0]);
    }
}

#[test]
fn names_are_measured_once() {
    let asked = Cell::new(0);
    let width = |s: &str, f: kit::Font| {
        asked.set(asked.get() + 1);
        kit::tests::fixed(s, f)
    };
    let cx = Ctx { width: &width, ..ctx([0.0; 2]) };
    let layout = only(&[(&[Kind::ModuleList], [1.0, 0.0], [0.0, 0.0]), (&[Kind::Keystrokes], [0.0, 0.0], [0.0, 0.0])]);
    let first = layout.frame(&facts(), &cx);
    assert!(asked.get() > 8);
    asked.set(0);
    assert_eq!(layout.frame(&facts(), &cx), first);
    assert_eq!(asked.get(), 1, "only the probe");
    // Another scale measures anew.
    let wider = |s: &str, f: kit::Font| kit::tests::fixed(s, f) * 2.0;
    let cx = Ctx { width: &wider, ..ctx([0.0; 2]) };
    assert!(layout.frame(&facts(), &cx)[0].r[2] > first[0].r[2] * 1.5);
}

#[test]
fn an_element_grows_with_its_text_from_its_corner() {
    let e = Element::new([Kind::Fps], [1.0, 1.0], [-10.0, -10.0]);
    let small = one(e.clone(), &facts()).r;
    let large = one(Element { size: 32, ..e.clone() }, &facts()).r;
    assert!(large[2] > small[2] * 1.8 && large[3] > small[3] * 1.9, "{small:?} {large:?}");
    assert_eq!([large[0] + large[2], large[1] + large[3]], [1910.0, 1070.0]);
    let bare = one(Element { background: false, ..e }, &facts()).draws;
    assert!(bare.iter().all(|d| matches!(d, Draw::Type { .. })), "text alone: {bare:?}");
}

#[test]
fn held_keys_and_mouse_buttons_are_lit_and_clicks_counted() {
    let lit = |keys| {
        let d = one(Element::new([Kind::Keystrokes], [0.0; 2], [0.0; 2]), &Facts { keys, ..Facts::default() });
        let labels: Vec<(String, Argb)> = d
            .draws
            .iter()
            .filter_map(|d| if let Draw::Type { text, color, .. } = d { Some((text.clone(), *color)) } else { None })
            .collect();
        assert_eq!(labels.len(), 7);
        assert_eq!(
            d.draws.iter().filter(|d| matches!(d, Draw::Rect { color: kit::AMBER, .. })).count(),
            keys.iter().filter(|k| **k).count()
        );
        labels.into_iter().filter(|(_, c)| *c == kit::ON_ACCENT).map(|(t, _)| t).collect::<Vec<_>>()
    };
    assert_eq!(lit([true, false, false, false, false, true, false]), ["W", "LMB"]);
    assert_eq!(lit([false, false, false, false, true, false, true]), ["Space", "RMB"]);

    let layout = at(Kind::Cps, 0.0, 0.0);
    let click = |now_ms, down| {
        let mut f = Facts::default();
        f.keys[5] = down;
        let cx = Ctx { now_ms, ..ctx([0.0; 2]) };
        texts(&layout.frame(&f, &cx)[0].draws)[0].to_owned()
    };
    for t in [100, 200, 300] {
        click(t, true);
        click(t + 50, false);
    }
    assert_eq!(click(400, false), "3 | 0");
    assert_eq!(click(2000, false), "0 | 0", "only the last second's");
}

#[test]
fn content_reads_the_facts() {
    let say = |kind, facts: &Facts| {
        texts(&one(Element::new([kind], [0.0; 2], [0.0; 2]), facts).draws)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut f = Facts {
        pos: Some([800.4, 64.0, -16.2]),
        dim: "minecraft:overworld".into(),
        day_time: Some(0),
        biome: "minecraft:dark_forest".into(),
        ..facts()
    };
    assert_eq!(say(Kind::Coords, &f), ["XYZ", "800, 64, −17", "100, −3"]);
    f.dim = "minecraft:the_end".into();
    assert_eq!(say(Kind::Coords, &f), ["XYZ", "800, 64, −17"]);
    f.ping = None;
    assert_eq!(say(Kind::Ping, &f), ["–", "ms"]);
    assert_eq!(say(Kind::WorldTime, &f), ["06:00"]);
    assert_eq!(say(Kind::Biome, &f), ["Dark Forest"]);
    f.potions = vec![("minecraft:fire_resistance".into(), Some(65), 2), ("minecraft:speed".into(), None, 1)];
    assert_eq!(say(Kind::Potions, &f), ["Fire Resistance 2", "1:05", "Speed", "∞"]);
    assert_eq!(content::facing(90.0), "West");
    assert_eq!(content::facing(-170.0), "North");
    f.held = Some(("minecraft:totem_of_undying".into(), None));
    f.stacks = vec![("minecraft:totem_of_undying".into(), 3)];
    assert_eq!(say(Kind::Counter, &f), ["3", "Totem Of Undying"]);

    let mut bag = vec![None; 27];
    (bag[0], bag[26]) = (Some(12), Some(1));
    f.bag = bag;
    let d = one(Element::new([Kind::Inventory], [0.0; 2], [0.0; 2]), &f);
    assert_eq!(
        d.draws
            .iter()
            .filter_map(|d| if let Draw::Item { slot, .. } = d { Some(*slot) } else { None })
            .collect::<Vec<_>>(),
        [9, 35]
    );
    assert_eq!(texts(&d.draws), ["12"], "a count is written for stacks only");

    f.target = Some(Target { name: "RedFern".into(), health: 10.0, face: Some("RedFern".into()) });
    let d = one(Element::new([Kind::Target], [0.0; 2], [0.0; 2]), &f);
    assert!(d.draws.iter().any(|d| matches!(d, Draw::Head { size: 38.0, .. })));
    let bar: Vec<f32> = d
        .draws
        .iter()
        .filter_map(|d| if let Draw::Rect { r, .. } = d { (r[3] == 4.0).then_some(r[2]) } else { None })
        .collect();
    assert_eq!(bar, [128.0, 64.0], "half of its health");
}

#[test]
fn every_component_shows_or_says_nothing() {
    for kind in Kind::ALL {
        assert_eq!(Kind::of(kind.id()), Some(kind));
        for facts in [Facts::default(), facts()] {
            let d = one(Element::new([kind], [0.5, 0.5], [0.0; 2]), &facts);
            assert!(d.r[2] > 20.0 && d.r[3] > 10.0, "{kind:?} can be grabbed: {:?}", d.r);
            if matches!(kind, Kind::Lag | Kind::Target | Kind::Notices | Kind::Music | Kind::LookingAt) {
                assert!(d.draws.is_empty(), "{kind:?} is idle");
            }
        }
    }
}

#[test]
fn dragged_to_the_middle_it_is_held_there_and_freely_with_shift() {
    let mut layout = at(Kind::Watermark, 100.0, 100.0);
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let from = middle(rect(&layout, Kind::Watermark));
    ed.press(&mut layout, from, 0);
    ed.drag(&mut layout, [from[0] + 2.0, from[1]], false);
    assert!(!ed.dirty, "a click that trembles moves nothing");
    let to = [964.0, 400.0];
    ed.drag(&mut layout, to, false);
    assert!(ed.dragging() && ed.dirty);
    assert!((middle(rect(&layout, Kind::Watermark))[0] - 960.0).abs() <= 0.5);
    let guides =
        |d: &[Draw]| d.iter().filter(|d| matches!(d, Draw::Rect { r, .. } if *r == [960.0, 0.0, 1.0, 1080.0])).count();
    let draws = show(&mut ed, &layout, Mode::Full, to);
    assert_eq!(guides(&draws), 1);
    assert!(!texts(&draws).contains(&"Add element"), "the hint makes way");
    // The same pointer again changes nothing: the game asks every frame.
    let was = rect(&layout, Kind::Watermark);
    ed.drag(&mut layout, to, false);
    assert_eq!(rect(&layout, Kind::Watermark), was);
    ed.drag(&mut layout, to, true);
    assert!((middle(rect(&layout, Kind::Watermark))[0] - 964.0).abs() <= 0.5, "Shift: where the pointer is");
    assert_eq!(guides(&show(&mut ed, &layout, Mode::Full, to)), 0);
    ed.drag(&mut layout, [5000.0, 5000.0], false);
    ed.release(&mut layout);
    let r = rect(&layout, Kind::Watermark);
    assert_eq!([r[0] + r[2], r[1] + r[3]], SCREEN, "kept on the screen, in the very corner");
    assert_eq!((layout.placed[0].ax, layout.placed[0].ay), (1.0, 1.0), "kept to the new corner");
}

#[test]
fn a_field_dropped_on_another_joins_it() {
    let mut layout = only(&[
        (&[Kind::Fps], [0.0, 0.0], [300.0, 300.0]),
        (&[Kind::Ping], [0.0, 0.0], [600.0, 500.0]),
        (&[Kind::Keystrokes], [0.0, 0.0], [900.0, 500.0]),
    ]);
    let mut ed = Editor::default();
    let (from, fps) = (middle(rect(&layout, Kind::Ping)), rect(&layout, Kind::Fps));
    show(&mut ed, &layout, Mode::Full, from);
    ed.press(&mut layout, from, 0);
    ed.drag(&mut layout, [fps[0] + fps[2] - 3.0, fps[1] + 15.0], false);
    let draws = show(&mut ed, &layout, Mode::Full, [fps[0] + fps[2] - 3.0, fps[1] + 15.0]);
    assert!(
        draws.iter().any(|d| matches!(d, Draw::Rect { r, color: kit::AMBER, .. } if r[2] == 2.0)),
        "where it will go in"
    );
    ed.release(&mut layout);
    assert_eq!(layout.placed.len(), 2);
    assert_eq!(layout.placed[0].items, [Kind::Fps, Kind::Ping], "after what was left of the pointer");
    // A thing that is no field joins nothing and is joined by nothing.
    let (from, to) = (middle(rect(&layout, Kind::Keystrokes)), middle(rect(&layout, Kind::Fps)));
    drag(&mut ed, &mut layout, from, to, false);
    assert_eq!(layout.placed.len(), 2);
}

#[test]
fn inside_a_panel_fields_change_places_and_are_pulled_out() {
    let mut layout = only(&[(&[Kind::Fps, Kind::Ping, Kind::Name], [0.0, 0.0], [300.0, 300.0])]);
    let mut ed = Editor::default();
    let (name, fps) = (chip(&layout, Kind::Name), chip(&layout, Kind::Fps));
    drag(&mut ed, &mut layout, middle(name), [fps[0] + 2.0, fps[1] + 15.0], false);
    assert_eq!(layout.placed[0].items, [Kind::Name, Kind::Fps, Kind::Ping]);
    assert_eq!(layout.placed.len(), 1);
    let ping = middle(chip(&layout, Kind::Ping));
    drag(&mut ed, &mut layout, ping, [800.0, 600.0], false);
    assert_eq!(layout.placed.len(), 2);
    assert_eq!(layout.placed[0].items, [Kind::Name, Kind::Fps]);
    assert_eq!(layout.placed[1].items, [Kind::Ping]);
    let r = rect(&layout, Kind::Ping);
    assert!((r[0] + r[2] / 2.0 - 800.0).abs() < 12.0 && (r[1] + r[3] / 2.0 - 600.0).abs() < 8.0, "in hand: {r:?}");
}

#[test]
fn a_panel_being_edited_has_dots_inside_to_move_it_by() {
    let mut layout = only(&[(&[Kind::Fps, Kind::Ping], [0.0, 0.0], [300.0, 300.0])]);
    let mut ed = Editor::default();
    let facts = Facts { editing: true, ..facts() };
    let look = |ed: &mut Editor, layout: &Layout| {
        let cx = ctx([0.0; 2]);
        let drawn = layout.frame(&facts, &cx);
        ed.look(layout, &drawn);
        ed.frame(layout, &cx, Mode::Full);
        drawn[0].clone()
    };
    let bare = rect(&Layout::new(layout.placed.clone()), Kind::Fps);
    let was = look(&mut ed, &layout);
    assert_eq!((was.grip, was.r[2]), (16.0, bare[2] + 16.0), "a place for them inside the plate");
    assert!(was.chips.iter().all(|c| c.1[0] >= was.r[0] + was.grip - 0.5), "the fields stand clear of them");
    let from = [was.r[0] + 8.0, was.r[1] + 15.0];
    ed.press(&mut layout, from, 0);
    ed.drag(&mut layout, [from[0] + 100.0, from[1] + 100.0], true);
    look(&mut ed, &layout);
    ed.release(&mut layout);
    let now = look(&mut ed, &layout);
    assert_eq!([now.r[0] - was.r[0], now.r[1] - was.r[1]], [100.0, 100.0]);
    assert_eq!(layout.placed[0].items, [Kind::Fps, Kind::Ping], "unchanged inside");
}

#[test]
fn a_carried_field_follows_the_pointer_and_the_others_glide() {
    let mut layout = only(&[(&[Kind::Fps, Kind::Ping, Kind::Name], [0.0, 0.0], [300.0, 300.0])]);
    let mut ed = Editor::default();
    let facts = Facts { editing: true, ..facts() };
    let look = |ed: &mut Editor, layout: &Layout, now_ms: u64| {
        let cx = Ctx { now_ms, ..ctx([0.0; 2]) };
        let drawn = layout.frame(&facts, &cx);
        ed.look(layout, &drawn);
        drawn[0].clone()
    };
    let at = |d: &Drawn, what: &str| {
        d.draws
            .iter()
            .find_map(|d| if let Draw::Type { at, text, .. } = d { (text == what).then_some(at[0]) } else { None })
            .unwrap()
    };
    let was = look(&mut ed, &layout, 1000);
    let name = was.chips.iter().find(|c| c.0 == Kind::Name).unwrap().1;
    ed.press(&mut layout, middle(name), 0);
    // A frame at a time, as the game has it: one place further each.
    ed.drag(&mut layout, [was.r[0] + 20.0, was.r[1] + 15.0], false);
    look(&mut ed, &layout, 1000);
    ed.drag(&mut layout, [was.r[0] + 20.0, was.r[1] + 15.0], false);
    let first = look(&mut ed, &layout, 1016);
    assert_eq!(layout.placed[0].items, [Kind::Name, Kind::Fps, Kind::Ping]);
    assert!(at(&first, "RedFern") < at(&was, "RedFern") - 40.0, "in hand at once");
    assert!(at(&first, "240") < at(&was, "240") + 30.0, "the others are on their way");
    for now in 1..60 {
        look(&mut ed, &layout, 1016 + now * 16);
    }
    let settled = look(&mut ed, &layout, 3000);
    assert!(at(&settled, "240") > at(&was, "240") + 40.0, "and arrive");
}

#[test]
fn the_logo_stands_without_a_plate_and_the_list_in_the_corner() {
    let layout = Layout::default();
    assert!(!layout.placed[0].background);
    let list = rect(&layout, Kind::ModuleList);
    assert_eq!([list[0] + list[2], list[1]], [SCREEN[0], 0.0]);
    // An older file gave the logo a plate by default.
    let old = Layout::load("# mors-hud 3\nwatermark 0 0 10 10 16 on\nfps 0 0 10 50 16 on\n");
    assert_eq!((old.placed[0].background, old.placed[1].background), (false, true));
    assert!(Layout::load("# mors-hud 4\nwatermark 0 0 10 10 16 on\n").placed[0].background, "asked for since");
    // Added from the menu, the list goes to its corner.
    let mut layout = only(&[(&[Kind::Fps], [0.0, 0.0], [10.0, 10.0])]);
    let mut ed = Editor::default();
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    ed.press(&mut layout, word(&draws, "Add element"), 0);
    ed.release(&mut layout);
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    ed.press(&mut layout, word(&draws, "Module list"), 0);
    ed.release(&mut layout);
    let list = rect(&layout, Kind::ModuleList);
    assert_eq!([list[0] + list[2], list[1]], [SCREEN[0], 0.0]);
}

#[test]
fn a_frame_selects_several_and_they_move_together() {
    let mut layout = only(&[
        (&[Kind::Fps], [0.0, 0.0], [300.0, 300.0]),
        (&[Kind::Clock], [0.0, 0.0], [340.0, 350.0]),
        (&[Kind::Ping], [1.0, 1.0], [-100.0, -300.0]),
    ]);
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let was = [Kind::Fps, Kind::Clock, Kind::Ping].map(|k| rect(&layout, k));
    drag(&mut ed, &mut layout, [280.0, 280.0], [460.0, 390.0], false);
    let grab = middle(was[1]);
    drag(&mut ed, &mut layout, grab, [grab[0] + 100.0, grab[1] + 60.0], true);
    let now = [Kind::Fps, Kind::Clock, Kind::Ping].map(|k| rect(&layout, k));
    for i in 0..2 {
        assert_eq!([now[i][0] - was[i][0], now[i][1] - was[i][1]], [100.0, 60.0], "{i}: {now:?}");
    }
    assert_eq!(now[2], was[2], "not in the frame");
    ed.key(&mut layout, "key.keyboard.left", false);
    ed.key(&mut layout, "key.keyboard.down", true);
    assert_eq!(rect(&layout, Kind::Fps)[0], now[0][0] - 1.0);
    assert_eq!(rect(&layout, Kind::Clock)[1], now[1][1] + 10.0);
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    assert_eq!(ed.key(&mut layout, kit::DELETE, false), Outcome { used: true, close: false });
    assert_eq!(layout.placed.iter().map(|e| e.items[0]).collect::<Vec<_>>(), [Kind::Ping]);
}

#[test]
fn a_right_click_opens_the_settings() {
    let mut layout = only(&[(&[Kind::Fps, Kind::Ping], [0.0, 0.0], [300.0, 300.0])]);
    let mut ed = Editor::default();
    let open = |ed: &mut Editor, layout: &mut Layout| {
        show(ed, layout, Mode::Chat, [0.0; 2]);
        let at = middle(rect(layout, Kind::Fps));
        assert!(ed.press(layout, at, 1).used);
        ed.release(layout);
        show(ed, layout, Mode::Chat, [0.0; 2])
    };
    let draws = open(&mut ed, &mut layout);
    let size = word(&draws, "Text size");
    assert!(ed.press(&mut layout, [size[0] + 60.0, size[1] + 26.0], 0).used);
    ed.drag(&mut layout, [size[0] + 900.0, 0.0], false);
    assert!(ed.release(&mut layout).used);
    assert_eq!(layout.placed[0].size, 32);
    ed.press(&mut layout, word(&draws, "Layout"), 0);
    ed.press(&mut layout, word(&draws, "Text colour"), 0);
    ed.press(&mut layout, word(&draws, "Ping colours"), 0);
    assert_eq!((layout.placed[0].get(&LAYOUT), layout.placed[0].get(&COLOR)), ("column", "accent"));
    assert_eq!(layout.placed[0].options.len(), 3);
    let draws = open(&mut ed, &mut layout);
    ed.press(&mut layout, word(&draws, "Reset"), 0);
    assert_eq!(
        (layout.placed[0].size, layout.placed[0].options.len(), layout.placed[0].dx),
        (DEFAULT_SIZE, 0, MARGIN),
        "back to the info panel's place"
    );
    let draws = open(&mut ed, &mut layout);
    ed.press(&mut layout, word(&draws, "Add a field"), 0);
    let draws = show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    assert!(
        !texts(&draws).iter().any(|t| *t == "Module list" || *t == "FPS"),
        "fields that are not there: {:?}",
        texts(&draws)
    );
    ed.press(&mut layout, word(&draws, "Clock"), 0);
    assert_eq!(layout.placed[0].items, [Kind::Fps, Kind::Ping, Kind::Clock]);
    let draws = open(&mut ed, &mut layout);
    // The cross of the last field.
    let row = word(&draws, "Clock");
    let cross = draws.iter().find_map(|d| match d {
        Draw::Icon { name: "x", at, .. } if (at[1] - row[1]).abs() < 12.0 => Some([at[0] + 4.0, at[1] + 4.0]),
        _ => None,
    });
    ed.press(&mut layout, cross.expect("a cross"), 0);
    assert_eq!(layout.placed[0].items, [Kind::Fps, Kind::Ping]);
    let draws = open(&mut ed, &mut layout);
    ed.press(&mut layout, word(&draws, "Remove"), 0);
    assert!(layout.placed.is_empty() && ed.dirty);
}

#[test]
fn adds_what_is_missing() {
    let mut layout = only(&[(&[Kind::Watermark], [0.0, 0.0], [10.0, 10.0])]);
    let mut ed = Editor::default();
    let add = |ed: &mut Editor, layout: &mut Layout, what: &str| {
        let draws = show(ed, layout, Mode::Full, [0.0; 2]);
        ed.press(layout, word(&draws, "Add element"), 0);
        ed.release(layout);
        let draws = show(ed, layout, Mode::Full, [0.0; 2]);
        for d in &draws {
            if let Draw::Type { at, .. } = d {
                assert!(at[0] >= 0.0 && at[1] >= 0.0, "{d:?}");
            }
        }
        ed.press(layout, word(&draws, what), 0);
        ed.release(layout);
    };
    add(&mut ed, &mut layout, "Info panel");
    assert_eq!(layout.placed[1].items, Kind::INFO);
    add(&mut ed, &mut layout, "Clock");
    add(&mut ed, &mut layout, "Armor");
    assert!(rect(&layout, Kind::Armor)[1] > rect(&layout, Kind::Clock)[1], "the next one doesn't cover it");
    assert_eq!(layout.placed.len(), 4);
    for kind in Kind::ALL {
        if !layout.shows(kind) {
            add(&mut ed, &mut layout, kind.name());
        }
    }
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    ed.press(&mut layout, word(&draws, "Add element"), 0);
    assert!(texts(&show(&mut ed, &layout, Mode::Full, [0.0; 2])).contains(&"Everything is on the screen"));
}

#[test]
fn over_the_chat_only_the_elements_are_taken() {
    let mut layout = only(&[(&[Kind::Fps], [0.0, 0.0], [300.0, 300.0]), (&[Kind::Target], [0.0, 0.0], [600.0, 300.0])]);
    let mut ed = Editor::default();
    let draws = show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    assert!(!texts(&draws).iter().any(|t| *t == "Done" || *t == "Target info"));
    let fps = middle(rect(&layout, Kind::Fps));
    let nothing = Outcome::default();
    let idle = middle(rect(&layout, Kind::Target));
    for (p, button) in [([900.0, 600.0], 0), ([900.0, 600.0], 1), (idle, 0), (idle, 1), (fps, 2)] {
        assert_eq!(ed.press(&mut layout, p, button), nothing, "{p:?} {button}");
        assert_eq!(ed.drag(&mut layout, [p[0] + 50.0, p[1]], false), nothing);
        assert_eq!(ed.release(&mut layout), nothing);
    }
    show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    assert!(ed.press(&mut layout, fps, 0).used);
    assert!(ed.drag(&mut layout, [fps[0] + 50.0, fps[1]], true).used);
    assert!(ed.release(&mut layout).used);
    assert_eq!(rect(&layout, Kind::Fps)[0], 350.0);
    // It is selected now, and the keys are the chat line's all the same.
    for key in ["key.keyboard.left", "key.keyboard.up", kit::DELETE, kit::BACKSPACE, kit::ENTER, "key.keyboard.a"] {
        assert_eq!(ed.key(&mut layout, key, false), nothing, "{key}");
    }
    assert_eq!((layout.placed.len(), rect(&layout, Kind::Fps)[0]), (2, 350.0));
}

#[test]
fn esc_closes_the_menu_first_and_done_says_so() {
    let mut layout = Layout::default();
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let at = middle(rect(&layout, Kind::Watermark));
    ed.press(&mut layout, at, 1);
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    assert_eq!(ed.key(&mut layout, kit::ESCAPE, false), Outcome { used: true, close: false });
    assert_eq!(ed.key(&mut layout, kit::ESCAPE, false), Outcome { used: true, close: true });
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    assert!(ed.press(&mut layout, [900.0, 700.0], 0).used, "on its own everything is the editor's");
    ed.release(&mut layout);
    ed.press(&mut layout, word(&draws, "Done"), 0);
    assert!(ed.done);
    ed.reset();
    assert!(!ed.done && !ed.dragging());
}

#[test]
fn breaking_is_visible_and_editable_when_idle() {
    // In Full editor preview mode, Breaking renders sample content both standalone and in a panel.
    let layout = only(&[(&[Kind::Fps, Kind::Breaking], [0.0, 0.0], [200.0, 200.0])]);
    let cx = ctx([0.0; 2]);
    let live = layout.frame(&Facts { editing: false, preview: false, ..facts() }, &cx);
    assert!(live[0].chips.iter().all(|(k, _)| *k != Kind::Breaking));
    let preview = layout.frame(&Facts { editing: true, preview: true, ..facts() }, &cx);
    assert!(preview[0].chips.iter().any(|(k, _)| *k == Kind::Breaking));
    assert!(texts(&preview[0].draws).contains(&"65%"));

    // Adding Breaking over the open chat keeps it visible, clickable, and removable right away.
    let mut chat_layout = only(&[(&[Kind::Fps], [0.0, 0.0], [300.0, 300.0])]);
    let mut ed = Editor::default();
    let draws = show(&mut ed, &chat_layout, Mode::Chat, [0.0; 2]);
    ed.press(&mut chat_layout, word(&draws, "Add element"), 0);
    ed.release(&mut chat_layout);
    let draws = show(&mut ed, &chat_layout, Mode::Chat, [0.0; 2]);
    ed.press(&mut chat_layout, word(&draws, "Breaking"), 0);
    ed.release(&mut chat_layout);
    assert_eq!(chat_layout.placed.len(), 2);
    let draws = show(&mut ed, &chat_layout, Mode::Chat, [0.0; 2]);
    assert!(texts(&draws).contains(&"Breaking"));
    let at = word(&draws, "Breaking");
    assert!(ed.press(&mut chat_layout, at, 1).used, "right-clicking newly added Breaking opens settings");
    let draws = show(&mut ed, &chat_layout, Mode::Chat, [0.0; 2]);
    assert!(ed.press(&mut chat_layout, word(&draws, "Remove"), 0).used);
    assert_eq!(chat_layout.placed.len(), 1);
}

#[test]
fn every_text_of_the_hud_and_editor_has_its_russian() {
    use crate::modules::stealth_tunnel::Phase;

    // Sample data and international units that stay Latin in Russian.
    const DATA: &[&str] = &[
        "RedFern",
        "play.example.net",
        "HomeBase",
        "Diamond Pickaxe",
        "Stone",
        "Plains",
        "Zombie",
        "Speed",
        "Vanilla",
        "XYZ",
        "FPS",
        "fps",
        "TPS",
        "tps",
        "CPS",
        "cps",
        "Mors",
        "ESP",
    ];
    let has_ascii_word = |t: &str| t.as_bytes().windows(3).any(|w| w.iter().all(u8::is_ascii_alphabetic));

    let full_facts = || Facts {
        version: "0.31.0",
        hidden: Vec::new(),
        modules: vec!["ESP", "Inventory Move", "Sprint"],
        notices: Vec::new(),
        fps: 240,
        ping: Some(42),
        name: "RedFern".into(),
        pos: Some([100.0, 64.0, -200.0]),
        dim: "minecraft:overworld".into(),
        biome: "minecraft:plains".into(),
        weather: Some(0),
        game_mode: "Survival",
        day_time: Some(6000),
        session: 125,
        players: Some(12),
        brand: Some("Vanilla".into()),
        speed: 4.3,
        yaw: 0.0,
        pitch: 12.0,
        clock: "15:42".into(),
        radar: vec![([5.0, 10.0], 0)],
        potions: vec![("minecraft:speed".into(), Some(90), 2)],
        armor: vec![("minecraft:diamond_helmet".into(), Some((0.75, 270)))],
        held: Some(("minecraft:diamond_pickaxe".into(), Some((0.8, 1240)))),
        held_name: None,
        totems: 2,
        stacks: vec![("minecraft:golden_apple".into(), 16)],
        server: None,
        tps: Some(19.8),
        keys: [true, false, false, false, true, false, false],
        target: Some(Target { name: "Zombie".into(), health: 16.0, face: None }),
        looking: Some(("minecraft:stone".into(), 3.2)),
        breaking: Some(("minecraft:stone".into(), 0.5)),
        bag: vec![Some(16); 27],
        lag: Some(4.5),
        music: None,
        editing: true,
        preview: true,
        memory: Some(2 * 1024 * 1024 * 1024),
        vanished: vec![("RedFern".into(), true, Some(65)), ("RedFern".into(), false, None)],
        stealth_tunnel: Some(TunnelHud {
            phase: Phase::Digging.label(),
            tone: 0,
            strict: true,
            target: String::new(),
            dist: Some(120.0),
            in_nether: true,
            locked_y: Some(120),
            segment: (12, 24),
            queued: 24,
            sealed: 48,
            dug: 50,
            tool_dur: Some((1980, 2031)),
            shulkers: 3,
            pause_reason: None,
        }),
    };

    let render = |russian: bool| -> Vec<(String, String)> {
        crate::lang::tests_force::set(Some(russian));
        let mut out = Vec::new();
        let cx = ctx([0.0; 2]);

        // Every HUD kind with full facts + alternate option values.
        for kind in Kind::ALL {
            let mut e = Element::new([kind], [0.0; 2], [20.0, 20.0]);
            let mut f = full_facts();
            for choice in kind.choices() {
                for &(val, _) in choice.values {
                    e.set(choice, val);
                    for d in one(e.clone(), &f).draws {
                        if let Draw::Type { text, .. } = d {
                            out.push((format!("hud/{}/{val}", kind.id()), text));
                        }
                    }
                }
                e.set(choice, choice.values[0].0);
            }
            for d in one(e.clone(), &f).draws {
                if let Draw::Type { text, .. } = d {
                    out.push((format!("hud/{}", kind.id()), text));
                }
            }
            // Also check empty placeholder, alternate weather/gamemode/facing/memory/tunnel states.
            if kind == Kind::Weather {
                for w in [0, 1, 2] {
                    f.weather = Some(w);
                    for d in one(e.clone(), &f).draws {
                        if let Draw::Type { text, .. } = d {
                            out.push((format!("weather/{w}"), text));
                        }
                    }
                }
            } else if kind == Kind::GameMode {
                for gm in ["Survival", "Creative", "Adventure", "Spectator"] {
                    f.game_mode = gm;
                    for d in one(e.clone(), &f).draws {
                        if let Draw::Type { text, .. } = d {
                            out.push((format!("gamemode/{gm}"), text));
                        }
                    }
                }
            } else if kind == Kind::Facing {
                for deg in (0..360).step_by(45) {
                    f.yaw = deg as f32;
                    for d in one(e.clone(), &f).draws {
                        if let Draw::Type { text, .. } = d {
                            out.push((format!("facing/{deg}"), text));
                        }
                    }
                }
            } else if kind == Kind::Memory {
                f.memory = Some(512 * 1024 * 1024);
                for d in one(e.clone(), &f).draws {
                    if let Draw::Type { text, .. } = d {
                        out.push(("memory/mb".into(), text));
                    }
                }
            } else if kind == Kind::Totems {
                for n in [0, 1, 2, 5] {
                    f.totems = n;
                    for d in one(e.clone(), &f).draws {
                        if let Draw::Type { text, .. } = d {
                            out.push((format!("totems/{n}"), text));
                        }
                    }
                }
            } else if kind == Kind::StealthTunnel {
                for phase in [
                    Phase::Idle,
                    Phase::Digging,
                    Phase::Returning,
                    Phase::Sealing,
                    Phase::Collecting,
                    Phase::Repairing,
                    Phase::Shulker,
                    Phase::Paused,
                ] {
                    if let Some(t) = f.stealth_tunnel.as_mut() {
                        t.phase = phase.label();
                        t.strict = phase == Phase::Digging;
                        t.tool_dur = if phase == Phase::Idle { Some((u32::MAX, 0)) } else { Some((100, 200)) };
                        t.in_nether = phase == Phase::Digging;
                        t.dist = if phase == Phase::Paused { None } else { Some(50.0) };
                    }
                    for d in one(e.clone(), &f).draws {
                        if let Draw::Type { text, .. } = d {
                            out.push((format!("tunnel/{}", phase.label()), text));
                        }
                    }
                }
            }

            // Editor settings popup for this element (cycling element-level choices too).
            let mut layout = Layout::new(vec![e]);
            let mut ed = Editor::default();
            let drawn = layout.frame(&full_facts(), &cx);
            ed.look(&layout, &drawn);
            let at = middle(drawn[0].r);
            ed.press(&mut layout, at, 1);
            ed.release(&mut layout);
            for d in ed.frame(&layout, &cx, Mode::Full) {
                if let Draw::Type { text, .. } = d {
                    out.push((format!("editor/settings/{}", kind.id()), text));
                }
            }
        }

        // Panel settings (includes LAYOUT, heading, fields, Add a field, empty placeholder).
        let mut layout = only(&[(&[Kind::Fps, Kind::Ping], [0.0, 0.0], [100.0, 100.0])]);
        let mut ed = Editor::default();
        let drawn = layout.frame(&full_facts(), &cx);
        ed.look(&layout, &drawn);
        ed.press(&mut layout, middle(drawn[0].r), 1);
        ed.release(&mut layout);
        for d in ed.frame(&layout, &cx, Mode::Full) {
            if let Draw::Type { text, .. } = d {
                out.push(("editor/panel".into(), text));
            }
        }

        // Add menu (with missing items, and with everything on screen).
        let mut empty_layout = Layout::new(Vec::new());
        let mut ed = Editor::default();
        let draws = ed.frame(&empty_layout, &cx, Mode::Full);
        let add_pos = word(&draws, &crate::lang::tr("Add element"));
        ed.press(&mut empty_layout, add_pos, 0);
        ed.release(&mut empty_layout);
        for d in ed.frame(&empty_layout, &cx, Mode::Full) {
            if let Draw::Type { text, .. } = d {
                out.push(("editor/add".into(), text));
            }
        }

        let mut full_layout =
            Layout::new(Kind::ALL.into_iter().map(|k| Element::new([k], [0.0; 2], [0.0; 2])).collect());
        let mut ed = Editor::default();
        let draws = ed.frame(&full_layout, &cx, Mode::Full);
        let add_pos = word(&draws, &crate::lang::tr("Add element"));
        ed.press(&mut full_layout, add_pos, 0);
        ed.release(&mut full_layout);
        for d in ed.frame(&full_layout, &cx, Mode::Full) {
            if let Draw::Type { text, .. } = d {
                out.push(("editor/add_full".into(), text));
            }
        }

        // Empty conditional element placeholder in Full mode.
        let layout = only(&[(&[Kind::Target], [0.0; 2], [50.0, 50.0])]);
        let mut ed = Editor::default();
        let drawn = layout.frame(&Facts { editing: true, preview: false, ..Facts::default() }, &cx);
        ed.look(&layout, &drawn);
        for d in ed.frame(&layout, &cx, Mode::Full) {
            if let Draw::Type { text, .. } = d {
                out.push(("editor/empty".into(), text));
            }
        }

        crate::lang::tests_force::set(None);
        out
    };

    let english: std::collections::HashSet<String> = render(false).into_iter().map(|(_, t)| t).collect();
    let mut missing = Vec::new();
    for (where_, t) in render(true) {
        if has_ascii_word(&t) && english.contains(&t) && !DATA.iter().any(|d| t.contains(d)) {
            missing.push(format!("{where_}: {t:?}"));
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "no Russian for:\n{}", missing.join("\n"));

    // Verify key HUD elements actually change to Russian.
    crate::lang::tests_force::set(Some(true));
    let row = one(Element::new(Kind::INFO, [0.0; 2], [0.0; 2]), &facts());
    assert_eq!(texts(&row.draws), ["240", "fps", "40", "мс", "RedFern", "Одиночная игра"]);
    let totems_1 = one(Element::new([Kind::Totems], [0.0; 2], [0.0; 2]), &Facts { totems: 1, ..facts() });
    let totems_2 = one(Element::new([Kind::Totems], [0.0; 2], [0.0; 2]), &Facts { totems: 2, ..facts() });
    let totems_5 = one(Element::new([Kind::Totems], [0.0; 2], [0.0; 2]), &Facts { totems: 5, ..facts() });
    assert_eq!(texts(&totems_1.draws), ["1", "тотем"]);
    assert_eq!(texts(&totems_2.draws), ["2", "тотема"]);
    assert_eq!(texts(&totems_5.draws), ["5", "тотемов"]);
    crate::lang::tests_force::set(None);
}
