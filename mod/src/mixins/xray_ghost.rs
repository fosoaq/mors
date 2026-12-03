// X-Ray ghost terrain: faint glass faces where the hidden terrain met air or water.
fn mors_xray_ghost(mesher: &Mesher<'_>, unhidden: &[u32], blocks: &[u32], origin: [i32; 3], out: &mut SectionMesh) {
    let _ = origin;
    let Some((rgb, frosted)) = ::mors::core::live::ghost() else { return };
    let sprite = if frosted { "minecraft:block/white_stained_glass" } else { "minecraft:block/glass" };
    let Some(&layer) = mesher.render.sprite_layers.get(sprite) else { return };
    let solid = &mesher.tables.solid;
    let faces = ::mors::core::live::ghost_faces(unhidden, blocks, P, B as usize, |id| solid.get(id as usize).copied().unwrap_or(false));
    if faces.is_empty() {
        return;
    }
    // As `mod_geometry::emit` packs a mod's quad: the alpha byte carries the HDR tier.
    let [r, g, b] = [(rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255];
    let a: u32 = 0xFF;
    let color = r | g << 8 | b << 16 | a << 24;
    let light: u16 = 15 * 16 | (15 * 16) << 8;
    // Corners of each face, counter-clockwise seen from outside, by direction.
    const CORNERS: [[[f32; 3]; 4]; 6] = [
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
        [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]],
        [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
        [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
        [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]],
        [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]],
    ];
    const UVS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for ([x, y, z], d) in faces {
        let base = [f32::from(x), f32::from(y), f32::from(z)];
        let corners = CORNERS[d as usize];
        let vertices: [TerrainVertex; 4] = ::core::array::from_fn(|i| {
            let c = corners[i];
            TerrainVertex::new([base[0] + c[0], base[1] + c[1], base[2] + c[2]], UVS[i], 0, color, light)
        });
        let tile = TileLayer::Layer { layer: layer as u16, translucent: true, opaque: false };
        // The tint is read low byte first (red), as the vertex colour.
        mesher.quad_as(out, false, tile, vertices, false, Some(r | g << 8 | b << 16), QuadLook::default());
    }
}
