//! Build a 3D city mesh from a `MapFile`. Wall cells are grouped into buildings
//! (connected components); each building gets a pseudo-random height (2–6
//! storeys), a facade tint, and a flat roof. Floor is rendered as paved street.
//! The shader (maze.wgsl) draws windows / cobblestone procedurally. See PLAN.md.

use shared::config::CELL_SIZE;
use shared::map::{Cell, MapFile};

use crate::mesh::MeshData;

const STOREY: f32 = 3.0; // meters per floor
const KIND_WALL: f32 = 0.0;
const KIND_FLOOR: f32 = 1.0;
const KIND_ROOF: f32 = 2.0;

const STREET_COLOR: [f32; 3] = [0.30, 0.30, 0.34];

/// Cheap deterministic hash so a building always looks the same across runs.
fn hash2(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    (h & 0xffff) as f32 / 65_535.0
}

/// Label each wall cell with a building id (4-connected components of walls).
/// Returns (labels, count). Floor cells are labelled -1.
fn label_buildings(map: &MapFile) -> (Vec<i32>, usize) {
    let w = map.width;
    let h = map.height;
    let mut labels = vec![-1i32; (w * h) as usize];
    let mut next = 0i32;
    let mut stack = Vec::new();
    let idx = |c: u32, r: u32| (r * w + c) as usize;

    for r in 0..h {
        for c in 0..w {
            if map.cell(c, r) != Cell::Wall || labels[idx(c, r)] != -1 {
                continue;
            }
            let id = next;
            next += 1;
            labels[idx(c, r)] = id;
            stack.push((c, r));
            while let Some((cc, cr)) = stack.pop() {
                let mut visit = |nc: u32, nr: u32, labels: &mut [i32], stack: &mut Vec<(u32, u32)>| {
                    if map.cell(nc, nr) == Cell::Wall && labels[idx(nc, nr)] == -1 {
                        labels[idx(nc, nr)] = id;
                        stack.push((nc, nr));
                    }
                };
                if cc > 0 {
                    visit(cc - 1, cr, &mut labels, &mut stack);
                }
                if cc + 1 < w {
                    visit(cc + 1, cr, &mut labels, &mut stack);
                }
                if cr > 0 {
                    visit(cc, cr - 1, &mut labels, &mut stack);
                }
                if cr + 1 < h {
                    visit(cc, cr + 1, &mut labels, &mut stack);
                }
            }
        }
    }
    (labels, next as usize)
}

pub fn build_maze_mesh(map: &MapFile) -> MeshData {
    let mut m = MeshData::default();
    let cs = CELL_SIZE;

    let (labels, n_buildings) = label_buildings(map);
    let idx = |c: u32, r: u32| (r * map.width + c) as usize;

    // Per-building height + facade color, seeded from the building id.
    let mut height = vec![0.0f32; n_buildings];
    let mut facade = vec![[0.6f32, 0.56, 0.5]; n_buildings];
    for (b, hgt) in height.iter_mut().enumerate() {
        let h0 = hash2(b as u32, 0xABCD);
        let floors = 2 + (h0 % 5); // 2..=6 storeys
        *hgt = floors as f32 * STOREY;
        facade[b] = [
            0.50 + 0.28 * unit(hash2(b as u32, 1)),
            0.46 + 0.24 * unit(hash2(b as u32, 2)),
            0.40 + 0.22 * unit(hash2(b as u32, 3)),
        ];
    }

    for r in 0..map.height {
        for c in 0..map.width {
            if map.cell(c, r) != Cell::Wall {
                continue;
            }
            let b = labels[idx(c, r)] as usize;
            let col = facade[b];
            let h = height[b];
            let x0 = c as f32 * cs;
            let x1 = x0 + cs;
            let z0 = r as f32 * cs;
            let z1 = z0 + cs;

            if c + 1 < map.width && map.cell(c + 1, r).walkable() {
                m.push_quad([[x1, 0.0, z0], [x1, 0.0, z1], [x1, h, z1], [x1, h, z0]], [1.0, 0.0, 0.0], col, KIND_WALL);
            }
            if c > 0 && map.cell(c - 1, r).walkable() {
                m.push_quad([[x0, 0.0, z1], [x0, 0.0, z0], [x0, h, z0], [x0, h, z1]], [-1.0, 0.0, 0.0], col, KIND_WALL);
            }
            if r > 0 && map.cell(c, r - 1).walkable() {
                m.push_quad([[x1, 0.0, z0], [x0, 0.0, z0], [x0, h, z0], [x1, h, z0]], [0.0, 0.0, -1.0], col, KIND_WALL);
            }
            if r + 1 < map.height && map.cell(c, r + 1).walkable() {
                m.push_quad([[x0, 0.0, z1], [x1, 0.0, z1], [x1, h, z1], [x0, h, z1]], [0.0, 0.0, 1.0], col, KIND_WALL);
            }

            // Flat roof at the building height (visible over shorter neighbours).
            let roof = [col[0] * 0.45 + 0.12, col[1] * 0.35 + 0.06, col[2] * 0.30 + 0.05];
            m.push_quad([[x0, h, z0], [x1, h, z0], [x1, h, z1], [x0, h, z1]], [0.0, 1.0, 0.0], roof, KIND_ROOF);
        }
    }

    // Street/ground: one big paved quad under the whole map.
    let fw = map.width as f32 * cs;
    let fh = map.height as f32 * cs;
    m.push_quad(
        [[0.0, 0.0, 0.0], [fw, 0.0, 0.0], [fw, 0.0, fh], [0.0, 0.0, fh]],
        [0.0, 1.0, 0.0],
        STREET_COLOR,
        KIND_FLOOR,
    );

    m
}
