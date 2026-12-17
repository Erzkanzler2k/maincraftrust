# Furniture & decor — Spec

## Blocks (src/block.rs)
- Ids 161..169: CHAIR, STOOL, WARDROBE, TABLE_LAMP, FLOOR_LAMP, CARPET_RED,
  CARPET_BLUE, CARPET_GREEN, PAINTING; BLOCK_COUNT = 170; MOD_BLOCK_BASE = 170
  (mod slots 170..174).
- Tiles reused: planks for chair/stool/wardrobe; lantern + iron ingot for lamps;
  wool colors for carpets; gold block frame + autumn leaves canvas for painting.

## Meshing & light (src/mesh.rs)
- Shape ids added to the emit_shape dispatch list.
- emit_shape boxes:
  - CHAIR: seat, backrest, 4 legs; STOOL: seat + 4 thin legs;
  - WARDROBE: cabinet body, top cornice, two door knobs;
  - TABLE_LAMP: base, stem, shade; FLOOR_LAMP: base, pole, shade;
  - carpets: thin slab 0..0.06; PAINTING: canvas slab + bottom stand bar.
- light_emission: TABLE_LAMP and FLOOR_LAMP emit 12.

## Recipes (src/items.rs)
- chair `P / PP / SS` (P=OAK_PLANKS, S=stick); stool `PP / SS`;
  wardrobe `PPP / P P / PPP`; table lamp `L / I` (lantern+iron ingot);
  floor lamp `L / S / I`; carpets `WW` -> 3 (red/blue/green wool);
  painting `WW / SS` (white wool + sticks).

## Tests
- `furniture_shapes_and_lamp_light` (mesh/light), `furniture_and_decor_recipes`
  (recipes + item props); 192 passed.
