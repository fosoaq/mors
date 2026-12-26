//! Mors' own crate: the client's logic, free of game types, with its tests.
//!
//! The game is reached from the mixin helpers (`mixins/`) and support modules, which the launcher
//! compiles into the game's function copies; they call this crate as `mors`.

pub use mors_core as core;

/// The mod's id.
pub const ID: &str = "mors";

/// The client's version; keep it equal to `version` in horizon-mod.toml (and the core's).
pub const VERSION: &str = mors_core::runtime::VERSION;

mod wings_layer;

/// The account id this running game window is bound to (`MORS_ACCOUNT` set by the launcher,
/// falling back to `shared().accounts().current` if started directly).
static ACTIVE_ACCOUNT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static ACTIVE_ACCOUNT_INIT: std::sync::Once = std::sync::Once::new();
/// Cached player display name for this window's title (`Mors · <name>`).
static ACTIVE_NAME: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn init_active_account() {
    ACTIVE_ACCOUNT_INIT.call_once(|| {
        let id = std::env::var(core::share::ACCOUNT_ENV)
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| shared().accounts().ok().and_then(|a| a.current));
        if let Some(id) = id {
            if let Ok(all) = shared().accounts()
                && let Some(acc) = all.list.iter().find(|a| a.id == id)
            {
                *ACTIVE_NAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(acc.name.clone());
            }
            *ACTIVE_ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
        }
    });
}

/// The account id this game window uses (isolated per process so multiple windows never clash).
pub fn active_account() -> Option<String> {
    init_active_account();
    ACTIVE_ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Changes the active account for this game window only.
pub fn set_active_account(id: Option<String>, name: Option<String>) {
    init_active_account();
    *ACTIVE_ACCOUNT.lock().unwrap_or_else(|e| e.into_inner()) = id;
    if name.is_some() {
        *ACTIVE_NAME.lock().unwrap_or_else(|e| e.into_inner()) = name;
    }
}

/// Updates the cached display name shown in this window's title bar.
pub fn set_active_name(name: Option<String>) {
    *ACTIVE_NAME.lock().unwrap_or_else(|e| e.into_inner()) = name;
}

/// The player name of this game window, if known.
pub fn active_name() -> Option<String> {
    init_active_account();
    ACTIVE_NAME.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The proxy bound to this game window's active account.
pub fn active_proxy() -> Result<Option<core::proxy::Proxy>, String> {
    let id = active_account();
    shared().proxy_for_account(id.as_deref())
}

/// The folder shared with the launcher: accounts, proxies, profiles.
pub fn shared() -> &'static core::share::Shared {
    static SHARED: std::sync::OnceLock<core::share::Shared> = std::sync::OnceLock::new();
    SHARED.get_or_init(|| {
        let data = std::env::current_dir().unwrap_or_default().join("horizon-mods").join(".horizon-mod-data").join(ID);
        core::share::Shared::open(&data)
    })
}

/// The chosen font's file name.
pub fn font(r: &core::Registry) -> &'static str {
    use core::modules::title_screen;
    let Some(i) = r.index(title_screen::ID) else { return "inter" };
    let Some(j) = r.info(i).index_of("typeface") else { return "inter" };
    core::kit::font_file(&r.info(i).settings[j].show(&r.state(i).values[j]))
}

/// Whether the game's own text keeps the game's font (Game font says Minecraft).
pub fn game_font_is_minecraft(r: &core::Registry) -> bool {
    use core::modules::title_screen as t;
    !r.panicked() && r.bool(t::ID, "screens") && r.choice(t::ID, "game_font") == "Minecraft"
}

/// What the game's own screens look like: the font's file name (none: the game's own), and whether they have
/// Mors' look at all.
pub fn look() -> (String, bool) {
    core::runtime::with(|rt| {
        let r = &rt.registry;
        let font = if game_font_is_minecraft(r) { String::new() } else { font(r).to_owned() };
        (font, !r.panicked() && r.bool(core::modules::title_screen::ID, "screens"))
    })
}

