# Autonomous villagers — Tickets
Parent: `docs/tech-specs/villager-autonomy.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK1601 | World village sim state + trailing MCR11 save/load section | — | src/world.rs |
| TK1602 | Villager needs, tools, professions, BFS navigation, combat, housing, births, children | TK1601 | src/villagers.rs |
| TK1603 | Child/tool mesh + integration with renderer | TK1602 | src/villagers.rs |
| TK1604 | tests + README + push | TK1603 | README.md |
