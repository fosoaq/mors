//! Anti Bounce: landing on slime doesn't throw you back up. A jump off slime still jumps.

use crate::module::{Category, Info};

pub const ID: &str = "anti_bounce";

pub fn info() -> Info {
    Info::new(ID, "Anti Bounce", Category::Movement, "Stops slime blocks bouncing you.")
}
