# Multiplayer FPS — Maze Wars (Rust, 3D)

A 3D, client-server reimagining of *Maze Wars*. First-person movement through a maze
derived from a **real location** (OpenStreetMap), UDP networking, a minimap showing the
whole world, an on-screen FPS counter, and 10+ concurrent players at >50 FPS.

## Decisions (locked)

| Topic        | Choice                                                            |
|--------------|-------------------------------------------------------------------|
| Renderer     | **wgpu** (hand-written 3D) + **egui** for all 2D UI/HUD            |
| Map source   | **OpenStreetMap** building footprints → maze grid                 |
| Location     | **Rouen old town**, centered on **Place Saint-Marc**              |
| Levels       | One place, 3 zoom levels (L1 square+blocks → L3 full core)         |
| Movement     | **Free FPS** (WASD + mouselook, circle-vs-grid collision)          |
| Stances      | **Crouch / Walk / Sprint** (2.5 / 5 / 8 m/s), server-validated      |
| Weapons      | **Blaster** (hitscan) + **Rocket** (projectile, splash); swappable  |
| Damage       | **Health = 100 HP**; per-weapon damage; respawn at full             |
| Match format | **First to N frags** (default 20), then win screen → re-vote        |
| Level use    | **Clients vote** the level (L1/L2/L3) in a pre-match lobby          |
| Visibility   | **Standard FPS** — render players in frustum, depth/wall-occluded   |
| Minimap      | Shows **only players currently visible** to you (+ self & heading)  |
| Transport    | **UDP**, authoritative server, 60 Hz tick / 20 Hz snapshots        |
| Bonuses      | GUI launcher + host history, level editor, AI players             |

## Scope: requirements vs. extras

This design exceeds the assignment. To protect the grade, build the **MVP (required)**
features first and treat everything else as layered extras that can be cut without
breaking core delivery.

### Requirements traceability (assignment → where it's met)

| Assignment requirement                                  | Met by                                   |
|---------------------------------------------------------|------------------------------------------|
| Minimap: own position + whole game world                | HUD → Minimap (self + heading + full maze)|
| Graphics like the original (walls + other players)      | wgpu wall mesh + eyeball billboards       |
| Frame rate shown on screen                              | HUD → FPS counter                         |
| Client-server architecture                              | `server` + `client` over UDP             |
| One client + server on same machine; others remote     | Networking → same-machine + LAN binding   |
| UDP protocol                                            | `shared/proto.rs`, seq/ack layer          |
| ≥3 levels, increasing difficulty (more dead ends)       | `maptool` 3 zoom levels + `--prune`       |
| Server accepts ≥10 connections                          | Max players 16; load test (milestone 8)   |
| Client prompts for server IP and username               | Launcher + CLI fallback                   |
| >50 FPS                                                 | wgpu perf; measured uncapped (vsync off)  |

### MVP cut-line (do first, in order)

1. shared protocol + map format + engine window.
2. maptool → 3 levels.
3. single-player walk + collision + **FPS counter**.
4. **minimap** + crosshair.
5. UDP join + movement sync (same-machine + LAN), **10-client** check.
6. basic hitscan kill + respawn + score (single weapon, instant-kill is fine for MVP).
7. CLI IP/name prompt.

**Everything below the line is a bonus/extra** — add only after the MVP is solid:
crouch/sprint stances, the second weapon + projectiles + health model, animations/audio,
the engine/editor split with 3D preview, the voting lobby + first-to-N match flow, host
history GUI, and AI bots. If health/weapons get cut, fall back to MVP instant-kill so the
required gameplay still stands.

### Risk register

| Risk                                          | Mitigation                                  |
|-----------------------------------------------|---------------------------------------------|
| wgpu + winit 0.30 boilerplate eats time       | Lean on Learn-Wgpu pattern; thin engine first |
| Netcode (loss, hit-reg, rockets) is hard      | Server-authoritative; sim harness early     |
| OSM rasterization yields messy mazes          | Editor cleanup pass; validate before ship   |
| Scope creep delays required features          | MVP cut-line above; bonuses strictly after  |
| <50 FPS under full load                       | Measure uncapped early; cull/batch if needed |

## Functional specification

### Game state machine (client)

