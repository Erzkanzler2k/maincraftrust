# Fox/Cat Model & Animation — Spec

## Mob state (src/mobs.rs)
- New `Mob.anim_time: f32` (free-running animation clock, initialized 0, incremented by dt at
  the top of the per-mob loop in `update_mobs`; not persisted in saves).

## Rendering (src/mobs.rs)
- `build_mob_mesh` special-cases `MobKind::Cat` -> `build_cat_mesh`, skipping the box list.
- Generic ground mobs: walking body bob (`swing == 0` boxes get
  `(walk_phase * 2).sin().abs() * 0.02` vertical offset).
- New helper `push_cat_box(verts, indices, base, yaw, center, size, tile, pivot, rx, ry, rz, bright)`:
  roll (z) -> pitch (x) -> yaw (y) around a pivot in mob-local space, then world yaw/translate;
  per-face shading and atlas UV, hurt flash via `bright`.
- `push_cat_head(...)`: head, white muzzle, dark nose, eyes, cheek fluff, ear bases + dark
  tips with independent twitch; rotates around a neck pivot (`look_yaw`, `nod`).
- `build_cat_mesh(m, verts, indices)`:
  - palette: orange `WOOL_WHITE + 2`, white `WOOL_WHITE`, dark `WOOL_WHITE + 7`;
  - standing/walking: body, white chest, head group, four legs (orange upper + dark paw) with
    diagonal gait (phase 0/PI, amplitude 0.62 rad around the hip), flat foot contact;
    three-segment tail (orange, orange, white tip) swaying around its root;
  - idle: head look-around `sin(anim_time * 0.55) * 0.30`, nod, occasional ear flick
    (`sin(anim_time * 0.7 + off) > 0.92`), tail wag `sin(anim_time * 2.0) * 0.26`
    (faster/stronger while walking);
  - sitting (`m.sitting`): upright torso + white chest, straight front legs with paws, tucked
    hind legs, higher head group with idle bob, curled three-segment tail on the ground with
    swaying white tip.

## Tests
- `mobs::tests::fox_cat_mesh_animates_standing_walking_and_sitting`: finite/local vertices,
  valid indices and UVs, idle animation moves vertices, walking gait changes the pose,
  sitting pose differs and rests more geometry near the ground.
- Suite: 214 passed (`cargo test --release --offline`).
