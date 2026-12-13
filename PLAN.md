# GMP Viewer — project plan

A standalone, read-only viewer for GTA2 `.GMP` map files. The first iteration
will display accurate block mesh geometry, including GTA2 slopes, in a simple
orbitable 3D view. It will not require or render `.STY` textures.

This plan follows the structure and tooling of the sibling Rust/`eframe`
utilities (`STY viewer`, `GXT viewer`, `SDT player`, `BIK player`) and reuses
the existing GTA2 rebuild rather than implementing a second GMP parser.

## 1. Goal and scope

### First iteration

- Native desktop application, tentatively named **`gmp-viewer`**.
- Open one GTA2 PC `.GMP` file from the command line, a file picker, or
  drag-and-drop.
- Parse `GBMP` maps, preferring `DMAP` and falling back to legacy `CMAP`, as
  `gta2_rs::map::parse_gmp` already does.
- Convert every referenced, non-air block into a renderer-independent raw 3D
  mesh. Preserve accurate block shapes, including:
  - ordinary full blocks;
  - `slope_gradient` slopes (slope indices 1–44);
  - diagonal walls (45–48);
  - triangular diagonal slopes (49–52), including lidless `0x3FF` form;
  - partial blocks and corner blocks (53–61);
  - flat-face and side-emission rules used by GTA2-RE;
  - holes, air blocks, column `offset`, `height`, and `block_id == 0`;
  - every occupied z-layer.
- Render the mesh in a simple 3D viewport:
  - **wireframe first**; triangulation is still generated;
  - flat shaded triangles may follow if trivial, using painter/back-to-front
    order rather than pretending egui has a depth buffer;
  - orbit/rotate, pan, zoom, reset, and fit-to-map;
  - axes/grid and a bounding-box indicator;
  - face colouring by side, z-layer, slope kind, or uniform colour;
  - useful status/error messages.
- Show basic map and mesh statistics:
  - file name and version;
  - chunk inventory;
  - `CMAP` / `DMAP`, number of distinct blocks, occupied columns/cells;
  - referenced blocks, emitted faces/quads/triangles, vertices;
  - bounding box, occupied z-range, slope histogram;
  - counts by face side and slope kind.
- Filters if they remain small and do not complicate the mesh format:
  - z-layer range;
  - x/y region;
  - one z-layer or one cell inspection;
  - wireframe / solid and face-colouring controls.
- Selected-block inspection can show cell `(x,y,z)`, `BlockInfo`, slope byte,
  slope kind, face tile ids, `arrows`, and source block id.
- Synthetic unit tests and optional local tests against user-supplied real
  maps. No GTA2 assets in the repository.

### Reused matching rules

Unless a “show all structure” option is explicitly added, match GTA2-RE's
in-game **drawn mesh**, not every hypothetical face. In particular:

- `block_id == 0` means an air slot.
- Ordinary face word `0` means no face.
- `face_tile(face) == 0` means blank/no drawn face when animation remapping is
  identity. GTA2-RE applies its `TileAnimations::remap` before checking output;
  iteration 1 uses identity animation.
- `face_tile(face) < TILE_COUNT` (`992` in GTA2-RE) is required for normal
  drawn tiles when animation remapping is identity; reserved ids 992–1022 are
  not rendered. With animation, GTA2-RE checks `tile_id` **after**
  `TileAnimations::remap`, not only `face_tile(source)`.
- `0x3FF` has special meaning for a lidless triangular diagonal; it is not a
  normal lid texture.
- GMP compression may already have removed hidden surfaces. This viewer does
  not reconstruct hidden faces.
- The left, right, top, bottom, and lid packed values differ in high bits;
  raw nonzero is not enough. `face_tile(value) = value & 0x03FF` must be used.
- `TILE_COUNT`, animation remapping, `.STY` palette/tile validity, shading, and
  rendered colour are irrelevant to raw mesh inclusion except where noted
  above. No `.STY` file is needed.
- Face emission order per block is left, right, top, bottom, lid. Quads use
  ring order and triangles `(0,1,2), (0,2,3)`; triangular diagonal cases emit
  explicit triangles.
- Flat faces affect which opposite/reverse faces are emitted. They must not be
  silently treated as ordinary full sides. Port GTA2-RE's `face_flat` branches
  rather than inventing a simpler approximation.
- Slope type bits 0–1 are ground type and are irrelevant to shape. Slope type
  bits 2–7 are the slope index. Use `slope_type >> 2`, `slope_bits`, and
  `partial_block_rect`; do not guess from map images.
- `slope_gradient`, `partial_block_rect`, `SlopeGradient`, `SlopeDirection`,
  `face_tile`, and `face_flat` in `gta2_rs::map` are reused directly.

### Explicitly not in iteration 1

- No editing, saving, conversion, or round-tripping. Preserve unknown chunks
  only if a later writer is added; read-only viewing can ignore them.
- No `.STY` textures, tile graphics, palettes, tile animation, material
  surface type, or engine shading. Those belong to a later renderer.
- No `.SCR` scripts, mission logic, parked cars, map objects, physics, or
  collision preview.
- No rendering `ZONE`, `MOBJ`, `LGHT`, `ANIM`, `PSXM`, `RGEN`, `EDIT`, or
  `UMAP`. These can be listed in the chunk inventory; rendering can follow.
- PlayStation 1 GMP `CMAP` is supported separately; see Phase 4.
- No GTA1, GTA London, or other non-PC variants in iteration 1. The GTA1
  `.CMP` parser spike (phase 0) is implemented in `src/gta1/cmp.rs`; map
  conversion and viewer integration remain future work in
  [PLAN-GTA1-CMP.md](PLAN-GTA1-CMP.md).
- No dependency on `Documents/GTA2/gta2_map_editor`, Windows DLLs, Wine,
  running `gta2.exe`, or a GTA2 `.STY` install.
- No network access, bundled copyrighted data, or generated game assets in the
  repository.

## 2. Recommended architecture

### Application

**Rust + `eframe` / `egui`.** Keep the app standalone, with its own Cargo
project in `GMP viewer/`. Match the sibling viewers' current `eframe` version
where practical (`0.38`; GTA2-RE itself uses `0.37`). Use `rfd` for a native
file picker. No GPU rendering crate is required for iteration 1.

