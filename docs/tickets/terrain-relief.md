# Canyons, plateaus, mountains, islands, reefs, trenches & arches — Tickets
Parent: `docs/tech-specs/terrain-relief.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK1701 | ColumnInfo relief fields + canyon_strength + mountains/plateaus/canyons/ocean shaping/coastline | — | src/world.rs |
| TK1702 | chunk generation: mountain snow caps, reef/trench beds, canyon strata | TK1701 | src/world.rs |
| TK1703 | rock_arch_site/build_rock_arch + placement | TK1701 | src/world.rs |
| TK1704 | tests + README + push | TK1702, TK1703 | README.md |
