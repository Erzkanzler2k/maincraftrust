# Deeper LAN multiplayer — Spec

## Transport (src/net.rs)
- New structs: `NetStack { id, count, dur, ench }`, `QuestNet { kind, target, need, progress, reward_item, reward_count }`.
- `NetPlayer.health: f32`; `Move` carries `hp`.
- `Welcome` adds `achievements: Vec<String>`.
- ClientMsg: `HitPlayer`, `ChestGet`, `ChestSet`, `ItemSpawnReq`, `ItemPickup`, `Achieve`, `Quests`.
- ServerMsg: `Chest`, `Damage`, `GiveItem`, `ItemSpawn`, `ItemRemove`, `Achievement`, `Quests`.
- HostEvent: matching variants; host validates/clamps all fields (damage ≤30, coords range,
  chest slots ≤27 and count 1..64, quest progress ≤ need, achievement key charset) and exposes
  `player_pos(id)` for distance checks.
- Test `host_validates_pvp_chest_and_shared_item_messages`.

## PvP (src/render.rs)
- Remote player ray-box target (`ray_aabb`, body 0.64×1.85) integrated with block/mob/villager
  target priority; breaks don't trigger when a player is under the crosshair.
- Left-click attack: cooldown/damage/reach/durability from held item; host sends `Damage`
  directly to target client, client sends `HitPlayer` (host verifies attacker/target within
  10 blocks; target id 0 = host applies to own player).
- `Damage` handler applies `player.damage` (armor/creative handled locally), plays
  `PlayerHurt`, shows `HIT BY <name>`; remote nameplates append `N HP` when hurt.

## Shared chests
- `open_inventory`: clients request `ChestGet`, host rolls generated loot once and replies
  `Chest`; host rolls loot on open as before.
- `update_chest_sync` each frame while a chest UI is open: host broadcasts its changes;
  client (only after first authoritative `Chest`, `chest_sync_ready`) sends full 27-slot
  `ChestSet`. Host validates distance ≤12 blocks and CHEST/BARREL block, applies and
  broadcasts `Chest`. Server echo is adopted as the baseline (no echo loop).
- HostEvent::Block: player-placed containers from clients start empty on host; breaking a
  container on client makes host drop its content as shared items; client `break_block`
  skips local container drops.

## Shared item drops
- `ItemEntity.net_id: u32`; host allocates ids and broadcasts `ItemSpawn`; client local
  spawns are routed via `ItemSpawnReq` (host validates distance ≤16 and spawns authoritatively).
- Host pickups broadcast `ItemRemove`; client pickup sends `ItemPickup` (host checks ≤6 blocks,
  removes, broadcasts `ItemRemove`, sends `GiveItem` to picker). Client skips local inventory
  pickup logic for shared items.
- Conversion helpers `to_net_stack` / `from_net_stack` clamp counts to stack limits and keep
  tool durability/enchantments; tested in `net_stack_chest_and_quest_roundtrips`.

## Shared progress
- Achievements: `ach` on host broadcasts `Achievement`; on client sends `Achieve`; host
  validates key, unlocks in host world, broadcasts. `Welcome` delivers existing achievements.
- Quests: `last_quest_net` snapshot diffed each frame — host broadcasts `Quests`, client
  sends `Quests` to host; host applies (`completed = max`, active quest from net) and rebroadcasts.
- Crops: HostEvent::Block registers client-planted crop stage-0/1 timers on host and clears
  them when the block becomes non-crop; host growth is broadcast as block edits.

## Tests
- 174 passed (171 prior + net validation test + render conversions test + ray test).
