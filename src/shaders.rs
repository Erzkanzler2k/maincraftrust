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
    dim: vec4<f32>,    // x = 1 in the Nether, y = precipitation, z = lightning flash
    shader0: vec4<f32>, // bloom, godrays, saturation, contrast
    shader1: vec4<f32>, // exposure, vignette, grain, sharpen
    shader2: vec4<f32>, // caustics, warmth, wind, waves
    season: vec4<f32>,  // x = season index (0 spring, 1 summer, 2 autumn, 3 winter), y = progress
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
    @location(4) sky: f32,
    @location(5) blk: f32,
};
struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
    @location(2) world: vec3<f32>,
    @location(3) sky: f32,
    @location(4) blk: f32,
};

@vertex
fn vs_terrain(v: VIn) -> VOut {
    var p = v.pos;
    let t = g.params.x;
    let wind = clamp(g.shader2.z, 0.0, 2.5);
    let waves = clamp(g.shader2.w, 0.0, 2.5);
    if (v.wave > 0.5 && v.wave < 1.5) {
        // water surface swell (kept small so the pixelated texture stays the star)
        p.y += (sin(t * 1.4 + p.x * 0.7 + p.z * 0.55) * 0.03
             + sin(t * 0.9 - p.x * 0.3 + p.z * 1.1) * 0.02) * waves - 0.085;
    } else if (v.wave >= 1.9) {
        // wind: 2.0 = pinned base, 3.0 = top of a plant, ~2.3 = leaves
        let amt = v.wave - 2.0;
        let sway = sin(t * 1.9 + p.x * 0.8 + p.z * 0.55) + 0.35 * sin(t * 3.3 + p.x * 1.9 + p.z * 1.3);
        p.x += sway * 0.085 * amt * wind;
        p.z += sway * 0.055 * amt * wind;
    }
    var o: VOut;
    o.clip = g.view_proj * vec4<f32>(p, 1.0);
    o.uv = v.uv;
    o.light = v.light;
    o.world = p;
    o.sky = v.sky;
    o.blk = v.blk;
    return o;
}

fn fog_amount(dist: f32) -> f32 {
    return clamp((dist - g.params.y) / max(g.params.z - g.params.y, 1.0), 0.0, 1.0);
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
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
// 3 octaves, must match fbm() in SKY_WGSL so shadows line up under the clouds
fn cloud_fbm(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 3; i = i + 1) {
        s += a * vnoise(q);
        q = q * 2.03 + vec2<f32>(17.3, 9.1);
        a *= 0.5;
    }
    return s;
}

/// Smooth highlight roll-off so sunlit snow/sand/ice keeps its colour instead of clipping
/// to flat white in the LDR scene buffer (which also stops the bloom pass from blowing out).
fn soft_knee(col: vec3<f32>) -> vec3<f32> {
    let mx = max(col.r, max(col.g, col.b));
    if (mx > 0.88) {
        let rolled = 0.88 + 0.12 * ((mx - 0.88) / (mx - 0.88 + 0.30));
        return col * (rolled / mx);
    }
    return col;
}

fn tile_of(uv: vec2<f32>) -> f32 {
    let tp = clamp(uv * 16.0, vec2<f32>(0.0), vec2<f32>(15.999));
    return floor(tp.y) * 16.0 + floor(tp.x);
}

fn emissive_boost(tile: f32) -> f32 {
    if (abs(tile - 147.0) < 0.5 || abs(tile - 159.0) < 0.5 || abs(tile - 206.0) < 0.5
        || abs(tile - 176.0) < 0.5 || abs(tile - 153.0) < 0.5) {
        return 1.0;
    }
    if (abs(tile - 252.0) < 0.5 || abs(tile - 146.0) < 0.5 || abs(tile - 142.0) < 0.5) {
        return 0.6;
    }
    return 0.0;
}

fn glossy_of(tile: f32) -> f32 {
    if (abs(tile - 19.0) < 0.5) { return 0.9; }   // ice
    if (abs(tile - 17.0) < 0.5) { return 0.8; }   // glass
    if (abs(tile - 205.0) < 0.5) { return 0.55; } // prismarine
    if (abs(tile - 204.0) < 0.5 || abs(tile - 203.0) < 0.5) { return 0.75; } // crystals
    if (abs(tile - 81.0) < 0.5) { return 0.85; }  // gold block
    if (abs(tile - 119.0) < 0.5) { return 0.7; }  // rails
    return 0.0;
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
    let texel = 1.0 / 1024.0;
    let depth = ndc.z - 0.0012;
    // 2x2 PCF with bilinear compare filtering: four taps give a soft edge at a quarter of the cost
    var lit = 0.0;
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(-0.5, -0.5) * texel, depth);
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(0.5, -0.5) * texel, depth);
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(-0.5, 0.5) * texel, depth);
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(0.5, 0.5) * texel, depth);
    lit = lit * 0.25;
    let fade = smoothstep(0.03, 0.18, g.sun_dir.y);
    return mix(1.0, lit, fade);
}

