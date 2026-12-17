# Accessories (rings / amulets / belts) — Spec

## Items (src/items.rs)
- Ids 416..424, all `max_stack: 1`:
  - rings: RING_HASTE 416, RING_STRENGTH 417, RING_FORTUNE 418;
  - amulets: AMULET_WARD 419, AMULET_REGEN 420, AMULET_TIDE 421;
  - belts: BELT_TRAVELER 422, BELT_FEATHER 423, BELT_STAMINA 424.
- `AccessoryKind { Ring, Amulet, Belt }`, `accessory_kind(id)`, `accessory_fits(slot, id)`
  (slots 0/1 rings, 2 amulet, 3 belt).
- `Inventory` gains `accessories: [Option<ItemStack>; 4]`; `has_accessory(id)`; `is_empty`
  includes accessories.
- Recipes: rings `GX` (gold + redstone/ruby/diamond); amulets `X / G G` (gold sides +
  steel/golden fish/sapphire); belts `XS / S` (charm + 2 strings: gold/cloud feather/bread).
- Test `accessory_recipes_cover_all_nine_items`.

## Passive effects (src/player.rs)
- Damage: Ward Amulet `amount *= 0.88` after fire resistance, before shield/armor wear.
- Strength bonus: `strength_bonus()` adds +1.5 for Ring of Strength (stacks with potion).
- Regen: Amulet of Regen heals `0.35 * dt` whenever hurt and alive.
- Movement (step): Ring of Haste ×1.15, Traveler's Belt ×1.10; Amulet of the Tide ×1.25 in
  water and upward swim target 5.4 (vs 4.4).
- Fall damage: Feather Belt halves the raw fall damage.
- Hunger: Stamina Belt multiplies exhaustion per metre by 0.65.
- Test `accessories_apply_passive_effects` (ward, strength, regen, haste, feather belt).

## Inventory UI (src/render.rs)
- `UiSlot::AccessorySlot(usize)`; 2×2 grid under the armor column in the survival tabs
  (armor column widened to 2 slots, panel top height matches the left column).
- `click_accessory_slot`: take/equip/swap by `accessory_fits`, dedups stack to 1, unlocks
  achievement `accessory` (Jewelry Box, LIST now 35).
- Death drops equipped accessories along with inventory/armor.
- Ring of Fortune: mining break time ×0.75; +25% chance of a duplicate ore drop (ores incl.
  copper/quartz/aether) and +25% chance of a bonus ripe-crop drop.

## Save (src/world.rs)
- Trailing tagged section `0xEF` after `0xEE`: 4 stacks via write_stack/read_stack, written
  only when at least one accessory is equipped; older saves load with empty slots.
- Test `accessories_save_roundtrip`.

## Tests
- 177 passed.
