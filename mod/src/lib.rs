//! Mors' own crate: the client's logic, free of game types, with its tests.
//!
//! The game is reached from the mixin helpers (`mixins/`) and support modules, which the launcher
//! compiles into the game's function copies; they call this crate as `mors`.

pub use mors_core as core;

/// The mod's id.
pub const ID: &str = "mors";

/// The client's version; keep it equal to `version` in horizon-mod.toml (and the core's).
pub const VERSION: &str = mors_core::runtime::VERSION;

#[derive(Default)]
struct Mod;

/// Empty listeners: the game fires these hooks (whose native twins Mors hooks) only while some
/// mod listens to them.
#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn render_level_stage(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::RenderLevelStageEvent<'_>) {}
    fn entity_outline(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::EntityOutlineEvent<'_>) {}
    // The click GUI: Mors' screen is drawn and clicked through these hooks' native twins.
    fn screen_render_post(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenRenderPostEvent<'_>) {}
    fn screen_mouse_button_pressed_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_button_released_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_dragged_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_mouse_scrolled_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_key_pressed_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn screen_char_typed_pre(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }
    fn menu_background(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::MenuBackgroundEvent<'_>) {}

    // No Render: the game's own hooks, answered from the client's settings.
    fn hurt_camera(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::HurtCameraEvent) -> mod_api::Flow {
        if hides("hurt_cam") { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn extract_block_screen_effect(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::ExtractBlockScreenEffectEvent) -> mod_api::Flow {
        let what = match event.effect {
            mod_api::BlockScreenEffect::Fire => "fire",
            mod_api::BlockScreenEffect::Block => "in_wall",
            mod_api::BlockScreenEffect::Water => "water",
            #[allow(unreachable_patterns)]
            _ => return mod_api::Flow::Continue,
        };
        if hides(what) { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn customize_boss_event_progress(&self, _host: &dyn mod_api::ClientHost, _event: &mut mod_api::CustomizeBossEventProgressEvent<'_>) -> mod_api::Flow {
        if hides("boss_bar") { mod_api::Flow::Cancel } else { mod_api::Flow::Continue }
    }
    fn render_fog(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderFogEvent<'_>) {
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
        let speed = mors_core::runtime::with(|rt| rt.registry.is_on(timer::ID).then(|| rt.registry.float(timer::ID, "speed")));
        if let Some(s) = speed.filter(|s| *s > 0.0) {
            event.millis /= s as f32;
        }
    }
    fn camera_shake(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::CameraShakeEvent<'_>) {
        if hides("shake") {
            *event.shake = mod_api::Shake { pitch: 0.0, yaw: 0.0, roll: 0.0, offset: [0.0; 3] };
        }
    }
    // Better Tab: the ping as a number.
    fn tab_list_latency_draw(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::TabListLatencyDrawEvent<'_>) -> mod_api::Flow {
        use mors_core::modules::better_tab as bt;
        let on = mors_core::runtime::with(|rt| rt.registry.is_on(bt::ID) && rt.registry.bool(bt::ID, "ping"));
        if !on {
            return mod_api::Flow::Continue;
        }
        let (text, color) = bt::ping(event.latency_ms);
        let [x, y, w, _] = event.bounds;
        let width = event.draw.text_width(&text);
        event.draw.text(&text, [x as f32 + w as f32 - width, y as f32], color, true);
        mod_api::Flow::Cancel
    }
    // Sound Blocker: the named sounds never play.
    fn play_sound(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        use mors_core::modules::sound_blocker as sb;
        let muted = mors_core::runtime::try_with(|rt| rt.registry.is_on(sb::ID) && !rt.registry.panicked() && sb::muted(rt.registry.list(sb::ID, "sounds"), &event.original.identifier));
        if muted == Some(true) {
            *event.sound = None;
        }
    }
    // No FOV: the speed and item widening held at one value.
    fn compute_fov_modifier(&self, _host: &dyn mod_api::ClientHost, event: &mut mod_api::ComputeFovModifierEvent<'_>) {
        use mors_core::modules::no_fov;
        if let Some(Some(m)) = mors_core::runtime::try_with(|rt| (rt.registry.is_on(no_fov::ID) && !rt.registry.panicked()).then(|| rt.registry.float(no_fov::ID, "modifier") as f32)) {
            event.modifier = m;
        }
    }
    // Speed Mine: the dig speed.
    fn player_break_speed(&self, _host: mod_api::HostSide, event: &mut mod_api::PlayerBreakSpeedEvent) -> mod_api::Flow {
        use mors_core::modules::speed_mine as sm;
        let speed = mors_core::runtime::try_with(|rt| {
            let r = &rt.registry;
            (r.is_on(sm::ID) && !r.panicked()).then(|| sm::speed(event.new_speed, r.float(sm::ID, "modifier") as f32, rt.modules.dig_body, r.bool(sm::ID, "water"), r.bool(sm::ID, "air")))
        });
        if let Some(Some(s)) = speed {
            event.new_speed = s;
        }
        mod_api::Flow::Continue
    }
    // Middle Click: the raw middle button over the world (the game's pick key does nothing at air).
    fn mouse_button_pre(&self, _host: &mut dyn mod_api::ClientHost, event: &mut mod_api::MouseButtonPreEvent) -> mod_api::Flow {
        if event.button == 2 && event.pressed {
            mors_core::runtime::try_with(|rt| rt.modules.middle_pressed = true);
        }
        mod_api::Flow::Continue
    }
    // Name Protect: the player list and name tags (the chat: mixins/name_protect.rs).
    fn player_tab_list_name_format(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::PlayerTabListNameFormatEvent<'_>) {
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

/// Name Protect's names and replacements, while it is on.
pub fn protected() -> Option<Vec<(String, String)>> {
    use mors_core::modules::name_protect as np;
    mors_core::runtime::try_with(|rt| {
        let r = &rt.registry;
        if !r.is_on(np::ID) || r.panicked() {
            return None;
        }
        let friends: Vec<String> = if r.bool(np::ID, "friends") { r.friends().iter().map(|f| f.name.clone()).collect() } else { Vec::new() };
        let p = np::pairs(&rt.modules.name_protect.own, r.text(np::ID, "name"), &friends, r.text(np::ID, "friend_name"));
        (!p.is_empty()).then_some(p)
    })
    .flatten()
}

/// Whether No Render hides `what` now.
fn hides(what: &str) -> bool {
    mors_core::runtime::with(|rt| mors_core::modules::no_render::hides(&rt.registry, what))
}

