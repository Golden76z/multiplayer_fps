//! egui integration: drives an immediate-mode UI overlay rendered after the 3D
//! scene into the same frame. The game supplies the UI via a closure each frame.

use egui_wgpu::{Renderer, ScreenDescriptor};
use egui_winit::State;
use winit::window::Window;

use crate::gfx::Gfx;

pub struct Ui {
    ctx: egui::Context,
    state: State,
    renderer: Renderer,
}

impl Ui {
    pub fn new(gfx: &Gfx, window: &Window) -> Ui {
        let ctx = egui::Context::default();
        let state = State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            None,
            None,
            None,
        );
        let renderer = Renderer::new(
            &gfx.device,
            gfx.config.format,
            egui_wgpu::RendererOptions::default(),
        );
        Ui { ctx, state, renderer }
    }

    /// Feed a window event to egui. Returns true if egui consumed it.
    pub fn on_event(&mut self, window: &Window, event: &winit::event::WindowEvent) -> bool {
        self.state.on_window_event(window, event).consumed
    }

    /// Run the UI closure and render it into `view` (loads over existing content).
    pub fn render(
        &mut self,
        gfx: &Gfx,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        window: &Window,
        run_ui: impl FnMut(&egui::Context),
    ) {
        let raw = self.state.take_egui_input(window);
        let output = self.ctx.run(raw, run_ui);
        self.state
            .handle_platform_output(window, output.platform_output);

        let tris = self
            .ctx
            .tessellate(output.shapes, output.pixels_per_point);

        for (id, delta) in &output.textures_delta.set {
            self.renderer
                .update_texture(&gfx.device, &gfx.queue, *id, delta);
        }

        let screen = ScreenDescriptor {
            size_in_pixels: [gfx.config.width, gfx.config.height],
            pixels_per_point: output.pixels_per_point,
        };
        self.renderer
            .update_buffers(&gfx.device, &gfx.queue, encoder, &tris, &screen);

        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, &tris, &screen);
        }

        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
    }

    pub fn context(&self) -> &egui::Context {
        &self.ctx
    }
}
