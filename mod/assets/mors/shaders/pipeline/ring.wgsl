// Jump Circles: a ring on the ground. `uv` is the point over the ring's radius (1 on the rim),
// the colour's alpha the ring's opacity this frame.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let r = length(input.uv);
    let d = r - 1.0;
    // A thin hot rim, a glow falling off faster outside than in, and a faint fill rising to it.
    let rim = exp(-(d * d) / 0.0009);
    let glow = select(exp(-d / 0.045), exp(d / 0.16), d < 0.0);
    let fill = 0.12 * pow(clamp(r, 0.0, 1.0), 4.0) * step(r, 1.0);
    let a = clamp(rim + glow * 0.38 + fill, 0.0, 1.0) * input.color.a;
    if (a < 0.002) {
        discard;
    }
    return vec4(mix(input.color.rgb, vec3(1.0), rim * 0.12), a);
}