```
Launcher ──connect──> Lobby ──match start──> Playing ──frag limit──> MatchOver
   ^                    │  ^                     │  ▲ (respawn)          │
   │                    │  └────── re-vote ──────┼──┘                   │
   └──────── back / disconnect / connection lost ┴──────────────────────┘
```

- **Launcher** — enter/select server, enter name (see Launcher below).
- **Lobby** — connected players listed; everyone votes a level (L1/L2/L3). When all
  ready (or after a countdown / host start), the server loads the winning level and
  transitions everyone to Playing. Late joiners enter the current match in progress.
- **Playing** — free-roam FPS deathmatch (below).
- **MatchOver** — first player to reach **N frags** ends the match; a win screen shows
  final standings, then everyone returns to Lobby to re-vote the next level.

### Controls (client, configurable)

| Action            | Default            |
|-------------------|--------------------|
| Move              | `W`/`A`/`S`/`D`    |
| Sprint (hold)     | `Left Shift`       |
| Crouch (hold)     | `Left Ctrl`        |
| Look              | Mouse (pointer-locked) |
| Shoot             | Left mouse button  |
| Switch weapon     | `1` blaster / `2` rocket / `Q` last / mouse wheel |
| Scoreboard (hold) | `Tab`              |
| Release mouse     | `Esc` (also opens pause/quit) |

### Movement & collision

Free first-person, three stances driven by the button bits: **crouch 2.5 m/s** (hold
Ctrl), **walk 5 m/s**, **sprint 8 m/s** (hold Shift; sprint outranks crouch if both held).
Crouching lowers the **eye height (1.6 → 1.0 m)** and shrinks the vertical hitbox, so a
crouched player is harder to see and to hit over low geometry. Movement is along the
camera-yaw basis; per-frame displacement resolved against the grid by circle-vs-cell
(radius 0.3 m), pushing out per-axis so the player slides along walls and can't clip
through corners. No gravity/jump (flat maze). Stances are unlimited (no stamina). Local
player is **client-predicted** and reconciled to the server position; the server validates
the speed cap per stance so clients can't fake movement.

### Movement animation

All procedural (no skeletal rigs needed), driven by each player's speed:

- **View bob (own camera):** sinusoidal vertical + slight horizontal sway whose frequency
  and amplitude scale with speed (faster, snappier bob while sprinting). Damps to zero when
  still.
- **Sprint feel:** smooth **FOV kick (+8°)** easing in/out on sprint start/stop.
- **Crouch:** camera eases down/up between eye heights; bob amplitude reduced while crouched.
- **View-model bob:** the held weapon model in the lower view bobs with the same cadence;
  recoil nudge + **muzzle flash** on each shot, and a quick **raise/lower swap animation**
  when changing weapons. Blaster and rocket launcher have distinct view-models.
- **Rocket projectile:** rendered as a moving mesh with a trail; **explosion VFX** on the
  `Explosion` event.
- **Remote players:** the eyeball billboard **bobs vertically in step with its speed** (so
  you can read motion at a glance), plus smooth position/heading interpolation between
  snapshots. A brief **squash/recoil** when it fires and a **fall/fade** death animation.
- **Footstep cadence** (optional audio hook) tied to the bob phase.

Speed for remote animation is derived from successive snapshot positions; sprint state can
also ride along in a spare `PlayerState` flag if we want exact bob matching.

### Weapons (two, swappable)

Unlimited ammo; each weapon has its own cooldown. Swap is instant-ish (short raise anim);
server is authoritative on the held weapon. All damage/hit resolution is **server-side**.

| Weapon  | Type      | Cooldown | Damage                         | Notes                          |
|---------|-----------|----------|--------------------------------|--------------------------------|
| Blaster | Hitscan   | 0.25 s   | 34 (≈3 shots to kill)          | ray from eye; walls block      |
| Rocket  | Projectile| 0.9 s    | 100 direct / 60→0 splash (≤3 m)| travels 25 m/s; explodes on hit/wall |

- **Blaster:** ray from eye along forward. First thing hit decides it — a **wall** blocks
  (no wallbang); a **player** takes 34 damage. Server emits `Fired` then `Hit{…,dmg}`.
- **Rocket:** server spawns a `ProjectileState` traveling at 25 m/s; each tick it's stepped
  and tested against walls/players. On contact it detonates: 100 direct damage to a struck
  player, plus splash (60 falling to 0 over a 3 m radius, ignoring targets behind walls).
  Server emits `Fired`, then `Explosion{pos}` + any `Hit`s. Projectiles ride in `Snapshot`
  so clients can render the rocket + trail.

