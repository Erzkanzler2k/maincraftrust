# Nether dimension — Technical Spec

## Context
Second dimension reached via ignited obsidian portals: new blocks (netherrack, soul sand, glowstone,
nether brick, quartz ore, portal), procedural nether terrain with lava sea and fortresses, two new
hostile mobs (zombie piglin, wither skeleton), an igniter item, 1:8 coordinate scaling, and MCR6
save format storing both dimensions. Lava/redstone/villagers stay as-is.

## Blocks (ids 89..94, BLOCK_COUNT 95)
- NETHERRACK (cube, hardness 0.6), SOUL_SAND (cube, 0.6), GLOWSTONE (cube, 0.4, light 15),
  NETHER_BRICK (cube, 1.5, pickaxe wood), NETHER_QUARTZ_ORE (cube, 1.2, pickaxe wood, drops quartz),
  NETHER_PORTAL (kind Plant, unbreakable, light 11, non-solid, drop AIR, excluded from placeable).
- Items: ITEM_QUARTZ (126), ITEM_IGNITER (127, stack 1). Recipe igniter: iron ingot above redstone
  dust (2x2/3x3).
- Atlas tiles 157..168: netherrack, soul sand, glowstone, nether brick, quartz ore, portal, quartz,
  igniter, piglin skin/face, wither skeleton skin/face.

## Dimension & generation
- `Dimension { Overworld, Nether }` on `World`; `World::new_with_dimension(seed, dim)`.
- Nether chunk: bedrock floor (y<=1-3) and ceiling (y>=126), netherrack body carved by 3D noise
  caverns (air where density < -0.10), lava sea fills air below y<=31, soul sand floor patches in
  y 32..46 under noise > 0.30, quartz ore veins (6 per chunk), glowstone clusters hanging from the
  ceiling, rare nether-brick fortresses per region cell (1/3 of cells: 11x11 platform at y 48..58
  with corner pillars + glowstone lamps, crenellations, 3-wide bridge along X ±24 with posts).
- `daylight()` returns 0.25 in Nether; `sun_dir()` fixed downward (renderer overrides shader
  lighting with a dim preset and disables sun shadows/cloud shadows/sky bodies via Globals.dim).

## Portal
- Ignition: RMB on an obsidian frame cell with ITEM_IGNITER held: `try_ignite_portal` checks both
  orientations (plane along X or Z, outer 4x5 with 2x3 air interior), fills interior with
  NETHER_PORTAL. Breaking obsidian clears connected portal blocks (`clear_portal_near`).
- Travel: standing in a portal block for 3 s teleports (cooldown 3 s): target coords scaled
  1:8 (x,z); `find_or_create_portal(tx, tz)` in the target world searches loaded chunks (radius 16)
  for an existing portal, otherwise builds a 4x5 obsidian frame (ground in Overworld, free pocket
  or carved cavity in Nether) and returns the arrival spot inside the portal.
- Switching swaps `Renderer::world` with `other_world` (lazy world allocation), resets render
  caches (gpu chunks, in-flight jobs, mobs, item entities, particles), fades in. Death in Nether
  returns the player to the overworld spawn.
- Nether spawning: overworld spawn systems, villagers, water and cave spawner are skipped in
  Nether; a dedicated spawner spawns Zombie Piglins / Wither Skeletons on solid nether ground.

## Mobs
- MobKind::Piglin (index 8, 12 HP, hostile melee, drops gold ingot) and MobKind::WitherSkeleton
  (index 9, 16 HP, hostile melee, drops bone + coal) with box models using new tiles.

## Save MCR6
- encode_save6(player, mobs, other: Option<&World>): MCR6 magic, active dimension byte, MCR5 body
  (seed, time, spawn, edits, player, mobs, furnaces, chests, levers), other-world flag + other
  spawn + edits + levers. MCR1..MCR5 still load (Overworld only, no other world).

## Tests
- Nether gen: chunks valid, netherrack present, lava sea below 32, quartz/glowstone found across
  chunks, fortress deterministic for a seed (platform + brick + glowstone).
- Portal: ignite valid frame both orientations, reject incomplete frames/occupied interior, clear
  portal on frame break, find_or_create builds and reuses portal (Overworld ground + Nether pocket).
- MCR6 roundtrip with nether edits and levers; MCR5 magic test updated to MCR6.
- Items: quartz item props, igniter recipe, nether drops/mining.
- Mobs: new kinds mesh/roundtrip, loot.
- Mesh/light emission: glowstone 15, portal 11, nether brick/netherrack tiles sanity.
