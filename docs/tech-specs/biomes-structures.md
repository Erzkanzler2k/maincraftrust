# New biomes & structures — Technical Spec

## Biomes (3 new, 15 total)
- `Swamp`: humid lowland (humid > 0.20, temp -0.08..0.2, weird < -0.03); height reshaped to
  ~59..65 (pools below sea level), surface grass with mud patches, swamp oaks with wide flat
  crowns and hanging leaves, tall/dry grass/ferns.
- `DarkForest`: humid cool forest (humid 0.10..0.20 or cold side, temp <= 0.04, weird < -0.03),
  podzol floor, thick 2x2 dark oaks with heavy crowns, giant red/brown mushrooms, tall grass/fern.
- `BambooJungle`: hot wet jungle subset (temp > 0.04, humid > 0.22, weird > 0.10), grass floor,
  dense bamboo stalks (2-4 tall), jungle trees (shared with Jungle), tall grass/fern.

## Blocks (ids 107..111, BLOCK_COUNT 112)
- BAMBOO (cross-sprite plant, flammable, drops itself), MUD (cube, shovel), MUSHROOM_STEM,
  MUSHROOM_CAP_RED, MUSHROOM_CAP_BROWN (cubes, drop themselves). Atlas tiles 198..202.

## Structures (deterministic region/grid sites, all with chests)
- Swamp hut (`swamp_hut_site`, 80-cell grid, 1/3 cells inside Swamp): 5x5 plank hut on log stilts,
  glass windows, door gap, plank roof, chest + crafting table inside.
- Woodland mansion (`mansion_site`, 256-cell grid, 1/2 cells inside DarkForest with terrain
  checks): 13x9 two-storey log/plank building with glass windows, door, interior divider, roof,
  chests on both floors, bookshelves, furnace, crafting table, torches.
- Ruins (`ruin_site`, 64-cell grid, 30% cells in Plains/Forest/DarkForest/BambooJungle above sea
  level): 5x5 cobble/stone-brick/mossy floor with broken wall columns (deterministic heights)
  and a chest.

## Tests
- All 15 biomes appear across sampled seeds; each new biome found and its features generated
  (swamp water/mud, dark forest mushroom blocks, bamboo stalks).
- Each structure site finder returns valid sites; generated chunks contain expected blocks/chests
  (hut planks/chest, mansion logs/planks/chests/book shelf, ruin cobble/chest) and are
  deterministic on regeneration.
- Atlas tiles for new blocks painted; items props/mining rules.