Suggested layout, following local Rust practice while keeping files small:

```text
GMP viewer/
├── Cargo.toml
├── PLAN.md
├── README.md
├── LICENSE                 # choose MIT like sibling utilities, if appropriate
├── .gitignore
└── src/
    ├── main.rs             # args, native window, app construction
    ├── app.rs              # app state, selection, animation, eframe glue
    ├── app/
    │   ├── dialogs.rs      # Go to, dimensions, controls dialogs
    │   ├── files.rs        # open/close, recents, styles, export
    │   ├── inspect.rs      # selected-cell and tile inspection
    │   ├── loaded.rs       # map loading and LoadedMap
    │   ├── map_info.rs     # Map Info window
    │   ├── menu.rs         # menu bar and native-menu dispatch
    │   ├── panels.rs       # left inspection pane and viewport
    │   └── tests.rs        # optional UI smoke tests
    ├── mesh.rs             # renderer-independent Mesh3D extraction
    ├── mesh/
    │   └── tests.rs        # synthetic and optional real-map tests
    └── render3d.rs         # orbit camera + projected egui output
```

Binary name: `gmp-viewer`. Cargo package name: `gmp-viewer`. The executable
accepts `[FILE.GMP]`. Do not hardcode any game-data path.

### Pure mesh core

Keep parsing, mesh extraction, and projection separate from egui so all
geometry can be tested without opening a window.

```rust
pub struct Mesh3D {
    pub vertices: Vec<Vertex3>,
    pub indices: Vec<u32>,
    pub triangle_sources: Vec<TriangleSource>, // optional provenance
    pub bounds: Option<Bounds3>,
    pub stats: MeshStats,
}

pub struct Vertex3 {
    pub position: [f32; 3],
    pub normal: [f32; 3],       // optional iteration 1
    pub color: [u8; 4],         // optional iteration 1
}

pub struct TriangleSource {
    pub cell: [i32; 3],         // x,y,z
    pub block_id: u32,
    pub face: FaceKind,
    pub slope_type: u8,
    pub tile: u16,
}
```

A simpler iteration-1 `Mesh3D { vertices: Vec<[f32;3]>, triangles: Vec<[u32;3]> }`
is sufficient. Do not overdesign provenance or normals before rendering works.
Per-face vertices (no welding) are acceptable and simplify colours/normals;
shared vertices can be added later after correctness is proven.

```rust
pub fn extract_mesh(map: &GmpMap) -> Mesh3D;
pub fn extract_cell(map: &GmpMap, x: i32, y: i32, z: i32) -> Mesh3D; // later
pub fn project(mesh: &Mesh3D, camera: &OrbitCamera, rect: Rect) -> ProjectedMesh;
```

### Reuse from `gta2-rs`

Add a **pinned Git dependency**, not a copied fork:

```toml
[dependencies]
eframe = "0.38"
rfd = "0.18"
gta2-rs = { git = "https://github.com/leseman/gta2-rs.git", rev = "7f28cbae2ce1b35ad93d21a95329136381bcc918" }

[profile.release]
opt-level = 2
```

The crate's package name is `gta2-rs`; its Rust import name is `gta2_rs`.
Cargo can fetch this revision itself; a local `GTA2-RE` checkout is not
required. Development against local `gta2-rs` changes can use a temporary
Cargo patch or a locally modified dependency without changing the shared
checkout.

#### Directly reusable today

From `gta2_rs::map`, for block/map data:

- `parse_gmp(&[u8]) -> Result<GmpMap, String>`;
- `GmpMap`, `Column`, `BlockInfo`;
- `GmpMap::block_at(x, y, z)`;
- `GmpMap::base`, `GmpMap::columns`, `GmpMap::blocks`;
- `slope_gradient(slope_type)`;
- `SlopeGradient::height`;
- `SlopeDirection::{North,South,West,East}`;
- `slope_bits`, `partial_block_rect`;
- `face_tile`, `face_flat`, `face_flip`, `face_rotation`, `face_wall`,
  `face_bullet_wall`, `face_lighting`;
- `BlockType`, map chunk data already exposed by `GmpMap`, including `zones`,
  `map_objects`, `lights`, `tile_animations`, where useful for inventory.

`GmpMap::blocks` contains distinct block definitions; id `0` is empty.
`Column::block_ids[n]` addresses block at z `column.offset + n`, through
`column.height`. GTA2-RE's current `Column::block_ids` uses `u16`; all checked
released PC maps have fewer than 65,536 distinct blocks. Verify this assumption
for any new target before changing shared types.

`parse_gmp` does **not** return raw container version or a chunk list, and its
`find_chunk` scanner is private. Add a tiny read-only `GmpInventory` scanner in
GMP Viewer for `file_type`, `version_code`, `(chunk_type,size,offset)`, and
unknown-chunk inventory. This scanner should validate chunk bounds before
calling `parse_gmp`; it must not replace or fork block decoding. Container
version `500` is what checked released PC maps use; do not reject other versions
without evidence that GTA2-RE itself would reject them.

#### Geometry reference, not directly callable

`GTA2-RE/src/renderer/mesh.rs::build_mesh_layers` contains the slope-aware
reference implementation. It cannot simply be called from this separate crate:

- `renderer::mesh` is `pub(in crate::renderer)`, not public;
- output is `egui::Mesh`, already projected into 2D, not raw `[f32;3]`;
- `project`, `add_quad`, `add_tri`, `add_left`, `add_right`, `add_top`,
  `add_bottom`, `quad_triangle_indices`, and `FaceKind` are private;
- `add_quad` discards faces whose current tile id is `0`, `>= TILE_COUNT`, or
  invalid, and applies `TileAnimations`;
- output receives UVs, lighting, atlas coordinates, painter ordering, flat
  face culling based on camera, and optional diagonal culling;
- `MapRenderer::new` requires `StyFile`; it is not a minimal GMP renderer.

**Recommended:** implement renderer-agnostic raw mesh emitters in this project
by porting the shape logic from GTA2-RE, keeping GTA2-RE unchanged. Replace
`project(...)` output with raw world-space points; replace `add_quad` output
with four raw vertices + two triangles; replace `add_tri` output with three
vertices + one triangle. Preserve local cell coordinates, face order, slope
branches, flat rules, and `face_tile` inclusion checks. Copy the relevant pure
tests from `GTA2-RE/src/renderer/tests.rs`, removing UV, shading, atlas,
animation, projected-position, and painter-order assertions.

