# Block graphics (bump relief + detailed tiles) — Spec

## Goal
Make ordinary blocks read with more depth and less stamp-like repetition without external
assets, new crates or new atlas tiles.

## Shader (src/shaders.rs, `fs_opaque`)
- Face normal recovered once at the top of the fragment (screen-space derivatives on
  `i.world`, before the alpha discard so derivatives stay in uniform control flow) and
  oriented toward the camera. Shared with the glossy/wet-block path (removed duplicate
  derivative code there).
- `texel_luma(uv)`: explicit-LOD lookup of exact texel luminance.
- Bump relief (only when `g.screen.w > 0.5`, i.e. fancy preset; skipped for glossy tiles,
  emissive tiles, glass tile 17, end portal tile 252):
  - Tile-local texel centre computed from `i.uv`; 5 luma taps (left/right/down/up/center)
    clamped to `[0.5, 15.5]` texels inside the tile so no neighbour-tile bleed.
  - `dhdu`, `dhdv` drive a slope vector; texture U/V mapped to world tangent basis from
    the mesh UV layout:
    - +Y: T=+X, B=+Z; -Y: T=+Z, B=+X;
    - ±X: T=(0,0,±1), B=(0,-1,0);
    - ±Z: T=(∓1,0,0), B=(0,-1,0).
  - Perturbed normal `normalize(face_n - slope*3.5)`; brightness delta from
    `dot(bn - face_n, ldir)` with `ldir = normalize(mix(normalize(sun_dir), (0.35,0.85,0.40), 0.55))`,
    scaled by shadow `sh` and daylight; plus small crevice term from centre-vs-neighbour
    luma. Multiplier clamped via bump [-0.6,0.6] / crevice [-0.10,0.10].
- Per-block tint variation: opaque non-glossy, non-emissive, non-glass, non-portal tiles
  multiply colour by `0.955 + hash21(block_cell)*0.09`, where `block_cell = floor(world -
  face_n*0.05)`.

## Atlas polish pass (src/atlas.rs, `polish_tiles`)
- `get` / `adjust` helpers.
- Stone: cracks + light/dark mineral specks.
- Cobble / bricks / stone bricks: top-left bevel highlight, bottom-right shadow along
  mortar; cracks on stone bricks.
- Dirt: hash-placed pebbles with shadow pixel.
- Grass top: blade lighten/darken pixels.
- Sand: soft sinusoidal wind ripples.
- Gravel: 2×2 pebble facets.
- Planks: plank edge bevel, grain streaks, nail heads.
- Log side: ridge highlights + knots; log top: pith and radial cracks.
- Ores (coal/iron/gold/diamond): nugget edge bevel against grey stone.
- Snow: sparse cool drift lines (stays white).
- Bedrock / netherrack / end stone: extra crevice/highlight pixels; netherrack embers.
- Obsidian: sparse purple glints.
- Called in `build_atlas` before `paint_player_tiles`; average colours preserved so the
  existing `key_tiles_have_expected_colours` test still passes.

## Acceptance
- `cargo build --release --offline` OK.
- `cargo test --release --offline`: 167 passed (includes WGSL validation test).
