// Skybox, Aurora: a night sky with curtains of light. Drawn on a box round the camera right after
// the game's sky, before any terrain. `uv.x` is the speed, |uv.y| the brightness (negative: no
// stars); the colour is the aurora's.
fn sky_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

fn sky_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(sky_hash(i), sky_hash(i + vec2(1.0, 0.0)), u.x), mix(sky_hash(i + vec2(0.0, 1.0)), sky_hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

fn sky_fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 5; i = i + 1) {
        v = v + a * sky_noise(q);
        q = q * 2.03 + vec2(1.7, 9.2);
        a = a * 0.5;
    }
    return v;
}

fn sky_stars(d: vec3<f32>, t: f32) -> f32 {
    // Cells on the sphere by longitude and latitude; one star in a few hundred.
    let lon = atan2(d.z, d.x);
    let lat = asin(clamp(d.y, -1.0, 1.0));
    let g = vec2(lon * 160.0, lat * 160.0);
    let cell = floor(g);
    let h = sky_hash(cell);
    if (h < 0.985 || d.y < 0.02) {
        return 0.0;
    }
    let at = vec2(sky_hash(cell + 3.1), sky_hash(cell + 7.7)) * 0.6 + 0.2;
    let r = length(fract(g) - at);
    let twinkle = 0.65 + 0.35 * sin(t * (1.0 + h * 3.0) + h * 40.0);
    return smoothstep(0.12, 0.0, r) * twinkle * (h - 0.985) * 60.0;
}

fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let d = normalize(input.position);
    let t = frame.time * input.uv.x;
    let bright = abs(input.uv.y);
    let up = clamp(d.y, -1.0, 1.0);
    // Black overhead, a deep blue band low down, darker under the horizon.
    var col = mix(vec3(0.010, 0.014, 0.032), vec3(0.0015, 0.002, 0.006), smoothstep(0.0, 0.6, up));
    col = col + vec3(0.02, 0.03, 0.07) * exp(-abs(up) * 7.0);
    col = col * select(1.0, 0.35, up < 0.0);
    if (input.uv.y > 0.0) {
        col = col + vec3(0.9, 0.92, 1.0) * sky_stars(d, t);
    }
    // Curtains: the sky above folded onto a plane, warped by slow noise.
    if (up > 0.0) {
        let p = d.xz / (up + 0.25);
        let warp = sky_fbm(p * 0.7 + vec2(t * 0.015, -t * 0.01));
        let band = sky_fbm(vec2(p.x * 0.9 + warp * 1.6, p.y * 0.9 - warp) + vec2(0.0, t * 0.02));
        let ribbon = exp(-pow((band - 0.55) * 9.0, 2.0));
        let lon = atan2(d.z, d.x);
        let streaks = 0.55 + 0.45 * sky_noise(vec2(lon * 60.0 + warp * 8.0, t * 0.3));
        let height = smoothstep(0.03, 0.18, up) * (1.0 - smoothstep(0.55, 0.95, up));
        let light = ribbon * streaks * height;
        // The colour at the curtain's foot, shifted toward violet at its top.
        let top = vec3(input.color.b, input.color.r * 0.4, input.color.g) * 0.8;
        let tint = mix(input.color.rgb, top, smoothstep(0.15, 0.6, up) * (1.0 - ribbon * 0.5));
        col = col + tint * light * 0.9;
    }
    return vec4(col * bright, 1.0);
}
