# New biomes, structures & events — Spec

## Biomes (src/world.rs)
- `Biome::VolcanicWastes` and `Biome::GoldenSteppe` (names, enum, 25 biomes total).
- Climate selectors:
  - `volcano_n = perlin(0.0042)+0.22*perlin(0.016)`; chosen before the warm branch when
    `volcano_n > 0.26`, temp 0.13..0.34, humid -0.08..0.12.
  - `steppe_n = perlin(0.0052)+0.2*perlin(0.019)`; chosen before the jungle branch when
    `steppe_n > 0.16`, temp -0.02..0.15, humid 0.0..0.18.
- Height: volcanic +2.2 with 2.0 bumps; steppe +1.0 with 1.2 bumps.
- Surfaces: volcanic -> OBSIDIAN (1/6), GRAVEL (2/6), STONE; steppe -> SAVANNA_GRASS (1/4)
  or GRASS over DIRT.
- Features: volcanic dead bushes (r<0.018); steppe DRY_GRASS/TALL_GRASS/flowers (dandelion,
  white daisy, poppy). Tree probability: steppe 0.10, volcanic 0. No precip in volcanic.

## Structures (src/world.rs)
- `FORGE_CELL = 256`, `CAMP_CELL = 224`; sites built in `place_new_structures`.
- `forge_site` (entire footprint VolcanicWastes, flat) -> `build_forge`: 9×9 stone-brick/
  obsidian forge, 3×3 LAVA basin ringed by obsidian, 4 obsidian pillars with gold caps,
  open-oculus roof ring at y+4, ANVIL, FURNACE, CHEST, torches.
- `camp_site` (center in GoldenSteppe/Plains/FlowerMeadow/Moor/BirchGrove, footprint avoids
  ocean/beach/swamp, flat) -> `build_camp`: 9×9 dirt pad, two wool tents (white + orange)
  with fence poles and sloped wool roofs, central CHEST, 4 torches.
- `forge_contains` / `camp_contains` footprint checks (radius 6 / 5) drive chest loot tables.

## Loot (src/items.rs, src/render.rs)
- `forge_chest_loot`: obsidian, coal, Igniter, iron, gold, chance firework/diamond.
- `nomad_chest_loot`: bread, wheat, seeds, carrot, potato, gold, chance ruby/diamond.
- `generated_chest_loot_at` routes forge/camp positions to those tables (LAN chest sync
  reuses it).

## Events (src/render.rs)
- Renderer fields `ashfall_left/cd`, `bloom_left/cd/tick` (init + reset).
- Ashfall: triggers when cooldown expires while standing in VolcanicWastes; lasts 34 s,
  grey/ember particles, particle cap handled, warm dark fog (fog_color 0.36/0.30/0.28 *
  daylight, fog_end 40% of render distance), toast `ASHFALL BEGINS!`, CD 220–400 s.
- Wild Bloom: triggers in Overworld Spring/Summer in GoldenSteppe/FlowerMeadow/Plains/
  BirchGrove/Moor; lasts 26 s, ambient petals; every 0.35 s (host/local only) places up to
  3 random flowers on grass/savanna grass with air above within 12 blocks, syncs block
  edits; toast `WILD BLOOM!`, CD 180–320 s.
- Ambient particles for both biomes (embers / golden pollen).

## Tests
- `volcanic_wastes_and_golden_steppe_generate_with_features`,
  `obsidian_forge_and_nomad_camp_generate_with_chests`,
  `forge_and_nomad_chest_loot_tables`.
- 182 passed.
