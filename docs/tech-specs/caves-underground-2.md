# Caves & underground 2 — Spec

## Structures (src/world.rs)
- `VAULT_CELL = 192`, `DEEP_FORGE_CELL = 208`.
- `crystal_vault_site`: hash 1/3 cells; y 10..29; buried (terrain height >= wy+16) under
  dry land. `build_crystal_vault`: 13x13 room at wy-1..wy+5, geode-shell walls/ceiling with
  amethyst clusters, checker stone-brick/geode/amethyst floor, 4 amethyst/geode pillars,
  gold pedestal + amethyst, 2 chests, 2 sea lanterns.
- `deep_forge_site`: hash 1/3 cells; y 8..23; buried. `build_deep_forge`: 9x9 stone-brick
  room with obsidian corner pillars, 2x2 lava basin in a corner, ANVIL, 2 FURNACES, CHEST,
  torches.
- `vault_contains` / `deep_forge_contains` radius 8 / 6; placed in `place_new_structures`.
- Chest routing in `Renderer::generated_chest_loot_at` -> `crystal_vault_loot` /
  `deep_forge_loot`; opening a chest in them unlocks achievement `delver`.

## Loot (src/items.rs)
- `crystal_vault_loot`: 4-8 amethyst shards, 2-4 crystal shards, 2-4 gold, chance diamonds/
  Storm Rune/2 blank runestones + mod chest loot.
- `deep_forge_loot`: 3-6 iron, 1-2 steel, 2-4 gold, 5-9 coal, 2-4 obsidian, chance Igniter/
  Fire Rune/diamond + mod chest loot.

## Mob (src/mobs.rs, src/sound/bank.rs)
- `MobKind::CaveBrute` index 27: hostile, 60 HP, hw 0.5, h 2.25, speed 2.1, golem-skin tile;
  stone golem model with amethyst core and head crystal; rocky growl voice.
- AI: default melee chase with reach 2.1, cooldown 1.15, damage 5.5, kb 7.0, up 4.0.
- Spawn: `try_spawn_cave` picks CaveBrute with 16% chance when y <= 34.
- Loot: iron ingot 1-2 + amethyst shard 1-2; XP 12.

## Achievements / tests
- Achievement LIST 44 (`delver`: Deep Delver).
- New tests `crystal_vault_and_deep_forge_generate_with_chests`,
  `cave_structure_loot_and_cave_brute`; total 201 passed.
