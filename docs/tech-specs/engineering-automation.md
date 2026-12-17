# Engineering & automation — Spec

## Blocks (src/block.rs, src/mesh.rs, src/items.rs)
- Ids 170..173: HOPPER, CONVEYOR, SPRINKLER, HARVESTER; BLOCK_COUNT = 174;
  MOD_BLOCK_BASE = 174 (mods 174..178).
- Shapes in emit_shape: hopper (wide rim + funnel + spout), conveyor (belt slab + rails),
  sprinkler (base + pole + head), harvester (post + crossed blades). Tiles reuse iron,
  rails, planks, bucket.
- Recipes: hopper 5 iron + chest (`I I / ICI / I `); conveyor 3 iron + redstone ->
  3 belts (`IRI / III`); sprinkler 2 iron + water bucket (` I / IBI`); harvester 3 iron +
  redstone + stick (` I / IRI / S `).

## Conveyor state (src/world.rs, src/render.rs)
- World field `conveyors: HashMap<pos, u8>` (HORIZ_FACING index); placement calls
  `set_component_facing` for CONVEYOR (look direction mapped to horizontal facing);
  `break_block` removes the entry.
- Saved as trailing tagged section 0xF2 (u32 count, x/y/z i32 + facing byte), after 0xF1;
  old saves load unchanged. Test `conveyor_facings_save_roundtrip`.

## Automation tick (src/render.rs)
- Renderer fields `auto_tick`, `auto_crop_tick`; `tick_automation(dt)` called each playing
  frame; runs every 0.2 s within radius 9 blocks (y +/-3) scanning block ids.
- Conveyors: push item entities (+5 * step), mobs (+3 * step, not ridden) and grounded
  player (+7 * step) along HORIZ_FACING direction when overlapping the belt cell.
- Hoppers (host/local only): peek one item from above (CHEST/BARREL first slot, FURNACE
  output, else item entity in the cell above); require destination below can accept it
  (CHEST/BARREL slot merge/empty, FURNACE input if smeltable else fuel if fuel value);
  take exactly one item (slot helpers `take_one_from_slots` / `take_one_slot` /
  `put_one_*` / `can_put_*`) and insert; fallback scatters.
- Sprinkler (every 1.2 s, host/local): add +0.9 s to `world.crop_growth` for crops with
  timers within 7x7 area (dy 0..1); water particles.
- Harvester (every 1.2 s, host/local): ripe crops in 7x7 area -> AIR + sync, remove growth
  timer, scatter `crop_harvest` drops, particles, mining sound.
- Client skips container/crop mutations; still gets conveyor visual push and block edits
  from host.

## Tests
- `conveyor_facings_save_roundtrip`, `engineering_block_recipes`,
  `hopper_slot_helpers_move_single_items`, mesh shape check in `furniture_shapes_and_lamp_light`;
  195 passed.
