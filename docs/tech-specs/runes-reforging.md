# Runes & reforging — Spec

## Enchantments (src/items.rs)
- ENCHANT_COUNT 8; new ENCH_LIFESTEAL = 6 ("VAMPIRISM") and ENCH_SWIFT = 7 ("SWIFTNESS").
- enchant_valid: lifesteal only melee; swift on melee + dig tools.
- attack_cooldown: after base cooldown, multiplied by `1 - 0.08 * swift_level` (mod cooldown
  still short-circuits).
- Save enchant masks widened from 0x3FFF to 0xFFFF (all 16 bits).

## Runes (src/items.rs, src/player.rs, src/render.rs, src/world.rs)
- Items 432..436: BLANK_RUNE, RUNE_FIRE, RUNE_FROST, RUNE_STORM, RUNE_BLOOD; `is_rune(id)`.
- Recipes: blank = STONE_BRICKS + QUARTZ -> 2; fire = blank + ruby; frost = blank + sapphire;
  storm = blank + amethyst shard; blood = blank + redstone dust.
- `Inventory.runes: [Option<ItemStack>; 3]` + `has_rune(id)`; `is_empty` includes runes.
- Save trailing tagged section 0xF0 (3 stacks), after accessories 0xEF; omitted when empty.
- UI: `UiSlot::RuneSlot(usize)`; 1×3 row under the accessory grid; left column widened to
  3 slots; click_rune_slot equips/unequips/swaps only `is_rune` items, unlocks `runesmith`.
- Death drops runes with accessories/armor/inventory.
- Effects:
  * Player::rune_damage_bonus: fire +2, frost +2, storm +3.
  * Added to melee damage in villager/mob/PvP attack branches.
  * Mob hits: fire sets burning >= 3 s; frost dampens velocity ×0.35 and forces attack
    cooldown >= 1.2 s; storm 25% proc deals +4 damage with Thunder sound + particles.
  * weapon_on_hit: Soulblade +1.5, Vampirism +0.5/level, Blood Rune +1.0 HP (non-creative).
  * Swiftness movement: held item swift level adds +3% speed per level in Player::step.

## Reforging (src/render.rs)
- `UiSlot::AnvilReforge`; anvil UI adds a REFORGE row (panel height +row).
- `apply_anvil_reforge`: needs an enchantable item; costs 6 amethyst shards (free in
  creative); gathers valid enchant kinds, clears ench, distributes `cur_total + 1` levels
  randomly (cap ENCHANT_MAX per kind, max valid*3), updates anvil_item, unlocks `runesmith`,
  plays craft sound, toast with new summary.
- Achievement LIST 38: `runesmith` (Runesmith).

## Tests
- `runes_and_new_enchants_work`, `runes_and_new_enchants_save_roundtrip`, accessory/player
  rune bonus assertion in `accessories_apply_passive_effects`.
- 184 passed.