If raw mesh extraction proves broadly useful, propose a later upstream refactor
of GTA2-RE: extract `renderer/mesh.rs` shape emission into public
`mesh3d.rs`, parameterized by an `emit_quad(world, face, kind, ab, shade)`
sink. Have GTA2-RE call it with projected egui output and have GMP Viewer call
it with raw triangles. Do not block iteration 1 on modifying GTA2-RE; that
repository currently has unrelated work and should not be disturbed.

#### `MapRenderer` alternative (not recommended for iteration 1)

Using `MapRenderer` unchanged would require `.STY`, would render GTA2's fixed
semi-3D projected camera, would apply hidden flat culling and shading, would
cull absent/invalid tiles, and would not expose raw 3D geometry. Reusing only
`map.rs` gives nearly all required value without this coupling.

#### Legacy editor reference

`Documents/GTA2/gta2_map_editor/` is a **reference, not a reusable module**.
It contains `Editor.exe`, `Bapi.dll`, `EDITOR.HLP`, `Editor.cnt`,
`HotKeys.txt`, and rendering DLLs (`3DMA.dll`, `D3DPoly.dll`, `Polygon.dll`,
`Load3DMA.dll`, `Cache.dll`, `DMAVideo.dll`, etc.), but no C/C++/Delphi
source. Its rendering is Windows/Direct3D-era and cannot be linked into a
portable Rust/egui app.
Use its help, block inspector, screenshots, or a Windows/Wine run only as an
external behavioural oracle if available. Do not copy its data files.

## 3. GMP format reference

Authoritative external reference:

- <https://gtamp.com/gta2/gta2-gmp-map-file-format/>
- GTA2 GBH Map Format, version 8.2, 18 August 1999; GTAMP revision 8.3.
- GTA2-RE `src/map.rs`, `src/renderer/mesh.rs`, and
  `src/renderer/tests.rs`, which map the documented format to tested Rust.
- `GTA2-RE/docs/game-re.md` for engine-specific observations.
- `Documents/GTA2/gta2_map_editor/EDITOR.HLP` and `HotKeys.txt` for legacy
  editor behaviour only.

### Container

```text
header:
  char   file_type[4]   // "GBMP"
  uint16 version_code   // released PC maps: 500
  repeated chunks:
    char   chunk_type[4]
    uint32 chunk_size    // payload bytes, excluding this 8-byte header
    uint8  payload[chunk_size]
```

Chunks can occur in any order; unknown chunks must be ignored. A read-only
viewer need not preserve them. Chunks seen in checked released PC maps:

```text
CMAP  legacy 16-bit compressed map
DMAP  authoritative 32-bit compressed map in released PC maps
ZONE  named rectangular zones
MOBJ  map objects
PSXM  PC/PlayStation tile mapping table
ANIM  tile animations
LGHT  static point lights
RGEN  generated junction/route-finding data
EDIT  legacy editor data; format not documented here
```

`UMAP` is documented as possible but is not required for released PC maps.
PC maps often contain both `CMAP` and `DMAP`; **prefer `DMAP`**. Both legacy
`CMAP` and `DMAP` maps are in scope because `parse_gmp` supports both.

### Map dimensions and cells

- Fixed `256 × 256 × 8`; `x,y` in `0..255`, `z` in `0..7`.
- 12-byte `block_info` per **distinct** block, not per cell. Compression shares
  identical blocks. One tile/cell width equals one world unit; one block height
  equals one world unit.
- Fixed-size uncompressed map would be 6 MiB; files are column-compressed.
- World convention in GTA2-RE: `x` east, `y` south, `z` up. Cell `(x,y,z)`
  occupies `x..x+1`, `y..y+1`, `z..z+1`. Match this convention; only screen
  projection needs a different camera basis.

### `DMAP`

```text
base:          uint32[256][256] row-major  // DMAP dword offsets, 0 = air
column_words:  uint32                      // number of dwords in column
column:        variable-length records     // offsets are relative to column
num_blocks:    uint32
blocks:        block_info[num_blocks]

column record:
  uint8  height       // one past highest occupied level; GTA2-RE uses 0..8
  uint8  offset       // number of empty blocks at bottom
  uint16 pad
  uint32 block_id[height - offset]
```

At cell `(x,y)`, `base[y][x] == 0` means no column. Otherwise `base[y][x]`
indexes `column`. `block_id[0]` is at z `offset`; ids run through z
`height - 1`; id `0` is an explicit air slot. Height/offset details must come
from GTA2-RE's tested `parse_dmap`, not from a superficial reimplementation.
Block id `0` always represents an all-zero air block.

### `CMAP`

Legacy version uses `uint16` base offsets, `uint16 column_words`, `uint16`
block ids, `uint16 num_blocks`, and padded shorter column records; block data
remains 12 bytes per block. `gta2_rs::map::parse_cmap` in GTA2-RE is private,
but `parse_gmp` selects it when no `DMAP` exists. Prefer delegating all details
to GTA2-RE.

### `block_info`

```text
uint16 left;    // west  side
uint16 right;   // east  side
uint16 top;     // north side
uint16 bottom;  // south side
uint16 lid;     // top   side
uint8  arrows;  // road arrow bitmap; irrelevant to shape
uint8  slope_type;
```

Face order names match GTA2-RE. `left/right/top/bottom` here means sides, not
orientation of the lid. Do not confuse `top`/`bottom` side faces with lid.

#### Side-face words (`left`, `right`, `top`, `bottom`)

```text
bits  0–9   tile graphic number; 0 = blank
bit  10     wall collision
bit  11     bullet wall
bit  12     flat / transparent two-sided face
bit  13     flip (rendering only)
bits 14–15  rotation code (rendering only): 0,90,180,270
```

Only `(wall,bullet) = (1,1),(1,0),(0,0)` are valid in ordinary source maps;
diagonals have collision restrictions. Wall/bullet bits do **not** alter mesh
presence in GTA2-RE. The raw mesh viewer can expose them as inspection data.

#### Lid word

```text
bits  0–9   tile graphic number; 0 = blank
bits 10–11  lighting level 0–3
bit  12     flat / transparent two-sided face
bit  13     flip (rendering only)
bits 14–15  rotation code (rendering only)
```

