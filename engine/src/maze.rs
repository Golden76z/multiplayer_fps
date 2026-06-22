//! Build a 3D city mesh from a `MapFile`. Wall cells are grouped into buildings
//! (connected components); each building gets a pseudo-random height (2–6
//! storeys), a facade tint, a continuous pitched (gable) roof, balconies, and a
//! flat roof. Floor is rendered as paved street. The shader (maze.wgsl) draws
//! windows / cobblestone procedurally. See PLAN.md.

use shared::config::CELL_SIZE;
use shared::map::{Cell, MapFile};

use crate::mesh::MeshData;

const STOREY: f32 = 3.0; // meters per floor
const ROOF_PITCH: f32 = 1.6; // height of the gable ridge above the eaves
const KIND_WALL: f32 = 0.0;
const KIND_FLOOR: f32 = 1.0;
const KIND_ROOF: f32 = 2.0;
const KIND_SOLID: f32 = 3.0; // flat-shaded props (balconies, later trunks)

const STREET_COLOR: [f32; 3] = [0.30, 0.30, 0.34];
const SLAB_COLOR: [f32; 3] = [0.42, 0.40, 0.38];
const RAIL_COLOR: [f32; 3] = [0.20, 0.20, 0.22];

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

    // Per-building bounding box -> ridge axis (gable runs along the longer side).
    let mut minc = vec![u32::MAX; n_buildings];
    let mut maxc = vec![0u32; n_buildings];
    let mut minr = vec![u32::MAX; n_buildings];
    let mut maxr = vec![0u32; n_buildings];
    for r in 0..map.height {
        for c in 0..map.width {
            let l = labels[idx(c, r)];
            if l >= 0 {
                let b = l as usize;
                minc[b] = minc[b].min(c);
                maxc[b] = maxc[b].max(c);
                minr[b] = minr[b].min(r);
                maxr[b] = maxr[b].max(r);
            }
        }
    }
    let ridge_x: Vec<bool> = (0..n_buildings)
        .map(|b| (maxc[b] - minc[b]) >= (maxr[b] - minr[b]))
        .collect();

    for r in 0..map.height {
        for c in 0..map.width {
            if map.cell(c, r) != Cell::Wall {
                continue;
            }
            let b = labels[idx(c, r)] as usize;
            let col = facade[b];
            let h = height[b];
            let seed = unit(hash2(b as u32, 7));
            let x0 = c as f32 * cs;
            let x1 = x0 + cs;
            let z0 = r as f32 * cs;
            let z1 = z0 + cs;

            if c + 1 < map.width && map.cell(c + 1, r).walkable() {
                m.push_quad([[x1, 0.0, z0], [x1, 0.0, z1], [x1, h, z1], [x1, h, z0]], [1.0, 0.0, 0.0], col, KIND_WALL, seed);
                add_balconies(&mut m, x1, z0, x1, z1, 1.0, 0.0, h, c, r, seed);
            }
            if c > 0 && map.cell(c - 1, r).walkable() {
                m.push_quad([[x0, 0.0, z1], [x0, 0.0, z0], [x0, h, z0], [x0, h, z1]], [-1.0, 0.0, 0.0], col, KIND_WALL, seed);
                add_balconies(&mut m, x0, z1, x0, z0, -1.0, 0.0, h, c, r, seed);
            }
            if r > 0 && map.cell(c, r - 1).walkable() {
                m.push_quad([[x1, 0.0, z0], [x0, 0.0, z0], [x0, h, z0], [x1, h, z0]], [0.0, 0.0, -1.0], col, KIND_WALL, seed);
                add_balconies(&mut m, x1, z0, x0, z0, 0.0, -1.0, h, c, r, seed);
            }
            if r + 1 < map.height && map.cell(c, r + 1).walkable() {
                m.push_quad([[x0, 0.0, z1], [x1, 0.0, z1], [x1, h, z1], [x0, h, z1]], [0.0, 0.0, 1.0], col, KIND_WALL, seed);
                add_balconies(&mut m, x0, z1, x1, z1, 0.0, 1.0, h, c, r, seed);
            }

            // Continuous pitched roof per building (adjacent cells share heights).
            let roof = [col[0] * 0.45 + 0.16, col[1] * 0.30 + 0.07, col[2] * 0.26 + 0.05];
            let (rpos, half) = if ridge_x[b] {
                let bz0 = minr[b] as f32 * cs;
                let bz1 = (maxr[b] + 1) as f32 * cs;
                ((bz0 + bz1) * 0.5, ((bz1 - bz0) * 0.5).max(cs * 0.5))
            } else {
                let bx0 = minc[b] as f32 * cs;
                let bx1 = (maxc[b] + 1) as f32 * cs;
                ((bx0 + bx1) * 0.5, ((bx1 - bx0) * 0.5).max(cs * 0.5))
            };
            let (cap_a, cap_b) = if ridge_x[b] {
                (
                    c == 0 || map.cell(c - 1, r) != Cell::Wall,
                    c + 1 >= map.width || map.cell(c + 1, r) != Cell::Wall,
                )
            } else {
                (
                    r == 0 || map.cell(c, r - 1) != Cell::Wall,
                    r + 1 >= map.height || map.cell(c, r + 1) != Cell::Wall,
                )
            };
            push_roof_cell(&mut m, x0, x1, z0, z1, h, ridge_x[b], rpos, half, roof, col, seed, cap_a, cap_b);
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
        0.0,
    );

    m
}

