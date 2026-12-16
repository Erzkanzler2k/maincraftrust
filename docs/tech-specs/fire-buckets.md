# Fire & buckets — Technical Spec

## Blocks / items
- FIRE = 102 (BLOCK_COUNT 103): kind Plant cross-sprite, unbreakable-by-hand? hardness 0, drop AIR,
  light 15, replaceable=false, excluded from placeable(). Atlas tile FIRE=176.
- ITEM_BUCKET=137, ITEM_WATER_BUCKET=138, ITEM_LAVA_BUCKET=139 (max_stack 1); tiles 177..179.
  Recipe: bucket = iron ingot corners/bottom ("I I"/" I ").
- Flammable blocks: logs, planks, bookshelf, crafting table, chest, all leaves, all wool, door
  (closed/open), plus any plant.

## World fire simulation
- Fields: fire_cells set, fire_life map (seconds), fire_timer.
- set_block keeps fire_cells in sync; rebooting from edits on load (rebuild_redstone_state also
  rebuilds fire_cells with default 4 s life).
- ignite_at(x,y,z, support): places FIRE in AIR/replaceable plant cell with solid support below
  or solid clicked neighbour.
- tick_fire(dt) -> Vec<newly ignited positions>: runs every 0.8 s; each fire loses 0.8 s life
  (default 4 s), is extinguished next to liquid or without solid support, and with ~35 % chance
  burns one adjacent flammable block (replaced by FIRE) or ignites a surface air cell above solid
  ground with small chance. Fire cap 256 cells.
- Entities standing in fire: 1.5 HP / 0.5 s (player) and 3 HP/s (mobs/villagers) plus 3 s burning
  (1 HP / 0.8 s). Creative player immune via Player::damage.
- Sfx::FireCrackle synthesized; played on ignition/spread near the player and bucket use.

## Buckets (renderer interaction)
- Empty bucket + RMB on a liquid source (WATER or LAVA, via World::raycast_liquid): source block
  becomes AIR, notify_fluid, held slot turns into the matching full bucket.
- Water/lava bucket + RMB on a block face: places a source into the adjacent AIR/plant cell
  (not inside solid blocks), notifies fluid, held slot becomes the empty bucket.
- Sounds: Splash for water, LavaSizzle for lava/fire.

## Tests
- items: bucket recipe, bucket props (max_stack 1), FIRE props/drop/placeable exclusion.
- world: ignite_at requires support; fire spreads into flammable log; burns out on stone; water
  extinguishes; raycast_liquid hits source and ignores stone; fire cells survive MCR7 roundtrip.
- mesh: light_emission(FIRE) == 15.
- atlas: fire tile is warm/transparent; bucket tiles exist.
- sound: FireCrackle included in event sanity + dump demo.
