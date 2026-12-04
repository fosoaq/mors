# Fork commits 12 and 13 and the mod side of Aspect and Item Physics (parked)

Parked 2026-12-04 so Mors can release the modules that need no fork hook on the old pin (963cb7f).
Built and seen in the game on the new pin 07e0b8c7b92dd2d00fa97f548661af008b0df160 (fork branch mors-hooks/ae632ed):
`camera::world_aspect` (Aspect, patch 0012) and `item_draw::dropped_item_pose` (Item Physics, patch 0013).

To bring them in once more fork hooks are ready (so CI builds the new pin's base only once):
1. Move the two .patch files back to ../ae632ed/ and check they reproduce the fork HEAD with git am in a worktree.
2. modules_*.rs -> mod/src/core/src/modules/{aspect,item_physics}.rs (+ pub mod and info() in modules/mod.rs).
3. mixin_*.rs -> mod/src/mixins/{aspect,item_physics}.rs.
4. Append horizon-mod.toml.mixins to mod/horizon-mod.toml; set [native] horizon to the fork HEAD.
5. The base for 07e0b8c7b9 is already installed locally (developer-b41f34ee...); CI needs the full base build for the pin.