/// Tracks whether `key.sprint` is already physically held so OS key-repeat events on Windows/Linux
/// do not toggle sprint on/off repeatedly when Toggle Sprint is enabled.
static SPRINT_KEY_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn clear_sprint_key_held() {
    SPRINT_KEY_HELD.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// Skins waiting to become textures: the name, 64 × 64 RGBA pixels.
static UPLOADS: std::sync::Mutex<Vec<(String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// Makes a texture of a skin with the next frame (only a mod's own hook may).
pub fn upload(name: String, rgba: Vec<u8>) {
    UPLOADS.lock().unwrap_or_else(|e| e.into_inner()).push((name, rgba));
}

fn make_textures(host: &mut dyn mod_api::ClientHost) {
    for (name, rgba) in std::mem::take(&mut *UPLOADS.lock().unwrap_or_else(|e| e.into_inner())) {
        let Ok(id) = mod_api::Identifier::parse(&name) else { continue };
        if let Err(e) = host.create_dynamic_texture(&id, 64, 64, &rgba) {
            eprintln!("Mors: a skin's texture was not made: {e:?}");
        }
    }
}

#[derive(Default)]
struct Mod;

/// Mors' icon on the game window and, on Windows, the taskbar; once, with the first frame: at
/// `client_setup` there is no window yet. macOS and Wayland take a window's icon from the app
/// itself, so nothing changes there.
fn window_icon(host: &mut dyn mod_api::ClientHost) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if !DONE.swap(true, Ordering::Relaxed) {
        if !host.set_window_icon(include_bytes!("../assets/mors/textures/window_icon.png")) {
            eprintln!("Mors: the window icon did not go on");
        }
    }
}

/// Empty listeners: the game fires these hooks (whose native twins Mors hooks) only while some
/// mod listens to them.
#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn render_level_stage(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::RenderLevelStageEvent<'_>) {}
    fn entity_outline(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::EntityOutlineEvent<'_>) {}
    // The click GUI: Mors' screen is drawn and clicked through these hooks' native twins.
    fn screen_render_post(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenRenderPostEvent<'_>) {}
    // The main menu's buttons, asked for by a click, done through the title (also with no world).
    fn render_frame_post(&self, host: &mut dyn mod_api::ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        window_icon(host);
        make_textures(host);
        use mod_api::TitleRequest as R;
        use mors_core::title::Choice as C;
        let Some(Some(choice)) = mors_core::runtime::try_with(|rt| rt.modules.title_asked.take()) else { return };
        let request = match choice {
            C::Singleplayer => R::WorldList,
            C::Multiplayer => R::ServerList,
            C::Options => R::Options,
            C::Quit => R::Quit,
            C::Mods => R::Mods,
            C::Modules | C::Hud | C::Profiles | C::Accounts | C::Proxies | C::Menu => return,
        };
        let _ = host.request_title(request);
    }
    // Mors' look for the game's own screens (panorama, buttons, font), a built-in resource pack
    // under the player's own. Discovery runs at startup and at each resource reload.
    fn add_pack_finders(&self, _side: mod_api::HostSide<'_>, event: &mut mod_api::AddPackFindersEvent<'_>) {
        use mod_api::{PackPosition, PackRegistration, PackType};
        if event.packs.pack_type() != PackType::ClientResources {
            return;
        }
        // The first discovery comes before the game's first tick: the settings must be there.
        mors_core::runtime::with(|rt| {
            if rt.profile().is_none() {
                rt.tick(shared(), 0)
            }
        });
        let (font, wanted) = look();
        if !wanted {
            return;
        }
        // No font file: the game keeps its own font.
        let font = (!font.is_empty()).then(|| format!("font_{font}"));
        for name in ["look".to_owned()].into_iter().chain(font) {
            let Ok(location) = mod_api::Identifier::parse(&format!("mors:assets/mors/resourcepacks/{name}")) else {
                continue;
            };
            let mut pack = PackRegistration::new(location, PackType::ClientResources, mod_api::Text::literal("Mors"));
            pack.always_active = true;
            pack.position = PackPosition::Bottom;
            pack.hidden = true;
            if let Err(e) = event.packs.add_pack_finders(pack) {
                eprintln!("Mors: the look for the game's screens did not go on: {e}");
            }
        }
    }
    // The main menu: the game's own title drawing is skipped, Mors' is drawn after it.
    fn screen_render_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenRenderPreEvent<'_>,
    ) -> mod_api::Flow {
        let ours = event.screen.id == "title"
            && mors_core::runtime::try_with(|rt| {
                rt.registry.is_on(mors_core::modules::title_screen::ID) && !rt.registry.panicked()
            }) == Some(true);
        if ours { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn screen_mouse_button_pressed_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_button_released_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_dragged_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
    ) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_scrolled_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_key_pressed_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_char_typed_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn key_mapping_pre(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::KeyMappingPreEvent,
    ) -> mod_api::Flow {
        use std::sync::atomic::Ordering;
        if event.mapping == "key.sprint" {
            if !event.pressed {
                SPRINT_KEY_HELD.store(false, Ordering::Relaxed);
            } else if SPRINT_KEY_HELD.swap(true, Ordering::Relaxed) && host.input_options().toggle_sprint {
                return mod_api::Flow::Cancel;
            }
        }
        mod_api::Flow::Continue
    }
    fn menu_background(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::MenuBackgroundEvent<'_>) {}
    // No Pose's sneak height: the client's own player's size is asked through its native twin.
    fn entity_size(&self, _host: &dyn mod_api::Host, _event: &mut mod_api::EntitySizeEvent<'_>) {}

    // No Render: the game's own hooks, answered from the client's settings.
    fn hurt_camera(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::HurtCameraEvent) -> mod_api::Flow {
        if hides("hurt_cam") { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn extract_block_screen_effect(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ExtractBlockScreenEffectEvent,
    ) -> mod_api::Flow {
        let what = match event.effect {
            mod_api::BlockScreenEffect::Fire => "fire",
            mod_api::BlockScreenEffect::Block => "in_wall",
            mod_api::BlockScreenEffect::Water => "water",
            #[allow(unreachable_patterns)]
            _ => return mod_api::Flow::Continue,
        };
        if hides(what) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn customize_boss_event_progress(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::CustomizeBossEventProgressEvent<'_>,
    ) -> mod_api::Flow {
        if hides("boss_bar") {
            return mod_api::Flow::Cancel;
        }
        // Boss Stack: same titles drawn once, the bars closer.
        use mors_core::modules::boss_stack as bs;
        let key = format!("{:?}", event.bar.name);
        let answer = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            if !r.is_on(bs::ID) || r.panicked() {
                rt.modules.boss_stack.finish();
                return None;
            }
            let (stack, spacing) = (r.bool(bs::ID, "stack"), r.int(bs::ID, "spacing") as i32);
            Some(rt.modules.boss_stack.bar(event.bar.uuid, key, [event.x, event.y], stack, spacing))
        })
        .flatten();
        match answer {
            Some(a) => {
                event.increment = a.increment;
                if a.cancel { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
            }
            None => mod_api::Flow::Continue,
        }
    }
    fn render_fog(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderFogEvent<'_>) {
        let f = &mut event.fog;
        let fog = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            let zooming = r.is_on(mors_core::modules::zoom::ID);
            mors_core::modules::fog::apply(r, zooming, f.color, f.render_distance_start, f.render_distance_end)
        });
        if let Some(Some((color, start, end))) = fog {
            (f.color, f.render_distance_start, f.render_distance_end) = (color, start, end);
            // The open air's fog (0..1024 here) is what the terrain shows: it takes the same
            // shape; water's, lava's and blindness's, nearer than that, stay.
            if f.environmental_end > end {
                (f.environmental_start, f.environmental_end) = (start, end);
            }
        }
        if hides("fog") {
            let far = 1.0e6;
            event.fog.environmental_start = far;
            event.fog.environmental_end = far;
            event.fog.render_distance_start = far;
            event.fog.render_distance_end = far;
        }
    }
    fn sky_environment(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::SkyEnvironmentEvent) {
        use mors_core::modules::ambience as am;
        let (on, time, at, weather) = mors_core::runtime::with(|rt| {
            let r = &rt.registry;
            (r.is_on(am::ID), r.bool(am::ID, "time"), r.int(am::ID, "time_of_day"), r.choice(am::ID, "weather"))
        });
        if on && time {
            event.day_time = event.day_time - event.day_time.rem_euclid(24000) + at;
        }
        match (on, weather) {
            (true, "clear") => (event.rain, event.thunder) = (0.0, 0.0),
            (true, "rain") => (event.rain, event.thunder) = (1.0, 0.0),
            (true, "thunder") => (event.rain, event.thunder) = (1.0, 1.0),
            _ => {}
        }
        if hides("weather") {
            event.rain = 0.0;
            event.thunder = 0.0;
        }
    }
    // Timer: the client's tick length.
    fn tick_target_millis(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::TickTargetMillisEvent) {
        use mors_core::modules::timer;
        let speed =
            mors_core::runtime::with(|rt| rt.registry.is_on(timer::ID).then(|| rt.registry.float(timer::ID, "speed")));
        if let Some(s) = speed.filter(|s| *s > 0.0) {
            event.millis /= s as f32;
        }
    }
    fn camera_shake(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::CameraShakeEvent<'_>) {
        if hides("shake") {
            *event.shake = mod_api::Shake { pitch: 0.0, yaw: 0.0, roll: 0.0, offset: [0.0; 3] };
        }
    }
    // Better Tab: the column for the ping is as wide as "999ms" (it was the icon's 13 pixels, which
    // cut the number off), when the module is on.
    fn tab_list_latency_width(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::TabListLatencyWidthEvent) {
        use mors_core::modules::better_tab as bt;
        if mors_core::runtime::with(|rt| rt.registry.is_on(bt::ID) && rt.registry.bool(bt::ID, "ping")) {
            event.width = event.width.max(36);
        }
    }
    // Better Tab: the ping as a number.
    fn tab_list_latency_draw(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::TabListLatencyDrawEvent<'_>,
    ) -> mod_api::Flow {
        use mors_core::modules::better_tab as bt;
        let on = mors_core::runtime::with(|rt| rt.registry.is_on(bt::ID) && rt.registry.bool(bt::ID, "ping"));
        if !on {
            return mod_api::Flow::Continue;
        }
        // Prefer the server's live value, then our last positive ping for this player, then our
        // own measured round trip until the server fills it in.
        let ms = mors_core::runtime::with(|rt| {
            rt.modules.tab_pings.resolve(event.player_uuid, event.latency_ms, rt.modules.own_ping)
        });
        let (text, color) = bt::ping(ms);
        let width = event.draw.text_width(&text);
        event.draw.text(&text, bt::place(event.bounds, width), color, false);
        mod_api::Flow::Cancel
    }
    // Sound Blocker: the named sounds never play.
    fn play_sound(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        use mors_core::modules::hit_sound as hs;
        use mors_core::modules::sound_blocker as sb;
        let muted = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            !r.panicked()
                && ((r.is_on(sb::ID) && sb::muted(r.list(sb::ID, "sounds"), &event.original.identifier))
                    || (r.is_on(hs::ID) && r.bool(hs::ID, "mute") && hs::vanilla_hit(&event.original.identifier)))
        });
        if muted == Some(true) {
            *event.sound = None;
        }
    }
    // Mors' own shaders (assets/mors/shaders/pipeline/): Jump Circles' ring, Target ESP's light,
    // Claim ESP's grid.
    // Optional: a GPU that refuses one only loses that look, never the game.
    fn register_render_pipelines(
        &self,
        _context: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterRenderPipelinesEvent<'_>,
    ) {
        use mors_core::scene::Look;
        for look in Look::ALL {
            let Ok(id) = mod_api::Identifier::parse(look.id()) else { continue };
            let blend =
                if look.additive() { mod_api::PipelineBlend::Additive } else { mod_api::PipelineBlend::Translucent };
            event
                .pipelines
                .push(mod_api::RenderPipeline::new(id.clone(), id, blend, mod_api::WorldDepth::Tested).optional());
        }
        use mors_core::scene::Panel;
        let Ok(shader) = mod_api::Identifier::parse(Panel::PIPELINE) else { return };
        for (name, depth) in [
            (Panel::PIPELINE, mod_api::WorldDepth::Tested),
            (Panel::THROUGH_PIPELINE, mod_api::WorldDepth::ThroughWalls),
        ] {
            let Ok(id) = mod_api::Identifier::parse(name) else { continue };
            let blend = mod_api::PipelineBlend::Translucent;
            event.pipelines.push(mod_api::RenderPipeline::new(id, shader.clone(), blend, depth).optional());
        }
    }
    // Wings: an entity layer on every player (it draws only for those Wings is on for).
    fn register_entity_layers(
        &self,
        _context: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterEntityLayersEvent<'_>,
    ) {
        let layer = std::sync::Arc::new(wings_layer::WingsLayer);
        for model in [mod_api::PlayerModel::Wide, mod_api::PlayerModel::Slim] {
            if let Err(e) = event.layers.add(mod_api::LayerTarget::Player(model), layer.clone()) {
                eprintln!("Mors: wings layer: {e}");
            }
        }
    }
    // No FOV: the speed and item widening held at one value.
    fn compute_fov_modifier(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::ComputeFovModifierEvent<'_>) {
        use mors_core::modules::no_fov;
        if let Some(Some(m)) = mors_core::runtime::try_with(|rt| {
            (rt.registry.is_on(no_fov::ID) && !rt.registry.panicked())
                .then(|| rt.registry.float(no_fov::ID, "modifier") as f32)
        }) {
            event.modifier = m;
        }
    }
    // Speed Mine: the dig speed.
    fn player_break_speed(
        &self,
        _host: mod_api::HostSide,
        event: &mut mod_api::PlayerBreakSpeedEvent,
    ) -> mod_api::Flow {
        use mors_core::modules::speed_mine as sm;
        let speed = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            (r.is_on(sm::ID) && !r.panicked()).then(|| {
                sm::speed(
                    event.new_speed,
                    r.float(sm::ID, "modifier") as f32,
                    rt.modules.dig_body,
                    r.bool(sm::ID, "water"),
                    r.bool(sm::ID, "air"),
                )
            })
        });
        if let Some(Some(s)) = speed {
            event.new_speed = s;
        }
        mod_api::Flow::Continue
    }
    // Middle Click: the raw middle button over the world (the game's pick key does nothing at air).
    fn mouse_button_pre(
        &self,
        _host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::MouseButtonPreEvent,
    ) -> mod_api::Flow {
        if event.button == 2 && event.pressed {
            mors_core::runtime::try_with(|rt| rt.modules.middle_pressed = true);
        }
        mod_api::Flow::Continue
    }
    // Crosshair, and No Render's HUD layers.
    fn gui_layer_pre(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::GuiLayerPreEvent<'_>,
    ) -> mod_api::Flow {
        use mors_core::modules::{crosshair as ch, no_render};
        if event.layer == "minecraft:crosshair" {
            let style = mors_core::runtime::try_with(|rt| {
                let r = &rt.registry;
                (r.is_on(ch::ID) && !r.panicked() && !r.is_on(mors_core::modules::hide::ID)).then(|| {
                    (
                        r.choice(ch::ID, "style"),
                        r.float(ch::ID, "length") as f32,
                        r.float(ch::ID, "gap") as f32,
                        r.float(ch::ID, "thickness") as f32,
                        r.color(ch::ID, "color"),
                        r.bool(ch::ID, "outline").then(|| r.color(ch::ID, "outline_color")),
                    )
                })
            });
            let Some(Some((style, length, gap, thickness, color, outline))) = style else {
                return mod_api::Flow::Continue;
            };
            let [w, h] = event.draw.size();
            let centre = [(w / 2.0).floor() + 0.5, (h / 2.0).floor() + 0.5];
            let rects = ch::rects(style, centre, length, gap, thickness);
            if let Some(o) = outline {
                for [x, y, rw, rh] in &rects {
                    event.draw.fill([x - 0.5, y - 0.5, rw + 1.0, rh + 1.0], ch::argb(o));
                }
            }
            for r in rects {
                event.draw.fill(r, ch::argb(color));
            }
            return mod_api::Flow::Cancel;
        }
        match no_render::layer_setting(event.layer) {
            Some(what) if hides(what) => mod_api::Flow::Cancel,
            _ => mod_api::Flow::Continue,
        }
    }
    // Item Chams: what players hold or wear, in a colour.
    fn render_worn_equipment(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::RenderWornEquipmentEvent<'_>,
    ) {
        use mod_api::EquipmentRenderSlot as S;
        use mors_core::modules::item_chams as ic;
        let id = i64::from(event.entity.id);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let Some(Some((held, worn, rgb))) = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            (r.is_on(ic::ID) && !r.panicked() && ic::wants(r, id, mors_core::live::me())).then(|| {
                let (held, worn) = ic::targets(r);
                (held, worn, ic::colour(r, now))
            })
        }) else {
            return;
        };
        if held {
            event.equipment.tint(S::MainHand, rgb);
            event.equipment.tint(S::OffHand, rgb);
        }
        if worn {
            for slot in [S::Head, S::Chest, S::Legs, S::Feet, S::Elytra] {
                event.equipment.tint(slot, rgb);
            }
        }
    }
    // Sword Block: the local player's sword is carried as a block (third person).
    fn get_arm_pose(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::GetArmPoseEvent<'_>,
    ) -> Option<mod_api::ArmPose> {
        use mors_core::modules::sword_block as sb;
        let me = mors_core::live::blocking()?;
        if event.entity_id as i64 != me || event.hand != mod_api::Hand::Main {
            return None;
        }
        mors_core::runtime::try_with(|rt| sb::wants(&rt.registry, false))
            .unwrap_or(false)
            .then_some(mod_api::ArmPose::Block)
    }
    fn render_hand(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::RenderHandEvent<'_, '_>,
    ) -> mod_api::Flow {
        use mors_core::modules::{hand_view, no_render};
        let main = matches!(event.render.hand, mod_api::Hand::Main);
        let Some((hidden, pose)) = mors_core::runtime::try_with(|rt| {
            (no_render::hides(&rt.registry, "hand"), hand_view::pose(&rt.registry, main))
        }) else {
            return mod_api::Flow::Continue;
        };
        if hidden {
            return mod_api::Flow::Cancel;
        }
        // Sword Block, first person: the sword tilted across the body.
        if main
            && mors_core::live::blocking().is_some()
            && mors_core::runtime::try_with(|rt| mors_core::modules::sword_block::wants(&rt.registry, true))
                == Some(true)
        {
            use mors_core::modules::sword_block as sb;
            let r = &mut *event.render;
            for i in 0..3 {
                r.translation[i] += sb::HAND_TRANSLATION[i];
                r.rotation[i] += sb::HAND_ROTATION[i];
            }
        }
        // Hand View: the hand's pose, on top of what other mods set.
        if let Some(p) = pose {
            let r = &mut *event.render;
            for i in 0..3 {
                r.translation[i] += p.translation[i];
                r.rotation[i] += p.rotation[i];
            }
            r.scale *= p.scale;
            if !p.swing {
                r.swing = 0.0;
            }
            if !p.swap {
                r.equip = 0.0;
            }
        }
        mod_api::Flow::Continue
    }
    // Better Chat: the chat's history length, and each line received.
    fn chat_history_capacity(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ChatHistoryCapacityEvent,
    ) -> Option<u32> {
        use mors_core::modules::better_chat as bc;
        mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            (r.is_on(bc::ID) && r.bool(bc::ID, "longer")).then(|| r.int(bc::ID, "lines") as u32)
        })
        .flatten()
    }
    fn client_chat_received(
        &self,
        _host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::ClientChatReceivedEvent<'_>,
    ) -> mod_api::Flow {
        use mors_core::modules::better_chat as bc;
        if event.overlay {
            return mod_api::Flow::Continue;
        }
        let opts = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            (r.is_on(bc::ID) && !r.panicked()).then(|| {
                (
                    r.bool(bc::ID, "timestamps").then(|| rt.modules.clock.clone()),
                    r.bool(bc::ID, "anti_spam").then(|| r.int(bc::ID, "depth") as usize),
                    r.list(bc::ID, "filter").to_vec(),
                )
            })
        });
        let Some(Some((stamp, depth, filter))) = opts else { return mod_api::Flow::Continue };
        // The API's text can't be read part by part; its debug form holds every literal and key.
        if !filter.is_empty() && bc::filtered(&filter, &format!("{:?}", event.message)) {
            return mod_api::Flow::Cancel;
        }
        if let Some(depth) = depth {
            let repeated = RECENT_CHAT.with_borrow_mut(|recent| {
                if recent.iter().any(|t| t == &*event.message) {
                    return true;
                }
                recent.push(event.message.clone());
                let over = recent.len().saturating_sub(depth);
                recent.drain(..over);
                false
            });
            if repeated {
                return mod_api::Flow::Cancel;
            }
        }
        if let Some(stamp) = stamp.filter(|s| !s.is_empty()) {
            // Plain: the API exports no text style to colour it with.
            let line = std::mem::replace(event.message, mod_api::Text::literal(""));
            *event.message = mod_api::Text::literal("").append(mod_api::Text::literal(stamp)).append(line);
        }
        mod_api::Flow::Continue
    }
    // Better Tooltips: lines added under the game's.
    fn item_tooltip(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
        use mors_core::modules::better_tooltips as bt;
        let opts = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            (r.is_on(bt::ID) && !r.panicked())
                .then(|| (r.bool(bt::ID, "durability"), r.bool(bt::ID, "count"), r.bool(bt::ID, "id")))
        });
        let Some(Some((durability, count, id))) = opts else { return };
        let stack = event.stack;
        if durability && let Some(max) = host.max_damage(stack.item()).filter(|m| *m > 0) {
            let (line, color) = bt::durability(stack.damage(), max);
            event.lines.push((mod_api::Text::literal(line), color));
        }
        if count && stack.count() > 1 {
            event.lines.push((mod_api::Text::literal(format!("Count: {}", stack.count())), 0xFFAAAAAA));
        }
        if id && !event.advanced {
            event.lines.push((mod_api::Text::literal(format!("{:?}", stack.item())), 0xFF555555));
        }
    }
    // Name Protect: the player list and name tags (the chat: mixins/name_protect.rs).
    fn player_tab_list_name_format(
        &self,
        _context: &dyn mod_api::LoopContext,
        event: &mut mod_api::PlayerTabListNameFormatEvent<'_>,
    ) {
        let Some(p) = protected() else { return };
        // A display name the server set stays (its parts can't be read through the API).
        if event.display_name.is_none()
            && let Some(n) = mors_core::modules::name_protect::replace(event.name, &p)
        {
            *event.display_name = Some(mod_api::Text::literal(n));
        }
    }
    fn render_name_tag(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderNameTagEvent<'_>) {
        let Some(p) = protected() else { return };
        if let Some(t) = event.text.as_mut()
            && let Some(n) = mors_core::modules::name_protect::replace(t, &p)
        {
            *t = n;
        }
    }
}

