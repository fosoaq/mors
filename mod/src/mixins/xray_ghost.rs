// X-Ray ghost terrain: the hidden terrain's faces where it met air or water, drawn see-through
// (the Blocks look: the block's own sprite, its quads marked for the renderer's `terrain_fade`)
// or as tinted clear glass.
fn mors_xray_ghost(mesher: &Mesher<'_>, unhidden: &[u32], blocks: &[u32], origin: [i32; 3], out: &mut SectionMesh) {
    let _ = origin;
    let Some(ghost) = ::mors::core::live::ghost() else { return };
    let (glass, rgb) = match ghost {
        ::mors::core::live::Ghost::Glass { rgb } => {
            (mesher.render.sprite_layers.get("minecraft:block/glass").copied(), rgb)
        }
        ::mors::core::live::Ghost::Blocks { .. } => (None, 0xFF_FFFF),
    };
    let layers = ::mors::core::live::ghost_layers();
    if glass.is_none() && layers.is_none() {
        return;
    }
    let solid = &mesher.tables.solid;
    let faces = ::mors::core::live::ghost_faces(unhidden, blocks, P, B as usize, |id| {
        solid.get(id as usize).copied().unwrap_or(false)
    });
    // Corners of each face, counter-clockwise seen from outside, by direction (down, up, north,
    // south, west, east), and vanilla's face shade for each.
    const CORNERS: [[[f32; 3]; 4]; 6] = [
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
        [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]],
        [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
        [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
        [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]],
        [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]],
    ];
    const SHADE: [f32; 6] = [0.5, 1.0, 0.8, 0.8, 0.6, 0.6];
    const UVS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let light: u16 = 15 * 16 | (15 * 16) << 8;
    let padded = |x: u8, y: u8, z: u8| pi(i32::from(x), i32::from(y), i32::from(z));
    for ([x, y, z], d) in faces {
        let layer = match (glass, &layers) {
            (Some(g), _) => g,
            (None, Some(t)) => match t.get(unhidden[padded(x, y, z)] as usize).copied() {
                Some(l) if l != u32::MAX => l,
                _ => continue,
            },
            (None, None) => continue,
        };
        let shade = SHADE[d as usize];
        let channel = |shift: u32| ((((rgb >> shift) & 255) as f32 * shade) as u32).min(255);
        let (r, g, b) = (channel(16), channel(8), channel(0));
        // As `mod_geometry::emit` packs a quad's colour: red in the low byte, the top byte the
        // HDR tier and flags.
        let color = r | g << 8 | b << 16 | 0xFF << 24;
        let base = [f32::from(x), f32::from(y), f32::from(z)];
        let corners = CORNERS[d as usize];
        let vertices: [TerrainVertex; 4] = ::core::array::from_fn(|i| {
            let c = corners[i];
            TerrainVertex::new([base[0] + c[0], base[1] + c[1], base[2] + c[2]], UVS[i], 0, color, light)
        });
        let tile = TileLayer::Layer { layer: layer as u16, translucent: true, opaque: false };
        mesher.quad_as(out, false, tile, vertices, false, Some(r | g << 8 | b << 16), QuadLook::default());
        if glass.is_none() {
            // The Blocks look: marked for the renderer's `terrain_fade`.
            let n = out.translucent.len();
            for v in &mut out.translucent[n - 4..] {
                v.layer |= OPAQUE_LAYER;
            }
        }
    }
}
