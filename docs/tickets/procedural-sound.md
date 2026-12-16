# Procedural Sound — Tickets

Parent: `docs/tech-specs/procedural-sound.md`

| ID | Title | Classification | Depends on | Files |
|---|---|---|---|---|
| TK001 | events + settings + synth primitives | Independent | — | src/sound/mod.rs, events.rs, synth.rs, settings.rs, src/main.rs |
| TK002 | bank: per-block unique voices, SFX, loops | Independent | TK001 | src/sound/bank.rs, mod.rs |
| TK003 | mixer: voices, spatial, loop fades, volumes | Independent | TK001 | src/sound/mixer.rs, mod.rs |
| TK004 | engine (cpal) + dump_demo + MCR_SOUND hooks | Independent | TK002, TK003 | src/sound/engine.rs, mod.rs, src/render.rs |
| TK005 | gameplay cues wiring (blocks, player, mobs, items, furnace) | Independent | TK004 | src/render.rs, mobs.rs, world.rs, items.rs |
| TK006 | pause sliders + M mute + settings.txt UI | Independent | TK004 | src/render.rs |
| TK007 | README update + push | Independent | TK005, TK006 | README.md |

## TK001 — events + settings + synth primitives

**Goal:** pure foundation types, DSP building blocks and WAV encoder with tests.

**Acceptance criteria:**
- `cargo test` green with new tests: env shape, filter energy reduction, `soft_limit` normalize + silence, `wav_pcm16_stereo` header/payload, `Rng` determinism.
- `SoundSettings` roundtrip, clamping, defaults on missing/garbage file, mute toggle.
- `cargo build --release` still compiles with `mod sound;` in `main.rs`.

**Recommended workflow:**
1. Add `src/sound/mod.rs` + `events.rs` + `settings.rs` + `synth.rs`, register module in `main.rs`; write tests first (red), then implementation (green).
2. Verify: `cargo test --release sound::`.

## TK002 — bank

**Goal:** deterministic synthesis of every `Sfx` and `LoopKind`; unique voice per block id.

**Acceptance criteria:**
- `Bank::sfx` returns sane non-silent clips for every `Sfx` (block ids 1..75, mob kinds).
- Pairwise fingerprint uniqueness of break clips across all non-air, non-liquid block ids and place clips across solid ids.
- `Bank::loop_clip` stereo, 8–12 s, seamless endpoints, deterministic.
- Family sanity test: stone vs wood vs leaves vs glass vs wool fingerprints differ.

**Recommended workflow:**
1. Implement `BlockVoice` derivation and family recipes; write uniqueness + sanity tests (red→green).
2. Verify: `cargo test --release sound::bank`.

## TK003 — mixer

**Goal:** pure stereo mixer testable without a device.

**Acceptance criteria:**
- Tests: spatial gains (center/left/right/far/zero >40), volume groups (sfx/music/master/muted), voice completion, loop fade in/out frees slot, 24-voice cap, resample 44.1k→48k duration, output clamps to [-1,1], `mix` overwrites.
- `cargo test --release sound::mixer` green.

**Recommended workflow:**
1. Write mixer tests first, then implement `Mixer` + `spatial_gains`.
2. Verify: `cargo test --release sound::mixer`.

## TK004 — engine + dump + hooks

**Goal:** cpal-backed facade with silent fallback, background loop synthesis, env track selection, `MCR_SOUND=off`, `MCR_SOUND_DUMP`.

**Acceptance criteria:**
- `AudioEngine::new()` never panics without a device; `MCR_SOUND=off` disables.
- `dump_demo` writes valid stereo 16-bit 44.1 kHz WAV ≥ 20 s; test verifies header/size.
- Renderer constructs engine; `MCR_SOUND_DUMP` env writes the file at startup.
- Existing 53 tests + new ones green; smoke run `MCR_SOUND=off MCR_SMOKE_SECS=5` exits 0.

**Recommended workflow:**
1. Implement `engine.rs` (cpal 0.18, mpsc commands, loop-gen thread, env→track table, dump_demo, settings API) with tests.
2. Hook into `Renderer::new` (init + dump env); verify with unit tests, release build, smoke run.

## TK005 — gameplay cues wiring

**Goal:** gameplay emits cues at the right moments.

**Acceptance criteria:**
- `update_mobs` returns `MobTick` (killed, blasts, arrow_shots, hisses); `update_arrows` returns cues; `FurnaceState::tick -> bool`, `world.tick_furnaces -> Vec<pos>`; `update_item_entities -> usize` pickups; all call sites and tests updated.
- Renderer: footsteps (distance accumulator), land, splash, swim, player hurt/death, mining hits, break, place, eat/fail, tool break, attack, station open, UI click/open/close/craft, furnace done, pickup, mobs ambient/hurt/death/bow/arrow/explosion/hiss.
- `AudioEnv` updated every frame; music/ambience follow mode/daylight/underground/water.
- Smoke run with dump: `MCR_SOUND_DUMP=/tmp/mcr_sound.wav MCR_SMOKE_SECS=5` exits 0 and WAV exists with sane header.

**Recommended workflow:**
1. Change signatures in `mobs.rs`/`items.rs`/`world.rs`, fix tests (red→green).
2. Wire cues + `AudioEnv` in `render.rs`; verify compile/tests/smoke dump.

## TK006 — pause sliders + M mute

**Goal:** player-facing volume controls persisted to `settings.txt`.

**Acceptance criteria:**
- Pause screen draws three sliders MASTER / SFX / MUSIC with % values; drag updates engine volume live and saves `settings.txt`.
- `M` toggles mute (any non-loading state), toast feedback in game.
- `settings.txt` created/updated next to cwd (`character.txt` convention).
- Tests: settings persistence still covered; manual/UI smoke via compile + smoke run.

**Recommended workflow:**
1. Add slider rects + drag state in pause UI and mouse handlers; `M` in `on_key`.
2. Verify: cargo test, smoke run, `settings.txt` written after slider change (or via unit test).

## TK007 — README update + push

**Goal:** document sound and fix stale sections; push to GitHub.

**Acceptance criteria:**
- README: new "Звук" section (SFX, per-block voices, ambience, music, spatial, sliders/`M`), controls table updated, env vars `MCR_SOUND`/`MCR_SOUND_DUMP`, tests count/list, cross-platform run note (Linux + Windows), "Чего пока нет" corrected (chests/villages done; sound removed from missing list).
- Commit pushed to `origin main`; `git status` clean.
