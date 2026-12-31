struct SpotLight {
    // xyz position, w range.
    position: vec4<f32>,
    // xyz direction, w inner cone cosine.
    direction: vec4<f32>,
    // rgb colour, w intensity.
    color: vec4<f32>,
    // x outer cone cosine, yzw reserved.
    cone: vec4<f32>,
};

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
    garage_ambient: vec4<f32>,
    // x garage mode flag, y active spot-light count, z terrain variety,
    // w terrain paint mix.
    garage_params: vec4<f32>,
    // x cloud cover, y cloud softness, zw reserved.
    sky_params: vec4<f32>,
    // Inverse of the frame's view-projection matrix, for exact view rays.
    inverse_view_proj: mat4x4<f32>,
    spot_lights: array<SpotLight, 10>,
};

struct Model {
    transform: mat4x4<f32>,
    alpha: vec4<f32>,
    emissive: vec4<f32>,
    flags: vec4<f32>,
    // x terrain blend flag, yz mask world XZ origin, w mask world size.
    terrain: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> model: Model;
const GRASS_TEXTURE_GAIN: f32 = 0.75;
const GRASS_TEXTURE_LIFT: f32 = 1.0;
// Tarmac sampling gain and across-road UV repeat.
const TARMAC_GAIN: f32 = 2.2;
const TARMAC_UV_ACROSS: f32 = 4.0;
@group(2) @binding(0) var base_texture: texture_2d<f32>;
@group(2) @binding(1) var base_sampler: sampler;
@group(2) @binding(2) var secondary_texture: texture_2d<f32>;
@group(2) @binding(3) var terrain_mask: texture_2d<f32>;
@group(2) @binding(4) var mask_sampler: sampler;
@group(3) @binding(0) var shadow_map: texture_depth_2d;
@group(3) @binding(1) var shadow_sampler: sampler_comparison;
@group(3) @binding(2) var baked_shadow_map: texture_depth_2d;

fn linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    let cutoff = vec3<f32>(0.0031308);
    let lower = color * 12.92;
    let higher = 1.055 * pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(higher, lower, color <= cutoff);
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453123);
}

fn value_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn hash31(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453123);
}

