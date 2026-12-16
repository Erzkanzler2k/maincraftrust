# Rivers & lakes — Technical Spec

## Generation model
- `World::river_strength(x, z) -> f32` (0..1): domain-warped 2-octave noise contour; influence is 1
  in the channel centre and falls smoothly to 0 at ±0.030 noise units, producing long winding
  corridors across the land.
- `column_info` height pipeline (after biome-specific shaping like swamps/badlands, before clamp):
  - Rivers: for land columns (not Ocean/Beach/Badlands, cont > -0.15, raw < 82) where
    river_strength > 0, lower height toward a river bed `SEA_LEVEL - 3.2 ± 1.2` (only lowers).
    Because height ends below SEA_LEVEL, the existing ocean water fill floods the channel to sea
    level automatically.
  - Lakes: lowland basins (not Ocean/Beach/Badlands, cont > -0.15, raw < 74): a warped low-freq
    noise + detail term, smoothed through `smoothstep(0.46, 0.66)`, lowers terrain to
    `SEA_LEVEL - 2.4 ± 0.8` (only lowers), forming inland lakes with soft shores.
- Chunk surface: inland submerged columns (height <= SEA_LEVEL, not Ocean/Beach biome) get a
  river/lake bed: rivers (river_strength > 0.35) mostly gravel with some sand; lakes mostly sand
  with some gravel; sub-layer gravel. Snowy/taiga keep their frozen ice cap as before.
- Rivers/lakes avoid high mountains (raw < 82), mesas, and oceans, and are deterministic per seed.
  Structure/village site checks already depend on column heights, so builds naturally avoid water.

## Tests
- Inland water columns (height <= SEA_LEVEL outside Ocean/Beach) exist on sampled grids and
  include both river corridors (river_strength > 0.5) and lakes (river_strength < 0.2).
- A generated chunk at a river column contains WATER at sea level with a solid river bed below.
- Determinism: column_info/river_strength return identical values on repeated calls.
- Existing geome/structure/biome tests stay green (site scans still find enough sites).
