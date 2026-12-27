use super::*;
use crate::kit::{Mods, tests::fixed};
use crate::setting::{Ids, Setting};

const ACCENT: kit::Argb = 0xFFFF_9A4D;

fn gui_and_registry() -> (ClickGui, Registry) {
    (ClickGui::new(), Registry::new(crate::modules::all()))
}

fn frame_at(g: &mut ClickGui, r: &Registry, size: [f32; 2], mouse: [f32; 2], now: u64) -> Vec<Draw> {
    let cx = Ctx { size, mouse, now_ms: now, accent: ACCENT, width: &fixed };
    g.frame(r, &cx)
}

/// A frame 60 ms after the last, the pointer nowhere.
fn frame(g: &mut ClickGui, r: &Registry) -> Vec<Draw> {
    let now = g.last_ms.map_or(0, |l| l + 60);
    frame_at(g, r, [1920.0, 1080.0], [-5.0, -5.0], now)
}

fn centre(rect: Rect) -> [f32; 2] {
    [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0]
}

fn spot(g: &ClickGui, want: &Hit) -> [f32; 2] {
    centre(g.hits.iter().find(|(_, h)| h == want).unwrap_or_else(|| panic!("{want:?} not drawn")).0)
}

fn panel_of(r: &Registry, i: usize) -> usize {
    Category::ALL.iter().position(|&c| c == r.info(i).category).unwrap()
}

/// Unfolds module `i`, scrolls its panel until `want` is drawn, and says where.
fn reveal(g: &mut ClickGui, r: &Registry, i: usize, want: &Hit) -> [f32; 2] {
    g.expanded.insert(i);
    let p = panel_of(r, i);
    for _ in 0..600 {
        frame(g, r);
        if let Some((rect, _)) = g.hits.iter().find(|(_, h)| h == want) {
            return centre(*rect);
        }
        g.panels[p].scroll.at += 24.0;
    }
    panic!("{want:?} never drawn");
}

fn find_setting(r: &Registry, want: impl Fn(&Setting) -> bool) -> (usize, usize) {
    r.infos()
        .find_map(|(i, info)| info.settings.iter().position(|s| s.group.is_empty() && want(s)).map(|j| (i, j)))
        .expect("such a setting")
}

fn texts(d: &[Draw]) -> Vec<(&str, kit::Argb)> {
    d.iter()
        .filter_map(|d| if let Draw::Type { text, color, .. } = d { Some((text.as_str(), *color)) } else { None })
        .collect()
}

#[test]
fn left_click_toggles_right_click_unfolds_and_a_bind_is_taken_from_a_key() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let i = r
        .infos()
        .map(|(i, _)| i)
        .find(|i| g.hits.iter().any(|(_, h)| *h == Hit::Module(*i)) && r.info(*i).settings.len() > 1)
        .unwrap();
    let was = r.state(i).on;
    let at = spot(&g, &Hit::Module(i));
    g.press(&mut r, at, 0);
    assert_ne!(r.state(i).on, was, "left click toggles");
    g.press(&mut r, at, 1);
    assert!(g.expanded.contains(&i), "right click unfolds");
    let bind = reveal(&mut g, &r, i, &Hit::Bind(i));
    g.press(&mut r, bind, 0);
    assert!(g.capturing());
    g.key(&mut r, "key.keyboard.g");
    assert_eq!(r.state(i).bind.key.as_deref(), Some("key.keyboard.g"));
    g.press(&mut r, bind, 0);
    g.key(&mut r, kit::ESCAPE);
    assert_eq!(r.state(i).bind.key, None, "Esc clears the bind, not closes");
    g.press(&mut r, bind, 1);
    assert_eq!(r.state(i).bind.mode, BindMode::Hold, "right click switches hold and toggle");
}

#[test]
fn the_character_of_a_bind_key_is_not_typed_into_the_search() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let i = r
        .infos()
        .map(|(i, _)| i)
        .find(|i| g.hits.iter().any(|(_, h)| *h == Hit::Module(*i)) && r.info(*i).settings.len() > 1)
        .unwrap();
    g.expanded.insert(i);
    let bind = reveal(&mut g, &r, i, &Hit::Bind(i));
    g.press(&mut r, bind, 0);
    g.key(&mut r, "key.keyboard.g");
    // The game sends the key's character after it, and again while the key is held.
    assert_eq!(g.char('g'), USED);
    assert_eq!(g.char('g'), USED);
    assert_eq!(g.search.text, "", "the bind's letter is no search");
    // The next key is a new one: what it types is the search's.
    g.key(&mut r, "key.keyboard.h");
    g.char('h');
    assert_eq!(g.search.text, "h");
}

