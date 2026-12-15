use super::{
    editor::snap,
    *,
};
use crate::{
    gui::Outcome,
    kit::{self, tests::ctx, Argb},
};
use std::cell::Cell;

const SCREEN: [f32; 2] = [1920.0, 1080.0];

fn only(kinds: &[(Kind, [f32; 2], [f32; 2])]) -> Layout {
    Layout::new(kinds.iter().map(|(k, a, d)| Placed::new(*k, *a, *d)).collect())
}

fn one(p: Placed, facts: &Facts) -> Drawn {
    Layout::new(vec![p]).frame(facts, &ctx([0.0; 2])).remove(0)
}

fn texts(draws: &[Draw]) -> Vec<&str> {
    draws.iter().filter_map(|d| if let Draw::Type { text, .. } = d { Some(text.as_str()) } else { None }).collect()
}

/// A frame of the HUD and the editor over it.
fn show(ed: &mut Editor, layout: &Layout, mode: Mode, mouse: [f32; 2]) -> Vec<Draw> {
    let cx = ctx(mouse);
    ed.look(layout, &layout.frame(&facts(), &cx));
    ed.frame(layout, &cx, mode)
}

fn rect(layout: &Layout, kind: Kind) -> Rect {
    let n = layout.placed.iter().position(|p| p.kind == kind).expect("placed");
    layout.frame(&facts(), &ctx([0.0; 2]))[n].1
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
        .unwrap_or_else(|| panic!("no {what:?}"))
}

fn facts() -> Facts {
    Facts { modules: vec!["ESP", "Inventory Move", "Sprint"], fps: 240, clock: "15:42".into(), ..Facts::default() }
}

const MOVED: f32 = 0.01;

#[test]
fn places_keep_to_their_edge_when_the_screen_changes() {
    let mut p = Placed::new(Kind::Fps, [0.0; 2], [0.0; 2]);
    p.put([1800.0, 1040.0], SCREEN, [60.0, 24.0]);
    assert_eq!((p.ax, p.ay), (1.0, 1.0), "bottom right");
    assert_eq!(p.at([2560.0, 1440.0], [60.0, 24.0]), [2560.0 - 120.0, 1440.0 - 40.0]);
    p.put([930.0, 500.0], SCREEN, [60.0, 24.0]);
    assert_eq!(p.at([3840.0, 1080.0], [60.0, 24.0]), [1890.0, 500.0], "the middle stays the middle");
    // A screen too small for where it stands still shows it.
    let layout = only(&[(Kind::Fps, [0.0, 0.0], [5000.0, 5000.0])]);
    let r = rect(&layout, Kind::Fps);
    assert_eq!([r[0] + r[2], r[1] + r[3]], SCREEN);
}

#[test]
fn saved_and_loaded_with_sizes_and_backgrounds() {
    let mut layout = Layout::default();
    layout.placed[0].size = 22;
    layout.placed[0].background = true;
    layout.placed[1].background = false;
    assert_eq!(Layout::load(&layout.save()), layout);
    assert_eq!(Layout::load(""), Layout::default());
    assert!(Layout::load(&Layout::new(vec![]).save()).placed.is_empty(), "everything removed stays removed");
    let odd = Layout::load("# mors-hud 2\nfps 0 0 8 8 99 off\nfps 1 1 0 0 14 on\nping NaN 0 0 0\nnothing 0 0 0 0\nclock 0.4 2 3 4\n");
    assert_eq!(odd.placed.len(), 2, "one of a kind, and only what makes sense: {odd:?}");
    assert_eq!(odd.placed[0].size, 32);
    assert_eq!((odd.placed[1].ax, odd.placed[1].ay, odd.placed[1].size), (0.5, 1.0, DEFAULT_SIZE));
}

