# GMP Viewer

A standalone, read-only viewer for GTA2 `.GMP` map files. It renders cached
3D wireframe, solid-shaded, style-tile, or top-down map views with orbit, pan, scroll/pinch zoom, `+` / `-`,
reset, fit, arrow-key view movement across the map (left/right move the view
west/east along X, up/down north/south along Y, so the map slides the opposite
way on screen), `F` fit / `R` reset, face colours,
grid, bounding box, a compact world XYZ tripod on the selected block (drawn
only while a cell is selected), and a north-up cardinal compass in the
top-right corner of the 3D view that rotates with the camera yaw,
inclusive x/y region and z-layer filters, cell inspection, **Edit → Go to**,
**Edit → Map dimensions**, **Edit → Move selection**, and filter reset. The map heading shows
`Map: <map name>` plus `Style: <style name>` when a style is loaded; mesh
statistics are in **Show map info**.

Menu bar:

- **File:** Open map, **Open Style…**, **Open recent map** and **Open recent
  style** (last three each, most-recently-used order; saved per user; Clear
  recent maps / Clear recent styles),
  **Export → OBJ / glTF**, Close map, Reload map
- **Edit:** **Go to** a cell by X/Y/Z position or jump to the first cell using a
  block ID; the selected cell is framed in view;
  **Map dimensions** opens the inclusive x/y region and z-layer filter sliders;
  **Move selection → Left / Right / Up / Down / Forward / Backward** moves the
  selected block one cell along an axis (Left/Right = X, Forward/Backward = Y,
  Up/Down = Z level), clamped to the 0–255 / 0–7 map bounds and framed in view.
  Shortcuts: Ctrl+Left/Right, Ctrl+Up/Down, Ctrl+Shift+Up/Ctrl+Shift+Down
  (listed in **Help → Controls**)
- **View:** Zoom in, Zoom out, Fit, Reset,
  **Animations (ANIM)** checkbox, **Zones** checkboxes
- **Map:** **Render → Wireframe / Solid shaded / Tiles / Top-down map**,
  **Show map info**, including rendered-mesh triangle/vertex/edge counts,
  cells, emitted cells, and unresolved cells

Close map, Reload map, Export, Show map info, Zoom in/out, Fit, and Reset are
disabled until a map is loaded. The render mode chosen under **Map → Render**
is saved per user (next to the recent files) and restored on the next
start. The viewport's top-right corner has **Reset**, **Clear selection**,
**+** and **−** buttons. The initial camera looks at the map centre from the
+X/+Y side, so x:1 y:1 sits at the top (+X screen-right, +Y screen-down).

Mesh export writes the currently rendered, filtered triangle mesh. **OBJ**
exports indexed triangles; **glTF** exports a self-contained binary **glTF 2.0**
(`.glb`) scene. No `.STY` textures or per-face styles are included.

On macOS these are **native system menus**; other platforms retain the
in-window egui menu bar. **Show map info** opens a scrollable window containing
container, block, slope, zone, chunk, format, rendered-mesh, map-object, light,
tile-animation, `RGEN`, `PSXM`, and `ZONE` inventory/details. PlayStation
`ZONE`, `ANIM`, `RGEN`, and `PSXM` chunks are decoded when present; unknown
chunks remain listed. macOS accelerators include Cmd-O, Cmd-W, Cmd-R, Cmd +/-,
Cmd-0/1, Cmd-I, Cmd-D, and Ctrl+arrow keys for **Move selection**. The collapsible
sidebar contains **Selected block**. The permanent **Selected
block** pane shows **X pos**, **Y pos**,
**Z pos**, **Slope type**, slope kind, block id, and face details after clicking
a rendered block or choosing **Edit → Go to**; the ground type shows its number
with its name (air, road, pavement, field), and road blocks also show which
**left / right / up / down** directions are set on the **green** and **red**
arrows. The bottom cube net shows the actual
**Top**, **Left**, **Lid**, **Right**, and **Bottom** tiles in a cube-net
layout: Top above Lid, Bottom below Lid, Left/Right beside Lid; empty or
non-rendered tiles show `—`. With no style loaded, numeric tile ids are shown
where possible. Each tile box is clickable: clicking **Top / Left / Lid /
Right / Bottom** selects that face (highlighted) and opens the collapsible **Selected tile**
section in the sidebar — tile id, flip/rotation/wall/bullet-wall/flat flags,
and water status when a style is loaded; click again to deselect. **Selected
tile** is always present but stays collapsed until a face is selected. Below
it, a collapsible **Minimap** shows the same top-down surface colours as the
top-down view at sidebar size and marks the selected block; clicking a
minimap cell selects that column.
Clicking empty space clears a clicked selection. Selection and
source-cell highlighting are preserved while rendering, cleared when filters
change or a map is loaded/closed/reloaded. In Wireframe all 12 edges of the
selection box are drawn; in Solid/Tiles only the outer edges are drawn — an
edge is shown only when an adjacent face of the selected block faces the
camera and is not buried in solid material there (both the selected block
and the neighbour across that face must be absent at the edge). Partial
blocks (half/corner blocks, slope indices 52–63) only fill part of their
cell, so the empty half of a face — e.g. the top of a block under a half
block — keeps its edges visible while fully buried edges stay hidden. (Partial
blocks are slope indices 53–61.)
Additional data can move into menus in later releases.

