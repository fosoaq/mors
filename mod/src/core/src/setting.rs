//! A module's settings: what kind each is (the schema the commands, profiles and the menu read)
//! and the values they hold.

/// What a setting holds and which values it takes.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Int {
        min: i64,
        max: i64,
        step: i64,
        unit: &'static str,
    },
    Float {
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
    },
    /// One of named options.
    Choice(&'static [&'static str]),
    /// Any of named options (up to 64).
    Multi(&'static [&'static str]),
    /// RGBA.
    Color,
    Text {
        max: usize,
    },
    /// Ids (blocks, items, entities, names).
    List,
    /// Clickable button row in the menu (opens a dedicated picker/window; not persisted).
    Action(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Choice(usize),
    Multi(u64),
    Color(u32),
    Text(String),
    List(Vec<String>),
    Action,
}

/// Shown only while another setting of the module has one of these values.
#[derive(Clone, Debug, PartialEq)]
pub struct Visible {
    pub setting: &'static str,
    pub any_of: &'static [&'static str],
}

/// What the ids of a list setting name, so its window offers them all: the game's own catalogue of that kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ids {
    Blocks,
    Items,
    /// Entity types.
    Mobs,
    Enchantments,
    /// Sound events.
    Sounds,
    /// Packet names, both ways.
    Packets,
    /// Mors' own modules.
    Modules,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// `range`: the key in commands and profiles.
    pub id: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    /// A folded section in the menu ("" for none).
    pub group: &'static str,
    pub kind: Kind,
    pub default: Value,
    pub visible: Option<Visible>,
    /// A list of this kind of ids (none: free text, names or lines).
    pub ids: Option<Ids>,
    /// A slider in the menu sets it once let go: it changes how the menu itself is drawn, which would move the
    /// slider from under the pointer.
    pub on_release: bool,
}

impl Setting {
    fn new(id: &'static str, name: &'static str, kind: Kind, default: Value) -> Setting {
        Setting { id, name, help: "", group: "", kind, default, visible: None, ids: None, on_release: false }
    }

    pub fn bool(id: &'static str, name: &'static str, default: bool) -> Setting {
        Setting::new(id, name, Kind::Bool, Value::Bool(default))
    }

    pub fn int(id: &'static str, name: &'static str, default: i64, min: i64, max: i64) -> Setting {
        Setting::new(id, name, Kind::Int { min, max, step: 1, unit: "" }, Value::Int(default))
    }

    pub fn float(id: &'static str, name: &'static str, default: f64, min: f64, max: f64, step: f64) -> Setting {
        Setting::new(id, name, Kind::Float { min, max, step, unit: "" }, Value::Float(default))
    }

