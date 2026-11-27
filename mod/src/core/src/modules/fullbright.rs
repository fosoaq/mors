//! Fullbright: everything lit as if by day (the renderer's own fullbright, held on).

use crate::module::{Category, Info};

pub const ID: &str = "fullbright";

pub fn info() -> Info {
    Info::new(ID, "Fullbright", Category::Render, "Lights the world as if by day.").safe()
}