#[test]
fn the_search_takes_the_systems_shortcuts() {
    let (mut g, mut r) = gui_and_registry();
    let key = |g: &mut ClickGui, r: &mut Registry, k: &str, mods: Mods| {
        kit::set_mods(mods);
        g.key(r, k)
    };
    let command = Mods { sup: true, ..Mods::default() };
    let option = Mods { alt: true, ..Mods::default() };
    "one two".chars().for_each(|c| {
        g.char(c);
    });
    key(&mut g, &mut r, "key.keyboard.backspace", option);
    assert_eq!(g.search.text, "one ", "Option+Backspace erases a word");
    key(&mut g, &mut r, "key.keyboard.a", command);
    key(&mut g, &mut r, "key.keyboard.c", command);
    assert_eq!(kit::take_copied().as_deref(), Some("one "), "Command+C copies the selection");
    g.paste("fly");
    assert_eq!(g.search.text, "fly", "a paste replaces what is selected");
    key(&mut g, &mut r, "key.keyboard.a", command);
    key(&mut g, &mut r, "key.keyboard.x", command);
    assert_eq!((g.search.text.as_str(), kit::take_copied().as_deref()), ("", Some("fly")), "Command+X cuts");
    g.paste("abc def");
    key(&mut g, &mut r, "key.keyboard.backspace", command);
    assert_eq!(g.search.text, "", "Command+Backspace erases up to the start");
    g.paste("abc");
    key(&mut g, &mut r, "key.keyboard.left", Mods::default());
    g.char('X');
    assert_eq!(g.search.text, "abXc", "the caret moves and text goes in at it");
}

#[test]
fn an_enabled_module_has_accent_text_and_the_pointed_one_a_plate() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let i = r
        .infos()
        .map(|(i, _)| i)
        .find(|i| !r.state(*i).on && g.hits.iter().any(|(_, h)| *h == Hit::Module(*i)))
        .unwrap();
    let name = r.info(i).name;
    let row = g.hits.iter().find(|(_, h)| *h == Hit::Module(i)).unwrap().0;
    assert!(texts(&frame(&mut g, &r)).contains(&(name, kit::SOFT)), "off: soft ink");
    r.toggle(i);
    let d = frame(&mut g, &r);
    assert!(texts(&d).contains(&(name, ACCENT)), "on: accent text");
    // Its plate is inside the row, rounded.
    let plate = [row[0] + 4.0, row[1] + 1.0, row[2] - 8.0, row[3] - 2.0];
    let plates = |d: &[Draw]| {
        d.iter()
            .filter_map(|d| if let Draw::Rect { r, color, .. } = d { (*r == plate).then_some(*color) } else { None })
            .collect::<Vec<_>>()
    };
    assert_eq!(plates(&d), [0x08FF_FFFF], "an enabled one has a faint plate of its own");
    // Pointed at, a brighter one rises over it.
    frame_at(&mut g, &r, [1920.0, 1080.0], centre(row), 5000);
    let d = frame_at(&mut g, &r, [1920.0, 1080.0], centre(row), 5400);
    assert_eq!(plates(&d), [0x08FF_FFFF, kit::HOVER]);
}

#[test]
fn a_press_that_moves_less_than_four_pixels_is_a_click() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let at = spot(&g, &Hit::EditHud);
    g.press(&mut r, at, 0);
    g.drag(&mut r, [at[0] + 2.0, at[1] + 1.0]);
    g.release(&mut r);
    assert!(g.editing, "a small move is a click");
    assert!(g.tools[2].is_none());

    g.editing = false;
    g.press(&mut r, at, 0);
    g.drag(&mut r, [at[0] - 120.0, at[1] + 200.0]);
    g.release(&mut r);
    assert!(!g.editing, "no click after a drag");
    assert!(g.tools[2].is_some() && g.moved, "the group was moved");
}

#[test]
fn parts_snap_to_the_screen_and_to_each_other_and_shift_moves_freely() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let head = spot(&g, &Hit::Drag(Part::Panel(1)));
    let panel = g.rect_of(Part::Panel(1)).unwrap();
    // Left edge 14 px from the screen's: pulled to the gap of 10.
    let grab = [head[0] - panel[0], head[1] - panel[1]];
    g.press(&mut r, head, 0);
    g.drag(&mut r, [14.0 + grab[0], 300.0 + grab[1]]);
    assert!(g.guides[0].is_some(), "a guide shows while pulled");
    g.release(&mut r);
    assert!(g.guides == [None; 2], "and goes with the button");
    frame(&mut g, &r);
    assert_eq!(g.rect_of(Part::Panel(1)).unwrap()[0], 10.0);

    // Shift: where it was put.
    g.shift = true;
    let head = spot(&g, &Hit::Drag(Part::Panel(1)));
    g.press(&mut r, head, 0);
    g.drag(&mut r, [head[0] + 4.0, head[1] + 5.0]);
    g.release(&mut r);
    frame(&mut g, &r);
    assert_eq!(g.rect_of(Part::Panel(1)).unwrap()[0], 14.0);
    g.shift = false;

    // Next to another panel: a gap of 10 between them.
    let other = g.rect_of(Part::Panel(2)).unwrap();
    let head = spot(&g, &Hit::Drag(Part::Panel(1)));
    let me = g.rect_of(Part::Panel(1)).unwrap();
    let want_x = other[0] + other[2] + 13.0;
    g.press(&mut r, head, 0);
    g.drag(&mut r, [head[0] + want_x - me[0], head[1] + (other[1] - me[1])]);
    g.release(&mut r);
    frame(&mut g, &r);
    assert_eq!(g.rect_of(Part::Panel(1)).unwrap()[0], other[0] + other[2] + places::GAP);
}

