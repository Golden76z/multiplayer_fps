//! Vertex format + CPU mesh data + uploaded GPU mesh.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    /// Surface kind for the shader: 0 = wall facade, 1 = street/floor, 2 = roof.
    pub kind: f32,
    /// Per-building random seed in 0..1 (varies windows/tiles per building).
    pub seed: f32,
}

impl Vertex {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 36,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 40,
                shader_location: 4,
                format: wgpu::VertexFormat::Float32,
            },
        ],
    };
}

/// CPU-side mesh: collected before upload.
#[derive(Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Push a quad (two triangles) from 4 corners with a shared normal, color,
    /// and surface kind. Back-face culling is off, so winding is not critical.
    pub fn push_quad(
        &mut self,
        corners: [[f32; 3]; 4],
        normal: [f32; 3],
        color: [f32; 3],
        kind: f32,
        seed: f32,
    ) {
        let base = self.vertices.len() as u32;
        for &p in &corners {
            self.vertices.push(Vertex {
                pos: p,
                normal,
                color,
                kind,
                seed,
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Push a single triangle (e.g. a gable end).
    pub fn push_tri(
        &mut self,
        corners: [[f32; 3]; 3],
        normal: [f32; 3],
        color: [f32; 3],
        kind: f32,
        seed: f32,
    ) {
        let base = self.vertices.len() as u32;
        for &p in &corners {
            self.vertices.push(Vertex {
                pos: p,
                normal,
                color,
                kind,
                seed,
            });
        }
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
}

/// Uploaded GPU mesh.
pub struct Mesh {
    pub vertex_buf: wgpu::Buffer,
    pub index_buf: wgpu::Buffer,
    pub index_count: u32,
}

impl Mesh {
    pub fn upload(device: &wgpu::Device, data: &MeshData) -> Mesh {
        let vertex_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh-vertices"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh-indices"),
            contents: bytemuck::cast_slice(&data.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Mesh {
            vertex_buf,
            index_buf,
            index_count: data.indices.len() as u32,
        }
    }
}
