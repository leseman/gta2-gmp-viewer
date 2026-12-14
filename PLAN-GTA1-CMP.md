# GTA1 `.CMP` support — implementation plan

Status: **phase 0 (parser spike) implemented; phase 1 geometry support completed; phases 2–4 pending.** GTA2
features take priority.

This plan describes how to add read-only support for Grand Theft Auto 1
`.CMP` maps (including the map data from *GTA London 1969/1961* if its files
use the same layout) to the existing `gmp-viewer`. It is based on the official
DMA *CityScape Data Structure* v12.10, a byte-level check of the three local
retail maps, and the working open-source parser in
`VBGAMER45/gta1-mapeditor` (`CmpReader.cs`, `G24Reader.cs`, `TileAtlas.cs`,
`MapMesh.cs`). Phase 0 lives in `src/gta1/cmp.rs`: strict header, section,
base, column, and block validation, with no UI integration yet.

The short version:

- **CMP parsing is straightforward.** Its base/column/block compression is
  almost identical to GMP, and the viewer's mesh/overview/picking code already
  works from `gta2_rs::map::GmpMap`.
- **The work is conversion, not parsing.** GTA1 and GTA2 store face graphics,
  surface types, slopes, flats, and flips differently. A small conversion
  layer can turn a parsed CMP into a synthetic `GmpMap`, after which the whole
  existing viewer (3D view, overview, selection, block info, axes, zones)
  works unchanged.
- **Textures are a separate, larger phase.** Rendering GTA1 tiles requires a
  `.G24` style decoder (paged 64×64 indexed tiles, paged CLUTs, 1-based face
  bytes, 4 CLUTs per tile). Geometry-only support needs none of that.

## 1. What is already verified

The local maps in `~/Opencode/GTA1/Game/gtadata/` were checked byte-for-byte
against the spec. Every section ends exactly at the file length.

| File | Size | Version | Style | Column bytes | Block bytes | Block records | Object bytes | Route bytes | Nav bytes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `miami.cmp` | 404,289 | 331 | 3 | 77,046 | 28,760 | 3,595 | 31,402 | 4,416 | 385 |
| `nyc.cmp` | 468,131 | 331 | 1 | 117,694 | 42,544 | 5,318 | 42,210 | 2,423 | 980 |
| `sanb.cmp` | 420,075 | 331 | 2 | 83,858 | 32,176 | 4,022 | 37,590 | 3,576 | 595 |

Observed in the block records:

- face bytes are 1-based and section-relative;
- maximum side byte ≤ the style's side-tile count, maximum lid byte ≤ the
  style's lid-tile count;
- slope values cover 0…44 exactly as documented;
- block types cover 0…5 (one map also contains an unused `7`).

Local styles:

| Style | Version | Side tiles | Lid tiles | Aux tiles | File length |
|---|---:|---:|---:|---:|---:|
| `style001.g24` | 336 | 195 | 154 | 37 | 3,803,547 |
| `style002.g24` | 336 | 194 | 168 | 29 | 4,419,835 |
| `style003.g24` | 336 | 198 | 149 | 37 | 4,574,921 |

The `.gry` (8-bit) variants are supported via the same decoder path (version 325,
flat 768-byte RGB palette + 256×256 remap tables instead of paged CLUTs); the
auto-discovery prefers `.g24` over `.gry` when both are present.

## 2. Integration points in the current viewer

- `src/app/loaded.rs` — `LoadedMap::from_bytes()` is the format dispatcher.
  It currently accepts `GBMP` and PlayStation `CMAP`; a GTA1 branch belongs
  here. `LoadedMap` keeps the parsed `GmpMap` plus a cached `Mesh3D`.
- `src/mesh.rs`, `src/mesh/slopes.rs`, `src/overview.rs`,
  `src/render3d/picking.rs` — all iterate `map.columns`, read `map.blocks`,
  and call `BlockInfo::block_type()` / `slope_gradient()` /
  `partial_block_rect()`. They do not care where the map came from.
- `src/inventory.rs` / `src/app/map_info.rs` — display a synthetic inventory
  for non-`GBMP` inputs (already done for PS1). Add a GTA1 label and section
  summary.
