//! Mors' core, free of game types: what a module is, its settings, binds, the `.` commands,
//! profiles, friends and notices. The game side reads the game into plain values, hands events
//! to a [`Registry`] and carries out what comes back; everything here is tested without the game.

pub mod bind;
pub mod command;
pub mod figure;
pub mod gui;
pub mod hud_layout;
pub mod kit;
pub mod lang;
pub mod live;
pub mod matching;
pub mod memory;
pub mod module;
pub mod modules;
pub mod moves;
pub mod packet_names;
pub mod paint;
pub mod profile;
pub mod proxy;
pub mod registry;
pub mod runtime;
pub mod scene;
pub mod seed;
pub mod seed_esp;
pub mod seed_ores;
pub mod setting;
pub mod share;
pub mod snap;
pub mod status;
pub mod title;
pub mod windows;
pub mod world;

pub use bind::{Bind, BindMode};
pub use module::{Category, Info};
pub use registry::{Change, Notice, NoticeKind, Registry};
pub use setting::{Kind, Setting, Value};
