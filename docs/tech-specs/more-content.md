# More content: biome villages, ocean monument, river bridges, wolf/golem/horse, armor preview

## Blocks (ids 114..115, BLOCK_COUNT 116)
- PRISMARINE=114, SEA_LANTERN=115 (light 15); tiles 205/206; pickaxe tier 0; drop selves.
- Preview-only armor material tiles 207..209 (cloth/iron/diamond plates).

## Structures
- Villages: `village_site` accepts Plains/Savanna/Taiga/Snowy/Desert (same 9-point footprint
  check). House styles by biome: savanna/plains as before, desert = sandstone walls/roof (flat
  roof), taiga/snowy = plank walls with cobble roof.
- Ocean monument (`monument_site`, 448-cell grid, 1/2 cells, deep ocean height <= SEA-LEVEL-7):
  stepped prismarine complex (15x15 base, 11x11 upper, sea-lantern lit, hollow treasure room with
  gold block, 2 chests, lantern pillars, door openings on 4 sides).
- River bridges (`bridge_site`, 96-cell grid, 1/5 cells on river water with river_strength > 0.6
  and dry banks within 12 blocks along X): plank deck 5 wide at end-height+1..SEA+3, log pillars
  down to the river bed, log/plank railings with posts.

## Mobs (MobKind 10..12)
- Wolf (10): 8 HP, neutral/passive; tamed by RMB with a bone (renderer sets `tamed`), tamed wolves
  follow the player and attack hostile mobs within 12 blocks (2 dmg bite, 0.8 s cooldown).
- IronGolem (11): 60 HP, slow village guardian; attacks hostile mobs near its home/village (up to
  16 blocks, 6 dmg); spawned with each village near its center.
- Horse (12): 20 HP passive animal spawning on plains/savanna; trots around like other animals.
- `Mob.tamed` transient field; new atlas tiles PIGLIN-style? no: WOLF_SKIN/WOLF_FACE,
  GOLEM_SKIN/GOLEM_FACE, HORSE_SKIN/HORSE_FACE (210..215).

## Armor preview
- `build_player_model(..., armor)` overlays material-tinted boxes for equipped helmet (cap),
  chestplate, leggings and boots using tiles 207..209 (tier -> cloth/iron/diamond).

## Tests
- blocks/items/atlas: prismarine/sea lantern props, light 15, tiles.
- world: village_site hits Taiga/Snowy/Desert; generated village has houses/chest; monument site
  builds prismarine + sea lantern + gold + chests; bridge site builds a plank deck over water
  with log supports.
- mobs: new kinds mesh/roundtrip/loot; tamed wolf and golem damage a nearby zombie; horse stays
  passive; render player-model test with armor adds boxes.
