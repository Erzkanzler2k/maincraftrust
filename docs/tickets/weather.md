# Weather & thunderstorms — Tickets
Parent: `docs/tech-specs/weather.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK1001 | Weather model, precip biomes, rain fire extinction, lightning strike | — | src/world.rs |
| TK1002 | Rain loop + Thunder sound | TK1001 | src/sound/{events,bank,engine}.rs |
| TK1003 | Renderer: overcast/flash globals, sky shader, particles, lightning, audio env | TK1001, TK1002 | src/render.rs, src/shaders.rs |
| TK1004 | tests + README + push | TK1003 | README.md |