#[test]
fn tools_keep_their_corner_when_the_window_changes() {
    let (mut g, mut r) = gui_and_registry();
    frame_at(&mut g, &r, [1920.0, 1080.0], [-5.0; 2], 0);
    let logo = spot(&g, &Hit::Drag(Part::Logo));
    let rect = g.rect_of(Part::Logo).unwrap();
    g.press(&mut r, logo, 0);
    // Dropped in the lower right corner, 30 px from each edge.
    g.drag(&mut r, [1920.0 - 30.0 - rect[2] + (logo[0] - rect[0]), 1080.0 - 30.0 - rect[3] + (logo[1] - rect[1])]);
    g.release(&mut r);
    frame_at(&mut g, &r, [1920.0, 1080.0], [-5.0; 2], 100);
    let a = g.rect_of(Part::Logo).unwrap();
    frame_at(&mut g, &r, [1280.0, 720.0], [-5.0; 2], 200);
    let b = g.rect_of(Part::Logo).unwrap();
    assert!(
        (1920.0 - (a[0] + a[2]) - (1280.0 - (b[0] + b[2]))).abs() < 1.0,
        "the same distance from the right: {a:?} {b:?}"
    );
    assert!((1080.0 - (a[1] + a[3]) - (720.0 - (b[1] + b[3]))).abs() < 1.0, "and from the bottom");
}

#[test]
fn reset_layout_puts_everything_back() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let before = g.rect_of(Part::Panel(0)).unwrap();
    let head = spot(&g, &Hit::Drag(Part::Panel(0)));
    g.press(&mut r, head, 0);
    g.drag(&mut r, [head[0] + 300.0, head[1] + 90.0]);
    g.release(&mut r);
    frame(&mut g, &r);
    assert_ne!(g.rect_of(Part::Panel(0)).unwrap(), before);
    let at = spot(&g, &Hit::ResetLayout);
    g.press(&mut r, at, 0);
    g.release(&mut r);
    frame(&mut g, &r);
    assert_eq!(g.rect_of(Part::Panel(0)).unwrap(), before);
    assert!(g.panels.iter().all(|p| p.place.is_none()));
}

#[test]
fn places_are_saved_and_the_old_format_is_dropped() {
    let (mut g, mut r) = gui_and_registry();
    frame(&mut g, &r);
    let head = spot(&g, &Hit::Drag(Part::Panel(3)));
    g.press(&mut r, head, 0);
    g.drag(&mut r, [head[0] + 120.0, head[1] + 60.0]);
    g.release(&mut r);
    let fold = spot(&g, &Hit::Fold(2));
    g.press(&mut r, fold, 0);
    frame(&mut g, &r);
    let text = g.save();
    let mut h = ClickGui::new();
    h.load(&text);
    assert_eq!(h.panels[3].place, g.panels[3].place);
    assert!(h.panels[3].place.is_some() && !h.panels[2].open);
    let mut old = ClickGui::new();
    old.load("# mors-gui 1\npanel Combat 8 142 1\n");
    old.load("panel Combat 8 142 1\n");
    assert!(old.panels.iter().all(|p| p.place.is_none() && p.open), "places in the old units are not used");
}

#[test]
fn a_setting_that_differs_resets_to_its_default() {
    let (mut g, mut r) = gui_and_registry();
    let (i, j) = find_setting(&r, |s| matches!(s.kind, Kind::Float { .. }));
    let Kind::Float { min, max, .. } = r.info(i).settings[j].kind else { unreachable!() };
    let default = r.info(i).settings[j].default.clone();
    g.expanded.insert(i);
    let p = panel_of(&r, i);
    let slider = |h: &Hit| matches!(h, Hit::Slider { i: a, j: b, part: 0, .. } if (*a, *b) == (i, j));
    let mut found = None;
    for _ in 0..600 {
        frame(&mut g, &r);
        if let Some((rect, h)) = g.hits.iter().find(|(_, h)| slider(h)) {
            found = Some((*rect, h.clone()));
            break;
        }
        g.panels[p].scroll.at += 24.0;
    }
    let (rect, _) = found.expect("a slider drawn");
    assert!(!g.hits.iter().any(|(_, h)| *h == Hit::Reset(i, j)), "no reset icon at the default");
    g.press(&mut r, [rect[0] + rect[2] - 1.0, rect[1] + 8.0], 0);
    g.drag(&mut r, [rect[0] + rect[2] + 60.0, rect[1] + 8.0]);
    assert_eq!(r.state(i).values[j], Value::Float(max), "dragged past the end: the most");
    assert!(g.release(&mut r).used);
    frame(&mut g, &r);
    let at = spot(&g, &Hit::Reset(i, j));
    g.press(&mut r, at, 0);
    assert_eq!(r.state(i).values[j], default);
    let _ = min;
}

#[test]
fn a_choice_opens_a_dropdown_and_picks() {
    let (mut g, mut r) = gui_and_registry();
    let (i, j) = find_setting(&r, |s| matches!(&s.kind, Kind::Choice(o) if o.len() > 1));
    let now = r.state(i).values[j].clone();
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, j));
    g.press(&mut r, at, 0);
    assert!(matches!(g.popup, Some(Popup::Choice { .. })));
    frame(&mut g, &r);
    let other = if now == Value::Choice(0) { 1 } else { 0 };
    let pick = spot(&g, &Hit::Option { i, j, k: other });
    g.press(&mut r, pick, 0);
    assert_eq!(r.state(i).values[j], Value::Choice(other));
    assert!(g.popup.is_none(), "it closes after a pick");
    // A click elsewhere only closes it.
    g.press(&mut r, at, 0);
    frame(&mut g, &r);
    g.press(&mut r, [1.0, 1.0], 0);
    assert!(g.popup.is_none());
    assert_eq!(r.state(i).values[j], Value::Choice(other));
}

