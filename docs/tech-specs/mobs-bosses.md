# Mobs & bosses — Spec
- MobKind::Raider (15): 18 HP, 2.8 speed, 3 dmg melee, 0.9s cooldown, raids village at night
  (renderer tracks raid_day/wave/timer/center, up to 3 waves of 2+wave raiders, wave 2 extra
  zombie; raiders aggro villagers via villager zombie/raider check). Drops Raid Token 1-2.
- MobKind::AncientGolem (16): 300 HP boss, slow melee for 7 dmg + heavy knockback, 1.4s
  cooldown, reach 2.6. Summoned by right-click Golem Idol (4 iron + Raid Token + gold ingot),
  only one alive. Drops 3 Golem Hearts.
- Items: Golem Idol, Golem Heart, Raid Token, Golem Hammer (damage 11, cooldown 0.9, reach +0.5,
  durability 600; recipe heart + 3 iron + stick). Sounds in bank for both new mobs.
