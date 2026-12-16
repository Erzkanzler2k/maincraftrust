# Richer caves — Technical Spec

## Blocks (ids 112..113, BLOCK_COUNT 114)
- GEODE_SHELL=112 (opaque cube, pickaxe, drops itself), AMETHYST_BLOCK=113 (opaque cube,
  pickaxe, drops itself). Atlas tiles 203..204 (dark slate shell, violet crystal facets).

## Generation features (deterministic, per seed)
- **Mega caverns**: extra low-frequency 3D noise term (`mega > 0.60`) joins the existing cave
  carving thresholds — occasional very large connected chambers, still under the surface crust
  and away from oceans.
- **Crystal geodes** (`geode_site`, 48-cell grid, 1/2 cells): centre y 8..36, radius 4..6;
  replaces STONE: outer 1-block shell GEODE_SHELL, 1.2-block lining AMETHYST_BLOCK, hollow AIR
  core; caves carved through a geode simply remain air (open geodes possible).
- **Vertical ore shafts** (`shaft_site`, 96-cell grid, 40% cells, land, height > sea+6):
  3x3 tube from `height-3` down to y 12 carved out of stone/soil/ores (liquids/bedrock kept);
  the surrounding 5x5 ring gets depth-weighted ore specks (coal/iron, gold above ~26,
  diamond above ~16) on STONE cells.
- **Underground lakes**: in land columns where lake noise > 0.55, cave AIR cells in y 6..=WL
  (WL = 10..14 by hash) fill with WATER sources.
- **Lava falls** (`lava_fall_site`, 40-cell grid, 1/4 cells, land): finds a cave ceiling pocket
  between y 12..60 (AIR with solid above), puts a LAVA source there and LAVA_FALLING down the
  open column below it.

## Tests
- items/atlas: geode blocks props, placeable, drops, tile colours.
- world: geode site deterministic; generated chunk at geode site has shell + amethyst +
  hollow; shaft site generated chunk has 3x3 air column down to y 12 with ores on the ring;
  lava fall site has LAVA/LAVA_FALLING column; underground water exists in deep cave cells of
  land chunks; mega cavern carving still respects crust and existing cave tests.
