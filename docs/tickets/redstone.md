# Redstone — Tickets
Parent: `docs/tech-specs/redstone.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK301 | block registry + helpers + atlas tiles | — | src/block.rs, src/atlas.rs |
| TK302 | dust item, recipes, drops, mining rules | TK301 | src/items.rs |
| TK303 | redstone engine in World + MCR5 save/load + ore gen | TK301 | src/world.rs |
| TK304 | light emission + renderer toggle/support | TK302, TK303 | src/mesh.rs, src/render.rs |
| TK305 | tests + README + push | TK304 | README.md |
