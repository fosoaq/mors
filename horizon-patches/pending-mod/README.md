# Mod side of fork commits 12 and 13 (pending)

Aspect and Item Physics read two fork hooks added on 2026-12-04 (patches 0012 and 0013 in
`../ae632ed`): `horizon_client_render::gfx::world_aspect` and
`horizon_client::game::item_draw::dropped_item_pose`. They cannot be built or committed into
`mod/` until the developer base is rebuilt from fork commit 8b782677e9 (`build-base.sh`): a mixin on a
function the base lacks fails the whole build.

To finish, after the base is rebuilt and `[native] horizon` is the new sha:

1. `modules_aspect.rs`, `modules_item_physics.rs` -> `mod/src/core/src/modules/aspect.rs`, `item_physics.rs`
   (+ `pub mod` and an `info()` line in `modules/mod.rs`, next to `item_chams`).
2. `mixin_aspect.rs`, `mixin_item_physics.rs` -> `mod/src/mixins/`.
3. Append `horizon-mod.toml.mixins` to `mod/horizon-mod.toml`.
4. Test: Aspect (`.t aspect`, a stretched picture), Item Physics (`/summon item ~ ~ ~3 {Item:{id:"minecraft:iron_ingot",count:1}}`:
   the ingot lies flat, a block stands; the sign of the `from_rotation_x` quarter turn is not checked).