### Health & damage

- Players have **100 HP**; damage accumulates. `hp` rides in `PlayerState` (HUD health bar).
- **Self-damage:** own rocket splash *does* hurt you (encourages spacing); blaster can't
  hit self. Free-for-all, so every other player is a valid target (no friendly fire concept).
- **On kill (hp ≤ 0):** killer `frags += 1`; victim enters Dead state. Server emits reliable
  `Death{victim, killer}` → kill feed ("X fragged Y"), victim sees a death overlay. Frag is
  credited to whoever dealt the **last damage** (so rocket splash finishers count).
- **Respawn:** after **2.0 s** at a random free spawn (preferably not in a living player's
  view), **full 100 HP**, default weapon (blaster); server emits `Respawn{id, pos}`.
- **Win:** first to **N frags (default 20, server `--frags`)** triggers MatchOver.

### Visibility model (standard FPS)

A remote player is drawn when (a) inside the camera frustum and (b) not occluded — the
depth buffer handles wall occlusion naturally for the eyeball billboards. No special
line-of-sight raycast needed for rendering. The **minimap mirrors this**: a remote
player's dot appears only while that player is currently being rendered (visible this
frame); otherwise they're hidden from the minimap. Your own position + heading cone and
the full maze are always shown.

### HUD elements (egui overlay)

- **Minimap** (top-right): whole maze to scale, own cell + facing cone, visible-enemy dots.
- **FPS counter** (top-left): rolling 60-frame average; must read >50.
- **Crosshair** (center; can differ per weapon).
- **Health bar** (bottom-left) showing current HP.
- **Weapon indicator** (bottom-right): current weapon + the two slots (1 blaster / 2 rocket).
- **Frag/score readout** + **kill feed** (recent "X fragged Y" lines, fading).
- **Scoreboard** (hold `Tab`): all players, names, frags, sorted; also shown on MatchOver.
- **Death overlay**: dimmed screen + respawn countdown while Dead.

### Networking behaviors (player-facing)

- **Join anytime:** connecting mid-match drops you straight into Playing with 0 frags.
- **Name handling:** duplicate names get a numeric suffix; empty name rejected.
- **Leave:** quitting/`Disconnect` (or 5 s timeout) emits reliable `Left{id}`; the
  player vanishes for everyone.
- **Connection lost:** client detects no snapshots for 5 s → returns to Launcher with an
  error banner; reconnect is one click (host history).
- **Capacity:** server full (16) → `Rejected{reason}` shown in launcher.
- **Map mismatch:** if a client lacks the level file the server names, it's rejected with
  a clear message (levels ship with the build).

### Launcher functionality (bonus)

egui screen with: server `IP:port` field, `name` field, **saved-host list** (alias →
address, click to fill), and Add/Edit/Remove for aliases. Validates address format before
connecting; shows connection errors inline. Persists to `hosts.ron` (see below). A plain
CLI path (`Enter IP Address:` / `Enter Name:`) is also supported per the spec.

### Level editor functionality (bonus)

A standalone `editor` binary built on the **`engine`** crate, so it renders the maze with
the exact same code as the game. Two-pane egui layout:

- **2D paint pane:** grid canvas + tool palette — paint **Floor / Wall / Spawn**,
  left-drag to paint, right-drag to erase to Floor. Set grid width/height (resize
  preserves content). **Load** an existing or OSM-generated `.maze`, **Save** to `maps/`.
- **Live 3D preview pane:** the engine renders the maze in real time as you edit; a
  fly/walk camera lets you inspect corridors and spawns from inside, exactly as players
  will see them.

Validation on save: at least one `Spawn`, and the floor area is fully enclosed by walls
(no open border). Live cell count + dimensions shown. Edits to the grid rebuild the
preview mesh immediately.

### AI player functionality (bonus)

Server `--bots N` spawns N bots with distinct names (e.g. `Bot-1…`). Each runs a grid
state machine — **Wander** (A* to a random free cell, repath on arrival) → **Chase**
(a real/other player within range and line of sight) → **Shoot** (target within aim
tolerance, respecting weapon cooldowns; prefers rocket at range, blaster up close). Bots
have 100 HP, take damage, respawn, and score exactly like humans and are indistinguishable
to clients (sent as normal `PlayerState`). Optional `--bot-skill` tunes reaction time /
aim error.

