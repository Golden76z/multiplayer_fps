//! Project-scoped mini game engine: window + wgpu context, the run loop, input,
//! camera, maze mesh building, and the scene renderer. Both `client` and
//! `editor` build on this. See PLAN.md "engine crate".

use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

mod camera;
mod gfx;
mod input;
mod maze;
mod mesh;
mod renderer;

pub use camera::Camera;
pub use gfx::Gfx;
pub use input::{InputState, Key};
pub use maze::build_maze_mesh;
pub use mesh::{Mesh, MeshData, Vertex};
pub use renderer::SceneRenderer;

// Consistent shared versions for downstream crates.
pub use glam;
pub use wgpu;
pub use winit;

/// Rolling frame-rate tracker (averaged over a one-second window).
pub struct FpsCounter {
    last: Instant,
    frames: u32,
    elapsed: f32,
    pub fps: f32,
}

impl Default for FpsCounter {
    fn default() -> Self {
        FpsCounter {
            last: Instant::now(),
            frames: 0,
            elapsed: 0.0,
            fps: 0.0,
        }
    }
}

impl FpsCounter {
    /// Call once per rendered frame; returns seconds since the previous frame.
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32();
        self.last = now;
        self.frames += 1;
        self.elapsed += dt;
        if self.elapsed >= 0.5 {
            self.fps = self.frames as f32 / self.elapsed;
            self.frames = 0;
            self.elapsed = 0.0;
        }
        dt.min(0.1) // clamp huge dt (e.g. after a stall) so physics stays sane
    }
}

/// Game logic the host (client/editor) plugs into the engine loop.
pub trait Game {
    /// Lock + hide the cursor for mouselook? (client = true, editor = false)
    fn grab_cursor(&self) -> bool {
        false
    }
    /// Advance simulation by `dt` seconds using the current input.
    fn update(&mut self, dt: f32, input: &InputState);
    /// Draw a frame (the game owns presentation, via `SceneRenderer` or `Gfx::clear`).
    fn render(&mut self, gfx: &mut Gfx, fps: f32);
}

struct App<G: Game> {
    title: String,
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    fps: FpsCounter,
    input: InputState,
    last_fps_shown: i32,
    game: G,
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title(self.title.clone());
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );
        if self.game.grab_cursor() {
            // Locked is ideal for FPS look; fall back to Confined where unsupported.
            if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = window.set_cursor_grab(CursorGrabMode::Confined);
            }
            window.set_cursor_visible(false);
        }
        let gfx = pollster::block_on(Gfx::new(window.clone())).expect("gfx init failed");
        window.request_redraw();
        self.window = Some(window);
        self.gfx = Some(gfx);
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.input.add_mouse(delta.0 as f32, delta.1 as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    if code == Key::Escape && pressed {
                        event_loop.exit();
                    }
                    self.input.set_key(code, pressed);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(gfx) = self.gfx.as_mut() {
                    gfx.resize(size);
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(gfx), Some(window)) = (self.gfx.as_mut(), self.window.as_ref()) {
                    let dt = self.fps.tick();
                    self.game.update(dt, &self.input);
                    self.game.render(gfx, self.fps.fps);
                    self.input.end_frame();

                    // Interim on-screen FPS via the title bar (egui HUD in milestone 4).
                    let shown = self.fps.fps.round() as i32;
                    if shown != self.last_fps_shown {
                        window.set_title(&format!("{} — {} FPS", self.title, shown));
                        self.last_fps_shown = shown;
                    }
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Open a window titled `title` and drive `game` until the user closes it.
pub fn run<G: Game + 'static>(title: &str, game: G) -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        title: title.to_string(),
        window: None,
        gfx: None,
        fps: FpsCounter::default(),
        input: InputState::default(),
        last_fps_shown: -1,
        game,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
