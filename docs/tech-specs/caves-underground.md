# Caves & underground — Technical Spec

## Ravines (surface-opening deep fissures)
- `World::ravine_strength(x,z)` — narrow warped corridor (width 0.016) on a separate noise path.
- In `column_info` (only when `canyon <= 0.05`, land/non-Swamp, raw > SEA+8): depth 26..46,
  floor clamped to y>=10, height blended to 2-block stepped terraces; `ColumnInfo.ravine`
  stores 0..1 strength.
- Generation: ravine columns use layered rock strata (`canyon_block`: stone/sandstone/gravel/
  terracotta, top sometimes gravel) for the top 44 blocks; cliffs are layered. Surface water
  fill is skipped for ravine columns (`ravine >= 0.25`) so fissures stay open.
- Bottom lava stream: when `ravine > 0.4` and floor h < 48, LAVA fills floor+1..=floor+2.
- Natural rock bridges: `ravine_bridge_at(x,z)` = ravine_strength > 0.35 and bridge noise
  > 0.42; on those ravine columns a 3-block rock deck (`canyon_block`) is placed at
  floor+7..=floor+9, leaving open air beneath.
- Trees skip ravines (`ravine > 0.25`); rock arch sites reject `ravine > 0.2`.
- Badlands edge cliff test ignores pairs touching a ravine (cliffs there are fissure walls).

## Lava tubes & connected worm tunnels
- `World::lava_tube_at(x,y,z)`: 3D perlin tube `|perlin3(x*0.032, y*0.085, z*0.032)| < 0.055`
  for y in 6..=38.
- Cave carving adds worm tunnels (`|perlin3(fx*0.031, fy*0.06, fz*0.031, seed+515)| < 0.05`)
  to connect chambers, and carves air for lava-tube cells.
- Lava pass fills tube cells at y <= 12 with LAVA (pooled tube bottom), in addition to the
  existing deep-lava/pocket rules.

## Underground biomes
- `World::cave_biome_at(x,y,z)` (y 6..=44): 2D noise zones -> 0 ordinary, 1 crystal caves
  (n > 0.34), 2 mushroom grottoes (n < -0.34).
- `place_underground_biomes` runs after cave decor, limited to y < column height - 4 and
  existing AIR cave cells:
  - Crystal caves: floor crystals -> AMETHYST_BLOCK (7% on solid floors); hanging crystal
    seams -> GEODE_SHELL (1.2% under solid ceilings).
  - Mushroom grottoes: GLOW_MUSHROOM / CAVE_MUSHROOM (12% on floors), CAVE_MOSS (6% on
    floors), STALACTITE (4% under ceilings).

## Underground rivers & waterfalls
- `World::underground_river_strength(x,z)` — warped corridor (width 0.032).
- During terrain column generation, for dry land (`height > SEA+14`, non-Ocean, canyon < 0.1,
  ravine < 0.2) with strength > 0.15: carve a tunnel centered at y=21, half-height
  2 + strength*2.5 rounded (clamped below the surface crust), fill the bottom 3 layers with
  WATER and leave the upper tunnel AIR. Strong core sections (strength > 0.55) with
  `perlin2(x*0.045,z*0.045, seed+7410) > 0.5` also carve a vertical WATER waterfall column
  from the tunnel top up to min(height-5, 44).

## Compatibility
Save format unchanged (deterministic terrain from seed; edits persist).

## Tests
- Test scans seeds for:
  - a deep ravine with a tall wall and low floor: layered floor, LAVA at floor+1, open air
    above; and a ravine bridge column: stone-like deck at floor+8 with AIR at floor+4.
  - lava tube cells: > 20 carved AIR cells (y>=14) and > 5 LAVA cells (y<=12) in generated
    loaded chunks around dry land.
  - crystal zone chunks with AMETHYST_BLOCK grown in zone-1 cave cells; mushroom zone chunks
    with GLOW_MUSHROOM/CAVE_MUSHROOM in zone-2 cells.
  - an underground river column: WATER at the bed (ylo) and AIR at the tunnel center (y=21).