Lighting, flip, and rotation do not change untextured mesh shape. `face_flat`
does affect which faces are emitted on flat blocks and flat slopes.

#### `slope_type`

```text
bits 0–1   ground type: 0 air, 1 road, 2 pavement, 3 field
bits 2–7   slope index 0–63
slope byte = (slope_index << 2) | ground_type
```

Slope index table (ranges only; **`slope_gradient` in GTA2-RE gives the
exact direction, level, lower/upper heights, and boundary order**):

```text
0              none / full block footprint
1–2            half-height (two-step) northward slopes, low then high
3–4            half-height southward slopes, low then high
5–6            half-height westward slopes, low then high
7–8            half-height eastward slopes, low then high
9–40           eighth-height (eight-step) slopes; eight steps per direction;
               north/south/west/east order in `slope_gradient`
41–44          full-height (one-step) slopes; north/south/west/east order in
               `slope_gradient`
45–48          diagonal walls
49–52          3- or 4-sided triangular diagonal slopes
53–56          partial block left/right/top/bottom
57–60          partial top-left/top-right/bottom-right/bottom-left corners
61             partial centre block
62             reserved
63             slope is in block above / placeholder; no slope deformation of
               this block; preserve any emitted ordinary faces
```

Do not rely on abbreviated GTAMP labels such as “up/down” for direction;
GTA2-RE names direction relative to cell edges and has tests for exact mapping.
Copy `slope_gradient_matches_engine_table` expectations. Partial-block source
documentation and comments are not fully consistent; **GTA2-RE's tested
`partial_block_rect` output is the implementation oracle**.

### What can be omitted safely

GMP can contain `ZONE`, `MOBJ`, `LGHT`, `ANIM`, `PSXM`, `RGEN`, `EDIT`, and
unknown chunks. A block-mesh viewer can ignore them after inventory. No `.STY`
is needed to construct raw geometry. Hidden faces cannot generally be restored
from a compressed map because they have already been removed. `CMAP`, when
present, does not need to be parsed if `DMAP` is present. No game-root or
original executable discovery is required.

## 4. Mesh extraction details

### Coordinates and output

For each cell `(x,y,z)`, local coordinates `x0/x1`, `y0/y1`, `z0/z1`, and local
fractions `px0,px1,py0,py1`, match GTA2-RE. Flat cells use `(px0,px1,py0,py1) =
(0,1,0,1)`. Partial blocks use `partial_block_rect(slope_type)`. Translate
local cell-local points by `(x,y,z)` only after slope construction. Keep all
positions finite `f32`. Never generate NaNs for degenerate faces; preserve
intentional duplicated-corner quads in triangular diagonal cases, but verify
which triangles are nonempty. Optional normals are computed only after positions
are correct.

### Flat blocks

A full non-partial, non-diagonal cell emits:

```text
left   x=x0,  y=y0..y1, z=z0..z1
right  x=x1,  y=y0..y1, z=z0..z1
top    y=y0,  x=x0..x1, z=z0..z1   // north
bottom y=y1,  x=x0..x1, z=z0..z1   // south
lid    z=z1,  x/y footprint, possibly tilted only on slopes
```

A standalone full block with five drawn faces emits 5 quads = 10 triangles =
20 vertices if per-face vertices are retained. In a solid map hidden faces may
be absent. Do not infer occupancy solely from emitted face count.

### Gradient slopes

Use `SlopeGradient::height`. `lower`, `higher`, and `direction` describe lid
heights at the low/high edges. Side heights at relevant edges are taken from
`top_h(x_off,y_off)`, matching GTA2-RE. Lid corners are:

```text
z_00 = z0 + top_z(px0,py0)
z_10 = z0 + top_z(px1,py0)
z_11 = z0 + top_z(px1,py1)
z_01 = z0 + top_z(px0,py1)
```

Slope index 1–8 uses `size=2`, slope index 9–40 uses `size=8`, slope index
41–44 uses `size=1`, with `lower/higher` derived from `level`; simply
interpolating all slopes from 0 to 1 would be wrong. Delegate to
`slope_gradient`.

### Partial blocks

`partial_block_rect(slope_type)` returns `(px0,px1,py0,py1)`. Keep full block
height. Side faces sit on the reduced rectangle; top/bottom and wall segment
extents are reduced accordingly. Do not render a full 1×1 lid. Partial slope
lidless special cases are not relevant here. Use GTA2-RE constants `T = 3/8`,
`F = 5/8`; copy its exact rectangles. Partial blocks are separate from
triangular diagonals and should not accidentally use slope-gradient scaling.

### Diagonal walls, slope indices 45–48

Port each complete GTA2-RE branch, not a generic cube. These are triangular
prisms: two ordinary walls, one diagonal cut face, triangular lid, reduced
ordinary walls; which `left`/`right`/`top`/`bottom` source face supplies which
diagonal material is irrelevant to raw geometry but **which sides are emitted
matters**. Preserve corner ordering and intentional duplicated-corner lids if
rendering output needs GTA2-compatible quads. Flat-face logic is applied only
where GTA2-RE applies it, not inside the early diagonal branches. In raw
geometry mode, source tile id `0` need not block output; in “drawn-only” mode,
apply exactly GTA2-RE inclusion checks.

### Triangular diagonal slopes, slope indices 49–52

Port both forms:

- **lidless / peak:** `face_tile(lid) == 0x3FF`; heights `h` has one peak
  corner at full height and other corners at base; emits diagonal cut triangle,
  two walls, no triangular lid; ordinary walls have reduced heights; floor or
  other walls required by `Draw3SidedDiagonal*`; no lid.
- **4-sided / chamfer:** `face_tile(lid) != 0x3FF`; heights are full except one
  cut-away corner; emits diagonal cut, reduced walls, and triangular lid; lid
  has a duplicated-corner quad reduced to one visible triangle. Preserve which
  side (`left` or `right`, `top` or `bottom`) is used and the `special`,
  `peak`, `slots`, ordering logic in GTA2-RE.
- `lidless` does **not** mean `face_tile(lid)==0`; it means `face_tile(lid) ==
  0x3FF` for these slope types.
- `add_tri` output remains one triangle. `add_quad` output remains two
  triangles, even when a quad has a repeated corner.

