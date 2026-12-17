# Farming & cooking — Spec

## Blocks (src/block.rs)
- 12 crop plant blocks 143..154, 3 stages per crop: WHEAT_0..2, CARROT_0..2, POTATO_0..2, TOMATO_0..2.
  All `BlockKind::Plant`, drop AIR (custom harvest), reuse atlas tiles:
  wheat TALL_GRASS/FERN/DRY_GRASS; carrot TALL_GRASS/FERN/WHITE_FLOWER;
  potato TALL_GRASS/FERN/BLUE_FLOWER; tomato FERN/TALL_GRASS/POPPY.
- `BLOCK_COUNT = 155`; `MOD_BLOCK_BASE = 155` (mod block slots 155..159).
- Helpers: `is_crop(id)`, `crop_stage(id)` (0..2 or 255), `crop_base(id)`, `crop_next(id)`.

## Items (src/items.rs)
- Ids 398, 399, 407..415 (400..402 mod items, 403..406 Titan armor untouched):
  ITEM_SEEDS 398, ITEM_CARROT 399 (food 3), ITEM_POTATO 407 (food 1),
  ITEM_BAKED_POTATO 408 (food 6), ITEM_TOMATO 409 (food 3), ITEM_FERTILIZER 410,
  ITEM_GARDEN_SALAD 411 (food 9), ITEM_ROASTED_VEGGIES 412 (food 10),
  ITEM_POTATO_SOUP 413 (food 10, stack 16), ITEM_FARMERS_PIE 414 (food 12, stack 16),
  ITEM_SPICED_TOMATO_STEW 415 (food 13, stack 16).
- `smelt_result(ITEM_POTATO) -> ITEM_BAKED_POTATO`.
- Recipes: fertilizer bone+rotten flesh -> 2; garden salad tomato+carrot+dandelion;
  roasted veggies carrot+potato+tomato; potato soup 2 potato+red mushroom+bread;
  farmers pie wheat x3 + carrot+potato+tomato; spiced tomato stew 2 tomato+red mushroom+steak.
- `seed_crop_block(item)` maps seeds/carrot/potato/tomato to stage-0 crop block.
- `crop_harvest(block, rng)`: ripe -> 1-2 produce + 1-2 seed items; young -> 1 seed item.

## World (src/world.rs)
- `crop_growth: HashMap<(i32,i32,i32), f32>` growth timers.
- `tick_crops(dt) -> Vec<((i32,i32,i32), u8)>`: stage threshold 12 s; multipliers season
  (spring 1.15, summer 1.25, autumn 0.75, winter 0.25), daylight (0.55+0.45*daylight),
  farmland below (1.0 else 0.25). Advances block via set_block, removes ripe/stale entries.
- Save section tag `0xEE` (count u32, per crop x/y/z i32 + timer f32); omitted when empty;
  old saves load unchanged.
- Test `planted_crops_grow_through_stages_and_save`.

## Renderer (src/render.rs) & achievements
- Right-click farming block (before potion/eat/placement):
  * Fertilizer on crop: advance one stage (or ALREADY RIPE toast).
  * Seeds/produce on farmland top face with air above: place stage-0 crop, add growth timer,
    sync block, consume item (not creative), unlock ach `farming`.
  * Shovel on GRASS/DIRT/PODZOL (above air/plant, clears plant above): becomes FARMLAND,
    wear shovel by 1 unless creative, particles + place sound.
- Crop growth ticked each playing frame on host only (`!net_is_client()`), broadcasts block
  changes; nearby growth emits a few particles.
- `break_block`: tall grass/dry grass/fern 45% seeds drop (kept existing 35% wheat drop);
  crop blocks remove growth timer and scatter `crop_harvest` drops (non-creative).
  Removing plant above when breaking support also clears crop timer.
- Creative block placement of a crop registers a growth timer when stage < 2.
- Eating new dishes applies regen: Garden Salad 3 s, Roasted Veggies 2 s, Spiced Tomato Stew 5 s.
- Achievement LIST 34: `farming` (Green Thumb — Plant your first crop).

## Tests
- New `farming_items_recipes_and_harvest`, `planted_crops_grow_through_stages_and_save`.
- Total: 171 passed.
