//! Pure maze geometry: project OSM lat/lon into a cell grid, rasterize building
//! footprints into walls, keep a single connected play area, prune for dead
//! ends, and place spawns. No I/O or network here so it is fully unit-testable.

use shared::map::MapFile;

use crate::osm::{BBox, Polygon};

/// Boolean wall grid. `true` = wall, `false` = floor.
#[derive(Clone)]
pub struct Grid {
    pub w: u32,
    pub h: u32,
    pub wall: Vec<bool>,
}

impl Grid {
    pub fn new(w: u32, h: u32, fill_wall: bool) -> Grid {
        Grid {
            w,
            h,
            wall: vec![fill_wall; (w * h) as usize],
        }
    }

    #[inline]
    pub fn idx(&self, c: u32, r: u32) -> usize {
        (r * self.w + c) as usize
    }

    #[inline]
    pub fn is_wall(&self, c: u32, r: u32) -> bool {
        self.wall[self.idx(c, r)]
    }

    #[inline]
    pub fn set_wall(&mut self, c: u32, r: u32, v: bool) {
        let i = self.idx(c, r);
        self.wall[i] = v;
    }

    pub fn floor_count(&self) -> usize {
        self.wall.iter().filter(|w| !**w).count()
    }

    /// Number of 4-connected floor regions (1 == fully connected play area).
    #[allow(dead_code)] // used by tests + available for callers
    pub fn floor_component_count(&self) -> usize {
        let n = (self.w * self.h) as usize;
        let mut seen = vec![false; n];
        let mut comps = 0;
        let mut stack = Vec::new();
        for start in 0..n {
            if self.wall[start] || seen[start] {
                continue;
            }
            comps += 1;
            seen[start] = true;
            stack.push(start);
            while let Some(i) = stack.pop() {
                let c = (i as u32) % self.w;
                let r = (i as u32) / self.w;
                let push = |nc: u32, nr: u32, seen: &mut [bool], stack: &mut Vec<usize>| {
                    let ni = (nr * self.w + nc) as usize;
                    if !self.wall[ni] && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                };
                if c > 0 {
                    push(c - 1, r, &mut seen, &mut stack);
                }
                if c + 1 < self.w {
                    push(c + 1, r, &mut seen, &mut stack);
                }
                if r > 0 {
                    push(c, r - 1, &mut seen, &mut stack);
                }
                if r + 1 < self.h {
                    push(c, r + 1, &mut seen, &mut stack);
                }
            }
        }
        comps
    }

    /// 4-connected floor neighbours of (c, r).
    fn floor_neighbors4(&self, c: u32, r: u32) -> u32 {
        let mut n = 0;
        if c > 0 && !self.is_wall(c - 1, r) {
            n += 1;
        }
        if c + 1 < self.w && !self.is_wall(c + 1, r) {
            n += 1;
        }
        if r > 0 && !self.is_wall(c, r - 1) {
            n += 1;
        }
        if r + 1 < self.h && !self.is_wall(c, r + 1) {
            n += 1;
        }
        n
    }

    /// Force the outer border to walls (so the world is fully enclosed).
    pub fn enclose(&mut self) {
        for c in 0..self.w {
            self.set_wall(c, 0, true);
            self.set_wall(c, self.h - 1, true);
        }
        for r in 0..self.h {
            self.set_wall(0, r, true);
            self.set_wall(self.w - 1, r, true);
        }
    }

