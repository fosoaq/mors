//! The Mors launcher's window (see `ui`).

// Windows: a window of its own, no console behind it (programs it runs: `mors_launcher::quiet`).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ui;

use gpui::{
    App, AppContext, Bounds, KeyBinding, SharedString, TitlebarOptions, WindowBounds, WindowOptions, actions, point,
    px, size,
};
use std::borrow::Cow;

actions!(mors, [Quit]);

const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Unbounded-Bold.ttf"),
    include_bytes!("../assets/fonts/Onest-regular.ttf"),
    include_bytes!("../assets/fonts/Onest-medium.ttf"),
    include_bytes!("../assets/fonts/Onest-semibold.ttf"),
];

macro_rules! icons {
    ($($name:literal,)*) => {
        const ICON_NAMES: &[&str] = &[$($name),*];
        const ICONS: &[&[u8]] = &[$(include_bytes!(concat!("../assets/icons/", $name, ".svg"))),*];
    };
}

// Lucide's (ISC, assets/icons/LICENSE-lucide.txt) and a few of the launcher's own.
icons! {
        "arrow-down-up",
        "arrow-up-right",
        "box",
        "check",
        "chevron-down",
        "chevron-left",
        "chevron-right",
        "circle-help",
        "clock",
        "close",
        "compass",
        "copy",
        "database",
        "download",
        "earth",
        "external-link",
        "eye",
        "file",
        "folder-input",
        "folder-open",
        "folder-output",
        "folder",
        "gamepad-2",
        "gear",
        "globe",
        "hammer",
        "hard-drive",
        "heart",
        "history",
        "image",
        "info",
        "keyboard",
        "layers",
        "list-filter",
        "log-out",
        "maximize-2",
        "minimize-2",
        "minus",
        "monitor",
        "more",
        "network",
        "package",
        "palette",
        "pencil",
        "play",
        "plus",
        "puzzle",
        "refresh-cw",
        "refresh",
        "scroll-text",
        "search",
        "server",
        "share-2",
        "shield",
        "shirt",
        "sliders-horizontal",
        "sparkles",
        "square",
        "square-arrow-out-up-right",
        "star",
        "sun",
        "trash-2",
        "undo-2",
        "upload",
        "user-plus",
        "user",
        "x",
        "zoom-in",
        "zoom-out",
}

/// The icons, built into the program.
struct Assets;

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")) else { return Ok(None) };
        let Some(i) = ICON_NAMES.iter().position(|n| *n == name) else { return Ok(None) };
        let bytes = ICONS[i];
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

