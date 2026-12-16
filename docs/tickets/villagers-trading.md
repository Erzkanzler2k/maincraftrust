# Villagers & Trading — Tickets

Parent: `docs/tech-specs/villagers-trading.md`

| ID | Title | Depends on | Files |
|---|---|---|---|
| TK101 | Inventory::remove_item + village doorstep helpers + expose move_mob | — | src/items.rs, src/world.rs, src/mobs.rs |
| TK102 | villagers module: professions, trades, plan, try_trade | TK101 | src/villagers.rs, src/main.rs |
| TK103 | villager AI, rays, mesh, events | TK102 | src/villagers.rs |
| TK104 | sound cues for villagers | TK102 | src/sound/events.rs, bank.rs, engine.rs |
| TK105 | renderer integration: spawn/update/mesh/combat/trade UI | TK103, TK104 | src/render.rs |
| TK106 | README + push | TK105 | README.md |

## TK101 — world/items helpers
- `Inventory::remove_item(&mut self, id: u16, n: u32) -> bool` (atomic; false if insufficient).
- `pub const VILLAGE_HOUSES` in world.rs; `World::village_doorsteps(wx, wz) -> Vec<(i32, i32)>`
  outside each house door; build_village uses the const.
- `mobs::move_mob` becomes `pub(crate)`.
- Tests: remove_item atomicity, doorsteps match house layout (5 spots outside footprint).

## TK102 — villagers core
- `Profession`, `TradeOffer`, 4 pools, `trades_for`, `Villager::new`, `VillagePlan`,
  `village_plan(world, rx, rz)`, `try_trade(&mut Inventory, &TradeOffer)`.
- Tests: determinism, professions distinct, offers valid (item ids resolve, counts > 0, 3 per
  villager, subset of pool), positions within village bounds, try_trade success/failure/leftover.

## TK103 — villager AI/interaction/mesh
- `update_villagers`, `VillagerEvents`, `ray_villager`, `build_villager_mesh`.
- Tests: wander stays near village, night returns home, flee, zombie bite, death removed,
  ray hit/miss, mesh vertex/index counts and positions finite.

## TK104 — sounds
- `Sfx::VillagerAmbient`, `VillagerHurt`, `VillagerDeath`; bank recipes (voice ~120-160 Hz);
  engine event gain table unchanged; tests event sanity + included in dump demo.

## TK105 — renderer
- Fields + spawn/despawn by proximity (`village_plan` for region cells around player), dead set.
- `InvUi::Trade(usize)`, `UiSlot::TradeOffer(usize)`, `build_trade_ui`, click handler `try_trade`
  + toast/audio; RMB on villager opens trade; LMB hits villager (damage, knockback, particles,
  sound); mesh appended into mob buffers; audio cues from `VillagerEvents`.
- Verify: compile, unit tests, shader/WGSL test unaffected.

## TK106 — README + push
- Villagers/trading section, controls (RMB trade, LMB hit), trades table, structure (`villagers.rs`),
  tests count, "Чего пока нет" keeps trading/villagers removed.
