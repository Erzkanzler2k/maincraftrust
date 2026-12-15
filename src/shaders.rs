// WGSL shaders: terrain (opaque + water + wind + cloud shadows), sky, lines, HUD, post-processing.

pub const GLOBALS_WGSL: &str = r#"
struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    fog_color: vec4<f32>,
    params: vec4<f32>, // time, fog_start, fog_end, daylight
    screen: vec4<f32>,
    fx: vec4<f32>,     // underwater, damage flash, fade, shadow enabled
    shadow_vp: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(3) var shadow_map: texture_depth_2d;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;
"#;

pub const TERRAIN_WGSL: &str = r#"
struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light: f32,
    @location(3) wave: f32,
};
struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
    @location(2) world: vec3<f32>,
};

@vertex
fn vs_terrain(v: VIn) -> VOut {
    var p = v.pos;
    let t = g.params.x;
    if (v.wave > 0.5 && v.wave < 1.5) {
        // water surface swell
        p.y += sin(t * 1.7 + p.x * 0.9 + p.z * 0.7) * 0.035 - 0.085;
    } else if (v.wave >= 1.9) {
        // wind: 2.0 = pinned base, 3.0 = top of a plant, ~2.3 = leaves
        let amt = v.wave - 2.0;
        let sway = sin(t * 1.9 + p.x * 0.8 + p.z * 0.55) + 0.35 * sin(t * 3.3 + p.x * 1.9 + p.z * 1.3);
        p.x += sway * 0.085 * amt;
        p.z += sway * 0.055 * amt;
    }
    var o: VOut;
    o.clip = g.view_proj * vec4<f32>(p, 1.0);
    o.uv = v.uv;
    o.light = v.light;
    o.world = p;
    return o;
}

fn fog_amount(dist: f32) -> f32 {
    return clamp((dist - g.params.y) / max(g.params.z - g.params.y, 1.0), 0.0, 1.0);
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
// 4 octaves, must match fbm() in SKY_WGSL so shadows line up under the clouds
fn cloud_fbm(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i = i + 1) {
        s += a * vnoise(q);
        q = q * 2.03 + vec2<f32>(17.3, 9.1);
        a *= 0.5;
    }
    return s;
}

/// 3x3 PCF lookup in the sun shadow map. Returns 1.0 in sunlight, 0.0 in shadow.
fn sun_shadow(world: vec3<f32>, bias_world: f32) -> f32 {
    if (g.fx.w < 0.5 || g.sun_dir.y < 0.03) {
        return 1.0;
    }
    let sp = g.shadow_vp * vec4<f32>(world + vec3<f32>(0.0, bias_world, 0.0), 1.0);
    let ndc = sp.xyz / sp.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.004 || uv.x > 0.996 || uv.y < 0.004 || uv.y > 0.996 || ndc.z > 0.999) {
        return 1.0;
    }
    let texel = 1.0 / 2048.0;
    let depth = ndc.z - 0.0012;
    var lit = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(dx), f32(dy)) * texel, depth);
        }
    }
    lit = lit / 9.0;
    let fade = smoothstep(0.03, 0.18, g.sun_dir.y);
    return mix(1.0, lit, fade);
}

