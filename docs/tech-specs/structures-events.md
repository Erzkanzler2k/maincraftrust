# Structures & events — Spec

## New structures (grid cells in place_new_structures)
- Cherry shrine (CHERRY_SHRINE_CELL 256, Biome::CherryGrove, hash %3, 7x7, flat <=5):
  cobble+planks platform, 4 cherry-log pillars, cherry-leaf/plank roof, chest, torch, flowers.
- Autumn cabin (AUTUMN_CABIN_CELL 256, Biome::AutumnForest, hash %3, 7x5):
  plank/autumn-log walls, glass windows, plank+leaf roof, chest, crafting table, furnace,
  torches, fence porch posts.
- Mushroom hut (MUSHROOM_HUT_CELL 224, Biome::MushroomFields, hash %3, radius 4):
  mycelium floor, mushroom-stem wall ring with door, red cap dome with white spots, chest,
  brown cap table, torch.
- Bandit camp (BANDIT_CAMP_CELL 192, Plains/Forest/Savanna/AutumnForest/FlowerMeadow, hash %2):
  dirt/grass flattened circle, cobble-ring campfire (log+torch), 3 wool tents with torches,
  barrels, chest, oak-fence palisade.
- Villages allowed in FlowerMeadow, CherryGrove, AutumnForest (village_site biome match).

## Events (Overworld, update_events)
- Wandering caravan: timer 90 s initial, 900–1500 s between spawns while daytime; spawns
  14–26 blocks from player on non-ocean surface; moves 1.35 b/s, turns when ground drops/rises
  >1 or hits sea, lives 260 s, despawns >150 blocks away. Offers (give, get, stock):
  wheat6->bread3 x4; iron8->steel2 x3; gold3->diamond1 x2; gold4->sapphire2 x2;
  iron10->minecart1 x1. Right-click trader opens InvUi::Caravan (UiSlot::CaravanOffer).
  Visuals: wagon box (planks+wool canopy), wheels, pack animal (horse skin/face+legs), 2 traders.
- Meteor shower: once per night (day index, daylight <0.22) with 55% chance; 5–8 meteors
  spawn 10–36 blocks away from y+42 with velocity 26 b/s toward terrain; trail particles
  every 0.025 s; impact carved sphere (r~3, keeps bedrock/chest/spawner, ~10% obsidian),
  drops 1–3 ITEM_METEOR_SHARD, Explosion sound, 4 damage + knockback within 5 blocks.
- Items: ITEM_METEOR_SHARD 328 (tile amethyst), ITEM_METEOR_BLADE 329 (tile obsidian sword,
  dmg 10.5, cd 0.38, dur 800; recipe 2 shards + stick).
- Achievements list extended to 22: caravan, meteor.
