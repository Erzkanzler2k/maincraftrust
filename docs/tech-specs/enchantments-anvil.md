# Enchantments & anvil — Spec

## ItemStack
- New field `ench: u16`, 2 bits per enchantment, 6 enchantments:
  0 Sharpness, 1 Protection, 2 Efficiency, 3 Unbreaking, 4 Looting, 5 Fire Aspect
  (levels 0..3; max 3). Helpers in items.rs: ench_level, set_ench_level, roman,
  enchant_summary, enchant_cost(next)=3*next, enchant_valid(id, kind), wears_down(st).
- Item ids 346 Amethyst Shard (1 amethyst block -> 4 shards).
- Anvil recipes: 5 iron ingots + 3 oak planks -> ANVIL block.

## Mechanics
- Sharpness: attack_damage wrapper adds +1.5*level.
- Protection: Player::damage sums armor Protection levels, reduces damage by 6% per level
  capped at 50% after armor points.
- Efficiency: break_time multiplies matching tool speed by 1 + 0.3*level.
- Unbreaking: durability wear sites call wears_down(st) (hash pseudo-random skip chance
  level*25%) for held tools, bow/crossbow, shield/tower shield, armor pieces.
- Looting: mob death loot count +level for stackable drops (cap max_stack).
- Fire Aspect: melee hit sets target mob.burning = max(burning, 2+level).

## Block & UI
- Block ANVIL id 137 (BLOCK_COUNT 138), cube OBSIDIAN top/bottom + STONE_BRICKS side,
  hardness 3.5, drop ANVIL. Mod block base shifted to 138, count 10 (tile 95 freed from mod list).
- Sfx family: ANVIL uses Metal block voice; OpenStation plays place sound.
- InvUi::Anvil: slot (UiSlot::AnvilSlot) holds one ItemStack (returned on close), 6 enchant
  rows (UiSlot::AnvilEnchant(k)) showing current level, next level and shard cost; click
  upgrades, consumes shards in survival, toast + Craft sound, achievement "enchant".
- stack_label appends enchant summary; draw_stack_icon draws purple corner marker.
- Achievements list 24 -> 25.

## Save
- Trailing optional section after achievements: tag byte 0xEC, then sparse lists:
  player inv+armor entries (u8 index 0..39, u16 ench), backpack entries (u8, u16),
  chest entries (x,y,z i32, u8 slot, u16 ench), furnace entries (x,y,z, u8 slot 0..2, u16).
  Omitted entirely when nothing is enchanted (old saves/format unchanged).
