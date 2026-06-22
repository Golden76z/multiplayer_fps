//! Maze Wars level editor (scaffold, bonus).
//!
//! Opens a window via the shared engine. The full tool — a 2D grid painter
//! (Floor/Wall/Spawn) alongside a live 3D preview rendered with the same engine
//! as the game — lands in a later milestone. See PLAN.md "Level editor".

use engine::{egui, Game, InputState};
use shared::map::MapFile;

struct Editor {
    #[allow(dead_code)]
    map: MapFile,
}

impl Game for Editor {
    fn update(&mut self, _dt: f32, _input: &InputState) {}

    fn hud(&mut self, ctx: &egui::Context, _fps: f32) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Maze Wars — Editor");
            ui.label("2D paint + live 3D preview coming soon.");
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