## Pinned dependencies

These three are version-locked together (verified compatible, June 2026):

```toml
wgpu       = "27.0"     # GPU rendering
winit      = "0.30"     # window + input (ApplicationHandler trait)
egui       = "0.33"
egui-wgpu  = "0.33"     # egui ↔ wgpu render pass
egui-winit = "0.33"     # egui ↔ winit input
```

winit 0.30 note: implement `ApplicationHandler`; create the `wgpu::Surface` inside
`resumed()` using `pollster::block_on(...)` (resumed is sync, surface creation is async).

Supporting crates (pin exact versions in `Cargo.lock`):

```toml
glam     = "0.30"     # vec/mat math (use Vec3, Mat4, Quat)
bytemuck = "1"        # POD vertex structs for wgpu buffers
serde    = { version = "1", features = ["derive"] }
bincode  = "2"        # compact binary wire format (UDP payloads)
ron      = "0.8"      # human-editable map + config files
pollster = "0.4"      # block_on for surface creation
log      = "0.4"
env_logger = "0.11"
anyhow   = "1"        # error handling
fastrand = "2"        # AI / spawn randomness
directories = "6"     # cross-platform config dir (host history)
reqwest  = { version = "0.12", features = ["blocking"] }  # maptool only
```

## Workspace layout

```
multiplayer_fps/
├── Cargo.toml            # [workspace] members = shared, engine, server, client, editor, maptool
├── shared/               # protocol, map format, math constants, (de)serialization
├── engine/               # reusable: wgpu renderer, window/input, camera, world/entities,
│                         #   mesh+asset loading, maze mesh builder, animation
├── server/               # authoritative sim, UDP socket, tick loop, AI (uses shared)
├── client/               # game: net + HUD + game states; renders via engine
├── editor/               # level editor: egui paint + live 3D preview (renders via engine)
├── maptool/              # offline OSM → .maze converter (binary)
├── maps/                 # level1.maze, level2.maze, level3.maze (RON)
└── assets/               # textures, eyeball sprite, weapon/rocket models, sounds + CREDITS.md
```

The **`engine`** crate is the in-house mini game engine. Both `client` and `editor`
depend on it so the maze renders identically whether you're playing or building. It's
deliberately project-scoped (not a general engine): renderer, input, camera, a simple
entity/world model, asset/mesh loading, the grid→wall mesh builder, and the procedural
animation helpers.

## Coordinate system & world scale

- Right-handed, **Y up**. Distances in meters.
- Cell size = **4.0 m** square; wall height = **3.0 m**.
- Grid coords: column `x` (→ world +X), row `z` (→ world +Z). Cell `(c, r)` center =
  world `(c*4 + 2, _, r*4 + 2)`.
- Eye height **1.6 m**; player collision = circle radius **0.3 m** (Y ignored — flat maze).

## Map format (`*.maze`, RON)

Rows stored as strings for human/editor readability: `#` = wall, `.` = floor, `S` = spawn.

```rust
// shared/src/map.rs
#[derive(Serialize, Deserialize, Clone)]
pub struct MapFile {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rows: Vec<String>,   // len == height, each len == width
}
#[derive(Copy, Clone, PartialEq)]
pub enum Cell { Floor, Wall, Spawn }

impl MapFile {
    pub fn cell(&self, c: u32, r: u32) -> Cell { /* parse rows[r][c] */ }
    pub fn spawns(&self) -> Vec<(u32, u32)> { /* all 'S' cells */ }
}
```

Loaded once at startup on both client (for the wall mesh + minimap) and server (for
collision + AI pathfinding). The map name is sent in `Accepted`; the client loads the
matching local file.

## Protocol (`shared/src/proto.rs`)

Every UDP datagram = 12-byte header + bincode-encoded message. Payloads kept **< 1200 B**
(under typical MTU); snapshots cap players-per-packet and split if needed.

