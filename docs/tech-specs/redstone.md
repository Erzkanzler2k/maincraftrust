# Redstone — Technical Spec
## Context
Adds a compact redstone system: ore -> dust wire -> lever/torch sources -> lamp and door receivers.
No pistons/plates/repeaters. Save format bumps to MCR5 (lever states only; power is derived).
## Blocks (ids 81..88, BLOCK_COUNT 89)
- REDSTONE_ORE (cube, hardness 3.0, iron pickaxe, drops 3 redstone dust, generated y 5..24).
- REDSTONE_WIRE (plant cross-sprite, drops 1 dust), REDSTONE_TORCH (plant, source 15, light 9),
  LEVER (plant, stateful source 15 on/off via RMB).
- REDSTONE_LAMP_OFF/ON (opaque cubes, ON emits light 15, drops lamp off).
- DOOR_CLOSED (opaque solid cube, drops door) / DOOR_OPEN (plant cross-sprite, passable, drops door;
  not popped when the block below is mined).
- Derived states LAMP_ON/DOOR_OPEN are excluded from placeable()/creative catalog.
## Items & recipes
- ITEM_REDSTONE_DUST (109, tile REDSTONE_DUST). Recipes: torch = dust/stick; lever = stick/cobble;
  lamp = glass ring + dust; door = 2x3 planks.
## Engine (World)
- Fields: redstone_cells, levers_on, dust_power, redstone_dirty.
- set_block maintains redstone_cells, clears lever state when a lever is replaced, marks dirty on
  component edits or edits adjacent to components, includes redstone emitters (+lava) in light
  invalidation.
- resolve_redstone: sources (torch, lever-on) give 15 to adjacent dust and receivers; dust BFS over
  6 neighbours loses 1 per step; receivers (lamp/door) powered adjacent to a source or any dust with
  power > 0; block ids swapped between states; dust_power stored. resolve_redstone_if_dirty called
  every simulated frame by the renderer.
- ensure_chunk marks redstone dirty so components load after streaming.
- MCR5: magic MCR5 + lever_on list appended after chests; load reads MCR1..5, rebuilds component
  index from edits and resolves lazily once chunks load. MCR4 (and older) files load without levers.
## Renderer
- RMB on a lever toggles it (resolve + UiClick). Breaking support pops plants except open doors.
- Redstone torch/lever/wire placed on solid top like other plants.
## Tests
- world: lever->dust->lamp/door chain powers, decays, off, torch source, cut wire, lever+lamp direct,
  lever break cleanup; MCR5 save/load restores lever & relights lamp.
- items: four recipes, drops, mining rules, placeable exclusions, dust props.
- mesh: emission levels (torch 9, lamp on 15, off/ore 0).
- atlas: redstone ore flecks and lamp on/off brightness.
