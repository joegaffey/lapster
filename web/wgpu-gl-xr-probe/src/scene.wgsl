// T3b: real car + track geometry. Positions are baked into presentation space
// by the Rust loader (spawn at the origin, car forward = -Z), so the vertex
// shader only applies the per-view projection * view matrix.
//
// Lighting is a fixed neutral Lambert term; textures/materials are out of scope
// for T3b (track vertex colours are white, so the loader supplies per-material
// fallback colours; the car uses its baked vertex colours).

struct View {
    mvp: mat4x4<f32>,
    tint: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

@vertex
fn vs_scene(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
) -> VsOut {
    var out: VsOut;
    out.position = view.mvp * vec4<f32>(position, 1.0);
    out.color = color;
    out.normal = normal;
    return out;
}

@fragment
fn fs_scene(input: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(input.normal);
    let light = normalize(vec3<f32>(0.35, 0.9, 0.25));
    let diffuse = max(dot(n, light), 0.0);
    let lit = 0.55 + 0.45 * diffuse;
    return vec4<f32>(input.color * lit, 1.0);
}
