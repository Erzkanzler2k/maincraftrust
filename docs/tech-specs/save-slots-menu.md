# Save slots, worlds menu & graphics settings — Technical Spec

## Save slots (format unchanged, MCR11)
- 5 slots: slot 0 = `world.mcr` (legacy default), slots 1..4 = `world_2.mcr` .. `world_5.mcr`
  via `world::slot_path(slot)`.
- `world::peek_save(path) -> Option<SaveMeta { seed, time, pos, health, dimension, size,
  modified }>`: lightweight header parse (works for MCR1..MCR11 layouts) for the worlds list.
- Startup picks the most recently modified existing slot; if none, slot 0 with a fresh world.
- Autosave / manual save / exit save write to `slot_path(current_slot)`; the renderer logs the
  slot. `SAVE_SLOTS = 5`.

## Worlds menu
- Main menu gets a WORLDS button (and W key) opening a list of 5 rows; each row shows slot name,
  ACTIVE marker, and for occupied slots: seed, dimension, in-game day/time, health, file size;
  empty slots show EMPTY.
- Row actions: LOAD (loads the save into the renderer and drops into the game through the
  loading screen), NEW (fresh random world in that slot, straight to loading), DELETE (two-click
  confirm: first click shows SURE?, second deletes the file; deleting the active slot silently
  replaces it with a fresh unsaved world kept in memory).
- BACK button / Esc returns to the main menu; on_key handles Esc; mouse clicks are hit-tested
  via ui_slots entries (WorldLoad/WorldNew/WorldDelete/WorldsBack).
- NEW WORLD on the main menu picks the first empty slot (or the current slot if all are full).
- Loading a slot resets transient render state (chunks, mobs, villagers, particles, inventory UI)
  and starts the loading screen; saved player/mobs/other-dimension are restored.

## Graphics settings (stored in settings.txt alongside sound)
- `SoundSettings` gains `msaa` (1/2/4, default 2) and `rd` (2..=12, default 7) saved/parsed in
  the same settings.txt; env MCR_MSAA / MCR_RD still override at startup.
- Pause menu: GRAPHICS block with two rows of [-] value [+] buttons:
  DISTANCE (chunks, applied immediately to `render_dist`), MSAA (cycles 1/2/4, marked
  "NEXT RUN" since pipelines are built at startup). Both persist via save_settings.
- Renderer startup uses settings values for pipeline sample_count and render distance.

## Tests
- settings roundtrip includes msaa/rd and clamps; defaults preserved for old files.
- slot_path naming; peek_save parses a freshly saved world (seed/time/health/dimension/size) and
  legacy headers (MCR3/MCR4) still parse seed/time/health; missing file -> None.
