# Mobs & bosses 2 — Spec

## MobKind (indices 17..21)
- Scorpion (17): 12 HP, hw .55, h .55, speed 3.4; melee reach 1.5, cooldown 0.65, dmg 2.5,
  kb 3.5/up 2.6. Spawns nightly in Desert/Badlands (40% of hostile spawns). Drops Venom Gland 1-2.
- CrystalCrawler (18): 18 HP, hw .5, h .6, speed 2.7; melee reach 1.8, cd 0.9, dmg 3.5,
  kb 5.0/3.2. Spawns nightly in CrystalFields (42%). Drops Crystal Shard 2-3.
- IceWraith (19): 16 HP, hw .38, h 2.0, speed 2.2; ranged frost bolts (3.5 dmg, 19 b/s, 2.4s,
  keeps 6-11 distance, ballistic aim + line-of-sight check). Spawns nightly in Glacier/Snowy
  (32%). Drops Frozen Core 1-2.
- CrystalWarden (20, boss): 260 HP, hw .8, h 3.5, speed 1.5; melee reach 2.6 cd 1.3 dmg 8
  kb 8/5; 3-arrow fan volley every 3.6s (3 dmg each, 20 b/s). Summoned by Crystal Idol.
  Drops Crystal Heart 2-3; achievement crystal_warden + toast.
- FrostTitan (21, boss): 340 HP, hw .95, h 4.0, speed 1.4; melee reach 2.9 cd 1.6 dmg 9
  kb 10/6; ground slam every 4s within 6.5 blocks (5 dmg + kb 11/6, blast audio cue).
  Summoned by Frozen Idol. Drops Titan Heart 2-3; achievement frost_titan + toast.
- Models via boxes_for (existing tiles), body colors, names, voices in sound/bank.rs.

## Items 336..345
- 336 Venom Gland, 337 Frozen Core, 338 Crystal Shard, 339 Crystal Heart, 340 Titan Heart,
  341 Crystal Idol, 342 Frozen Idol, 343 Crystal Blade (11.5/0.40/+0.5/900),
  344 Frost Cleaver (12.5/0.85/+0.5/950), 345 Venom Blade (8.5/0.32/+0.3/420).
- Recipes: Venom Blade G/G/T; Crystal Idol SSS/SDS/SGS; Frozen Idol FFF/FQF/FGF;
  Crystal Blade H/T; Frost Cleaver H/I/T.
- Renderer: right-click Crystal/Frozen Idol summons boss 4 blocks ahead (one alive), consumes
  item in survival, particles, ambience, toast; durability bars for new weapons.
- Achievements list 22 -> 24.