@fragment
fn fs_opaque(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(atlas, atlas_sampler, i.uv);
    if (c.a < 0.5) {
        discard;
    }
    let daylight = g.params.w;
    let t = g.params.x;
    let amb = 0.2 + 0.8 * daylight;
    var col = c.rgb * (i.light * amb + 0.035);

    // sun shadow map: soft PCF shadows from terrain, trees, structures and mobs
    let sh = sun_shadow(i.world, 0.055);
    col *= mix(0.42, 1.0, sh);

    // warm sunrise / sunset light on lit faces
    let sun_y = g.sun_dir.y;
    let sunset = smoothstep(-0.25, 0.05, sun_y) * smoothstep(0.35, 0.02, sun_y);
    let warm = vec3<f32>(1.20, 0.88, 0.66);
    col *= mix(vec3<f32>(1.0), warm, sunset * 0.6 * clamp(i.light, 0.0, 1.0));

    // drifting cloud shadows that follow the sky clouds
    let n = cloud_fbm((i.world.xz + vec2<f32>(t * 1.4, t * 0.5)) * 0.006);
    let cloud_shadow = smoothstep(0.48, 0.68, n);
    col *= mix(1.0, mix(1.0, 0.66, cloud_shadow), daylight * sh);

    let d = distance(i.world, g.cam_pos.xyz);
    col = mix(col, g.fog_color.rgb, fog_amount(d));
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_water(i: VOut) -> @location(0) vec4<f32> {
    let t = g.params.x;
    let daylight = g.params.w;
    let p = i.world.xz;

    // procedural ripple field in world space: continuous across blocks, no texture tiling
    let a = p.x * 1.35 + p.y * 0.45 + t * 1.5;
    let b = p.y * 1.75 - p.x * 0.35 - t * 1.1;
    let r1 = sin(a + sin(b * 0.8) * 1.3);
    let r2 = sin(b * 1.3 + sin(a * 0.7 + t * 0.6) * 1.5);
    let ripple = r1 * r2; // -1..1
    let wave = ripple * 0.5 + 0.5;

    // deep / lit crest colour
    let deep = vec3<f32>(0.035, 0.17, 0.46);
    let lit = vec3<f32>(0.13, 0.42, 0.72);
    var col = mix(deep, lit, smoothstep(0.15, 0.95, wave * 0.75 + 0.2 * daylight));
    col *= 0.25 + 0.85 * daylight;
    // sun shadows also fall on the water surface
    let wsh = sun_shadow(i.world, 0.04);
    col *= mix(0.55, 1.0, wsh);

    // view dependent sky reflection
    let view = normalize(g.cam_pos.xyz - i.world);
    let fres = pow(1.0 - clamp(view.y, 0.0, 1.0), 3.0);
    let sky_day = vec3<f32>(0.62, 0.78, 0.95);
    let sky_night = vec3<f32>(0.035, 0.05, 0.11);
    let sky_col = mix(sky_night, sky_day, daylight);
    let sun_y = g.sun_dir.y;
    let sunset = smoothstep(-0.25, 0.05, sun_y) * smoothstep(0.35, 0.02, sun_y);
    let refl = mix(sky_col, vec3<f32>(0.95, 0.55, 0.36), sunset * 0.5);
    col = mix(col, refl, fres * 0.55);

    // perturbed normal for sun glints
    let n = normalize(vec3<f32>(r1 * 0.3 + r2 * 0.12, 1.0, r2 * 0.3 - r1 * 0.12));
    let h = normalize(normalize(g.sun_dir.xyz) + view);
    let spec = pow(max(dot(n, h), 0.0), 90.0) * 1.4 * daylight * wsh;
    col += vec3<f32>(1.0, 0.94, 0.82) * spec;
    let glint = smoothstep(0.74, 1.0, ripple) * (0.04 + 0.08 * daylight);
    col += vec3<f32>(0.72, 0.86, 1.0) * glint;

    let d = distance(i.world, g.cam_pos.xyz);
    col = mix(col, g.fog_color.rgb, fog_amount(d));
    let alpha = mix(0.72, 0.95, fres);
    return vec4<f32>(col, alpha);
}
"#;

pub const SKY_WGSL: &str = r#"
struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = pts[vi];
    var o: SkyOut;
    o.clip = vec4<f32>(p, 1.0, 1.0);
    o.ndc = p;
    return o;
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}
fn hash31(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
fn fbm(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i = i + 1) {
        s += a * vnoise(q);
        q = q * 2.03 + vec2<f32>(17.3, 9.1);
        a *= 0.5;
    }
    return s;
}
fn sky_tint(sun_y: f32, day: f32, dir_y: f32) -> vec3<f32> {
    let sunset = smoothstep(-0.25, 0.05, sun_y) * smoothstep(0.35, 0.02, sun_y);
    let zen_day = vec3<f32>(0.17, 0.38, 0.86);
    let zen_night = vec3<f32>(0.010, 0.015, 0.045);
    let hor_day = vec3<f32>(0.50, 0.70, 0.94);
    let hor_night = vec3<f32>(0.035, 0.045, 0.10);
    var zen = mix(zen_night, zen_day, day);
    var hor = mix(hor_night, hor_day, day);
    let warm = vec3<f32>(0.95, 0.48, 0.24);
    hor = mix(hor, warm, sunset * 0.6);
    zen = mix(zen, warm * 0.6, sunset * 0.25);
    let t = pow(clamp(dir_y, 0.0, 1.0), 0.55);
    return mix(hor, zen, t);
}