### Flat faces and fence handling

`face_flat` changes emission; it is not just a rendering transparency flag.
Port GTA2-RE branches for matching `left/right`, `top/bottom`, `flat`, `dup_*`,
`px0/px1`, `py0/py1`, `top_h`, and per-block source-face checks. Matching sides
may cause opposite/reverse faces; nonmatching sides may suppress ordinary faces.
GTA2-RE applies camera-relative `edge_west`, `edge_east`, `edge_north`,
`edge_south` tests to flat output. A camera-independent raw mesh extraction must
choose explicitly:

1. **recommended iteration 1:** extract camera-independent geometry matching
   non-flat geometry and run flat cases in renderer tests separately; or
2. expose a `camera` input for GTA2-RE-compatible flat culling.

Do not silently claim camera-independent output is pixel-identical to GTA2-RE
when GTA2-RE itself uses camera-relative flat culling. Flat-face effects that
change source-face selection must still match.

### Face inclusion versus shape

Decouple these questions in tests:

- **shape:** which triangles are produced for a slope/partial/diagonal block;
- **drawn-only:** at the `add_quad` / `add_tri` sink,
  `tile_id = TileAnimations::remap(face_tile(source))` is nonzero and
  `< TILE_COUNT`. With no animation, `tile_id == face_tile(source)`. Preserve
  any raw-source-word checks in individual callers; don't add a universal raw
  check if GTA2-RE relies on the sink check;
- **rendering:** how emitted triangles are coloured, depth-sorted, clipped,
  culled, or textured.

GTA2-RE applies `tile_id == 0`, `tile_id >= TILE_COUNT`, `tile_id` after
animation remap, and painter/camera culling after some shape emission. The raw
viewer must state which stage it implements. If rendering “all structure,” do
not alter the tested slope geometry; only change face inclusion.

## 5. Rendering plan

### Iteration-1 renderer: simple software projection into egui

No `wgpu`, `three-d`, Bevy, or OpenGL pipeline is necessary for a simple mesh
viewer. Implement `render3d.rs` around egui `Painter`:

```rust
pub struct OrbitCamera {
    pub target: [f32;3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub orthographic: bool,      // optional; perspective default
}

pub struct ProjectedVertex {
    pub screen: egui::Pos2,
    pub depth: f32,
    pub clip: bool,
}

pub fn project_point(p: [f32;3], camera: &OrbitCamera, rect: egui::Rect)
    -> Option<ProjectedVertex>;
```

Requirements:

- Perspective projection; optional orthographic later.
- Z-up orbit camera around `target`; derive `eye`, `forward`, `right`, `up`.
- Near-plane handling. Skip segments whose endpoints are behind the near
  plane in iteration 1, or implement proper clipping before claiming accuracy.
- Project triangle/quad edges for wireframe. If solid mode is added, sort
  triangles back-to-front and acknowledge no depth buffer; correct intersecting
  geometry requires GPU depth testing.
- Apply egui clipping; avoid emitting NaN/infinite screen coordinates.
- Keep a `PaintCache`; rebuild projected output only when mesh, camera, or
  viewport changes.
- Cull offscreen output where useful; full-map wireframe can be expensive.

Interaction:

```text
left drag        orbit
right/middle drag pan  (middle drag pan if supported)
scroll           zoom
double-click     fit / reset
Fit              frame bounding box
Reset            known camera for full map
```

Keyboard shortcuts can follow `GXT viewer` / `STY viewer`, but are not required.

### Performance constraints

GTA2 has at most `256×256×8` cells, but checked full cities contain roughly
1,000–18,500 distinct blocks; actual emitted geometry can contain hundreds of
thousands of triangles. Build `Mesh3D` once per load and filter by rebuilding
only when filters change. Do not rebuild per egui frame. Full-map software
wireframe may still exceed egui painter budgets.

Iteration-1 verification should start with a one-block synthetic map and a
small region/filter. Full `wil.gmp`, `ste.gmp`, `bil.gmp`, `wil-multi.gmp`,
`bil-multi.gmp`, `mp*-comp.gmp`, and bonus `lorne*` / `mike*` maps are local
stress tests, not required CI fixtures. If full-map performance fails, add in
this order:

1. cell/z/region filters;
2. per-layer meshes;
3. edge deduplication (only after raw output is correct);
4. hidden/internal face checks against neighbours (not format restoration);
5. viewport culling;
6. flat solid first, then GPU depth-tested rendering.

Do not reduce accuracy by rendering only lids unless clearly labelled. Do not
run hidden-face removal against original maps unless tested; GTA2 relies on
compression-time removal and special flat/diagonal rules.

### Suggested colours

No style texture in iteration 1. Use contrasting flat colours per side, z
layer, slope kind, or cell checkerboard. Colouring can help verify emission.
Wireframe base colour can remain white/light grey. Keep a dark viewport and a
visible grid. Axis colours convention: X red, Y green, Z blue. Keep labels
consistent with `x east`, `y south`, `z up`.

## 6. UI plan

```text
┌──────────────────────┬───────────────────────────────────────────┐
│ GMP Viewer           │                                           │
│ [Open GMP…]          │                                           │
│ path…                │             orbitable mesh view            │
│                      │                                           │
│ Map info             │                                           │
│  version, chunks     │                                           │
│  blocks, cells       │                                           │
│  triangles, bounds   │                                           │
│                      │                                           │
│ Render               │                                           │
│  wireframe/solid     │                                           │
│  colour mode         │                                           │
│  z min/max           │                                           │
│  region (later)      │                                           │
│  Fit / Reset         │                                           │
│                      │                                           │
│ Selected block       │                                           │
│  cell, id, slope     │                                           │
│  faces, arrows       │                                           │
└──────────────────────┴───────────────────────────────────────────┘
```

Start with a simpler single scrollable side panel if necessary. No editing
widgets. Show “no map loaded”, “loading…”, “invalid GMP: …”, “empty map”, and
“map has no drawn faces” states. On load error, keep the app alive and retain
or clearly mark any previous mesh; never silently show stale data as the newly
selected file. On successful reload, replace mesh and refit only if requested.
Remember last-opened directory only if trivial; persistence is not required.

