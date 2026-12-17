# Redstone & Logic 2 — Spec

## Blocks (src/block.rs)
- New ids: `REDSTONE_NOT=175`, `REDSTONE_AND=176`, `REDSTONE_OR=177`, `SPIKE_TRAP=178`,
  `SPIKE_TRAP_ARMED=179`, `PROX_SENSOR=180`, `PROX_SENSOR_ON=181`, `TOGGLE_OFF=182`,
  `TOGGLE_ON=183`. `BLOCK_COUNT=184`; mod block base moved to `MOD_BLOCK_BASE=184`.
- All are `is_redstone_component`; powered variants are not `placeable()`; `block_drop`
  maps armed/active/on variants to their base block.
- Meshes in `mesh.rs::emit_shape` (flat base + post for gates/toggle, base + sensor dome,
  spike plate and 5 spikes when armed).

## Recipes (src/items.rs)
- NOT: `ST` (stone + redstone torch); OR: `S/T/R` (stone, torch, dust);
  AND: `ST/TR`; Spike Trap: ` I /III/SSS` (iron ingots + stone);
  Prox Sensor: `IQI/SSS` (iron, quartz, stone); Toggle: `S/R/T`.

## Redstone engine (src/world.rs)
- New fields `gates: HashMap<pos, u8>` (facing 0..3) and
  `toggles: HashMap<pos, (u8, bool, bool)>` = (facing, output, last_back_input).
- `set_component_facing` handles gate/toggle blocks (horizontal facing from placement look
  vector, vertical fallback to south).
- `signal_into(cell, target, excited)`: whether `cell` emits into adjacent `target` —
  repeater_on only along its facing, observer_on only along its pulse direction, otherwise
  cell is in `excited` (powered dust, active source, active gate/toggle cell).
- `resolve_redstone` rewritten as a fixed-point loop (max 16 passes):
  1. clear power/powered/excited; seed sources (torch, ON plate, active prox sensor, ON
     lever), active repeaters/observers, active gates and toggles (front cell only);
  2. dust BFS with −1 attenuation, receivers marked `powered`;
  3. evaluate gates: `back = signal_into(pos − dir)`, `side = side_a || side_b`
     perpendicular; NOT = !back, AND = back && side, OR = back || side; changed → repeat;
  4. toggles: `input = signal_into(back)`; rising edge flips stored output and block id
     (TOGGLE_OFF/TOGGLE_ON); `last` tracks the previous input; changed → repeat.
- Receiver pass arms/disarms `SPIKE_TRAP` ↔ `SPIKE_TRAP_ARMED` via `powered`.
- `set_sensor(x,y,z,on)`: swaps `PROX_SENSOR` ↔ `PROX_SENSOR_ON`, marks redstone dirty.
- Save/load: trailing section tag `0xF4` — gate count + sorted (x,y,z,facing); toggle count
  + sorted (x,y,z,facing,output,last). Omitted when both maps empty; old saves load fine.

## Renderer (src/render.rs)
- Placement: gates and toggle added to component-facing list; gates/toggles use horizontal
  look direction.
- `tick_redstone_devices(dt)` called after `resolve_redstone_if_dirty` in the playing tick:
  - every 0.25 s scans nearby `redstone_cells` for prox sensors, active when player < 6 or
    mob/villager/wanderer < 5 blocks, calls `world.set_sensor` + `net_block_changed`
    (host/local only for LAN);
  - armed spike traps: player damage 3.0 with 0.8 s cooldown + hurt sound/particles;
    mobs and villagers lose 2 hp (0.35 s `hurt_timer` cooldown, host/local only).
- Fields `sensor_timer`, `spike_cd`, reset with the world.

## Tests
- `world::tests::logic_gates_and_toggle_follow_truth_tables` (NOT/AND/OR truth tables,
  toggle rising-edge latch).
- `world::tests::spike_trap_arms_and_proximity_sensor_switches`.
- `world::tests::gate_and_toggle_state_save_roundtrip` (0xF4).
- `items::tests::logic_gate_recipes_and_drops`.
- 207 passed (`cargo test --release --offline`).