#[test]
fn an_old_file_keeps_its_places() {
    let old = "# mors-hud 1\nwatermark 0 0 4 4\nmodules 1 0 -4 4\nkeystrokes 0.5 1 -60 -30\n";
    for text in [old, old.split_once('\n').unwrap().1] {
        let layout = Layout::load(text);
        assert_eq!(layout, only(&[(Kind::Watermark, [0.0, 0.0], [8.0, 8.0]), (Kind::ModuleList, [1.0, 0.0], [-8.0, 8.0]), (Kind::Keystrokes, [0.5, 1.0], [-120.0, -60.0])]));
        assert!(layout.save().starts_with("# mors-hud 2\n"));
        assert_eq!(Layout::load(&layout.save()), layout, "moved over once only");
    }
    assert!(Layout::load("# mors-hud 1\n# empty\n").placed.is_empty());
}

#[test]
fn the_module_list_is_longest_first_and_keeps_to_its_side() {
    let facts = Facts { modules: vec!["iiii", "WW", "Wi"], ..Facts::default() };
    // Widths of their own: more letters aren't always wider.
    let wide = |s: &str, _: kit::Font| s.chars().map(|c| if c == 'W' { 20.0 } else { 3.0 }).sum::<f32>();
    let cx = Ctx { width: &wide, ..ctx([0.0; 2]) };
    for (ax, right) in [(0.0, false), (1.0, true)] {
        let (_, r, draws) = only(&[(Kind::ModuleList, [ax, 0.0], [0.0, 0.0])]).frame(&facts, &cx).remove(0);
        assert_eq!(texts(&draws), ["WW", "Wi", "iiii"]);
        let plates: Vec<Rect> = draws.iter().filter_map(|d| if let Draw::Rect { r, color: 0x800A_0A0C, .. } = d { Some(*r) } else { None }).collect();
        assert_eq!(plates.len(), 3);
        for (n, p) in plates.iter().enumerate() {
            assert_eq!((p[1], p[3]), (n as f32 * 18.0, 18.0), "lines of 18");
            let edge = if right { r[0] + r[2] - (p[0] + p[2]) } else { p[0] - r[0] };
            assert_eq!(edge, 2.0, "up to the bar");
        }
        let bar = draws.iter().find_map(|d| if let Draw::Rect { r, color: kit::AMBER, .. } = d { Some(*r) } else { None }).unwrap();
        assert_eq!(bar, [if right { r[0] + r[2] - 2.0 } else { r[0] }, 0.0, 2.0, 54.0]);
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
    let layout = only(&[(Kind::ModuleList, [1.0, 0.0], [0.0, 0.0]), (Kind::Keystrokes, [0.0, 0.0], [0.0, 0.0])]);
    let first = layout.frame(&facts(), &cx);
    assert!(asked.get() > 8);
    asked.set(0);
    assert_eq!(layout.frame(&facts(), &cx), first);
    assert_eq!(asked.get(), 1, "only the probe");
    // Another scale measures anew.
    let wider = |s: &str, f: kit::Font| kit::tests::fixed(s, f) * 2.0;
    let cx = Ctx { width: &wider, ..ctx([0.0; 2]) };
    assert!(layout.frame(&facts(), &cx)[0].1[2] > first[0].1[2] * 1.5);
}

#[test]
fn each_component_has_its_size_and_background() {
    let p = Placed::new(Kind::Fps, [1.0, 1.0], [-8.0, -8.0]);
    let (_, small, draws) = one(p, &facts());
    assert_eq!(small[3], 24.0);
    assert!(matches!(&draws[..], [Draw::Type { size: 14.0, shadow: true, .. }]), "text alone: {draws:?}");
    let (_, large, draws) = one(Placed { size: 28, background: true, ..p }, &facts());
    assert!(matches!(&draws[..], [Draw::Rect { .. }, Draw::Type { size: 28.0, .. }]), "{draws:?}");
    assert!(large[2] > small[2] * 1.9);
    assert_eq!([large[0] + large[2], large[1] + large[3]], [1912.0, 1072.0], "it grows from its corner");
    let k = one(Placed::new(Kind::Keystrokes, [0.0; 2], [0.0; 2]), &facts()).1;
    let twice = one(Placed { size: 28, ..Placed::new(Kind::Keystrokes, [0.0; 2], [0.0; 2]) }, &facts()).1;
    assert_eq!([twice[2], twice[3]], [k[2] * 2.0, k[3] * 2.0]);
}

#[test]
fn held_keys_and_mouse_buttons_are_lit() {
    let lit = |keys| {
        let (.., draws) = one(Placed::new(Kind::Keystrokes, [0.0; 2], [0.0; 2]), &Facts { keys, ..Facts::default() });
        let labels: Vec<(String, Argb)> = draws.iter().filter_map(|d| if let Draw::Type { text, color, .. } = d { Some((text.clone(), *color)) } else { None }).collect();
        assert_eq!(labels.len(), 7);
        assert_eq!(draws.iter().filter(|d| matches!(d, Draw::Rect { color: kit::AMBER, .. })).count(), keys.iter().filter(|k| **k).count());
        labels.into_iter().filter(|(_, c)| *c == kit::ON_ACCENT).map(|(t, _)| t).collect::<Vec<_>>()
    };
    assert_eq!(lit([true, false, false, false, false, true, false]), ["W", "LMB"]);
    assert_eq!(lit([false, false, false, false, true, false, true]), ["Space", "RMB"]);
    assert!(lit([false; 7]).is_empty());
}

#[test]
fn content_reads_the_facts() {
    let say = |kind, facts: &Facts| one(Placed::new(kind, [0.0; 2], [0.0; 2]), facts).2.iter().filter_map(|d| if let Draw::Type { text, .. } = d { Some(text.clone()) } else { None }).collect::<Vec<_>>();
    let mut f = Facts { pos: Some([800.4, 64.0, -16.2]), dim: "minecraft:overworld".into(), ..facts() };
    assert_eq!(say(Kind::Coords, &f), ["800, 64, −17", "100, −3"]);
    f.dim = "minecraft:the_end".into();
    assert_eq!(say(Kind::Coords, &f), ["800, 64, −17"]);
    assert_eq!(say(Kind::Ping, &f), ["– ms"]);
    f.ping = Some(0);
    assert_eq!(say(Kind::Ping, &f), ["0 ms"], "a connection just made has a number too");
    f.potions = vec![("minecraft:fire_resistance".into(), Some(65), 2), ("minecraft:speed".into(), None, 1)];
    assert_eq!(say(Kind::Potions, &f), ["Fire Resistance 2 1:05", "Speed"]);
    assert_eq!(content::facing(90.0), "West");
    assert_eq!(content::facing(-170.0), "North");

    let mut bag = vec![None; 27];
    (bag[0], bag[26]) = (Some(12), Some(1));
    f.bag = bag;
    let (.., draws) = one(Placed::new(Kind::Inventory, [0.0; 2], [0.0; 2]), &f);
    assert_eq!(draws.iter().filter_map(|d| if let Draw::Item { slot, .. } = d { Some(*slot) } else { None }).collect::<Vec<_>>(), [9, 35]);
    assert_eq!(texts(&draws), ["12"], "a count is written for stacks only");

    f.target = Some(Target { name: "RedFern".into(), health: 10.0, face: Some("RedFern".into()) });
    let (.., draws) = one(Placed::new(Kind::Target, [0.0; 2], [0.0; 2]), &f);
    assert!(draws.iter().any(|d| matches!(d, Draw::Head { size: 36.0, .. })));
    let bar: Vec<f32> = draws.iter().filter_map(|d| if let Draw::Rect { r, .. } = d { (r[3] == 4.0).then_some(r[2]) } else { None }).collect();
    assert_eq!(bar, [120.0, 60.0], "half of its health");
    f.target = Some(Target { name: "zombie".into(), health: 20.0, face: None });
    assert!(!one(Placed::new(Kind::Target, [0.0; 2], [0.0; 2]), &f).2.iter().any(|d| matches!(d, Draw::Head { .. })), "a mob has no face to show");
}

#[test]
fn every_component_shows_or_says_nothing() {
    for kind in Kind::ALL {
        assert_eq!(Kind::of(kind.id()), Some(kind));
        for facts in [Facts::default(), facts()] {
            let (_, r, draws) = one(Placed::new(kind, [0.5, 0.5], [0.0; 2]), &facts);
            assert!(r[2] > 20.0 && r[3] > 10.0, "{kind:?} can be grabbed: {r:?}");
            if matches!(kind, Kind::Lag | Kind::Target | Kind::Notices) {
                assert!(draws.is_empty(), "{kind:?} is idle");
            }
        }
    }
}

#[test]
fn snaps_to_the_screen_and_to_the_others() {
    let at = |raw, others: &[(f32, f32)]| snap(raw, 40.0, 1920.0, others.iter().copied());
    assert_eq!(at(933.0, &[]), Some((940.0, 960.0)), "centred");
    assert_eq!(at(949.0, &[]), Some((940.0, 960.0)), "within 9");
    assert_eq!(at(949.5, &[]), None);
    assert_eq!(at(0.0, &[]), Some((8.0, 8.0)), "the margin, not the very edge");
    assert_eq!(at(1880.0, &[]), Some((1872.0, 1912.0)));
    let other = [(300.0, 100.0)];
    assert_eq!(at(297.0, &other), Some((300.0, 300.0)), "starts");
    assert_eq!(at(362.0, &other), Some((360.0, 400.0)), "ends");
    assert_eq!(at(333.0, &other), Some((330.0, 350.0)), "centres");
    assert_eq!(at(410.0, &other), Some((408.0, 408.0)), "flush after it");
    assert_eq!(at(250.0, &other), Some((252.0, 292.0)), "flush before it");
}

#[test]
fn dragged_with_guides_and_freely_with_shift() {
    let mut layout = Layout::default();
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let r = rect(&layout, Kind::Watermark);
    let from = middle(r);
    ed.press(&mut layout, from, 0);
    ed.drag(&mut layout, [from[0] + 2.0, from[1]], false);
    assert!(!ed.dirty, "a click that trembles moves nothing");
    // Its middle 5 right of the screen's.
    let to = [965.0, 400.0];
    ed.drag(&mut layout, to, false);
    assert!(ed.dragging() && ed.dirty);
    assert!((middle(rect(&layout, Kind::Watermark))[0] - 960.0).abs() <= 0.5);
    let guides = |d: &[Draw]| d.iter().filter(|d| matches!(d, Draw::Rect { r, .. } if *r == [960.0, 0.0, 1.0, 1080.0])).count();
    let draws = show(&mut ed, &layout, Mode::Full, to);
    assert_eq!(guides(&draws), 1);
    assert!(!texts(&draws).contains(&"Add element"), "the hint makes way");
    ed.drag(&mut layout, to, true);
    assert!((middle(rect(&layout, Kind::Watermark))[0] - 965.0).abs() <= 0.5, "Shift: where the pointer is");
    assert_eq!(guides(&show(&mut ed, &layout, Mode::Full, to)), 0);
    // Pushed far past the corner it stays on the screen, at the margin.
    ed.drag(&mut layout, [5000.0, 5000.0], false);
    ed.release();
    let r = rect(&layout, Kind::Watermark);
    assert_eq!([r[0] + r[2], r[1] + r[3]], [1912.0, 1072.0]);
    assert!(!ed.dragging());
    let p = layout.placed[0];
    assert_eq!((p.ax, p.ay), (1.0, 1.0), "kept to the new corner");
}

#[test]
fn a_frame_selects_several_and_they_move_together() {
    let mut layout = only(&[(Kind::Fps, [0.0, 0.0], [300.0, 300.0]), (Kind::Clock, [0.0, 0.0], [340.0, 350.0]), (Kind::Ping, [1.0, 1.0], [-100.0, -300.0])]);
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let was = [Kind::Fps, Kind::Clock, Kind::Ping].map(|k| rect(&layout, k));
    ed.press(&mut layout, [280.0, 280.0], 0);
    ed.drag(&mut layout, [450.0, 360.0], false);
    ed.release();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let grab = middle(was[1]);
    ed.press(&mut layout, grab, 0);
    ed.drag(&mut layout, [grab[0] + 100.0, grab[1] + 60.0], true);
    ed.release();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let now = [Kind::Fps, Kind::Clock, Kind::Ping].map(|k| rect(&layout, k));
    for i in 0..2 {
        assert!((now[i][0] - was[i][0] - 100.0).abs() < MOVED && (now[i][1] - was[i][1] - 60.0).abs() < MOVED, "{i}: {now:?}");
    }
    assert_eq!(now[2], was[2], "not in the frame");
    // The arrows move both, ten with Shift, and stop together at the edge.
    ed.key(&mut layout, "key.keyboard.left", false);
    ed.key(&mut layout, "key.keyboard.down", true);
    assert!((rect(&layout, Kind::Fps)[0] - now[0][0] + 1.0).abs() < MOVED && (rect(&layout, Kind::Clock)[1] - now[1][1] - 10.0).abs() < MOVED);
    for _ in 0..200 {
        ed.key(&mut layout, "key.keyboard.up", true);
    }
    let top = [Kind::Fps, Kind::Clock].map(|k| rect(&layout, k)[1]);
    assert_eq!(top, [0.0, 50.0]);
    assert_eq!(ed.key(&mut layout, kit::DELETE, false), Outcome { used: true, close: false });
    assert_eq!(layout.placed.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Ping]);
}

