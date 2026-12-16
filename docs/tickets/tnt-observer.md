# TNT & observer — Tickets
Parent: `docs/tech-specs/tnt-observer.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK801 | TNT/observer blocks, tiles, recipes, drops | — | src/block.rs, src/atlas.rs, src/items.rs |
| TK802 | observer pulses, TNT fuses/blast, redstone integration, MCR9 | TK801 | src/world.rs |
| TK803 | renderer: facing, igniter arm, blast damage/sfx, ticks | TK802 | src/render.rs |
| TK804 | tests + README + push | TK803 | README.md |
