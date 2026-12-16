# Redstone mechanics: pistons, pressure plate, repeater — Technical Spec

## Blocks (ids 95..101, BLOCK_COUNT 102)
- PISTON=95, STICKY_PISTON=96 (opaque cubes, pickaxe, drop self), PISTON_HEAD=97 (opaque solid,
  drop AIR, derived, not placeable).
- PRESSURE_PLATE_OFF=98 / ON=99 (plant sprites, drop plate off), REPEATER_OFF=100 / ON=101
  (plant sprites, drop repeater off).
- Atlas tiles 169..175. Recipes: piston = PPP/CIC/CRC (planks/cobble/iron/redstone), sticky piston
  = piston + string, pressure plate = 2 planks, repeater = SRS (stone, redstone dust, stone).

## Orientation/state
- `piston_facing: HashMap<pos, (u8 dir, bool extended)>` (6 directions, facing set from player's
  look on placement), `repeaters: HashMap<pos, RepeaterState { facing: u8 (4 horizontal),
  delay: u8 (1..4 -> 0.2..0.8 s), output: bool, pending: Option<bool>, timer: f32 }>`.
- Orientation chosen by dominant axis of player's look vector; repeater on RMB cycles 1..4 delay.
- Both blocks registered in redstone_cells; set_block cleans meta when removed.

## Redstone network (extended)
- Sources: lever-on, redstone torch (any adjacent cell at 15), ON pressure plate (any adjacent cell
  at 15), repeater with output=true (only its front cell, 15).
- Dust BFS unchanged (6-neighbour, -1 per block).
- Receivers: lamp, door, piston, sticky piston (powered = adjacent source, in front of an active
  repeater, or adjacent dust with power>0).
- Repeater input = back cell (opposite facing) powered by dust>0 / lever-on / torch / plate-on /
  an active repeater directly facing it. Output changes only after `delay*0.2 s` (timer ticked in
  `World::tick_redstone(dt)`, which marks dirty and lets resolve push the new state further).
- Pressure plate: `update_pressure_plates(occupied)` swaps OFF/ON based on entity feet cells.

## Pistons
- Extend when powered: walk up to 12 blocks along facing; AIR/liquid/plant => free/cleared;
  unpushable: BEDROCK, OBSIDIAN, SPAWNER, liquids, portal, any redstone component, chests/furnaces/
  tables, other pistons/heads. If free space within limit: shift chain by one, place PISTON_HEAD
  at pos+dir, extended=true.
- Retract when unpowered and extended: remove head; sticky pulls the block at pos+2*dir back if
  pushable (single block).
- Breaking a piston removes its head; breaking a head clears the base's extended flag.
- Entities are not pushed/moved; no suffocation.

## Persistence (MCR7)
- encode_save6 (now MCR7): MCR6 layout + for main world and other world: piston meta list
  (x,y,z,dir,extended) and repeater list (x,y,z,facing,delay,output). Load reads MCR1..MCR6 as
  before (no pistons/repeaters) and MCR7 extension when present. MCR6 magic assertions updated.

## Tests
- blocks/items: ids, placeable exclusions, drops (plate_on->off, repeater_on->off, head->none),
  recipes (piston, sticky, plate, repeater), mining rule.
- world: piston extends pushing a chain (<=12), blocked by 13/obsidian/bedrock/redstone; retract
  removes head; sticky pulls one block; plate ON powers lamp; repeater delays rising/falling edge
  (0.2-0.8 s), only forwards, cycles delay; MCR7 roundtrip keeps piston facing/extended & repeater
  delay/output (+ nether other world).
- renderer: placement sets facing from look; RMB cycles repeater; breaking piston/head cleans up;
  plates polled from player/mobs/villagers each frame.
