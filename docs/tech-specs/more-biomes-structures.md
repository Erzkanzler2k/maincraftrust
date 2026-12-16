# More biomes & structures — Spec

## Biomes (Biome enum + column_info climate)
- Glacier: cold branch (temp_b < -0.2, temp_b < -0.30 && humid_b > 0.0); height raw+1.8;
  surface SNOW/ICE patches (perlin >= 0.05 -> ICE), sub ICE; snowy flag (ice on water),
  precip Snow; ice spikes allowed (Snowy|Glacier); dead bush rare; treasure chest loot.
- CrystalFields: weird 0.20..0.36 && temp -0.08..0.14 && humid 0..0.10; height raw+0.4;
  surface STONE (25% GRAVEL), sub STONE; crystal spires pass (cell 7, prob 0.38): GEODE_SHELL
  base + AMETHYST_BLOCK columns 2-5 tall, cross/plus clusters, SEA_LANTERN tip at tall>=4;
  small crystal buds in plant pass (r<0.035); treasure chest loot.
- Moor: final else branch temp -0.05..0.12 && moor_n > 0.18; height raw+2 + perlin*2.2;
  surface GRASS/DIRT; boulders pass (cell 9, prob 0.42): COBBLE/MOSSY_COBBLE clusters 1-2 high;
  plants: DRY_GRASS/TALL_GRASS/BLUE_FLOWER/WHITE_FLOWER/POPPY; sparse trees 0.05; horses.
- BirchGrove: humid branch before Forest: birch_n > 0.20 && temp -0.10..0.14 && humid < 0.18;
  height raw+0.8; surface GRASS/DIRT; trees prob 0.58 with forced BIRCH_LOG/BIRCH_LEAVES;
  plants tall grass/fern/flowers; wolves.
- Villages allowed in BirchGrove and Moor.

## Structures
- crystal_shrine_site/build (cell 256, CrystalFields, r=4, flat<=6): 7x7 geodeshell/stone-brick
  floor, 4 amethyst pillars with sea-lantern tops, central altar, crystal spire, chest.
- glacier_chapel_site/build (cell 256, Glacier, r=4, flat<=5): 5x5 ice walls, snow corners,
  glass windows, roof layers + ice cross spire, chest, sea lantern, snow altar.
- moor_stones_site/build (cell 192, Moor, r=5, flat<=5): flattened grass circle, 5 dolmens
  (paired cobble/mossy posts + 3-block lintel), center mossy altar+TABLE+TORCH, chest, lone
  monolith.
- birch_lodge_site/build (cell 224, BirchGrove, r=4, flat<=5): 7x5 birch-log/plank lodge,
  glass windows, alternating plank/leaf roof + leaf ridge, chest, crafting table, furnace,
  torches, fence porch posts.
- render.rs visit debug keys: glacier, crystal, moor, birch.
