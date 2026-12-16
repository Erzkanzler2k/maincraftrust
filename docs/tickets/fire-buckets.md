# Fire & buckets — Tickets
Parent: `docs/tech-specs/fire-buckets.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK601 | FIRE block, bucket items, tiles, recipes | — | src/block.rs, src/atlas.rs, src/items.rs |
| TK602 | fire simulation + liquid raycast + load rebuild | TK601 | src/world.rs, src/mesh.rs |
| TK603 | FireCrackle sound | TK601 | src/sound/{events,bank,engine}.rs |
| TK604 | renderer: igniter fire, bucket scoop/place, entity fire hazards, tick_fire | TK602, TK603 | src/render.rs |
| TK605 | tests + README + push | TK604 | README.md |
