# Nether — Tickets
Parent: `docs/tech-specs/nether.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK401 | blocks, atlas tiles, items, recipes, mob kinds | — | src/block.rs, src/atlas.rs, src/items.rs, src/mobs.rs |
| TK402 | nether generation + Dimension + daylight/sun | TK401 | src/world.rs |
| TK403 | portals: ignite/clear/find-or-create; MCR6 | TK402 | src/world.rs, src/render.rs |
| TK404 | renderer: dimension swap, shader dim, fog/sky, nether spawns, death return | TK403 | src/render.rs, src/shaders.rs |
| TK405 | tests + README + push | TK404 | README.md |