#[test]
fn a_right_click_opens_the_settings() {
    let mut layout = only(&[(Kind::ModuleList, [1.0, 0.0], [-100.0, 200.0]), (Kind::Fps, [0.0, 0.0], [300.0, 300.0])]);
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    let open = |ed: &mut Editor, layout: &mut Layout, kind| {
        show(ed, layout, Mode::Chat, [0.0; 2]);
        let at = middle(rect(layout, kind));
        assert!(ed.press(layout, at, 1).used);
        ed.release();
        show(ed, layout, Mode::Chat, [0.0; 2])
    };
    let draws = open(&mut ed, &mut layout, Kind::Fps);
    let knob = word(&draws, "Text size");
    // Along the slider, to its end and past it.
    assert!(ed.press(&mut layout, [knob[0] + 50.0, knob[1] + 22.0], 0).used);
    assert!(layout.placed[1].size > DEFAULT_SIZE && ed.dragging());
    show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    ed.drag(&mut layout, [knob[0] + 900.0, 0.0], false);
    assert!(ed.release().used);
    assert_eq!(layout.placed[1].size, 32);
    let [x, y] = word(&draws, "Background");
    ed.press(&mut layout, [x + 205.0, y], 0);
    assert!(layout.placed[1].background);
    ed.press(&mut layout, word(&draws, "Reset"), 0);
    assert_eq!((layout.placed[1].size, layout.placed[1].background, layout.placed[1].dx), (DEFAULT_SIZE, false, 300.0));
    let draws = open(&mut ed, &mut layout, Kind::ModuleList);
    ed.press(&mut layout, word(&draws, "Reset"), 0);
    assert_eq!(layout.placed[0], Layout::default().placed[1], "back where it stands from the start");
    let draws = open(&mut ed, &mut layout, Kind::ModuleList);
    ed.press(&mut layout, word(&draws, "Remove"), 0);
    assert_eq!(layout.placed.len(), 1);
    assert!(ed.dirty);
}