fn value_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let n000 = hash31(i);
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let x00 = mix(n000, n100, u.x);
    let x10 = mix(n010, n110, u.x);
    let x01 = mix(n001, n101, u.x);
    let x11 = mix(n011, n111, u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

// Three-octave 3D value fBm for the world-space sky cloud field. Sampling the
// normalized view ray as a 3D point keeps the noise continuous and isotropic:
// there is no spherical azimuth/elevation projection, no seam, and no
// horizontal compression when the camera yaws.
fn fbm3(p: vec3<f32>) -> f32 {
    var total = 0.0;
    var amplitude = 0.5;
    var q = p;
    for (var i = 0; i < 3; i = i + 1) {
        total = total + amplitude * value_noise3(q);
        q = q * 2.0 + vec3<f32>(1.7, 9.2, 3.4);
        amplitude = amplitude * 0.5;
    }
    return total;
}

struct SkyOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyOut {
    var output: SkyOut;
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    output.clip_position = vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
    output.uv = corner;
    return output;
}

@fragment
fn fs_sky(input: SkyOut) -> @location(0) vec4<f32> {
    let up = clamp(input.uv.y, 0.0, 1.0);

    // Garage mode keeps the original near-black gradient: no clouds, haze or
    // sun glow.
    if camera.garage_params.x > 0.5 {
        let garage_height = pow(up, 1.4);
        let garage_sky = mix(camera.sky_horizon.xyz, camera.sky_zenith.xyz, garage_height);
        return vec4<f32>(linear_to_srgb(garage_sky), 1.0);
    }

    // Unproject a far-plane point through the exact inverse view-projection
    // matrix so the world-space ray matches the current camera view without
    // any basis or projection-scale reconstruction error.
    let ndc = vec2<f32>(input.uv.x * 2.0 - 1.0, input.uv.y * 2.0 - 1.0);
    let far_clip = vec4<f32>(ndc.x, ndc.y, 1.0, 1.0);
    let far_world = camera.inverse_view_proj * far_clip;
    let ray = normalize(far_world.xyz / far_world.w - camera.camera_pos.xyz);

    let warmth = clamp(camera.sky_horizon.w, 0.0, 1.0);
    // The gradient, dusk band and haze stay in screen space so the chase
    // camera's slight downward pitch does not flatten the whole sky toward the
    // horizon. Only the world-space cloud field and sun glow follow the ray.
    let sky_up = clamp(ray.y, 0.0, 1.0);
    let height = pow(up, mix(0.8, 2.2, warmth));
    let horizon = camera.sky_horizon.xyz;
    let zenith = camera.sky_zenith.xyz;
    var sky = mix(horizon, zenith, height);
    let dusk_band = smoothstep(0.0, 0.7, height) * (1.0 - smoothstep(0.45, 1.0, height));
    sky = mix(sky, vec3<f32>(0.52, 0.30, 0.36), dusk_band * warmth * 0.40);

    // Painterly clouds sampled in true 3D world-space view direction. The noise
    // field is evaluated on the normalized view ray itself, so it is continuous
    // over the whole sky: no azimuth/elevation projection, no seam, and no
    // horizontal compression or stretching when the camera yaws or pitches.
    // Two three-octave 3D fBm calls keep the full-screen cost reasonable: one
    // broad billowy mass plus one finer detail layer.
    let broad = fbm3(ray * 2.4 + vec3<f32>(0.0, 4.0, 0.0));
    let detail = fbm3(ray * 6.0 + vec3<f32>(5.3, 1.1, 2.7));
    let cloud_field = broad * 0.7 + detail * 0.3;

    // Dev sliders: cover shifts the cloud threshold (more cover = lower
    // threshold) while softness widens or narrows the smoothstep edge. Opacity
    // stays fixed so cover changes coverage, not transparency.
    let cover = clamp(camera.sky_params.x, 0.0, 1.0);
    let softness = clamp(camera.sky_params.y, 0.0, 1.0);
    let cloud_threshold = mix(0.72, 0.28, cover);
    let cloud_edge = mix(0.04, 0.30, softness);
    let coverage = smoothstep(
        cloud_threshold - cloud_edge,
        cloud_threshold + cloud_edge,
        cloud_field,
    );
    let horizon_fade = smoothstep(0.02, 0.26, sky_up);
    let cloud = coverage * horizon_fade;

    let daylight = clamp(1.0 - warmth, 0.0, 1.0);
    // Lit side stays soft, a hair below white; the shade side deepens toward
    // blue-grey so thickness gives the forms volume.
    let cloud_lit = mix(
        vec3<f32>(1.00, 0.72, 0.56),
        vec3<f32>(0.88, 0.90, 0.94),
        daylight,
    );
    let cloud_shade = mix(
        vec3<f32>(0.26, 0.22, 0.30),
        vec3<f32>(0.20, 0.28, 0.42),
        daylight,
    );
    let thickness = smoothstep(0.30, 0.90, cloud_field);
    let cloud_color = mix(cloud_lit, cloud_shade, thickness * 0.92);
    // Keep clouds translucent: readable masses at moderate opacity, with dusk
    // slightly more transparent than the day sheet.
    let cloud_alpha = cloud * mix(0.45, 0.55, daylight);
    sky = mix(sky, cloud_color, cloud_alpha);

    // Soft atmospheric haze pooling toward the horizon, in screen space so it
    // stays behind the world-locked clouds.
    let haze = 1.0 - smoothstep(0.0, 0.42, up);
    let haze_tint = mix(horizon * 1.08, vec3<f32>(0.82, 0.86, 0.92), daylight * 0.2);
    sky = mix(sky, haze_tint, haze * 0.30);

    // Very soft sun glow (no disc): fall off smoothly with angular distance
    // from the reconstructed world-space view ray.
    let to_sun = normalize(-camera.light_dir.xyz);
    let sun_cos = max(dot(ray, to_sun), 0.0);
    let sun_amount = smoothstep(-0.05, 0.15, to_sun.y);
    let glow = pow(sun_cos, 4.0) * 0.10 + pow(sun_cos, 24.0) * 0.16;
    let glow_color = mix(vec3<f32>(1.0, 0.96, 0.86), vec3<f32>(1.0, 0.55, 0.28), warmth);
    sky = sky + glow_color * glow * sun_amount;

    return vec4<f32>(linear_to_srgb(sky), 1.0);
}

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) wind: vec2<f32>,
}

