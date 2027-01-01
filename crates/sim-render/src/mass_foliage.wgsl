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
    // x = near/far tier enter distance, y = near/far tier exit distance.
    tier_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> mass_params: MassParams;
@group(2) @binding(0) var leaf_texture: texture_2d<f32>;
@group(2) @binding(1) var leaf_sampler: sampler;

fn ign_dither(p: vec2<f32>) -> f32 {
    return fract(
        52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715)))
    );
}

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
    @location(6) @interpolate(flat) conifer_visibility: f32,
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
    // kind 0 = conifer, 1 = legacy trunk card, 2 = bush,
    // 3 = legacy broadleaf foliage card.
    let is_conifer = kind < 0.5;
    let is_trunk = kind > 0.5 && kind < 1.5;
    // Conifers: near trees show a fixed world-yaw perpendicular pair (card 0
    // at tree_yaw, card 1 at tree_yaw + 90 deg) sharing the same centre,
    // variant and trunk UV offset so both painted trunks coincide on the
    // shared vertical axis. At/after the far threshold card 0 switches to a
    // camera-facing Y-billboard while card 1 dissolves over the hysteresis
    // band and then collapses, leaving a single 2-tri far billboard.
    // Visibility is 1 at normal distances and fades by fragment IGN dither
    // only in the near 1..6 m window and over the final 38% of max distance.
    // No geometry scaling.
    let card_index = input.tint_phase.y;
    let far_tree = is_conifer && input.tint_phase.z > 0.5;
    // Baked Klamtii trunk axis is at u = 241/512 = 0.470703125, left of the
    // 0.5 image centre. Shift each card along its horizontal axis so the
    // painted trunk/cross axis passes through the shared tree centre.
    let trunk_offset = (0.5 - 0.470703125) * input.shape.x;
    var local = right * (input.position.x * input.shape.x + trunk_offset)
        + up * (input.position.y * input.shape.y);
    var conifer_visibility = 1.0;
    if is_conifer {
        let conifer_near_fade = smoothstep(1.0, 6.0, distance_xz);
        let far_fade = 1.0 - smoothstep(
            mass_params.max_distance * 0.62,
            mass_params.max_distance,
            distance_xz,
        );
        let base_visibility = conifer_near_fade * far_fade;
        let far_enter = mass_params.tier_params.x;
        let far_exit = mass_params.tier_params.y;
        let card1_visibility = clamp(
            (far_enter - distance_xz) / max(far_enter - far_exit, 0.001),
            0.0,
            1.0,
        );
        if card_index <= 0.5 {
            // Near: card 0 keeps its fixed world yaw (tree_yaw). Far: card 0
            // becomes the single camera-facing Y-billboard.
            if far_tree {
                let to_camera = camera.camera_pos.xz - center.xz;
                let to_camera_len = length(to_camera);
                var billboard_right = vec2<f32>(1.0, 0.0);
                if to_camera_len > 1e-4 {
                    billboard_right = vec2<f32>(to_camera.y, -to_camera.x) / to_camera_len;
                }
                local = vec3<f32>(
                    billboard_right.x * (input.position.x * input.shape.x + trunk_offset),
                    input.position.y * input.shape.y,
                    billboard_right.y * (input.position.x * input.shape.x + trunk_offset),
                );
            }
            conifer_visibility = base_visibility;
        } else {
            // Card 1 is always the fixed perpendicular plane at tree_yaw + 90.
            conifer_visibility = base_visibility * card1_visibility;
            if far_tree && distance_xz >= far_enter {
                local = vec3<f32>(0.0);
                conifer_visibility = 0.0;
            }
        }
    } else {
        // Legacy/bush keep the original geometry scale fade.
        local *= fade;
    }
    var world = center + local;
    if is_conifer {
        // Gentle canopy-only sway: quadratic height weight is 0 at the trunk
        // base (uv.y = 0) and the amplitude/wind speed are reduced so trees no
        // longer slide or move visibly. Tree yaw lives in tint_phase.r.
        let wind_speed = mass_params.wind_strength * input.cluster_wind.w;
        let normalized_height = clamp(input.position.y + 0.5, 0.0, 1.0);
        let local_height = normalized_height * input.shape.y;
        let sway_weight = normalized_height * normalized_height;
        let sway = sin(
            mass_params.time * 2.3 * (wind_speed + 0.15) + local_height * 0.4
        ) * 0.10 * input.shape.y * sway_weight * wind_speed;
        let tree_yaw = input.tint_phase.r;
        let local_x = vec3<f32>(cos(tree_yaw), 0.0, -sin(tree_yaw));
        let local_z = vec3<f32>(sin(tree_yaw), 0.0, cos(tree_yaw));
        world += local_x * sway + local_z * (sway * 0.4);
    } else {
        // Legacy broadleaf cards (kind 3) and bushes (kind 2) keep the old
        // mass-foliage wind, but weight it by uv.y^2 so the base stays planted.
        // Legacy trunk cards (kind 1) carry a zero wind weight anyway.
        let weight = input.cluster_wind.w * input.uv.y * input.uv.y;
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
    output.conifer_visibility = conifer_visibility;
    return output;
}