    /// Keep only the largest 4-connected floor region; fill every other floor
    /// pocket with wall. Guarantees a single connected, reachable play area.
    pub fn keep_largest_component(&mut self) {
        let n = (self.w * self.h) as usize;
        let mut comp = vec![u32::MAX; n];
        let mut sizes: Vec<u32> = Vec::new();
        let mut stack = Vec::new();

        for start in 0..n {
            if self.wall[start] || comp[start] != u32::MAX {
                continue;
            }
            let id = sizes.len() as u32;
            let mut size = 0u32;
            stack.push(start);
            comp[start] = id;
            while let Some(i) = stack.pop() {
                size += 1;
                let c = (i as u32) % self.w;
                let r = (i as u32) / self.w;
                let visit = |nc: u32, nr: u32, comp: &mut [u32], stack: &mut Vec<usize>| {
                    let ni = (nr * self.w + nc) as usize;
                    if !self.wall[ni] && comp[ni] == u32::MAX {
                        comp[ni] = id;
                        stack.push(ni);
                    }
                };
                if c > 0 {
                    visit(c - 1, r, &mut comp, &mut stack);
                }
                if c + 1 < self.w {
                    visit(c + 1, r, &mut comp, &mut stack);
                }
                if r > 0 {
                    visit(c, r - 1, &mut comp, &mut stack);
                }
                if r + 1 < self.h {
                    visit(c, r + 1, &mut comp, &mut stack);
                }
            }
            sizes.push(size);
        }

        if sizes.is_empty() {
            return;
        }
        let best = sizes
            .iter()
            .enumerate()
            .max_by_key(|(_, s)| **s)
            .map(|(i, _)| i as u32)
            .unwrap();
        for i in 0..n {
            if !self.wall[i] && comp[i] != best {
                self.wall[i] = true;
            }
        }
    }

    /// Remove tiny wall clusters (4-connected components smaller than `min_cells`)
    /// by turning them back into floor. Clears OSM "parasite" specks — kiosks,
    /// partial-cell footprints — that would otherwise become tiny towers.
    pub fn remove_small_wall_clusters(&mut self, min_cells: usize) {
        if min_cells <= 1 {
            return;
        }
        let n = (self.w * self.h) as usize;
        let mut comp = vec![u32::MAX; n];
        let mut sizes: Vec<u32> = Vec::new();
        let mut stack = Vec::new();
        for start in 0..n {
            if !self.wall[start] || comp[start] != u32::MAX {
                continue;
            }
            let id = sizes.len() as u32;
            let mut size = 0u32;
            comp[start] = id;
            stack.push(start);
            while let Some(i) = stack.pop() {
                size += 1;
                let c = (i as u32) % self.w;
                let r = (i as u32) / self.w;
                let mut visit = |nc: u32, nr: u32, comp: &mut [u32], stack: &mut Vec<usize>| {
                    let ni = (nr * self.w + nc) as usize;
                    if self.wall[ni] && comp[ni] == u32::MAX {
                        comp[ni] = id;
                        stack.push(ni);
                    }
                };
                if c > 0 {
                    visit(c - 1, r, &mut comp, &mut stack);
                }
                if c + 1 < self.w {
                    visit(c + 1, r, &mut comp, &mut stack);
                }
                if r > 0 {
                    visit(c, r - 1, &mut comp, &mut stack);
                }
                if r + 1 < self.h {
                    visit(c, r + 1, &mut comp, &mut stack);
                }
            }
            sizes.push(size);
        }
        for i in 0..n {
            if self.wall[i] && (sizes[comp[i] as usize] as usize) < min_cells {
                self.wall[i] = false;
            }
        }
    }

    /// Add dead ends by walling cells in open areas (>=3 floor neighbours), then
    /// re-keeping the largest component so the result stays connected. Higher
    /// `frac` = more pruning = harder. `seed` makes it reproducible.
    pub fn prune_dead_ends(&mut self, frac: f32, seed: u64) {
        let frac = frac.clamp(0.0, 1.0);
        if frac == 0.0 {
            return;
        }
        let mut rng = fastrand::Rng::with_seed(seed);
        for r in 1..self.h - 1 {
            for c in 1..self.w - 1 {
                if self.is_wall(c, r) {
                    continue;
                }
                // Only thin genuinely open cells; corridors/dead ends are left.
                if self.floor_neighbors4(c, r) >= 3 && rng.f32() < frac {
                    self.set_wall(c, r, true);
                }
            }
        }
        self.keep_largest_component();
    }
}

