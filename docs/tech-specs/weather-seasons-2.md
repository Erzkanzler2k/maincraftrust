# Weather & seasons 2 — Spec

## Weather (src/world.rs)
- Weather enum adds Blizzard and Hail; helpers `is_blizzard()`, `is_hail()`.
- weather() seasonal hash weights:
  spring 0 thunder / 1-3 rain / 4 hail; summer 0 thunder / 1-2 rain / 3 hail;
  autumn unchanged (fog at 4); winter 0 thunder / 1-3 rain(snow) / 4-5 fog / 6-7 blizzard.
- precipitation_intensity: Clear/Fog 0, all others ramp by 20 s edges.
- precip_at: dry biomes (Desert/Badlands/Savanna/VolcanicWastes) none; Blizzard -> Snow
  everywhere else; Hail -> Rain in temperate; otherwise existing logic.
- tick_crops: weather_mult Rain/Thunder/Hail x1.2, Blizzard x0.5.
- `frozen_ice: HashSet<(i32,i32,i32)>`; `tick_seasonal_ice(cx,cy,cz,radius)`:
  Winter freezes WATER with AIR above (hash % 100 < 9 per scan) -> ICE, records cells;
  Spring/Summer converts tracked ICE back to WATER and clears the set. Returns changes.
- Save trailing tag 0xF3 (count + x/y/z) after conveyors; old saves unchanged.
- Tests: updated weather test match, new `blizzard_hail_and_seasonal_ice`.

## Renderer (src/render.rs)
- Fields hail_timer, ice_tick, gift_cd (init/reset).
- Blizzard particle density 420 vs 260, slanted wind snow; Hail fast white pellets.
- Fog tweaks: Blizzard pale blue-grey fog (end *0.72), Hail darker grey (*0.86).
- Hail exposure damage: 1 HP every 2.2 s when open sky, precip > 0.3, non-creative.
- Ice tick every 1.5 s (Overworld, host/local) calls tick_seasonal_ice radius 10, syncs
  block changes, emits snow/ice particles nearby.
- Winter gift event (~480-720 s in Winter, host/local): finds a land spot 10-32 blocks
  around, places CHEST with `items::winter_gift_loot` stored in world.chests, syncs block,
  toast with compass direction/distance.

## Loot (src/items.rs)
- `winter_gift_loot`: cookies, Golden Bread, gold, ice, snow, chance fireworks/diamond.
- Test `winter_gift_loot_contents`.

## Tests
- 197 passed.