#[test]
fn a_list_opens_a_window_with_search_tabs_and_a_typed_id() {
    let (mut g, mut r) = gui_and_registry();
    let (i, j) =
        find_setting(&r, |s| matches!(s.kind, Kind::List) && matches!(&s.default, Value::List(v) if v.len() > 1));
    let Value::List(default) = r.info(i).settings[j].default.clone() else { unreachable!() };
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, j));
    g.press(&mut r, at, 0);
    assert!(g.window.is_some());
    frame(&mut g, &r);
    // An entry's switch takes it out; again puts it back.
    let entry = Hit::Win(window::Hit::Entry(default[0].clone()));
    let at = spot(&g, &entry);
    g.press(&mut r, at, 0);
    let has = |r: &Registry| matches!(&r.state(i).values[j], Value::List(v) if v.iter().any(|c| window::plain(c) == window::plain(&default[0])));
    assert!(!has(&r));
    frame(&mut g, &r);
    g.press(&mut r, at, 0);
    assert!(has(&r));
    // The Chosen tab shows only what is chosen.
    frame(&mut g, &r);
    let tab = spot(&g, &Hit::Win(window::Hit::Tab(true)));
    g.press(&mut r, tab, 0);
    // A typed id nothing matches can be added.
    for c in "zz_made_up".chars() {
        g.char(c);
    }
    frame(&mut g, &r);
    let typed = spot(&g, &Hit::Win(window::Hit::Typed("zz_made_up".into())));
    g.press(&mut r, typed, 0);
    assert!(matches!(&r.state(i).values[j], Value::List(v) if v.contains(&"zz_made_up".to_owned())));
    // Reset restores the defaults.
    frame(&mut g, &r);
    let reset = spot(&g, &Hit::Win(window::Hit::Reset));
    g.press(&mut r, reset, 0);
    assert_eq!(r.state(i).values[j], Value::List(default));
}

#[test]
fn a_list_of_lines_is_a_field_with_add_and_a_remove_button_per_entry() {
    let (mut g, mut r) = gui_and_registry();
    let i = r.index(crate::modules::spammer::ID).expect("spammer");
    let j = r.info(i).index_of("lines").expect("lines");
    let lines = |r: &Registry| match &r.state(i).values[j] {
        Value::List(v) => v.clone(),
        _ => unreachable!(),
    };
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, j));
    g.press(&mut r, at, 0);
    frame(&mut g, &r);
    // The default line is a row with its own remove button; there is no search or tab.
    spot(&g, &Hit::Win(window::Hit::Remove("Mors on top".into())));
    // A typed line joins the list with the Add button, and the field is empty again.
    for c in "Second line".chars() {
        g.char(c);
    }
    frame(&mut g, &r);
    let add = spot(&g, &Hit::Win(window::Hit::Add));
    g.press(&mut r, add, 0);
    assert_eq!(lines(&r), ["Mors on top", "Second line"]);
    assert!(g.window.as_ref().is_some_and(|w| w.search.text.is_empty()));
    // Enter adds too, as typed (a namespace stays), and the same line is not added twice.
    for _ in 0..2 {
        for c in "minecraft:Third".chars() {
            g.char(c);
        }
        g.key(&mut r, kit::ENTER);
    }
    assert_eq!(lines(&r), ["Mors on top", "Second line", "minecraft:Third"]);
    // A row's button takes just that line out.
    frame(&mut g, &r);
    let gone = spot(&g, &Hit::Win(window::Hit::Remove("Second line".into())));
    g.press(&mut r, gone, 0);
    assert_eq!(lines(&r), ["Mors on top", "minecraft:Third"]);
    // The list in the menu shows the first line and how many follow.
    assert_eq!(rows::list_summary(&lines(&r), true), "Mors on top +1");
}

#[test]
fn the_games_known_blocks_are_offered_in_lists_of_blocks() {
    let (mut g, mut r) = gui_and_registry();
    let (i, j) = find_setting(&r, |s| s.id.contains("block") && matches!(s.kind, Kind::List));
    g.known_blocks = vec!["minecraft:zz_known_block".into()];
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, j));
    g.press(&mut r, at, 0);
    frame(&mut g, &r);
    let entry = spot(&g, &Hit::Win(window::Hit::Entry("minecraft:zz_known_block".into())));
    g.press(&mut r, entry, 0);
    assert!(matches!(&r.state(i).values[j], Value::List(v) if v.iter().any(|s| s == "zz_known_block")));
}