Drag-and-drop `.GMP` / `.gmp`; extension checking must not reject valid
content merely because case differs. Initial `argv[1]` path support. Add
`rfd::FileDialog` with filter `GMP` / `gmp`. File reading uses `std::fs::read`;
no writing.

## 7. Tests

### Required synthetic tests (no game assets)

Mesh:

1. Empty `GmpMap` / no referenced columns / only id `0` produces no triangles.
2. One full block at `(x,y,z)`, all source face words nonzero and tile ids
   drawn, no neighbours:
   - left/right/top/bottom/lid positions;
   - correct west/east/north/south orientation;
   - `x,y,z` translation;
   - lid at `z+1`, sides from `z` to `z+1`;
   - 10 triangles for 5 quads; stable ordering; no duplicate NaNs.
3. Face presence:
   - raw source word `0` suppresses a face with identity animation;
   - `face_tile(source)==0` suppresses a drawn face with identity animation
     even if high flag bits are nonzero; **this distinction occurs in real
     maps**;
   - high flag bits with tile id `0` are not accidentally counted;
   - face tile id `0x3FF` and reserved ids are handled separately from ordinary
     drawn tiles;
   - `lid`, `left`, `right`, `top`, `bottom` high-bit fields are read correctly.
4. `slope_type` low two ground-type bits do not change geometry.
5. `Column::offset`, `height`, air id `0`, holes, multiple z levels, shared
   block ids, cells at map edges, x/y/z translation.
6. Every slope family. Reuse or port GTA2-RE tests:
   - `slope_gradient_matches_engine_table`;
   - `slope_heights_rise_in_the_gradient_direction`;
   - north/south/east/west, half-height, 1/8-height, full-height;
   - `north_slope_flat_top_stays_on_north_edge`;
   - `north_slope_flat_bottom_only_draws_from_the_south`;
   - `west_slope_flat_right_only_draws_from_the_east`;
   - `mesh_keeps_engine_face_order`, `mesh_build_is_deterministic`;
   - `diagonal_wall_up_left_uses_cut_face_and_triangular_lid`;
   - `triangular_diagonal_peak_has_two_walls_and_no_lid`;
   - `triangular_diagonal_chamfer_has_lid_triangle`;
   - slope tests for all indices 45–52;
   - all partial rectangles 53–61; full height retained; reduced footprint;
   - slope index 63 placed underneath an actual slope; slope index 62 safe;
   - `partial_block_rect` exact mappings; no panic on unknown `slope_type`.
7. Quad triangulation uses `(0,1,2),(0,2,3)`, ring order preserved; triangle
   indices always in bounds; output deterministic; generated positions finite.
8. Camera-independent output versus GTA2-RE flat-culling output: test which
   contract is implemented; don't accidentally assert camera independence if
   flat rules require camera.

Parser / container:

- synthetic minimal `GBMP` + `DMAP`, `GBMP` + `CMAP`, unknown chunks,
  reordered chunks, `DMAP` preferred over `CMAP`, truncated header/chunk,
  invalid magic, invalid block ids, empty map; no panic; clear errors.
- synthetic `DMAP` column `offset`, `height`, `pad`, shared ids, block 0.
- parse errors are shown in UI.

Renderer:

- projection of known camera points; centre/axis orientation; zoom/orbit/pan;
  `Fit` bounding box; empty mesh; behind-near points; clipping; deterministic
  output; no NaN/infinite coordinates.
- projected full block has visible expected edges in wireframe; triangulated
  solid has expected triangle count if solid is enabled.
- UI smoke test renders empty, error, one-block, slope, full filtered maps
  without panic; renders side panel and viewport; file-open error keeps app.

### Validation against GTA2-RE

1. Run GTA2-RE's map/renderer tests to establish baseline (do not edit its
   working tree).
2. Compare `parse_gmp` output for the same `wil.gmp`: chunk presence, num
   blocks, referenced blocks, columns, zones/objects/lights/anim counts.
3. Port GTA2-RE renderer fixtures and compare raw emitted `world` positions.
   To test GTA2-RE itself, instrument `add_quad` / `add_tri` in a test-only
   branch or add an upstream raw-mesh test; do not change projected output in
   iteration 1.
4. For one full block, half slope, full slope, each diagonal, each triangular
   diagonal, partial block, and flat case, compare emitted raw points and face
   inclusion with GTA2-RE (controlling camera-independent versus flat-culled
   mode explicitly).
5. Compare output counts on `wil`, `ste`, `bil`, `mp1-comp`, `lorne2e`, and
   `mike1e`, if available. Compare per-layer triangle totals and bounding
   boxes; investigate discrepancies rather than adjusting tests to match.
6. Compare rendered screenshots with GTA2-RE or the original Windows editor
   only after raw mesh equality; screenshot differences are not a substitute
   for mesh tests. Original game `.STY` rendering is a later phase.

### Optional real-data tests

```text
GMP_VIEWER_TEST_DATA=/path/to/GTA2/data cargo test
```

Tests look for `wil.gmp`, `ste.gmp`, `bil.gmp`, `mp1-comp.gmp`, `lorne2e.gmp`,
and `mike1e.gmp` only when the environment variable is set. They must pass on
synthetic data on a clean checkout. No copyrighted `.GMP`, `.STY`, `.SCR`, or
`.GXT` data enters `git`. Print chunk inventory, num blocks, emitted triangle
count, slope histogram, and bounds as diagnostics, not as brittle universal
facts unless tied to a known local fixture.

## 8. Implementation phases

### Phase 0 — scaffold and readable maps

- [x] Create Cargo project in existing `GMP viewer/`; package `gmp-viewer`.
- [x] MIT licence, README, `.gitignore`, `PLAN.md`; no assets.
- [x] Add `gta2-rs` path dependency; verify `cargo check` and eframe choice.
- [x] Add `Open` / `argv[1]`, read `.GMP`, call `gta2_rs::map::parse_gmp`.
- [x] Show file/version/chunk inventory, `CMAP` / `DMAP`, block/cell counts,
      zones/objects/lights/animation counts, and errors.
- [x] `cargo fmt`, `cargo check`, `cargo test`, `cargo clippy`.
- [x] Verify synthetic maps and local `wil`, `ste`, `bil`, `mp1-comp` data.
- [x] Run empty app interactively.

### Phase 1 — simple full-block mesh and orbit viewer

