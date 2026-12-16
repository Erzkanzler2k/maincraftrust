# Lava — Technical Spec

## Context
Adds lava as a second fluid: generated deep underground, flows like water but slower and only
4 blocks sideways, emits block light 15, burns entities (touch damage + burning over time), and
quenches into obsidian (source) or cobblestone (flowing) on water contact. Blocks themselves do
not catch fire (no fire block). Players cannot place lava (no bucket item). Save format unchanged
(MCR4: flowing lava lives in block edit deltas like water).

## Blocks
- `LAVA = 75` (source), `LAVA_FLOW1..LAVA_FLOW4 = 76..79`, `LAVA_FALLING = 80`; `BLOCK_COUNT = 81`.
- Kind Liquid, solid=false, opaque=false, hardness=-1, drop=0, replaceable=false.
- Atlas tile `t::LAVA = 147` (procedural bright orange/red crust, painted in code).
- Helpers: `is_lava(id)`, `lava_level(id)` (0 source, 1..=4 flow, LAVA_FALLING -> Some(4)),
  `flow_lava(level)`.

## World simulation
- Separate queue/timer mirroring water: `lava_pending`, `lava_queued`, `lava_timer`,
  `LAVA_TICK = 0.6` s, max horizontal level 4 (`LAVA_FLOW_MAX`).
- `tick_lava(dt) -> Vec<(i32,i32,i32)>` returns quenched positions; `lava_ticks(n)` for tests.
- Rules: falling column (LAVA_FALLING) when lava above / falling into air/plant; only the bottom
  of a falling column spreads sideways; sources spread level 1; flow spreads to level+1 up to 4
  and recedes (AIR) when unsupported; lowers flow level when a closer source exists.
- Quench: on processing, if any of 6 neighbours is water -> source becomes OBSIDIAN, flowing
  becomes COBBLE. Water never flows into lava cells (lava is not enterable); placing/flowing water
  next to lava wakes the lava cell via `notify_fluid`/`set_fluid`.
- Generation: per column after cave carving, before sea water: for air cells in y 4..=26 (same
  cave conditions: non-ocean, height > SEA_LEVEL+2): y <= 8 flooded as deep lava lakes; plus
  deterministic 3D-noise pockets up to y 26.
- Light: `light_emission(LAVA..=LAVA_FALLING) = 15`; liquid blocks pass light.
- Mesh: water and lava are distinguished (`is_water` vs `is_lava`). Lava cubes are emitted into
  the non-shadow-casting opaque group (glass/plant append group) with the LAVA tile, full cube
  height, `wave = 0`, `sky = 0`, `blk = 1` so the shader renders them self-lit warm; boundary
  faces: water draws a face against lava, lava does not (no coplanar z-fight); lava draws faces
  against air/plant/non-opaque.

## Entities (burning)
- `Mob` and `Villager` get transient `burning: f32` and `burn_tick: f32` fields plus
  `tick_burn(dt) -> bool` (returns true on a 1 HP damage tick every 0.8 s, flashes hurt_timer).
- Renderer fields for the player: `player_burn`, `player_burn_tick`, `player_lava_hit`.
- While an entity's feet/head block is lava: touch damage (player 4 HP / 0.5 s, mobs/villagers
  6 HP per second) and `burning = 4.0` s; burning deals 1 HP each 0.8 s. Creative player immune
  to damage via `Player::damage`. Death paths unchanged (mobs drop loot via killed list, villagers
  emit killed event).
- `Sfx::LavaSizzle` synthesized (noise + low hiss), played on player lava touch.

## Tests
- Block helpers (ids, levels, roundtrip), atlas lava tile is warm/opaque.
- World: lava spreads 4 blocks and recedes, falls and spreads at bottom, quenches to
  obsidian/cobble with water, deep-world generation contains lava below y 12.
- Mesh: light_emission 15 and BFS gives blk=15 at lava and falls off; build_chunk_mesh puts lava
  in opaque (non-shadow) vertices with blk=1.
- Entities: `Mob::tick_burn` / `Villager::tick_burn` damage cadence and decay; existing 96 tests
  stay green; audio tests include LavaSizzle.

## Non-Goals
- No fire block / spread; no lava buckets or player placement; no Nether; no lava flow into water
  generating stone (only quench rule); no new mobs.
