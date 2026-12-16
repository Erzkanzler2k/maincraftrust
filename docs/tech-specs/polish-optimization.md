# Polish & optimization — Spec
- Creative catalog: visible rows computed from window height (max 12, min 4), scroll offset
  `creative_scroll` (reset on open), mouse wheel scrolls 3 rows, PREV/NEXT buttons 4 rows,
  header shows visible item range `a-b / total`, hint updated. No more off-screen panel.
- Shift+click quick move: `inv_quick_move` (hotbar 0..9 <-> storage 9..36, merges matching
  stacks then fills empty slots, returns leftovers), `chest_quick_move` (chest slot -> player
  inventory add, leftover back to chest slot), `backpack_quick_move` (backpack -> inventory).
  Triggered when Shift is held and hand is empty; hints updated.
- Auto-perf: requires 2 consecutive 0.5s FPS samples < 24, cooldown 6s after each drop,
  toast; resets on fresh world.
- Chunk streaming throttle: `update_chunks(dt)` runs the far-chunk retain + missing-chunk scan
  + generation submit only when the player changed chunk or every 0.15s (0.05s during loading);
  gen collection, dirty mesh scan/submit and mesh collection stay every frame.
- Pressure plates: refreshed at ~12 Hz (`plate_timer`), occupancy vector built only then.
- Pause/settings graphics header shows live FPS.