struct MassShadowOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) kind: f32,
    @location(2) @interpolate(flat) variant: f32,
};

@vertex
fn vs_mass_shadow(input: MassIn) -> MassShadowOut {
    let kind = input.center_kind.w;
    let is_conifer = kind < 0.5;
    let yaw = input.shape.z;
    let tilt = input.shape.w;
    let right = vec3<f32>(cos(yaw), 0.0, -sin(yaw));
    let up = normalize(vec3<f32>(
        sin(yaw) * sin(tilt),
        cos(tilt),
        cos(yaw) * sin(tilt),
    ));
    let center = input.center_kind.xyz;
    var local: vec3<f32>;
    if is_conifer {
        // Shadow trees use the fixed world-yaw perpendicular pair carried by
        // the instance pair (tree_yaw and tree_yaw + 90 degrees), independent
        // of the camera-facing far tier, dither fade, or canopy sway.
        let trunk_offset = (0.5 - 0.470703125) * input.shape.x;
        local = right * (input.position.x * input.shape.x + trunk_offset)
            + up * (input.position.y * input.shape.y);
    } else {
        local = right * (input.position.x * input.shape.x)
            + up * (input.position.y * input.shape.y);
    }
    var output: MassShadowOut;
    output.clip_position = camera.light_view_proj * vec4<f32>(center + local, 1.0);
    output.uv = input.uv;
    output.kind = kind;
    output.variant = input.tint_phase.w;
    return output;
}

@fragment
fn fs_mass_shadow(input: MassShadowOut) {
    let kind = input.kind;
    let is_conifer = kind < 0.5;
    let is_trunk = kind > 0.5 && kind < 1.5;

    // Single unconditional sample before any discard/branch (Tint uniform
    // control flow for implicit derivatives), matching fs_mass.
    let variant = i32(input.variant + 0.5);
    let cell = vec2<f32>(f32(variant % 2), f32(variant / 2));
    let conifer_uv = cell * vec2<f32>(0.25, 0.5) + input.uv * vec2<f32>(0.25, 0.5);
    let legacy_uv = vec2<f32>(0.5 + input.uv.x * 0.5, input.uv.y);
    let texel = textureSample(
        leaf_texture,
        leaf_sampler,
        select(legacy_uv, conifer_uv, is_conifer),
    );

    // Conifers use the 0.2 alpha test; legacy broadleaf cards use 0.45; legacy
    // trunk cards are untextured opaque geometry in fs_mass.
    let cutoff = select(select(0.45, 0.2, is_conifer), 0.0, is_trunk);
    if texel.a < cutoff {
        discard;
    }
}

@fragment
fn fs_mass(input: MassOut) -> @location(0) vec4<f32> {
    let kind = input.kind;
    let is_conifer = kind < 0.5;
    let is_trunk = kind > 0.5 && kind < 1.5;

    // Implicit-derivative sampling requires uniform control flow, and Tint
    // treats code after a conditional `return` (and any branch on interpolated
    // inputs) as potentially non-uniform. Sample exactly once, unconditionally,
    // then let the branch below only select/return the result. Conifers use a
    // variant atlas cell; every non-conifer card (legacy tree foliage, trunk,
    // and bush) samples the right half of the leaf uv.
    // Variant 3 is the gold accent. Four variants live in the left 1024x1024
    // of the atlas as a 2x2 grid of 512x512 cells.
    let variant = i32(input.variant + 0.5);
    let cell = vec2<f32>(f32(variant % 2), f32(variant / 2));
    let conifer_uv = cell * vec2<f32>(0.25, 0.5) + input.uv * vec2<f32>(0.25, 0.5);
    let legacy_uv = vec2<f32>(0.5 + input.uv.x * 0.5, input.uv.y);
    let texel = textureSample(
        leaf_texture,
        leaf_sampler,
        select(legacy_uv, conifer_uv, is_conifer),
    );

    if is_conifer {
        // Unlit MeshBasicMaterial equivalent: output the painted conifer
        // texture with alphaTest 0.2 plus near/far/card-1 IGN screen-space
        // dither fade. Visibility is 1 at normal near distances; no tint,
        // toon ramp, rim, blending, or sorting.
        if texel.a < 0.2 {
            discard;
        }
        let dither = ign_dither(input.clip_position.xy);
        if input.conifer_visibility <= dither {
            discard;
        }
        return vec4<f32>(linear_to_srgb(texel.rgb), 1.0);
    }

    // Legacy broadleaf tree cards and bushes keep the old leaf path; trunks
    // stay untextured tint. The old alpha test applies to the leaf cards.
    if !is_trunk && texel.a < 0.45 {
        discard;
    }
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
