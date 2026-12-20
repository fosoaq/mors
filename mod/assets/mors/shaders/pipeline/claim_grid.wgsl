// Claim ESP: the grid of a claim's wall. `uv` counts grid steps along the wall and up it: a line
// stands at every whole number. The colour's alpha holds the line's width in pixels (1 to 4) and its
// opacity, as `Panel::color` packs them. A line keeps its width in pixels at any distance.
fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let packed = round(input.color.a * 255.0);
    let width = floor(packed / 64.0) + 1.0;
    let opacity = (packed - (width - 1.0) * 64.0) / 63.0;
    // Grid steps in a pixel, each way.
    let rate = max(vec2(length(vec2(dpdx(input.uv.x), dpdy(input.uv.x))),
        length(vec2(dpdx(input.uv.y), dpdy(input.uv.y)))), vec2(1e-6));
    // How far the nearest line of each direction is, in pixels.
    let off = abs(input.uv - round(input.uv)) / rate;
    let cover = clamp(vec2(width * 0.5 + 0.5) - off, vec2(0.0), vec2(1.0));
    // Lines only a few pixels apart would fill the wall: they fade out instead.
    let room = smoothstep(vec2(3.0 * width), vec2(10.0 * width), vec2(1.0) / rate);
    let a = max(cover.x * room.x, cover.y * room.y) * opacity;
    if (a < 0.004) {
        discard;
    }
    return vec4(input.color.rgb, a);
}