#[test]
fn adds_what_is_missing() {
    let mut layout = Layout::default();
    let mut ed = Editor::default();
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    ed.press(&mut layout, word(&draws, "Add element"), 0);
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    assert!(!texts(&draws).contains(&"Watermark"), "only what isn't there");
    for d in &draws {
        if let Draw::Type { at, .. } = d {
            assert!(at[0] >= 0.0 && at[1] >= 0.0, "{d:?}");
        }
    }
    ed.press(&mut layout, word(&draws, "Clock"), 0);
    assert_eq!(layout.placed.last().map(|p| p.kind), Some(Kind::Clock));
    // The next one doesn't cover it.
    for kind in Kind::ALL {
        let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
        if layout.placed.iter().any(|p| p.kind == kind) {
            continue;
        }
        ed.press(&mut layout, word(&draws, "Add element"), 0);
        let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
        ed.press(&mut layout, word(&draws, kind.name()), 0);
        if kind == Kind::Coords {
            assert!(rect(&layout, Kind::Coords)[1] >= rect(&layout, Kind::Clock)[1] + 24.0);
        }
    }
    assert_eq!(layout.placed.len(), Kind::ALL.len());
    let draws = show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    ed.press(&mut layout, word(&draws, "Add element"), 0);
    assert!(texts(&show(&mut ed, &layout, Mode::Full, [0.0; 2])).contains(&"Everything is on the screen"));
}