    pub fn choice(id: &'static str, name: &'static str, options: &'static [&'static str], default: &str) -> Setting {
        let index = options.iter().position(|o| *o == default).expect("the default is one of the options");
        Setting::new(id, name, Kind::Choice(options), Value::Choice(index))
    }

    pub fn multi(id: &'static str, name: &'static str, options: &'static [&'static str], default: &[&str]) -> Setting {
        assert!(options.len() <= 64);
        let bits = default
            .iter()
            .map(|d| options.iter().position(|o| o == d).expect("defaults are options"))
            .fold(0u64, |acc, i| acc | 1 << i);
        Setting::new(id, name, Kind::Multi(options), Value::Multi(bits))
    }

    pub fn color(id: &'static str, name: &'static str, rgba: u32) -> Setting {
        Setting::new(id, name, Kind::Color, Value::Color(rgba))
    }

    pub fn text(id: &'static str, name: &'static str, default: &str) -> Setting {
        Setting::new(id, name, Kind::Text { max: 256 }, Value::Text(default.into()))
    }

    pub fn list(id: &'static str, name: &'static str, default: &[&str]) -> Setting {
        Setting::new(id, name, Kind::List, Value::List(default.iter().map(|s| s.to_string()).collect()))
    }

    pub fn action(id: &'static str, name: &'static str, label: &'static str) -> Setting {
        Setting::new(id, name, Kind::Action(label), Value::Action)
    }

    pub fn unit(mut self, unit: &'static str) -> Setting {
        match &mut self.kind {
            Kind::Int { unit: u, .. } | Kind::Float { unit: u, .. } => *u = unit,
            _ => panic!("only numbers have units"),
        }
        self
    }

    pub fn step(mut self, step: f64) -> Setting {
        match &mut self.kind {
            Kind::Float { step: s, .. } => *s = step,
            Kind::Int { step: s, .. } => *s = step as i64,
            _ => panic!("only numbers have steps"),
        }
        self
    }

    pub fn help(mut self, help: &'static str) -> Setting {
        self.help = help;
        self
    }

    pub fn group(mut self, group: &'static str) -> Setting {
        self.group = group;
        self
    }

    /// A list of ids of this kind: its window offers every one of them.
    pub fn of(mut self, ids: Ids) -> Setting {
        self.ids = Some(ids);
        self
    }

    /// A slider sets this once it is let go.
    pub fn on_release(mut self) -> Setting {
        self.on_release = true;
        self
    }

    pub fn shown_when(mut self, setting: &'static str, any_of: &'static [&'static str]) -> Setting {
        self.visible = Some(Visible { setting, any_of });
        self
    }

    /// `text` as this setting's value (as typed in a command or read from a profile).
    pub fn parse(&self, text: &str) -> Result<Value, String> {
        let text = text.trim();
        match &self.kind {
            Kind::Bool => match text.to_ascii_lowercase().as_str() {
                "on" | "true" | "yes" | "1" => Ok(Value::Bool(true)),
                "off" | "false" | "no" | "0" => Ok(Value::Bool(false)),
                _ => Err(crate::lang::trf("{name} is on or off", &[("name", &crate::lang::tr(self.name))])),
            },
            Kind::Int { min, max, .. } => {
                let n: i64 = text.parse().map_err(|_| {
                    crate::lang::trf("{name} takes a whole number", &[("name", &crate::lang::tr(self.name))])
                })?;
                Ok(Value::Int(n.clamp(*min, *max)))
            }
            Kind::Float { min, max, .. } => {
                let n: f64 = text
                    .parse()
                    .map_err(|_| crate::lang::trf("{name} takes a number", &[("name", &crate::lang::tr(self.name))]))?;
                if !n.is_finite() {
                    return Err(crate::lang::trf("{name} takes a number", &[("name", &crate::lang::tr(self.name))]));
                }
                Ok(Value::Float(n.clamp(*min, *max)))
            }
            Kind::Choice(options) => option(options, text).map(Value::Choice).ok_or_else(|| {
                crate::lang::trf(
                    "{name} is one of: {options}",
                    &[("name", &crate::lang::tr(self.name)), ("options", &options.join(", "))],
                )
            }),
            Kind::Multi(options) => {
                if text.is_empty() || text == "-" || text.eq_ignore_ascii_case("none") {
                    return Ok(Value::Multi(0));
                }
                let mut bits = 0u64;
                for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    let i = option(options, part).ok_or_else(|| {
                        crate::lang::trf(
                            "{name} takes some of: {options}",
                            &[("name", &crate::lang::tr(self.name)), ("options", &options.join(", "))],
                        )
                    })?;
                    bits |= 1 << i;
                }
                Ok(Value::Multi(bits))
            }
            Kind::Color => color(text).map(Value::Color).ok_or_else(|| {
                crate::lang::trf("{name} is a colour: #rrggbb or #rrggbbaa", &[("name", &crate::lang::tr(self.name))])
            }),
            Kind::Text { max } => Ok(Value::Text(text.chars().take(*max).collect())),
            Kind::List => {
                Ok(Value::List(text.split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect()))
            }
            Kind::Action(_) => Ok(Value::Action),
        }
    }

    /// The value as a command takes it back (`parse(show(v)) == v`).
    pub fn show(&self, value: &Value) -> String {
        match (&self.kind, value) {
            (_, Value::Bool(b)) => if *b { "on" } else { "off" }.into(),
            (_, Value::Int(n)) => n.to_string(),
            (Kind::Float { step, .. }, Value::Float(n)) => {
                let places = decimals(*step);
                format!("{n:.places$}")
            }
            (_, Value::Float(n)) => n.to_string(),
            (Kind::Choice(options), Value::Choice(i)) => options.get(*i).copied().unwrap_or("?").into(),
            (Kind::Multi(options), Value::Multi(bits)) => {
                let chosen: Vec<&str> =
                    options.iter().enumerate().filter(|(i, _)| bits & 1 << i != 0).map(|(_, o)| *o).collect();
                if chosen.is_empty() { "none".into() } else { chosen.join(",") }
            }
            (_, Value::Color(c)) => format!("#{c:08x}"),
            (_, Value::Text(t)) => t.clone(),
            (_, Value::List(l)) => l.join(","),
            (_, Value::Action) => String::new(),
            _ => "?".into(),
        }
    }

    /// Whether `value` is of this setting's kind (a profile from another version may not be).
    pub fn fits(&self, value: &Value) -> bool {
        matches!(
            (&self.kind, value),
            (Kind::Bool, Value::Bool(_))
                | (Kind::Int { .. }, Value::Int(_))
                | (Kind::Float { .. }, Value::Float(_))
                | (Kind::Choice(_), Value::Choice(_))
                | (Kind::Multi(_), Value::Multi(_))
                | (Kind::Color, Value::Color(_))
                | (Kind::Text { .. }, Value::Text(_))
                | (Kind::List, Value::List(_))
                | (Kind::Action(_), Value::Action)
        )
    }
}

