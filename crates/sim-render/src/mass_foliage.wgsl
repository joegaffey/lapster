struct Camera {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_view_proj: mat4x4<f32>,
    shadow_params: vec4<f32>,
    sky_horizon: vec4<f32>,
    sky_zenith: vec4<f32>,
    baked_view_proj: mat4x4<f32>,
    baked_shadow_params: vec4<f32>,
    shadow_modes: vec4<f32>,
    car_shadow_params: vec4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    particle_params: vec4<f32>,
    particle_shade: vec4<f32>,
};

struct MassParams {
    time: f32,
    max_distance: f32,
    wind_strength: f32,
    pad: f32,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> mass_params: MassParams;
@group(2) @binding(0) var leaf_texture: texture_2d<f32>;
@group(2) @binding(1) var leaf_sampler: sampler;

fn linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    let cutoff = vec3<f32>(0.0031308);
    let lower = color * 12.92;
    let higher = 1.055 * pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(higher, lower, color <= cutoff);
}

fn toon_ramp(ndl: f32) -> f32 {
    if ndl > 0.72 {
        return 1.0;
    }
    if ndl > 0.42 {
        return 0.78;
    }
    if ndl > 0.18 {
        return 0.56;
    }
    return 0.40;
}

struct MassIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) center_kind: vec4<f32>,
    @location(3) shape: vec4<f32>,
    @location(4) tint_phase: vec4<f32>,
    @location(5) cluster_wind: vec4<f32>,
};

struct MassOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec3<f32>,
    @location(2) world: vec3<f32>,
    @location(3) normal: vec3<f32>,
    @location(4) @interpolate(flat) kind: f32,
    @location(5) @interpolate(flat) variant: f32,
};

@vertex
fn vs_mass(input: MassIn) -> MassOut {
    var output: MassOut;
    let kind = input.center_kind.w;
    let yaw = input.shape.z;
    let tilt = input.shape.w;
    let right = vec3<f32>(cos(yaw), 0.0, -sin(yaw));
    let up = normalize(vec3<f32>(
        sin(yaw) * sin(tilt),
        cos(tilt),
        cos(yaw) * sin(tilt),
    ));
    var local = right * (input.position.x * input.shape.x)
        + up * (input.position.y * input.shape.y);
    let center = input.center_kind.xyz;
    let distance_xz = distance(center.xz, camera.camera_pos.xz);
    let distance_fade = 1.0 - smoothstep(
        mass_params.max_distance * 0.82,
        mass_params.max_distance,
        distance_xz,
    );
    let near_fade = smoothstep(1.0, 3.5, distance_xz);
    let center_clip = camera.view_proj * vec4<f32>(center, 1.0);
    let behind_fade = smoothstep(0.0, 10.0, center_clip.w);
    let fade = distance_fade * near_fade * behind_fade;
    local *= fade;
    let is_trunk = kind > 0.5 && kind < 1.5;
    let is_bush = kind >= 1.5;
    var world = center + local;
    if !is_trunk && !is_bush {
        // Exact demo `applySway`: tree-local x/z displacement, then the
        // instance yaw. `position.y` is the local geometry height (0..8.5).
        // mass_params.wind_strength is the engine scale; the per-instance
        // weight carries the demo's 0.4 default uWindSpeed.
        // The sway frame is the *tree* yaw, carried in tint_phase.r, not the
        // per-card yaw (`shape.z`). All three bough cards of one tree thus
        // lean together; using shape.z would shear them apart.
        let wind_speed = mass_params.wind_strength * input.cluster_wind.w;
        let local_height = (input.position.y + 0.5) * input.shape.y;
        let sway = sin(
            mass_params.time * 2.3 * (wind_speed + 0.15) + local_height * 0.4
        ) * 0.14 * local_height * wind_speed;
        let tree_yaw = input.tint_phase.r;
        let local_x = vec3<f32>(cos(tree_yaw), 0.0, -sin(tree_yaw));
        let local_z = vec3<f32>(sin(tree_yaw), 0.0, cos(tree_yaw));
        world += (local_x * sway + local_z * (sway * 0.4)) * fade;
    } else if is_bush {
        // Bushes keep the original mass-foliage wind and leaf look.
        let weight = input.cluster_wind.w * (0.5 + input.uv.y * 0.5);
        let phase = input.tint_phase.w;
        let sway = sin(
            mass_params.time * 1.3 + phase + world.x * 0.07 + world.z * 0.05
        );
        let gust = sin(mass_params.time * 0.7 + phase * 1.7 + world.z * 0.03);
        world += vec3<f32>(sway * 0.11 + gust * 0.05, gust * 0.03, sway * 0.07)
            * weight * mass_params.wind_strength * fade;
    }
    let leaf_normal = normalize(
        world - input.cluster_wind.xyz + vec3<f32>(0.0, 0.28, 0.0)
    );
    let trunk_normal = normalize(vec3<f32>(sin(yaw), 0.0, cos(yaw)));
    output.clip_position = camera.view_proj * vec4<f32>(world, 1.0);
    output.uv = input.uv;
    output.tint = input.tint_phase.rgb;
    output.world = world;
    output.normal = select(leaf_normal, trunk_normal, is_trunk);
    output.kind = kind;
    output.variant = input.tint_phase.w;
    return output;
}