#[test]
fn villager_roller_enchantments_and_items_use_list_pickers() {
    let (mut g, mut r) = gui_and_registry();
    let i = r.index(crate::modules::villager_roller::ID).expect("villager_roller");
    let ej = r.info(i).index_of("enchantments").expect("enchantments list");
    let ij = r.info(i).index_of("items").expect("items list");

    // Enchantments picker lists known enchantments and Clear empties the selection.
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, ej));
    g.press(&mut r, at, 0);
    frame(&mut g, &r);
    let eff = spot(&g, &Hit::Win(window::Hit::Entry("efficiency".into())));
    g.press(&mut r, eff, 0);
    assert!(matches!(&r.state(i).values[ej], Value::List(v) if v.iter().any(|s| s == "efficiency")));
    frame(&mut g, &r);
    let clear = spot(&g, &Hit::Win(window::Hit::Clear));
    g.press(&mut r, clear, 0);
    assert_eq!(r.state(i).values[ej], Value::List(Vec::new()));
    g.key(&mut r, kit::ESCAPE);

    // Trade items picker offers known game items.
    g.known_items = vec!["minecraft:carrot".into(), "minecraft:emerald".into()];
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, ij));
    g.press(&mut r, at, 0);
    frame(&mut g, &r);
    let carrot = spot(&g, &Hit::Win(window::Hit::Entry("minecraft:carrot".into())));
    g.press(&mut r, carrot, 0);
    assert!(matches!(&r.state(i).values[ij], Value::List(v) if v.iter().any(|s| s == "carrot")));
}

#[test]
fn escape_closes_the_top_thing_first_and_then_the_menu() {
    let (mut g, mut r) = gui_and_registry();
    let (i, j) = find_setting(&r, |s| matches!(&s.kind, Kind::Choice(o) if o.len() > 1));
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, j));
    g.press(&mut r, at, 0);
    assert!(g.popup.is_some());
    assert_eq!(g.key(&mut r, kit::ESCAPE), USED);
    assert!(g.popup.is_none(), "the dropdown first");
    g.window = Some(Window::new(i, j));
    assert_eq!(g.key(&mut r, kit::ESCAPE), USED);
    assert!(g.window.is_none(), "then the window");
    g.char('x');
    assert_eq!(g.key(&mut r, kit::ESCAPE), USED);
    assert!(g.search.text.is_empty(), "then the search");
    assert_eq!(g.key(&mut r, kit::ESCAPE), Outcome { used: true, close: true }, "then the menu");
    // A text field being typed takes the first Esc.
    let (ti, tj) = find_setting(&r, |s| matches!(s.kind, Kind::Text { .. }));
    let at = reveal(&mut g, &r, ti, &Hit::Setting(ti, tj));
    g.press(&mut r, at, 0);
    assert!(g.capturing());
    g.key(&mut r, kit::ESCAPE);
    assert!(!g.capturing());
}

#[test]
fn a_text_setting_is_typed_pasted_and_committed() {
    let (mut g, mut r) = gui_and_registry();
    let (i, j) = find_setting(&r, |s| matches!(s.kind, Kind::Text { max } if max >= 8));
    let at = reveal(&mut g, &r, i, &Hit::Setting(i, j));
    g.press(&mut r, at, 0);
    g.char('a');
    g.paste("bc\n");
    g.key(&mut r, kit::ENTER);
    assert_eq!(r.state(i).values[j], Value::Text("abc".into()), "the first typed key replaces the selected old text");
}

#[test]
fn search_matches_settings_and_hides_empty_panels() {
    let (mut g, mut r) = gui_and_registry();
    for c in "zzq".chars() {
        g.char(c);
    }
    frame(&mut g, &r);
    assert!(!g.hits.iter().any(|(_, h)| matches!(h, Hit::Module(_))), "nothing matches zzq");
    assert!(g.rects.iter().all(|(p, ..)| !matches!(p, Part::Panel(_))), "no empty panel is shown");
    assert_eq!(g.key(&mut r, kit::ESCAPE), USED, "Esc clears the search first");
    g.paste("range");
    frame(&mut g, &r);
    let shown = g.hits.iter().filter(|(_, h)| matches!(h, Hit::Module(_))).count();
    assert!(shown > 0, "a setting's name finds its module");
    assert_eq!(g.key(&mut r, "key.keyboard.right.shift"), USED);
    assert!(g.close_asked, "the menu's bind closes it");
}

#[test]
fn a_description_shows_after_a_short_wait_beside_the_panel() {
    let (mut g, r) = gui_and_registry();
    frame(&mut g, &r);
    let i = r
        .infos()
        .map(|(i, _)| i)
        .find(|i| g.hits.iter().any(|(_, h)| *h == Hit::Module(*i)) && !r.info(*i).help.is_empty())
        .unwrap();
    let at = spot(&g, &Hit::Module(i));
    let first_word = r.info(i).help.split_whitespace().next().unwrap().to_owned();
    let has = |d: &[Draw]| texts(d).iter().any(|(t, _)| t.contains(first_word.as_str()) && *t != r.info(i).name);
    assert!(!has(&frame_at(&mut g, &r, [1920.0, 1080.0], at, 1000)), "not at once");
    assert!(has(&frame_at(&mut g, &r, [1920.0, 1080.0], at, 1600)), "after the wait");
    let d = frame_at(&mut g, &r, [1920.0, 1080.0], [-5.0; 2], 1700);
    assert!(!has(&d), "and gone when the pointer leaves");
}

