// Procedural city shader. All surface detail is generated from world position;
// no texture images. Kinds: 0 = wall facade, 1 = street, 2 = roof.

struct Camera {
    view_proj: mat4x4<f32>,
    cam_pos: vec3<f32>,
    _pad: f32,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) kind: f32,
    @location(4) seed: f32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) kind: f32,
    @location(4) seed: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(in.pos, 1.0);
    out.world = in.pos;
    out.normal = in.normal;
    out.color = in.color;
    out.kind = in.kind;
    out.seed = in.seed;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn parity(x: f32) -> f32 {
    return x - 2.0 * floor(x * 0.5); // 0 or 1 for integer x
}

// ---- facade: plaster + storey cornices + framed windows + ground doors ----
fn facade(color: vec3<f32>, horiz: f32, y: f32, seed: f32) -> vec3<f32> {
    let STOREY = 3.0;
    let BAY = 2.0; // horizontal window pitch (meters)

    // Plaster base with subtle large-scale tint variation + fine grain.
    let grain = 0.94 + 0.06 * hash21(floor(vec2<f32>(horiz * 6.0, y * 6.0)));
    var wall = color * grain;

    // Thin darker cornice band at each storey boundary.
    let fy = fract(y / STOREY);
    let cornice = smoothstep(0.0, 0.06, fy) * smoothstep(0.0, 0.06, 1.0 - fy);
    wall = wall * mix(0.75, 1.0, cornice);

    // Ground floor: darker base with a door per bay instead of a window.
    if (y < STOREY) {
        let du = abs(fract(horiz / BAY) - 0.5);
        let door = step(du, 0.16) * step(0.25, y) * step(y, 2.4);
        let base = color * 0.72;
        return mix(base, vec3<f32>(0.10, 0.08, 0.07), door);
    }

    // Upper floors: framed window centered in each bay/storey.
    let u = fract(horiz / BAY) - 0.5;
    let v = fract(y / STOREY) - 0.5;
    let hw = 0.24; // window half-width (bay fraction)
    let hh = 0.30; // window half-height (storey fraction)
    let inwin = abs(u) < hw && abs(v) < hh;
    if (!inwin) {
        return wall;
    }
    // Frame border + central mullion/transom bars.
    let border = abs(u) > hw - 0.05 || abs(v) > hh - 0.06;
    let mullion = abs(u) < 0.02 || abs(v) < 0.025;
    if (border || mullion) {
        return vec3<f32>(0.16, 0.15, 0.14); // dark window frame
    }
    // Glass: occasional warm lit window (per bay/storey/building).
    let cell = vec2<f32>(floor(horiz / BAY), floor(y / STOREY));
    let r = hash21(cell + seed * 37.0);
    let lit = step(0.82, r);
    let glass = vec3<f32>(0.13, 0.17, 0.24);
    let warm = vec3<f32>(0.98, 0.84, 0.55) * (0.7 + 0.3 * hash21(cell + 5.0));
    return mix(glass, warm, lit);
}

// ---- street: offset cobblestone rows with mortar ----
fn cobble(p: vec2<f32>) -> vec3<f32> {
    let S = 0.55; // stone size (meters)
    let row = floor(p.y / S);
    let off = parity(row) * 0.5;       // brick-style half offset on alternate rows
    let gx = fract(p.x / S + off);
    let gy = fract(p.y / S);
    // Mortar gaps near the cell borders.
    let stone = smoothstep(0.06, 0.16, gx) * smoothstep(0.06, 0.16, 1.0 - gx)
              * smoothstep(0.06, 0.16, gy) * smoothstep(0.06, 0.16, 1.0 - gy);
    let n = hash21(vec2<f32>(floor(p.x / S + off), row));
    let stone_col = vec3<f32>(0.30, 0.30, 0.33) * (0.8 + 0.35 * n);
    let mortar_col = vec3<f32>(0.17, 0.17, 0.18);
    return mix(mortar_col, stone_col, stone);
}

// ---- roof: tile rows ----
fn roof(color: vec3<f32>, p: vec2<f32>, seed: f32) -> vec3<f32> {
    let T = 0.6;
    let dir = mix(p.x, p.y, step(0.5, seed)); // vary ridge direction per building
    let band = smoothstep(0.0, 0.1, fract(dir / T));
    let tile = color * mix(0.7, 1.05, band);
    let n = hash21(floor(p / T));
    return tile * (0.9 + 0.15 * n);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let light_dir = normalize(vec3<f32>(0.4, 1.0, 0.3));
    let nrm = normalize(in.normal);
    let diff = max(dot(nrm, light_dir), 0.0);
    let shade = 0.42 + 0.58 * diff;

    let dist = length(in.world - camera.cam_pos);
    // Fade fine procedural detail with distance to avoid shimmer/aliasing.
    let detail = 1.0 - smoothstep(18.0, 55.0, dist);

    var albedo = in.color;
    if (in.kind < 0.5) {
        let horiz = select(in.world.x, in.world.z, abs(in.normal.x) > 0.5);
        let f = facade(in.color, horiz, in.world.y, in.seed);
        albedo = mix(in.color * 0.88, f, detail); // far facades = flat plaster
    } else if (in.kind < 1.5) {
        let cb = cobble(in.world.xz);
        albedo = mix(vec3<f32>(0.27, 0.27, 0.30), cb, detail);
    } else if (in.kind < 2.5) {
        albedo = roof(in.color, in.world.xz, in.seed);
    } else {
        albedo = in.color; // plain flat-shaded prop (balcony, etc.)
    }

    var col = albedo * shade;

    // Distance fog into the sky color for depth.
    let sky = vec3<f32>(0.45, 0.62, 0.80);
    let fog = smoothstep(25.0, 110.0, dist);
    col = mix(col, sky, fog);

    return vec4<f32>(col, 1.0);
}
