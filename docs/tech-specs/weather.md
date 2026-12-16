# Weather & thunderstorms — Technical Spec

## Weather model (World)
- `Weather { Clear, Rain, Thunder }`; `precipitation_intensity(): f32` (0..1), `precip_at(x,z):
  Precip { None, Rain, Snow }`, `force_weather(Option<Weather>)` override for tests/debug.
- Deterministic from `(seed, time)`: 300 s cycles; each cycle hash picks Clear (60%), Rain (30%),
  Thunder (10%); intensity ramps 0..1 over the first/last 20 s of the cycle; 0 in the Nether.
- Biomes: Desert / Badlands / Savanna are dry (None); Snowy / Taiga get Snow; others Rain.

## Effects
- Rain/snow extinguish fire exposed to the sky (`tick_fire` checks intensity > 0.25, precip kind
  and `exposed_to_sky`); roofed fire survives.
- `strike_lightning(x, z) -> Option<impact>`: loaded non-nether chunks with precipitation; finds
  `highest_solid` surface and tries to ignite fire at top+1; returns impact position.
- World state is derived from time + seed, so no save-format change (MCR10 stays).

## Renderer & shaders
- Globals.dim = [nether, precip, lightning_flash, 0]; params.w (daylight) gets overcast darkening
  (× (1 - 0.35·precip)) plus flash (+0.55·flash); fog blends toward grey cloud colour and pulls in
  slightly; sky shader blends toward overcast grey by precip and adds a white-blue flash.
- Precipitation particles near the player: rain streaks (fast falling, blue-grey, life 0.55 s) or
  snowflakes (slow, white, life 1.8 s) according to biome, rate proportional to intensity.
- Thunder: every 3–8 s strikes 8–30 blocks around the player; flash decays; Sfx::Thunder +
  FireCrackle; damages player (up to 6 HP, sets burning) and mobs/villagers (8 HP + burning)
  within ~4 blocks of the impact.
- Audio: new ambience loop `LoopKind::Rain` (8 s seamless stereo noise bed), gain 0.5·precip via
  AudioEnv.precip; new Sfx::Thunder (low rumble + crack).

## Sound details
- LoopKind::Rain appended (index 7, ALL len 8); desired_loop_gains arrays [f32; 8].
- Sfx::Thunder in bank + dump demo + sanity tests.

## Tests
- weather determinism across cycles (all three kinds appear), mid-cycle intensity 1, boundary
  ramps, nether zero; biome precip mapping (Plains rain, Desert dry, Snowy snow).
- rain extinguishes open-sky fire, roofed fire survives; strike_lightning ignites surface fire
  and returns None in unloaded/Nether/dry conditions.
- sound: desired_loop_gains includes Rain with precip; thunder clip sane/audible; all loops list
  includes Rain automatic.