@fragment
fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let far = g.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - g.cam_pos.xyz);
    let sun = normalize(g.sun_dir.xyz);
    let day = g.params.w;
    let time = g.params.x;
    let sun_y = sun.y;
    let sunset = smoothstep(-0.25, 0.05, sun_y) * smoothstep(0.35, 0.02, sun_y);

    var col = sky_tint(sun_y, day, dir.y);
    if (dir.y < 0.0) {
        col = col * 0.82;
    }

    // stars with slow twinkle
    if (dir.y > 0.03) {
        let cell = floor(dir * 220.0);
        let h = hash31(cell);
        if (h > 0.9966) {
            let tw = 0.6 + 0.4 * sin(time * 2.0 + h * 500.0);
            col += vec3<f32>(0.82, 0.9, 1.0) * (1.0 - day) * tw * smoothstep(0.03, 0.25, dir.y);
        }
        // faint milky way band
        let band = exp(-pow(dot(dir, normalize(vec3<f32>(0.45, 0.35, 0.82))) * 3.2, 2.0));
        let dust = fbm(dir.xz * 26.0 + dir.y * 11.0);
        col += vec3<f32>(0.10, 0.12, 0.20) * band * dust * (1.0 - day) * 0.8;
    }

    // sun
    let sd = dot(dir, sun);
    let sun_disc = smoothstep(0.99915, 0.99955, sd);
    let sun_glow = pow(max(sd, 0.0), 180.0) * 0.55 + pow(max(sd, 0.0), 16.0) * 0.12 + pow(max(sd, 0.0), 4.0) * 0.06;
    col += vec3<f32>(1.0, 0.86, 0.55) * sun_glow * (0.35 + 0.65 * day);
    col = mix(col, vec3<f32>(1.0, 0.95, 0.78), sun_disc * smoothstep(-0.1, 0.02, sun_y));

    // moon (opposite the sun), with a soft crescent shadow
    let md = dot(dir, -sun);
    let moon_disc = smoothstep(0.9993, 0.9996, md);
    col += vec3<f32>(0.55, 0.65, 0.85) * pow(max(md, 0.0), 300.0) * 0.3 * (1.0 - day * 0.8);
    let moon_col = vec3<f32>(0.82, 0.86, 0.95) * (0.55 + 0.45 * smoothstep(-0.3, 0.3, dir.y));
    col = mix(col, moon_col, moon_disc * (1.0 - day * 0.85));

    // clouds on a plane at y = 132
    if (dir.y > 0.025) {
        let cloud_y = 132.0;
        let tc = (cloud_y - g.cam_pos.y) / dir.y;
        if (tc > 0.0) {
            let pos = g.cam_pos.xz + dir.xz * tc + vec2<f32>(time * 1.4, time * 0.5);
            let n = fbm(pos * 0.006);
            let cover = smoothstep(0.50, 0.70, n);
            let fade = exp(-tc * 0.00045) * smoothstep(0.025, 0.12, dir.y);
            let a = cover * fade * 0.85;
            var cloud_col = mix(vec3<f32>(0.10, 0.11, 0.16), vec3<f32>(1.0, 1.0, 1.0), day);
            cloud_col = mix(cloud_col, vec3<f32>(1.0, 0.68, 0.50), sunset * 0.7);
            let shade = 0.80 + 0.20 * clamp(n * 1.3, 0.0, 1.0);
            col = mix(col, cloud_col * shade, a);
        }
    }

    return vec4<f32>(col, 1.0);
}
"#;

pub const LINE_WGSL: &str = r#"
struct LIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
};
struct LOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};
@vertex
fn vs_line(v: LIn) -> LOut {
    var o: LOut;
    o.clip = g.view_proj * vec4<f32>(v.pos, 1.0);
    o.color = v.color;
    return o;
}
@fragment
fn fs_line(i: LOut) -> @location(0) vec4<f32> {
    return i.color;
}
"#;

pub const HUD_WGSL: &str = r#"
struct HIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};
struct HOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};
@vertex
fn vs_hud(v: HIn) -> HOut {
    let nx = v.pos.x / g.screen.x * 2.0 - 1.0;
    let ny = 1.0 - v.pos.y / g.screen.y * 2.0;
    var o: HOut;
    o.clip = vec4<f32>(nx, ny, 0.0, 1.0);
    o.uv = v.uv;
    o.color = v.color;
    return o;
}
@fragment
fn fs_hud(i: HOut) -> @location(0) vec4<f32> {
    let c = textureSample(atlas, atlas_sampler, i.uv);
    return vec4<f32>(c.rgb * i.color.rgb, c.a * i.color.a);
}
"#;

