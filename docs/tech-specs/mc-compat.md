# Minecraft mods & shaders compatibility — Spec

## packfs.rs
- read_source(path): recursive folder walk (depth<=8, <=6000 files, 16MB cap) or zip/jar reader
  (EOCD scan, central directory, stored method 0 + deflate method 8 via flate2). Only keeps
  wanted files: mod.json, pack.mcmeta, pack.json, fabric.mod.json, mcmod.info,
  data/**/*.json, assets/**/*.png|json, shaders/*, META-INF/*.
- decode_png_16: png crate decode (EXPAND + STRIP_16) to 16x16 RGBA nearest-neighbour tile.

## mods.rs
- New ModState.textures: Vec<(u8 atlas_tile, [u8;1024] RGBA)>, exposed via texture_patches().
- load_from_dir discovers: own mod folders with mod.json; *.json manifests; MC packs (dirs with
  pack.mcmeta/data/assets/fabric.mod.json/META-INF; .zip/.jar files) via packfs.
- MC pack manifest: embedded root mod.json if present, else synthesized from fabric.mod.json or
  pack.mcmeta (id/name/version/description).
- Phase 2b for enabled packs with files:
  * data/**/recipe(s)/*.json -> crafting_shaped / crafting_shapeless conversion into
    ModRecipeDef (vanilla + mod item names resolved; common tags planks/logs/coals/stone tools;
    shapeless canonical layout 1x1/1x2/1x3/2x2).
  * data/**/loot_table(s)/*.json -> item pool entries -> ModLootDef (target from entities/<mob>
    path, otherwise chest; chance 0.75, count 1-2).
  * assets/<ns>/textures/{block(s),item(s)}/*.png -> decoded atlas tile patches for mapped
    vanilla blocks/items (top/bottom/side tiles) and <modid>:<name> mod items/blocks.
  * counts appended to entries and note "[MC data/assets: ...; Java code skipped]" added;
    pure Java jars get a "code cannot run" note.
- vanilla_item extended with common MC aliases, tool/armor names (wooden/stone/iron/gold/
  diamond/copper/netherite + pickaxe/axe/shovel/sword, leather/iron/gold/diamond/steel armor).
- atlas.apply_mod_textures(buf) applies patches after paint_mod_tiles/paint_player_tiles.

## shaderpacks.rs
- PostParams { bloom, godrays, saturation, contrast, exposure, vignette, grain, sharpen,
  caustics, warmth, wind, waves } with defaults matching the tuned renderer and clamped ranges.
- load_all(dir): implicit DEFAULT pack + folders/zips with pack.json (JSON overrides);
  GLSL packs (shaders/*.fsh/.vsh/.glsl/properties) listed with glsl=true and note.
- init(dir): active pack from MCR_SHADER_PACK env or active.txt; save_active writes active.txt.
- Renderer: loads packs at startup, Key K cycles packs (toast + saved selection), applies
  PostParams to Globals shader0..2 every frame.

## Shaders/WGSL
- Globals (Rust + GLOBALS_WGSL + POST_WGSL full layout) gains shader0..2 vec4:
  shader0 = [bloom, godrays, saturation, contrast]
  shader1 = [exposure, vignette, grain, sharpen]
  shader2 = [caustics, warmth, wind, waves]
- POST_WGSL uses them for exposure, caustics, bloom weights, god ray strength, sharpen,
  saturation, contrast, warmth tint, vignette, grain.
- TERRAIN_WGSL vs_terrain scales water swell by waves and plant/leaf sway by wind.