```rust
pub const PROTOCOL_ID: u32 = 0x4D415A45; // "MAZE"

#[derive(Serialize, Deserialize)]
pub struct Header {
    pub protocol_id: u32,
    pub seq: u16,        // this packet's sequence
    pub ack: u16,        // latest seq received from peer
    pub ack_bits: u32,   // bitfield of 32 prior acks
}

#[derive(Serialize, Deserialize)]
pub enum ClientMsg {
    Connect { name: String },
    VoteLevel { level: u8 },          // lobby: 1|2|3
    Input   { input_seq: u32, buttons: u8, weapon: u8, yaw: f32, pitch: f32, dt: f32 },
    Disconnect,
    Ping    { t_ms: u32 },
}

// buttons bitflags: FWD=1 BACK=2 LEFT=4 RIGHT=8 SHOOT=16 SPRINT=32 CROUCH=64
// weapon: 0 = blaster, 1 = rocket (current selection; server is authoritative)

#[derive(Serialize, Deserialize)]
pub enum Phase { Lobby, Playing, MatchOver }

#[derive(Serialize, Deserialize)]
pub enum ServerMsg {
    Accepted { player_id: u16, tick_rate: u8, frag_limit: u16 },
    Rejected { reason: String },
    Lobby    { players: Vec<(u16, String)>, votes: [u8; 3] },  // vote tallies L1..L3
    MatchStart { map: String },                       // winning level; load file
    Snapshot { tick: u32, phase: Phase, players: Vec<PlayerState>,
               projectiles: Vec<ProjectileState> },                  // unreliable 20 Hz
    MatchOver { standings: Vec<PlayerState> },         // reliable
    Event    { event_seq: u16, kind: EventKind },      // reliable (ack/resend)
    Pong     { t_ms: u32 },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PlayerState {
    pub id: u16, pub pos: [f32; 3], pub yaw: f32, pub pitch: f32,
    pub hp: u8,        // 0..=100
    pub weapon: u8,    // currently held (for view-model / animation)
    pub stance: u8,    // 0 crouch, 1 walk, 2 sprint (drives eye height + bob)
    pub frags: u16, pub alive: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ProjectileState {   // rockets only for now
    pub id: u32, pub pos: [f32; 3], pub vel: [f32; 3], pub owner: u16,
}

#[derive(Serialize, Deserialize)]
pub enum EventKind {
    Joined    { id: u16, name: String },
    Left      { id: u16 },
    Fired     { shooter: u16, weapon: u8 },           // muzzle flash / sfx cue
    Hit       { shooter: u16, victim: u16, dmg: u8 }, // damage applied
    Explosion { pos: [f32; 3] },                      // rocket detonation (VFX + splash)
    Death     { victim: u16, killer: u16 },
    Respawn   { id: u16, pos: [f32; 3] },
}
```

**Reliability:** `Snapshot`/`Input` are fire-and-forget. `Event` carries `event_seq`;
sender resends unacked events each tick until the peer's `ack`/`ack_bits` confirm receipt
(receiver dedupes by seq).

## Tuning constants (`shared/src/config.rs`)

| Constant            | Value      | Notes                                  |
|---------------------|------------|----------------------------------------|
| Server tick rate    | 60 Hz      | fixed-step simulation                  |
| Snapshot rate       | 20 Hz      | per-client state broadcast             |
| Client input rate   | 60 Hz      | one `Input` per frame, capped          |
| Crouch speed        | 2.5 m/s    | hold Ctrl; eye height 1.0 m            |
| Walk speed          | 5.0 m/s    | eye height 1.6 m                       |
| Sprint speed        | 8.0 m/s    | hold Shift; +8° FOV kick               |
| Mouse sensitivity   | configurable | yaw/pitch radians per pixel          |
| Pitch clamp         | ±85°       |                                        |
| Player health       | 100 HP     | respawn at full                        |
| Blaster             | 34 dmg / 0.25 s | hitscan, walls block              |
| Rocket              | 100 direct / 60→0 splash (3 m) / 0.9 s | 25 m/s projectile |
| Frag limit (win)    | 20         | server `--frags`; ends match           |
| Respawn delay       | 2.0 s      | respawn at random free spawn, full HP  |
| Client timeout      | 5.0 s      | no packet → server drops player        |
| Max players         | 16         | requirement minimum is 10              |
| Camera FOV / near / far | 75° / 0.1 / 200 |                                |

## Networking model