- `src/app/files.rs` — Open dialog filter, drag-and-drop path handling,
  recent-map list, and style loading. `src/app/panels.rs` holds the map title
  and status text.
- `src/style.rs` — style loading. `LoadedStyle` holds `Vec<StyTile>` in atlas
  slot order, so a G24 decoder only has to produce `StyTile`s at the same
  slots as the generated face words.
- `src/recent.rs` — already stores map and style paths; no changes needed.
- `src/native_menu.rs`, `src/app/menu.rs` — no new menu items required for
  geometry; the existing Open/Recent/Style actions apply.

The key design decision: **convert CMP into `GmpMap` at load time**. Keep the
raw GTA1 structures in `LoadedMap` only where they are needed (information
panel, G24 atlas construction, future objects/routes).

## 3. CMP format reference

All integers are little-endian.

### 3.1 Header (28 bytes)

| Offset | Type | Field |
|---:|---|---|
| 0 | `u32` | version code (`331` in retail GTA1) |
| 4 | `u8` | style number (`styleNNN.g24`) |
| 5 | `u8` | sample number (`samNNN.sam`, only informational) |
| 6 | `u16` | reserved |
| 8 | `u32` | `route_size` |
| 12 | `u32` | `object_pos_size` |
| 16 | `u32` | `column_size` |
| 20 | `u32` | `block_size` |
| 24 | `u32` | `nav_data_size` |

### 3.2 Section order

```
base         256 × 256 × u32   (byte offsets into `column`; 0 = air)
column       column_size bytes (u16 array)
block        block_size bytes  (8-byte records)
object_pos   object_pos_size bytes (14-byte records)
route        route_size bytes
location     108 bytes (6 groups × 6 × (x,y,z))
nav_data     nav_data_size bytes (35-byte sectors)
```

Unlike GMP, CMP has no chunk container. Validate:

- `version == 331` (possibly accept a documented small range later);
- `column_size`, `block_size`, `object_pos_size`, `route_size`,
  `nav_data_size` are each multiples of their record sizes;
- every `base` offset is `0` or `< column_size`;
- `28 + 256*256*4 + column + block + object_pos + route + 108 + nav == len`;
- every column is internally consistent (see below).

If any check fails, return a normal "unrecognised map" error rather than
panicking. Because there is no magic, require the `.cmp` extension for the
Open dialog and treat the structural checks as the gate for drag-and-drop/CLI.

### 3.3 Base, columns, blocks

`base[y][x]` stores a **byte offset** into `column` (0 means the ground cell is
air). Divide by 2 to get the u16 index.

Column layout:

```
u16 air_count;                    // 6 - number_of_solid_blocks
u16 block_index[solid_count];     // top ... ground
```

Specifically, per the spec and `CmpMap.GetBlockStack`:

```
solid_count = 6 - air_count
blockd[0] = ground-level block        -> columns[col + solid_count]
blockd[solid_count - 1] = top block    -> columns[col + 1]
```

`column` is a shared pool. Several ground cells may point at the same column.
`block` is also a shared pool of 8-byte records:

```
u16 type_map;
u8  type_map_ext;
u8  left;    // west wall byte
u8  right;   // east wall byte
u8  top;     // north wall byte
u8  bottom;  // south wall byte
u8  lid;     // roof byte
```

Face bytes are 1-based indices into the corresponding section of the style;
`0` means "no face".

### 3.4 `type_map`

| Bits | Meaning |
|---|---|
| 0–3 | traffic direction flags (up/down/left/right) |
| 4–6 | block type: 0 air, 1 water, 2 road, 3 pavement, 4 field, 5 building, 6–7 unused |
| 7 | flat (transparent, walk/drive-through) |
| 8–13 | slope 0…44 |
| 14–15 | lid rotation: 0, 90°, 180°, 270° |