#[test]
fn over_the_chat_only_the_components_are_taken() {
    let mut layout = only(&[(Kind::Fps, [0.0, 0.0], [300.0, 300.0]), (Kind::Target, [0.0, 0.0], [600.0, 300.0])]);
    let mut ed = Editor::default();
    let draws = show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    assert!(!texts(&draws).contains(&"Done") && !texts(&draws).contains(&"Target info"));
    assert_eq!(draws.iter().filter(|d| matches!(d, Draw::Rect { r, .. } if r[0] < 800.0)).count(), 0, "the HUD as it is");
    let fps = middle(rect(&layout, Kind::Fps));
    // Pointed at, it has an outline.
    assert_eq!(show(&mut ed, &layout, Mode::Chat, fps).iter().filter(|d| matches!(d, Draw::Rect { r, .. } if r[0] < 800.0)).count(), 4);

    let nothing = Outcome::default();
    let idle = middle(rect(&layout, Kind::Target));
    for (p, button) in [([900.0, 600.0], 0), ([900.0, 600.0], 1), (idle, 0), (idle, 1), (fps, 2)] {
        assert_eq!(ed.press(&mut layout, p, button), nothing, "{p:?} {button}");
        assert_eq!(ed.drag(&mut layout, [p[0] + 50.0, p[1]], false), nothing);
        assert_eq!(ed.release(), nothing);
    }
    assert!(ed.press(&mut layout, fps, 0).used);
    assert!(ed.drag(&mut layout, [fps[0] + 50.0, fps[1]], true).used);
    assert!(ed.release().used);
    assert_eq!(rect(&layout, Kind::Fps)[0], 350.0);
    // It is selected now, and the keys are the chat line's all the same.
    for key in ["key.keyboard.left", "key.keyboard.up", kit::DELETE, kit::BACKSPACE, kit::ENTER, "key.keyboard.a"] {
        assert_eq!(ed.key(&mut layout, key, false), nothing, "{key}");
    }
    assert_eq!((layout.placed.len(), rect(&layout, Kind::Fps)[0]), (2, 350.0));
    // A click beside an open menu closes it and is the chat's.
    show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    assert!(ed.press(&mut layout, [fps[0] + 50.0, fps[1]], 1).used);
    show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    assert_eq!(ed.press(&mut layout, [900.0, 700.0], 0), nothing);
    assert_eq!(ed.key(&mut layout, kit::ESCAPE, false), Outcome { used: false, close: true }, "the menu is gone: Esc is the chat's");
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
    ed.release();
    ed.press(&mut layout, word(&draws, "Done"), 0);
    assert!(ed.done);
    ed.reset();
    assert!(!ed.done && !ed.dragging());
}

#[test]
fn arrows_and_delete_are_the_full_editors_only() {
    let mut layout = Layout::default();
    let mut ed = Editor::default();
    show(&mut ed, &layout, Mode::Chat, [0.0; 2]);
    let at = middle(rect(&layout, Kind::Watermark));
    ed.press(&mut layout, at, 0);
    ed.release();
    let n = layout.placed.len();
    assert_eq!(ed.key(&mut layout, "key.keyboard.right", false), Outcome::default(), "over the chat the keys are the chat line's");
    assert_eq!(ed.key(&mut layout, kit::DELETE, false), Outcome::default());
    assert_eq!(layout.placed.len(), n);
    ed.reset();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let at = middle(rect(&layout, Kind::Watermark));
    ed.press(&mut layout, at, 0);
    ed.release();
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    let before = rect(&layout, Kind::Watermark);
    assert!(ed.key(&mut layout, "key.keyboard.right", true).used);
    show(&mut ed, &layout, Mode::Full, [0.0; 2]);
    assert!((rect(&layout, Kind::Watermark)[0] - before[0] - 10.0).abs() < 0.01, "shift moves by ten");
    assert!(ed.key(&mut layout, kit::DELETE, false).used);
    assert_eq!(layout.placed.len(), n - 1);
}
