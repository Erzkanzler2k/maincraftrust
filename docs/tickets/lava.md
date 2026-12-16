# Lava — Tickets
Parent: `docs/tech-specs/lava.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK201 | blocks + atlas tile + helpers | — | src/block.rs, src/atlas.rs |
| TK202 | world lava simulation, quench, generation | TK201 | src/world.rs |
| TK203 | mesh + light for lava | TK201 | src/mesh.rs |
| TK204 | entity burning + sizzle sound | TK202 | src/mobs.rs, src/villagers.rs, src/sound/* |
| TK205 | renderer integration (tick, hazards, sizzle) | TK203, TK204 | src/render.rs |
| TK206 | README + push | TK205 | README.md |
