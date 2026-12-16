# Achievements — Spec
`src/achievements.rs` LIST of 20 goals (key/name/desc). World.achievements HashSet<u32>,
unlock_achievement(key)/has_achievement(key). Saved after backpack in trailing MCR11 section
(count + u32 indices; old saves default empty). Renderer hooks unlock events: break logs/stone/
diamond ore/amethyst, place crafting table/furnace, craft tools (copper/obsidian tiers), pickup
iron ingot/diamond/amethyst/egg, dragon defeat, hostile mob kill, enter Nether/End, trade, brew
potion, drink potion, eat, ignite TNT, open backpack. Toast + sound on first unlock. Screen L
shows all achievements with [X]/[ ] and counter; L/Esc closes, interactions paused while open.