/// Seasonal foliage tint: grass, tall plants and tree leaves shift with the season.
/// Spring = fresh light green, Summer = deep green, Autumn = amber/red leaves, Winter = frosted
/// pale foliage. Grass-side tiles only tint the green fringe, never the dirt below it.
fn season_tint(tile: f32, base: vec3<f32>) -> vec3<f32> {
    let s = floor(g.season.x + 0.5);
    let p = clamp(g.season.y, 0.0, 1.0);
    let is_grass = abs(tile) < 0.5 || abs(tile - 1.0) < 0.5;
    let is_leaf = abs(tile - 11.0) < 0.5 || abs(tile - 15.0) < 0.5 || abs(tile - 72.0) < 0.5
        || abs(tile - 75.0) < 0.5 || abs(tile - 76.0) < 0.5 || abs(tile - 246.0) < 0.5;
    let is_plant = is_grass || abs(tile - 33.0) < 0.5 || abs(tile - 78.0) < 0.5;
    if (!is_grass && !is_leaf && !is_plant) {
        return base;
    }
    var mask = 1.0;
    if (abs(tile - 1.0) < 0.5) {
        // grass side: only green fringe pixels, leave the dirt brown
        mask = smoothstep(0.0, 0.09, base.g - base.r);
    }
    let luma = dot(base, vec3<f32>(0.299, 0.587, 0.114));
    var tinted = base;
    if (s < 0.5) {
        // spring: fresh light green, slightly brighter late in the season
        tinted = base * vec3<f32>(1.07, 1.10, 0.93 + 0.05 * p);
    } else if (s < 1.5) {
        // summer: deep saturated green
        tinted = base * vec3<f32>(1.04, 1.02, 0.88);
    } else if (s < 2.5) {
        // autumn: foliage turns amber/red, stronger on leaves than grass
        if (abs(tile - 72.0) < 0.5) {
            tinted = base * vec3<f32>(1.08, 0.95, 0.88);
        } else {
            let autumn = luma * vec3<f32>(1.42, 0.78, 0.28);
            let k = select(0.42, 0.72, is_leaf);
            tinted = mix(base, autumn, k * (0.75 + 0.25 * p));
        }
    } else {
        // winter: frosted pale foliage and snow-dusted grass
        if (abs(tile - 72.0) < 0.5) {
            tinted = base * vec3<f32>(0.92, 0.96, 1.04);
        } else {
            let frost = luma * vec3<f32>(0.90, 0.98, 1.08) + vec3<f32>(0.06, 0.08, 0.10);
            tinted = mix(base, frost, select(0.42, 0.62, is_leaf));
            tinted = mix(tinted, vec3<f32>(0.90, 0.94, 0.98), 0.14);
        }
    }
    return mix(base, tinted, mask);
}

