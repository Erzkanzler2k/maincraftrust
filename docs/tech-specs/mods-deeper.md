# Mods deeper — Spec
- Dynamic mod blocks: ids 136..147 (block::MOD_BLOCK_BASE, MOD_BLOCK_COUNT 12), def() dispatches
  to mods::mod_block_def; tiles from free atlas slots [58..63, 91..95, 119]; manifest "blocks"
  {id,name,color,hardness,solid,opaque}; BlockDef leaked; drop self; placeable/creative/recipes/
  loot/item_props/block_of_item support mod block ids; atlas paint_mod_tiles paints block tiles.
- Mod weapons: item manifest optional damage/cooldown/reach/durability; ItemStack dur,
  attack_damage/cooldown/reach, is_durable_held and held-tool wear use mod item stats.
- MODS screen displays block count; example mod includes ruby_sword and ruby_block.
