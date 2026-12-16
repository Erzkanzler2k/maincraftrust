# Canyons, plateaus, mountains, islands, reefs, trenches & rock arches — Technical Spec

## Goals
Richer overworld relief: high snow-capped mountain ranges, terraced plateaus, winding dry
canyons with layered strata and stepped walls, ocean archipelagos, deep trenches and shallow
reefs, more expressive coastlines, and natural rock arches.

## ColumnInfo additions
`ColumnInfo` gains `canyon: f32`, `plateau: f32`, `ocean: OceanFeature (None|Reef|Trench)`,
`island: bool`, all derived deterministically from `(seed, x, z)`.

## Relief shaping (`World::column_info`)
- **Mountains**: ridged inland uplift `smoothstep(-0.05,0.35,cont) * smoothstep(0.05,0.45,range)
  * (5 + 30*peak^2)` added to base height before climate; peaks reach above the snow line;
  existing Mountains biome threshold (>86, mask>0.35) catches them. Generation: height > 98
  gets a 2-block SNOW cap, > 84 STONE, else grass.
- **Plateaus**: mask from low-frequency noise in Savanna/Desert/Badlands/Plains/Mountains;
  where mask > 0 and raw in (SEA+4, 88), height blends to 4-block terraces + 9 blocks.
- **Canyons** (`canyon_strength`): warped corridor noise (width 0.040) gives 0..1 strength;
  on non-Ocean/Beach/Swamp land with raw > SEA+10: depth 18..34, floor clamped to SEA+3,
  4-block stepped terraces blended by strength. Canyon columns get layered strata
  (`canyon_block`: stone/sandstone/gravel/terracotta bands, top occasionally gravel) for
  the top 44 blocks above the floor; badlands keeps its terracotta layers; trees skip canyon
  floors (canyon > 0.3).
- **Ocean**: for original Ocean columns (cont < -0.27): offshore islands (cont < -0.34,
  cluster noise > 0.22, arch noise smoothstep 0.30..0.48) lift terrain to SEA+2..SEA+11 and
  become land biome from temp/humid (or Beach at low height); otherwise trenches (noise
  smoothstep 0.30..0.55 subtracts up to 20 blocks, feature=Trench when > 0.5); shallow reef
  shelves (smoothstep 0.22..0.42 raise to about SEA-4..SEA-5.5, feature=Reef) still stay
  under water. Ocean/Beach classification updates accordingly.
- **Coastlines**: near-sea-level non-ocean/swamp columns get a biased shoreline ripple
  (`perlin*1.8 - 0.9`, weighted by proximity within 6 blocks of sea level) creating coves
  and spits without creating new dry land.
- **Generation surfaces**: Reef top = sand/gravel (sub sand); Trench top = gravel; island
  uses its assigned land biome surface; mountain snow caps as above.
- **Rock arches**: `rock_arch_site(gx,gz)` on 160-block cells (1/3 cells), suitable dry
  terrain (not Ocean/Beach/Swamp/canyon, 13x3 footprint heights within 6 of center);
  `build_rock_arch` builds a span-13, rise-5, 3-thick natural arch with two solid legs
  from ground to crown and a clear opening; palette depends on biome (sandstone/sand in
  desert, sandstone/terracotta in badlands, stone/cobble(+snow in cold/mountains), stone/
  mossy/cobble elsewhere). Placed via `place_new_structures` (padding 8).

## Compatibility
Save format unchanged (world edits are persisted; terrain is regenerated deterministically
from the seed). Existing saves load fine.

## Tests
- One test scans seeds for all features: canyon (deterministic `canyon_strength`, dry floor,
  layered strata top, tall wall nearby), plateau (flat/terraced top), peak (Mountains,
  height > 104, snow/rock top), island (land above sea with ocean neighbours), reef (water
  surface, sand/gravel bed), trench (deep, water surface, gravel bed), rock arch site
  (crown material, open passage under the arch, solid leg, > 60 arch blocks).
