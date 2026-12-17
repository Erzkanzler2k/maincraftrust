# Items batch 3 — Spec
- Ids 362..381: Throwing Knife (362, stack 16), Bomb (363, stack 16), Gunpowder (364),
  Grappling Hook (365, dur 220), Magnet (366), Repair Kit (367), Sleeping Bag (368),
  Mana Potion (369), Golden Bread (370, food 12), Fish Stew (371, food 9), Scythe (372, dmg
  7.5 cd 0.7 reach +0.8 dur 500), Scroll Speed/Strength/NightVision/FireRes/Regen (373..377),
  Firework (378, stack 16), Throwing Axe (379, stack 8), War Maul (380, dmg 10.5 cd 1.0
  reach +0.6 dur 700), Parachute (381, stack 4).
- Recipes: knife 2 iron -> 4; axe iron+stick -> 2; bomb 3 gunpowder+iron+string -> 2;
  grapple 2 iron+2 string+stick; magnet 4 iron+redstone; repair kit 2 iron+2 string;
  sleeping bag 3 red wool; mana potion crystal+empty bottle; golden bread 2 gold+bread;
  fish stew cooked fish+red mushroom+bread; scythe 3 iron+2 sticks; scrolls crystal+ing
  (string/bone/glow mushroom/redstone/cave mushroom); firework gunpowder+string+redstone ->3;
  war maul 3 steel ingots+2 sticks; parachute 3 string+white wool. Creeper drops gunpowder 1-2.
- Renderer: Player mana; fields thrown, grapple_line, grapple_cd, parachute_timer.
  - Throwing items: right-click throws with gravity; substep collision vs blocks/mobs (ignore
    tamed pets); knife dmg 6 kb 3, axe dmg 8 kb 5, bomb fuse 2.2 s / impact -> bomb_explode
    (spell_explode r4 dmg12 fire + carve block sphere r<=sqrt6 sparing containers/portals/
    bedrock/obsidian). Meshes boxes with yaw/spin and trail particles.
  - Grapple: raycast eye->32 blocks; pull velocity toward anchor *20 + up 4; line 0.35 s;
    cd 0.9 s; wear durability (Unbreaking aware).
  - Magnet: if in inventory hotbar/storage pull item entities within 11 blocks at 26/s.
  - Repair Kit: repairs first damaged durable item (slots then armor) by +150.
  - Sleeping Bag: Overworld night (daylight<0.35) advances time to next day 0.24*DAY.
  - Parachute: 8 s timer -> clamp downward velocity >= -2.4 and zero fall_distance.
  - Mana Potion +50 mana + empty bottle; Golden Bread applies regen 8 s on eat; scrolls apply
    existing potion effects; Firework spawns 34-particle color burst and consumes one.
  - Golden bread effect hooked in eat branch; durability bars for hook/scythe/maul.
  - Test updated: creepers now drop gunpowder.
