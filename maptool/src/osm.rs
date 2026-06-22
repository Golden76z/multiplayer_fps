//! OpenStreetMap access: geocode a place (Nominatim), fetch building footprints
//! (Overpass), and parse them into lat/lon polygon rings. Network calls are
//! isolated here; the geometry in `grid.rs` is pure and unit-tested.

use std::time::Duration;

use anyhow::{anyhow, Context};
use serde_json::Value;

const NOMINATIM: &str = "https://nominatim.openstreetmap.org/search";
const USER_AGENT: &str = "maze_wars-maptool/0.1 (https://github.com/; dap@csmrouen.com)";

/// Overpass mirrors, tried in order — the main instance is frequently overloaded
/// (429/504), so we fall back to community mirrors before giving up.
const OVERPASS_ENDPOINTS: &[&str] = &[
    "https://overpass-api.de/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
    "https://overpass.private.coffee/api/interpreter",
];

/// (latitude, longitude) in degrees.
pub type LatLon = (f64, f64);

/// A building footprint (closed ring) or a road (open polyline) of lat/lon points.
pub type Polygon = Vec<LatLon>;

/// Parsed OSM geometry: building footprints + the street network.
pub struct OsmData {
    pub buildings: Vec<Polygon>,
    pub roads: Vec<Polygon>,
}

#[derive(Copy, Clone, Debug)]
pub struct BBox {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl BBox {
    /// Square-ish box of `radius_m` meters around a center point.
    pub fn around(center: LatLon, radius_m: f64) -> BBox {
        let (lat, lon) = center;
        let dlat = radius_m / 111_320.0;
        let dlon = radius_m / (111_320.0 * lat.to_radians().cos().max(1e-6));
        BBox {
            south: lat - dlat,
            west: lon - dlon,
            north: lat + dlat,
            east: lon + dlon,
        }
    }
}

fn http_client() -> anyhow::Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(90))
        .build()
        .context("building HTTP client")
}

/// Resolve a place name to a center coordinate via Nominatim.
pub fn geocode(place: &str) -> anyhow::Result<LatLon> {
    let client = http_client()?;
    let text = client
        .get(NOMINATIM)
        .query(&[("q", place), ("format", "json"), ("limit", "1")])
        .send()
        .context("nominatim request")?
        .error_for_status()?
        .text()?;

    let v: Value = serde_json::from_str(&text).context("parsing nominatim json")?;
    let first = v
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("no geocoding result for '{place}'"))?;
    let lat: f64 = first["lat"]
        .as_str()
        .ok_or_else(|| anyhow!("missing lat"))?
        .parse()?;
    let lon: f64 = first["lon"]
        .as_str()
        .ok_or_else(|| anyhow!("missing lon"))?
        .parse()?;
    Ok((lat, lon))
}

/// The Overpass QL query for building footprints + streets inside `bbox`.
pub fn overpass_query(bbox: BBox) -> String {
    format!(
        "[out:json][timeout:60];(way[\"building\"]({s},{w},{n},{e});\
         way[\"highway\"]({s},{w},{n},{e}););(._;>;);out body;",
        s = bbox.south,
        w = bbox.west,
        n = bbox.north,
        e = bbox.east,
    )
}

/// Fetch raw Overpass JSON for the bounding box, trying each mirror with retries.
pub fn fetch_overpass(bbox: BBox) -> anyhow::Result<String> {
    let client = http_client()?;
    let query = overpass_query(bbox);
    let mut last_err: Option<String> = None;

    for attempt in 0..2 {
        for endpoint in OVERPASS_ENDPOINTS {
            match try_overpass(&client, endpoint, &query) {
                Ok(text) => {
                    log::info!("Overpass ok via {endpoint}");
                    return Ok(text);
                }
                Err(e) => {
                    log::warn!("Overpass {endpoint} failed: {e}");
                    last_err = Some(e.to_string());
                }
            }
        }
        // brief backoff before a second pass over the mirrors
        std::thread::sleep(Duration::from_secs(2 * (attempt + 1)));
    }

    Err(anyhow!(
        "all Overpass mirrors failed ({}). The servers are likely busy — rerun in a \
         moment, or fetch once with --cache <file> and reuse it via --osm-file <file>.",
        last_err.unwrap_or_else(|| "unknown error".into())
    ))
}

fn try_overpass(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    query: &str,
) -> anyhow::Result<String> {
    let resp = client
        .post(endpoint)
        .body(query.to_string())
        .send()
        .context("overpass request")?
        .error_for_status()?;
    Ok(resp.text()?)
}

/// Parse Overpass JSON into building footprints and road polylines.
pub fn parse_osm(json: &str) -> anyhow::Result<OsmData> {
    let v: Value = serde_json::from_str(json).context("parsing overpass json")?;
    let elements = v["elements"]
        .as_array()
        .ok_or_else(|| anyhow!("overpass json missing 'elements'"))?;

    // Pass 1: node id -> (lat, lon).
    let mut nodes: std::collections::HashMap<i64, LatLon> = std::collections::HashMap::new();
    for el in elements {
        if el["type"] == Value::String("node".into()) {
            if let (Some(id), Some(lat), Some(lon)) =
                (el["id"].as_i64(), el["lat"].as_f64(), el["lon"].as_f64())
            {
                nodes.insert(id, (lat, lon));
            }
        }
    }

    // Pass 2: ways -> buildings (closed rings) or roads (polylines), by tag.
    let mut buildings = Vec::new();
    let mut roads = Vec::new();
    for el in elements {
        if el["type"] != Value::String("way".into()) {
            continue;
        }
        let Some(node_ids) = el["nodes"].as_array() else {
            continue;
        };
        let pts: Polygon = node_ids
            .iter()
            .filter_map(|n| n.as_i64())
            .filter_map(|id| nodes.get(&id).copied())
            .collect();

        let is_building = !el["tags"]["building"].is_null();
        let is_road = !el["tags"]["highway"].is_null();

        if is_building && pts.len() >= 3 {
            buildings.push(pts);
        } else if is_road && pts.len() >= 2 {
            roads.push(pts);
        }
    }
    Ok(OsmData { buildings, roads })
}
