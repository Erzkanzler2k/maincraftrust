# Items, weapons, utilities & data-driven mods — Spec
- Copper ore block 116 (pickaxe >= stone, raw copper -> furnace copper ingot); copper tools tier 4
  (speed 5, dur 190), obsidian tools tier 5 (speed 10, dur 2200, crafted from obsidian); mining
  rank mapping keeps copper between stone and iron.
- Spear (dmg 6, cooldown 0.55, reach +1.5, dur 180), Hammer (dmg 7.5, cooldown 0.78, dur 320),
  Shield (inventory item: halves damage + wears, dur 336). Tool wear covers these weapons.
- Compass HUD line to spawn direction/distance; Clock HUD day/time; Lantern held adds warm local
  light through shader `Globals.dim.w`; Rope Ladder block 117 can be placed on ground/wall and
  climbed (jump up, sneak hold, slow slide).
- Mods: `mods/` folder (or MCR_MODS_DIR): folders with mod.json or *.json; manifest supports
  items (name, color, max_stack, food), shaped recipes (pattern/key, 1..3), loot (item/min/max/
  chance/target). Up to 21 mod items (ids 400+, tiles 235+). Parse/resolution errors shown per
  mod. MODS menu (main menu button / O): list, toggle, reorder, errors, persists mods/state.txt;
  changes apply on next launch. Example mod in mods/example_mod.
