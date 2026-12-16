# MainCraftRust mods

Drop a folder with `mod.json` (or a single `.json` file) here. The **MODS** screen in the main menu
(key `O`) lists mods, shows parse errors, toggles enabled/disabled and reorders them; changes apply
on the next launch and are saved in `mods/state.txt`.

Minimal example (also see `example_mod/mod.json`):

```json
{
  "id": "my_mod",
  "name": "My Mod",
  "version": "1.0",
  "description": "short text",
  "items": [
    {"id": "ruby", "name": "Ruby", "color": [214, 44, 76], "max_stack": 64, "food": 4.0}
  ],
  "blocks": [
    {"id": "ruby_block", "name": "Ruby Block", "color": [214, 44, 76], "hardness": 2.0}
  ],
  "recipes": [
    {"result": "my_mod:ruby", "count": 1, "pattern": ["QQ", "QQ"], "key": {"Q": "quartz"}},
    {"result": "my_mod:ruby_block", "count": 1, "pattern": ["RRR", "RRR", "RRR"], "key": {"R": "my_mod:ruby"}}
  ],
  "loot": [
    {"item": "my_mod:ruby", "min": 1, "max": 2, "chance": 0.25, "target": "zombie"}
  ]
}
```

- Item ids are local (`ruby`), references use `mod_id:item_id` for mod items or vanilla names
  (`stick`, `diamond`, `oak_planks`, `cobblestone`, `iron_ingot`, `quartz`, `torch`, block names...).
- Recipes are shaped 1–3 rows/columns (`pattern` + `key`), loot targets: `zombie`, `cow`, etc.,
  `all_mobs`, `chest`, or `all`.
- Up to 3 mod items (tiles 253..255) and 12 mod blocks (ids 136..147, tiles from free atlas slots); items support optional `"damage"`, `"cooldown"`, `"reach"`, `"durability"` for weapons. Change the mods folder with `MCR_MODS_DIR`.
