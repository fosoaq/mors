// A droplet's head, added to the picture: a white-hot core in a halo of its colour.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let d2 = dot(input.uv, input.uv);
    let edge = clamp(1.0 - d2, 0.0, 1.0);
    let core = exp(-d2 * 26.0);
    let halo = exp(-d2 * 5.0) * 0.6;
    let a = (core + halo) * edge * input.color.a;
    if (a < 0.002) {
        discard;
    }
    return vec4(mix(input.color.rgb, vec3(1.0), core * 0.85), min(a, 1.0));
}
