# Graphics & Materials — Spec

## Atlas tiles (src/atlas.rs)
- Free gap tiles in the 16x16 atlas reused (no grid change): 58..63 and 91..95.
  - 58 COPPER_BLOCK, 59 OXIDIZED_COPPER, 60 BRONZE_BLOCK, 61 STEEL_BLOCK,
    62 MARBLE, 63 POLISHED_MARBLE, 91 SLATE, 92 POLISHED_SLATE, 93 CRYSTAL_BLOCK,
    94 GLOW_CRYSTAL, 95 DARK_GLASS.
- Painted in `build_atlas()` before `polish_tiles`: beveled metal plates with diagonal
  sheen/rivets/glints, mottled patina, veined marble, layered slate, faceted crystal,
  radial glowing crystal, framed dark glass. All 256 px fully opaque.
- Test `material_tiles_are_painted_and_distinct`.

## Blocks (src/block.rs)
- New ids 184..194 (11 material cubes), `BLOCK_COUNT = 195`, `MOD_BLOCK_BASE = 195`
  (mod slots 195..199). Each has `drop: self`, cube kind, appropriate hardness (metals 2.0-2.8,
  marble/slate 1.6-1.8, crystal 1.2, dark glass 0.5).
- `mesh.rs::light_emission`: GLOW_CRYSTAL = 13.

## Recipes (src/items.rs)
- Copper Block: 3x3 copper ingots.
- Oxidized Copper: copper block surrounded by 8 cave moss.
- Bronze Block: 2x2 `CI/IC` (copper ingots + iron ingots).
- Steel Block: 3x3 iron ingots.
- Marble: 2x2 `QS/SQ` -> 2 (quartz + stone).
- Polished Marble: 2x2 marble -> 4.
- Slate: 2x2 `SC/CS` -> 2 (stone + coal).
- Polished Slate: 2x2 slate -> 4.
- Crystal Block: 2x2 `AG/GA` (amethyst shard + glass).
- Glow Crystal: 1x2 `TC` (redstone torch + crystal block).
- Dark Glass: 1x3 `GCG` -> 2 (glass, coal, glass).
- Test `material_blocks_recipes_drops_and_props` (names, placeable, recipes, drops,
  grid match for bronze, light emission).

## Worldgen (src/world.rs)
- `ores` vein array extended to 8 entries: `(MARBLE, 7 veins, size 7, y 18..86)`,
  `(SLATE, 8 veins, size 7, y 6..72)`; existing entries unchanged (same hash salts).
- Test `marble_and_slate_veins_generate_underground`.

## Shader material response (src/shaders.rs)
- `metal_of(tile) -> vec4(rgb tint, strength)`: gold block 81, copper 58, bronze 60,
  steel 61, oxidized copper 59, crystal block 93.
- `glossy_of`: added marble 62 (0.12), polished marble 63 (0.45), slate 91 (0.10),
  polished slate 92 (0.50), dark glass 95 (0.85); gold block moved to metal branch.
- `emissive_boost`: glow crystal 94 -> 1.0.
- `fs_opaque`: glossy branch condition includes `mt.a > 0.01`; metals get a colored
  specular (pow 80), warm sunset pickup, fresnel sky/env reflection; crystal block gets
  cyan twinkle sparkle.

## Sound (src/sound/bank.rs)
- `family_of`: COPPER_BLOCK/BRONZE_BLOCK -> Metal; OXIDIZED_COPPER/STEEL_BLOCK/MARBLE/
  POLISHED_MARBLE/SLATE/POLISHED_SLATE -> Stone; CRYSTAL_BLOCK/GLOW_CRYSTAL/DARK_GLASS -> Glass.

## Tests
- 210 passed at feature time; 211 after the quick-craft follow-up (`cargo test --release --offline`); smoke run OK (avg ~9.5 ms/frame on Intel UHD 730).
