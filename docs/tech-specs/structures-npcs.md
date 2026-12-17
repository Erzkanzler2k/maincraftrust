# Structures & NPCs — Spec

## Structures (src/world.rs)
- `TRADEPOST_CELL = 320`, `HERMIT_CELL = 256`.
- `tradepost_site`: hash 1/3 cells, flat 11x11 in Plains/Forest/Savanna/GoldenSteppe/Moor/
  FlowerMeadow/BirchGrove, away from villages (14) and monuments (10).
  `build_tradepost`: plank/cobble platform, 4 oak-log posts, striped white/red wool awning,
  table/slab counter, 2 barrels, chest, torches.
- `hermit_site`: hash 1/3 cells, flat 7x7 in Forest/Taiga/Swamp/DarkForest/AutumnForest/
  BirchGrove, away from villages (12)/monuments (10). `build_hermit`: 5x5 log/plank hut
  with mossy/leaf roof, glass windows, chest, furnace, torch, glowing mushroom/moss garden.
- Placement loops in `place_new_structures` (padding 7 / 5).

## NPC module (src/npcs.rs)
- `NpcKind { Merchant, Hermit }`: deterministic names and greetings.
- `Wanderer { kind, pos, yaw, phase, timer, seed, site: Option<(i32,i32,u8)> }`.
- `shop_offers(kind, seed) -> Vec<(ItemStack, ItemStack, u8)>` (give, receive, stock):
  merchant sells blank runes/storm rune/backpack/ healing salves/golden bread;
  hermit sells regen & night-vision potions, fishing net, pearl, fertilizer.
- `pick_task(seed) -> (need stack, reward stack)` deterministic from six demand/reward pairs.
- `task_seed(world_seed, x, y, z)` hash helper.
- Tests `npc_shops_and_errands_are_valid_and_deterministic`.

## Renderer (src/render.rs)
- Fields wanderers, wander_spawn_timer, wander_event_cd, dialogue_npc, dialogue_line,
  shop_title, npc_task; reset on world load.
- `update_wanderers(dt)`: face player within 10 blocks, animate phase, tick temp timers,
  despawn far (>150 persistent / >110 temp); every 0.5 s scans nearby tradepost/hermit
  cells (within 90) and spawns persistent NPC (merchant at post centre, hermit at hut).
  Roaming encounter every 240-440 s (host/local, no duplicate temp): finds land spot
  12-22 blocks away, spawns merchant (65%) or hermit (35%) for 120 s with toast + sound.
- Rendering: `append_wanderers` boxes (merchant: orange shirt, dark hat, backpack; hermit:
  dark robe, green sash, staff with glow mushroom); HUD name tags within 40 blocks.
- Interaction: ray-AABB vs 0.7x1.9 box; prioritized against block/mob/villager/player
  targets; RMB opens `InvUi::Dialogue` (`open_npc_dialogue`), blocks breaking/mining.
- Dialogue UI (`build_dialogue_ui`, `UiSlot::NpcChoice(u8)`): name, wrapped line, 4 choices.
  `click_npc_choice`: TRADE fills `caravan_offers` with `shop_offers` and switches to
  `InvUi::Caravan` (dynamic `shop_title`); RUMORS calls `find_rumor` scanning nearby
  villages/crypt/arena/colosseum/forge/vault/deep forge/tradepost/hermit sites and formats
  compass direction + distance; TASK creates or delivers `npc_task` (consumes items, gives
  reward, unlocks `npc_errand`, updates line), LEAVE closes inventory.
- Achievement LIST 45 (`npc_errand`: Errand Runner).
- Tests: `trading_posts_and_hermit_huts_generate`; 203 passed.
