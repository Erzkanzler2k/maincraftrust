# Pets, farm & village expansion — Spec

## Crops & dishes (src/block.rs, src/items.rs, src/render.rs)
- Blocks 155..160: STRAWBERRY_0..2, CABBAGE_0..2 (Plant, drop AIR); BLOCK_COUNT = 161;
  MOD_BLOCK_BASE = 161 (slots 161..165). Tiles reuse TALL_GRASS/FERN/POPPY/LEAVES.
- `is_crop` range extended; `crop_base` grouping unchanged (groups of 3).
- Items 437..443: STRAWBERRY (food 2), CABBAGE (food 2), BERRY_PIE (food 10),
  COLESLAW (food 8), STUFFED_CABBAGE (food 13), STRAWBERRY_SMOOTHIE (food 5, stack 8),
  PET_WHISTLE (stack 1).
- `seed_crop_block`: strawberry -> STRAWBERRY_0, cabbage -> CABBAGE_0.
  `crop_harvest`: strawberry -> ITEM_STRAWBERRY, cabbage -> ITEM_CABBAGE (produce+seed same).
- Recipes: berry pie = 2 strawberry + 2 wheat; coleslaw = cabbage + tomato + dandelion;
  stuffed cabbage = 2 cabbage + steak + tomato; smoothie = 2 strawberry + empty bottle;
  pet whistle = bone + string + gold ingot.
- Eating effects (render): berry pie regen 3 s, coleslaw regen 2 s, stuffed cabbage regen
  4 s, smoothie Speed 12 s.

## Parrot pet (src/mobs.rs, src/sound/bank.rs, src/render.rs)
- `MobKind::Parrot` index 26, non-hostile, 6 HP, hw 0.22, h 0.62, speed 2.8; colorful wool
  model with wings/tail/beak; synthesized chirp voice.
- Passive spawn: 10% in Jungle/BambooJungle/GoldenSteppe (checked before other passive rolls).
- Tame: right-click with seeds/strawberry/cabbage; pet limit 4 (`tamed_pet_count`), toast
  `PET LIMIT (4)`, achievement `zookeeper` when reaching 4. Toggling sit/follow branch and
  >12 block teleport include Parrot. Tamed parrot AI follows player (hops when above) or
  sits; otherwise wanders slowly.
- Pet Whistle right-click: toggles all tamed non-dead pets: if any following -> all sit
  (`PETS: STAY`), else all follow (`PETS: FOLLOW`); `NO PETS` if none.

## Village reputation & trades (src/villagers.rs, src/render.rs)
- New `REP_HONORED = 35`; `reputation_tier(rep)` -> HOSTILE / SUSPICIOUS / NEUTRAL /
  FRIENDLY / TRUSTED / HONORED.
- `effective_offer`: discount 2 at Honored, 1 at Trusted, clamp >= 1.
- Pools expanded to 6 offers (choose 3 via trades_for): Farmer +strawberry->gold;
  Smith +2 diamond->Fire Rune; Trader +2 gold->2 Blank Runestone; Shepherd +3 white wool->
  Pet Whistle; Alchemist +8 redstone->Blood Rune.
- Trade UI shows tier + discount note.
- `click_trade_offer`: crossing TRUSTED gives 2 gold ingots + 4 bread; crossing HONORED gives
  1 diamond + 1 Golden Bread (toast VILLAGE GIFT).
- Achievement LIST 39 (`zookeeper`).

## Tests
- New `extra_crops_dishes_pets_and_village_goods`; updated villager tests for 6-offer pools
  and honored tier; 185 passed.
