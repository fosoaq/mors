//! Every module's state: on or off, its bind, its settings' values; friends; Panic. The game side
//! feeds it keys and commands and takes back what changed and what to tell the player.

use crate::{
    bind::{self, Bind, BindMode},
    matching,
    module::Info,
    setting::Value,
};

/// What happened, for the game side (a module turned off lets go of what it holds).
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Enabled(&'static str),
    Disabled(&'static str),
    Setting { module: &'static str, setting: &'static str },
    Panic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Good,
    Warn,
    Bad,
}

/// A line for the player (a toast or a client-only chat line).
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub on: bool,
    pub bind: Bind,
    pub values: Vec<Value>,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Friend {
    pub name: String,
    pub uuid: Option<String>,
}

pub struct Registry {
    infos: Vec<Info>,
    states: Vec<State>,
    friends: Vec<Friend>,
    panic: bool,
    changes: Vec<Change>,
    notices: Vec<Notice>,
    dirty: bool,
}

impl Registry {
    pub fn new(infos: Vec<Info>) -> Registry {
        for (i, a) in infos.iter().enumerate() {
            assert!(infos[..i].iter().all(|b| b.id != a.id), "two modules named {}", a.id);
        }
        let states = infos.iter().map(default_state).collect();
        Registry {
            infos,
            states,
            friends: Vec::new(),
            panic: false,
            changes: Vec::new(),
            notices: Vec::new(),
            dirty: false,
        }
    }

    pub fn len(&self) -> usize {
        self.infos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.infos.is_empty()
    }

    pub fn info(&self, i: usize) -> &Info {
        &self.infos[i]
    }

    pub fn state(&self, i: usize) -> &State {
        &self.states[i]
    }

    pub fn infos(&self) -> impl Iterator<Item = (usize, &Info)> {
        self.infos.iter().enumerate()
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.infos.iter().position(|m| m.id == id)
    }

    /// The module someone typed, or why none.
    pub fn find(&self, query: &str) -> Result<usize, String> {
        let mut scored: Vec<(u32, usize, &str)> = self
            .infos
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let best = [matching::score(query, m.id), matching::score(query, m.name)]
                    .into_iter()
                    .flatten()
                    .chain(m.aliases.iter().filter_map(|a| matching::score(query, a)))
                    .max()?;
                Some((best, i, m.name))
            })
            .collect();
        scored.sort_by_key(|a| std::cmp::Reverse(a.0));
        let res = match scored.as_slice() {
            [] => Err(Vec::new()),
            [(_, i, _)] => Ok(*i),
            [(a, i, _), (b, ..), ..] if a > b => Ok(*i),
            [(top, ..), ..] => Err(scored.iter().filter(|s| s.0 == *top).map(|s| s.2.to_string()).collect()),
        };
        res.map_err(|ties| {
            if ties.is_empty() {
                crate::lang::trf("No module {query}.", &[("query", query)])
            } else {
                let sep = format!(" {} ", crate::lang::tr("or"));
                let list: Vec<String> = ties.iter().map(|t| crate::lang::tr(t).into_owned()).collect();
                crate::lang::trf("{query} could be {list}.", &[("query", query), ("list", &list.join(&sep))])
            }
        })
    }

    /// The setting of module `i` someone typed.
    pub fn find_setting(&self, i: usize, query: &str) -> Result<usize, String> {
        let m = &self.infos[i];
        matching::best(query, m.settings.iter().enumerate().map(|(j, s)| (j, s.id, s.name))).map_err(|ties| {
            if ties.is_empty() {
                crate::lang::trf(
                    "{name} has no setting {query}.",
                    &[("name", &crate::lang::tr(m.name)), ("query", query)],
                )
            } else {
                let sep = format!(" {} ", crate::lang::tr("or"));
                let list: Vec<String> = ties.iter().map(|t| crate::lang::tr(t).into_owned()).collect();
                crate::lang::trf("{query} could be {list}.", &[("query", query), ("list", &list.join(&sep))])
            }
        })
    }

    // ---- on and off

    pub fn is_on(&self, id: &str) -> bool {
        !self.panic && self.index(id).is_some_and(|i| self.states[i].on)
    }

    pub fn set_on(&mut self, i: usize, on: bool) {
        if self.panic || self.states[i].on == on {
            return;
        }
        self.states[i].on = on;
        let id = self.infos[i].id;
        self.changes.push(if on { Change::Enabled(id) } else { Change::Disabled(id) });
        self.dirty = true;
    }

    pub fn toggle(&mut self, i: usize) {
        let on = !self.states[i].on;
        self.set_on(i, on);
    }

    /// Everything off and the client out of sight until the game restarts.
    pub fn panic(&mut self) {
        if self.panic {
            return;
        }
        for i in 0..self.states.len() {
            self.set_on(i, false);
        }
        self.panic = true;
        self.changes.push(Change::Panic);
    }

    pub fn panicked(&self) -> bool {
        self.panic
    }

    // ---- settings

    pub fn value(&self, module: &str, setting: &str) -> &Value {
        let i = self.index(module).unwrap_or_else(|| panic!("no module {module}"));
        let j = self.infos[i].index_of(setting).unwrap_or_else(|| panic!("{module} has no setting {setting}"));
        &self.states[i].values[j]
    }

    pub fn bool(&self, module: &str, setting: &str) -> bool {
        matches!(self.value(module, setting), Value::Bool(true))
    }

    pub fn int(&self, module: &str, setting: &str) -> i64 {
        match self.value(module, setting) {
            Value::Int(n) => *n,
            _ => 0,
        }
    }

    pub fn float(&self, module: &str, setting: &str) -> f64 {
        match self.value(module, setting) {
            Value::Float(n) => *n,
            Value::Int(n) => *n as f64,
            _ => 0.0,
        }
    }

    /// The chosen option's name.
    pub fn choice(&self, module: &str, setting: &str) -> &'static str {
        let i = self.index(module).unwrap();
        let j = self.infos[i].index_of(setting).unwrap();
        match (&self.infos[i].settings[j].kind, &self.states[i].values[j]) {
            (crate::Kind::Choice(options), Value::Choice(k)) => options.get(*k).copied().unwrap_or(""),
            _ => "",
        }
    }

    pub fn has(&self, module: &str, setting: &str, option: &str) -> bool {
        let i = self.index(module).unwrap();
        let j = self.infos[i].index_of(setting).unwrap();
        match (&self.infos[i].settings[j].kind, &self.states[i].values[j]) {
            (crate::Kind::Multi(options), Value::Multi(bits)) => {
                options.iter().position(|o| *o == option).is_some_and(|k| bits & 1 << k != 0)
            }
            _ => false,
        }
    }

    pub fn color(&self, module: &str, setting: &str) -> u32 {
        match self.value(module, setting) {
            Value::Color(c) => *c,
            _ => 0xffffffff,
        }
    }

    pub fn text(&self, module: &str, setting: &str) -> &str {
        match self.value(module, setting) {
            Value::Text(t) => t,
            _ => "",
        }
    }

    pub fn list(&self, module: &str, setting: &str) -> &[String] {
        match self.value(module, setting) {
            Value::List(l) => l,
            _ => &[],
        }
    }

    pub fn set(&mut self, module: &str, setting: &str, value: Value) {
        if let Some(i) = self.index(module)
            && let Some(j) = self.infos[i].index_of(setting)
        {
            let _ = self.set_value(i, j, value);
        }
    }

    pub fn set_value(&mut self, i: usize, j: usize, value: Value) -> Result<(), String> {
        let setting = &self.infos[i].settings[j];
        if !setting.fits(&value) {
            return Err(crate::lang::trf("{name} does not take that.", &[("name", &crate::lang::tr(setting.name))]));
        }
        if self.states[i].values[j] != value {
            self.states[i].values[j] = value;
            self.changes.push(Change::Setting { module: self.infos[i].id, setting: setting.id });
            self.dirty = true;
        }
        Ok(())
    }

    /// Sets a setting from text; the value as now shown.
    pub fn set_text(&mut self, i: usize, setting: &str, text: &str) -> Result<String, String> {
        let j = self.find_setting(i, setting)?;
        let value = match (&self.infos[i].settings[j].kind, &self.states[i].values[j]) {
            // `+a,b` adds to a list, `-a,b` takes out of it.
            (crate::setting::Kind::List, Value::List(now)) if text.trim_start().starts_with(['+', '-']) => {
                let t = text.trim_start();
                let items: Vec<String> =
                    t[1..].split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect();
                let mut list = now.clone();
                if t.starts_with('+') {
                    list.extend(items.into_iter().filter(|x| !now.contains(x)));
                } else {
                    list.retain(|x| !items.contains(x));
                }
                Value::List(list)
            }
            _ => self.infos[i].settings[j].parse(text)?,
        };
        let shown = self.infos[i].settings[j].show(&value);
        self.set_value(i, j, value)?;
        Ok(shown)
    }

    /// Whether setting `j` of module `i` is shown, given the others' values.
    pub fn visible(&self, i: usize, j: usize) -> bool {
        let Some(when) = &self.infos[i].settings[j].visible else { return true };
        let Some(k) = self.infos[i].index_of(when.setting) else { return true };
        let shown = self.infos[i].settings[k].show(&self.states[i].values[k]);
        when.any_of.iter().any(|v| v.eq_ignore_ascii_case(&shown))
    }

    /// Settings, bind and visibility back to the module's defaults (on/off stays).
    pub fn reset(&mut self, i: usize) {
        let fresh = default_state(&self.infos[i]);
        let state = &mut self.states[i];
        state.values = fresh.values;
        state.bind = fresh.bind;
        state.hidden = fresh.hidden;
        self.dirty = true;
    }

    pub fn set_hidden(&mut self, i: usize, hidden: bool) {
        self.states[i].hidden = hidden;
        self.dirty = true;
    }

    // ---- binds

    pub fn set_bind(&mut self, i: usize, bind: Bind) {
        self.states[i].bind = bind;
        self.dirty = true;
    }

    /// A key went down (`pressed`) or up, outside any text field. Toggle binds act on the press,
    /// hold binds on both.
    pub fn key(&mut self, key: &str, pressed: bool) {
        if self.panic {
            return;
        }
        let hits: Vec<(usize, BindMode)> = self
            .states
            .iter()
            .enumerate()
            .filter(|(_, s)| s.bind.key.as_deref() == Some(key))
            .map(|(i, s)| (i, s.bind.mode))
            .collect();
        for (i, mode) in hits {
            match (mode, pressed) {
                (BindMode::Toggle, true) => {
                    self.toggle(i);
                    let m = &self.infos[i];
                    let on = self.states[i].on;
                    let name = crate::lang::tr(m.name);
                    self.notify(
                        if on { NoticeKind::Good } else { NoticeKind::Info },
                        crate::lang::trf(if on { "{name} on" } else { "{name} off" }, &[("name", &name)]),
                    );
                }
                (BindMode::Hold, pressed) => self.set_on(i, pressed),
                (BindMode::Toggle, false) => {}
            }
        }
    }

    // ---- friends

    pub fn friends(&self) -> &[Friend] {
        &self.friends
    }

    pub fn is_friend(&self, name: &str, uuid: Option<&str>) -> bool {
        self.friends.iter().any(|f| f.name.eq_ignore_ascii_case(name) || (uuid.is_some() && f.uuid.as_deref() == uuid))
    }

    pub fn add_friend(&mut self, name: &str, uuid: Option<&str>) -> bool {
        if self.is_friend(name, uuid) {
            return false;
        }
        self.friends.push(Friend { name: name.to_owned(), uuid: uuid.map(String::from) });
        self.dirty = true;
        true
    }

    pub fn remove_friend(&mut self, name: &str) -> bool {
        let before = self.friends.len();
        self.friends.retain(|f| !f.name.eq_ignore_ascii_case(name));
        let gone = self.friends.len() != before;
        self.dirty |= gone;
        gone
    }

    // ---- what the game side takes

    pub fn notify(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.notices.push(Notice { kind, text: text.into() });
    }

    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Whether the profile should be written again since the last call.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub(crate) fn set_friends(&mut self, friends: Vec<Friend>) {
        self.friends = friends;
    }
}