thread_local! {
    /// Better Chat's anti spam: the last lines received, as they came.
    static RECENT_CHAT: std::cell::RefCell<Vec<mod_api::Text>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Name Protect's names and replacements, while it is on.
/// Fake Coords: the place to show for the real place `p` (itself while it is off).
pub fn fake_place(p: [f64; 3]) -> [f64; 3] {
    use mors_core::modules::fake_coords as fc;
    mors_core::runtime::try_with(|rt| {
        let r = &rt.registry;
        let st = rt.modules.fake_coords;
        if !r.is_on(fc::ID) || r.panicked() || !st.drawn {
            return p;
        }
        st.apply(
            p,
            r.choice(fc::ID, "mode"),
            r.bool(fc::ID, "fake_y"),
            [r.float(fc::ID, "x"), r.float(fc::ID, "y"), r.float(fc::ID, "z")],
        )
    })
    .unwrap_or(p)
}

pub fn protected() -> Option<Vec<(String, String)>> {
    use mors_core::modules::name_protect as np;
    mors_core::runtime::try_with(|rt| {
        let r = &rt.registry;
        if !r.is_on(np::ID) || r.panicked() {
            return None;
        }
        let friends: Vec<String> =
            if r.bool(np::ID, "friends") { r.friends().iter().map(|f| f.name.clone()).collect() } else { Vec::new() };
        let mut p =
            np::pairs(&rt.modules.name_protect.own, r.text(np::ID, "name"), &friends, r.text(np::ID, "friend_name"));
        let everyone: &[String] = if r.bool(np::ID, "everyone") { &rt.modules.name_protect.listed } else { &[] };
        np::more(&mut p, r.list(np::ID, "others"), "Hidden", everyone, r.text(np::ID, "everyone_name"));
        (!p.is_empty()).then_some(p)
    })
    .flatten()
}

/// Whether No Render hides `what` now.
fn hides(what: &str) -> bool {
    mors_core::runtime::with(|rt| mors_core::modules::no_render::hides(&rt.registry, what))
}

/// No Web: whether the local player's slowdown `by` (a cobweb's when `cobweb`) is skipped.
pub fn no_web(by: mors_core::modules::no_web::Stuck, cobweb: bool) -> bool {
    use mors_core::modules::no_web::{self as nw, Stuck};
    mors_core::runtime::try_with(|rt| {
        let r = &rt.registry;
        r.is_on(nw::ID)
            && match (cobweb, by) {
                (true, _) => r.bool(nw::ID, "cobwebs"),
                (false, Stuck::BerryBush) => r.bool(nw::ID, "berry_bushes"),
                (false, Stuck::PowderSnow) => r.bool(nw::ID, "powder_snow"),
                (false, Stuck::Other) => false,
            }
    })
    .unwrap_or(false)
}

/// Abort Breaking: whether the client keeps the dig it would stop.
pub fn abort_breaking() -> bool {
    mors_core::runtime::try_with(|rt| rt.registry.is_on(mors_core::modules::abort_breaking::ID)).unwrap_or(false)
}

/// No Interpolation: the steps an entity whose type steps over `steps` ticks walks in.
pub fn interpolation_steps(steps: i32) -> i32 {
    use mors_core::modules::no_interpolation as ni;
    mors_core::runtime::try_with(|rt| {
        let r = &rt.registry;
        if r.is_on(ni::ID) { ni::steps(steps, r.int(ni::ID, "reduce_by")) } else { steps }
    })
    .unwrap_or(steps)
}

/// No Pose: whether the client's own player stays out of the swimming (and crawling) pose.
pub fn no_swim() -> bool {
    use mors_core::modules::no_pose as np;
    mors_core::runtime::try_with(|rt| rt.registry.is_on(np::ID) && rt.registry.bool(np::ID, "no_swim")).unwrap_or(false)
}

/// No Status Effects: whether the Darkness visual fog and lightmap dimming are suppressed.
pub fn no_darkness() -> bool {
    use mors_core::modules::no_status_effects as nse;
    mors_core::runtime::try_with(|rt| rt.registry.is_on(nse::ID) && rt.registry.has(nse::ID, "effects", "darkness"))
        .unwrap_or(false)
}

/// Silent Sneak: whether the local player model/camera should visually appear crouched.
pub fn visual_crouch() -> bool {
    use mors_core::modules::silent_sneak as ss;
    mors_core::runtime::try_with(|rt| {
        rt.registry.is_on(ss::ID) && rt.registry.bool(ss::ID, "visual_crouch") && rt.modules.silent_sneak.visual_active
    })
    .unwrap_or(false)
}

/// No Pose: the client's own sneaking box at `scale`, when a version other than today's is chosen.
pub fn sneak_size(scale: f32) -> Option<[f32; 3]> {
    use mors_core::modules::no_pose as np;
    mors_core::runtime::try_with(|rt| {
        let r = &rt.registry;
        if r.is_on(np::ID) { np::sneak_size(r.choice(np::ID, "sneak_height"), scale) } else { None }
    })
    .flatten()
}

/// NoClip: whether the player `entity` (the local one) moves through everything.
pub fn no_clip(entity: i32) -> bool {
    mors_core::runtime::try_with(|rt| {
        rt.registry.is_on(mors_core::modules::no_clip::ID) && rt.modules.shapes.me == Some(entity)
    })
    .unwrap_or(false)
}

/// Whether the player `entity`'s own moves meet shapes a module changed.
pub fn shapes_active(entity: i32) -> bool {
    mors_core::runtime::try_with(|rt| rt.modules.shapes.active_for(entity)).unwrap_or(false)
}

/// The shape a module gives block `state` at `cell` as the player `entity` (feet at `feet`) meets it.
pub fn shape(
    entity: i32,
    state: u32,
    cell: [i32; 3],
    feet: f64,
    on_ground: bool,
    sneaking: bool,
) -> Option<mors_core::modules::shapes::Shape> {
    mors_core::runtime::try_with(|rt| rt.modules.shapes.shape(entity, state, cell, feet, on_ground, sneaking)).flatten()
}
