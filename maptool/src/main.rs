//! maptool — OpenStreetMap → .maze converter.
//!
//! Fetches building footprints around a place (default: Place Saint-Marc, Rouen)
//! via Overpass, rasterizes them into a maze grid (buildings = walls, streets =
//! floor), keeps a single connected play area, prunes for dead ends, places
//! spawns, and writes a `.maze` RON file. See PLAN.md "OSM pipeline".

mod grid;
mod osm;

use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;

use osm::BBox;

/// Approximate Place Saint-Marc, Rouen — fallback if geocoding is unavailable.
const FALLBACK_CENTER: (f64, f64) = (49.4418, 1.1041);

#[derive(Parser, Debug)]
#[command(name = "maptool", about = "Generate .maze level files from OpenStreetMap")]
struct Args {
    /// Place name to geocode + center on.
    #[arg(long, default_value = "Place Saint-Marc, Rouen")]
    place: String,
    /// Explicit center "lat,lon" (overrides --place geocoding).
    #[arg(long)]
    center: Option<String>,
    /// Difficulty preset 1|2|3 (sets radius/cells/prune; flags below override).
    #[arg(long)]
    level: Option<u8>,
    /// Capture radius in meters.
    #[arg(long)]
    radius: Option<f32>,
    /// Grid resolution (cells per side).
    #[arg(long)]
    cells: Option<u32>,
    /// Dead-end pruning fraction 0.0..=1.0 (higher = harder).
    #[arg(long)]
    prune: Option<f32>,
    /// Number of spawn points.
    #[arg(long, default_value_t = 8)]
    spawns: usize,
    /// Drop wall clusters smaller than this many cells (removes OSM specks).
    #[arg(long, default_value_t = 6)]
    min_building: usize,
    /// Rotate the map by N degrees to square up the street grid. Omit to
    /// auto-align to Rouen's dominant street direction; pass 0 to disable.
    #[arg(long)]
    rotate: Option<f32>,
    /// RNG seed (reproducible pruning + spawns).
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Output .maze path (defaults to maps/level{level}.maze).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Read raw Overpass JSON from a file instead of fetching (offline/repeatable).
    #[arg(long)]
    osm_file: Option<PathBuf>,
    /// Save the fetched Overpass JSON to this path (cache).
    #[arg(long)]
    cache: Option<PathBuf>,
    /// Print an ASCII preview of the generated maze.
    #[arg(long)]
    ascii: bool,
}

/// (radius_m, cells, prune) preset for a difficulty level. Cells are sized for
/// ~5 m resolution so the real Rouen street/block structure is preserved
/// ("faithful city"); difficulty grows via area + light dead-end pruning.
fn preset(level: u8) -> (f32, u32, f32) {
    match level {
        1 => (180.0, 104, 0.00), // ~3.5 m/cell, no synthetic dead ends
        2 => (280.0, 160, 0.06), // ~3.5 m/cell
        _ => (400.0, 228, 0.12), // ~3.5 m/cell, more dead ends
    }
}

fn parse_center(s: &str) -> anyhow::Result<(f64, f64)> {
    let (a, b) = s
        .split_once(',')
        .context("--center must be \"lat,lon\"")?;
    Ok((a.trim().parse()?, b.trim().parse()?))
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::parse();

    let level = args.level.unwrap_or(1).clamp(1, 3);
    let (pr_radius, pr_cells, pr_prune) = preset(level);
    let radius = args.radius.unwrap_or(pr_radius);
    let cells = args.cells.unwrap_or(pr_cells);
    let prune = args.prune.unwrap_or(pr_prune);
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("maps/level{level}.maze")));

    // 1. Resolve the center coordinate.
    let center = if let Some(c) = &args.center {
        parse_center(c)?
    } else {
        match osm::geocode(&args.place) {
            Ok(ll) => {
                log::info!("geocoded '{}' -> {:.5}, {:.5}", args.place, ll.0, ll.1);
                ll
            }
            Err(e) => {
                log::warn!("geocoding failed ({e}); using fallback center {FALLBACK_CENTER:?}");
                FALLBACK_CENTER
            }
        }
    };
    let bbox = BBox::around(center, radius as f64);

    // 2. Get building footprints (from file or Overpass), optionally caching.
    let json = if let Some(path) = &args.osm_file {
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?
    } else {
        log::info!("querying Overpass for buildings within {radius} m...");
        let text = osm::fetch_overpass(bbox)?;
        if let Some(cache) = &args.cache {
            std::fs::write(cache, &text)?;
            log::info!("cached Overpass response to {}", cache.display());
        }
        text
    };
    let data = osm::parse_osm(&json)?;
    log::info!(
        "parsed {} building footprints, {} streets",
        data.buildings.len(),
        data.roads.len()
    );

    // 3. Choose rotation (auto-align to streets unless overridden).
    let angle = match args.rotate {
        Some(deg) => (deg as f64).to_radians(),
        None => grid::auto_align_angle(bbox, cells, &data.roads),
    };
    log::info!("rotating map by {:.1}°", angle.to_degrees());

    // 4. Rasterize buildings -> carve streets -> denoise -> enclose -> connect -> prune -> spawns.
    let mut g = grid::rasterize(bbox, cells, &data.buildings, angle);
    grid::carve_roads(&mut g, bbox, cells, &data.roads, angle);
    g.remove_small_wall_clusters(args.min_building);
    g.enclose();
    g.keep_largest_component();
    g.prune_dead_ends(prune, args.seed);
    let spawns = grid::place_spawns(&g, args.spawns, args.seed);

    let name = out
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("level")
        .to_string();
    let map = grid::to_mapfile(&g, &spawns, &name);

    // 4. Write + report.
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&out, map.to_ron()?)?;
    log::info!(
        "wrote {} ({}x{}, {} floor cells, {} spawns, level {level}, prune {prune})",
        out.display(),
        map.width,
        map.height,
        g.floor_count(),
        spawns.len(),
    );
    if !map.fully_enclosed() {
        log::warn!("map border is not fully enclosed");
    }
    if args.ascii {
        println!("{}", grid::ascii(&map));
    }
    Ok(())
}
