# Death Screen, First-Person Viewmodel & Animation — Spec

## Death screen (src/render.rs)
- New Renderer fields: `dead: bool`, `death_timer: f32`.
- On survival death (`health <= 0 && mode == Survival && !dead`): play PlayerDeath, drop the
  inventory, set `dead = true`, `death_timer = 0`, clear toast/breaking, release cursor
  (cursor visible, world paused).
- `frame()`: while `dead`, `death_timer += dt`; the world update branch is skipped.
- `build_hud()`: before menu/pause checks, if `dead` -> `build_death_hud()`:
  - red-black vignette fading in over 0.9 s (smoothstep), large shadowed `YOU DIED` title,
    subtitle `YOUR ITEMS ARE DROPPED WHERE YOU FELL`, stats `DAY N - LEVEL M`,
    buttons `RESPAWN` (`UiAction::DeathRespawn`) and `QUIT TO MENU` (`UiAction::DeathToMenu`),
    footer hint `ENTER: RESPAWN - ESC: MAIN MENU`.
- Keys while dead (`on_key`): Enter/NumpadEnter/Space/R -> `respawn_after_death()`,
  Escape -> save and return to main menu.
- `activate_ui`: DeathRespawn -> `respawn_after_death()`, DeathToMenu -> clear dead state and
  `save_and_to_menu()`.
- `respawn_after_death()`: clear dead, `player.respawn()`, `return_to_overworld_spawn()`,
  `capture_cursor_inner()`, fade in, equip animation.
- `dead` reset in `enter_play()` and `save_and_to_menu()`.

## First-person viewmodel (src/render.rs)
- Constants `HAND_V_CAP = 1024`, `HAND_I_CAP = 1536`; separate GPU buffers `hand_vb/hand_ib`
  and CPU vecs `hand_v/hand_i` (main pass only, never uploaded into the shadow pass).
- `cam_rot_about(p, pivot, rx, ry, rz)` and `push_cam_box(...)` build rotated boxes in
  camera-local space (x = right, y = up, z = forward) and map them to world space using the
  camera basis; vertex light `FACE_SHADE[d] * 1.08`, sky 0.88 / blk 0.18 for night readability.
- `append_viewmodel(player, tick, swing, equip, ...)`:
  - arm: shirt sleeve + skin forearm + fist;
  - held block: mini cube using block top/bottom/side tiles;
  - held non-block item: tilted card with the item tile (alpha discarded by the shader);
  - empty hand: arm only.
- Animation state fields `hand_swing` (1 -> 0 at 4/s), `hand_equip` (1 -> 0 at 4.5/s),
  `hand_last: Option<(selected, held_id)>` triggers equip raise when the held slot/item changes.
- Triggers: attack (mob/villager/player) sets `hand_swing = 1.0`; mining pulse `max(0.75)`;
  block placement 0.85; right-click use 0.9; bow shot 1.0.
- Rendered after mobs in the main pass with the opaque terrain pipeline; hidden in menus
  (`cinematic`), inventory, loading and death screen.
- Camera bob changed to a smooth cosine curve:
  `bob_x = sin(phase) * 0.028 * view_bob`, `bob_y = (0.5 - 0.5*cos(2*phase)) * 0.042 * view_bob`
  (applied downwards; removed the `abs(sin)` cusp).

## Caravan model (src/render.rs `append_caravans`)
- `push_dyn_box_roll` rotates a box around its local X axle after yaw.
- Wagon: plank bed, log rails, undercarriage, cargo crates/barrel/sack/leaves, 4 rolling
  spoked wheels (two crossed boxes + hub, roll = phase * 1.35), 4 awning posts, 5 red/white
  striped roof segments, hanging side flaps, front lantern.
- Shafts + crossbar connect wagon to the horse.
- Horse: body, neck, head, ears, mane, swaying tail, harness strap and blanket; four legs with
  diagonal gait (z swing ±0.13, lift 0.06) — all feet touch the ground at y = 0.
- Traders: two figures with trousers/shoes, tunic torso, swinging arms, head and hat; legs
  step forward/back (no more vertical-only leg bobbing), body bobs with the step.

## Tests
- `render::tests::viewmodel_arm_and_item_sit_in_front_of_the_camera`
- `render::tests::camera_rotation_helper_matches_right_hand_rule`
- Suite: 213 passed (`cargo test --release --offline`); smoke run OK (avg 8.55 ms/frame).