Slope numbering (matches GTA2's `slope >> 2` numbering exactly):

| Values | Shape |
|---|---|
| 1–2 | 26° up (north), low/high |
| 3–4 | 26° down (south), low/high |
| 5–6 | 26° left (west), low/high |
| 7–8 | 26° right (east), low/high |
| 9–16 | 7-step north gradient |
| 17–24 | 7-step south gradient |
| 25–32 | 7-step west gradient |
| 33–40 | 7-step east gradient |
| 41–44 | 45° north / south / west / east |

"Up types" (roads, water, pavements, fields, railway, traffic lights) are
stored in the block **above** the block that owns the graphic. This matters
for overview classification; see §4.2.

### 3.5 `type_map_ext`

| Bits | Meaning |
|---|---|
| 0–2 | traffic-light code |
| 3–4 | lid remap index (0–3) |
| 5 | flip top & bottom faces |
| 6 | flip left & right faces |
| 7 | railway |

The remap index affects textured lids only; geometry ignores it initially.

### 3.6 Objects, routes, locations, nav data

- `object_pos`: 14 bytes each — `u16 x,y,z; u8 type; u8 remap; u16 rotation,
  pitch, roll`. `remap >= 128` is a parked car (`type` indexes `car_info`),
  otherwise a map object.
- `route`: sequence of `u8 num_vertices; u8 route_type; (u8 x,y,z)[n]`.
  `num_vertices` 1…50; `route_type == 255` is a police route, otherwise a
  roadblock route number.
- `location`: 6 groups × 6 records of `u8 x,y,z`: police, hospital, unused,
  unused, fire, unused. `(0,0,0)` means unused.
- `nav_data`: 35-byte sectors — `u8 x,y,w,h; u8 sam; char name[30]`. The
  rectangle is in tile coordinates.

These are optional for first-pass geometry. Nav data is cheap and useful: it
can populate the existing zones overlay.

## 4. CMP → `GmpMap` conversion design

Create a new module tree:

```
src/gta1/mod.rs      // public entry point, Gta1Map / header / info structs
src/gta1/cmp.rs      // strict CMP parser + is_cmp()
src/gta1/convert.rs  // Gta1Map -> GmpMap
src/gta1/g24.rs      // style + tile decoder (phase 3)
src/gta1/tests.rs    // synthetic fixtures and local-file integration tests
```

`LoadedMap` gains an optional `gta1: Option<gta1::Gta1Map>` (raw parsed data,
header, style number, nav sectors, object/car counts) so the info panel and
tile renderer do not need to reverse-engineer the synthetic `GmpMap`.

### 4.1 Coordinates and columns

GTA1 is `[z][y][x]`, with `[0][0][0]` at the north-west (`back left top`) and
`z = 5` at the bottom. The viewer's world is x → east, y → south, z → up, so
x/y need no flip. Convert z so the GTA1 **ground** is `z = 0`:

For each `(x, y)`:

```
offset = base[y * 256 + x] / 2
if offset == 0: columns[y*256+x] = None
else:
    air_count = read_u16(column, offset)
    solid = 6 - air_count
    block_ids = []
    for slot in 0..solid:
        raw = read_u16(column, offset + solid - slot) // ground -> top
        block_ids.push(converted_id(raw, context))
    columns[y*256+x] = Some(Column {
        offset: air_count as u8,
        height: 6,
        block_ids,
    })
```

`GmpMap.base` is only used while parsing GMP; the viewer's mesh, overview,
and picking paths iterate `columns`. Leave `base` zeroed (or set `1` for
occupied cells for diagnostics) and treat `columns` as authoritative.

### 4.2 Block conversion

For each referenced block record, build one or two `gta2_rs::map::BlockInfo`
values depending on the effective surface type (see below).

#### Faces

Use the GTA1 bytes as GTA2 tile ids, with a fixed lid offset so side and lid
tile spaces never collide:

```
const GTA1_LID_TILE_BASE: u16 = 256; // sides 1..256, lids 257..512

fn side(byte: u8, flip: bool) -> u16 {
    if byte == 0 { 0 } else { u16::from(byte) | if flip { 1 << 13 } else { 0 } }
}

fn lid(byte: u8, rotation: u8) -> u16 {
    if byte == 0 { 0 } else {
        (GTA1_LID_TILE_BASE + u16::from(byte)) | (u16::from(rotation & 3) << 14)
    }
}
```

- side bytes → `BlockInfo::{left,right,top,bottom}`;
- lid byte → `BlockInfo.lid`;
- `arrows` is unused by the mesh renderer; leave `0` initially (traffic bits
  can be preserved later if a routing overlay is added);
- no wall/bullet/flat flags are set in the face words on the first pass.

Flip/rotation details to validate with tests:

- `type_map_ext` bit 6 flips left/right faces and bit 5 flips top/bottom
  faces. GTA2's face word bit 13 is the orientation flag consumed by
  `src/mesh/uv.rs`. The exact index mapping is face-kind dependent; start by
  setting bit 13 for the affected faces and verify against
  `TileDecodeVsPng`/the reference editor. If bit 13 turns out to be a
  vertical flip for a given face kind, adjust per `FACE_FLAGS`.
- Lid rotation maps naturally to face bits 14–15 (`rotation * 2` is the
  `face_uv` index), matching the reference editor's `EmitLid` rotation loop.

#### Surface type / slope byte

GTA2 packs the slope index in bits 2–7 and the surface type in bits 0–1:

```
gta2_slope_byte = (gta1_slope << 2) | surface
```

`gta1_slope` is 0…44 and reuses GTA2's direction/numbering, so
`slope_gradient()`/`emit_block()` produce the correct shape directly. There is
no collision with GTA2's special shapes 45–61.

One fidelity difference to watch: the reference GTA1 editor emits slope-block
side walls at full block height and uses the slope only to shape the lid;
`src/mesh/slopes.rs` shapes each side's top edge to meet the slope. The latter
is usually the better 3D result, but if silhouettes differ noticeably from the
game/reference, add a GTA1 flag that emits full-height wall quads while keeping
the sloped lid.

Surface mapping:

| GTA1 block type | GTA2 surface |
|---|---|
| 0 air, block has no faces and no slope | 0 air |
| 0 air, block has graphics (the type lives above it) | 3 field |
| 1 water | 3 field (so it is pickable and drawn) |
| 2 road | 1 road |
| 3 pavement | 2 pavement |
| 4 field, 5 building, 6–7 unused | 3 field |

The "type-only top block" rule: a block with all five face bytes zero and
slope 0 is a type carrier, not geometry. Give it surface `air` so picking and
the top-down overview skip it. For a block that *does* have graphics, use the
block type from the record directly (types are stored above the graphic, so
graphics-bearing records are usually type 0; fall back to the type of the
block above when that produces a more specific road/pavement/water surface).

Implementation suggestion for the fallback: during column conversion, after
reading the ground→top stack, compute `surface[z]` as:

```
let own = block_type(stack[z]);
let above = stack.get(z + 1).map(block_type);
let effective = if has_graphics(stack[z]) {
    match above {
        Some(2) => Road,
        Some(3) => Pavement,
        Some(1 | 4 | 5) => Field,
        _ => map(own),
    }
} else { Air };
```

Keep this rule in one function and unit-test it with a synthetic road column.

#### Flat blocks

GTA1 `flat` means transparent, full-height quads drawn only on the block's
left/top, walk/drive-through. The current mesh renderer is opaque. First pass:
**ignore the flat bit** and emit all present faces as ordinary quads. The
geometry stays correct. A later fidelity pass can add transparency-aware mesh
emission or mark the faces with GTA2's `face_flat` bit if the existing
coincident-face rules produce the right result.

#### Rotation / flips / remaps

- Lid rotation: convert as above.
- Side flips: convert as above; validate.
- Lid remap index: ignored for raw geometry; needed only for textured lids.
- Traffic direction, railway, traffic-light bits: ignored initially; preserve
  them in `Gta1Map` for a future overlay.

### 4.3 Block identity and the u16 limit

`GmpMap.columns[*].block_ids` and `GmpMap.blocks` use u16 ids, so the
converted block pool must stay below 65,536 entries. Deduplicate with a
`HashMap<BlockKey, u16>`, where the key is either the fully converted
`BlockInfo` bytes plus surface, or `(raw_block_index, effective_surface)`.
The three retail maps have 3.6k–5.3k raw records, so even two surface variants
per record stay far below the limit. Return a clear error if a pathological
map would exceed it.

### 4.4 Zones and metadata

- Convert each `nav_data` sector to a `GmpZone { zone_type: 1, x, y, w, h,
  name }`. The existing zone overlay then shows GTA1 area names for free.
  Skip empty names or zero-sized rectangles.
- Store object/car counts, routes, spawn locations, style/sample numbers in
  `Gta1Map`; the info panel can display them. Do not fabricate lights,
  animations, or map objects that the renderer does not use.
- Synthesize a `GmpInventory` for the existing info panel:

  ```
  file_type: *b"CMP1"
  version_code: 331
  chunks: BASE, COLU, BLOC, OBJP, ROUT, LOCA, NAVD (sizes from header)
  file_len: data.len()
  ```

  `map_info.rs` then labels the format "GTA1 CMP" and the compression
  "CMP base/column/block". Update the "not a valid …" error and the empty-state
  help text to mention GTA1 CMP.

### 4.5 Detection and dispatch

In `LoadedMap::from_bytes`, before the generic error:

```
} else if crate::gta1::is_cmp(data) {
    let gta1 = crate::gta1::parse(data)
        .map_err(|e| format!("could not parse GTA1 CMP {}: {e}", path.display()))?;
    let map = crate::gta1::convert(&gta1)?;
    let inventory = crate::gta1::inventory(&gta1, data.len());
    (...)
    gta1 = Some(gta1);
}
```

`is_cmp` should be strict (version + size consistency + section bounds) and
should be tried only when the data is not `GBMP`/PS1 `CMAP`. Add `.cmp` to the
Open dialog filter. Recent maps need no change; the path is just a path.

### 4.6 Style discovery

When a GTA1 map is loaded:

1. Read `style_number` from the CMP header.
2. Look for `style{number:03}.g24` next to the CMP, case-insensitively.
3. If not found, leave the map geometry-only and show a status hint:
   `GTA1 CMP loaded; place styleNNN.g24 beside the map for tile colours.`
4. The user can still open a style manually through the existing
   "Open style" action; accept `.g24` there once phase 3 exists.

Do not search the whole disk or bundle game data.

## 5. Viewer behaviour after phase 1 (geometry only)

- 3D view shows every column, with GTA1 slopes, diagonal-free shapes (GTA1
  has no diagonal walls), flat blocks drawn as full blocks, and no textures.
- Overview/top-down shows the highest surface per cell; road/pavement/field
  classification comes from the effective surface rule.
- Clicking/picking, Block ID, Go to XYZ, selection movement, axes, and the
  corner/partial-block selection logic work unchanged.
- Z range is 0…5; the existing filter defaults to 0…7 and still works. Option:
  clamp the z slider for GTA1 maps to 0…5 using `Gta1Map`.
- Drag-and-drop, CLI argument, recent maps, and File → Open all accept CMP.
- Zone overlay can show nav names (phase 2).

## 6. GTA1 style / tile support (phase 3)

Only needed for Tiles mode; geometry works without it.

### 6.1 G24 header (64 bytes / 16 × u32)

```
u32 version = 336
u32 side_size, lid_size, aux_size, anim_size
u32 clut_size, tile_clut_size, sprite_clut_size,
    newcar_clut_size, font_clut_size, palette_index_size
u32 object_info_size, car_size, sprite_info_size,
    sprite_graphics_size, sprite_numbers_size
```

Section offsets (verified against local files):

```
tiles_start      = 64
total_tile_bytes = side_size + lid_size + aux_size
padded_to_4_tiles = round_up(total_tile_bytes, 4 * 4096)
anim_start       = 64 + padded_to_4_tiles
clut_start       = anim_start + anim_size
clut_padded      = round_up(clut_size, 65536)   // 64 KiB pages
palette_index    = clut_start + clut_padded
object_info      = palette_index + palette_index_size
car_info         = object_info + object_info_size
sprite_info      = car_info + car_size
sprite_graphics  = sprite_info + sprite_info_size
sprite_numbers   = sprite_graphics + sprite_graphics_size
```

Require `version == 336` and `sprite_numbers + sprite_numbers_size == len`
(plus bounds checks).

### 6.1b `.GRY` (8-bit) variant

- Version `325`, header is **13 u32 fields = 52 bytes** (not 64 like G24).
- Same paged tile layout as G24.
- After tiles: `anim` → `palette` (768 bytes = 256×RGB) → `remap`
  (65536 bytes = 256 tables × 256) → `remap_index` (1024 bytes = 256 tiles ×
  4 remap numbers) → `object_info` → `car` → `sprite_info` →
  `sprite_graphics` → `sprite_numbers`.
- Decoding: pixel → remap table lookup (`remap_index[tile*4+0]`) → palette
  RGB; pixel 0 stays transparent. Remap 0 is baked into the remap table 0
  (identity).

### 6.2 Tile decoding

- Tiles are 64×64 bytes of 8-bit palette indices.
- The pixel section is **paged**, not flat: 4 tiles per scanline, 256 pixels
  per row. For file tile `t`:

  ```
  row_stride = 4 * 64 = 256
  tile_base  = (t / 4) * (64 * 256) + (t % 4) * 64
  pixel(x, y) = tile_data[tile_base + y * row_stride + x]
  ```

- Tile **0 of each section** (side, lid) is reserved/blank. Face byte `N`
  maps to file tile `N` (side) or `side_tiles + N` (lid). This was verified
  empirically against pre-extracted PNGs in the reference project. Aux tiles
  follow the lid section and are not referenced by block face bytes.
- CLUT decode:

  ```
  page      = clut_index / 64
  slot      = clut_index % 64
  offset    = page * 65536 + slot * 4 + pixel * 256
  rgb       = (data[offset + 2], data[offset + 1], data[offset])
  alpha     = if pixel == 0 { 0 } else { 255 }
  ```

  Each tile has four CLUT entries in `palette_index` (`4 * file_tile + remap`);
  bake remap 0 for the first pass.

### 6.3 Atlas slots and face words

The mesh's 10-bit tile id is an atlas slot index. To keep the conversion
independent of style presence, use a fixed lid base:

| GTA1 face | mesh tile id | file tile decoded into that slot |
|---|---|---|
| side byte `N` | `N` | `N` |
| lid byte `N` | `256 + N` | `side_tiles + N` |

Slot 0 is unused/transparent. Local styles have ≤ 198 side and ≤ 168 lid
tiles, so the maximum slot is 424, well under the viewer's limit of 992.

`style.rs` gets a G24 branch that returns `LoadedStyle { tiles, water_tiles }`:

- `tiles` is a `Vec<StyTile>` of length `256 + lid_tiles + 1` (or the maximum
  used slot), with `tile_id = slot`, `width = height = 64`, and RGBA pixels;
- empty slots can be zero-sized or transparent;
- `water_tiles` can be empty initially (the overview already falls back to
  surface classification). Later, derive water lids from block type 1.

Add `.g24` to the Open-style dialog filter. Keep the existing STY/PS1 paths
untouched.

## 7. Files and approximate changes

| File | Change |
|---|---|
| `src/gta1/mod.rs` | New: `Gta1Map`, header structs, `is_cmp`, `parse`, `convert`, `inventory`. |
| `src/gta1/cmp.rs` | New: strict section parser, nav/object/route/location readers. |
| `src/gta1/convert.rs` | New: column/block conversion, surface rules, dedup, zones. |
| `src/gta1/g24.rs` | New (phase 3): G24 + GRY headers, tile + CLUT/palette decode, `Vec<StyTile>`. |
| `src/gta1/tests.rs` | New: unit + integration tests. |
| `src/main.rs` / `src/lib` if any | Add `mod gta1;` beside `mod ps1;`. |
| `src/app/loaded.rs` | Format dispatch; store `gta1`. |
| `src/app/files.rs` | Open filter; recent-map handling. |
| `src/app/panels.rs` | Status/help text and map title. |
| `src/app/map_info.rs` | "GTA1 CMP" format label, section sizes, style/sample, object/route/nav counts. |
| `src/style.rs` | Phase 3: detect `version 336` G24 / `325` GRY, call `gta1::g24::decode*`; auto-discover `styleNNN.g24`/`.gry`. |
| `src/recent.rs` | None (works as-is). |
| `README.md`, `PLAN.md` | Document GTA1 support and link this plan. |
| `Cargo.toml` | No new dependencies expected. |

## 8. Tests and validation

### Unit tests (synthetic, no game assets)

- Header rejection: bad version, truncated header, section size overflow,
  end offset ≠ file length.
- Base/column parsing: air cell; one-block column; full six-block column;
  ground/top ordering; shared column referenced twice.
- Face conversion: side byte/lid byte → expected mesh tile ids; lid rotation
  bits; flip bits.
- Surface conversion: air/type-carrier/road/pavement/water/field/building;
  "type above graphic" rule.
- Slope conversion: 0, 1–8, 9–40, 41–44 → expected `slope_gradient` lower/
  higher/direction; `slope_gradient` returns the same values as for the
  equivalent GTA2 slope byte.
- Nav data → zones; objects/cars split on `remap >= 128`; route and location
  bounds.
- Dedup keeps ids < 65,536 and preserves block equality.
- G24: header offsets for a synthetic header; tile-0 shift; 4-tile page row
  addressing; BGR CLUT lookup; alpha 0 for index 0; max slot assumptions.

### Integration tests

- Parse all three local maps (path-gated/ignored if absent):
  `miami.cmp`, `nyc.cmp`, `sanb.cmp`. Assert header values, block counts,
  non-empty columns, z range 0…5, no panic, mesh has triangles, and every
  generated tile id is < 992.
- Parse the matching `style001/002/003.g24`; assert side/lid tile counts and
  that decoded tiles are 64×64 RGBA with plausible non-empty content.
- Load via `LoadedMap::from_bytes` and assert the synthetic inventory /
  format label, zones, and summary.
- Existing GTA2 tests must remain green (145 gated / 149 un-gated).

### Manual checks

- Open each of the three CMPs from the CLI, File → Open, drag-and-drop, and
  recent maps.
- Compare silhouette/top-down layout against the reference editor screenshots
  (`GTA1/mapeditor` screenshots / the web project) for `miami`, `nyc`, `sanb`.
- Verify slopes in 3D (the 45° ramps and 26° blocks are easy landmarks),
  road/pavement overview colours, picking, Block ID, Go to XYZ, axes, and the
  zone overlay.
- With phase 3: Tiles mode shows recognizable GTA1 textures, no tile-0
  garbage, no swapped side/lid graphics, and lid rotation looks correct.

## 9. Phases and checklist

### Phase 0 — parser spike
- [x] Add `src/gta1/cmp.rs` with header/section/bounds validation.
- [x] Parse base/columns/blocks into a test struct; verify end offset on all
      three local maps.
- [x] Add `is_cmp` detection and unit tests; no UI changes.

### Phase 1 — geometry in the viewer
- [x] Add `convert.rs` (columns, faces, surface/slope, dedup).
- [x] Add synthetic `GmpInventory`, `LoadedMap.gta1`, dispatch branch.
- [x] Add `.cmp` to Open dialog/help/status text.
- [x] Confirm 3D view, overview, picking, info, recents, drag-and-drop.
- [x] Run the full fmt/clippy/test/release ritual (see §10).

### Phase 2 — metadata and zones
- [x] Nav data → `GmpZone` overlay (shown in Zones menu + 3D/overview).
- [x] Map info: style/sample numbers, object/car counts, route counts,
      section sizes, "GTA1 CMP" label.
- [x] Zones menu filters by format: GTA1 shows only Navigation zones.
- [x] Route/spawn/object markers in overview (View → Markers menu):
      objects, parked cars, police/hospital/fire spawns, police/roadblock routes.

### Phase 3 — G24 tiles
- [x] G24 header/offset parser + tile/CLUT decoder (`src/gta1/g24.rs`).
- [x] Atlas slots (side `N`, lid `256 + N`), `LoadedStyle` integration.
- [x] Automatic `styleNNN.g24` discovery beside the map; Open-style filter.
- [ ] Validate flips/rotation/remap and tile-0 handling in Tiles mode.
- [x] `.gry` 8-bit support (version 325, 52-byte header, flat RGB palette +
      256-entry remap tables); auto-discovery prefers `.g24` over `.gry`.

### Phase 4 — fidelity / extras
- [ ] Flat-block transparency or GTA2-flat-face mapping.
- [ ] Water surface colours in overview using block type 1.
- [ ] Objects, parked cars, routes, spawn locations.
- [ ] GTA London variants if their CMP layout/version differs.
- [ ] README/PLAN updates and screenshots.

## 10. Engineering constraints (unchanged project rules)

After any code change:

```sh
cargo fmt --check
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
cargo build --release
cp target/release/gmp-viewer ./gmp-viewer
shasum -a 256 target/release/gmp-viewer ./gmp-viewer
```

On macOS, menu tests are `#[cfg(not(target_os = "macos"))]`-gated. To run
them, back up `src/app/{menu,tests,app}.rs`, un-gate with:

```sh
perl -0pi -e 's/#\[cfg\(not\(target_os = "macos"\)\)\]\n//g' src/app/{menu,tests,app}.rs
```

run `cargo test`, then restore the backups. Expected counts are 160 gated
/ 164 un-gated. The three local CMP cases run when `GMP_VIEWER_GTA1_DATA`
points at `~/Opencode/GTA1/Game/gtadata`; otherwise they skip.

## 11. Risks and open questions

| Risk | Mitigation |
|---|---|
| No magic in CMP → false positives | Require `.cmp` for the Open dialog; strict header/size/bounds validation; parse before dispatch. |
| GTA1 face flips/rotation differ from GTA2 face-word flags | Convert conservatively, then add synthetic UV tests and compare against the reference editor in Tiles mode. |
| Surface types live above the graphic | Centralize the "effective surface" rule and test road/pavement/water columns explicitly. |
| More than 65,535 converted blocks | Dedup by `(raw block, surface)`; check the limit and error. |
| Lid/side tile spaces overlap | Fixed `GTA1_LID_TILE_BASE = 256`; matches atlas slots; validated against local styles. |
| Style not present | Geometry-only fallback with a clear status message; never require game data. |
| Top-only type blocks picked as air | Treat no-graphics blocks as surface air; they emit no faces and are skipped by picking/overview. |
| CMP version/variant differences (London) | Accept 331 first; make the version check a named constant and document later variants. |
| Flat transparency cannot be shown with opaque mesh | Defer; geometry remains correct and the plan documents the limitation. |
| GTA1 reference draws slope-block side walls full-height, while the GTA2 emitter shapes their top edge to the slope | Compare in phase 1; if the silhouettes differ, add a GTA1 option that emits slope wall quads at full height (lid remains sloped). |
| G24 paged layout/palette mistakes | Port only the verified reference rules; test tile-0 shift, 4-tile rows, 64 KiB CLUT pages. |

Open questions to resolve during implementation:

1. Do we want a separate `GTA1 CMP` file-type badge in the title bar, or is the
   info-panel format label enough?
2. For overview classification, should water remain `Field` (pickable) or get
   a distinct `MapSurface::Water` colour using block type 1?
3. ~~Is `.gry` support worth the extra palette/remap work?~~ — **Done.** GRY
   support is implemented (version 325, 52-byte header, flat RGB palette +
   remap tables); `.g24` is preferred when both exist.
4. Should GTA1 objects/cars/routes/spawns appear in the 3D view at all, or only
   in the overview/info panel (matching how GTA2 objects are treated today)?

## 12. References

- `~/Downloads/cds-clean.txt` — official DMA *CityScape Data Structure*
  v12.10 (converted from the PDF/RTF). Sections 2 (map data) and 3 (style
  data) are the normative reference.
- `https://github.com/VBGAMER45/gta1-mapeditor`
  - `src/GTA1MapEditor.Core/CmpReader.cs` — verified CMP parser.
  - `src/GTA1MapEditor.Core/G24Reader.cs` — G24 header/sections.
  - `src/GTA1MapEditor.Rendering/TileAtlas.cs` — tile 0 shift, paging, CLUT
    indexing, atlas layout.
  - `src/GTA1MapEditor.Core/SlopeGeometry.cs` — GTA1 44-slope corner table.
  - `src/GTA1MapEditor.Rendering/MapMesh.cs` — face byte → atlas slot mapping,
    wall/lid emitters.
- `~/Opencode/GTA1/Game/gtadata/` — `miami.cmp`, `nyc.cmp`, `sanb.cmp`,
  `style001-003.g24/.gry` used for verification.
- `~/.cargo/git/checkouts/gta2-rs-*/src/map.rs` — `GmpMap`, `Column`,
  `BlockInfo`, `slope_gradient`, `partial_block_rect`, `BlockType`.
- This repository: `PLAN.md` §3/§4 for the existing GTA2 mesh pipeline and
  `src/mesh/slopes.rs` for the emitter that GTA1 geometry will reuse.
