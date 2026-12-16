# Autonomous villagers (player-like simulation) — Technical Spec

## Goals
Villagers live on their own like players: needs, profession work that edits the world, tools
that wear and get repaired/crafted, shared village store, combat, house building, births,
children that grow up, and persistence.

## World state (trailing section of MCR11 save, optional for old files)
- `World.village_stock: HashMap<(i32,i32), VillageStock>` — `wood, planks, cobble, coal,
  iron_ore, iron, food, wool, herbs` (u32); initial stock seeded lazily on first use
  (`wood 2, planks 16, cobble 8, coal 2, iron_ore 1, food 8`).
- `World.village_extra: HashMap<(i32,i32), u32>` — born extra villagers (cap 20).
- `World.village_built: HashMap<(i32,i32), u32>` — completed villager-built houses (cap 3).
- `World.village_blueprints: HashMap<(i32,i32), Vec<(i32,i32,i32,u8)>>` — pending house blocks
  in reverse build order (pop = next block).
- `World.village_birth_cd` — transient per-village birth cooldown (30 s).
- Encoder appends after the TNT/observer sections; loader reads it only if bytes remain after
  the MCR9 sections, so older MCR1..MCR11 saves load with empty state. Blueprint block ids
  validated against `BLOCK_COUNT`.

## Villager state (transient)
- `hunger` (0..20, drains 0.06/s; eats from village food when <15 for +6; starves below 3;
  regenerates 0.6 HP/s when hunger >=16), `tool: Option<ItemStack>` (1 starter tool per
  profession), `attack_cd`, `work_cd`, `think_timer`, `task: WorkTask` (`Idle, Harvest, Chop,
  Quarry, Tend, Herbs, Smelt, Build`), `work_block`, `work_pos`, `replant`, `path/path_idx`,
  `detour_timer/detour_dir`, `child` + `age`.
- Children: slower, no tool, wander near centre; after 90 s (`CHILD_GROW_SECS`) become adults
  with full health and a fresh starter tool.
- Tool maintenance: missing tool crafted from the store (2 iron -> iron, else 2 cobble ->
  stone, else 2 planks -> wood, by profession kind); tool under 50% durability repaired for
  1 matching resource. Every work action wears 1 durability.
- Navigation: work targets use a local BFS over standable cells (air/plants/leaves for feet and
  head, solid non-liquid ground below, step <=1). Moving villagers clear leaf blocks around
  them (push through foliage); if still blocked they sidestep for ~1 s and hop.

## Professions (daytime adults, unless fighting/fleeing)
- Farmer: finds crops on the village farm plot (+11,+4), harvests -> +2 food, replants the
  crop after ~1.4 s.
- Trader: if a blueprint exists -> builds it (places one block per 0.3 s in reach 4, clears
  vegetation first); else chops wild tree logs (with leaves nearby) -> +1 wood; idle converts
  1 wood -> 4 planks.
- Smith: smelts 1 iron ore + 1 coal -> 1 iron ingot (4 s, at centre); else quarries shallow
  natural stone/coal/iron (set AIR): stone -> +2 cobble, coal ore -> +1 coal, iron ore ->
  +1 iron ore.
- Shepherd: walks to nearest sheep within 22 of centre, collects +1 wool every 8 s.
- Alchemist: gathers glow/cave mushrooms and wild dandelions -> +1 herb; heals the most
  injured villager within 10 blocks for +6 HP using 1 herb.

## Combat
- Hostile mobs within 9 blocks: brave adults (Smith, Trader, Shepherd) chase and hit for
  2 + tool tier every 1 s; others and children flee at speed 2.2–2.8. Existing zombie
  chasing/biting still applies.

## Housing & births
- When stock has >=40 planks and >=20 cobble, the store plans a deterministic 5x5 cottage on a
  free ring spot (radius 15.5–18.3, clear of roads/farms/buildings, trees/plants cleared):
  cobble foundation/floor, 2-high plank walls with a door toward the centre, flat plank roof.
  The exact block counts are deducted from the store; Trader builds it block by block; on
  completion `village_built += 1`.
- Birth: if `built > extra`, `extra < 20`, >=2 adults, food >= 10 and cooldown elapsed:
  food -= 10, `village_extra += 1`, spawn a child near the centre with deterministic index
  (5+extra) and profession; 30 s cooldown. Dead extra villagers decrement `village_extra`.
- `village_plan` appends `village_extra` villagers (indices 5..) so they persist across
  unload/reload.

## Rendering
- Villager mesh draws a held-tool box for `tool` and scales child meshes to 65%.

## Tests
- needs: eating from store, hunger restore, tool repair, regen, brave Smith fights zombie.
- professions: Farmer harvest+replant, Trader chop tree (+planks conversion), Smith smelt +
  quarry coal ore, Shepherd wool from sheep, Alchemist herb gathering and healing.
- houses/births: seeded store -> built >=1, edits placed, birth after house+food, child grows
  with tool.
- save roundtrip: stock/extra/built/blueprints persisted; plan reconstructs 5+extra villagers.