fn option(options: &[&str], text: &str) -> Option<usize> {
    let wanted = text.to_ascii_lowercase().replace([' ', '_', '-'], "");
    let norm = |o: &&str| o.to_ascii_lowercase().replace([' ', '_', '-'], "");
    options.iter().position(|o| norm(o) == wanted).or_else(|| {
        let mut hits = options.iter().enumerate().filter(|(_, o)| norm(o).starts_with(&wanted));
        match (hits.next(), hits.next()) {
            (Some((i, _)), None) if !wanted.is_empty() => Some(i),
            _ => None,
        }
    })
}

fn color(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(value << 8 | 0xff),
        8 => Some(value),
        _ => None,
    }
}

fn decimals(step: f64) -> usize {
    let mut places = 0;
    let mut s = step.abs();
    while places < 6 && (s - s.round()).abs() > 1e-9 {
        s *= 10.0;
        places += 1;
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_parse_clamp_and_show_back() {
        let range = Setting::float("range", "Range", 3.4, 2.5, 6.0, 0.1);
        assert_eq!(range.parse("4.25"), Ok(Value::Float(4.25)));
        assert_eq!(range.parse("99"), Ok(Value::Float(6.0)));
        assert!(range.parse("far").is_err());
        assert!(range.parse("NaN").is_err());
        assert_eq!(range.show(&Value::Float(3.4)), "3.4");

        let mode = Setting::choice("mode", "Mode", &["Single", "Switch", "Multi"], "Single");
        assert_eq!(mode.default, Value::Choice(0));
        assert_eq!(mode.parse("switch"), Ok(Value::Choice(1)));
        assert_eq!(mode.parse("mu"), Ok(Value::Choice(2)));
        assert!(mode.parse("s").is_err(), "s is Single or Switch");

        let on = Setting::bool("crits", "Only crits", false);
        assert_eq!(on.parse("on"), Ok(Value::Bool(true)));
        assert_eq!(on.show(&Value::Bool(false)), "off");

        let targets = Setting::multi("targets", "Targets", &["Players", "Mobs", "Animals"], &["Players"]);
        assert_eq!(targets.default, Value::Multi(1));
        assert_eq!(targets.parse("players, animals"), Ok(Value::Multi(0b101)));
        assert_eq!(targets.show(&Value::Multi(0b101)), "Players,Animals");
        assert_eq!(targets.parse("none"), Ok(Value::Multi(0)));

        let tint = Setting::color("color", "Colour", 0x9aa8ffff);
        assert_eq!(tint.parse("#ff0000"), Ok(Value::Color(0xff0000ff)));
        assert_eq!(tint.parse(&tint.show(&Value::Color(0x11223344))), Ok(Value::Color(0x11223344)));

        let blocks = Setting::list("blocks", "Blocks", &["minecraft:diamond_ore"]);
        assert_eq!(
            blocks.parse("minecraft:a, minecraft:b,"),
            Ok(Value::List(vec!["minecraft:a".into(), "minecraft:b".into()]))
        );
    }
}
