# POTATO graphics settings — Spec
- SoundSettings extensions: preset 0..5 (POTATO/ULTRA LOW/LOW/MEDIUM/HIGH/ULTRA), render_scale
  0.4..1.0, shadows bool, particles 0..100, fps_limit (0/30/60/120/240), auto_perf bool;
  apply_preset sets rd/scale/msaa/shadows/particles/fps/auto; cycle_preset; persisted in settings.txt.
- Renderer: start/resize config uses scaled internal resolution (surface scaled up); live pause
  controls for preset, distance, scale, MSAA (next run), shadows toggle (Globals.fx.w + skip shadow
  pass), particle budget (spawn count/cap scaling + weather cap), FPS limiter pacing loop; auto-perf
  lowers preset when FPS<24 for 0.5s; MCR_SCALE env override.
- Test: preset values, roundtrip, clamping, cycling.
