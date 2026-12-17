# Fishing, transport & pets — Spec

## Items (items.rs)
- Ids 347..351: Fishing Rod (dur 64, durable, wears on catch), Raw Fish (food 2, smelts to
  Cooked Fish), Cooked Fish (food 5), Golden Fish (food 10, stack 16), Boat (stack 1).
- Recipes: rod ["  S"," TS","T  "] (2 string + 3 stick); boat ["P P","PPP"] (5 planks).
- is_durable_held includes rod; render durability bar supports rod.

## Fishing (render.rs)
- FishingState { bobber, wait, window, biting, cast_from }.
- find_water_target(eye,dir): ray-march 0.8..28 blocks; first WATER returns surface point
  (floor + 0.88), first solid non-water rejects.
- RMB with rod: if fishing active -> reel: when biting && window>0 roll loot, give_or_drop,
  Splash, ach fishing for fish kinds, wear rod (Unbreaking aware, break clears slot); otherwise
  cancel toast. If not fishing -> cast at water target (wait 2..6 s) with Splash; no water ->
  "AIM AT WATER".
- update_fishing(dt): cancels when cast point drifts >8 or bobber >30; wait counts down then
  biting window 2 s with toast/Splash; timeout resets wait; occasional ripple particles.
- Render: line from rod tip to bobber + bobber cross (red and bigger while biting).

## Transport (render.rs)
- Boat { pos, vel, yaw, phase }; fields boats, riding_boat, riding_horse.
- RMB with Boat on water target: spawn at surface, consume item, mount. RMB near boat (looking
  within 4.5 blocks) mounts. Shift dismounts.
- update_boat: camera-relative WASD target velocity 4.8, smooth lerp; moves only when water
  cell found at/near current y (surface = water y + 0.86); yaw follows velocity; bob phase;
  player rides at pos + 0.55.
- Horse: Mob gains ridden + sitting fields; update_mobs skips AI for ridden mobs.
  RMB Horse mounts (ridden=true) when not riding another vehicle; update_riding_horse uses
  camera-relative WASD speed 6.5, Space jump 8.6, gravity 28, mobs::move_mob collision, yaw/walk
  animation, player at pos + 1.35; Shift dismounts.
- Boats cleared on world/dimension reset; interaction disabled while riding cart/boat/horse.
- Mesh: append_boats hull/bulkheads/seats with bob; model rotation via yaw_offset.

## Pets (mobs.rs + render.rs)
- MobKind::Cat (index 22, 8 HP, passive, speed 2.8, orange wool body/face model, cat voice in
  sound bank, spawns in Plains/Forest/FlowerMeadow/BirchGrove passive rolls 0.30..0.40).
- Mob fields tamed/sitting/ridden; tamed cat/wolf follow player; sitting stops movement;
  tamed pets teleport near player when >12 blocks away.
- Tamed cats within 6 blocks make Creepers flee (fuse resets).
- RMB raw fish on untamed cat tames it; RMB bone on wolf tames (existing) + ach pet; RMB on
  tamed wolf/cat without bone toggles sitting. Achievements +2 (fishing, pet) => 28.
