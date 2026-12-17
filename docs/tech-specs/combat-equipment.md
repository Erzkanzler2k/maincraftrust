# Combat & equipment — Spec

## Armor & items (src/items.rs)
- Tier 5 Dragon Armor: DRAGON_ARMOR_BASE = 452 (452..455); armor_item/armor_info extended;
  armor_points adds row [6, 14, 11, 6]; armor_durability row [600, 850, 780, 660]; names
  DRAGON HELMET/CHESTPLATE/LEGGINGS/BOOTS; tiles reuse diamond armor tiles.
- ITEM_DRAGON_SCALE 456 (stack 16), ITEM_TRIDENT 457 (dur 900, dmg 10, cd 0.65, reach +2.0),
  ITEM_BOOMERANG 458 (dur 400, dmg 7, cd 0.4, reach +0.3), ITEM_DRAGONBONE_GREATSWORD 459
  (dur 1500, dmg 13.5, cd 0.75, reach +0.8). All in enchant_valid melee & is_durable_held.
- EnderDragon loot adds 4-6 Dragon Scales alongside the egg.
- Recipes: dragon armor 4 standard patterns from Dragon Scale; Trident `PPP / S / S`
  (prismarine + steel ingots); Boomerang `PP / PI` (planks + iron); Greatsword `D / D / T`
  (scales + stick); Trial Altar ` O / OGO / O ` (obsidian + gold ingot).

## Trial Altar & Colosseum (src/block.rs, src/mesh.rs, src/world.rs, src/render.rs)
- Block 174 TRIAL_ALTAR (BLOCK_COUNT 175, MOD_BLOCK_BASE 175); pedestal shape in emit_shape.
- Structure: COLOSSEUM_CELL 384; `colosseum_site` hash 1/3, 15x15 flat in
  Plains/Savanna/Desert/Badlands, away from villages (18) and monuments (10);
  `build_colosseum`: sandstone/stone-brick floor, 3-high walls with 4 gates, gold-capped
  pillars, corner gold blocks + torches, TRIAL_ALTAR at centre with 4 torches.
- Renderer fields trial_wave/trial_timer/trial_center/trial_cd; Mob.trial flag (not saved).
- Right-click altar: starts wave 1 (blocked while active/recharging), spawns wave mobs in a
  4-7 block ring with trial=true.
- update_trial each frame: cancels if player >90 blocks away (kills trial mobs, CD 20);
  when all trial mobs dead, waits 3 s then next wave or finish: scatter 2 diamonds, 3 gold,
  Storm Rune, Golden Bread + 75% Dragon Scale, unlock achievement `trial`, CD 90 s.
- Wave compositions: 1) 3 zombies + 2 skeletons; 2) 2 raiders + 2 scorpions + crystal
  crawler; 3) Arena Champion + 2 raiders.

## Weapon mechanics (src/render.rs)
- ThrownKind adds Trident and Boomerang; throw_item sets trident speed 30 / life 2.2 /
  gravity 8, boomerang speed 18 / life 1.8 / gravity 4; both reusable (item stays, wears
  1 durability per throw, breaks at 0), not consumed.
- update_thrown: boomerang steers toward the player for life < 0.9 (max speed 24), pierces
  mobs (6 dmg, knockback, respects hurt_timer); trident hits like a heavy knife (9 dmg,
  kb 4) with thunder + prismarine particles; boomerang block hits just stop.
- append_thrown_items: trident stick + prismarine head; spinning boomerang two plank boxes.
- Greatsword cleave: on mob melee hit deals 50% damage to non-tamed mobs within 2.6 blocks
  of the target.
- Durability bars & stack labels include the three new weapons.
- Achievement LIST 43 (`trial`).

## Tests
- `dragon_armor_trial_altar_and_combat_gear`, `colosseum_generates_with_trial_altar`,
  mesh shape list includes TRIAL_ALTAR; 199 passed.
