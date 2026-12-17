# Magic & staffs — Spec

## Items / magic module
- Items 356..361: Fire Staff, Ice Staff, Healing Staff, Teleport Staff (stack 1, tiles
  LAVA/ICE/CAVE_MOSS/END_PORTAL), Mana Crystal (AMETHYST_BLOCK tile), Spellbook (BOOKSHELF).
- Recipes: Mana Crystal ["AQ"] (amethyst shard + quartz); Fire Staff ["R","M","S"]
  (ruby + crystal + stick); Ice Staff ["P","M","S"] (sapphire); Healing Staff ["G","M","S"]
  (golden fish); Teleport Staff ["D","M","S"] (diamond); Spellbook ["B","M"]
  (bookshelf + mana crystal).
- src/magic.rs: Spell { Fireball, IceLance, Heal, Blink }, MANA_MAX=100,
  staff_spell(item), mana_cost (25/20/35/18), cooldown (0.9/0.65/2.2/1.1), unit test.
- Player gains mana: f32 (init/respawn 100); not persisted.

## Renderer
- Fields spell_projectiles: Vec<SpellProjectile{pos,vel,spell,life,trail}> and spell_cooldown;
  cleared on world/dimension reset.
- Frame: mana regen 8/s (cap 100), spell_cooldown decays. Right-click with staff calls
  cast_spell (cost/cooldown respected; creative free); right-click Spellbook restores +70 mana
  (consume in survival) or "MANA FULL".
- Fireball/IceLance spawn projectiles (18/30 b/s) with substep collision (solid blocks, mobs;
  ignores tamed pets). Impacts: spell_explode radius 3.4 dmg 9 fire=true (burning 3s) for
  fireball, radius 2.4 dmg 7.5 + freeze WATER->ICE r<=sqrt(5) for ice lance; particles +
  Explosion audio; net_block_changed for frozen ice.
- Heal: +8 player HP, +6 tamed pets within 10, green particles, Craft sound.
- Blink: march up to 12 blocks along view for safe feet+head air cells, prefer ground support;
  teleport with purple particles else "NO ROOM TO BLINK".
- Projectile trail particles each 0.025s; meshes: fireball LAVA/GOLD cubes, ice lance ICE +
  SEA_LANTERN box; HUD mana bar under hearts (survival) with "MANA xx" label.
- Achievement "spell" / "Apprentice" => 31.