struct MeshOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) world_position: vec3<f32>,
    @location(4) alpha: f32,
}

@vertex
fn vs_mesh(input: MeshIn) -> MeshOut {
    var output: MeshOut;
    var world = model.transform * vec4<f32>(input.position, 1.0);
    var out_normal = normalize((model.transform * vec4<f32>(input.normal, 0.0)).xyz);
    var out_color = input.color;
    if model.alpha.z > 1.5 {
        let width = input.normal.x;
        let height = input.normal.y;
        let corner = input.color.xy;
        let tint = input.color.z;
        let to_camera = normalize(camera.camera_pos.xyz - world.xyz);
        let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_camera));
        let up = normalize(cross(to_camera, right));
        world = vec4<f32>(
            world.xyz + right * (corner.x * width) + up * (corner.y * height),
            1.0,
        );
        out_normal = vec3<f32>(0.0, 1.0, 0.0);
        out_color = vec3<f32>(tint, tint, tint);
    } else if model.alpha.z > 0.5 {
        let phase = input.wind.y;
        let weight = input.wind.x;
        let sway = sin(
            model.emissive.w * 1.35 + phase + world.x * 0.07 + world.z * 0.05
        );
        let gust = sin(model.emissive.w * 0.7 + phase * 1.7 + world.z * 0.03);
        world = vec4<f32>(
            world.xyz + vec3<f32>(sway * 0.11 + gust * 0.05, gust * 0.03, sway * 0.07) * weight,
            1.0,
        );
    }
    output.clip_position = camera.view_proj * world;
    output.normal = out_normal;
    output.color = out_color;
    output.uv = input.uv;
    output.world_position = world.xyz;
    output.alpha = model.alpha.x;
    return output;
}

@vertex
fn vs_shadow(input: MeshIn) -> @builtin(position) vec4<f32> {
    let world = model.transform * vec4<f32>(input.position, 1.0);
    return camera.light_view_proj * world;
}

struct ShadowCardOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_shadow_card(input: MeshIn) -> ShadowCardOut {
    var world = model.transform * vec4<f32>(input.position, 1.0);
    let width = input.normal.x;
    let height = input.normal.y;
    let corner = input.color.xy;
    let to_camera = normalize(camera.camera_pos.xyz - world.xyz);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_camera));
    let up = normalize(cross(to_camera, right));
    world = vec4<f32>(
        world.xyz + right * (corner.x * width) + up * (corner.y * height),
        1.0,
    );
    var output: ShadowCardOut;
    output.clip_position = camera.light_view_proj * world;
    output.uv = input.uv;
    return output;
}

@fragment
fn fs_shadow_card(input: ShadowCardOut) {
    let texel = textureSample(base_texture, base_sampler, input.uv);
    if texel.a < 0.45 {
        discard;
    }
}

fn toon_ramp(ndl: f32) -> f32 {
    // Soften the old hard four-band ramp with smooth transitions and blend in
    // some continuous diffuse for less cel-shaded contrast.
    let stepped =
        0.44
        + smoothstep(0.14, 0.26, ndl) * 0.14
        + smoothstep(0.38, 0.50, ndl) * 0.20
        + smoothstep(0.68, 0.80, ndl) * 0.22;
    return mix(stepped, 0.45 + 0.55 * ndl, 0.28);
}