- **Server:** single `UdpSocket`, non-blocking; `HashMap<SocketAddr, PlayerConn>`. Fixed
  60 Hz loop: drain inbound → apply inputs → step sim (movement+collision per stance, AI,
  blaster hitscan, advance + collide rockets, apply damage/splash, deaths, respawns) →
  every 3rd tick broadcast `Snapshot` (players + projectiles) → resend unacked `Event`s.
- **Client:** sends `Input` per frame; receives snapshots and **interpolates** remote
  players (~100 ms buffer); applies events to local state. Local player is client-predicted
  from own input, reconciled to server pos.

### Hardening & operational details

- **Binding:** server binds `0.0.0.0:<port>` (default 34254) so same-machine and LAN
  clients both reach it; client resolves `IP:port` exactly as typed. IPv4 first; IPv6 optional.
- **Clock sync for interpolation:** `Ping{t_ms}` / `Pong{t_ms}` measure RTT; the client
  estimates server time and renders remote players ~100 ms (≈2 snapshots) in the past so
  jitter/reorder smooth out. **Out-of-order snapshots are dropped** (keep only the newest
  `tick`); events are ordered by `event_seq`.
- **Bandwidth budget:** `PlayerState` ≈ 30 B; 16 players ≈ 0.5 KB + header, well under the
  1200 B cap and ~10 KB/s per client at 20 Hz. If a snapshot ever exceeds the cap, split by
  player range. (Delta compression/interest management noted as future, not needed at 16.)
- **Abuse/DoS protection:** validate `protocol_id` and drop foreign packets; rate-limit
  `Connect` per source address; cap inputs to one applied per tick; ignore inputs from
  unauthenticated addresses. All damage/movement is server-authoritative (clients can't
  assert hits, position, or speed).
- **Lifecycle:** unknown address + non-Connect → ignored; 5 s silence → drop + `Left`;
  graceful `Disconnect` frees the slot immediately.

## Testing & verification

- **Unit tests** (`cargo test`, in-crate): maze parse/round-trip, circle-vs-grid collision
  (corner/slide cases), hitscan ray vs walls/players, splash falloff, `bincode` round-trip
  of every message, seq/ack window logic.
- **Netcode simulation harness:** a transport shim that injects **packet loss, latency,
  jitter, reordering, duplication** between client and server; assert state converges and
  reliable events always arrive. Runs headless in CI.
- **Headless server + scripted bots** for a **10+ client load test** (milestone 8): verify
  stability, bandwidth, and no desync.
- **Per-milestone verification** (acceptance criteria already listed) — e.g. FPS overlay
  reads >50 measured **uncapped**, minimap shows whole world, 10 clients connect.
- **Manual matrix:** same-machine (server + client), LAN (second machine), Windows + Linux.

## Assets, audio & settings

- **`assets/` folder:** wall + floor textures, the eyeball sprite sheet, blaster/rocket
  view-models + rocket mesh, explosion/muzzle sprites, sounds. Keep formats simple
  (PNG textures, glTF/OBJ or hand-built meshes). Prefer CC0/self-made assets; record
  sources + licenses in `assets/CREDITS.md`.
- **Audio:** lightweight system (e.g. `kira` or `rodio`) for shot, explosion, footstep
  (tied to bob cadence), hit/death, and a low-priority ambience. Events (`Fired`,
  `Explosion`, `Hit`, `Death`) drive positional cues. Audio is a bonus — cuttable.
- **Settings (`config.ron`):** resolution/fullscreen, **vsync toggle**, mouse sensitivity,
  invert-Y, master/SFX volume, keybinds. Note: **vsync caps FPS**, so the >50 FPS
  requirement is demonstrated with **vsync off** (uncapped) while the counter is visible.
- **Cross-platform:** target **Windows and Linux**; wgpu picks the backend per-OS
  (DX12/Vulkan/Metal). Test pointer-lock + raw mouse input on both.
- **OpenStreetMap attribution:** data is © OpenStreetMap contributors (ODbL); include the
  attribution in the README and an in-game credits/about line.

## Rendering (wgpu)

- Vertex: `{ pos: [f32;3], normal: [f32;3], uv: [f32;2] }` (bytemuck POD).
- **Wall mesh** built once per level from the grid (only faces between floor↔wall emitted).
  Floor + ceiling = two large quads. Static vertex/index buffers.
