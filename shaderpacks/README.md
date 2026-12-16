# Shaderpacks

Drop a folder or `.zip` here with a `pack.json` to tune the renderer's post-processing and
atmosphere. Press **K** in game to cycle packs (selection is saved in `active.txt`), or set
`MCR_SHADER_PACK=<id>` / `MCR_SHADERS_DIR=<dir>`.

Supported keys (all optional): `id`, `name`, `description`, `bloom`, `godrays`, `saturation`,
`contrast`, `exposure`, `vignette`, `grain`, `sharpen`, `caustics`, `warmth` (-1 cool … +1 warm),
`wind`, `waves`.

Minecraft OptiFine/Iris GLSL shaderpacks (`shaders/*.vsh`, `*.fsh`, `shaders.properties`) are
detected and listed, but their GLSL code cannot run in our WGSL renderer — the cycle toast marks
them `(GLSL NOT SUPPORTED)`. Put a `pack.json` in the same folder/zip to approximate the look
with the parameters above.