fn sample_baked_shadow(world_position: vec3<f32>, normal: vec3<f32>) -> f32 {
    if camera.shadow_params.z <= 0.0 {
        return 1.0;
    }
    let world_texel = camera.baked_shadow_params.y;
    let offset_position = world_position + normal * clamp(world_texel * 1.5, 0.03, 0.20);
    let clip = camera.baked_view_proj * vec4<f32>(offset_position, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if uv.x <= 0.0 || uv.x >= 1.0 || uv.y <= 0.0 || uv.y >= 1.0 {
        return 1.0;
    }
    let depth = ndc.z - camera.baked_shadow_params.z;
    let offset = camera.baked_shadow_params.x * 0.75;
    var lit = 0.0;
    lit += textureSampleCompareLevel(baked_shadow_map, shadow_sampler, uv + vec2<f32>(-offset, -offset), depth);
    lit += textureSampleCompareLevel(baked_shadow_map, shadow_sampler, uv + vec2<f32>(offset, -offset), depth);
    lit += textureSampleCompareLevel(baked_shadow_map, shadow_sampler, uv + vec2<f32>(-offset, offset), depth);
    lit += textureSampleCompareLevel(baked_shadow_map, shadow_sampler, uv + vec2<f32>(offset, offset), depth);
    return mix(1.0, lit / 4.0, camera.shadow_params.z);
}

fn car_shadow_visibility(world_position: vec3<f32>, normal: vec3<f32>) -> f32 {
    if camera.shadow_params.z <= 0.0 {
        return 1.0;
    }
    let world_texel = camera.shadow_params.y;
    let offset_position = world_position + normal * clamp(world_texel * 1.5, 0.03, 0.20);
    let clip = camera.light_view_proj * vec4<f32>(offset_position, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if uv.x <= 0.0 || uv.x >= 1.0 || uv.y <= 0.0 || uv.y >= 1.0 {
        return 1.0;
    }
    let depth = ndc.z - camera.shadow_params.w;
    let offset = camera.shadow_params.x * 4.0;
    let taps = array<vec2<f32>, 32>(
        vec2<f32>(0.1250, 0.0000), vec2<f32>(-0.1596, 0.1462),
        vec2<f32>(0.0244, -0.2784), vec2<f32>(0.2012, 0.2625),
        vec2<f32>(-0.3693, -0.0653), vec2<f32>(0.3498, -0.2225),
        vec2<f32>(-0.1170, 0.4352), vec2<f32>(-0.2231, -0.4296),
        vec2<f32>(0.4841, 0.1768), vec2<f32>(-0.5036, 0.2079),
        vec2<f32>(0.2428, -0.5188), vec2<f32>(0.1794, 0.5720),
        vec2<f32>(-0.5408, -0.3134), vec2<f32>(0.6344, -0.1395),
        vec2<f32>(-0.3871, 0.5507), vec2<f32>(-0.0894, -0.6902),
        vec2<f32>(0.5491, 0.4628), vec2<f32>(-0.7389, 0.0306),
        vec2<f32>(0.5390, -0.5363), vec2<f32>(-0.0361, 0.7798),
        vec2<f32>(-0.5128, -0.6145), vec2<f32>(0.8124, 0.1093),
        vec2<f32>(-0.6883, 0.4789), vec2<f32>(0.1881, -0.8361),
        vec2<f32>(0.4350, 0.7592), vec2<f32>(-0.8504, -0.2713),
        vec2<f32>(0.8261, -0.3817), vec2<f32>(-0.3579, 0.8552),
        vec2<f32>(-0.3194, -0.8880), vec2<f32>(0.8499, 0.4467),
        vec2<f32>(-0.9440, 0.2488), vec2<f32>(0.5366, -0.8345),
    );
    var lit = 0.0;
    for (var index = 0; index < 32; index = index + 1) {
        lit += textureSampleCompareLevel(
            shadow_map,
            shadow_sampler,
            uv + taps[index] * offset,
            depth,
        );
    }
    var fade = 1.0;
    if camera.car_shadow_params.w > camera.car_shadow_params.z {
        let distance_from_car = distance(
            world_position.xz,
            camera.car_shadow_params.xy,
        );
        fade = 1.0 - smoothstep(
            camera.car_shadow_params.z,
            camera.car_shadow_params.w,
            distance_from_car,
        );
    }
    return mix(1.0, lit / 32.0, camera.shadow_params.z * fade);
}

fn near_shadow_weight(world_position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let world_texel = camera.shadow_params.y;
    let offset_position = world_position + normal * clamp(world_texel * 1.5, 0.03, 0.20);
    let clip = camera.light_view_proj * vec4<f32>(offset_position, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if uv.x <= 0.0 || uv.x >= 1.0 || uv.y <= 0.0 || uv.y >= 1.0 {
        return 0.0;
    }
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return smoothstep(0.0, 0.12, edge);
}

fn shadow_visibility(world_position: vec3<f32>, normal: vec3<f32>) -> f32 {
    if camera.shadow_params.z <= 0.0 {
        return 1.0;
    }
    let world_texel = camera.shadow_params.y;
    let offset_position = world_position + normal * clamp(world_texel * 1.5, 0.03, 0.20);
    let clip = camera.light_view_proj * vec4<f32>(offset_position, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if uv.x <= 0.0 || uv.x >= 1.0 || uv.y <= 0.0 || uv.y >= 1.0 {
        return 1.0;
    }
    let depth = ndc.z - camera.shadow_params.w;
    let offset = camera.shadow_params.x * 0.75;
    var lit = 0.0;
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(-offset, -offset), depth);
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(offset, -offset), depth);
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(-offset, offset), depth);
    lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(offset, offset), depth);
    return mix(1.0, lit / 4.0, camera.shadow_params.z);
}

