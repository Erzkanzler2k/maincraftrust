# Caves & underground — Tickets
Parent: `docs/tech-specs/caves-underground.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK1801 | ravine_strength/bridge/strata/lava/bridge in column_info + chunk generation | — | src/world.rs |
| TK1802 | lava_tube_at, worm tunnels, tube lava fill | TK1801 | src/world.rs |
| TK1803 | cave_biome_at + place_underground_biomes + underground_river_strength/waterfalls | TK1801 | src/world.rs |
| TK1804 | tests + README + push | TK1802, TK1803 | README.md |
