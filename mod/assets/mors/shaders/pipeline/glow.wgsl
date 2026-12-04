// A soft light, added to the picture: Target ESP's tails and halos. `uv` runs -1..1 across the
// sprite, the colour's alpha is its strength.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let d2 = dot(input.uv, input.uv);
    let edge = clamp(1.0 - d2, 0.0, 1.0);
    let a = (exp(-d2 * 7.0) * 0.75 + exp(-d2 * 2.5) * 0.25) * edge * input.color.a;
    if (a < 0.002) {
        discard;
    }
    return vec4(input.color.rgb, a);
}
