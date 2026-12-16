# Real furniture shapes — Spec
mesh.rs: new emit_box (sub-box 0..1 with cell light) and emit_shape for OAK_SLAB (bottom half),
OAK_STAIRS (bottom slab + upper half-step), OAK_FENCE (post + two rails on X/Z), OAK_TRAPDOOR
(thin bottom plate), GLASS_PANE (cross panes, glass pass no shadow), TABLE (top + 4 legs). Opaque
shapes cast shadows; glass pane joins the non-shadow glass group. Collision still cubic.
