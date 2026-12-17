# New bosses & dungeons (Ancient Crypt, Trial Arena, Lich, Arena Champion) — Spec

## Structures (src/world.rs)
- `CRYPT_CELL = 288`, `ARENA_CELL = 320`.
- `crypt_site(gx,gz)`: hash 1/3 cells, dry flat 13×13 in Plains/Forest/DarkForest/Swamp/Moor/
  BirchGrove, height spread ≤5, ≥14 from villages and 10 from monuments.
  13×13 stone-brick/cobble/mossy crypt: obsidian corner pillars, 4 interior obsidian pillars,
  stepped roof with obsidian/gold spire (y0+9 obsidian, y0+10 gold), +Z doorway 3×3,
  obsidian+gold altar, 1 CHEST, 4 torches.
- `arena_site(gx,gz)`: hash 1/3 cells, flat 17×17 in Desert/Savanna/Badlands, spread ≤6.
  17×17 sandstone/red-sand/stone-brick arena: 2-high walls with 4 gates, gold-capped crenels,
  4 corner pillars (6 high, gold top + torch), gold pedestal + chest, central brazier torches.
- Placement wired into `place_new_structures` (padding 8 / 10).
- `crypt_contains(wx,wz)` / `arena_contains(wx,wz)` check neighbouring cells + footprint
  (radius 7 / 9). Test `ancient_crypt_and_trial_arena_generate_with_chests`.

## Loot & items (src/items.rs)
- Items 425..431: LICH_CROWN, ANCIENT_SIGIL, SOULBLADE (dur 1400, dmg 12, cd 0.55,
  reach +0.5), ARENA_CREST, CHAMPION_BLADE (dur 1100, dmg 11.5, cd 0.45, reach +0.7),
  LICH_IDOL, ARENA_HORN. Both blades in enchant_valid melee list and is_durable_held.
- Recipes: Soulblade = Crown + Sigil + Steel Ingot (`C/A/S`); Champion Blade = Crest +
  Steel Ingot + Stick (`C/S/T`).
- Mob loot: Lich -> Crown + 1-2 Sigils; ArenaChampion -> 1-2 Crests.
- `crypt_chest_loot`: guaranteed Lich Idol + bones/gold/coal/iron + chance amethyst/diamond.
  `arena_chest_loot`: guaranteed Arena Horn + gold/steel/steak/iron + chance diamond/ruby.
- Renderer `generated_chest_loot_at` picks these tables via contains checks (also used by LAN
  chest sync). Test `dungeon_loot_recipes_and_boss_drops`.

## Mobs (src/mobs.rs, src/sound/bank.rs)
- `MobKind::Lich` index 24: 260 HP, hw 0.42, h 2.4, speed 2.3; dark robe + purple sash,
  bone face, gold crown, staff with amethyst orb. AI: kites at 7-13 blocks, fires paired
  projectiles (damage 4, speed 18, 2.4 s reload), melee staff 6 dmg + knockback.
- `MobKind::ArenaChampion` index 25: 240 HP, hw 0.45, h 2.2, speed 3.3; gold/iron gladiator
  with red cape/crest and blade. AI: chases, leaps at 3-8.5 blocks (leap_timer 2.6), melee
  7 dmg + strong knockback every 0.75 s.
- Distinct synthesized voices added in sound bank for ambient/hurt/death.

## Renderer (src/render.rs) & achievements
- Lich Idol / Arena Horn right-click summons the boss 4 blocks ahead like other idols
  (rejects if one already roams).
- Kill hooks: toast + achievements `lich` (Rest in Peace) and `champion` (Arena Victor);
  achievement LIST now 37.
- Soulblade on-hit heals +1.5 HP (`weapon_on_hit`, called for mob/villager/PvP hits);
  Champion Blade adds knockback 7.5/5.5 on mob hits; durability bars + stack labels added.

## Tests
- 179 passed.