- **Players** = classic Maze Wars **floating eyeball**: textured quad, cylindrical billboard
  (faces camera around Y). One instanced draw.
- Depth buffer `Depth32Float`. WGSL shaders: simple Lambert + ambient term.
- Render order each frame: (1) 3D opaque pass with depth, (2) egui pass (HUD overlay).

## HUD (egui)

- **Minimap** (top-right): whole grid scaled to fit, own cell highlighted with a facing
  cone, other players as dots. Satisfies "see own position and whole world."
- **FPS counter** (top-left): rolling average over last 60 frames; build verifies >50.
- **Crosshair** center; small scoreboard (name → frags) toggdriggable.

## OSM → maze pipeline (`maptool`)

CLI: `maptool --place "Place Saint-Marc, Rouen" --radius <m> --cells <n> --prune <0..1> --out maps/levelN.maze`
(center resolved by geocoding the place name, or pass `--center lat,lon`).

1. Build bbox from center + radius; Overpass query: `way["building"](bbox); (._;>;); out;`.
2. Project node lat/lon → local meters (equirectangular around center).
3. Rasterize building polygons (scanline fill) into the `cells × cells` grid → `Wall`;
   everything else → `Floor`.
4. Place `Spawn`s in open cells (e.g. the Place Saint-Marc square itself).
5. **Difficulty via `--prune`:** seal off a fraction of corridor links to add dead ends.
   L1 radius small + low prune (easy), L3 large + high prune (hard).
6. Write `.maze` RON. Levels are committed to `maps/` — **no network at game runtime.**

## Launcher + host history (bonus)

egui startup screen: `IP:port` field, `name` field, and a saved-host list (alias → addr).
Stored via `directories` at the platform config dir, e.g.
`~/.config/maze_wars/hosts.ron` / `%APPDATA%\maze_wars\hosts.ron`:

```rust
struct HostEntry { alias: String, addr: String, last_used: u64 }  // Vec<HostEntry>
```

CLI fallback also works (`Enter IP Address:` / `Enter Name:`) per the spec.

## Level editor (bonus)

Launched via `client --editor`. egui grid canvas: paint `Floor`/`Wall`/`Spawn`, set
dimensions, load an existing/OSM-generated `.maze`, save back out. Shares `MapFile`.

## AI players (bonus)

Server flag `--bots N`. Per-bot state machine on the grid: **Wander** (A* to a random free
cell) → **Chase** (enemy within range + line of sight) → **Shoot** (aligned within
tolerance). Path recomputed periodically; bots are indistinguishable from real players to
clients.

## Milestones & acceptance criteria

1. **Scaffold + `shared` + `engine` skeleton** — workspace builds (shared, engine, server,
   client, editor, maptool); `MapFile`, proto types, constants compile; round-trip serde
   test passes; engine opens a window and clears the screen.
2. **`maptool` + 3 levels** — `maps/level{1,2,3}.maze` generated from Place Saint-Marc;
   render as ASCII to eyeball correctness; spawns exist; difficulty increases.
3. **Engine + single-player** — `engine` crate renders a level; walk/sprint first-person
   with view bob + sprint FOV kick, collision works, FPS counter on screen reads >50.
4. **egui HUD** — minimap shows whole world + own facing; crosshair present.
5. **UDP multiplayer** — 2+ clients on one server see each other move (LAN + same-machine).
6. **Combat + weapons + anim** — blaster hitscan + server-simulated rockets with splash,
   100 HP damage model, weapon swap, muzzle flash/recoil/explosion VFX, remote eyeball
   bob/crouch/death animation; frags credited, respawn at full HP after 2 s; reliable events.
7. **Lobby + match flow** — players vote a level, match starts on the winner, first to
   frag limit triggers MatchOver + standings, then re-vote.
8. **Scale + reliability** — 10 simulated clients stable; dropped/duplicated packets handled.
9. **Launcher + host history** — connect from GUI; aliases persist across runs.
10. **AI players** — `--bots` fill a server; bots navigate and frag.
11. **Editor** — paint a `.maze` with live 3D preview (via `engine`), save it, then play it.
12. **Perf + docs** — confirmed >50 FPS with full player count; README with build/run steps.

## Open items

- egui confirmed for UI? (recommended)
- Exact `--radius`/`--cells`/`--prune` values per level — tune after first OSM import.
