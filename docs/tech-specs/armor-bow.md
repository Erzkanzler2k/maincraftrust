# Armor, bow and arrows — Technical Spec

## Items
- ITEM_BOW = 140 (durability 384, stack 1), ITEM_ARROW = 141 (stack 64).
- ARMOR_ITEM_BASE = 142: armor_item(tier, kind) = 142 + tier*4 + kind; kinds 0 helmet,
  1 chestplate, 2 leggings, 3 boots; tiers 0 wool, 1 iron, 2 diamond (12 ids).
- armor_info(id) -> Option<(kind, tier)>, armor_points(tier, kind):
  wool [1,3,2,1], iron [2,6,5,2], diamond [3,8,6,3]; armor_durability(tier, kind):
  wool [60,80,75,65], iron [165,240,225,195], diamond [363,528,495,429].
- Recipes: bow = (" ST","S T"," ST") sticks+string; arrows = stick over cobble -> 4;
  armor per material: helmet MMM/M M, chest M M/MMM/MMM, leggings MMM/M M/M M, boots M M/M M
  (3x3; wool / iron ingot / diamond).
- Atlas tiles 184 bow, 185 arrow, 186..197 armor (tier*4+kind).

## Inventory & saving
- `Inventory.armor: [Option<ItemStack>; 4]` (helmet, chest, leggings, boots); is_empty includes
  armor; write always writes the 4 armor stacks; read(r, version) reads them for version >= 6.
- World save bumps to MCR10 (parsed as version 6): player block now carries armor; MCR1..MCR9
  load with empty armor.

## Player damage
- `Player::damage` sums armor points of matching pieces: reduction = min(80%, 4% per point),
  reduces damage; every damaging hit wears each equipped piece by 1 durability (0 -> breaks and
  unequips). Creative stays immune.
- Death drops armor together with the inventory.

## UI
- New UiSlot::ArmorSlot(k); survival inventory panel has a 4-slot armor column on the left
  (panel widened, top area tall enough); click takes/places/swaps only armor of matching kind.
- Durability bar shows for armor and bow (draw_stack_icon).
- Shield-less; no armor rendering on the 3D preview.

## Bow & arrows
- Holding the bow (selected) and RMB charges 0..1 over 1 s; releasing with charge >= 0.2 and an
  arrow in the inventory fires a friendly arrow: speed 14+16*charge, damage 2+6*charge, consumes
  1 arrow, wears the bow by 1 (breaks at 0 with toast/ToolBreak), 0.35 s cooldown, BowShoot sound.
  No arrows -> toast NO ARROWS. While holding the bow, RMB does not open stations.
- mobs::Arrow gains `friendly: bool` (skeleton false). update_arrows only hits the player for
  non-friendly arrows; renderer checks friendly arrows against mobs/villagers AABBs, deals damage
  (villagers hurt + reputation penalty), plays ArrowHit and removes the arrow.

## Tests
- items: bow/arrow/armor recipes, props, durability init, armor_info/points tables.
- inventory: armor survives write/read (version 6) and drops on death path (render test n/a);
  older version read leaves armor empty.
- player: armor reduces damage (diamond full set ~80%), durability wears and breaks/unequips.
- world: MCR10 roundtrip keeps equipped armor; magic assertions updated.
- arrows: friendly arrow hits a mob/villager and not the player; legacy skeleton arrows unchanged.