#[test]
fn a_profile_is_picked_from_a_menu() {
    let (mut g, mut r) = gui_and_registry();
    g.profiles = vec!["default".into(), "pvp".into()];
    g.profile = "default".into();
    frame(&mut g, &r);
    let at = spot(&g, &Hit::Profile);
    g.press(&mut r, at, 0);
    g.release(&mut r);
    assert!(matches!(g.popup, Some(Popup::Profiles(_))));
    frame(&mut g, &r);
    let pick = spot(&g, &Hit::Pick(1));
    g.press(&mut r, pick, 0);
    assert_eq!(g.profile_asked.as_deref(), Some("pvp"));
}

#[test]
fn a_panel_fits_about_38_rows_at_1080_lines() {
    let (mut g, r) = gui_and_registry();
    frame(&mut g, &r);
    let rows = |p: usize| {
        let rect = g.rect_of(Part::Panel(p)).unwrap();
        ((rect[3] - HEADER - PAD) / ROW).floor() as usize
    };
    assert!((0..7).any(|p| rows(p) >= 38), "the tallest panel shows {} rows", (0..7).map(rows).max().unwrap());
}

#[test]
fn colours_round_trip() {
    for c in [0xff3b_3bff_u32, 0x40c8_ffff, 0x7f7f_7f80, 0x0000_0000] {
        assert_eq!(rows::rgba(rows::hsv(c)), c);
    }
}

#[test]
fn panels_wrap_to_a_second_row_only_when_the_screen_is_narrow_and_never_overlap() {
    let (mut g, r) = gui_and_registry();
    frame_at(&mut g, &r, [1920.0, 1080.0], [-5.0; 2], 0);
    let ys: Vec<f32> = (0..7).map(|p| g.rect_of(Part::Panel(p)).unwrap()[1]).collect();
    assert!(ys.iter().all(|y| *y == TOP), "one row on a wide screen");
    frame_at(&mut g, &r, [900.0, 700.0], [-5.0; 2], 100);
    let rects: Vec<Rect> = (0..7).map(|p| g.rect_of(Part::Panel(p)).unwrap()).collect();
    assert!(rects.iter().any(|rr| rr[1] > TOP), "wrapped");
    for (a, ra) in rects.iter().enumerate() {
        for rb in &rects[a + 1..] {
            assert!(!places::overlap(*ra, *rb), "{ra:?} and {rb:?} overlap");
        }
        assert!(ra[1] + ra[3] <= 700.0, "{ra:?} runs off the screen");
    }
}

#[test]
fn every_list_of_ids_names_its_kind_and_the_free_ones_are_known() {
    // A list of blocks, items, mobs... offers the game's own catalogue only when it says what it holds: a new
    // list setting must say so, or be a list of free text (names, lines) added here.
    const FREE: &[(&str, &str)] = &[
        ("staff_alert", "names"),
        ("staff_alert", "ranks"),
        ("anti_afk", "lines"),
        ("auto_login", "servers"),
        ("spammer", "lines"),
        ("text_field_protect", "words"),
        ("server_spoof", "channels"),
        ("name_protect", "others"),
        ("better_chat", "filter"),
        ("macros", "macros"),
        ("target_lock", "names"),
    ];
    let r = Registry::new(crate::modules::all());
    for (_, info) in r.infos() {
        for s in info.settings.iter().filter(|s| matches!(s.kind, Kind::List)) {
            let free = FREE.contains(&(info.id, s.id));
            assert_eq!(s.ids.is_none(), free, "{}.{}: say what its ids are, or list it as free text", info.id, s.id);
        }
    }
}

#[test]
fn a_setting_shown_when_another_has_a_value_it_can_have() {
    // A switch shows as on or off, a choice as one of its options: `shown_when("flag", &["true"])` would never
    // show its setting.
    let r = Registry::new(crate::modules::all());
    for (_, info) in r.infos() {
        for s in &info.settings {
            let Some(when) = &s.visible else { continue };
            let Some(k) = info.index_of(when.setting) else {
                panic!("{}.{}: shown when {}, which does not exist", info.id, s.id, when.setting)
            };
            for want in when.any_of {
                let can = match &info.settings[k].kind {
                    Kind::Bool => ["on", "off"].iter().any(|v| v.eq_ignore_ascii_case(want)),
                    Kind::Choice(options) | Kind::Multi(options) => {
                        options.iter().any(|o| o.eq_ignore_ascii_case(want))
                    }
                    _ => true,
                };
                assert!(can, "{}.{}: {} is never {want:?}", info.id, s.id, when.setting);
            }
        }
    }
}

#[test]
fn mobs_sounds_packets_and_modules_are_offered_in_their_lists() {
    let (mut g, mut r) = gui_and_registry();
    g.known_mobs = vec!["minecraft:zz_mob".into()];
    g.known_sounds = vec!["entity.zz.sound".into()];
    for (ids, entry) in [
        (Ids::Mobs, "minecraft:zz_mob"),
        (Ids::Sounds, "entity.zz.sound"),
        (Ids::Packets, "SetTime"),
        (Ids::Modules, "click_gui"),
    ] {
        let (i, j) = find_setting(&r, |s| s.ids == Some(ids));
        g.window = Some(Window::new(i, j));
        // The window searches what is typed, so the entry shows whatever the list's length.
        for c in entry.rsplit(['.', ':']).next().unwrap().chars() {
            g.char(c);
        }
        frame(&mut g, &r);
        let at = spot(&g, &Hit::Win(window::Hit::Entry(entry.into())));
        g.press(&mut r, at, 0);
        assert!(
            matches!(&r.state(i).values[j], Value::List(v) if v.iter().any(|s| window::plain(s) == window::plain(entry))),
            "{ids:?}: {entry}"
        );
        g.window = None;
        g.search = Field::default();
    }
}