**PlayStation 1 GMP support:** auto-detect `CMAP`-only PS1 maps; decode complete
and lid-only blocks, `0x8000` partial ids, PS1 padding, column remapping,
slope handling, and shared map geometry. PC `CMAP`, PC `DMAP`, `GBMP`, and PS1
`CMAP` inputs are read-only. Verified against retail PS1 `BIL`, `STE`, `WIL`,
and bonus maps; native PS1 `BIL` mesh output equals independent conversion.

**Style tiles:** **Open Style…** loads PC `GBST` and PlayStation 1 `.STY` / `.sty`
styles. PlayStation 32×32 tiles are nearest-neighbor scaled to the 64×64 atlas;
both formats' `SPEC` water groups are read. When no explicit style is loaded, a case-insensitive sibling style named after
the map is used automatically (for example `STE.GMP` → `STE.STY`, `wil.gmp` →
`wil.sty`). **Map → Render → Tiles** renders accurate per-face tile ids, GTA2
flip/rotation flags, slope UVs, diagonal UVs, partial-block cropping, and
near-plane UV interpolation into a 992-tile atlas. Current rendering applies
face shading; it does not yet apply GTA2 original lighting or `PSXM` conversion.
If no style is loaded, Tiles temporarily uses Solid shaded and shows a prompt.

**Animations (ANIM):** with **Map → Render → Tiles**, checking **View → Animations
(ANIM)** plays `ANIM` tile remapping at GTA2’s 30 Hz logic rate. Every use of
an animation’s base tile switches together to the current frame. `repeat`,
`frame_rate`, and frame lists are honored. Animations only run in Tiles mode;
unchecking restores each base/default tile. Other render modes are unaffected.

**Zones:** **View → Zones** lists every valid GTA2 `gmp_zone_type` (0–20),
including General purpose, Navigation, Traffic light, Arrow blocker, railway
zones, Bus stop, General trigger, Information, Gang, Local navigation, Restart,
Arrest restart, and unused/reserved values. Checking a type draws its rectangles
in purple with zone names in both 3D and Top-down rendering; unchecking hides
that type. Unused types render only if such a zone is present. Currently the
visualization is rectangle rendering only—type-specific gameplay/rendering
behavior is not added. Zone rectangles remain visible independent of map
**dimensions** filters.

**Top-down map:** **Map → Render → Top-down map** draws a north-up world map. Every
non-air column shows its highest non-air block within the active **Map
dimensions** filter. Colours: dark blue **water**, green **field**, grey
**road**, brown **pavement**. Water blocks are field blocks whose lid tile is
in the loaded style's `SPEC` water group (with stock water tiles as a fallback);
other field blocks are field. Air blocks are transparent. Click a cell to select
it. The currently selected cell is outlined.

**Accurate GTA2 geometry:** ordinary blocks; gradient slopes; diagonal walls;
triangular diagonal slopes; partial blocks and corner blocks; GTA2 `flat`
source-face and reverse-face rules; slope-specific `dup_*` gates; and
camera-dependent `flat` / diagonal culling. Raw world-space triangles require
no `.STY` textures.

**No game data is included.** Supply your own legally obtained GTA2 `.GMP`
file. `.gmp`, `.sty`, `.scr`, `.gxt`, audio, movie, and other game assets are
excluded from version control.

## Run

A locally built release executable can live in this project folder. From this
directory:

```sh
cargo build --release
cp target/release/gmp-viewer ./gmp-viewer
./gmp-viewer /path/to/GTA2/data/wil.gmp
```

**Source checkout:** no `GTA2-RE` sibling checkout is required. `gta2-rs` is
fetched automatically by Cargo from its pinned `gta2-rs` Git revision. Building
from source still needs Rust/Cargo, network access for uncached dependencies,
and your original GTA2 `.GMP` maps; `.STY` styles are optional. A prebuilt
`gmp-viewer` binary needs neither Cargo nor `gta2-rs`, only your maps (and
optional styles). No GTA2-RE game checkout or game engine installation is
required.

On Windows use `gmp-viewer.exe`; on macOS/Linux the binary is `gmp-viewer`.
Open a map with the file picker or drag it onto the window. The command-line
path, picker, and drag-and-drop forms are optional ways to choose the same
read-only input.

During development:

```sh
cargo run --release -- /path/to/GTA2/data/wil.gmp
```

## Development

```sh
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
cargo build --release
```

See [PLAN.md](PLAN.md) for scope, format notes, reuse from
[GTA2-RE](../GTA2-RE), implementation phases, and acceptance criteria.
GTA1 `.CMP` geometry support (phase 1) is implemented in
`src/gta1/cmp.rs`; map conversion, viewer integration, and `.G24` styles
remain future work in [PLAN-GTA1-CMP.md](PLAN-GTA1-CMP.md).

GTA2 is a trademark of Take-Two Interactive. This is an unofficial
reverse-engineering and preservation tool.