/// Map a lat/lon point to fractional (col, row) cell coordinates, optionally
/// rotated by `angle` radians about the grid center (to align a diagonal street
/// grid with the cell axes). North maps to row 0; west maps to col 0.
pub fn latlon_to_cell(bbox: BBox, cells: u32, (lat, lon): (f64, f64), angle: f64) -> (f64, f64) {
    let col = (lon - bbox.west) / (bbox.east - bbox.west) * cells as f64;
    let row = (bbox.north - lat) / (bbox.north - bbox.south) * cells as f64;
    if angle == 0.0 {
        return (col, row);
    }
    let cx = cells as f64 / 2.0;
    let cy = cells as f64 / 2.0;
    let (s, c) = angle.sin_cos();
    let dx = col - cx;
    let dy = row - cy;
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// Rotation (radians) that aligns the dominant street direction with the grid
/// axes. Measured in cell space with 90° symmetry, so either perpendicular set
/// of streets becomes axis-aligned.
pub fn auto_align_angle(bbox: BBox, cells: u32, roads: &[Polygon]) -> f64 {
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    for road in roads {
        let pts: Vec<(f64, f64)> = road
            .iter()
            .map(|&ll| latlon_to_cell(bbox, cells, ll, 0.0))
            .collect();
        for seg in pts.windows(2) {
            let dx = seg[1].0 - seg[0].0;
            let dy = seg[1].1 - seg[0].1;
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-6 {
                continue;
            }
            let th = dy.atan2(dx);
            sx += len * (4.0 * th).cos();
            sy += len * (4.0 * th).sin();
        }
    }
    if sx == 0.0 && sy == 0.0 {
        return 0.0;
    }
    -sy.atan2(sx) / 4.0
}

/// Ray-casting point-in-polygon test. `pt` and `ring` are in the same 2D space.
pub fn point_in_poly(pt: (f64, f64), ring: &[(f64, f64)]) -> bool {
    let (x, y) = pt;
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = ring[i];
        let (xj, yj) = ring[j];
        let intersects = ((yi > y) != (yj > y))
            && (x < (xj - xi) * (y - yi) / (yj - yi) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Rasterize building polygons into a wall grid of `cells`x`cells`.
pub fn rasterize(bbox: BBox, cells: u32, polys: &[Polygon], angle: f64) -> Grid {
    let mut grid = Grid::new(cells, cells, false);
    for poly in polys {
        // Project the ring into cell space once.
        let ring: Vec<(f64, f64)> = poly
            .iter()
            .map(|&ll| latlon_to_cell(bbox, cells, ll, angle))
            .collect();
        if ring.len() < 3 {
            continue;
        }
        // Only test cells in the ring's bounding box.
        let (mut min_c, mut min_r, mut max_c, mut max_r) =
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(cx, cy) in &ring {
            min_c = min_c.min(cx);
            max_c = max_c.max(cx);
            min_r = min_r.min(cy);
            max_r = max_r.max(cy);
        }
        let c0 = min_c.floor().max(0.0) as u32;
        let r0 = min_r.floor().max(0.0) as u32;
        let c1 = (max_c.ceil() as i64).clamp(0, cells as i64) as u32;
        let r1 = (max_r.ceil() as i64).clamp(0, cells as i64) as u32;
        for r in r0..r1 {
            for c in c0..c1 {
                // Supersample a 3x3 grid of points inside the cell; a cell is a
                // wall if any sample falls inside the footprint. This fills
                // partially-covered cells, so dense blocks render solid instead
                // of speckled (see preview images).
                let mut hit = false;
                'samples: for dy in [0.25, 0.5, 0.75] {
                    for dx in [0.25, 0.5, 0.75] {
                        if point_in_poly((c as f64 + dx, r as f64 + dy), &ring) {
                            hit = true;
                            break 'samples;
                        }
                    }
                }
                if hit {
                    grid.set_wall(c, r, true);
                }
            }
        }
    }
    grid
}

/// Carve road polylines into the grid as floor (walkable corridors). Streets are
/// stepped along in fine increments so each forms a continuous ~1-cell corridor,
/// overriding any building cells they cross. Border cells are re-walled by
/// `enclose()` afterwards.
pub fn carve_roads(grid: &mut Grid, bbox: BBox, cells: u32, roads: &[Polygon], angle: f64) {
    for road in roads {
        let pts: Vec<(f64, f64)> = road
            .iter()
            .map(|&ll| latlon_to_cell(bbox, cells, ll, angle))
            .collect();
        for seg in pts.windows(2) {
            let (ax, ay) = seg[0];
            let (bx, by) = seg[1];
            let dist = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            let steps = (dist / 0.25).ceil().max(1.0) as u32;
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let x = ax + (bx - ax) * t;
                let y = ay + (by - ay) * t;
                if x >= 0.0 && y >= 0.0 {
                    let c = x.floor() as u32;
                    let r = y.floor() as u32;
                    if c < grid.w && r < grid.h {
                        grid.set_wall(c, r, false);
                    }
                }
            }
        }
    }
}

/// Greedy farthest-point sampling of `count` well-separated floor spawn cells.
pub fn place_spawns(grid: &Grid, count: usize, seed: u64) -> Vec<(u32, u32)> {
    let floors: Vec<(u32, u32)> = (0..grid.h)
        .flat_map(|r| (0..grid.w).map(move |c| (c, r)))
        .filter(|&(c, r)| !grid.is_wall(c, r))
        .collect();
    if floors.is_empty() {
        return Vec::new();
    }
    let want = count.min(floors.len()).max(1);

    // Seed near the grid center (the open plaza tends to sit there).
    let mut rng = fastrand::Rng::with_seed(seed);
    let cx = grid.w as f64 / 2.0;
    let cy = grid.h as f64 / 2.0;
    let first = floors
        .iter()
        .copied()
        .min_by(|a, b| {
            let da = (a.0 as f64 - cx).powi(2) + (a.1 as f64 - cy).powi(2);
            let db = (b.0 as f64 - cx).powi(2) + (b.1 as f64 - cy).powi(2);
            da.partial_cmp(&db).unwrap()
        })
        .unwrap();

    let mut chosen = vec![first];
    while chosen.len() < want {
        // Pick the floor cell maximizing distance to the nearest chosen spawn.
        let mut best = floors[rng.usize(..floors.len())];
        let mut best_d = -1.0f64;
        for &(c, r) in &floors {
            let mut nearest = f64::MAX;
            for &(sc, sr) in &chosen {
                let d = (c as f64 - sc as f64).powi(2) + (r as f64 - sr as f64).powi(2);
                nearest = nearest.min(d);
            }
            if nearest > best_d {
                best_d = nearest;
                best = (c, r);
            }
        }
        if chosen.contains(&best) {
            break;
        }
        chosen.push(best);
    }
    chosen
}

/// Build a `MapFile` (with spawns) from a wall grid.
pub fn to_mapfile(grid: &Grid, spawns: &[(u32, u32)], name: &str) -> MapFile {
    let spawn_set: std::collections::HashSet<(u32, u32)> = spawns.iter().copied().collect();
    let mut rows = Vec::with_capacity(grid.h as usize);
    for r in 0..grid.h {
        let mut row = String::with_capacity(grid.w as usize);
        for c in 0..grid.w {
            let ch = if grid.is_wall(c, r) {
                '#'
            } else if spawn_set.contains(&(c, r)) {
                'S'
            } else {
                '.'
            };
            row.push(ch);
        }
        rows.push(row);
    }
    MapFile::from_rows(name, rows).expect("generated grid is rectangular")
}

/// ASCII preview of a map for eyeballing correctness in the terminal.
pub fn ascii(map: &MapFile) -> String {
    map.rows.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::{BBox, Polygon};

    fn unit_bbox(cells: u32) -> BBox {
        // 1 degree box; with this box, lon in [0,1] maps to col in [0,cells].
        let _ = cells;
        BBox {
            south: 0.0,
            west: 0.0,
            north: 1.0,
            east: 1.0,
        }
    }

    #[test]
    fn point_in_poly_square() {
        let sq = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];
        assert!(point_in_poly((2.0, 2.0), &sq));
        assert!(!point_in_poly((5.0, 2.0), &sq));
        assert!(!point_in_poly((-1.0, 2.0), &sq));
        assert!(!point_in_poly((2.0, 9.0), &sq));
    }

    #[test]
    fn point_in_poly_degenerate() {
        assert!(!point_in_poly((0.0, 0.0), &[(0.0, 0.0), (1.0, 1.0)]));
    }

    #[test]
    fn latlon_to_cell_monotonic() {
        let b = unit_bbox(10);
        let (c0, r0) = latlon_to_cell(b, 10, (0.5, 0.1), 0.0);
        let (c1, r1) = latlon_to_cell(b, 10, (0.5, 0.9), 0.0);
        assert!(c1 > c0, "east increases column");
        assert!((r1 - r0).abs() < 1e-9, "same latitude -> same row");
        // higher latitude (north) -> smaller row
        let (_, r_north) = latlon_to_cell(b, 10, (0.9, 0.5), 0.0);
        let (_, r_south) = latlon_to_cell(b, 10, (0.1, 0.5), 0.0);
        assert!(r_north < r_south);
    }

    #[test]
    fn rasterize_marks_building_cells() {
        // A building covering lon/lat [0.4,0.6]^2 in a 10x10 grid -> center walls.
        let b = unit_bbox(10);
        let poly: Polygon = vec![(0.4, 0.4), (0.4, 0.6), (0.6, 0.6), (0.6, 0.4)];
        let g = rasterize(b, 10, &[poly], 0.0);
        assert!(g.is_wall(5, 5) || g.is_wall(4, 4) || g.is_wall(5, 4));
        // a far corner should remain floor
        assert!(!g.is_wall(0, 0));
    }

    #[test]
    fn enclose_walls_border() {
        let mut g = Grid::new(6, 6, false);
        g.enclose();
        for c in 0..6 {
            assert!(g.is_wall(c, 0));
            assert!(g.is_wall(c, 5));
        }
        for r in 0..6 {
            assert!(g.is_wall(0, r));
            assert!(g.is_wall(5, r));
        }
        assert!(!g.is_wall(2, 2));
    }

    #[test]
    fn keep_largest_component_fills_pockets() {
        // Two separate floor pockets; the smaller must be filled.
        let mut g = Grid::new(7, 3, true);
        // big pocket: (1,1),(2,1),(3,1)
        g.set_wall(1, 1, false);
        g.set_wall(2, 1, false);
        g.set_wall(3, 1, false);
        // small isolated pocket: (5,1)
        g.set_wall(5, 1, false);
        assert_eq!(g.floor_component_count(), 2);
        g.keep_largest_component();
        assert_eq!(g.floor_component_count(), 1);
        assert!(g.is_wall(5, 1), "isolated pocket filled");
        assert!(!g.is_wall(2, 1), "largest region kept");
    }

    #[test]
    fn prune_keeps_single_component_and_spawns() {
        // Open 30x30 room -> prune heavily -> must stay connected.
        let mut g = Grid::new(30, 30, false);
        g.enclose();
        g.keep_largest_component();
        g.prune_dead_ends(0.4, 7);
        assert_eq!(
            g.floor_component_count(),
            1,
            "play area stays connected after pruning"
        );
        assert!(g.floor_count() > 0);

        let spawns = place_spawns(&g, 8, 7);
        assert!(spawns.len() >= 2);
        for &(c, r) in &spawns {
            assert!(!g.is_wall(c, r), "spawn must be on floor");
        }

        let map = to_mapfile(&g, &spawns, "t");
        assert!(map.fully_enclosed());
        assert_eq!(map.spawns().len(), spawns.len());
    }
}

