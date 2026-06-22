// Procedural city shader. Transforms by the camera view-projection and shades
// surfaces by kind using world-space position:
//   kind 0 = wall facade (rows/columns of windows)
//   kind 1 = street/floor (cobblestone speckle)
//   kind 2 = roof (flat tint)

struct Camera {
    view_proj: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) kind: f32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) kind: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(in.pos, 1.0);
    out.world = in.pos;       // mesh is already in world space
    out.normal = in.normal;
    out.color = in.color;
    out.kind = in.kind;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    var h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453);
}

// Windows on a facade. `horiz` runs along the wall, `y` is height.
fn facade(color: vec3<f32>, horiz: f32, y: f32) -> vec3<f32> {
    // Ground floor a bit darker (street level / shopfronts).
    var base = color;
    if (y < 3.0) {
        base = color * 0.8;
    }
    // Window grid: ~2.0 m horizontal pitch, 3.0 m (one storey) vertical pitch.
    let u = fract(horiz / 2.0);
    let v = fract(y / 3.0);
    let in_window = u > 0.28 && u < 0.72 && v > 0.35 && v < 0.85 && y > 1.2;
    if (in_window) {
        // Glassy dark blue, with a little random "lit window" variation.
        let lit = step(0.78, hash21(vec2<f32>(floor(horiz / 2.0), floor(y / 3.0))));
        let glass = vec3<f32>(0.12, 0.16, 0.22);
        let warm = vec3<f32>(0.95, 0.82, 0.55);
        return mix(glass, warm, lit * 0.6);
    }
    return base;
}

fn cobble(p: vec2<f32>) -> vec3<f32> {
    // Speckled grey stones on a ~0.7 m grid.
    let cellp = floor(p / 0.7);
    let n = hash21(cellp);
    let tone = 0.26 + 0.12 * n;
    return vec3<f32>(tone, tone, tone * 1.05);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let light_dir = normalize(vec3<f32>(0.4, 1.0, 0.3));
    let d = max(dot(normalize(in.normal), light_dir), 0.0);
    let shade = 0.4 + 0.6 * d;

    var albedo = in.color;
    if (in.kind < 0.5) {
        // Wall: pick the horizontal axis from the facing direction.
        let horiz = select(in.world.x, in.world.z, abs(in.normal.x) > 0.5);
        albedo = facade(in.color, horiz, in.world.y);
    } else if (in.kind < 1.5) {
        albedo = cobble(in.world.xz);
    }
    return vec4<f32>(albedo * shade, 1.0);
}