/// Luminance of one exact atlas texel (nearest sampler, explicit LOD so it is safe in
/// non-uniform control flow). Used by the bump-relief pass.
fn texel_luma(uv_center: vec2<f32>) -> f32 {
    let tx = textureSampleLevel(atlas, atlas_sampler, uv_center, 0.0).rgb;
    return dot(tx, vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fs_opaque(i: VOut) -> @location(0) vec4<f32> {
    // face normal from screen-space derivatives, computed before the alpha discard so the
    // derivatives stay in uniform control flow. Shared by bump relief and glossy blocks.
    let cross_n = cross(dpdx(i.world), dpdy(i.world));
    let c_sample = textureSample(atlas, atlas_sampler, i.uv);
    if (c_sample.a < 0.5) {
        discard;
    }
    let tile = tile_of(i.uv);
    let c = vec4<f32>(season_tint(tile, c_sample.rgb), c_sample.a);
    let view_dir = normalize(g.cam_pos.xyz - i.world);
    var face_n = vec3<f32>(0.0, 1.0, 0.0);
    let nlen = length(cross_n);
    if (nlen > 1e-5) {
        face_n = cross_n / nlen;
        if (dot(face_n, view_dir) < 0.0) { face_n = -face_n; }
    }
    let daylight = g.params.w;
    let t = g.params.x;
    let sky = select(clamp(i.sky, 0.0, 1.0), select(0.72, 1.0, g.dim.x > 2.5), g.dim.x > 0.5);
    let blk = clamp(i.blk, 0.0, 1.0);
    let sun_y = g.sun_dir.y;
    let sunset = smoothstep(-0.25, 0.05, sun_y) * smoothstep(0.35, 0.02, sun_y);

    // ---- sky light (sky level 0..15 baked into the vertex, 15 = open sky) ----
    let sh = sun_shadow(i.world, 0.055);
    let amb = 0.14 + 0.86 * daylight;
    var sky_rgb = c.rgb * i.light * (sky * amb + 0.03);
    // night ambient leans cool blue, daytime keeps the neutral texture colours
    let night_k = smoothstep(0.55, 0.05, daylight);
    sky_rgb *= mix(vec3<f32>(1.0), vec3<f32>(0.78, 0.86, 1.12), night_k * 0.55);
    // sun shadow map: soft PCF shadows from terrain, trees, structures and mobs
    sky_rgb *= mix(0.42, 1.0, sh);
    // warm sunrise / sunset light on lit faces
    let warm = vec3<f32>(1.20, 0.88, 0.66);
    sky_rgb *= mix(vec3<f32>(1.0), warm, sunset * 0.6 * clamp(i.light, 0.0, 1.0));
    // drifting cloud shadows that follow the sky clouds
    let cloud_w = daylight * sh * max(sky, 0.15);
    if (cloud_w > 0.02 && g.dim.x < 0.5) {
        let n = cloud_fbm((i.world.xz + vec2<f32>(t * 1.4, t * 0.5)) * 0.006);
        let cloud_shadow = smoothstep(0.48, 0.68, n);
        sky_rgb *= mix(1.0, mix(1.0, 0.66, cloud_shadow), cloud_w);
    }

    // ---- block light (torches, glow mushrooms): warm, steady, ignored by sun and clouds ----
    var blk_rgb = vec3<f32>(0.0);
    if (blk > 0.004) {
        let flicker = 0.93 + 0.07 * sin(t * 9.0 + i.world.x * 3.1 + i.world.z * 2.7);
        let torch_l = blk * blk * flicker;
        blk_rgb = c.rgb * i.light * torch_l * vec3<f32>(1.18, 0.90, 0.62) * 1.15;
    }
    var col = sky_rgb + blk_rgb;
    // hand-held lantern: warm local light around the player
    if (g.dim.w > 0.01) {
        let ld = distance(i.world, g.cam_pos.xyz);
        let att = clamp(1.0 - ld / 14.0, 0.0, 1.0);
        let fl = 0.92 + 0.08 * sin(t * 11.0 + i.world.x * 2.3 + i.world.z * 1.7);
        col += c.rgb * i.light * att * att * g.dim.w * fl * vec3<f32>(1.18, 0.92, 0.64) * 1.15;
    }

    // glowing blocks keep a readable self-lit colour even in dark caves / at night
    let em = emissive_boost(tile);
    if (em > 0.01) {
        let pulse = 0.9 + 0.1 * sin(t * (2.2 + em) + i.world.x * 1.7 + i.world.y * 2.1 + i.world.z * 1.3);
        col += c.rgb * em * 0.20 * pulse;
        col = max(col, c.rgb * em * 0.36 * pulse);
    }

    // glossy blocks: real specular highlights and crystal shimmer using the face normal
    // recovered from screen-space derivatives of the world position
    let gl = glossy_of(tile);
    let wet_top = g.dim.y > 0.05 && g.dim.x < 0.5;
    if (gl > 0.01 || wet_top) {
        let n = face_n;
        if (nlen > 1e-5) {
            let hv = normalize(normalize(g.sun_dir.xyz) + view_dir);
            let ndh = max(dot(n, hv), 0.0);
            if (gl > 0.01) {
                let spec = pow(ndh, 48.0) * 0.32 * daylight * sh;
                let fres = pow(1.0 - clamp(dot(n, view_dir), 0.0, 1.0), 3.0) * 0.14;
                col += (vec3<f32>(1.0, 0.97, 0.9) * spec
                    + mix(c.rgb, vec3<f32>(0.75, 0.85, 1.0), 0.4) * fres) * gl;
                if (abs(tile - 204.0) < 0.5 || abs(tile - 203.0) < 0.5) {
                    let sp = hash21(floor(i.world.xz * 9.0) + vec2<f32>(floor(i.world.y * 9.0) * 1.7, 3.1));
                    let tw = pow(max(sin(t * 2.5 + sp * 40.0), 0.0), 12.0);
                    col += vec3<f32>(0.75, 0.55, 1.0) * tw * 0.11 * (0.4 + 0.6 * daylight);
                }
            }
            if (wet_top) {
                let wet = smoothstep(0.55, 0.95, n.y) * g.dim.y;
                let ws = pow(ndh, 32.0) * 0.18 * daylight * sh;
                col += vec3<f32>(0.55, 0.65, 0.8) * ws * wet * 0.6
                    + vec3<f32>(0.02, 0.025, 0.035) * wet * 0.5;
            }
        }
    }

    // texture-derived bump relief: neighbour luminance inside the SAME atlas tile gives a tiny
    // height field that perturbs the face normal, so cracks, mortar and ore flecks catch the
    // light. High preset only; glass, crystals and portals stay perfectly flat.
    if (g.screen.w > 0.5 && gl < 0.01 && em < 0.01
        && abs(tile - 17.0) > 0.5 && abs(tile - 252.0) > 0.5) {
        let origin = floor(i.uv * 16.0) * 16.0;
        let luv = i.uv * 256.0 - origin;
        let ctr = clamp(vec2<f32>(floor(luv.x) + 0.5, floor(luv.y) + 0.5), vec2<f32>(0.5), vec2<f32>(15.5));
        let offs = array<vec2<f32>, 5>(
            vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0),
            vec2<f32>(0.0, -1.0), vec2<f32>(0.0, 1.0),
            vec2<f32>(0.0, 0.0));
        var hh: array<f32, 5>;
        for (var k = 0; k < 5; k = k + 1) {
            let q = clamp(ctr + offs[k], vec2<f32>(0.5), vec2<f32>(15.5));
            hh[k] = texel_luma((origin + q) * 0.00390625);
        }
        let dhdu = hh[1] - hh[0];
        let dhdv = hh[3] - hh[2];
        // texture U/V -> world tangent basis (matches the mesh UV layout per face)
        var bt = vec3<f32>(1.0, 0.0, 0.0);
        var bb = vec3<f32>(0.0, 0.0, 1.0);
        if (abs(face_n.y) > 0.5) {
            if (face_n.y > 0.0) {
                bt = vec3<f32>(1.0, 0.0, 0.0);
                bb = vec3<f32>(0.0, 0.0, 1.0);
            } else {
                bt = vec3<f32>(0.0, 0.0, 1.0);
                bb = vec3<f32>(1.0, 0.0, 0.0);
            }
        } else if (abs(face_n.x) > 0.5) {
            bt = vec3<f32>(0.0, 0.0, select(-1.0, 1.0, face_n.x > 0.0));
            bb = vec3<f32>(0.0, -1.0, 0.0);
        } else {
            bt = vec3<f32>(select(1.0, -1.0, face_n.z > 0.0), 0.0, 0.0);
            bb = vec3<f32>(0.0, -1.0, 0.0);
        }
        let slope = bt * dhdu + bb * dhdv;
        let bn = normalize(face_n - slope * 3.5);
        let ldir = normalize(mix(normalize(g.sun_dir.xyz), vec3<f32>(0.35, 0.85, 0.40), 0.55));
        let bump = clamp(dot(bn - face_n, ldir), -0.6, 0.6);
        let crev = clamp((hh[4] - (hh[0] + hh[1] + hh[2] + hh[3]) * 0.25) * 2.5, -0.10, 0.10);
        col *= 1.0 + bump * 0.50 * (0.35 + 0.65 * sh) * (0.35 + 0.65 * daylight) + crev * 0.5;
    }

    // subtle per-block tint so neighbouring copies of the same tile don't look stamped
    if (gl < 0.01 && em < 0.01 && abs(tile - 17.0) > 0.5 && abs(tile - 252.0) > 0.5) {
        let bc = floor(i.world - face_n * 0.05);
        let bh = hash21(bc.xz + vec2<f32>(bc.y * 1.37, bc.y * 2.11));
        col *= 0.955 + bh * 0.09;
    }

    let d = distance(i.world, g.cam_pos.xyz);
    col = mix(col, g.fog_color.rgb, fog_amount(d));
    return vec4<f32>(soft_knee(col), 1.0);
}

/// Crisp texel lookup in the atlas water tile (tile 16 = col 0, row 1 of the 16x16 grid).
/// Sampling texel centres keeps the 16x16 pixel pattern sharp even with a linear sampler.
fn water_texel(ix: f32, iy: f32) -> vec3<f32> {
    // snap to whole texels FIRST: fractional coordinates would slide the UV across the tile
    // edge and the linear sampler would bleed in the neighbouring atlas tiles (grid seams)
    let fx = floor(ix);
    let fy = floor(iy);
    let tx = fx - 16.0 * floor(fx * 0.0625);
    let ty = fy - 16.0 * floor(fy * 0.0625);
    let uv = vec2<f32>(tx + 0.5, 16.0 + ty + 0.5) * 0.00390625;
    return textureSampleLevel(atlas, atlas_sampler, uv, 0.0).rgb;
}

@fragment
fn fs_water(i: VOut) -> @location(0) vec4<f32> {
    let t = g.params.x;
    let daylight = g.params.w;
    let p = i.world.xz;

    // Minecraft-style water: the pixel water tile (4 texels per block, 6 fps steps like
    // hand-drawn animation frames). Near the viewer the tile scrolls across the surface; past
    // ~55 blocks it fades into a flat blue with slow world-space swells, so a big ocean has no
    // shimmering mosaic or visible tile repetition.
    let k = floor(t * 6.0);
    let d = distance(i.world, g.cam_pos.xyz);
    let detail = 1.0 - smoothstep(10.0, 55.0, d);
    let swell = sin(p.x * 0.11 + p.y * 0.07 + t * 0.55) * 0.5 + 0.5;
    let flat = mix(vec3<f32>(0.15, 0.38, 0.74), vec3<f32>(0.19, 0.44, 0.80), swell);
    var col = flat;
    var la = 0.5;
    if (detail > 0.01) {
        let a = water_texel(p.x * 4.0 + k, p.y * 4.0 + k);
        la = (a.r + a.g + a.b) * 0.3333;
        col = mix(flat, a * 1.12, detail * 0.75);
    }

    // lighting: day/night scaled by the sky light at the surface, plus warm block light;
    // sun shadow map, warm sunset tint
    let sky_l = clamp(i.sky, 0.0, 1.0);
    let blk_l = clamp(i.blk, 0.0, 1.0);
    col *= (0.30 + 0.76 * daylight) * (0.06 + 0.94 * sky_l) + blk_l * blk_l * vec3<f32>(1.05, 0.82, 0.58) * 0.8;
    let wsh = sun_shadow(i.world, 0.04);
    col *= mix(0.5, 1.0, wsh);
    if (g.dim.w > 0.01) {
        let ld = distance(i.world, g.cam_pos.xyz);
        let att = clamp(1.0 - ld / 14.0, 0.0, 1.0);
        col += col * att * att * g.dim.w * 0.8 * vec3<f32>(1.18, 0.92, 0.64);
    }
    let sun_y = g.sun_dir.y;
    let sunset = smoothstep(-0.25, 0.05, sun_y) * smoothstep(0.35, 0.02, sun_y);
    col *= mix(vec3<f32>(1.0), vec3<f32>(1.14, 0.84, 0.68), sunset * 0.55);

    // view dependent sky reflection, deep blue so grazing angles stay water-coloured
    let view = normalize(g.cam_pos.xyz - i.world);
    let fres = pow(1.0 - clamp(view.y, 0.0, 1.0), 4.0);
    let sky_day = vec3<f32>(0.30, 0.52, 0.88);
    let sky_night = vec3<f32>(0.035, 0.05, 0.11);
    let sky_col = mix(sky_night, sky_day, daylight);
    let refl = mix(sky_col, vec3<f32>(0.95, 0.55, 0.36), sunset * 0.5);
    col = mix(col, refl, fres * 0.35);

    // sparse sparkles where a second, slower wave layer is also bright, plus a faint pixel
    // sun highlight; both only near the viewer (they fade with the pixel detail)
    if (detail > 0.01) {
        let b = water_texel(p.x * 5.0 - k + 5.0, p.y * 5.0 + floor(k * 0.5) + 3.0);
        let lb = (b.r + b.g + b.b) * 0.3333;
        let both = smoothstep(0.56, 0.66, la) * smoothstep(0.56, 0.66, lb);
        let tw = 0.55 + 0.45 * sin(t * 2.6 + p.x * 6.0 + p.y * 4.0);
        let nx = (la - 0.46) * 1.4;
        let nz = (lb - 0.46) * 1.4;
        let n = normalize(vec3<f32>(nx, 1.0, nz));
        let h = normalize(normalize(g.sun_dir.xyz) + view);
        let spec = pow(max(dot(n, h), 0.0), 64.0) * 0.25;
        let lit = (spec * 0.38 + both * tw * 0.24) * daylight * wsh * detail;
        col += vec3<f32>(1.0, 0.96, 0.86) * lit;
    }

    // rain ripples: expanding rings on the surface while it rains
    if (g.dim.y > 0.05 && g.dim.x < 0.5) {
        let rp = floor(p * 1.5);
        let rnd = hash21(rp);
        let cp = fract(p * 1.5) - vec2<f32>(0.5);
        let ring_s = sin(length(cp) * 14.0 - t * 5.0 + rnd * 6.0);
        let ring = smoothstep(0.86, 0.98, ring_s) * smoothstep(0.45, 0.0, length(cp)) * g.dim.y;
        col += vec3<f32>(0.55, 0.68, 0.8) * ring * 0.18 * (0.4 + 0.6 * daylight);
    }

    col = mix(col, g.fog_color.rgb, fog_amount(d));
    // clear enough to see the bottom tinted blue when looking straight down, opaque at grazing angles
    let alpha = mix(0.62, 0.88, fres);
    return vec4<f32>(soft_knee(col), alpha);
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
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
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
    for (var i = 0; i < 3; i = i + 1) {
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
    if (g.dim.x > 1.5 && g.dim.x < 2.5) {
        // the End: deep violet void with drifting nebula and cold stars
        let h = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
        let low = vec3<f32>(0.035, 0.015, 0.065);
        let high = vec3<f32>(0.012, 0.006, 0.028);
        var col_e = mix(low, high, smoothstep(0.1, 0.9, h));
        let n = fbm(dir.xz * 6.0 + vec2<f32>(dir.y * 3.0, time * 0.02));
        let neb = smoothstep(0.42, 0.78, n);
        col_e += vec3<f32>(0.16, 0.06, 0.30) * neb * (0.5 + 0.5 * sin(time * 0.15 + n * 8.0));
        col_e += vec3<f32>(0.12, 0.30, 0.32)
            * pow(max(dot(dir, normalize(vec3<f32>(-0.3, 0.4, 0.8))), 0.0), 4.0) * 0.25;
        let cell_e = floor(dir * 260.0);
        let he = hash31(cell_e);
        if (he > 0.994) {
            col_e += vec3<f32>(0.75, 0.65, 1.0)
                * (0.5 + 0.5 * sin(time * 1.6 + he * 700.0)) * smoothstep(0.02, 0.3, dir.y);
        }
        return vec4<f32>(col_e, 1.0);
    }
    if (g.dim.x > 0.5 && g.dim.x < 1.5) {
        // the Nether: dark crimson haze, no sun, moon, stars or clouds
        let h = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
        let low = vec3<f32>(0.34, 0.08, 0.04);
        let high = vec3<f32>(0.10, 0.02, 0.02);
        let waves = 0.5 + 0.5 * sin(dir.x * 9.0 + time * 0.4 + dir.z * 7.0);
        var haze = mix(low, high, smoothstep(0.15, 0.85, h));
        haze += vec3<f32>(0.07, 0.02, 0.01) * waves;
        return vec4<f32>(haze, 1.0);
    }

    var col = sky_tint(sun_y, day, dir.y);
    // the Aether: bright cerulean sky with a soft golden veil
    if (g.dim.x > 2.5) {
        col = mix(col, vec3<f32>(0.58, 0.80, 1.0), 0.22);
        col = mix(col, vec3<f32>(1.0, 0.92, 0.72), smoothstep(0.35, 0.0, abs(dir.y)) * 0.18);
    }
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

    // aurora ribbons on quiet nights (high-quality post fx flag in g.screen.w)
    if (g.screen.w > 0.5 && day < 0.32 && dir.y > 0.04) {
        let night_vis = (1.0 - smoothstep(0.0, 0.32, day)) * smoothstep(0.04, 0.25, dir.y);
        let p = dir.xz / (dir.y + 0.25);
        let band = sin(p.x * 1.4 + p.y * 0.7 + time * 0.08 + sin(p.y * 1.7 + time * 0.05) * 1.6);
        let curtain = smoothstep(0.35, 0.95, band) * (0.6 + 0.4 * sin(p.y * 5.0 + time * 0.35));
        let fine = 0.55 + 0.45 * vnoise(vec2<f32>(p.x * 4.0 + time * 0.06, p.y * 0.6));
        let aur = curtain * fine * night_vis;
        let acol = mix(vec3<f32>(0.15, 0.95, 0.55), vec3<f32>(0.35, 0.45, 0.95),
            smoothstep(-0.2, 0.8, p.y));
        col += acol * aur * 0.35;
    }

    // sun
    let sd = dot(dir, sun);
    let sun_disc = smoothstep(0.99915, 0.99955, sd);
    let sun_glow = pow(max(sd, 0.0), 180.0) * 0.34 + pow(max(sd, 0.0), 16.0) * 0.07 + pow(max(sd, 0.0), 4.0) * 0.03;
    col += vec3<f32>(1.0, 0.86, 0.55) * sun_glow * (0.35 + 0.65 * day);
    col = mix(col, vec3<f32>(0.96, 0.90, 0.72), sun_disc * smoothstep(-0.1, 0.02, sun_y) * 0.92);

    // moon (opposite the sun), with a soft crescent shadow
    let md = dot(dir, -sun);
    let moon_disc = smoothstep(0.9993, 0.9996, md);
    col += vec3<f32>(0.55, 0.65, 0.85) * pow(max(md, 0.0), 300.0) * 0.3 * (1.0 - day * 0.8);
    let moon_col = vec3<f32>(0.82, 0.86, 0.95) * (0.55 + 0.45 * smoothstep(-0.3, 0.3, dir.y));
    col = mix(col, moon_col, moon_disc * (1.0 - day * 0.85));

    // clouds: layered at two altitudes with sun-side shading and a silver lining
    if (dir.y > 0.02) {
        let cloud_y = 132.0;
        let tc = (cloud_y - g.cam_pos.y) / dir.y;
        if (tc > 0.0) {
            let pos = g.cam_pos.xz + dir.xz * tc + vec2<f32>(time * 1.4, time * 0.5);
            let n = fbm(pos * 0.006);
            let cover = smoothstep(0.50, 0.70, n);
            // compare density toward the sun to give the cloud volume
            let sun_xz = g.sun_dir.xz + vec2<f32>(0.0001, 0.0001);
            let n_sun = fbm((pos + normalize(sun_xz) * 6.0) * 0.006);
            let edge = clamp((n - n_sun) * 6.0 + 0.5, 0.0, 1.0);
            let fade = exp(-tc * 0.00045) * smoothstep(0.02, 0.12, dir.y);
            let a = cover * fade * 0.86;
            var cloud_col = mix(vec3<f32>(0.10, 0.11, 0.16), vec3<f32>(1.0, 1.0, 1.0), day);
            cloud_col = mix(cloud_col, vec3<f32>(1.0, 0.68, 0.50), sunset * 0.7);
            let shade = 0.72 + 0.28 * edge;
            let lining = pow(clamp(1.0 - abs(dot(dir, sun)), 0.0, 1.0), 10.0) * cover;
            cloud_col += vec3<f32>(1.0, 0.9, 0.75) * lining * (0.10 + 0.22 * day);
            col = mix(col, cloud_col * shade, a);

            // high cirrus veil (second layer, faster drift, thin and bright)
            let tc2 = (196.0 - g.cam_pos.y) / dir.y;
            if (tc2 > 0.0) {
                let p2 = (g.cam_pos.xz + dir.xz * tc2) * 0.0022 + vec2<f32>(time * 2.6, time * 0.9);
                let n2 = fbm(p2);
                let wisp = smoothstep(0.54, 0.78, n2) * 0.28 * exp(-tc2 * 0.00028) * smoothstep(0.03, 0.16, dir.y);
                let c2 = mix(vec3<f32>(0.18, 0.20, 0.28), vec3<f32>(0.95, 0.97, 1.0), day);
                col = mix(col, c2, wisp);
            }
        }
    }

    // overcast weather: grey sky and lightning flashes
    let over = smoothstep(0.02, 0.6, g.dim.y);
    if (over > 0.001) {
        let grey = mix(vec3<f32>(0.13, 0.15, 0.19), vec3<f32>(0.40, 0.44, 0.52), clamp(day * (1.0 - 0.35 * g.dim.y), 0.0, 1.0));
        col = mix(col, grey, over * 0.78);
    }
    col += vec3<f32>(0.72, 0.78, 0.94) * g.dim.z * 0.55;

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
    shadow_vp: mat4x4<f32>,
    dim: vec4<f32>,
    shader0: vec4<f32>,
    shader1: vec4<f32>,
    shader2: vec4<f32>,
    season: vec4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var scene_tex: texture_2d<f32>;
@group(1) @binding(1) var scene_sampler: sampler;
@group(1) @binding(2) var bloom_tex: texture_2d<f32>;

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
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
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
    col *= clamp(g.shader1.x, 0.2, 3.0);
    if (underwater > 0.5) {
        col = mix(col, col * vec3<f32>(0.55, 0.86, 1.15) + vec3<f32>(0.0, 0.02, 0.07), 0.7);
        // animated caustic light patterns on the underwater view
        let uv2 = uv * vec2<f32>(max(g.screen.x, 1.0) / max(g.screen.y, 1.0), 1.0) * 7.0;
        let n1 = vnoise(uv2 + vec2<f32>(t * 0.6, t * 0.4));
        let n2 = vnoise(uv2 * 1.9 - vec2<f32>(t * 0.5, -t * 0.7));
        let caust = pow(clamp(n1 * n2 * 2.4, 0.0, 1.0), 3.0);
        col += vec3<f32>(0.35, 0.65, 0.85) * caust * 0.12 * (0.4 + 0.6 * clamp(g.params.w, 0.0, 1.0))
            * clamp(g.shader2.x, 0.0, 2.5);
    }
    // night vision potion: brighten the whole frame softly (g.screen.z)
    if (g.screen.z > 0.01) {
        col = mix(col, col * 1.65 + vec3<f32>(0.045, 0.055, 0.07), clamp(g.screen.z, 0.0, 1.0) * 0.85);
    }
    // bloom: full half-res blurred chain when fancy FX are enabled (g.screen.w), otherwise
    // the cheap in-shader ring gather
    let texel = vec2<f32>(1.0 / max(g.screen.x, 1.0), 1.0 / max(g.screen.y, 1.0));
    let quality = clamp(g.screen.w, 0.0, 1.0);
    let bm = clamp(g.shader0.x, 0.0, 2.5);
    if (quality > 0.5) {
        let b0 = textureSample(bloom_tex, scene_sampler, uv).rgb;
        let b1 = (textureSample(bloom_tex, scene_sampler, uv + vec2<f32>(3.0, 2.0) * texel).rgb
            + textureSample(bloom_tex, scene_sampler, uv - vec2<f32>(2.0, 3.0) * texel).rgb) * 0.5;
        let bl = min(b0 * 0.55 + b1 * 0.35, vec3<f32>(0.55));
        // roll bloom off where the pixel is already bright so the sun never clips to flat white
        let base_lum = dot(col, vec3<f32>(0.299, 0.587, 0.114));
        col = min(col + bl * (0.38 * (1.0 - 0.55 * clamp(base_lum, 0.0, 1.0))) * bm, vec3<f32>(1.0));
    } else {
        var bloom = vec3<f32>(0.0);
        for (var k = 0; k < 6; k = k + 1) {
            let a = f32(k) * 1.047198 + 0.3;
            let rad = 3.2 + f32(k % 2) * 3.8;
            let o = vec2<f32>(cos(a), sin(a)) * rad * texel * 1.6;
            let s = textureSample(scene_tex, scene_sampler, uv + o).rgb;
            let lum = dot(s, vec3<f32>(0.299, 0.587, 0.114));
            bloom += s * smoothstep(0.80, 1.08, lum);
        }
        bloom /= 6.0;
        col = min(col + bloom * 0.26 * bm, vec3<f32>(1.0));
    }

    // screen-space sun shafts: march from the fragment toward the sun's screen position and
    // gather bright sky/sun samples for warm volumetric light
    let gm = clamp(g.shader0.y, 0.0, 2.5);
    if (quality > 0.5 && gm > 0.01 && g.fx.x < 0.5) {
        let sun_w = normalize(g.sun_dir.xyz);
        let sun_world = g.cam_pos.xyz + sun_w * 400.0;
        let sc = g.view_proj * vec4<f32>(sun_world, 1.0);
        if (sc.w > 0.001) {
            let su = sc.xy / sc.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
            let vis_sun = smoothstep(0.0, 0.12, sun_w.y) * clamp(g.params.w, 0.0, 1.0);
            if (vis_sun > 0.01 && su.x > -0.35 && su.x < 1.35 && su.y > -0.35 && su.y < 1.35) {
                let delta = (su - uv) / 12.0;
                var acc = vec3<f32>(0.0);
                var wsum = 0.0;
                var pp = uv;
                for (var k = 0; k < 12; k = k + 1) {
                    pp += delta;
                    let s = textureSample(scene_tex, scene_sampler, clamp(pp, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
                    let lm = dot(s, vec3<f32>(0.299, 0.587, 0.114));
                    let w = smoothstep(0.78, 1.05, lm) * (1.0 - f32(k) / 14.0);
                    acc += min(s, vec3<f32>(0.85)) * w;
                    wsum += w;
                }
                let aspect = max(g.screen.x, 1.0) / max(g.screen.y, 1.0);
                let duv = su - uv;
                let distn = length(vec2<f32>(duv.x * aspect, duv.y));
                let near_sun = 1.0 - smoothstep(0.04, 0.45, distn);
                let base_lum = dot(col, vec3<f32>(0.299, 0.587, 0.114));
                let sun_fade = 1.0 - 0.6 * clamp(base_lum, 0.0, 1.0);
                col += (acc * (0.9 / max(wsum, 1.0)) * 0.15 * near_sun
                    + vec3<f32>(1.0, 0.86, 0.62) * vis_sun * near_sun * 0.018) * sun_fade * gm;
            }
        }
    }
    // unsharp mask for crisper pixels
    let blur = (textureSample(scene_tex, scene_sampler, uv + vec2<f32>(texel.x, 0.0)).rgb
        + textureSample(scene_tex, scene_sampler, uv - vec2<f32>(texel.x, 0.0)).rgb
        + textureSample(scene_tex, scene_sampler, uv + vec2<f32>(0.0, texel.y)).rgb
        + textureSample(scene_tex, scene_sampler, uv - vec2<f32>(0.0, texel.y)).rgb) * 0.25;
    col = clamp(col + (col - blur) * 0.30 * clamp(g.shader1.w, 0.0, 3.0), vec3<f32>(0.0), vec3<f32>(1.0));
    // saturation + gentle contrast
    let lum = dot(col, vec3<f32>(0.299, 0.587, 0.114));
    col = mix(vec3<f32>(lum), col, clamp(g.shader0.z, 0.0, 2.5));
    let con = clamp(g.shader0.w, 0.0, 2.5);
    col = clamp((col - vec3<f32>(0.5)) * con + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    // warm days, cool nights
    col *= mix(vec3<f32>(0.93, 0.97, 1.07), vec3<f32>(1.03, 1.0, 0.96), g.params.w);
    // shaderpack warmth: positive golden, negative cool blue
    let warmth = clamp(g.shader2.y, -1.0, 1.0);
    if (warmth > 0.001) {
        col *= mix(vec3<f32>(1.0), vec3<f32>(1.12, 1.0, 0.84), warmth);
    } else if (warmth < -0.001) {
        col *= mix(vec3<f32>(1.0), vec3<f32>(0.88, 0.98, 1.14), -warmth);
    }
    // gentle filmic tonemap (ACES fit) for richer highlights and contrast
    let film = clamp((col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    col = mix(col, film, 0.52);
    // subtle split toning: cool shadows, warm highlights
    let lum_s = dot(col, vec3<f32>(0.299, 0.587, 0.114));
    col += mix(vec3<f32>(-0.012, 0.002, 0.02), vec3<f32>(0.022, 0.012, -0.014), lum_s) * 0.7;
    // vignette
    let v = smoothstep(1.02, 0.38, length(d * vec2<f32>(1.08, 1.0)));
    col *= mix(1.0, mix(0.70, 1.0, v), clamp(g.shader1.y, 0.0, 2.0));
    // damage pulse from the edges
    let dmg = g.fx.y;
    col = mix(col, vec3<f32>(0.62, 0.04, 0.04), dmg * 0.45 * smoothstep(0.25, 0.9, length(d) * 1.35));
    // fade-in from black (entering gameplay, new world)
    col = mix(col, vec3<f32>(0.0), clamp(g.fx.z, 0.0, 1.0));
    // fine film grain
    let n = hash21(i.clip.xy + vec2<f32>(fract(t * 7.0) * 113.0, fract(t * 3.0) * 57.0));
    col += vec3<f32>((n - 0.5) * 0.018 * clamp(g.shader1.z, 0.0, 3.0));
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;




// Half-resolution bloom chain: bright-pass extract + separable 9-tap Gaussian blur (H/V).
pub const BLOOM_WGSL: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct BOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_bloom(@builtin(vertex_index) vi: u32) -> BOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = pts[vi];
    var o: BOut;
    o.clip = vec4<f32>(p, 0.0, 1.0);
    o.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return o;
}

@fragment
fn fs_bright(i: BOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, i.uv).rgb;
    let lum = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    let w = smoothstep(0.80, 1.08, lum);
    return vec4<f32>(min(c * w * 0.65, vec3<f32>(0.7)), 1.0);
}

@fragment
fn fs_blur_h(i: BOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(tex, 0));
    let d = vec2<f32>(1.0 / max(dims.x, 1.0), 0.0);
    let uv = i.uv;
    var s = textureSample(tex, samp, uv).rgb * 0.227027;
    s += (textureSample(tex, samp, uv + d * 1.384615).rgb + textureSample(tex, samp, uv - d * 1.384615).rgb) * 0.1945946;
    s += (textureSample(tex, samp, uv + d * 3.230769).rgb + textureSample(tex, samp, uv - d * 3.230769).rgb) * 0.1216216;
    s += (textureSample(tex, samp, uv + d * 5.076923).rgb + textureSample(tex, samp, uv - d * 5.076923).rgb) * 0.054054;
    s += (textureSample(tex, samp, uv + d * 6.923077).rgb + textureSample(tex, samp, uv - d * 6.923077).rgb) * 0.016216;
    return vec4<f32>(s, 1.0);
}

@fragment
fn fs_blur_v(i: BOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(tex, 0));
    let d = vec2<f32>(0.0, 1.0 / max(dims.y, 1.0));
    let uv = i.uv;
    var s = textureSample(tex, samp, uv).rgb * 0.227027;
    s += (textureSample(tex, samp, uv + d * 1.384615).rgb + textureSample(tex, samp, uv - d * 1.384615).rgb) * 0.1945946;
    s += (textureSample(tex, samp, uv + d * 3.230769).rgb + textureSample(tex, samp, uv - d * 3.230769).rgb) * 0.1216216;
    s += (textureSample(tex, samp, uv + d * 5.076923).rgb + textureSample(tex, samp, uv - d * 5.076923).rgb) * 0.054054;
    s += (textureSample(tex, samp, uv + d * 6.923077).rgb + textureSample(tex, samp, uv - d * 6.923077).rgb) * 0.016216;
    return vec4<f32>(s, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(name: &str, src: &str) {
        let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: WGSL parse error: {e}"));
        let mut validator = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
        validator.validate(&module).unwrap_or_else(|e| panic!("{name}: WGSL validation error: {e}"));
    }

    #[test]
    fn all_shader_modules_parse_and_validate() {
        let with_globals = |body: &str| format!("{}\n{}", GLOBALS_WGSL, body);
        validate("terrain", &with_globals(TERRAIN_WGSL));
        validate("sky", &with_globals(SKY_WGSL));
        validate("line", &with_globals(LINE_WGSL));
        validate("hud", &with_globals(HUD_WGSL));
        validate("post", POST_WGSL);
        validate("bloom", BLOOM_WGSL);
    }
}
