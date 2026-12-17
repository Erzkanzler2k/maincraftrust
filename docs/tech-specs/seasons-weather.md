# Seasons & weather — Spec

## World (src/world.rs)
- `Weather::Fog` new variant.
- `Season { Spring, Summer, Autumn, Winter }` + `SEASON_DAYS = 4`, `SEASON_NAMES`.
- `World::season_index()` = floor(time / DAY_LENGTH) days, divided by 4 mod 4.
  `season()`, `season_progress()` (0..1 inside the 4-day season), `year_count()` (16-day years),
  `is_foggy()` (Overworld + Fog).
- `weather()` keeps deterministic 300 s cycles from `(seed, time, cycle)` but weights the hash
  by season: Spring 10% thunder / 30% rain, Summer 10% / 20%, Autumn 10% / 30% / 10% fog,
  Winter 10% / 30% / 20% fog.
- `precipitation_intensity()` returns 0 for Clear and Fog.
- `precip_at()` returns None for Clear/Fog; in Winter temperate biomes return `Precip::Snow`
  instead of Rain (dry biomes still None, cold biomes always Snow).
- Save format unchanged: season/weather derive from `time` (already saved/synced).

## Shader (src/shaders.rs)
- `Globals` (GLOBALS_WGSL and POST_WGSL) gains `season: vec4<f32>` (x = index, y = progress).
- `season_tint(tile, base)` applied in `fs_opaque` right after sampling (all lighting uses tinted c):
  - grass tiles 0/1, tall grass 33, fern 78, leaves 11/15/72/75/76/246;
  - grass-side tile 1 masks tint by greenness (`base.g - base.r`) so dirt stays brown;
  - Spring light green ×(1.07,1.10,0.93..0.98), Summer deep green ×(1.04,1.02,0.88),
    Autumn amber leaf colour `luma*(1.42,0.78,0.28)` mixed 0.42 grass / 0.72 leaves (scaled by
    progress), cherry tile 72 stays pink; Winter frosted pale foliage + snow dust, cherry cool slightly.

## Renderer (src/render.rs)
- `Globals` struct + 3 initializers updated (`season` from world in main pass, 0 in shadow/preview).
- `Renderer.last_season` tracks Overworld season changes: on change shows toast
  `<SEASON> HAS BEGUN`, plays `UiOpen`, unlocks ach `season`; `year_count >= 1` unlocks `year`.
  Reset on new/loaded/client worlds to avoid a toast on load.
- Fog weather: shrinks fog range (start 3.5%, end 26% of render distance) and tints fog grey
  (autumn warm grey, winter blue-grey, else neutral), skips rain particles (intensity 0).
- `spawn_ambient_particles`: generic biome fallback by season — autumn leaves, winter snow
  (not dry biomes), occasional spring petals.
- Debug overlay line: `SEASON <name> (<pct>%) WEATHER <kind> YEAR <n>`.

## Achievements (src/achievements.rs)
- LIST grows to 33: `season` (Turning of the Year), `year` (Full Circle).

## Tests
- Updated weather test to treat Fog as dry (intensity 0) and skip fog in ramp check.
- New `seasons_cycle_over_a_sixteen_day_year` and `season_changes_weather_and_snow`.
- Total: 169 passed.
