//! No Interpolation: other mobs and players walk to the positions the server sends in fewer
//! ticks (or jump there). Reduce by: the type's update interval, 3 ticks for most mobs, less that
//! many, at least 0. Takes effect for an entity the next time it comes into view.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_interpolation";

pub fn info() -> Info {
    Info::new(ID, "No Interpolation", Category::Render, "Shows other entities where the server says they are, sooner.")
        .setting(Setting::int("reduce_by", "Reduce by", 3, 1, 3).unit(" ticks").help("Taken off the ticks an entity takes to reach each position; at 3 most entities jump straight there. Entities already in view keep theirs until they come into view again."))
}

/// The steps an entity whose type steps over `steps` ticks takes with the module on.
pub fn steps(steps: i32, reduce_by: i64) -> i32 {
    (i64::from(steps) - reduce_by).max(0) as i32
}

#[cfg(test)]
mod tests {
    #[test]
    fn steps_never_go_below_zero() {
        assert_eq!(super::steps(3, 1), 2);
        assert_eq!(super::steps(3, 3), 0);
        assert_eq!(super::steps(2, 3), 0);
    }
}