// Standalone post-processing shader: samples the resolved scene texture, applies
// underwater refraction/tint, chromatic aberration, grading, vignette, damage pulse and grain.
pub const POST_WGSL: &str = r#"
struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    fog_color: vec4<f32>,
    params: vec4<f32>,
    screen: vec4<f32>,
    fx: vec4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var scene_tex: texture_2d<f32>;
@group(1) @binding(1) var scene_sampler: sampler;

struct POut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) vi: u32) -> POut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = pts[vi];
    var o: POut;
    o.clip = vec4<f32>(p, 0.0, 1.0);
    o.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return o;
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

@fragment
fn fs_post(i: POut) -> @location(0) vec4<f32> {
    var uv = i.uv;
    let t = g.params.x;
    let underwater = g.fx.x;
    if (underwater > 0.5) {
        uv.x += sin(uv.y * 38.0 + t * 3.4) * 0.004 + sin(uv.y * 71.0 - t * 2.1) * 0.0015;
        uv.y += cos(uv.x * 31.0 + t * 2.7) * 0.003 + cos(uv.x * 59.0 + t * 3.9) * 0.0012;
    }
    let c = vec2<f32>(0.5, 0.5);
    let d = uv - c;
    let ca = dot(d, d) * 0.010;
    var col = vec3<f32>(
        textureSample(scene_tex, scene_sampler, uv + d * ca).r,
        textureSample(scene_tex, scene_sampler, uv).g,
        textureSample(scene_tex, scene_sampler, uv - d * ca).b
    );
    if (underwater > 0.5) {
        col = mix(col, col * vec3<f32>(0.55, 0.86, 1.15) + vec3<f32>(0.0, 0.02, 0.07), 0.7);
    }
    // bloom: gather bright pixels (sky, sun, highlights) in three rings around the fragment
    let texel = vec2<f32>(1.0 / max(g.screen.x, 1.0), 1.0 / max(g.screen.y, 1.0));
    var bloom = vec3<f32>(0.0);
    for (var k = 0; k < 12; k = k + 1) {
        let a = f32(k) * 0.523599 + 0.3;
        let rad = 2.5 + f32(k % 3) * 3.5;
        let o = vec2<f32>(cos(a), sin(a)) * rad * texel * 1.6;
        let s = textureSample(scene_tex, scene_sampler, uv + o).rgb;
        let lum = max(s.r, max(s.g, s.b));
        bloom += s * smoothstep(0.66, 1.02, lum);
    }
    bloom /= 12.0;
    col = min(col + bloom * 0.45, vec3<f32>(1.0));
    // unsharp mask for crisper pixels
    let blur = (textureSample(scene_tex, scene_sampler, uv + vec2<f32>(texel.x, 0.0)).rgb
        + textureSample(scene_tex, scene_sampler, uv - vec2<f32>(texel.x, 0.0)).rgb
        + textureSample(scene_tex, scene_sampler, uv + vec2<f32>(0.0, texel.y)).rgb
        + textureSample(scene_tex, scene_sampler, uv - vec2<f32>(0.0, texel.y)).rgb) * 0.25;
    col = clamp(col + (col - blur) * 0.30, vec3<f32>(0.0), vec3<f32>(1.0));
    // saturation + gentle contrast
    let lum = dot(col, vec3<f32>(0.299, 0.587, 0.114));
    col = mix(vec3<f32>(lum), col, 1.14);
    col = clamp((col - vec3<f32>(0.5)) * 1.05 + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    // warm days, cool nights
    col *= mix(vec3<f32>(0.93, 0.97, 1.07), vec3<f32>(1.03, 1.0, 0.96), g.params.w);
    // gentle filmic tonemap (ACES fit) for richer highlights and contrast
    let film = clamp((col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    col = mix(col, film, 0.52);
    // vignette
    let v = smoothstep(1.02, 0.38, length(d * vec2<f32>(1.08, 1.0)));
    col *= mix(0.70, 1.0, v);
    // damage pulse from the edges
    let dmg = g.fx.y;
    col = mix(col, vec3<f32>(0.62, 0.04, 0.04), dmg * 0.45 * smoothstep(0.25, 0.9, length(d) * 1.35));
    // fade-in from black (entering gameplay, new world)
    col = mix(col, vec3<f32>(0.0), clamp(g.fx.z, 0.0, 1.0));
    // fine film grain
    let n = hash21(i.clip.xy + vec2<f32>(fract(t * 7.0) * 113.0, fract(t * 3.0) * 57.0));
    col += vec3<f32>((n - 0.5) * 0.018);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;
