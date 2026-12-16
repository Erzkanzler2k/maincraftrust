# Backpack & storage — Spec
- Item Backpack (270+ id 275, craft: chest framed by 8 oak planks) opens a portable 9-slot
  container via right-click (InvUi::Backpack UI with BackpackSlot clicks, same stack rules as chest).
- Contents stored in Player.backpack [Option<ItemStack>; 9], PlayerSave copies it; world save
  appends 9 stacks (5 bytes each) after the village trailing section; old saves without them load
  with an empty backpack.
- Inventory sort: `Inventory::sort_slots` merges same-type stacks up to max_stack, sorts by id/dur
  and compacts into slots 0..; bound to R while any inventory UI is open.
