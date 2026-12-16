# Save slots, worlds menu & graphics — Tickets
Parent: `docs/tech-specs/save-slots-menu.md`
| ID | Title | Depends on | Files |
|---|---|---|---|
| TK1401 | settings msaa/rd; slot_path/peek_save/SaveMeta | — | src/sound/settings.rs, src/world.rs |
| TK1402 | renderer: slots, worlds screen, load/new/delete, startup choice | TK1401 | src/render.rs |
| TK1403 | pause GRAPHICS block (distance live, MSAA next-run) | TK1401 | src/render.rs, src/sound/engine.rs |
| TK1404 | tests + README + push | TK1402, TK1403 | README.md |
