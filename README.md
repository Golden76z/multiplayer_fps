# multiplayer_fps — Maze Wars (3D, Rust)

A 3D, client-server reimagining of *Maze Wars*: first-person movement through a maze
built from a **real location** (Place Saint-Marc, Rouen via OpenStreetMap), UDP
networking, a minimap, an on-screen FPS counter, and 10+ concurrent players.

Full design: see [`PLAN.md`](PLAN.md).

## Workspace

| Crate     | Role                                                                 |
|-----------|----------------------------------------------------------------------|
| `shared`  | UDP protocol, map format, tuning constants, wire codec               |
| `engine`  | wgpu renderer + window/input + run loop (used by `client` & `editor`)|
| `server`  | authoritative UDP game server + tick loop (+ AI, later)              |
| `client`  | the game: networking, HUD, rendering via `engine`                    |
| `editor`  | level editor: 2D paint + live 3D preview (bonus)                     |
| `maptool` | offline OSM → `.maze` level generator                                |

## Requirements

- Rust (stable) via [rustup](https://rustup.rs). Tested target: Windows + Linux.
- A GPU/driver supporting Vulkan, DX12, or Metal (wgpu picks per-OS).

## Build

```sh
cargo build --workspace        # build everything
cargo test -p shared           # run protocol + map round-trip tests
```

## Run

Generate the three levels from OpenStreetMap (needs internet for Overpass/Nominatim):

```sh
cargo run -p maptool -- --level 1     # easy:   ~180 m, 104 cells (~3.5 m/cell)
cargo run -p maptool -- --level 2     # medium: ~280 m, 160 cells (~3.5 m/cell)
cargo run -p maptool -- --level 3     # hard:   ~400 m, 228 cells, more dead ends
```

Levels use a ~5 m grid with supersampled building fill so the real Rouen block/
street structure is preserved (a "faithful city" look).

Useful flags: `--ascii` prints a terminal preview; `--center "lat,lon"` skips
geocoding; `--cache rouen.json` saves the raw Overpass response and `--osm-file
rouen.json` re-generates from it offline (repeatable, no network).

Render top-down PNGs of the generated maps (needs `pip install pillow`):

```sh
python tools/preview_maps.py   # writes preview/level{1,2,3}.png
```

```sh
cargo run -p maptool -- --level 2 --ascii
cargo run -p maptool -- --center 49.4418,1.1041 --osm-file rouen.json --out maps/level2.maze
```

Start the server (binds 0.0.0.0 so same-machine and LAN clients both connect):

```sh
cargo run -p server -- --port 34254 --level 1 --frags 20
```

Start a client (prompts for the server address and a name, then opens the window
and loads `maps/level1.maze` to walk in first person):

```sh
cargo run -p client
Enter IP Address [127.0.0.1:34254]: 198.51.100.10:34254
Enter Name [player]: damien
Starting...
```

If no server is reachable it still opens the map locally so you can explore.

Controls: **W/A/S/D** move, **mouse** look, **Shift** sprint, **Ctrl** crouch,
**Esc** quit. The FPS shows in the window title bar (the in-world egui HUD with the
minimap arrives in milestone 4).

Open the level editor (bonus):

```sh
cargo run -p editor
```

## Status

**Milestone 1 (scaffold) complete:** workspace + `shared` types with passing
round-trip tests; `engine` opens a window and clears the screen; `server` answers the
UDP connect/ping handshake; `client` does the CLI prompt + handshake then opens the
window.

**Milestone 2 (OSM → maze) complete:** `maptool` geocodes Place Saint-Marc, fetches
building footprints via Overpass, rasterizes them into a maze (buildings = walls,
streets = floor), keeps one connected play area, prunes for dead ends, and places
spawns — with three difficulty presets and ASCII preview. Geometry is unit-tested
(`cargo test -p maptool`).

**Milestone 3 (first-person rendering) complete:** the `engine` builds a 3D wall mesh
from a `.maze`, with a first-person camera (WASD + mouselook), walk/sprint/crouch
stances, smooth crouch, and circle-vs-grid collision; rendered through a wgpu pipeline
with a depth buffer and per-vertex shading. FPS is shown in the title bar.

Remaining milestones (egui HUD/minimap, full netcode, combat, lobby, bots, editor)
are tracked in `PLAN.md`.

> Note: the `engine`/`client`/`editor` crates depend on `wgpu 27` / `winit 0.30` /
> `egui 0.33`. If a future point release shifts the surface-setup API, the spots most
> likely to need a one-line tweak are flagged with `// wgpu>=` comments in
> `engine/src/gfx.rs`.

## Attribution

Map data © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors,
licensed under the Open Database License (ODbL). Asset sources/licenses are listed in
[`assets/CREDITS.md`](assets/CREDITS.md).

## License

MIT — see [`LICENSE`](LICENSE).
