# Rails & minecarts — Spec
- Block RAILS id 136 (BLOCK_COUNT 137), atlas tile 119 (reused free slot; mod block tiles now
  58..63,91..95, max 11 blocks from base id 137). Non-solid cube, flat box mesh (y 0..0.12).
- Item Minecart id 305 (5 iron ingots in U shape), tile BUCKET.
- Renderer: Minecart { pos, vel, yaw } list + riding_cart; right-click rails with Minecart places
  and mounts, right-click rails mounts nearby cart; WASD snaps to cardinal axis and moves along
  rails at 7.5 b/s while the next cell has RAILS; Shift dismounts; cart mesh = iron box; carts
  transient (cleared on dimension change/new world/load); interaction disabled while riding.
- Catacomb corridors embed RAILS on alternating floor cells.