@fragment
fn fs_mesh(input: MeshOut) -> @location(0) vec4<f32> {
    let foliage = model.alpha.z > 0.5;
    let flat = model.flags.x > 0.5;
    let normal = normalize(input.normal);
    let light = normalize(-camera.light_dir.xyz);
    let ndl = max(dot(normal, light), 0.0);
    let ramp = select(toon_ramp(ndl), 0.45 + 0.55 * ndl, flat);
    let terrain = model.terrain.x > 0.5;
    let base_sample = textureSample(base_texture, base_sampler, input.uv);
    var texel = base_sample;
    if terrain {
        // Imported dirt/grass surfaces share a runtime world-space mask. Both
        // meshes carry the same dirt base and grass secondary texture, so the
        // boundary blends the real textures instead of a flat vertex colour.
        // Grass-only tint: a visual match to GRASS_GROUND_COLOR / the blade
        // bottom, bringing the imported grass texture down toward the blades.
        let grass_tint = vec3<f32>(0.82, 0.90, 0.70);
        let secondary = textureSample(secondary_texture, base_sampler, input.uv);
        let mask_uv =
            (input.world_position.xz - model.terrain.yz) / max(model.terrain.w, 0.0001);
        // One mask sample carries the blurred blend plus the painterly channels.
        let mask = textureSample(terrain_mask, mask_sampler, mask_uv);
        var grass_weight = mask.r;
        let noise = value_noise2(input.world_position.xz * 1.1);
        grass_weight = clamp(grass_weight + (noise - 0.5) * 0.10, 0.0, 1.0);
        let texture_rgb = mix(base_sample.rgb, secondary.rgb * grass_tint, grass_weight);
        // Painterly palette: greens close to the blade/ground colours, plus a
        // restrained dry ochre. Variety widens the macro/stroke contrast while
        // the existing ramp still supplies the cel bands.
        let variety = max(camera.garage_params.z, 0.0);
        let paint_mix = clamp(camera.garage_params.w, 0.0, 1.0);
        let macro_noise = clamp(0.5 + (mask.g - 0.5) * variety, 0.0, 1.0);
        let stroke = clamp(0.5 + (mask.b - 0.5) * variety, 0.0, 1.0);
        let dry = clamp(0.5 + (mask.a - 0.5) * (0.5 + variety), 0.0, 1.0);
        // Variety widens the macro/stroke separation so the painterly bands
        // read as stronger dark/bright patches instead of a gentle wash.
        let painted_band = clamp(
            ramp + (macro_noise - 0.5) * 0.46 + (stroke - 0.5) * 0.34,
            0.0,
            1.0,
        );
        let deep_green = vec3<f32>(0.018, 0.054, 0.008);
        let mid_green = vec3<f32>(0.040, 0.118, 0.015);
        let lit_green = vec3<f32>(0.082, 0.190, 0.032);
        let bright_green = vec3<f32>(0.170, 0.285, 0.070);
        let dry_ochre = vec3<f32>(0.340, 0.250, 0.098);
        var grass_palette = mix(
            deep_green,
            mid_green,
            smoothstep(0.10, 0.42, painted_band),
        );
        grass_palette = mix(
            grass_palette,
            lit_green,
            smoothstep(0.42, 0.66, painted_band),
        );
        grass_palette = mix(
            grass_palette,
            bright_green,
            smoothstep(0.66, 0.92, painted_band),
        );
        let dirt_low = vec3<f32>(0.150, 0.118, 0.072);
        let dirt_high = vec3<f32>(0.290, 0.225, 0.130);
        var dirt_palette = mix(dirt_low, dirt_high, macro_noise);
        dirt_palette = mix(dirt_palette, dry_ochre, dry * 0.62);
        let dry_weight = clamp((dry - 0.50) * 2.2, 0.0, 1.0) * (0.35 + 0.65 * stroke);
        var palette = mix(dirt_palette, grass_palette, grass_weight);
        palette = mix(palette, dry_ochre, dry_weight * 0.52);
        // Treat the palette as a hue and tone grade over the real texture
        // rather than a flat replacement colour. The normalized palette tint
        // carries the painterly hue, while the palette's luminance only scales
        // brightness and contrast. Multiplying the texture by that tint keeps
        // its own chroma, saturation and micro detail at full paint mix instead
        // of collapsing it to palette-tinted luminance.
        let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
        let palette_luma = max(dot(palette, luma), 0.0001);
        let tint = palette / palette_luma;
        // A fixed mid-tone reference keeps the texture's brightness range while
        // the palette luminance adds broad dark/bright separation. The extra
        // term widens the painterly bands without flattening the texture.
        let reference_luma = 0.18;
        let brightness = palette_luma / reference_luma;
        let contrast = 1.0 + (palette_luma - 0.16) * 1.6;
        let painted = texture_rgb * tint * (brightness * contrast);
        // paintMix 0 returns the untouched texture exactly.
        texel = vec4<f32>(mix(texture_rgb, painted, paint_mix), base_sample.a);
    }
    var alpha = input.alpha * texel.a;
    if model.flags.y > 0.5 {
        // Racing/rubbered line: fade the long edges with the same world-noise
        // style as the dirt/grass boundary instead of ending on a hard cut.
        let edge = min(input.uv.y, 1.0 - input.uv.y);
        let noise = value_noise2(input.world_position.xz * 0.35);
        let jitter = (noise - 0.5) * 0.06;
        alpha *= smoothstep(0.0, 0.30, edge + jitter);
    }
    let cutoff = select(0.01, 0.45, foliage);
    if alpha < cutoff {
        discard;
    }
    var base = select(input.color * texel.rgb, texel.rgb, terrain);
    if model.alpha.z > 1.5 {
        return vec4<f32>(linear_to_srgb(base), 1.0);
    }
    let blend_mode = model.alpha.w;
    // 0.0 marks a non-blend mesh; every blend mode (including off at 0.5)
    // enters here so the tarmac/dirt cut is applied in all of them.
    if blend_mode > 0.0 {
        let asphalt = vec3<f32>(0.045, 0.045, 0.05) * (TARMAC_GAIN * texel.rgb);
        let shoulder = input.color * (0.75 + 0.25 * texel.rgb);
        let grass = vec3<f32>(0.048, 0.111, 0.006);
        let edge = abs((input.uv.y / TARMAC_UV_ACROSS) * 2.0 - 1.0);
        // Tarmac-to-dirt/shoulder is a narrow smoothstep band, not a hard cut.
        let half_width = 0.025;
        let t_road = smoothstep(0.5 - half_width, 0.5 + half_width, edge);
        base = mix(asphalt, shoulder, t_road);
        // Dirt/shoulder-to-grass is the blended boundary. Off leaves the
        // shoulder unblended; soft/dither use smoothstep + world-space noise;
        // hard remains a debug hard cut.
        if blend_mode > 0.5 {
            if blend_mode > 2.5 {
                base = select(base, grass, edge > 0.93);
            } else {
                let noise = value_noise2(input.world_position.xz * 0.35);
                let jitter = (noise - 0.5) * 0.06;
                let grass_half = 0.070;
                let t_grass = smoothstep(
                    0.93 - grass_half,
                    0.93 + grass_half,
                    edge + jitter,
                );
                base = mix(base, grass, t_grass);
            }
        }
    }
    if model.alpha.y > 0.5 {
        base = texel.rgb * GRASS_TEXTURE_GAIN;
    }
    var environment_shadow = 1.0;
    if camera.shadow_modes.w > 0.5 {
        let dynamic = shadow_visibility(input.world_position, normal);
        let baked = sample_baked_shadow(input.world_position, normal);
        let weight = near_shadow_weight(input.world_position, normal);
        environment_shadow = mix(baked, dynamic, weight);
    } else if camera.shadow_modes.x > 0.5 {
        environment_shadow = shadow_visibility(input.world_position, normal);
    } else if camera.shadow_modes.y > 0.5 {
        environment_shadow = sample_baked_shadow(input.world_position, normal);
    }
    var car_shadow = 1.0;
    if camera.shadow_modes.z > 0.5 {
        car_shadow = car_shadow_visibility(input.world_position, normal);
    }
    let shadow = environment_shadow * car_shadow;
    let view_dir = normalize(camera.camera_pos.xyz - input.world_position);
    let rim = pow(1.0 - max(dot(normal, view_dir), 0.0), 3.0);
    // Only foliage gets an additive rim; all other meshes get none.
    let rim_tint = select(
        vec3<f32>(0.0),
        vec3<f32>(0.42, 0.62, 0.18),
        foliage,
    );
    let rim_term = select(rim_tint * rim * select(0.16, 0.30, foliage), vec3<f32>(0.0), flat);
    var color =
        base * (0.30 + 0.70 * ramp * shadow)
        + rim_term
        + model.emissive.xyz;
    if camera.garage_params.x > 0.5 {
        if flat {
            // Concrete garage wheels: reuse the Drive flat shading so the
            // low-poly wheel variant does not band under the spot cones.
            color = base * (0.30 + 0.70 * (0.45 + 0.55 * ndl) * shadow)
                + model.emissive.xyz;
        } else {
            // Concrete garage studio path: near-black ambient plus per-bay spots.
            var lit = base * camera.garage_ambient.rgb;
            let count = u32(camera.garage_params.y);
            for (var index = 0u; index < count; index = index + 1u) {
                let spot = camera.spot_lights[index];
                let to_light = spot.position.xyz - input.world_position;
                let distance_to_light = length(to_light);
                let range = max(spot.position.w, 0.001);
                if distance_to_light < range {
                    let spot_dir = to_light / max(distance_to_light, 0.0001);
                    let cone_cos = dot(-spot_dir, normalize(spot.direction.xyz));
                    let cone = smoothstep(spot.cone.x, spot.direction.w, cone_cos);
                    let attenuation = clamp(1.0 - distance_to_light / range, 0.0, 1.0);
                    let spot_ndl = max(dot(normal, spot_dir), 0.0);
                    lit += base
                        * spot.color.rgb
                        * (spot.color.w * attenuation * attenuation * cone * spot_ndl);
                }
            }
            color = lit * shadow + model.emissive.xyz;
        }
    }
    if model.alpha.y > 0.5 {
        color = color * GRASS_TEXTURE_LIFT + vec3<f32>(0.008, 0.008, 0.015);
    }
    if foliage {
        let back = pow(max(dot(view_dir, -light), 0.0), 2.0);
        let edge = 1.0 - abs(dot(normal, view_dir));
        color += vec3<f32>(0.10, 0.20, 0.035) * back * edge * 0.85;
    }
    return vec4<f32>(linear_to_srgb(color), select(alpha, 1.0, foliage));
}