/// Parts to lay over each other: panel `front` put `by` from `back`'s top left.
fn lay_over(g: &mut ClickGui, back: usize, front: usize, by: [f32; 2]) {
    let b = g.rect_of(Part::Panel(back)).unwrap();
    let rect = [b[0] + by[0], b[1] + by[1], W, 300.0];
    g.panels[front].place = Some(Place::hung(rect, g.screen));
}

fn solid(g: &ClickGui, part: Part) -> f32 {
    g.anim.get(&Anim::Solid(part)).copied().unwrap_or(0.0)
}

fn settle(g: &mut ClickGui, r: &Registry) {
    for _ in 0..12 {
        frame(g, r);
    }
}

#[test]
fn a_panel_over_another_is_filled_in_and_the_one_grabbed_comes_to_the_front() {
    let (mut g, mut r) = gui_and_registry();
    settle(&mut g, &r);
    assert!((0..7).all(|p| solid(&g, Part::Panel(p)) == 0.0), "side by side, all of them glass");
    lay_over(&mut g, 0, 1, [60.0, 100.0]);
    settle(&mut g, &r);
    assert_eq!(solid(&g, Part::Panel(1)), 1.0, "the one in front is filled in");
    assert_eq!(solid(&g, Part::Panel(0)), 0.0, "the one behind stays glass");
    let back = g.rect_of(Part::Panel(0)).unwrap();

    // Over both, the pointer is the front one's.
    let both = [back[0] + 100.0, back[1] + 100.0 + HEADER / 2.0];
    assert_eq!(g.hit_at(both), Some(Hit::Drag(Part::Panel(1))));
    // Over a row of both, only the front one's module is pointed at.
    let row = [back[0] + 100.0, back[1] + 100.0 + HEADER + ROW * 1.5];
    frame_at(&mut g, &r, [1920.0, 1080.0], row, 5000);
    let (pointed, _) = g.hover.expect("a module is pointed at");
    assert_eq!(panel_of(&r, pointed), 1, "not the one under");

    // Grabbing the back one by its head, where it shows: it comes to the front and is filled in instead.
    let head = [back[0] + 20.0, back[1] + HEADER / 2.0];
    assert_eq!(g.hit_at(head), Some(Hit::Drag(Part::Panel(0))));
    g.press(&mut r, head, 0);
    g.release(&mut r);
    assert_eq!(g.z.last(), Some(&Part::Panel(0)));
    settle(&mut g, &r);
    assert_eq!(solid(&g, Part::Panel(0)), 1.0);
    assert_eq!(solid(&g, Part::Panel(1)), 0.0);
    assert!(
        !matches!(g.hit_at(both), Some(Hit::Drag(Part::Panel(1)))),
        "the point is the front one's now, whose rows lie there"
    );
    assert_eq!(g.part_at(both), Some(Part::Panel(0)));
}

#[test]
fn what_is_pressed_comes_to_the_front_and_the_wheel_scrolls_what_is_on_top() {
    let (mut g, mut r) = gui_and_registry();
    settle(&mut g, &r);
    lay_over(&mut g, 0, 1, [60.0, 100.0]);
    settle(&mut g, &r);
    let back = g.rect_of(Part::Panel(0)).unwrap();
    let both = [back[0] + 100.0, back[1] + 200.0];
    let a = g.panels[0].scroll.at;
    g.scroll(&mut r, both, -3.0);
    assert_eq!(g.panels[0].scroll.at, a, "not the panel under");
    // A row of the back panel, where it shows, is a click on it and brings it to the front.
    let row = [back[0] + 10.0, back[1] + HEADER + ROW * 2.5];
    assert!(matches!(g.hit_at(row), Some(Hit::Module(_))));
    g.press(&mut r, row, 0);
    assert_eq!(g.z.last(), Some(&Part::Panel(0)));
}