- [x] `Mesh3D`, `Vertex3`, triangle indices, bounds, stats.
- [x] Full-block emitter; match GTA2-RE drawn-face inclusion, `flat` source
      checks and mirrored copies, `block_at` conventions and column handling.
      Optional “all structure” remains later.
- [x] Emit full map; translate cells by `(x,y,z)`.
- [x] Simple `OrbitCamera`, projected wireframe, pan/zoom/orbit/reset/fit.
- [x] Scroll and pinch zoom; `+`, `-`, and keyboard `+` / `-` (with `=` for
      `+`); `+` / `-` buttons; arrow keys move the map.
- [x] Synthetic one-block tests; render empty and populated views.
- [x] Verify one full block has 10 triangles; verify face order/sides.
- [x] Verify actual `wil.gmp` mesh is nonempty and stays correct on reload.
- [x] Cache mesh; rebuild `flat` maps only when camera x/y changes.
- [x] Face colours; axes/grid; bounding box.
- [x] Special slope/partial/diagonal blocks are counted, not drawn as cubes.

### Phase 2 — accurate GTA2 geometry

- [x] Port `add_left/right/top/bottom`, `add_quad`, `add_tri`.
- [x] Gradient slopes 1–44 via `slope_gradient`.
- [x] Diagonal walls 45–48.
- [x] Triangular diagonal slopes 49–52, `0x3FF`, chamfer/peak.
- [x] Partial blocks/corners 53–61 via `partial_block_rect`.
- [x] Flat source-face logic; match GTA2-RE camera-dependent contract;
      `Gta2Projection` retains diagonal projection-angle checks; raw output
      itself is camera-independent except for source-face culling.
- [x] Slope histogram; tests for every family.
- [x] Compare against GTA2-RE renderer tests and real city maps.
- [x] Real `wil`, `ste`, `bil`, `wil-multi`, `bil-multi`, `mp1-comp`,
      `mp2-comp`, `mp5-comp`, and reload checks.

### Phase 3 — usable viewer polish (still no editing)

- [x] z-layer range; x/y region; cell inspection; reset filters.
- [x] solid shaded mode; correct near-plane clipping; back-to-front painter
      ordering; simple per-face shading. Not pixel-accurate for intersecting
      surfaces; GPU depth testing remains a later upgrade. Optional edge dedup
      remains unimplemented.
- [x] mesh export to OBJ or glTF: currently rendered/filtered triangles;
      Wavefront OBJ and self-contained binary glTF 2.0 (`.glb`); no textures.
- [x] persistent last path / recent maps; keyboard controls; accessible labels.

### Phase 4 — PlayStation 1 maps

- [x] Auto-detect `CMAP`-only PS1 `GBMP`-less maps.
- [x] Reuse `CMAP` base/column/height/offset layout.
- [x] `num_complete_blocks` includes reserved block 0.
- [x] Split complete `block_info` pool and lid-only `partial_block_info` pool.
- [x] `0x400` first padding and `0x600` second padding.
- [x] Remap ordinary ids unchanged; remap `id >= 0x8000` to
      `num_complete_blocks + (id - 0x8000)`.
- [x] Synthesize lid-only blocks with blank sides and retain lid/arrows/slope.
- [x] Restore PS1 dummy lid `384` to `0x3FF` for triangular diagonal slopes
      49–52 where required.
- [x] Reuse accurate `Mesh3D`, slopes, filters, solid rendering, inspection.
- [x] Verify retail `BIL`, `STE`, `WIL`, `LORNE*`, `MIKE*`, bonus maps.
- [x] Exact independently-converted `BIL` mesh equality.
- [x] Format/version/compression inventory for PS1.
- [x] Synthetic complete, partial, padding, remap, air, offset, slope,
      malformed-input tests; optional `GMP_VIEWER_PS1_DATA` tests.
- [x] Source notes: GTAMP §12; community PSX `CMAP`; Valps converter.
- [x] Parse PS1 `ZONE`, `ANIM`, `RGEN`, `PSXM`; render zone, animation,
      route-finding, tile-mapping, block, slope, light/object, chunk, and format
      metadata in **Show map info**; retain unknown chunks in inventory.
- [x] Share `RGEN` / `PSXM` parsing for released PC GTA2 `RGEN` / `PSXM`.
- [ ] Convert PS1 `PSXM` tile remapping / PS1 style data; only mesh geometry
      is currently required.

### Later, separate projects/iterations

- Additional style selection; `.STY` style loading, rendered map tiles, palettes,
  transparency, lighting, original GTA2 shading; tile animation remapping,
  `PSXM` conversion, and PlayStation-style tile conversion.
- Optional `show hidden surfaces` / `show all structure` and per-block
  inspection. Distinguish renderer-suppressed faces from faces removed during
  GMP compression; the latter cannot be restored without reconstruction.
- Faithful `MapRenderer` rendering, hidden-surface comparison, camera presets
  matching in-game, screenshots.
- `EDIT`, `UMAP`.
- `.SCR` scripts, parked cars, map objects, lights, zones overlay.
- Renderer-agnostic GTA2-RE `mesh3d` extraction.
- CMAP/DMAP writing, hidden-surface reconstruction, map editing, legacy
  Windows-editor interoperability; **not implied by read-only mesh viewing**.
- GTA1 `.CMP` geometry support (phase 1) is implemented; `.G24` styles follow.
  implemented; conversion and viewer integration remain future work. See
  [PLAN-GTA1-CMP.md](PLAN-GTA1-CMP.md) for the full plan.

## 9. Acceptance criteria for iteration 1

A user can:

```sh
cd "Opencode/GMP viewer"
cargo run --release -- "$HOME/Documents/GTA2/data/wil.gmp"
```

or launch `gmp-viewer` and open `wil.gmp`, `ste.gmp`, `bil.gmp`, `mp1-comp.gmp`,
`lorne2e.gmp`, `mike1e.gmp`, or a synthetic minimal `.GMP`.

Then they can see and navigate accurate wireframe block mesh, including sloped
blocks; see useful stats; orbit, pan, zoom, reset, and fit; reopen another map;
and receive clear errors for missing, invalid, truncated, empty, or drawn-face-
free files. A map with only hidden/zero-tile faces is “no drawn faces,” not a
crash. No game data or `.STY` file is required for raw mesh; no original
Windows editor is required; no repository test requires copyrighted assets.

