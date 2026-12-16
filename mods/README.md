# Mods & Minecraft packs

`mods/` accepts three kinds of content:

1. **Native mods** — folders with `mod.json` (items, blocks, shaped recipes, loot; see
   `example_mod/`) or standalone `.json` manifests.
2. **Minecraft-style data packs / resource packs** — folders or `.zip`/`.jar` files with
   `pack.mcmeta` / `fabric.mod.json` / `data/` / `assets/`:
   - `data/<ns>/recipe(s)/*.json` — `minecraft:crafting_shaped` and `crafting_shapeless`
     (vanilla and mod item names are mapped to our items; shapeless recipes use a canonical
     1×1/1×2/1×3/2×2 layout);
   - `data/<ns>/loot_table(s)/...json` — item pool entries added to chest or matching mob loot;
   - `assets/<ns>/textures/block(s)/*.png` and `item(s)/*.png` — 16×16 RGBA textures
     (any size is resampled) replace the atlas tiles of matching blocks/items (vanilla names
     or `<modid>:<name>` for mod items/blocks);
   - a root `mod.json` inside the same folder/zip is loaded too, so a pack can both define
     native items/blocks and ship Minecraft data/assets.
   (see `example_mc_pack/`).
3. **Minecraft mod jars** — dropped in `mods/` as `.jar`/`.zip` or a folder. Java bytecode
   cannot run in this engine; if the jar contains `mod.json` and/or `data/` + `assets/`,
   those recipes, loot tables and textures are imported automatically (shown in the MODS
   screen description as `[MC data/assets: ...; Java code skipped]`).

Shaderpacks live in `shaderpacks/` — see `shaderpacks/README.md`.