fn main() {
    if let Some(code) = mors_launcher::rustc_wrapper() {
        std::process::exit(code);
    }
    // The running game asks for a sign-in: no window.
    if let Some(code) = mors_launcher::broker::command() {
        std::process::exit(code);
    }
    // Before anything starts: what the game gets its console from.
    #[cfg(windows)]
    mors_launcher::console::attach();
    // What is out is asked now, while the window is being made: the first check takes the answer.
    mors_launcher::flow::check_early(&mors_launcher::home::Home::locate());
    gpui_platform::application().with_assets(Assets).run(|cx: &mut App| {
        cx.text_system().add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect()).expect("the fonts load");
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None), KeyBinding::new("ctrl-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        cx.on_window_closed(|cx: &mut App, _| cx.quit()).detach();
        // A downloaded launcher goes in as this one closes, so the next start is the new one.
        cx.on_app_quit(|_| {
            // A picture of the window replaces nothing.
            if std::env::var_os("MORS_LAUNCHER_SHOT").is_none() {
                mors_launcher::selfupdate::apply_on_quit(&mors_launcher::home::Home::locate());
            }
            async {}
        })
        .detach();
        // Wide: a 21:9 screenshot shows whole, three to a row. 1480×860 where the screen has room
        // (MORS_LAUNCHER_SIZE="w,h" for pictures of other sizes).
        let screen = cx.primary_display().map(|d| d.visible_bounds().size);
        let (sw, sh) = screen.map_or((1440., 900.), |s| (f32::from(s.width), f32::from(s.height)));
        let (w, h) = std::env::var("MORS_LAUNCHER_SIZE")
            .ok()
            .and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))))
            .unwrap_or(((sw * 0.92).min(1480.).max(960.), (sh * 0.9).min(860.).max(620.)));
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(960.), px(620.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Mors".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(20.), px(20.))),
                    }),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| ui::Launcher::new(window, cx)),
            )
            .expect("the window opens");
        cx.activate(true);
        if let Some(path) = std::env::var_os("MORS_LAUNCHER_SHOT") {
            let delay = std::env::var("MORS_LAUNCHER_SHOT_DELAY").ok().and_then(|d| d.parse().ok()).unwrap_or(4000);
            cx.spawn(async move |cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(delay)).await;
                let any: gpui::AnyWindowHandle = window.into();
                // Images decode in the background: one frame to start them, a moment, then the picture.
                let _ = any.update(cx, |_, window, cx| {
                    window.refresh();
                    let _ = window.draw(cx);
                });
                // MORS_LAUNCHER_CLICKS="x,y;x,y;…" (points): pressed one after another, as a player would,
                // to see what a click does; "key:escape" presses a key, "wheel:x,y,lines" turns the wheel
                // there (up is positive).
                let steps: Vec<String> = std::env::var("MORS_LAUNCHER_CLICKS")
                    .unwrap_or_default()
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                for step in steps {
                    let _ = any.update(cx, |_, window, cx| {
                        let step = step.as_str();
                        if let Some(key) = step.strip_prefix("key:") {
                            if let Ok(ks) = gpui::Keystroke::parse(Box::leak(key.to_owned().into_boxed_str())) {
                                window.dispatch_event(
                                    gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
                                        keystroke: ks,
                                        is_held: false,
                                        prefer_character_input: false,
                                    }),
                                    cx,
                                );
                            }
                        } else if let Some(turn) = step.strip_prefix("wheel:") {
                            let n: Vec<f32> = turn.split(',').map(|v| v.trim().parse().unwrap_or(0.)).collect();
                            if let [x, y, lines] = n[..] {
                                let position = gpui::point(px(x), px(y));
                                let modifiers = gpui::Modifiers::default();
                                window.dispatch_event(
                                    gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                        position,
                                        pressed_button: None,
                                        modifiers,
                                    }),
                                    cx,
                                );
                                let _ = window.draw(cx);
                                window.dispatch_event(
                                    gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                                        position,
                                        delta: gpui::ScrollDelta::Lines(gpui::point(0., lines)),
                                        modifiers,
                                        ..Default::default()
                                    }),
                                    cx,
                                );
                            }
                        } else if let Some(path) = step.strip_prefix("drag:") {
                            // "drag:x,y,x2,y2[,clicks]": pressed at the first point, moved, let go at the second.
                            let n: Vec<f32> = path.split(',').map(|v| v.trim().parse().unwrap_or(0.)).collect();
                            if let [x, y, x2, y2, rest @ ..] = n.as_slice() {
                                let (x, y, x2, y2) = (*x, *y, *x2, *y2);
                                let clicks = rest.first().map_or(1, |c| *c as usize);
                                let modifiers = gpui::Modifiers::default();
                                let (from, to) = (gpui::point(px(x), px(y)), gpui::point(px(x2), px(y2)));
                                window.dispatch_event(
                                    gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                        position: from,
                                        pressed_button: None,
                                        modifiers,
                                    }),
                                    cx,
                                );
                                let _ = window.draw(cx);
                                window.dispatch_event(
                                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                        button: gpui::MouseButton::Left,
                                        position: from,
                                        modifiers,
                                        click_count: clicks,
                                        first_mouse: false,
                                    }),
                                    cx,
                                );
                                for k in 1..=8 {
                                    let at =
                                        gpui::point(px(x + (x2 - x) * k as f32 / 8.), px(y + (y2 - y) * k as f32 / 8.));
                                    window.dispatch_event(
                                        gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                            position: at,
                                            pressed_button: Some(gpui::MouseButton::Left),
                                            modifiers,
                                        }),
                                        cx,
                                    );
                                }
                                window.dispatch_event(
                                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                        button: gpui::MouseButton::Left,
                                        position: to,
                                        modifiers,
                                        click_count: clicks,
                                    }),
                                    cx,
                                );
                            }
                        } else if let Some((x, y)) = step.split_once(',') {
                            let position =
                                gpui::point(px(x.trim().parse().unwrap_or(0.)), px(y.trim().parse().unwrap_or(0.)));
                            let modifiers = gpui::Modifiers::default();
                            window.dispatch_event(
                                gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                    position,
                                    pressed_button: None,
                                    modifiers,
                                }),
                                cx,
                            );
                            let _ = window.draw(cx);
                            window.dispatch_event(
                                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                    button: gpui::MouseButton::Left,
                                    position,
                                    modifiers,
                                    click_count: 1,
                                    first_mouse: false,
                                }),
                                cx,
                            );
                            window.dispatch_event(
                                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                    button: gpui::MouseButton::Left,
                                    position,
                                    modifiers,
                                    click_count: 1,
                                }),
                                cx,
                            );
                        }
                        window.refresh();
                        let _ = window.draw(cx);
                    });
                    cx.background_executor().timer(std::time::Duration::from_millis(900)).await;
                }
                let settle =
                    std::env::var("MORS_LAUNCHER_SHOT_SETTLE").ok().and_then(|d| d.parse().ok()).unwrap_or(1500);
                cx.background_executor().timer(std::time::Duration::from_millis(settle)).await;
                // Pictures that arrived meanwhile start decoding on this frame.
                let _ = any.update(cx, |_, window, cx| {
                    window.refresh();
                    let _ = window.draw(cx);
                });
                cx.background_executor().timer(std::time::Duration::from_millis(1000)).await;
                let _ = any.update(cx, |_, window, cx| {
                    if let Err(e) = ui::shot::capture(window, cx, std::path::Path::new(&path)) {
                        eprintln!("shot: {e}");
                    }
                });
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
        }
    });
}
