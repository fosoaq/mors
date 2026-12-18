// X-Ray exposed only: a shown block no non-solid block touches is hidden too.
fn mors_xray_exposed(mesher: &Mesher<'_>, blocks: &mut [u32]) {
    let Some(exposed) = ::mors::core::live::exposed() else { return };
    let solid = &mesher.tables.solid;
    let hide = ::mors::core::live::unexposed(blocks, P, B as usize, &exposed, |id| {
        solid.get(id as usize).copied().unwrap_or(false)
    });
    for i in hide {
        blocks[i] = 0;
    }
}
