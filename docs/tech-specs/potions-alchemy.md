# Potions & alchemy — Spec
Items 296..301: Empty Bottle (3 glass -> 3), Healing/Speed/Strength/Night Vision/Fire Resistance
potions. Block 132 Brewing Stand (iron ingot + 3 cobble), right-click brews from inventory:
bottle+glow mushroom+redstone (Healing), bottle+dandelion+redstone (Speed), bottle+red mushroom
block+redstone (Strength), bottle+glow mushroom+gold (Night Vision), bottle+cave mushroom+gold
(Fire Resistance). Drinking applies Player.effects timers (regen +1 HP/s, speed *1.4, strength
+3 dmg, night vision post brighten via Globals.screen.z, fire res halves damage); HUD shows
active effects with seconds. Effects are transient (reset on reload).
