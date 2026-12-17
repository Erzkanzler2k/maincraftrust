# Aether dimension — Spec

## Blocks / items
- AETHER_STONE 139 (end-stone tile, hardness 1.4), AETHER_GRASS 140 (savanna top/side, end
  stone bottom, drop itself), AETHER_ORE 141 (diamond-ore tile, iron pick required, drops
  Aether Crystal), AETHER_PORTAL 142 (plant, non-solid, replaceable, portal tile).
- BLOCK_COUNT 143; MOD_BLOCK_BASE 143; MOD_BLOCK_COUNT 5 (mod tiles len 5).
- Items: AETHER_CRYSTAL 352 (recipe amethyst shard + diamond), SKY_HEART 353, AETHER_BLADE
  354 (dmg 12.0, cd 0.35, reach +0.5, dur 1000; recipe crystal + sky heart + stick),
  SKY_IDOL 355 (recipe 4 crystal + gold ingot). Achievements +2 => 30.

## Dimension / world
- Dimension::Aether index 3, from_index(3).
- aether_height(x,z): central spawn island radius 34 around (0,0) (top ~78-84); outer islands
  from warped fbm noise threshold 0.16 -> top ~46..112, None in void.
- generate_aether_chunk: island columns AETHER_GRASS top, AETHER_STONE body (thickness 4-7),
  AETHER_ORE speckles (~1/210), hanging AMETHYST_BLOCK/GLOWSTONE under some edges; return
  portal 3x3 AETHER_STONE pad with AETHER_PORTAL at (0, top+1, 0) and fence/lantern corners
  on chunk (0,0); cherry trees on 7-block grid; crystal clusters, flowers, glow mushrooms.
- aether_arrival(): ensures chunks around origin, returns (3.5, top+1.02, 1.5).
- try_ignite_aether_portal: same 8-frame ring check as End portal, writes AETHER_PORTAL.
- sun_dir constant (0.25,0.85,0.35).normalize(), daylight 0.95; precip none.
- Save/load: dimension index stored in header; other world reconstruction stays Overworld
  when active is Aether; death in Aether returns to overworld spawn.

## Mobs / renderer
- MobKind::SkyWarden index 23: hostile, 300 HP, hw .8, h 3.3, speed 1.6, sail? model with
  snow/sea-lantern/gold boxes, voice in sound bank; AI: chase, 3-arrow wind volley every 3.2s
  (dmg 4, 21 b/s), melee dmg 9 cd 1.3 kb 9/5.5; drops Sky Heart 2-3; summon via SKY_IDOL
  (one alive); achievement sky_warden.
- Renderer: aether flag; sun_dir/daylight/fog color [0.58,0.76,0.96]/precip 0; Globals.dim.x
  = 1 Nether, 2 End, 3 Aether; sky shader treats dim.x>2.5 as bright Aether sky (blue/golden
  tint), terrain sky light select 1.0 for Aether; portal detection includes AETHER_PORTAL;
  End portal frame + Aether Crystal ignites Aether portal; teleport Aether<->Overworld;
  ambient golden motes; End spawn restricted to End; worlds menu label AETHER.
