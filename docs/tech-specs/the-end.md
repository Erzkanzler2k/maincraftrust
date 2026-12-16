# The End — Spec
- Dimension::End (index 2): weather clear, precip 0, fixed dim light, dark purple fog, no sun
  shadows; saves encode dimension byte 2; load maps other world to Overworld when active is End.
- Blocks 133..135 (BLOCK_COUNT 136): End Stone, End Portal Frame, End Portal (plant, light 11).
  Atlas tiles 251/252 (mods tiles moved to 253..255, max 3 mod items).
- Items 302..304: Ender Pearl, Ender Eye (diamond+quartz+redstone), Dragon Egg.
- Portal: End Portal Frame (4 obsidian -> 4 frames). Right-click a frame with Ender Eye; any 3x3
  ring of 8 frames at one Y with an air centre turns the centre into End Portal
  (`try_ignite_end_portal`); standing 3 s teleports to End.
- End generation: central floating End Stone island (radius 46, top ~82), 4 obsidian pillars
  with glowstone caps at ±18, exit portal platform at centre, sparse outer islands (70..230),
  void elsewhere.
- Mobs: Enderman (neutral, 20 HP, teleports on melee hit, drops ender pearls), Ender Dragon
  (boss 200 HP, flying orbit AI, 4 dmg contact, drops Dragon Egg, `world.end_dragon_defeated`).
- Teleport: Overworld END_PORTAL -> End arrival near exit portal + dragon/endermen; End portal
  -> Overworld portal near spawn.