#[test]
fn a_list_goes_no_lower_than_a_tool_under_its_head() {
    let (mut g, r) = gui_and_registry();
    settle(&mut g, &r);
    let tall = (0..7).max_by(|&a, &b| {
        let bottom = |p: usize| g.rect_of(Part::Panel(p)).map_or(0.0, |rr| rr[1] + rr[3]);
        bottom(a).total_cmp(&bottom(b))
    });
    let tall = tall.unwrap();
    let panel = g.rect_of(Part::Panel(tall)).unwrap();
    assert!(panel[1] + panel[3] > 1000.0, "it runs to the bottom of the screen");
    let neighbour = g.rect_of(Part::Panel(if tall == 0 { 1 } else { 0 })).unwrap();

    // The search put at the bottom, under that panel.
    let search = g.rect_of(Part::Search).unwrap();
    let at = [panel[0] + 6.0, 1080.0 - 10.0 - search[3], search[2], search[3]];
    g.tools[1] = Some(Place::of(at, g.screen));
    settle(&mut g, &r);
    let cut = g.rect_of(Part::Panel(tall)).unwrap();
    assert!(cut[1] + cut[3] <= at[1] - places::GAP + 0.5, "the list ends above the search: {cut:?} {at:?}");
    assert!(cut[3] >= HEADER + ROW * 3.0, "and is still a list");
    assert!(!places::overlap(cut, g.rect_of(Part::Search).unwrap()));
    let beside = g.rect_of(Part::Panel(if tall == 0 { 1 } else { 0 })).unwrap();
    assert_eq!(beside[3], neighbour[3], "a panel that is not above it is as tall as before");

    // The way it ends is gone with the search.
    g.tools[1] = None;
    settle(&mut g, &r);
    assert_eq!(g.rect_of(Part::Panel(tall)).unwrap()[3], panel[3]);
    assert!(g.reach.is_empty());
}

#[test]
fn the_list_eases_to_a_tool_in_its_way_instead_of_jumping() {
    let (mut g, r) = gui_and_registry();
    settle(&mut g, &r);
    let panel = g.rect_of(Part::Panel(0)).unwrap();
    let search = g.rect_of(Part::Search).unwrap();
    g.tools[1] = Some(Place::of([panel[0], 800.0, search[2], search[3]], g.screen));
    frame(&mut g, &r);
    let first = g.rect_of(Part::Panel(0)).unwrap()[3];
    settle(&mut g, &r);
    let last = g.rect_of(Part::Panel(0)).unwrap()[3];
    assert!(first > last + 20.0 && first < panel[3], "one frame goes part of the way: {first} then {last}");
}

#[test]
fn a_tool_dragged_over_a_panel_is_not_held_back_by_the_panel_it_shortens() {
    let (mut g, mut r) = gui_and_registry();
    settle(&mut g, &r);
    let panel = g.rect_of(Part::Panel(0)).unwrap();
    let search = g.rect_of(Part::Search).unwrap();
    g.tools[1] = Some(Place::of([panel[0] + 4.0, 900.0, search[2], search[3]], g.screen));
    settle(&mut g, &r);
    let grab = spot(&g, &Hit::Drag(Part::Search));
    let start = g.rect_of(Part::Search).unwrap()[1];
    g.press(&mut r, [grab[0], grab[1]], 0);
    let mut y = start;
    for step in 1..=6 {
        // A few pixels at a time, as a slow hand moves: the search follows every one.
        g.drag(&mut r, [grab[0] + 40.0, grab[1] - 3.0 * step as f32]);
        frame(&mut g, &r);
        let now = g.rect_of(Part::Search).unwrap()[1];
        assert!(now < y, "step {step}: {now} is not above {y}");
        y = now;
    }
    g.release(&mut r);
}

#[test]
fn a_menu_size_is_set_when_the_slider_is_let_go() {
    let (mut g, mut r) = gui_and_registry();
    let i = r.index(crate::modules::click_gui::ID).unwrap();
    let j = r.info(i).index_of("size").unwrap();
    assert!(r.info(i).settings[j].on_release);
    let hit = Hit::Slider { i, j, part: 0, x0: 100.0, x1: 300.0 };
    g.slide = Some((hit.clone(), 100.0));
    g.slide_to(&mut r, &hit, 300.0);
    assert_eq!(r.state(i).values[j], Value::Int(100), "the menu keeps its size under the pointer");
    assert_eq!(g.held_value, Some((i, j, Value::Int(150))));
    g.release(&mut r);
    assert_eq!(r.state(i).values[j], Value::Int(150), "and takes the new one when let go");
    assert!(g.held_value.is_none());
}

#[test]
fn a_tool_over_a_panel_is_filled_in_too() {
    let (mut g, mut r) = gui_and_registry();
    settle(&mut g, &r);
    let panel = g.rect_of(Part::Panel(6)).unwrap();
    let search = g.rect_of(Part::Search).unwrap();
    // Over the panel's head: the search stands in the panel's way only under it, so both keep their size.
    g.tools[1] = Some(Place::of([panel[0] + 4.0, panel[1] + 4.0, search[2], search[3]], g.screen));
    settle(&mut g, &r);
    assert_eq!(g.rect_of(Part::Panel(6)).unwrap()[3], panel[3], "the list is as long as it was");
    assert_eq!(solid(&g, Part::Panel(6)), 1.0, "the panel is in front of the tools until one is pressed");
    assert_eq!(solid(&g, Part::Search), 0.0);
    // Pressed where the panel leaves it free, the search comes up and is filled in.
    let free = g.rect_of(Part::Search).unwrap();
    let at = [free[0] + free[2] - 4.0, free[1] + free[3] - 4.0];
    assert_eq!(g.hit_at(at), Some(Hit::Drag(Part::Search)), "{free:?} {panel:?}");
    g.press(&mut r, at, 0);
    g.release(&mut r);
    settle(&mut g, &r);
    assert_eq!(solid(&g, Part::Search), 1.0);
    assert_eq!(solid(&g, Part::Panel(6)), 0.0);
}
