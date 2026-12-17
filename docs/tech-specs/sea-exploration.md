# Sea, fishing & exploration — Spec

## Items (src/items.rs)
- Ids 444..451: SAILBOAT 444, TROPICAL_FISH 445 (food 3), RAW_LOBSTER 446 (food 2),
  COOKED_LOBSTER 447 (food 8), PEARL 448 (stack 16), AMULET_PEARL 449 (accessory Amulet),
  TREASURE_MAP 450 (stack 1), FISHING_NET 451 (dur 24, durable, durability bar).
- Smelting: RAW_LOBSTER -> COOKED_LOBSTER.
- Recipes: sailboat = string/wool/wool+boat/wool/string (3x3 ` S / WBW / S `);
  pearl amulet = pearl/pearl/pearl/gold (`PP/PG`); fishing net = 4 string.
- `ruins_chest_loot`: guaranteed Treasure Map + 1-2 Pearl + gold + prismarine + cooked fish
  + chance amethyst/diamond + mod chest loot.

## Sailboat (src/render.rs)
- `Boat.sail: bool`; both boat items place/board (ITEM_BOAT | ITEM_SAILBOAT); sailboat speed
  7.8 vs 4.8; `append_boats` adds mast (LOG_SIDE), white sail, red flag (WOOL_WHITE / +1).

## Fishing (src/render.rs)
- `roll_fishing_loot`: bonus = +0.06 Pearl Amulet, +0.12 Fishing Frenzy; thresholds:
  raw fish 55%, cooked 15%, tropical 12%, raw lobster 9%, golden 4%, treasure 5%;
  treasure branch 28% Treasure Map else array incl. Pearl.
- Cast wait multipliers: bait x0.45, pearl amulet x0.65, frenzy x0.6.
- `use_fishing_net` + `roll_net_catch`: right-click water; gives 1-2 of raw fish/tropical/
  raw lobster/cooked fish, xp 2, fishing achievement for fish, wears durability, breaks at 0.
- Fishing catch achievement includes tropical fish/raw lobster; catch xp 3.

## Treasure Map (src/render.rs)
- Right-click (`ITEM_TREASURE_MAP`) in Overworld: deterministic ring scan r=12..140 step 8,
  16 bearings, Beach biome height SEA_LEVEL..+4, SAND/GRAVEL with air above; places CHEST
  at surface + covers it with SAND above, syncs both blocks, particles; toast compass
  direction + distance; consumes map (not creative); achievement `treasure`.

## Sunken Ruins (src/world.rs)
- `RUINS_CELL = 160`; `ruins_site`: hash 1/3 cells, 11x11 ocean/frozen-ocean floor at
  SEA_LEVEL-12..-2 with spread <=5, away from monuments (8).
- `build_ruins`: sand/gravel foundation, ruined stone-brick/mossy/prismarine floor, broken
  pillars with sea-lantern tops, partial walls, center CHEST + flanking sea lanterns.
- `ruins_contains` radius 6; placed in `place_new_structures` (padding 7);
  `generated_chest_loot_at` routes to `ruins_chest_loot`.

## Events (src/render.rs)
- Fields frenzy_left/cd, bottle_cd (reset/init).
- Fishing Frenzy: triggers when cd expires and player near water (`near_water` or ocean/
  beach/frozen-ocean biome); 35 s with blue sparkle particles, CD 200-360 s, toast.
- Message in a Bottle (host/single-player only): every 380-600 s finds a Beach spot 12-44
  blocks away, scatters ITEM_TREASURE_MAP (shared via LAN item sync), toast with direction,
  Splash sound.
- Achievement LIST 42 (`treasure`).

## Tests
- `sunken_ruins_generate_with_chest`, `sea_items_recipes_and_ruins_loot`; 190 passed.
