//! Item Physics: dropped items lie on the ground instead of floating and spinning (the Item
//! Physics mods': flat items such as ingots and swords lie flat, blocks sit still, nothing bobs).
//! Reads the fork's replaceable `item_draw::dropped_item_pose`: the mixin builds the matrix from
//! this plan.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "item_physics";

/// A model thinner than this (blocks deep) is a flat item.
pub const FLAT_DEPTH: f32 = 0.15;

pub fn info() -> Info {
    Info::new(ID, "Item Physics", Category::Render, "Dropped items lie on the ground and do not spin.")
        .setting(
            Setting::bool("flat", "Lie flat", true).help("Flat items (ingots, tools) lie down; blocks stay upright."),
        )
        .setting(Setting::bool("still", "Stop spinning", true))
        .setting(Setting::bool("rest", "Rest on the ground", true).help("No floating up and down."))
}

/// How a dropped item is drawn instead of vanilla's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Turn about the vertical, radians.
    pub yaw: f32,
    /// Height of the model's centre above the spot, blocks.
    pub lift: f32,
    /// The model is laid down (turned a quarter about its horizontal axis).
    pub flat: bool,
}

/// The plan for an item with the vanilla `bob`, `min_offset_y`, `spin`, in a model `depth` deep;
/// `bob_offset` is its own random phase. `None` draws it as vanilla does.
pub fn plan(r: &Registry, bob: f32, min_offset_y: f32, spin: f32, depth: f32, bob_offset: f32) -> Option<Plan> {
    if !r.is_on(ID) || r.panicked() {
        return None;
    }
    let flat = r.bool(ID, "flat") && depth < FLAT_DEPTH;
    let yaw = if r.bool(ID, "still") { bob_offset } else { spin };
    let lift =
        if r.bool(ID, "rest") { if flat { depth / 2.0 + 0.01 } else { min_offset_y } } else { bob + min_offset_y };
    Some(Plan { yaw, lift, flat })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    fn on() -> Registry {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        r
    }

    #[test]
    fn a_thin_item_lies_flat_at_rest_and_a_block_stands() {
        let r = on();
        let ingot = plan(&r, 0.15, 0.2, 3.0, 0.06, 1.0).unwrap();
        assert!(ingot.flat && (ingot.lift - 0.04).abs() < 1e-6 && ingot.yaw == 1.0);
        let block = plan(&r, 0.15, 0.2, 3.0, 0.5, 1.0).unwrap();
        assert!(!block.flat && block.lift == 0.2);
    }
}
