# Redstone mechanics — Tickets
Parent: `docs/tech-specs/redstone-mechanics.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK501 | blocks, atlas tiles, items, recipes | — | src/block.rs, src/atlas.rs, src/items.rs |
| TK502 | engine: orientation meta, repeaters timer, plates, pistons, MCR7 | TK501 | src/world.rs |
| TK503 | renderer: facing on place, repeater RMB, plate polling, piston cleanup, tick | TK502 | src/render.rs |
| TK504 | tests + README + push | TK503 | README.md |