/// Emit one cell's slice of a building-wide gable. Roof height follows
/// `ry(p) = h + PITCH*(1 - |p-rpos|/half)` along the eave axis, so neighbouring
/// cells share edge heights and the roof is continuous. `cap_*` close the gable
/// ends (rendered as facade wall up to the ridge) where the building ends.
#[allow(clippy::too_many_arguments)]
fn push_roof_cell(
    m: &mut MeshData,
    x0: f32,
    x1: f32,
    z0: f32,
    z1: f32,
    h: f32,
    ridge_x: bool,
    rpos: f32,
    half: f32,
    roof: [f32; 3],
    facade_col: [f32; 3],
    seed: f32,
    cap_a: bool,
    cap_b: bool,
) {
    let ry = |p: f32| h + ROOF_PITCH * (1.0 - ((p - rpos).abs() / half).min(1.0));
    if ridge_x {
        let (y0, y1) = (ry(z0), ry(z1));
        let nz = if (z0 + z1) * 0.5 < rpos { -0.7 } else { 0.7 };
        m.push_quad([[x0, y0, z0], [x1, y0, z0], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.7, nz], roof, KIND_ROOF, seed);
        if cap_a {
            m.push_quad([[x0, h, z0], [x0, h, z1], [x0, y1, z1], [x0, y0, z0]], [-1.0, 0.0, 0.0], facade_col, KIND_WALL, seed);
        }
        if cap_b {
            m.push_quad([[x1, h, z0], [x1, h, z1], [x1, y1, z1], [x1, y0, z0]], [1.0, 0.0, 0.0], facade_col, KIND_WALL, seed);
        }
    } else {
        let (y0, y1) = (ry(x0), ry(x1));
        let nx = if (x0 + x1) * 0.5 < rpos { -0.7 } else { 0.7 };
        m.push_quad([[x0, y0, z0], [x0, y0, z1], [x1, y1, z1], [x1, y1, z0]], [nx, 0.7, 0.0], roof, KIND_ROOF, seed);
        if cap_a {
            m.push_quad([[x0, h, z0], [x1, h, z0], [x1, y1, z0], [x0, y0, z0]], [0.0, 0.0, -1.0], facade_col, KIND_WALL, seed);
        }
        if cap_b {
            m.push_quad([[x0, h, z1], [x1, h, z1], [x1, y1, z1], [x0, y0, z1]], [0.0, 0.0, 1.0], facade_col, KIND_WALL, seed);
        }
    }
}

/// Add small protruding balconies (slab + railings) on an upper-floor wall face.
/// `(ax,az)-(bx,bz)` is the face's ground edge; `(nx,nz)` points outward.
#[allow(clippy::too_many_arguments)]
fn add_balconies(
    m: &mut MeshData,
    ax: f32,
    az: f32,
    bx: f32,
    bz: f32,
    nx: f32,
    nz: f32,
    h: f32,
    c: u32,
    r: u32,
    seed_b: f32,
) {
    let storeys = (h / STOREY).round() as i32;
    for f in 1..storeys {
        let hv = unit(hash2(
            c.wrapping_mul(31) ^ r.wrapping_mul(17) ^ ((seed_b * 4096.0) as u32),
            f as u32,
        ));
        if hv < 0.55 {
            continue;
        }
        let y = f as f32 * STOREY + 0.4;
        let (t0, t1) = (0.18f32, 0.82f32);
        let iax = ax + (bx - ax) * t0;
        let iaz = az + (bz - az) * t0;
        let ibx = ax + (bx - ax) * t1;
        let ibz = az + (bz - az) * t1;
        let out = 0.45;
        let oax = iax + nx * out;
        let oaz = iaz + nz * out;
        let obx = ibx + nx * out;
        let obz = ibz + nz * out;
        let rh = 0.5;
        // Slab (horizontal).
        m.push_quad(
            [[iax, y, iaz], [ibx, y, ibz], [obx, y, obz], [oax, y, oaz]],
            [0.0, 1.0, 0.0],
            SLAB_COLOR,
            KIND_SOLID,
            0.0,
        );
        // Front railing.
        m.push_quad(
            [[oax, y, oaz], [obx, y, obz], [obx, y + rh, obz], [oax, y + rh, oaz]],
            [nx, 0.0, nz],
            RAIL_COLOR,
            KIND_SOLID,
            0.0,
        );
        // Side railings (tangent along the face).
        let tx = bx - ax;
        let tz = bz - az;
        m.push_quad(
            [[iax, y, iaz], [oax, y, oaz], [oax, y + rh, oaz], [iax, y + rh, iaz]],
            [-tx, 0.0, -tz],
            RAIL_COLOR,
            KIND_SOLID,
            0.0,
        );
        m.push_quad(
            [[ibx, y, ibz], [obx, y, obz], [obx, y + rh, obz], [ibx, y + rh, ibz]],
            [tx, 0.0, tz],
            RAIL_COLOR,
            KIND_SOLID,
            0.0,
        );
    }
}
