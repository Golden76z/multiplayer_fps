//! Project-scoped mini game engine: window + wgpu context, the run loop, input,
//! camera, maze mesh building, the 3D scene renderer, and an egui HUD overlay.
//! Both `client` and `editor` build on this. See PLAN.md "engine crate".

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
mod ui;

pub use camera::Camera;
pub use gfx::Gfx;
pub use input::{InputState, Key};
pub use maze::build_maze_mesh;
pub use mesh::{Mesh, MeshData, Vertex};
pub use renderer::SceneRenderer;
pub use ui::Ui;

// Consistent shared versions for downstream crates.
pub use egui;
pub use glam;
pub use wgpu;
pub use winit;

/// Rolling frame-rate tracker (averaged over a half-second window).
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
        dt.min(0.1)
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
    /// The 3D scene to draw this frame, if any (camera + maze mesh).
    fn scene(&mut self, _gfx: &Gfx) -> Option<(&Camera, &Mesh)> {
        None
    }
    /// Draw the egui HUD/overlay for this frame.
    fn hud(&mut self, _ctx: &egui::Context, _fps: f32) {}
}

struct App<G: Game> {
    title: String,
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    scene: Option<SceneRenderer>,
    ui: Option<Ui>,
    fps: FpsCounter,
    input: InputState,
    last_fps_shown: i32,
    game: G,
}

fn clear(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, color: wgpu::Color) {
    let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    });
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title(self.title.clone());
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        if self.game.grab_cursor() {
            if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = window.set_cursor_grab(CursorGrabMode::Confined);
            }
            window.set_cursor_visible(false);
        }
        let gfx = pollster::block_on(Gfx::new(window.clone())).expect("gfx init failed");
        let scene = SceneRenderer::new(&gfx);
        let ui = Ui::new(&gfx, &window);
        window.request_redraw();
        self.window = Some(window);
        self.gfx = Some(gfx);
        self.scene = Some(scene);
        self.ui = Some(ui);
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.input.add_mouse(delta.0 as f32, delta.1 as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(ui), Some(window)) = (self.ui.as_mut(), self.window.as_ref()) {
            ui.on_event(window, &event);
        }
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
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }
}

impl<G: Game> App<G> {
    fn render_frame(&mut self) {
        let dt = self.fps.tick();
        self.game.update(dt, &self.input);
        self.input.end_frame();
        let fps = self.fps.fps;

        let (gfx, window, scene_r, ui) = match (
            self.gfx.as_mut(),
            self.window.as_ref(),
            self.scene.as_mut(),
            self.ui.as_mut(),
        ) {
            (Some(a), Some(b), Some(c), Some(d)) => (a, b, c, d),
            _ => return,
        };

        let frame = match gfx.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                let s = gfx.size;
                gfx.resize(s);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gfx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });

        {
            if let Some((cam, mesh)) = self.game.scene(gfx) {
                scene_r.draw(gfx, &mut encoder, &view, cam, mesh);
            } else {
                clear(&mut encoder, &view, SceneRenderer::SKY);
            }
        }
        ui.render(gfx, &mut encoder, &view, window, |ctx| {
            self.game.hud(ctx, fps)
        });

        gfx.queue.submit(std::iter::once(encoder.finish()));
        frame.present();

        let shown = fps.round() as i32;
        if shown != self.last_fps_shown {
            window.set_title(&format!("{} — {} FPS", self.title, shown));
            self.last_fps_shown = shown;
        }
        window.request_redraw();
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
        scene: None,
        ui: None,
        fps: FpsCounter::default(),
        input: InputState::default(),
        last_fps_shown: -1,
        game,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
