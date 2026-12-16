# Structures & events 2 — Spec

## New structures (world.rs, place_new_structures)
- Windmill: WINDMILL_CELL 256, hash %3, r=4 in Plains/FlowerMeadow/Moor/BirchGrove, flat<=5,
  not within 26 of village. Build: 5x5 tower height 10 (cobble base, plank upper, log corners,
  glass windows h4/h7, door +Z), plank roof, fence posts, hub + 4 lattice sails (fence/wool
  arms 5 long on +Z face), chest/crafting table/furnace/torch inside.
- Oasis: OASIS_CELL 224, hash %3, Desert r=6 flat<=6, no village within 26. Build: sand floor
  circle r=6, water pool d2<=7 with sand/gravel bottom, grassy/sandy ring with dead bush/tall
  grass, 3 palm trees (JUNGLE_LOG + JUNGLE_LEAVES crown), chest, cactus.
- Lighthouse: LIGHTHOUSE_CELL 320, hash %3, shore non-ocean height SEA..SEA+8, ocean within
  4..12 in a cardinal direction, r=3 dry/flat<=5, no monument/village. Build: 5x5 striped
  brick/stone-brick tower height 14 with glass windows and door, 7x7 gallery, glass lamp room
  with two SEA_LANTERNs, brick roof + lantern, 2 chests + torch inside.
- Fishing Pier: PIER_CELL 192, hash %3, shore height SEA..SEA+3 (Beach/Plains/BirchGrove/Moor),
  ocean 4..12 along one cardinal dir, 3-wide dry start and water at step 11, near_monument(8)
  and near_village(18) rejected. Build: 3-wide plank deck at y=SEA+1 from step -1..12 on
  log piles, 5x5 end platform with fence+torches corners, chest + 2 barrels, shore posts.

## New events (render.rs update_events + render fog)
- Sandstorm: timer sandstorm_cd (initial 80 s). Triggers when daytime > 0.55 and player biome
  Desert/Badlands: sandstorm_left = 42 s, toast. While active: swirl of tan dust particles
  (gravity 0.6, wind velocity) capped by particle budget; render fog override (sandy colour,
  fog_start 0.10*rd*16, fog_end 0.52*rd*16). Next cooldown 600..1200 s after ending.
- Beach treasure chest: beach_chest_cd (initial 120 s). During day searches 18 random spots
  14..40 blocks away: Beach column height SEA..SEA+3, SAND/GRAVEL top, AIR above; set_block
  CHEST; toast with compass direction + distance, Pickup sound. Next cd 420..900 s.
  generated_chest_loot_at: Beach now uses treasure_chest_loot.
- Village festival: festival_cd (initial 160 s). At night (<0.3 daylight) with a villager
  village center within 48 blocks: festival_left = 8 s, toast, VillagerAmbient sound. Every
  0.42 s spawns a 26-particle firework burst above the village (random palette colour,
  spherical velocity, gravity 3.2, life 0.8..1.5) + Craft sound; capped by particle budget.
  Next cd 600..1200 s.
- Event timers reset on fresh world / dimension change.
