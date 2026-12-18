//! Wings' entity layer: the wings are boxes drawn in the player's frame (at the feet, +z the way it
//! faces), at the shoulders, leaning with a sneaking body.

use mod_api::{BlockEntityDrawContext, CubeFace, EntityRenderLayer, EntityRenderState, HumanoidPart, PosedParts};
use mors_core::modules::wings::{self, Look};

pub struct WingsLayer;

const SPRITE: &str = "block/white_wool";

fn wing(draw: &mut dyn BlockEntityDrawContext, look: &Look, side: f32, beat: f32) {
    draw.push();
    draw.translate([side * 0.07, 1.45, -0.13]);
    let angle = look.spread + look.flap * beat;
    draw.rotate_about([0.0, 1.0, 0.0], side * angle, [0.0; 3]);
    draw.rotate_about([0.0, 0.0, 1.0], side * 14.0, [0.0; 3]);
    draw.scale([look.size; 3]);
    let face = Some(CubeFace::new(SPRITE).with_uv([4.0, 4.0, 12.0, 12.0]));
    for p in wings::pieces(look.bat) {
        let (from, to) = if side > 0.0 {
            ([0.0, p.bottom, -p.thick], [p.length, p.top, 0.0])
        } else {
            ([-p.length, p.bottom, -p.thick], [0.0, p.top, 0.0])
        };
        let tint = if p.bone { wings::dim(look.rgb, 0.45) } else { look.rgb };
        draw.cube(from, to, [face; 6], tint);
    }
    draw.pop();
}

impl EntityRenderLayer for WingsLayer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        parts: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let id = i64::from(entity.id);
        let Some(Some(look)) = mors_core::runtime::try_with(|rt| wings::look(&rt.registry, id, mors_core::live::me()))
        else {
            return Ok(());
        };
        let beat = wings::beat(entity.age, look.speed);
        draw.push();
        // A sneaking body leans forward about the hips.
        if let Some(body) = parts.and_then(|p| p.get(HumanoidPart::Body)) {
            draw.rotate_about([1.0, 0.0, 0.0], body.pose.x_rot.to_degrees(), [0.0, 0.75, 0.0]);
        }
        wing(draw, &look, 1.0, beat);
        wing(draw, &look, -1.0, beat);
        draw.pop();
        Ok(())
    }
}
