# GMP Viewer

A standalone, read-only viewer for GTA2 `.GMP` map files. The first iteration
renders cached 3D wireframe mesh for ordinary full blocks, with orbit, pan,
scroll/pinch zoom, `+` / `-`, reset, fit, arrow-key movement, face colours,
grid/axes, bounding box, and map inventory.

GTA2 `flat` full-block face rules are matched. Accurate sloped, diagonal,
triangular, and partial blocks are reported as pending rather than approximated
as cubes; they are the next mesh phase.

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
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

See [PLAN.md](PLAN.md) for scope, format notes, reuse from
[GTA2-RE](../GTA2-RE), implementation phases, and acceptance criteria.

GTA2 is a trademark of Take-Two Interactive. This is an unofficial
reverse-engineering and preservation tool.
