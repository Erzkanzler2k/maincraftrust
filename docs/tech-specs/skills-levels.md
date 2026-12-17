# Skills & levels — Spec

## Player state (src/player.rs)
- Fields: `level: u32`, `xp: f32`, `skill_points: u32`, `skills: [u8; 6]`.
- Constants: SKILL_MIGHT/TOUGHNESS/RECOVERY/EFFICIENCY/FORTUNE/SWIFTNESS,
  SKILL_COUNT = 6, SKILL_MAX = 5, SKILL_NAMES, SKILL_DESCS.
- `Player::xp_needed(level) = 24 + 16*level`; `add_xp(amount) -> levels gained` loops while
  xp >= needed (cap level 99), increments level & skill_points.
- Skill effects:
  * Might: `strength_bonus()` += level (stacks with Strength potion/ring).
  * Toughness: `damage()` multiplies by `1 - 0.04*level`.
  * Recovery: update() heals `0.12*level*dt` when hurt.
  * Efficiency: `mining_mult() = 1 + 0.08*level`.
  * Fortune: `fortune_bonus() = 0.08*level`.
  * Swiftness: step() speed `* (1 + 0.03*level)`.
- PlayerSave gains level/xp/skill_points/skills (copied in from_player/apply, zeroed in read).

## Save (src/world.rs)
- Trailing tagged section 0xF1 after runes: u32 level, f32 xp, u32 skill_points, 6 skill
  bytes (clamped to SKILL_MAX); omitted when all zero. Test `level_and_skills_save_roundtrip`.

## XP sources (src/items.rs, src/render.rs)
- `items::mob_xp(kind)` (EnderDragon 300, bosses 150-180, hostiles 6-20, passive 1.5) added
  in the mob-kill loop.
- `items::block_xp(block)` for ores added in `break_block`.
- Ripe crop harvest +1.5; fishing catch +3; successful trade +2.5; contract claim +20.
- `Renderer::add_xp` shows `LEVEL UP! LV N - +K SKILL POINT`, plays Craft + particles and
  unlocks `level` at level >= 5.

## UI (src/render.rs)
- `in_skills` screen toggled with `P` (L/ESC close; blocks interaction/chat while open).
- `UiSlot::SkillUp(u8)`; click spending a point: checks points/max, increments skill, unlocks
  `skill` (Talented), plays Craft sound.
- `build_skills_hud`: level + skill points header, XP bar, 6 rows with name, level `n/5`,
  description, `+` button (or MAX).
- HUD: green XP bar (`LV N`) above the mana bar; debug overlay line with level/xp/points/skills.
- Renderer: mining break time divided by `player.mining_mult()`; ore/crop double-drop chance
  adds `player.fortune_bonus()` to Ring of Fortune's 25%.
- Achievement LIST 41 (+ `skill`, `level`).

## Tests
- `xp_rewards_scale_with_threat_and_ore`, `leveling_and_skills_apply_effects`,
  `level_and_skills_save_roundtrip`; 188 passed.
