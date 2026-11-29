// Slippy: the friction of the block under the local player, as Slippy sets it.
fn mors_slippy(entity: u32, kind: &str, state: BlockStateId, friction: &mut f32) {
    if kind != "minecraft:player" {
        return;
    }
    if let Some(Some(f)) = ::mors::core::runtime::try_with(|rt| rt.modules.slippy.friction(entity, state.0)) {
        *friction = f;
    }
}
