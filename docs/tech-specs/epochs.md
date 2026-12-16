# Epoch system — Spec
`src/epochs.rs`: 5 epochs derived from achievement keys: Stone Age (start), Copper Age
(copper_age), Iron Age (iron_age), Diamond Age (diamonds+obsidian_tools), End Age
(the_end+dragon). Renderer tracks current epoch, on increase shows toast NEW EPOCH, plays sound
and restores health/hunger; HUD top-right shows EPOCH and NEXT progress with missing achievement
name. No extra save data (derived from persisted achievements).
