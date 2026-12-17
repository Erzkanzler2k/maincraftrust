# Shift-Click Quick Craft — Spec

## Behavior
- `UiSlot::CraftOutput` click handler (`src/render.rs::click_ui_slot`):
  - Shift held (ShiftLeft/ShiftRight), left button, `held_stack.is_none()` -> `quick_craft_output()`.
  - Otherwise unchanged `click_craft_output(right)` (one craft).
- `quick_craft_output`: calls `quick_craft_grid(&mut craft_grid, craft_dim(), &mut player.inv)`.
  On success plays `Sfx::Craft` once, grants `ach_item(result.id)`, shows toast
  `CRAFTED <total>x <name>` for 1.4 s.
- `inv_has_room(inv, stack)`: counts room in matching partial stacks (same id + dur, stackable)
  plus empty inventory slots; no room checking for armor/accessory/rune slots.
- `quick_craft_grid(grid, dim, inv)`:
  - cap = min filled-cell count in grid (max 256) since every craft consumes 1 from each cell;
  - each iteration: `match_recipe(grid, dim)` -> result; if `!inv_has_room(inv, result)` stop
    without consuming the grid; consume one item from every non-empty grid cell; `inv.add(result)`;
  - returns `(result_template, crafts)` or `None` when zero crafts happened.
- Works for both 2x2 inventory crafting (`craft_dim() == 2`) and 3x3 crafting table.

## Tests
- `render::tests::shift_click_quick_craft_makes_all_and_stops_when_full`:
  - 2 crafts from 2 coal + 2 sticks -> 8 torches, grid empty;
  - merges into a 61 torch stack (fills to 64, remainder in next slot, total 65);
  - full inventory -> `None`, grid untouched, nothing crafted.
- Full suite: 211 passed (`cargo test --release --offline`).
