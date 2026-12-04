// Skybox, Plasma: slow clouds of coloured gas on black. As sky_aurora.wgsl: `uv.x` the speed,
// |uv.y| the brightness (negative: no stars), the colour the gas's.
fn sky_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

fn sky_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let n = i.x + i.y * 57.0 + i.z * 113.0;
    let a = mix(mix(fract(sin(n) * 43758.5), fract(sin(n + 1.0) * 43758.5), u.x), mix(fract(sin(n + 57.0) * 43758.5), fract(sin(n + 58.0) * 43758.5), u.x), u.y);
    let b = mix(mix(fract(sin(n + 113.0) * 43758.5), fract(sin(n + 114.0) * 43758.5), u.x), mix(fract(sin(n + 170.0) * 43758.5), fract(sin(n + 171.0) * 43758.5), u.x), u.y);
    return mix(a, b, u.z);
}

fn sky_fbm3(p: vec3<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 5; i = i + 1) {
        v = v + a * sky_noise3(q);
        q = q * 2.02 + vec3(3.1, 1.7, 5.3);
        a = a * 0.5;
    }
    return v;
}

fn sky_stars(d: vec3<f32>) -> f32 {
    let lon = atan2(d.z, d.x);
    let lat = asin(clamp(d.y, -1.0, 1.0));
    let g = vec2(lon * 160.0, lat * 160.0);
    let cell = floor(g);
    let h = sky_hash(cell);
    if (h < 0.988) {
        return 0.0;
    }
    let at = vec2(sky_hash(cell + 3.1), sky_hash(cell + 7.7)) * 0.6 + 0.2;
    return smoothstep(0.12, 0.0, length(fract(g) - at)) * (h - 0.988) * 70.0;
}

fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let d = normalize(input.position);
    let t = frame.time * input.uv.x * 0.04;
    let bright = abs(input.uv.y);
    // Gas folded through itself (domain warping), so it swirls rather than drifts.
    let q = vec3(sky_fbm3(d * 2.0 + vec3(t, 0.0, -t)), sky_fbm3(d * 2.0 + vec3(5.2, t, 1.3)), 0.0);
    let gas = sky_fbm3(d * 2.4 + q * 2.2 + vec3(0.0, -t * 0.7, t * 0.5));
    let dense = smoothstep(0.35, 0.85, gas);
    let edge = smoothstep(0.45, 0.6, gas) * (1.0 - smoothstep(0.6, 0.8, gas));
    let deep = vec3(input.color.b, input.color.r, input.color.g) * 0.25;
    var col = vec3(0.004, 0.003, 0.008) + mix(deep, input.color.rgb, q.x) * dense * 0.6 + input.color.rgb * edge * 0.35;
    if (input.uv.y > 0.0) {
        col = col + vec3(0.9, 0.9, 1.0) * sky_stars(d) * (1.0 - dense);
    }
    return vec4(col * bright, 1.0);
}
