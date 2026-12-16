# Graphics upgrade — Spec

## Bloom pipeline (wgpu)
- Renderer gains half-resolution Rgba8Unorm bloom targets A/B + `bloom_layout` (texture+sampler).
- BLOOM_WGSL: fullscreen triangle; fs_bright (luma smoothstep 0.60..0.95 threshold),
  fs_blur_h / fs_blur_v (9-tap gaussian, offsets 0/1.38/3.23/5.08/6.92 texels using
  textureDimensions).
- Renderer::new builds layout, targets, bind groups (scene_plain_bg, bloom_a/b_bg), three
  pipelines (bright, blur H, blur V), and scene_layout gets binding 2 (bloom texture);
  make_scene_bind_group takes bloom view. Resize recreates targets/bind groups.
- Each frame when fancy (preset >= 2): bright scene->A, H A->B, V B->A, H A->B, V B->A;
  post samples bloom_tex (group1 binding2) and composites when g.screen.w > 0.5, else
  legacy 6-tap in-shader bloom.
- Globals.screen.w = 1.0 when preset >= 2 (fancy FX), 0.0 otherwise. Globals.dim.x =
  1.0 Nether, 2.0 End, 0.0 overworld (sky shader distinguishes).

## Shader effects
- TERRAIN: tile index from atlas uv; emissive_boost (lava/glowstone/sea lantern/fire/lamp,
  portal/torch/glow mushroom) self-glow + pulse; glossy_of (ice/glass/prismarine/amethyst/
  geode/gold/rails) specular + fresnel + crystal shimmer using face normal from dpdx/dpdy;
  rain wet-top sheen; night blue ambient tint. Water: rain ripple rings via hash21 grid.
- SKY: End cosmic purple sky with nebula/stars (dim.x > 1.5), Nether haze unchanged
  (0.5..1.5); aurora ribbons at night gated by screen.w; two cloud layers (cumulus with
  sun-side density shading + silver lining, high cirrus veil).
- POST: underwater caustics (vnoise pattern); real bloom composite; screen-space god rays
  toward sun screen position (12 taps, warm halo, skips underwater/behind camera);
  split toning cool shadows / warm highlights.

## Ambient particles
- Particle gains `gravity: f32` (existing particles keep 16; snow 4; meteor 4).
- spawn_ambient_particles(dt) called with update_particles: rate ~0.075 s scaled by
  graphics_particles; palette by dimension / underwater / biome (CherryGrove petals,
  AutumnForest leaves, Snowy/Taiga/Glacier sparkles, Swamp/DarkForest fireflies at night or
  pollen by day, Moor, MushroomFields, CrystalFields, FlowerMeadow); bubbles underwater,
  embers in Nether, violet motes in End. Spawns in AIR within 2.5..14.5 blocks, cap same as
  particle budget.
