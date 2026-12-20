//! ForgeMesh Studio v2.0.0 — Pure-Rust `wgpu` (Vulkan + GLES3 fallback) Cook-Torrance PBR Viewport Renderer.
//!
//! Features:
//! - Hardware Vulkan 1.1+ rendering on Android with automatic GLES3 fallback via `wgpu`.
//! - Real Cook-Torrance Microfacet GGX PBR BRDF (GGX NDF, Smith-Schlick Geometry, Fresnel-Schlick).
//! - Procedural Studio HDR Environment IBL (overhead softbox + horizon sky/floor reflections modulated by roughness & metallic).
//! - 3-Point Studio Lighting (Warm Key, Cool Fill, Rim Accent) + Analytical Ground Contact AO + ACES Filmic Tone Mapping.
//! - 4 Viewport Shading Modes: Solid Studio PBR (0), MatCap Sculpt Clay (1), Wireframe (2), X-Ray Translucent (3).
//! - Distance-faded Studio Floor Grid (Red X / Blue Z axes), Blender-Orange Selection & Cyan/Emerald Onion-Skin Overlays,
//!   Edit-Mode Vertex Markers, and Depth-Free 3D Axis-Constrained XYZ Transform Gizmos.

use bytemuck::{Pod, Zeroable};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use wgpu::util::DeviceExt;

#[cfg(target_os = "android")]
extern "C" {
    fn ANativeWindow_release(window: *mut c_void);
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FrameUniforms {
    pub vp: [[f32; 4]; 4],
    pub eye: [f32; 4],                  // xyz = eye, w = unused
    pub flags: [u32; 4],                // x = shading_mode (0..3), y = is_srgb_surface (0/1), z = env_preset (0..3), w = unused
    pub env_params: [f32; 4],           // x = exposure, y = ibl_strength, z = ao_strength, w = time
    pub light_pos_type: [[f32; 4]; 4],  // xyz = dir (Sun) or world pos (Point/Spot/Area), w = kind (0=off,1=Sun,2=Point,3=Spot,4=Area)
    pub light_col_int: [[f32; 4]; 4],   // rgb = linear color, w = intensity
    pub comp_a: [f32; 4],               // x = bloom, y = contrast, z = saturation, w = vignette
    pub comp_b: [f32; 4],               // rgb = tint, w = enabled (0/1)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PbrVertex {
    pub pos: [f32; 3],
    pub norm: [f32; 3],
    pub color: [f32; 3],
    pub mat: [f32; 3], // x = metallic, y = roughness, z = highlight
    pub uv: [f32; 2],  // negative x = untextured, >= 0 = atlas UV
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GizmoSolidVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

pub const PBR_SHADER_WGSL: &str = r#"
struct FrameUniforms {
    vp: mat4x4<f32>,
    eye: vec4<f32>,
    flags: vec4<u32>,
    env_params: vec4<f32>,
    light_pos_type: array<vec4<f32>, 4>,
    light_col_int: array<vec4<f32>, 4>,
    comp_a: vec4<f32>,
    comp_b: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: FrameUniforms;
@group(0) @binding(1)
var albedo_tex: texture_2d<f32>;
@group(0) @binding(2)
var albedo_sampler: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) norm: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) mat: vec3<f32>,
    @location(4) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_norm: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) mat: vec3<f32>,
    @location(4) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    var cp = u.vp * vec4<f32>(in.pos, 1.0);
    // Convert OpenGL [-1, 1] clip Z to wgpu [0, 1] clip Z
    cp.z = cp.z * 0.5 + cp.w * 0.5;
    out.clip_pos = cp;
    out.world_pos = in.pos;
    out.world_norm = in.norm;
    out.base_color = in.color;
    out.mat = in.mat;
    out.uv = in.uv;
    return out;
}

const PI: f32 = 3.14159265359;

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 0.0001);
}

fn geometry_schlick_ggx(n_dot_v: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return n_dot_v / max(n_dot_v * (1.0 - k) + k, 0.0001);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    return geometry_schlick_ggx(n_dot_v, roughness) * geometry_schlick_ggx(n_dot_l, roughness);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let c = clamp(1.0 - cos_theta, 0.0, 1.0);
    let c2 = c * c;
    return f0 + (vec3<f32>(1.0) - f0) * (c2 * c2 * c);
}

fn fresnel_schlick_roughness(cos_theta: f32, f0: vec3<f32>, roughness: f32) -> vec3<f32> {
    let c = clamp(1.0 - cos_theta, 0.0, 1.0);
    let c2 = c * c;
    let max_f = max(vec3<f32>(1.0 - roughness), f0);
    return f0 + (max_f - f0) * (c2 * c2 * c);
}