@fragment
fn fs_mass(input: MassOut) -> @location(0) vec4<f32> {
    let kind = input.kind;
    let is_trunk = kind > 0.5 && kind < 1.5;
    let is_bush = kind >= 1.5;
    let is_conifer = !is_trunk && !is_bush;

    // Implicit-derivative sampling requires uniform control flow, and Tint
    // treats code after a conditional `return` (and any branch on interpolated
    // inputs) as potentially non-uniform. Sample exactly once, unconditionally,
    // then let the branch below only select/return the result. Conifers use a
    // variant atlas cell; bushes sample the right half of the leaf uv; legacy
    // trunk instances keep the plain leaf uv.
    // Variant 3 is the gold accent. Four variants live in the left 1024x1024
    // of the atlas as a 2x2 grid of 512x512 cells.
    let variant = i32(input.variant + 0.5);
    let cell = vec2<f32>(f32(variant % 2), f32(variant / 2));
    let conifer_uv = cell * vec2<f32>(0.25, 0.5) + input.uv * vec2<f32>(0.25, 0.5);
    let legacy_uv = vec2<f32>(
        select(input.uv.x, 0.5 + input.uv.x * 0.5, is_bush),
        input.uv.y,
    );
    let texel = textureSample(
        leaf_texture,
        leaf_sampler,
        select(legacy_uv, conifer_uv, is_conifer),
    );

    if is_conifer {
        // Unlit MeshBasicMaterial equivalent: output the painted conifer
        // texture with alphaTest 0.2. No tint, toon ramp, or rim.
        if texel.a < 0.2 {
            discard;
        }
        return vec4<f32>(linear_to_srgb(texel.rgb), 1.0);
    }

    // Bushes (and legacy trunk instances, if any) keep the old leaf path.
    var base = input.tint;
    if !is_trunk {
        base = input.tint * texel.rgb;
    }
    let normal = normalize(input.normal);
    let light = normalize(-camera.light_dir.xyz);
    let ndl = max(dot(normal, light), 0.0);
    let ramp = toon_ramp(ndl);
    let view_dir = normalize(camera.camera_pos.xyz - input.world);
    let rim = pow(1.0 - max(dot(normal, view_dir), 0.0), 3.0);
    var color = base * (0.30 + 0.70 * ramp);
    if !is_trunk {
        let back = pow(max(dot(view_dir, -light), 0.0), 2.0);
        let edge = 1.0 - abs(dot(normal, view_dir));
        color += vec3<f32>(0.10, 0.20, 0.035) * back * edge * 0.85;
        color += vec3<f32>(0.42, 0.62, 0.18) * rim * 0.30;
    } else {
        color += vec3<f32>(0.55, 0.72, 0.95) * rim * 0.10;
    }
    return vec4<f32>(linear_to_srgb(color), 1.0);
}
