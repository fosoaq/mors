//! What a module is to the core: its identity and settings. Its behaviour lives in the module's
//! own file and reads its values through the registry.

use crate::setting::Setting;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Combat,
    Movement,
    Player,
    Render,
    World,
    Server,
    Client,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Combat,
        Category::Movement,
        Category::Player,
        Category::Render,
        Category::World,
        Category::Server,
        Category::Client,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::Combat => "Combat",
            Category::Movement => "Movement",
            Category::Player => "Player",
            Category::Render => "Render",
            Category::World => "World",
            Category::Server => "Server",
            Category::Client => "Client",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Info {
    /// `kill_aura`: the key in commands, binds and profiles. Never renamed once released.
    pub id: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub category: Category,
    pub settings: Vec<Setting>,
    pub default_on: bool,
    /// A key name as binds take it (`r`, `rshift`, `mouse4`).
    pub default_bind: Option<&'static str>,
    /// The default bind holds the module on while its key is down.
    pub default_hold: bool,
    /// Left out of the menu at first (still bindable, still a command).
    pub hidden: bool,
    /// Alternative command/find names (`auto_rejoin`, `silent`, ...).
    pub aliases: Vec<&'static str>,
    /// Never on after Panic or a restart unless the profile says so (`false` for modules that
    /// only show things, such as the HUD).
    pub risky: bool,
}

impl Info {
    pub fn new(id: &'static str, name: &'static str, category: Category, help: &'static str) -> Info {
        Info {
            id,
            name,
            help,
            category,
            settings: Vec::new(),
            default_on: false,
            default_bind: None,
            default_hold: false,
            hidden: false,
            aliases: Vec::new(),
            risky: true,
        }
    }

    pub fn setting(mut self, setting: Setting) -> Info {
        assert!(
            self.settings.iter().all(|s| s.id != setting.id),
            "{}: two settings named {}",
            self.id,
            setting.id
        );
        self.settings.push(setting);
        self
    }

    pub fn on(mut self) -> Info {
        self.default_on = true;
        self
    }

    pub fn bind(mut self, key: &'static str) -> Info {
        self.default_bind = Some(key);
        self
    }

    /// The default bind is held, not toggled.
    pub fn hold(mut self) -> Info {
        self.default_hold = true;
        self
    }

    pub fn default_mode(&self) -> crate::bind::BindMode {
        if self.default_hold { crate::bind::BindMode::Hold } else { crate::bind::BindMode::Toggle }
    }

    pub fn hidden(mut self) -> Info {
        self.hidden = true;
        self
    }

    pub fn safe(mut self) -> Info {
        self.risky = false;
        self
    }

    pub fn alias(mut self, alias: &'static str) -> Info {
        self.aliases.push(alias);
        self
    }

    pub fn index_of(&self, setting: &str) -> Option<usize> {
        self.settings.iter().position(|s| s.id == setting)
    }
}