fn eval_studio_ibl(dir: vec3<f32>, roughness: f32, preset: u32) -> vec3<f32> {
    let up = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
    let sharpness = mix(96.0, 4.0, roughness * roughness);

    if (preset == 1u) {
        // Sunset HDRI: plum ground, coral-amber horizon, indigo zenith + low golden sun
        let ground = vec3<f32>(0.09, 0.06, 0.08);
        let horizon = vec3<f32>(0.68, 0.32, 0.20);
        let sky = vec3<f32>(0.16, 0.20, 0.38);
        var env = mix(ground, horizon, smoothstep(0.0, 0.48, up));
        env = mix(env, sky, smoothstep(0.48, 1.0, up));
        let sun_dir = normalize(vec3<f32>(0.80, 0.22, 0.55));
        let sun_spec = pow(max(dot(dir, sun_dir), 0.0), sharpness * 1.1) * mix(3.2, 0.45, roughness);
        return env + vec3<f32>(1.0, 0.62, 0.28) * sun_spec;
    }
    if (preset == 2u) {
        // Night HDRI: obsidian ground, midnight navy horizon, deep sky + crisp moonlight & cyan rim
        let ground = vec3<f32>(0.025, 0.03, 0.045);
        let horizon = vec3<f32>(0.07, 0.11, 0.19);
        let sky = vec3<f32>(0.04, 0.06, 0.13);
        var env = mix(ground, horizon, smoothstep(0.0, 0.48, up));
        env = mix(env, sky, smoothstep(0.48, 1.0, up));
        let moon_dir = normalize(vec3<f32>(-0.45, 0.78, 0.42));
        let neon_dir = normalize(vec3<f32>(0.82, 0.18, -0.54));
        let moon_spec = pow(max(dot(dir, moon_dir), 0.0), sharpness) * mix(1.9, 0.25, roughness);
        let neon_spec = pow(max(dot(dir, neon_dir), 0.0), sharpness * 0.5) * mix(1.1, 0.18, roughness);
        return env + vec3<f32>(0.76, 0.86, 1.0) * moon_spec + vec3<f32>(0.24, 0.84, 0.96) * neon_spec;
    }
    if (preset == 3u) {
        // Clay Cyclorama HDRI: soft neutral studio dome for sculpt/form inspection
        let ground = vec3<f32>(0.18, 0.17, 0.16);
        let horizon = vec3<f32>(0.38, 0.37, 0.35);
        let sky = vec3<f32>(0.54, 0.53, 0.50);
        var env = mix(ground, horizon, smoothstep(0.0, 0.50, up));
        env = mix(env, sky, smoothstep(0.50, 1.0, up));
        let dome_dir = normalize(vec3<f32>(0.25, 0.94, 0.22));
        let dome_spec = pow(max(dot(dir, dome_dir), 0.0), sharpness * 0.4) * mix(1.2, 0.25, roughness);
        return env + vec3<f32>(0.96, 0.94, 0.90) * dome_spec;
    }

    // Preset 0: Studio Softbox HDRI
    let ground = vec3<f32>(0.08, 0.085, 0.095);
    let horizon = vec3<f32>(0.24, 0.26, 0.30);
    let sky = vec3<f32>(0.42, 0.48, 0.58);
    var env = mix(ground, horizon, smoothstep(0.0, 0.48, up));
    env = mix(env, sky, smoothstep(0.48, 1.0, up));

    let softbox_dir = normalize(vec3<f32>(0.35, 0.88, 0.30));
    let strip_dir = normalize(vec3<f32>(-0.78, 0.35, -0.52));
    let box_spec = pow(max(dot(dir, softbox_dir), 0.0), sharpness) * mix(2.4, 0.35, roughness);
    let strip_spec = pow(max(dot(dir, strip_dir), 0.0), sharpness * 0.65) * mix(1.3, 0.20, roughness);
    return env + vec3<f32>(1.0, 0.97, 0.92) * box_spec + vec3<f32>(0.72, 0.84, 1.0) * strip_spec;
}