@fragment
fn fs_decal(input: MeshOut) -> @location(0) vec4<f32> {
    let texel = textureSample(base_texture, base_sampler, input.uv);
    let alpha = input.alpha * texel.a;
    if alpha < 0.01 {
        discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, alpha);
}

// T3e spike-only: car-local 2D canvas overlay for the external/XR path. The
// page composes start lights + race-over into one RGBA texture; the model
// transform places a unit quad in car-local cockpit space. Drawn after the
// scene with alpha blending and no depth attachment, so it never occludes the
// whole view and needs no depth copy/readback.
struct OverlayOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_overlay(@builtin(vertex_index) index: u32) -> OverlayOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>(0.5, -0.5),
        vec2<f32>(-0.5, 0.5),
        vec2<f32>(-0.5, 0.5),
        vec2<f32>(0.5, -0.5),
        vec2<f32>(0.5, 0.5),
    );
    let corner = corners[index];
    var output: OverlayOut;
    output.clip_position = camera.view_proj * model.transform * vec4<f32>(corner, 0.0, 1.0);
    // Canvas images are top-left origin; +Y is up in the quad's local space.
    output.uv = vec2<f32>(corner.x + 0.5, 0.5 - corner.y);
    return output;
}

@fragment
fn fs_overlay(input: OverlayOut) -> @location(0) vec4<f32> {
    // The overlay texture is Rgba8Unorm holding the canvas's already
    // sRGB-encoded bytes, matching the scene's final `linear_to_srgb` output.
    return textureSample(base_texture, base_sampler, input.uv);
}

struct OutlineIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

struct OutlineOut {
    @builtin(position) clip_position: vec4<f32>,
}

@vertex
fn vs_outline(input: OutlineIn) -> OutlineOut {
    let world = model.transform * vec4<f32>(input.position, 1.0);
    let world_normal = normalize((model.transform * vec4<f32>(input.normal, 0.0)).xyz);
    let distance = length(camera.camera_pos.xyz - world.xyz);
    let width = 0.01 * clamp(distance / 12.0, 0.65, 2.5);
    var output: OutlineOut;
    output.clip_position =
        camera.view_proj * vec4<f32>(world.xyz + world_normal * width, 1.0);
    return output;
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    return vec4<f32>(linear_to_srgb(vec3<f32>(0.004, 0.005, 0.008)), 1.0);
}

struct LineIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
}

struct LineOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
}

@vertex
fn vs_line(input: LineIn) -> LineOut {
    var output: LineOut;
    output.clip_position = camera.view_proj * vec4<f32>(input.position, 1.0);
    output.color = input.color;
    return output;
}

@fragment
fn fs_line(input: LineOut) -> @location(0) vec4<f32> {
    return vec4<f32>(linear_to_srgb(input.color), 1.0);
}
