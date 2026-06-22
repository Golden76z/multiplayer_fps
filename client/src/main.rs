//! Maze Wars client.
//!
//! Milestone 3: CLI prompt + UDP connect handshake (offline-tolerant), then opens
//! the window and lets you walk a level in first person — mouselook, WASD,
//! walk/sprint/crouch stances, and circle-vs-grid collision. FPS shows in the
//! title bar (the egui HUD with minimap arrives in milestone 4). Multiplayer
//! state sync is milestone 5. See PLAN.md.

use std::io::{self, Write};
use std::net::UdpSocket;
use std::time::Duration;

use engine::glam::Vec3;
use engine::{build_maze_mesh, Camera, Game, Gfx, InputState, Key, Mesh, SceneRenderer};
use shared::config::{self, Stance};
use shared::map::MapFile;
use shared::proto::{ClientMsg, Header, ServerMsg};
use shared::wire;

const MOUSE_SENS: f32 = 0.0022; // radians per pixel

fn prompt(label: &str, default: &str) -> String {
    print!("{label}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    io::stdin().read_line(&mut line).ok();
    let line = line.trim();
    if line.is_empty() {
        default.to_string()
    } else {
        line.to_string()
    }
}

fn connect(server: &str, name: &str) -> anyhow::Result<u16> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect(server)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let header = Header::new(0, 0, 0);
    socket.send(&wire::encode_client(&header, &ClientMsg::Connect { name: name.into() })?)?;
    let mut buf = [0u8; 2048];
    let n = socket.recv(&mut buf)?;
    match wire::decode_server(&buf[..n])?.1 {
        ServerMsg::Accepted { player_id, .. } => Ok(player_id),
        ServerMsg::Rejected { reason } => anyhow::bail!("rejected: {reason}"),
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

fn load_map(path: &str) -> MapFile {
    match std::fs::read_to_string(path).ok().and_then(|s| MapFile::from_ron(&s).ok()) {
        Some(m) => {
            log::info!("loaded map '{}' ({}x{})", m.name, m.width, m.height);
            m
        }
        None => {
            log::warn!("could not load {path}; using a small fallback room");
            MapFile::from_rows(
                "fallback",
                vec![
                    "##########".into(),
                    "#S.......#".into(),
                    "#..####..#".into(),
                    "#..#.....#".into(),
                    "#..#.###.#".into(),
                    "#....#...#".into(),
                    "#.######.#".into(),
                    "#.......S#".into(),
                    "##########".into(),
                ],
            )
            .unwrap()
        }
    }
}

/// True if a circle at world (x, z) with the player radius overlaps any wall.
fn collides(map: &MapFile, x: f32, z: f32) -> bool {
    let r = config::PLAYER_RADIUS;
    let cs = config::CELL_SIZE;
    let c0 = ((x - r) / cs).floor() as i32;
    let c1 = ((x + r) / cs).floor() as i32;
    let r0 = ((z - r) / cs).floor() as i32;
    let r1 = ((z + r) / cs).floor() as i32;
    for cr in r0..=r1 {
        for cc in c0..=c1 {
            let is_wall = cc < 0
                || cr < 0
                || cc as u32 >= map.width
                || cr as u32 >= map.height
                || map.cell(cc as u32, cr as u32) == shared::map::Cell::Wall;
            if !is_wall {
                continue;
            }
            // Closest point on the cell AABB to the circle center.
            let minx = cc as f32 * cs;
            let minz = cr as f32 * cs;
            let nx = x.clamp(minx, minx + cs);
            let nz = z.clamp(minz, minz + cs);
            let (dx, dz) = (x - nx, z - nz);
            if dx * dx + dz * dz < r * r {
                return true;
            }
        }
    }
    false
}

struct ClientGame {
    map: MapFile,
    cam: Camera,
    eye: f32,
    renderer: Option<SceneRenderer>,
    mesh: Option<Mesh>,
    _player_id: Option<u16>,
}

impl ClientGame {
    fn new(map: MapFile, player_id: Option<u16>) -> ClientGame {
        // Spawn at the first spawn cell (or map center), facing into the maze.
        let (sc, sr) = map.spawns().first().copied().unwrap_or((map.width / 2, map.height / 2));
        let (x, z) = config::cell_center(sc, sr);
        let eye = config::EYE_HEIGHT_WALK;
        ClientGame {
            map,
            cam: Camera::new(Vec3::new(x, eye, z), std::f32::consts::FRAC_PI_2),
            eye,
            renderer: None,
            mesh: None,
            _player_id: player_id,
        }
    }
}

impl Game for ClientGame {
    fn grab_cursor(&self) -> bool {
        true
    }

    fn update(&mut self, dt: f32, input: &InputState) {
        // Mouselook.
        self.cam.yaw += input.mouse_dx * MOUSE_SENS;
        self.cam.pitch = (self.cam.pitch - input.mouse_dy * MOUSE_SENS)
            .clamp(-config::PITCH_CLAMP_RAD, config::PITCH_CLAMP_RAD);

        // Stance: sprint (Shift) outranks crouch (Ctrl).
        let stance = if input.pressed(Key::ShiftLeft) {
            Stance::Sprint
        } else if input.pressed(Key::ControlLeft) {
            Stance::Crouch
        } else {
            Stance::Walk
        };

        // Movement direction from WASD in the horizontal plane.
        let mut dir = Vec3::ZERO;
        if input.pressed(Key::KeyW) {
            dir += self.cam.forward_flat();
        }
        if input.pressed(Key::KeyS) {
            dir -= self.cam.forward_flat();
        }
        if input.pressed(Key::KeyD) {
            dir += self.cam.right_flat();
        }
        if input.pressed(Key::KeyA) {
            dir -= self.cam.right_flat();
        }
        if dir.length_squared() > 0.0 {
            let step = dir.normalize() * stance.speed() * dt;
            // Per-axis so the player slides along walls.
            let nx = self.cam.pos.x + step.x;
            if !collides(&self.map, nx, self.cam.pos.z) {
                self.cam.pos.x = nx;
            }
            let nz = self.cam.pos.z + step.z;
            if !collides(&self.map, self.cam.pos.x, nz) {
                self.cam.pos.z = nz;
            }
        }

        // Smooth crouch/stand eye-height transition.
        let target = stance.eye_height();
        self.eye += (target - self.eye) * (dt * 10.0).min(1.0);
        self.cam.pos.y = self.eye;
    }

    fn render(&mut self, gfx: &mut Gfx, _fps: f32) {
        if self.renderer.is_none() {
            let data = build_maze_mesh(&self.map);
            self.mesh = Some(Mesh::upload(&gfx.device, &data));
            self.renderer = Some(SceneRenderer::new(gfx));
        }
        let renderer = self.renderer.as_mut().unwrap();
        let mesh = self.mesh.as_ref().unwrap();
        match renderer.render(gfx, &self.cam, mesh) {
            Ok(()) => {}
            Err(engine::wgpu::SurfaceError::Lost | engine::wgpu::SurfaceError::Outdated) => {
                let size = gfx.size;
                gfx.resize(size);
            }
            Err(e) => log::warn!("render error: {e:?}"),
        }
    }
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let default_server = format!("127.0.0.1:{}", config::DEFAULT_PORT);
    let server = prompt(&format!("Enter IP Address [{default_server}]: "), &default_server);
    let name = prompt("Enter Name [player]: ", "player");
    let level = prompt("Level (1=tight square, 2=quarter, 3=full core) [1]: ", "1");
    let level = level.parse::<u8>().unwrap_or(1).clamp(1, 3);
    let map_path = format!("maps/level{level}.maze");
    println!("Starting...");

    let player_id = match connect(&server, &name) {
        Ok(id) => {
            println!("connected to {server} as '{name}' (player {id})");
            Some(id)
        }
        Err(e) => {
            log::warn!("offline ({e}) — walking the map locally");
            None
        }
    };

    let map = load_map(&map_path);
    engine::run("Maze Wars", ClientGame::new(map, player_id))
}