fn eval_light(
    n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, radiance: vec3<f32>,
    albedo: vec3<f32>, metallic: f32, roughness: f32, f0: vec3<f32>
) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0001) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);

    let ndf = distribution_ggx(n_dot_h, roughness);
    let geom = geometry_smith(n_dot_v, n_dot_l, roughness);
    let fres = fresnel_schlick(h_dot_v, f0);

    let spec = (ndf * geom * fres) / max(4.0 * n_dot_v * n_dot_l, 0.001);
    let kd = (vec3<f32>(1.0) - fres) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * radiance * n_dot_l;
}

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn finalize_color(linear_hdr: vec3<f32>) -> vec3<f32> {
    var hdr = linear_hdr * u.env_params.x;
    if (u.comp_b.w > 0.5) {
        let bloom_amt = u.comp_a.x;
        let luma_hdr = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let glow_boost = max(luma_hdr - 0.75, 0.0) * bloom_amt;
        hdr = hdr + hdr * glow_boost * 0.65;
    }
    var mapped = aces_filmic(hdr);
    if (u.comp_b.w > 0.5) {
        let contrast = u.comp_a.y;
        let sat = u.comp_a.z;
        mapped = clamp((mapped - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
        let luma = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
        mapped = clamp(mix(vec3<f32>(luma), mapped, sat), vec3<f32>(0.0), vec3<f32>(1.0));
        mapped = clamp(mapped * u.comp_b.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (u.flags.y == 1u) {
        return mapped;
    }
    return pow(mapped, vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // Sample 2D texture atlas in uniform control flow (serves both PBR meshes and custom VFX textures/flipbooks)
    let is_vfx_tex = in.uv.x < -3.5;
    let atlas_uv = select(in.uv, vec2<f32>(-in.uv.x - 4.0, in.uv.y), is_vfx_tex);
    let tex_sample = textureSample(albedo_tex, albedo_sampler, clamp(atlas_uv, vec2<f32>(0.0), vec2<f32>(1.0)));

    // v5.3.0 Custom RGBA Texture / Flipbook Spritesheet Particle Pass (encoded via uv.x < -3.5)
    if (is_vfx_tex) {
        let light_em = clamp(in.mat.x, 0.0, 1.0);
        let opacity = clamp(in.mat.y, 0.0, 1.0);
        let brightness = max(in.mat.z, 0.1);
        let lum = max(tex_sample.r, max(tex_sample.g, tex_sample.b));
        let eff_alpha = mix(tex_sample.a, lum * tex_sample.a, light_em * 0.85) * opacity;
        if (eff_alpha < 0.04) {
            discard;
        }
        let lin_col = pow(clamp(tex_sample.rgb * in.base_color, vec3<f32>(0.01), vec3<f32>(1.0)), vec3<f32>(2.2));
        let hdr_col = lin_col * (0.70 + brightness * (0.45 + light_em * 0.90));
        return vec4<f32>(finalize_color(hdr_col), clamp(eff_alpha, 0.0, 1.0));
    }

    // v5.2.0 VFX Procedural Flipbook Billboard Particle Pass (encoded via uv.x in [-3.5, -1.5])
    if (in.uv.x < -1.5) {
        let lu = clamp(-in.uv.x - 2.0, 0.0, 1.0);
        let lv = clamp(in.uv.y, 0.0, 1.0);
        let p = vec2<f32>(lu * 2.0 - 1.0, lv * 2.0 - 1.0);
        let r = length(p);
        let style = u32(in.mat.x + 0.5);
        let phase = in.mat.y;
        let glow_alpha = in.mat.z;
        var mask = 0.0;

        if (style == 1u) {
            // Fireball animated flipbook
            let ang = atan2(p.y, p.x);
            let turb = 0.16 * sin(ang * 5.0 + phase * 12.56) + 0.10 * cos(ang * 3.0 - phase * 18.84);
            mask = smoothstep(0.95 + turb, 0.12, r);
        } else if (style == 2u) {
            // Smoke puff animated flipbook
            let c1 = length(p - vec2<f32>(0.18 * cos(phase * 6.28), 0.14 * sin(phase * 6.28)));
            let c2 = length(p + vec2<f32>(0.16 * sin(phase * 6.28), 0.12 * cos(phase * 6.28)));
            mask = max(smoothstep(0.82, 0.15, c1), smoothstep(0.76, 0.2, c2)) * 0.85;
        } else if (style == 3u) {
            // Spark star 4-point flare
            let star = exp(-abs(p.x) * 7.5 - abs(p.y) * 1.4) + exp(-abs(p.y) * 7.5 - abs(p.x) * 1.4);
            let core = smoothstep(0.45, 0.0, r);
            mask = clamp(star * 0.65 + core, 0.0, 1.0);
        } else if (style == 4u) {
            // Energy shockwave ring
            let ring_r = 0.35 + 0.45 * phase;
            mask = smoothstep(0.20, 0.02, abs(r - ring_r)) * smoothstep(1.0, 0.72, r);
        } else if (style == 5u) {
            // Electric bolt / slash arc
            let arc = abs(p.y - 0.28 * sin(p.x * 5.5 + phase * 18.84));
            mask = smoothstep(0.22, 0.02, arc) * smoothstep(1.0, 0.3, abs(p.x));
        } else {
            // Soft radial glow orb
            mask = smoothstep(1.0, 0.05, r);
            mask = mask * mask;
        }

        let alpha = clamp(mask * min(glow_alpha, 1.0), 0.0, 1.0);
        if (alpha < 0.06) {
            discard;
        }
        let lin_col = pow(clamp(in.base_color, vec3<f32>(0.02), vec3<f32>(1.0)), vec3<f32>(2.2));
        let hdr_col = lin_col * (0.85 + glow_alpha * 1.35) * (0.65 + mask * 0.75);
        return vec4<f32>(finalize_color(hdr_col), alpha);
    }

    let n = normalize(in.world_norm + vec3<f32>(0.0, 0.00001, 0.0));
    let v = normalize(u.eye.xyz - in.world_pos + vec3<f32>(0.0, 0.0, 0.00001));
    let mode = u.flags.x;
    let highlight = in.mat.z;

    // Mode 2: Dark Wireframe Core
    if (mode == 2u) {
        return vec4<f32>(0.05, 0.055, 0.065, 1.0);
    }

    // Mode 1: MatCap Sculpt Clay (Warm Blender/ZBrush Studio Terracotta)
    if (mode == 1u) {
        let l1 = normalize(vec3<f32>(0.55, 0.80, 0.65));
        let l2 = normalize(vec3<f32>(-0.70, 0.25, -0.50));
        let ndl = max(dot(n, l1), 0.0);
        let ndl2 = max(dot(n, l2), 0.0);
        let rim = pow(1.0 - max(dot(n, v), 0.0), 2.8);
        let h = normalize(l1 + v);
        let spec = pow(max(dot(n, h), 0.0), 28.0) * 0.28;
        let clay = vec3<f32>(0.56, 0.25, 0.17);
        var col = clay * (0.24 + ndl * 0.92 + ndl2 * 0.24) + vec3<f32>(0.95, 0.80, 0.72) * (spec + rim * 0.22);
        col = mix(col, vec3<f32>(1.0, 0.56, 0.14), highlight * 0.55);
        return vec4<f32>(finalize_color(col), 1.0);
    }

    // Mode 3: X-Ray Translucent Fresnel
    if (mode == 3u) {
        let rim = pow(1.0 - abs(dot(n, v)), 1.6);
        var col = mix(in.base_color * 0.45, vec3<f32>(0.88, 0.94, 1.0), rim * 0.78);
        col = mix(col, vec3<f32>(1.0, 0.58, 0.14), highlight * 0.65);
        return vec4<f32>(finalize_color(col), 0.36 + rim * 0.38);
    }

    // Mode 0: True Cook-Torrance GGX PBR + Procedural Studio IBL + 2D Albedo Atlas + Ground Contact AO
    var base_srgb = in.base_color;
    if (in.uv.x >= 0.0) {
        base_srgb = base_srgb * tex_sample.rgb;
    }
    let albedo = pow(clamp(base_srgb, vec3<f32>(0.01), vec3<f32>(1.0)), vec3<f32>(2.2));
    let metallic = clamp(in.mat.x, 0.0, 1.0);
    let roughness = clamp(in.mat.y, 0.05, 1.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Evaluate up to 4 dynamic scene lights (1=Sun, 2=Point, 3=Spot, 4=Area)
    var lo = vec3<f32>(0.0);
    for (var li: u32 = 0u; li < 4u; li = li + 1u) {
        let lp = u.light_pos_type[li];
        let lc = u.light_col_int[li];
        let kind = lp.w;
        if (kind < 0.5 || lc.w <= 0.001) {
            continue;
        }
        if (kind < 1.5) {
            // Directional Sun light
            let l_dir = normalize(lp.xyz + vec3<f32>(0.0, 0.0001, 0.0));
            lo = lo + eval_light(n, v, l_dir, lc.rgb * lc.w, albedo, metallic, roughness, f0);
        } else if (kind < 2.5) {
            // Point light with smooth inverse-square attenuation
            let diff = lp.xyz - in.world_pos;
            let dist = max(length(diff), 0.2);
            let l_dir = diff / dist;
            let att = 1.0 / (1.0 + 0.09 * dist + 0.032 * dist * dist);
            lo = lo + eval_light(n, v, l_dir, lc.rgb * lc.w * att * 2.4, albedo, metallic, roughness, f0);
        } else if (kind < 3.5) {
            // Spot light aimed toward scene center (0, 0.3, 0)
            let diff = lp.xyz - in.world_pos;
            let dist = max(length(diff), 0.2);
            let l_dir = diff / dist;
            let spot_aim = normalize(vec3<f32>(0.0, 0.3, 0.0) - lp.xyz);
            let cone = smoothstep(0.55, 0.92, dot(-l_dir, spot_aim));
            let att = cone / (1.0 + 0.06 * dist + 0.022 * dist * dist);
            lo = lo + eval_light(n, v, l_dir, lc.rgb * lc.w * att * 3.0, albedo, metallic, roughness, f0);
        } else {
            // Softbox Area light with gentle distance falloff
            let diff = lp.xyz - in.world_pos;
            let dist = max(length(diff), 0.35);
            let l_dir = diff / dist;
            let att = 1.0 / (1.0 + 0.045 * dist * dist);
            let soft_rough = clamp(roughness + 0.12, 0.12, 1.0);
            lo = lo + eval_light(n, v, l_dir, lc.rgb * lc.w * att * 1.9, albedo, metallic, soft_rough, f0);
        }
    }

    // Procedural Studio HDRI IBL (diffuse irradiance + glossy reflection)
    let env_preset = u.flags.z;
    let r_dir = reflect(-v, n);
    let n_dot_v = max(dot(n, v), 0.001);
    let f_ibl = fresnel_schlick_roughness(n_dot_v, f0, roughness);
    let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
    let irradiance = eval_studio_ibl(n, 0.95, env_preset);
    let prefiltered = eval_studio_ibl(r_dir, roughness, env_preset);

    // Analytical studio ground-plane contact AO
    let height_ao = mix(0.58, 1.0, smoothstep(-0.05, 0.85, in.world_pos.y));
    let normal_ao = mix(0.74, 1.0, clamp(n.y * 0.5 + 0.5, 0.0, 1.0));
    let ao = mix(1.0, height_ao * normal_ao, u.env_params.z);

    let ambient = (kd_ibl * irradiance * albedo + f_ibl * prefiltered) * u.env_params.y * ao;
    var color = ambient + lo;

    // Selected Face Blender-Orange Highlight
    color = mix(color, vec3<f32>(1.25, 0.55, 0.12), highlight * 0.55);
    return vec4<f32>(finalize_color(color), 1.0);
}
"#;

pub const LINE_SHADER_WGSL: &str = r#"
struct FrameUniforms {
    vp: mat4x4<f32>,
    eye: vec4<f32>,
    flags: vec4<u32>,
    env_params: vec4<f32>,
    light_pos_type: array<vec4<f32>, 4>,
    light_col_int: array<vec4<f32>, 4>,
    comp_a: vec4<f32>,
    comp_b: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: FrameUniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec3<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) world_pos: vec3<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    var cp = u.vp * vec4<f32>(in.pos, 1.0);
    cp.z = cp.z * 0.5 + cp.w * 0.5;
    out.clip_pos = cp;
    out.color = in.color;
    out.world_pos = in.pos;
    return out;
}

@fragment
fn fs_line(in: VsOut) -> @location(0) vec4<f32> {
    var col = in.color;
    if (u.flags.y == 1u) {
        col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
    }
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_grid(in: VsOut) -> @location(0) vec4<f32> {
    let dist = length(in.world_pos.xz);
    let fade = 1.0 - smoothstep(10.0, 26.0, dist);
    var col = in.color;
    if (u.flags.y == 1u) {
        col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
    }
    return vec4<f32>(col, fade * 0.90);
}
"#;

pub const GIZMO_SOLID_SHADER_WGSL: &str = r#"
struct FrameUniforms {
    vp: mat4x4<f32>,
    eye: vec4<f32>,
    flags: vec4<u32>,
    env_params: vec4<f32>,
    light_pos_type: array<vec4<f32>, 4>,
    light_col_int: array<vec4<f32>, 4>,
    comp_a: vec4<f32>,
    comp_b: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: FrameUniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    var cp = u.vp * vec4<f32>(in.pos, 1.0);
    let gl_z = cp.z * 0.5 + cp.w * 0.5;
    let ndc_z = clamp(gl_z / max(abs(cp.w), 0.0001), 0.0, 1.0);
    cp.z = (0.0002 + ndc_z * 0.012) * cp.w;
    out.clip_pos = cp;
    out.world_pos = in.pos;
    out.world_n = in.normal;
    out.color = in.color;
    return out;
}

@fragment
fn fs_gizmo(in: VsOut) -> @location(0) vec4<f32> {
    let v = normalize(u.eye.xyz - in.world_pos);
    let n_len = length(in.world_n);
    let n = select(v, in.world_n / n_len, n_len > 0.0001);
    let n_facing = select(-n, n, dot(n, v) >= 0.0);
    let key_dir = normalize(v * 0.72 + vec3<f32>(0.35, 0.62, 0.25));
    let diff = max(dot(n_facing, key_dir), 0.0);
    let h = normalize(key_dir + v);
    let spec = pow(max(dot(n_facing, h), 0.0), 28.0) * 0.28;
    let shade = 0.58 + 0.42 * diff;
    var col = in.color.rgb * shade + vec3<f32>(spec);
    if (u.flags.y == 1u) {
        col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
    } else {
        col = clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec4<f32>(col, in.color.a);
}
"#;

pub struct WgpuRenderer {
    #[allow(dead_code)]
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    uniform_buf: wgpu::Buffer,
    uniform_bgl: wgpu::BindGroupLayout,
    albedo_tex: wgpu::Texture,
    albedo_sampler: wgpu::Sampler,
    atlas_w: u32,
    atlas_h: u32,
    uniform_bg: wgpu::BindGroup,

    pbr_solid_pipeline: wgpu::RenderPipeline,
    pbr_xray_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    line_depth_pipeline: wgpu::RenderPipeline,
    line_overlay_pipeline: wgpu::RenderPipeline,
    gizmo_depth_pipeline: wgpu::RenderPipeline,
    gizmo_solid_pipeline: wgpu::RenderPipeline,

    grid_buf: wgpu::Buffer,
    grid_vert_count: u32,
    mesh_buf: Option<wgpu::Buffer>,
    mesh_vert_count: u32,
    wire_buf: Option<wgpu::Buffer>,
    wire_vert_count: u32,
    sel_buf: Option<wgpu::Buffer>,
    sel_vert_count: u32,
    edit_pts_buf: Option<wgpu::Buffer>,
    edit_pts_vert_count: u32,
    gizmo_buf: Option<wgpu::Buffer>,
    gizmo_vert_count: u32,
    gizmo_solid_buf: Option<wgpu::Buffer>,
    gizmo_solid_cap: usize,
    gizmo_solid_vert_count: u32,
    pub last_gizmo_generation: u64,

    pub last_generation: u64,
    pub backend_label: String,
    is_srgb_surface: bool,
    native_window: *mut c_void,
}

unsafe impl Send for WgpuRenderer {}

impl Drop for WgpuRenderer {
    fn drop(&mut self) {
        // Surface is dropped before native_window is released? Wait: Rust drops fields in declaration order!
        // `surface` is declared BEFORE `native_window`, and `Drop::drop` runs BEFORE fields drop.
        // So we only release `native_window` via a dedicated wrapper field declared LAST!
        let _ = self.native_window;
    }
}

/// Separate field guard that releases ANativeWindow AFTER wgpu::Surface has been dropped.
struct NativeWindowGuard(*mut c_void);
unsafe impl Send for NativeWindowGuard {}
impl Drop for NativeWindowGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "android")]
        if !self.0.is_null() {
            unsafe { ANativeWindow_release(self.0); }
        }
    }
}

pub struct WgpuRendererHost {
    pub renderer: WgpuRenderer,
    _window_guard: NativeWindowGuard, // Declared AFTER renderer so Surface drops FIRST!
}

impl WgpuRendererHost {
    pub fn create(native_window: *mut c_void, width: u32, height: u32) -> Result<Self, String> {
        let guard = NativeWindowGuard(native_window);
        let non_null = NonNull::new(native_window).ok_or_else(|| "Null ANativeWindow".to_string())?;
        let w = width.max(1);
        let h = height.max(1);

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });

        let raw_win = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(non_null));
        let raw_disp = RawDisplayHandle::Android(AndroidDisplayHandle::new());

        let surface = unsafe {
            instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: raw_disp,
                    raw_window_handle: raw_win,
                })
                .map_err(|e| format!("wgpu create_surface failed: {:?}", e))?
        };

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "No compatible wgpu Vulkan/GLES adapter".to_string())?;

        let info = adapter.get_info();
        let backend_label = format!("wgpu • {:?} • {}", info.backend, info.name);

        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("ForgeMeshDevice"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("wgpu request_device failed: {:?}", e))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let is_srgb_surface = format.is_srgb();

        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, w, h);

        let init_uniform = FrameUniforms {
            vp: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
            eye: [0.0, 2.0, 5.0, 1.0],
            flags: [0, if is_srgb_surface { 1 } else { 0 }, 0, 0],
            env_params: [1.10, 0.92, 0.85, 0.0],
            light_pos_type: [[0.0; 4]; 4],
            light_col_int: [[0.0; 4]; 4],
            comp_a: [0.25, 1.0, 1.0, 0.0],
            comp_b: [1.0, 1.0, 1.0, 0.0],
        };
        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("FrameUniforms"),
            contents: bytemuck::bytes_of(&init_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("FrameUniformBGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let albedo_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("AlbedoAtlasSampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let (albedo_tex, uniform_bg) = create_atlas_texture_and_bg(
            &device, &queue, &uniform_bgl, &uniform_buf, &albedo_sampler,
            &[255, 255, 255, 255], 1, 1,
        );

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ForgeMeshPipelineLayout"),
            bind_group_layouts: &[&uniform_bgl],
            push_constant_ranges: &[],
        });

        let pbr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PbrShader"),
            source: wgpu::ShaderSource::Wgsl(PBR_SHADER_WGSL.into()),
        });
        let line_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("LineShader"),
            source: wgpu::ShaderSource::Wgsl(LINE_SHADER_WGSL.into()),
        });

        let pbr_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<PbrVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 36, shader_location: 3 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 48, shader_location: 4 },
            ],
        };

        let line_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            ],
        };

        let pbr_solid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PbrSolidPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &pbr_shader,
                entry_point: Some("vs_main"),
                buffers: &[pbr_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &pbr_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let pbr_xray_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PbrXrayPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &pbr_shader,
                entry_point: Some("vs_main"),
                buffers: &[pbr_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &pbr_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GridPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &line_shader,
                entry_point: Some("vs_main"),
                buffers: &[line_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &line_shader,
                entry_point: Some("fs_grid"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let line_depth_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("LineDepthPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &line_shader,
                entry_point: Some("vs_main"),
                buffers: &[line_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &line_shader,
                entry_point: Some("fs_line"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let line_overlay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("LineOverlayPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &line_shader,
                entry_point: Some("vs_main"),
                buffers: &[line_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &line_shader,
                entry_point: Some("fs_line"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let gizmo_solid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GizmoSolidShader"),
            source: wgpu::ShaderSource::Wgsl(GIZMO_SOLID_SHADER_WGSL.into()),
        });
        let gizmo_solid_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GizmoSolidVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x3 },
                wgpu::VertexAttribute { offset: 12, shader_location: 1, format: wgpu::VertexFormat::Float32x3 },
                wgpu::VertexAttribute { offset: 24, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
            ],
        };
        let gizmo_depth_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GizmoDepthPrepassPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &gizmo_solid_shader,
                entry_point: Some("vs_main"),
                buffers: &[gizmo_solid_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &gizmo_solid_shader,
                entry_point: Some("fs_gizmo"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let gizmo_solid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GizmoSolidPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &gizmo_solid_shader,
                entry_point: Some("vs_main"),
                buffers: &[gizmo_solid_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &gizmo_solid_shader,
                entry_point: Some("fs_gizmo"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let grid_verts = build_studio_grid();
        let grid_vert_count = grid_verts.len() as u32;
        let grid_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("StudioGridVBO"),
            contents: bytemuck::cast_slice(&grid_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let renderer = WgpuRenderer {
            instance,
            surface,
            device,
            queue,
            config,
            depth_view,
            uniform_buf,
            uniform_bgl,
            albedo_tex,
            albedo_sampler,
            atlas_w: 1,
            atlas_h: 1,
            uniform_bg,
            pbr_solid_pipeline,
            pbr_xray_pipeline,
            grid_pipeline,
            line_depth_pipeline,
            line_overlay_pipeline,
            gizmo_depth_pipeline,
            gizmo_solid_pipeline,
            grid_buf,
            grid_vert_count,
            mesh_buf: None,
            mesh_vert_count: 0,
            wire_buf: None,
            wire_vert_count: 0,
            sel_buf: None,
            sel_vert_count: 0,
            edit_pts_buf: None,
            edit_pts_vert_count: 0,
            gizmo_buf: None,
            gizmo_vert_count: 0,
            gizmo_solid_buf: None,
            gizmo_solid_cap: 0,
            gizmo_solid_vert_count: 0,
            last_gizmo_generation: 0,
            last_generation: 0,
            backend_label,
            is_srgb_surface,
            native_window,
        };

        Ok(Self {
            renderer,
            _window_guard: guard,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.renderer.config.width == w && self.renderer.config.height == h {
            return;
        }
        self.renderer.config.width = w;
        self.renderer.config.height = h;
        self.renderer.surface.configure(&self.renderer.device, &self.renderer.config);
        self.renderer.depth_view = create_depth_view(&self.renderer.device, w, h);
    }

    pub fn upload_geometry(
        &mut self,
        generation: u64,
        mesh_f32: &[f32],
        wire_f32: &[f32],
        sel_f32: &[f32],
        edit_pts_f32: &[f32],
        gizmo_f32: &[f32],
        gizmo_solid_f32: &[f32],
        atlas_rgba: &[u8],
        atlas_w: u32,
        atlas_h: u32,
    ) {
        let r = &mut self.renderer;
        r.last_generation = generation;

        if atlas_w > 0 && atlas_h > 0 && atlas_rgba.len() == (atlas_w as usize * atlas_h as usize * 4) {
            if r.atlas_w == atlas_w && r.atlas_h == atlas_h {
                r.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &r.albedo_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    atlas_rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * atlas_w),
                        rows_per_image: Some(atlas_h),
                    },
                    wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
                );
            } else {
                let (tex, bg) = create_atlas_texture_and_bg(
                    &r.device, &r.queue, &r.uniform_bgl, &r.uniform_buf, &r.albedo_sampler,
                    atlas_rgba, atlas_w, atlas_h,
                );
                r.albedo_tex = tex;
                r.uniform_bg = bg;
                r.atlas_w = atlas_w;
                r.atlas_h = atlas_h;
            }
        }

        r.mesh_vert_count = (mesh_f32.len() / 14) as u32;
        r.mesh_buf = if r.mesh_vert_count > 0 {
            Some(r.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("MeshVBO"),
                contents: bytemuck::cast_slice(mesh_f32),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        r.wire_vert_count = (wire_f32.len() / 6) as u32;
        r.wire_buf = if r.wire_vert_count > 0 {
            Some(r.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("WireVBO"),
                contents: bytemuck::cast_slice(wire_f32),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        r.sel_vert_count = (sel_f32.len() / 6) as u32;
        r.sel_buf = if r.sel_vert_count > 0 {
            Some(r.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("SelOverlayVBO"),
                contents: bytemuck::cast_slice(sel_f32),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        // Expand Edit-Mode points into crisp 3D diamond crosshair markers (works on all Vulkan GPUs!)
        let pt_lines = expand_points_to_crosshairs(edit_pts_f32, 0.045);
        r.edit_pts_vert_count = pt_lines.len() as u32;
        r.edit_pts_buf = if r.edit_pts_vert_count > 0 {
            Some(r.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("EditPointsVBO"),
                contents: bytemuck::cast_slice(&pt_lines),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        r.gizmo_vert_count = (gizmo_f32.len() / 6) as u32;
        r.gizmo_buf = if r.gizmo_vert_count > 0 {
            Some(r.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("GizmoVBO"),
                contents: bytemuck::cast_slice(gizmo_f32),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        self.upload_gizmo_solid(generation, gizmo_solid_f32);
    }

    pub fn upload_gizmo_solid(&mut self, gizmo_gen: u64, gizmo_solid_f32: &[f32]) {
        let r = &mut self.renderer;
        r.last_gizmo_generation = gizmo_gen;
        r.gizmo_solid_vert_count = (gizmo_solid_f32.len() / 10) as u32;
        if r.gizmo_solid_vert_count == 0 {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(gizmo_solid_f32);
        if r.gizmo_solid_buf.is_none() || bytes.len() > r.gizmo_solid_cap {
            let new_cap = bytes.len().max(65536).next_power_of_two();
            let buf = r.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("GizmoSolidVBO"),
                size: new_cap as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            r.queue.write_buffer(&buf, 0, bytes);
            r.gizmo_solid_buf = Some(buf);
            r.gizmo_solid_cap = new_cap;
        } else if let Some(ref buf) = r.gizmo_solid_buf {
            r.queue.write_buffer(buf, 0, bytes);
        }
    }

    pub fn render(
        &mut self,
        vp: [[f32; 4]; 4],
        eye: [f32; 3],
        shading_mode: i32,
        show_wire_overlay: bool,
        show_grid: bool,
        env_preset: u32,
        env_params: [f32; 4],
        light_pos_type: [[f32; 4]; 4],
        light_col_int: [[f32; 4]; 4],
        comp_a: [f32; 4],
        comp_b: [f32; 4],
    ) -> i32 {
        let r = &mut self.renderer;
        let frame = match r.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                r.surface.configure(&r.device, &r.config);
                return 0;
            }
            Err(_) => return 0,
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uniforms = FrameUniforms {
            vp,
            eye: [eye[0], eye[1], eye[2], 1.0],
            flags: [shading_mode.clamp(0, 3) as u32, if r.is_srgb_surface { 1 } else { 0 }, env_preset.min(3), 0],
            env_params,
            light_pos_type,
            light_col_int,
            comp_a,
            comp_b,
        };
        r.queue.write_buffer(&r.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let mut encoder = r.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("ForgeMeshFrameEncoder"),
        });

        let (sr, sg, sb) = match env_preset {
            1 => (0.145, 0.105, 0.135), // Sunset twilight
            2 => (0.058, 0.072, 0.108), // Night studio
            3 => (0.172, 0.168, 0.160), // Clay cyclorama
            _ => (0.110, 0.115, 0.128), // Studio charcoal
        };
        let bg = if r.is_srgb_surface {
            wgpu::Color { r: (sr as f64).powf(2.2), g: (sg as f64).powf(2.2), b: (sb as f64).powf(2.2), a: 1.0 }
        } else {
            wgpu::Color { r: sr, g: sg, b: sb, a: 1.0 }
        };

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("MainStudioPass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(bg),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &r.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // 1. Studio Floor Grid
            if show_grid {
                pass.set_pipeline(&r.grid_pipeline);
                pass.set_bind_group(0, &r.uniform_bg, &[]);
                pass.set_vertex_buffer(0, r.grid_buf.slice(..));
                pass.draw(0..r.grid_vert_count, 0..1);
            }

            // 2. 3D Scene Meshes (Cook-Torrance PBR / MatCap / Wireframe Core / X-Ray)
            if let Some(ref mb) = r.mesh_buf {
                if r.mesh_vert_count > 0 {
                    if shading_mode == 3 {
                        pass.set_pipeline(&r.pbr_xray_pipeline);
                    } else {
                        pass.set_pipeline(&r.pbr_solid_pipeline);
                    }
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, mb.slice(..));
                    pass.draw(0..r.mesh_vert_count, 0..1);
                }
            }

            // 3. Full Wireframe Overlay (when enabled or in Wireframe shading mode)
            if (show_wire_overlay || shading_mode == 2) && r.wire_vert_count > 0 {
                if let Some(ref wb) = r.wire_buf {
                    pass.set_pipeline(&r.line_depth_pipeline);
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, wb.slice(..));
                    pass.draw(0..r.wire_vert_count, 0..1);
                }
            }

            // 4. Blender-Orange Selection & Cyan/Emerald Onion-Skin Wireframe Overlay
            if r.sel_vert_count > 0 {
                if let Some(ref sb) = r.sel_buf {
                    pass.set_pipeline(&r.line_depth_pipeline);
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, sb.slice(..));
                    pass.draw(0..r.sel_vert_count, 0..1);
                }
            }

            // 5. Edit-Mode Vertex Markers (depth-free so always visible)
            if r.edit_pts_vert_count > 0 {
                if let Some(ref eb) = r.edit_pts_buf {
                    pass.set_pipeline(&r.line_overlay_pipeline);
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, eb.slice(..));
                    pass.draw(0..r.edit_pts_vert_count, 0..1);
                }
            }

            // 6. 3D Line Overlay Gizmos (Knife preview, Octahedral Bones)
            if r.gizmo_vert_count > 0 {
                if let Some(ref gb) = r.gizmo_buf {
                    pass.set_pipeline(&r.line_overlay_pipeline);
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, gb.slice(..));
                    pass.draw(0..r.gizmo_vert_count, 0..1);
                }
            }

            // 7. Shaded Semi-Transparent 3D Solid Transform Gizmos (single-pass depth pre-pass + alpha pass, zero flicker)
            if r.gizmo_solid_vert_count > 0 {
                if let Some(ref gsb) = r.gizmo_solid_buf {
                    pass.set_pipeline(&r.gizmo_depth_pipeline);
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, gsb.slice(..));
                    pass.draw(0..r.gizmo_solid_vert_count, 0..1);

                    pass.set_pipeline(&r.gizmo_solid_pipeline);
                    pass.set_bind_group(0, &r.uniform_bg, &[]);
                    pass.set_vertex_buffer(0, gsb.slice(..));
                    pass.draw(0..r.gizmo_solid_vert_count, 0..1);
                }
            }
        }

        r.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        1
    }

    pub fn aspect(&self) -> f32 {
        (self.renderer.config.width.max(1) as f32) / (self.renderer.config.height.max(1) as f32)
    }
}

fn create_atlas_texture_and_bg(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    uniform_bgl: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let w = width.max(1);
    let h = height.max(1);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("AlbedoAtlasTex"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if rgba.len() == (w as usize * h as usize * 4) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("FrameUniformBG"),
        layout: uniform_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (tex, bg)
}

fn create_depth_view(device: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Depth32Float"),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn build_studio_grid() -> Vec<LineVertex> {
    let mut out = Vec::new();
    let half = 24;
    for i in -half..=half {
        let f = i as f32;
        if i == 0 { continue; }
        let major = i % 5 == 0;
        let col = if major { [0.34, 0.36, 0.40] } else { [0.22, 0.23, 0.26] };
        out.push(LineVertex { pos: [f, 0.0, -(half as f32)], color: col });
        out.push(LineVertex { pos: [f, 0.0, half as f32], color: col });
        out.push(LineVertex { pos: [-(half as f32), 0.0, f], color: col });
        out.push(LineVertex { pos: [half as f32, 0.0, f], color: col });
    }
    // Red X axis
    out.push(LineVertex { pos: [-(half as f32), 0.002, 0.0], color: [0.85, 0.25, 0.27] });
    out.push(LineVertex { pos: [half as f32, 0.002, 0.0], color: [0.85, 0.25, 0.27] });
    // Blue Z axis
    out.push(LineVertex { pos: [0.0, 0.002, -(half as f32)], color: [0.24, 0.48, 0.90] });
    out.push(LineVertex { pos: [0.0, 0.002, half as f32], color: [0.24, 0.48, 0.90] });
    out
}

fn expand_points_to_crosshairs(pts: &[f32], r: f32) -> Vec<LineVertex> {
    let mut out = Vec::with_capacity(pts.len());
    for chunk in pts.chunks_exact(6) {
        let (x, y, z) = (chunk[0], chunk[1], chunk[2]);
        let col = [chunk[3], chunk[4], chunk[5]];
        out.push(LineVertex { pos: [x - r, y, z], color: col });
        out.push(LineVertex { pos: [x + r, y, z], color: col });
        out.push(LineVertex { pos: [x, y - r, z], color: col });
        out.push(LineVertex { pos: [x, y + r, z], color: col });
        out.push(LineVertex { pos: [x, y, z - r], color: col });
        out.push(LineVertex { pos: [x, y, z + r], color: col });
    }
    out
}

#[cfg(test)]
mod wgpu_shader_tests {
    use super::*;

    #[test]
    fn validate_wgsl_pbr_and_line_shaders() {
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        for (name, src) in [("PBR_SHADER_WGSL", PBR_SHADER_WGSL), ("LINE_SHADER_WGSL", LINE_SHADER_WGSL), ("GIZMO_SOLID_SHADER_WGSL", GIZMO_SOLID_SHADER_WGSL)] {
            let module = naga::front::wgsl::parse_str(src)
                .unwrap_or_else(|e| panic!("WGSL parse failed in {}: {}", name, e.emit_to_string(src)));
            validator
                .validate(&module)
                .unwrap_or_else(|e| panic!("WGSL validation failed in {}: {:?}", name, e));
        }
        assert_eq!(std::mem::size_of::<PbrVertex>(), 56);
        assert_eq!(std::mem::size_of::<LineVertex>(), 24);
        assert_eq!(std::mem::size_of::<GizmoSolidVertex>(), 40);
        assert_eq!(std::mem::size_of::<FrameUniforms>(), 272);
    }
}
