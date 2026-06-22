//! Maze Wars level editor (scaffold, bonus).
//!
//! Milestone 1: opens a window via the shared engine. The full tool — a 2D grid
//! painter (Floor/Wall/Spawn) alongside a live 3D preview rendered with the same
//! engine as the game — lands in a later milestone. See PLAN.md "Level editor".

use engine::{Game, Gfx, InputState};
use shared::map::MapFile;

struct Editor {
    #[allow(dead_code)]
    map: MapFile,
}

impl Game for Editor {
    fn update(&mut self, _dt: f32, _input: &InputState) {
        // TODO: egui paint pane + camera for the 3D preview.
    }

    fn render(&mut self, gfx: &mut Gfx, _fps: f32) {
        // Placeholder dark clear until the editor UI lands.
        let _ = gfx.clear(engine::wgpu::Color {
            r: 0.08,
            g: 0.08,
            b: 0.10,
            a: 1.0,
        });
    }
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let map = MapFile::from_rows(
        "untitled",
        vec![
            "##########".into(),
            "#S.......#".into(),
            "#........#".into(),
            "#........#".into(),
            "#.......S#".into(),
            "##########".into(),
        ],
    )
    .expect("valid starter map");

    engine::run("Maze Wars — Editor", Editor { map })
}