fn default_state(m: &Info) -> State {
    State {
        on: m.default_on,
        bind: Bind { key: m.default_bind.and_then(bind::key), mode: m.default_mode() },
        values: m.settings.iter().map(|s| s.default.clone()).collect(),
        hidden: m.hidden,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{module::Category, setting::Setting};

    pub fn sample() -> Registry {
        Registry::new(vec![
            Info::new("kill_aura", "Kill Aura", Category::Combat, "Hits targets in reach.")
                .bind("r")
                .setting(Setting::choice("mode", "Mode", &["Single", "Switch", "Multi"], "Single"))
                .setting(Setting::float("range", "Range", 3.4, 2.5, 6.0, 0.1))
                .setting(Setting::int("switch_delay", "Switch delay", 5, 0, 20).shown_when("mode", &["Switch"]))
                .setting(Setting::multi("targets", "Targets", &["Players", "Mobs"], &["Players"])),
            Info::new("zoom", "Zoom", Category::Render, "Zooms in.")
                .bind("c")
                .setting(Setting::float("factor", "Factor", 4.0, 2.0, 12.0, 1.0)),
            Info::new("hud", "HUD", Category::Client, "The HUD.").on().safe(),
        ])
    }

    #[test]
    fn toggles_settings_and_typed_getters() {
        let mut r = sample();
        let ka = r.find("ka").unwrap();
        assert!(!r.is_on("kill_aura"));
        r.toggle(ka);
        assert!(r.is_on("kill_aura"));
        assert_eq!(r.take_changes(), vec![Change::Enabled("kill_aura")]);
        assert_eq!(r.set_text(ka, "range", "4.5"), Ok("4.5".into()));
        assert_eq!(r.float("kill_aura", "range"), 4.5);
        assert_eq!(r.set_text(ka, "mode", "switch"), Ok("Switch".into()));
        assert_eq!(r.choice("kill_aura", "mode"), "Switch");
        assert!(r.has("kill_aura", "targets", "Players"));
        assert!(!r.has("kill_aura", "targets", "Mobs"));
        assert!(r.set_text(ka, "nothing", "1").is_err());
        assert!(r.take_dirty());
        assert!(!r.take_dirty());
    }

    #[test]
    fn a_setting_shows_only_in_its_mode() {
        let mut r = sample();
        let ka = r.index("kill_aura").unwrap();
        let delay = r.info(ka).index_of("switch_delay").unwrap();
        assert!(!r.visible(ka, delay));
        r.set_text(ka, "mode", "switch").unwrap();
        assert!(r.visible(ka, delay));
    }

    #[test]
    fn lists_take_plus_and_minus() {
        let mut r = Registry::new(crate::modules::all());
        let x = r.index("xray").unwrap();
        r.set_text(x, "blocks", "stone,dirt").unwrap();
        r.set_text(x, "blocks", "+granite,stone").unwrap();
        assert_eq!(r.list("xray", "blocks"), ["stone", "dirt", "granite"]);
        r.set_text(x, "blocks", "-dirt").unwrap();
        assert_eq!(r.list("xray", "blocks"), ["stone", "granite"]);
    }

    #[test]
    fn toggle_and_hold_binds() {
        let mut r = sample();
        r.key("key.keyboard.r", true);
        assert!(r.is_on("kill_aura"));
        r.key("key.keyboard.r", false);
        assert!(r.is_on("kill_aura"), "a toggle bind ignores the release");
        assert_eq!(r.take_notices()[0].text, "Kill Aura on");
        let zoom = r.index("zoom").unwrap();
        r.set_bind(zoom, Bind { key: bind::key("c"), mode: BindMode::Hold });
        r.key("key.keyboard.c", true);
        assert!(r.is_on("zoom"));
        r.key("key.keyboard.c", false);
        assert!(!r.is_on("zoom"));
    }

    #[test]
    fn panic_turns_everything_off_for_good() {
        let mut r = sample();
        r.key("key.keyboard.r", true);
        r.panic();
        assert!(!r.is_on("kill_aura") && !r.is_on("hud"));
        assert!(r.take_changes().contains(&Change::Panic));
        r.key("key.keyboard.r", true);
        let ka = r.index("kill_aura").unwrap();
        r.set_on(ka, true);
        assert!(!r.is_on("kill_aura"));
    }

    #[test]
    fn friends_by_name_or_uuid() {
        let mut r = sample();
        assert!(r.add_friend("Notch", Some("069a79f4")));
        assert!(!r.add_friend("notch", None));
        assert!(r.is_friend("NOTCH", None));
        assert!(r.is_friend("Renamed", Some("069a79f4")));
        assert!(r.remove_friend("notch"));
        assert!(!r.is_friend("Notch", None));
    }
}
