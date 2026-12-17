# Items batch 4 — Spec
- Ids 382..397: Recall Pearl, Diamond Drill, Healing Salve, Steak Sandwich, Smoke Bomb,
  Titan Alloy, Katana, Pike, Flanged Mace, Frost Dagger, Crafting Kit, Golden Fish Stew,
  Potion of Regeneration, Cloud Feather, Fish Bait, Titan Maul; armor tier 4 ids 403..406
  (TITAN_ARMOR_BASE): armor_info/points [5,12,9,5]/durability [520,760,700,620], names TITAN,
  diamond armor tile; ItemStack durations for drill/katana/pike/mace/frost dagger/titan maul.
- Recipes: recall pearl ender pearl+gold->2; drill 3 diamond+2 steel+stick; salve white+blue
  flower+cave moss->2; steak sandwich steak+bread; smoke bomb gunpowder+string+coal->2; titan
  alloy heart+steel->2; katana 2 steel+stick; pike 3 iron+2 sticks; mace 3 steel+2 sticks;
  frost dagger sapphire+stick; crafting kit iron+crafting table; golden fish stew golden fish
  +fish stew; cloud feather mana crystal+string->2; fish bait string+rotten flesh->4; titan
  maul 3 alloy+2 sticks; titan armor 4 recipes from Titan Alloy.
- Brewing: Potion of Regeneration (empty bottle + golden fish + dandelion) -> EFFECT_REGEN 25s.
- Mechanics:
  * Diamond Drill: break_time uses Pickaxe tier 3 with effective speed 14.0; wears durability
    in break_block.
  * Recall Pearl: Overworld only -> teleport to spawn surface (ensure chunk + column height),
    particles/UiOpen; rejected in other dimensions.
  * Healing Salve: +6 HP (not if full).
  * Crafting Kit: opens InvUi::Survival{table:true} anywhere.
  * Cloud Feather: velocity y max 12.
  * Fish Bait: consumed at fishing cast, wait *= 0.45.
  * Smoke Bomb: ThrownKind::Smoke (speed 16, gravity 7, fuse 1.6); smoke_burst spawns 46 dark
    particles, pushes mobs within 7 and sets attack_cooldown >= 3, fuse 0, CreeperHiss.
  * Golden Fish Stew applies regen 5s when eaten; Steak Sandwich food 11.
  * Durability bars for all new durable weapons/drill; Titan armor via armor_info table.
