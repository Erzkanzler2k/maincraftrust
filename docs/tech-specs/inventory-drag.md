# Inventory click-drag — Spec
- DragState { right, start, slots: Vec<UiSlot>, moved } tracked on Renderer.
- Mouse press in inventory_open on draggable slot (InvSlot, CraftSlot in Survival, ChestSlot in
  Chest UI, BackpackSlot in Backpack UI) and without Shift starts drag instead of clicking;
  non-draggable slots (outputs, buttons, trade rows) and Shift-click still click immediately.
- Cursor moved extends drag.slots over hit draggable slots (unique, preserves order); moved
  flag when another slot than start is crossed.
- Release of the matching button finishes: single slot -> normal click_ui_slot(start, right).
  Multi-slot -> distribute:
  * held_stack Some: distribute held stack into all dragged slots (including start);
  * held_stack None: split the origin slot stack across the other dragged slots (origin
    excluded); fallback to normal click if only one item or no target capacity.
  * allocation: RMB (right) = 1 item per slot in drag order; LMB = round-robin even split
    respecting per-slot capacity (matching id/dur/ench merge, empty capacity max_stack).
  * leftovers stay on cursor / in origin stack; UiClick sound once.
- Highlight: build_hud frames dragged slot rects in light green while drag.active.
- drag cleared in close_inventory, fresh_world_in, reset_dimension_render_state,
  save_and_to_menu.
