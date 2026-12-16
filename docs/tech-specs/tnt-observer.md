# TNT & observer — Technical Spec

## Blocks (ids 103..106, BLOCK_COUNT 107)
- TNT=103 (cube, drops TNT), TNT_ARMED=104 (cube, drops TNT, derived, not placeable),
  OBSERVER=105 (cube, drops OBSERVER), OBSERVER_ON=106 (cube, drops OBSERVER, derived).
- Atlas tiles 180..183 (TNT red bundle, armed brighter; observer dark with red eye, lit variant).
- Recipes: TNT = 3x3 SCS/CSC/SCS (sand + coal); observer = CQC/RRR (cobble + quartz + redstone).
- is_redstone_component includes all four; placeable excludes ARMED/ON variants.

## World state
- `observers: HashMap<pos, ObserverState { dir: u8, pulse: f32 }>` (dir = direction the observer
  faces = detected side; output goes to the opposite cell). `set_component_facing` sets dir from
  player look (OBSERVER).
- `tnt_fuses: HashMap<pos, f32>`; arming swaps the block to TNT_ARMED (fuse 2.5 s).
- set_block: after any change, every neighbour cell holding an observer whose facing points at the
  changed cell gets `pulse = 0.2` (no recursion; visual ON block and redstone emission happen in
  tick_observers).
- tick_observers(dt): pulse timer decreases; OBSERVER_ON/OBSERVER block id swapped to match
  active state; periodic timers run in the simulated frame.
- resolve_redstone: an active observer (OBSERVER_ON with pulse > 0) emits 15 only into its back
  cell (opposite of facing); TNT (unarmed) is a receiver: powered -> arm 2.5 s.
- tick_tnt(dt) -> Vec<blast pos>: fuses count down; at 0 the TNT explodes with radius 4:
  removes blocks except protected (bedrock, obsidian, chest, furnace, crafting table, spawner,
  nether portal) and liquids; other TNT in radius is armed with a short fuse (0.45 + dist*0.08 s,
  chain reaction); returns detonation positions.
- MCR9: MCR8 payload + per-world observer list (pos, dir) and TNT fuse list (pos, fuse);
  MCR1..MCR8 still load. Magic assertions updated.

## Renderer
- Placement sets observer facing from look; using the igniter on TNT arms it (2.5 s) with
  FireCrackle sound; TNT also arms via redstone.
- Each frame: tick_observers, tick_tnt -> for each blast: Explosion sound, dust particles,
  player damage up to 20 + knockback within 8 blocks, mobs/villagers damage up to 25 + knockback.
- README: controls/recipes/TNT-observer section, tests count, missing list.

## Tests
- blocks/items: ids, recipes, drops, placeable exclusions, observer tile painted, TNT tile.
- world: observer pulses on block change in front and powers dust/lamp behind (not other sides);
  pulse ends after 0.2 s; TNT arms via lever/dust and via `arm_tnt`, explodes after fuse: destroys
  dirt/stone, spares obsidian/chest, arms a neighbouring TNT (chain); fuse restored in MCR9.
- renderer compile & all existing tests green.