CI / local verification:

```sh
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Run real-data checks separately with `GMP_VIEWER_TEST_DATA`. A claim that
geometry matches GTA2-RE must name the tests/checks actually run. A check only
counts if it could fail on incorrect output. Do not commit `*.gmp`, `*.GMP`,
`*.sty`, `*.scr`, `*.gxt`, `/data/`, `/target/`, or generated screenshots
containing copyrighted game art.

## 10. Data policy

- Repository contains **code only**; user supplies their own legally obtained
  GTA2 installation and `.GMP` file.
- No `Documents/GTA2` assets are copied into `GMP viewer/`.
- `.GMP` is read, never modified. Preserve file timestamps/content; reload
  only replaces in-memory state.
- `.gitignore` at least:

```gitignore
/target/
*.gmp
*.GMP
*.gmp.bak
*.sty
*.STY
*.scr
*.SCR
*.gxt
*.GXT
*.sdt
*.raw
*.wav
*.bik
/data/
/screenshots/
/captures/
```

Do not ignore generated documentation images indiscriminately if later added;
use a narrow pattern or `git check-ignore`. The current `STY viewer` data
policy can be followed. Keep logs free of copyrighted full-file dumps. Secrets
are irrelevant; no network or external service is needed.

## 11. Decisions recommended

1. **Renderer:** Rust + `eframe`; simple software orbit + egui wireframe first,
   GPU only after raw mesh correctness.
2. **Reuse:** path-depend on `../GTA2-RE` and use `gta2_rs::map`; port private
   raw slope emission locally; leave GTA2-RE untouched.
3. **Fidelity:** accurate GTA2 slope/partial/diagonal mesh, not cube-only
   approximation; raw geometry first, `.STY` textures later.
4. **Drawn faces:** default to GTA2-RE drawn-face inclusion; consider an
   explicit `Show hidden/undrawn structure` toggle only after correctness.
5. **Flat faces:** match GTA2-RE exactly, including camera-dependent branches;
   don't claim simpler camera-independent output is equivalent.
6. **Scope:** read-only viewer; no editing; no legacy DLL reuse.
7. **Tests:** synthetic tests for every slope family + real maps only when
   user-supplied; validate against GTA2-RE before claiming engine fidelity.

### Confirmed decisions

- Accurate **wireframe raw mesh**, not cube-only approximation, for iteration
  1; textured rendering can follow.
- Match GTA2-RE **faces drawn in-game** by default. Later add independent
  optional `show hidden surfaces` / `show all structure` and `show textures`
  selections. Do not render hidden or texture extras in iteration 1. Some
  faces removed by GMP hidden-surface removal cannot be recovered merely by
  changing face inclusion; per-block inspection must say which blank or
  suppressed faces are available.
- Path dependency on `Opencode/GTA2-RE`, package `gta2-rs`; do not modify
  GTA2-RE for this project. GTA2-RE's `eframe 0.37` can be updated separately
  later.
- **`eframe 0.38`.**
- **GTA2-RE flat-face culling has priority.** Match it first; a
  camera-independent mesh export mode can be added separately later.

## 12. Source notes from inspection

Checked locally:

- `Opencode/GMP viewer/` — empty destination.
- `Opencode/GTA2-RE/src/map.rs` — `GBMP` check, `CMAP`, `DMAP`, `DMAP`
  preference, `BlockInfo`, `Column`, `BlockType`, `slope_gradient`,
  `partial_block_rect`, `face_*`, `GmpMap::block_at`, `parse_gmp`, other
  chunks; released-map tests.
- `Opencode/GTA2-RE/src/renderer/mesh.rs` — slope-aware `build_mesh_layers`,
  `add_*`, `FaceKind`, `face_uv`, `quad_triangle_indices`, slope indices
  45–61, `flat`, partial, triangular, diagonal, `TILE_COUNT=992`.
- `Opencode/GTA2-RE/src/renderer.rs`, `renderer/tests.rs`, `sty.rs`,
  `tile_anim.rs`, `lighting.rs`, `scr.rs`, `objects.rs` — reuse boundaries.
- `Opencode/GTA2-RE/Cargo.toml` — package `gta2-rs`, public library, eframe
  0.37, renderer dependencies.
- `Opencode/STY viewer`, `Opencode/GXT viewer`, `Opencode/SDT player`,
  `Opencode/BIK player` — sibling Rust/eframe project conventions.
- `Documents/GTA2/gta2_map_editor/` — legacy `Editor.exe`, `Bapi.dll`,
  `EDITOR.HLP`, `HotKeys.txt`, rendering DLLs; no source.
- `Documents/GTA2/data/` — `wil.gmp`, `ste.gmp`, `bil.gmp`, `wil-multi.gmp`,
  `bil-multi.gmp`, `mp1-comp.gmp`, `mp2-comp.gmp`, `mp5-comp.gmp`,
  `lorne2e.gmp`, `lorne2h.gmp`, `lorne2m.gmp`, `mike1e.gmp`, `mike1h.gmp`,
  `mike1m.gmp`, `mike2e.gmp`, `mike2h.gmp`, `mike2m.gmp`, and related `.sty`
  / `.scr`; actual maps are not repo assets.
- Real `wil.gmp` inspection — `GBMP` version 500; chunks `CMAP`, `DMAP`,
  `ZONE`, `PSXM`, `ANIM`, `LGHT`, `EDIT`, `RGEN`; `DMAP`; 14,298 blocks;
  17,535 referenced columns; all slope families appear; face words with
  nonzero high bits but tile id `0` occur; rendered-face counts require
  checking `face_tile`, not just raw words.
- Checked map num-block totals include `ste.gmp` 14,053; `bil.gmp` 18,514;
  `wil-multi.gmp` 14,344; `bil-multi.gmp` 18,482; `mp1-comp.gmp` 1,140;
  `mp2-comp.gmp` 2,301; `mp5-comp.gmp` 2,140; `lorne2e.gmp` 1,169;
  `mike1e.gmp` 637.
- GTAMP GMP format document, including 256×256×8, 12-byte blocks, `CMAP`,
  `DMAP`, column layouts, slope table, face bitfields, chunk list, slope and
  diagonal notes; noted that some abbreviated community labels conflict with
  GTA2-RE's tested names.
