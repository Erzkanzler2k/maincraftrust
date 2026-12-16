# Villagers & Trading — Technical Spec

## Context

Villages are generated deterministically (`World::build_village`) with 5 houses and no
inhabitants. This adds villagers with professions, barter trading, simple daily AI, combat
interaction and audio cues. No new blocks, items or currency; save format stays MCR4 — villagers
are derived deterministically from the village seed and respawn when the player returns.

## Requirements (from grill)

- **4 villagers per village**, one per profession: Farmer, Smith, Trader, Shepherd (all four
  professions appear in every village, assignment deterministic from village hash).
- **Alive and vulnerable**: 20 HP, wander around the village in daytime, go home at night,
  flee when hurt or when a zombie is close, can be killed by the player and bitten by zombies
  (2 HP per bite, 1 s cooldown), drop nothing.
- **Barter, no new currency**: each villager offers 3 deterministic trades from a profession
  pool of 4. Trade = player gives `give_count × give_id`, receives `receive_count × receive_id`.
  Trade UI opens on RMB over a villager; click on an offer executes it if the player has enough.
- **Deterministic, no MCR5**: village plan (positions, professions, trades) is a pure function of
  `(world.seed, rx, rz)`. Villagers spawn when the player comes within 80 blocks of a village
  center and despawn beyond 128 blocks. Deaths are remembered per session; re-entering the game
  restores the village.
- **Rendering**: box model like mobs (robe, head with face, crossed arms, legs), added to the
  shared mob mesh buffers so they cast shadows and get hurt flashes.
- **Sound**: `VillagerAmbient`, `VillagerHurt`, `VillagerDeath` events synthesized like other mobs.

## Non-Goals

- No villager children, breeding, gossip/reputation, curing, iron golems, schedules with beds.
- No dynamic prices, limited trade uses, restock timers.
- No new blocks (emerald ore etc.) or items.

## Decomposition

- **items**: `Inventory::remove_item(id, n) -> bool` for atomic trade payment.
- **world**: hoist `VILLAGE_HOUSES` const + `World::village_doorsteps(wx, wz) -> Vec<(i32,i32)>`.
- **mobs**: expose `move_mob` as `pub(crate)`.
- **villagers** (`src/villagers.rs`): `Profession`, `TradeOffer`, trade pools, `Villager`,
  `VillagePlan`, `village_plan`, `update_villagers`, `ray_villager`, `build_villager_mesh`,
  `try_trade` (inventory-level barter with leftover return).
- **sound**: 3 new `Sfx` events + bank recipes + test coverage.
- **render**: state (`villagers`, `villager_villages`, `dead_villages`), spawn/despawn near
  villages, per-frame update + mesh + shadow draw, player attack/RMB targeting, `InvUi::Trade`,
  `UiSlot::TradeOffer`, trade panel UI, sounds.
- **README**: villagers/trading section, controls, trade table, tests count.

## Trade pools (barter)

| Profession | Offer (give -> receive) |
|---|---|
| Farmer | 12 oak planks -> 3 cooked porkchop; 8 cobble -> 2 steak; 16 sticks -> 4 cooked mutton; 8 oak log -> 4 cooked porkchop |
| Smith | 6 coal -> 1 iron ingot; 4 iron ingot -> 1 iron pickaxe; 3 iron ingot -> 1 iron sword; 4 gold ingot -> 1 diamond |
| Trader | 8 string -> 1 iron ingot; 6 bone -> 1 gold ingot; 24 cobble -> 4 glass; 1 gold ingot -> 8 glass |
| Shepherd | 6 string -> 2 white wool; 4 white wool -> 2 cooked mutton; 8 oak planks -> 3 white wool; 6 white wool -> 4 sticks |

Each villager deterministically skips one pool entry (3 of 4 offers). Tools are granted with full
durability via `ItemStack::new`.

## Villager AI

- Timers: `hurt_timer`, `flee_timer`, `ambient_timer` (5–13 s, cue only when player < 16 blocks).
- Threat: zombies within 12 blocks when player is farther than 12 blocks are steered toward the
  villager (wander_dir refreshed every tick); biting range 1.3 horizontal / 1.8 vertical.
- Flee: runs away from `flee_from` for `flee_timer` at 3.0 b/s.
- Night (`daylight < 0.3`): walks back to the doorstep (`home`), idles within 1 block.
- Day: wanders within 12 blocks of the village center; blocked movement picks a new direction.
- Physics via `mobs::move_mob` (hw 0.3, h 1.85, step-up enabled); below y=-10 dies.
- Signs: ambient/hurt/killed coordinates returned in `VillagerEvents`, renderer maps to `Sfx`.

## Acceptance criteria

- `cargo test` covers: deterministic village plan (4 villagers, all 4 professions, 3 valid offers
  each, positions near village center, trades from their profession pool); trade pool validity and
  deterministic selection; `try_trade` (not enough leaves inventory untouched; success moves exact
  amounts; tools full durability; leftover returned with full inventory); AI (stays near village,
  reaches/keeps home at night, flees when hit, zombie bites reduce health, death emits killed
  event and removes villager); `ray_villager`; villager mesh sane; inventory `remove_item`.
- Trade UI opens on RMB over villager, executes offers on click, `E`/`Esc` close; LMB damages.
- Existing tests stay green; README updated.
