# Armor, bow & arrows — Tickets
Parent: `docs/tech-specs/armor-bow.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK901 | bow/arrow/armor items, recipes, tiles, inventory armor slots | — | src/items.rs, src/atlas.rs |
| TK902 | armor mitigation + wear; PlayerSave version 6; MCR10 | TK901 | src/player.rs, src/world.rs |
| TK903 | renderer: armor slots UI, durability bars, death drop, bow charge/shoot, friendly arrows | TK902 | src/render.rs, src/mobs.rs |
| TK904 | tests + README + push | TK903 | README.md |
