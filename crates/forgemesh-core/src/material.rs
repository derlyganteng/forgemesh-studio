//! PBR Materials, Blender-grade Texture Settings, 11 Procedural Texture Nodes,
//! Image Operations, 2D UV Texture Canvas, and 3D Vertex/UV Painting tools.

use crate::math::{Color, Vec2, Vec3};
use crate::mesh::Mesh;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProceduralShader {
    Solid,
    Checker,
    Brick,
    Marble,
    Wood,
    Carbon,
}

impl ProceduralShader {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Checker => "Checker",
            Self::Brick => "Brick",
            Self::Marble => "Marble",
            Self::Wood => "Wood",
            Self::Carbon => "Carbon",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Solid => Self::Checker,
            Self::Checker => Self::Brick,
            Self::Brick => Self::Marble,
            Self::Marble => Self::Wood,
            Self::Wood => Self::Carbon,
            Self::Carbon => Self::Solid,
        }
    }

    pub fn sample(
        self,
        p: Vec3,
        uv: Vec2,
        scale: f32,
        base: Color,
        rough: f32,
        met: f32,
    ) -> (Color, f32, f32) {
        let s = scale.clamp(0.5, 24.0);
        match self {
            Self::Solid => (base, rough, met),
            Self::Checker => {
                let u = ((p.x + uv.x) * s).floor() as i32;
                let v = ((p.y + p.z + uv.y) * s).floor() as i32;
                if ((u + v) & 1) == 0 {
                    (Color::rgb((base.r * 1.15).min(1.0), (base.g * 1.15).min(1.0), (base.b * 1.15).min(1.0)), (rough * 0.85).max(0.05), met)
                } else {
                    (Color::rgb(base.r * 0.32, base.g * 0.34, base.b * 0.38), (rough * 1.15).min(1.0), met)
                }
            }
            Self::Brick => {
                let row = (p.y * s * 1.2).floor();
                let x_off = if (row as i32 & 1) == 0 { 0.0 } else { 0.5 };
                let fx = ((p.x + p.z) * s * 0.65 + x_off).fract().abs();
                let fy = (p.y * s * 1.2).fract().abs();
                let mortar = fx < 0.08 || fy < 0.11;
                if mortar {
                    (Color::rgb(0.68, 0.67, 0.64), 0.92, 0.0)
                } else {
                    let shade = 0.82 + 0.18 * ((row * 1.7 + (p.x * s).floor() * 3.1).sin().abs());
                    (Color::rgb((base.r * 1.05 * shade).min(1.0), base.g * 0.55 * shade, base.b * 0.45 * shade), 0.78, 0.02)
                }
            }
            Self::Marble => {
                let turb = (p.x * s * 1.5).sin() * 0.5 + (p.y * s * 2.3).cos() * 0.35 + (p.z * s * 3.1).sin() * 0.25;
                let vein = ((p.x * s + p.y * s * 0.6 + turb * 2.2).sin() * 0.5 + 0.5).powf(0.35);
                let c = Color::rgb(
                    (0.24 + 0.72 * vein) * (0.4 + 0.6 * base.r),
                    (0.25 + 0.71 * vein) * (0.4 + 0.6 * base.g),
                    (0.28 + 0.69 * vein) * (0.4 + 0.6 * base.b),
                );
                (c, 0.16, 0.05)
            }
            Self::Wood => {
                let rad = ((p.x * p.x + p.z * p.z).sqrt() * s * 2.0 + (p.y * s * 0.5).sin() * 0.8).sin() * 0.5 + 0.5;
                let c = Color::rgb(
                    0.34 + 0.36 * rad,
                    0.20 + 0.24 * rad,
                    0.10 + 0.12 * rad,
                );
                (c, 0.52 + 0.20 * (1.0 - rad), 0.02)
            }
            Self::Carbon => {
                let ix = (p.x * s * 2.5 + p.z * s * 2.5).floor() as i32;
                let iy = (p.y * s * 2.5).floor() as i32;
                let weave = ((ix + iy) & 1) == 0;
                if weave {
                    (Color::rgb(0.18, 0.20, 0.24), 0.24, 0.65)
                } else {
                    (Color::rgb(0.08, 0.09, 0.11), 0.44, 0.35)
                }
            }
        }
    }
}

// ============================================================================
// BLENDER TEXTURE SETTINGS & TOOLS (Categories 1, 2, 3, 5, 6, 7, 8, 9, 10)
// ============================================================================

/// 1. Texture Mapping & Tiling Wrap / Extension modes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureWrapMode {
    Repeat,
    Tile,
    Stretch,
    Clip,
    Extend,
    Mirror,
}

impl TextureWrapMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repeat => "repeat",
            Self::Tile => "tile",
            Self::Stretch => "stretch",
            Self::Clip => "clip",
            Self::Extend => "extend",
            Self::Mirror => "mirror",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "tile" => Self::Tile,
            "stretch" => Self::Stretch,
            "clip" => Self::Clip,
            "extend" | "clamp" => Self::Extend,
            "mirror" => Self::Mirror,
            _ => Self::Repeat,
        }
    }
}

/// 2. Texture Coordinates
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureCoordMode {
    Uv,
    Generated,
    Object,
    Camera,
    Window,
    Normal,
    Reflection,
    Position,
    Geometry,
}

impl TextureCoordMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uv => "uv",
            Self::Generated => "generated",
            Self::Object => "object",
            Self::Camera => "camera",
            Self::Window => "window",
            Self::Normal => "normal",
            Self::Reflection => "reflection",
            Self::Position => "position",
            Self::Geometry => "geometry",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "generated" => Self::Generated,
            "object" => Self::Object,
            "camera" => Self::Camera,
            "window" => Self::Window,
            "normal" => Self::Normal,
            "reflection" => Self::Reflection,
            "position" => Self::Position,
            "geometry" => Self::Geometry,
            _ => Self::Uv,
        }
    }
}

/// 3a. Image Texture Projection
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureProjection {
    Flat,
    Box,
    Sphere,
    Tube,
}

impl TextureProjection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Box => "box",
            Self::Sphere => "sphere",
            Self::Tube => "tube",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "box" => Self::Box,
            "sphere" => Self::Sphere,
            "tube" | "cylinder" => Self::Tube,
            _ => Self::Flat,
        }
    }
}

/// 3b. Image Texture Interpolation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureInterpolation {
    Linear,
    Closest,
    Cubic,
}

impl TextureInterpolation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Closest => "closest",
            Self::Cubic => "cubic",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "closest" | "nearest" => Self::Closest,
            "cubic" | "bicubic" => Self::Cubic,
            _ => Self::Linear,
        }
    }
}

/// 3c. Image Texture Color Space
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureColorSpace {
    Srgb,
    NonColor,
    Linear,
}

impl TextureColorSpace {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Srgb => "srgb",
            Self::NonColor => "non_color",
            Self::Linear => "linear",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "non_color" | "non-color" | "noncolor" => Self::NonColor,
            "linear" => Self::Linear,
            _ => Self::Srgb,
        }
    }
}

/// 5. Texture Filtering, Alpha, Compression
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureAlphaMode {
    Straight,
    Premultiplied,
    ChannelPacked,
    None,
}

impl TextureAlphaMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Premultiplied => "premultiplied",
            Self::ChannelPacked => "channel_packed",
            Self::None => "none",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "premultiplied" => Self::Premultiplied,
            "channel_packed" | "packed" => Self::ChannelPacked,
            "none" => Self::None,
            _ => Self::Straight,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureCompression {
    None,
    Etc2,
    Astc,
    Bc7,
}

impl TextureCompression {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Etc2 => "etc2",
            Self::Astc => "astc",
            Self::Bc7 => "bc7",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "etc2" => Self::Etc2,
            "astc" => Self::Astc,
            "bc7" => Self::Bc7,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFilterMode {
    Linear,
    Nearest,
    Trilinear,
    Anisotropic,
}

impl TextureFilterMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Nearest => "nearest",
            Self::Trilinear => "trilinear",
            Self::Anisotropic => "anisotropic",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "nearest" => Self::Nearest,
            "trilinear" => Self::Trilinear,
            "anisotropic" => Self::Anisotropic,
            _ => Self::Linear,
        }
    }
}

/// 6. Texture Transform Mapping Type & Orientation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureMappingType {
    Point,
    Texture,
    Vector,
    Normal,
}

impl TextureMappingType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Texture => "texture",
            Self::Vector => "vector",
            Self::Normal => "normal",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "texture" => Self::Texture,
            "vector" => Self::Vector,
            "normal" => Self::Normal,
            _ => Self::Point,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureOrientation {
    Local,
    Global,
    Normal,
    View,
}

impl TextureOrientation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Global => "global",
            Self::Normal => "normal",
            Self::View => "view",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "global" => Self::Global,
            "normal" => Self::Normal,
            "view" => Self::View,
            _ => Self::Local,
        }
    }
}

/// 7. Material Texture Properties (11 PBR channels)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureChannelSlot {
    BaseColor,
    Roughness,
    Metallic,
    Normal,
    Bump,
    Displacement,
    Alpha,
    Emission,
    AmbientOcclusion,
    Height,
    Specular,
}

impl TextureChannelSlot {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BaseColor => "base_color",
            Self::Roughness => "roughness",
            Self::Metallic => "metallic",
            Self::Normal => "normal",
            Self::Bump => "bump",
            Self::Displacement => "displacement",
            Self::Alpha => "alpha",
            Self::Emission => "emission",
            Self::AmbientOcclusion => "ao",
            Self::Height => "height",
            Self::Specular => "specular",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "roughness" => Self::Roughness,
            "metallic" => Self::Metallic,
            "normal" => Self::Normal,
            "bump" => Self::Bump,
            "displacement" => Self::Displacement,
            "alpha" => Self::Alpha,
            "emission" => Self::Emission,
            "ao" | "ambient_occlusion" => Self::AmbientOcclusion,
            "height" => Self::Height,
            "specular" => Self::Specular,
            _ => Self::BaseColor,
        }
    }
}

/// 9. Texture Nodes (11 Blender Procedural & Image Nodes)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureNodeKind {
    ImageTexture,
    EnvironmentTexture,
    NoiseTexture,
    VoronoiTexture,
    MusgraveTexture,
    GradientTexture,
    WaveTexture,
    CheckerTexture,
    BrickTexture,
    WhiteNoiseTexture,
    MagicTexture,
}

impl TextureNodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ImageTexture => "image",
            Self::EnvironmentTexture => "environment",
            Self::NoiseTexture => "noise",
            Self::VoronoiTexture => "voronoi",
            Self::MusgraveTexture => "musgrave",
            Self::GradientTexture => "gradient",
            Self::WaveTexture => "wave",
            Self::CheckerTexture => "checker",
            Self::BrickTexture => "brick",
            Self::WhiteNoiseTexture => "white_noise",
            Self::MagicTexture => "magic",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "environment" | "env" => Self::EnvironmentTexture,
            "noise" => Self::NoiseTexture,
            "voronoi" => Self::VoronoiTexture,
            "musgrave" => Self::MusgraveTexture,
            "gradient" => Self::GradientTexture,
            "wave" => Self::WaveTexture,
            "checker" => Self::CheckerTexture,
            "brick" => Self::BrickTexture,
            "white_noise" | "whitenoise" => Self::WhiteNoiseTexture,
            "magic" => Self::MagicTexture,
            _ => Self::ImageTexture,
        }
    }
}

/// 10. Texture Display & Preview modes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexturePreviewMode {
    TexturePreview,
    MaterialPreview,
    RenderedPreview,
}

impl TexturePreviewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TexturePreview => "texture",
            Self::MaterialPreview => "material",
            Self::RenderedPreview => "rendered",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "texture" => Self::TexturePreview,
            "rendered" => Self::RenderedPreview,
            _ => Self::MaterialPreview,
        }
    }
}

/// Complete per-object Blender-grade Texture Settings covering all 10 categories.
#[derive(Debug, Clone, PartialEq)]
pub struct TextureSettings {
    // 1. Mapping & Tiling
    pub wrap_mode: TextureWrapMode,
    pub offset: [f32; 2],
    pub rotation_deg: f32,
    pub scale: [f32; 2],
    pub translation: [f32; 3],
    pub mapping_enabled: bool,
    pub tiling: [f32; 2],
    pub seamless_tiling: bool,

    // 2. Texture Coordinates
    pub coord_mode: TextureCoordMode,

    // 3. Image Texture Settings
    pub projection: TextureProjection,
    pub interpolation: TextureInterpolation,
    pub color_space: TextureColorSpace,

    // 5. Texture Filtering & Quality
    pub mipmap: bool,
    pub anisotropic: u32,
    pub filter_size: f32,
    pub resolution: u32,
    pub bit_depth: u32,
    pub alpha_mode: TextureAlphaMode,
    pub compression: TextureCompression,
    pub filtering: TextureFilterMode,

    // 6. Texture Transform
    pub location: [f32; 3],
    pub rotation_xyz: [f32; 3],
    pub transform_scale: [f32; 3],
    pub pivot: [f32; 2],
    pub mapping_type: TextureMappingType,
    pub transform_orientation: TextureOrientation,

    // 7. Material Texture Properties (all 11 channels)
    pub active_channel: TextureChannelSlot,
    pub base_color_strength: f32,
    pub roughness_strength: f32,
    pub metallic_strength: f32,
    pub normal_strength: f32,
    pub bump_strength: f32,
    pub displacement_strength: f32,
    pub alpha_strength: f32,
    pub emission_strength: f32,
    pub ao_strength: f32,
    pub height_strength: f32,
    pub specular_strength: f32,

    // 8. Image Ops metadata
    pub image_name: String,
    pub packed: bool,

    // 9. Active Texture Node & parameters
    pub active_node: TextureNodeKind,
    pub node_scale: f32,
    pub node_detail: f32,
    pub node_distortion: f32,

    // 10. Texture Display & Preview
    pub preview_mode: TexturePreviewMode,
    pub preview_resolution: u32,
    pub uv_overlay: bool,
}

impl Default for TextureSettings {
    fn default() -> Self {
        Self {
            wrap_mode: TextureWrapMode::Repeat,
            offset: [0.0, 0.0],
            rotation_deg: 0.0,
            scale: [1.0, 1.0],
            translation: [0.0, 0.0, 0.0],
            mapping_enabled: true,
            tiling: [1.0, 1.0],
            seamless_tiling: false,

            coord_mode: TextureCoordMode::Uv,

            projection: TextureProjection::Flat,
            interpolation: TextureInterpolation::Linear,
            color_space: TextureColorSpace::Srgb,

            mipmap: true,
            anisotropic: 4,
            filter_size: 1.0,
            resolution: 256,
            bit_depth: 8,
            alpha_mode: TextureAlphaMode::Straight,
            compression: TextureCompression::None,
            filtering: TextureFilterMode::Linear,

            location: [0.0, 0.0, 0.0],
            rotation_xyz: [0.0, 0.0, 0.0],
            transform_scale: [1.0, 1.0, 1.0],
            pivot: [0.5, 0.5],
            mapping_type: TextureMappingType::Point,
            transform_orientation: TextureOrientation::Local,

            active_channel: TextureChannelSlot::BaseColor,
            base_color_strength: 1.0,
            roughness_strength: 0.0,
            metallic_strength: 0.0,
            normal_strength: 0.0,
            bump_strength: 0.0,
            displacement_strength: 0.0,
            alpha_strength: 0.0,
            emission_strength: 0.0,
            ao_strength: 0.0,
            height_strength: 0.0,
            specular_strength: 0.5,

            image_name: "Untitled".to_string(),
            packed: true,

            active_node: TextureNodeKind::ImageTexture,
            node_scale: 6.0,
            node_detail: 4.0,
            node_distortion: 0.25,

            preview_mode: TexturePreviewMode::MaterialPreview,
            preview_resolution: 256,
            uv_overlay: false,
        }
    }
}

impl TextureSettings {
    /// Applies Mapping, Tiling, Transform (Location, Rotation, Scale, Offset, Pivot, MappingType),
    /// and Wrap Mode (Repeat, Tile, Stretch, Clip, Extend, Mirror) to raw UV coordinates.
    /// Returns `None` when `Clip` mode falls outside `[0, 1]`.
    pub fn transform_and_wrap_uv(&self, raw_uv: Vec2) -> Option<Vec2> {
        let mut u = raw_uv.x;
        let mut v = raw_uv.y;

        if self.mapping_enabled {
            let px = self.pivot[0];
            let py = self.pivot[1];
            let sx = (self.scale[0] * self.tiling[0] * self.transform_scale[0]).max(0.01);
            let sy = (self.scale[1] * self.tiling[1] * self.transform_scale[1]).max(0.01);
            let rot = (self.rotation_deg + self.rotation_xyz[2]).to_radians();
            let (sr, cr) = (rot.sin(), rot.cos());
            let tx = self.offset[0] + self.translation[0] + self.location[0];
            let ty = self.offset[1] + self.translation[1] + self.location[1];

            match self.mapping_type {
                TextureMappingType::Texture => {
                    let dx = (u - px - tx) / sx;
                    let dy = (v - py - ty) / sy;
                    u = dx * cr + dy * sr + px;
                    v = -dx * sr + dy * cr + py;
                }
                TextureMappingType::Vector | TextureMappingType::Normal => {
                    let dx = (u - px) * sx;
                    let dy = (v - py) * sy;
                    u = dx * cr - dy * sr + px;
                    v = dx * sr + dy * cr + py;
                }
                TextureMappingType::Point => {
                    let dx = (u - px) * sx;
                    let dy = (v - py) * sy;
                    u = dx * cr - dy * sr + px + tx;
                    v = dx * sr + dy * cr + py + ty;
                }
            }
        }

        let wrap_axis = |x: f32, mode: TextureWrapMode| -> Option<f32> {
            match mode {
                TextureWrapMode::Repeat | TextureWrapMode::Tile => Some(x.rem_euclid(1.0)),
                TextureWrapMode::Stretch => Some((x * 0.5 + 0.5).clamp(0.0, 1.0)),
                TextureWrapMode::Clip => {
                    if x < 0.0 || x > 1.0 { None } else { Some(x) }
                }
                TextureWrapMode::Extend => Some(x.clamp(0.0, 1.0)),
                TextureWrapMode::Mirror => {
                    let m = x.rem_euclid(2.0);
                    Some(if m > 1.0 { 2.0 - m } else { m })
                }
            }
        };

        let wu = wrap_axis(u, self.wrap_mode)?;
        let wv = wrap_axis(v, self.wrap_mode)?;
        Some(Vec2::new(wu, wv))
    }

    /// Applies Color Space conversion (sRGB / Non-Color / Linear) to a sampled color.
    pub fn apply_color_space(&self, c: Color) -> Color {
        match self.color_space {
            TextureColorSpace::Srgb => c,
            TextureColorSpace::NonColor => {
                Color::rgb(c.r.clamp(0.0, 1.0), c.g.clamp(0.0, 1.0), c.b.clamp(0.0, 1.0))
            }
            TextureColorSpace::Linear => {
                let to_srgb = |v: f32| v.clamp(0.0, 1.0).powf(1.0 / 2.2);
                Color::rgb(to_srgb(c.r), to_srgb(c.g), to_srgb(c.b))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub base_color: Color,
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: Color,
    pub shader: ProceduralShader,
    pub shader_scale: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: "StudioClay".to_string(),
            base_color: Color::rgb(0.68, 0.74, 0.84),
            roughness: 0.45,
            metallic: 0.10,
            emissive: Color::rgb(0.0, 0.0, 0.0),
            shader: ProceduralShader::Solid,
            shader_scale: 4.0,
        }
    }
}

/// 2D RGBA Texture canvas for UV painting, Image Operations, and 11 Procedural Texture Nodes.
#[derive(Debug, Clone)]
pub struct TextureCanvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color>,
}

impl TextureCanvas {
    pub fn new(width: usize, height: usize, fill: Color) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            pixels: vec![fill; w * h],
        }
    }

    pub fn sample(&self, uv: Vec2) -> Color {
        let u = uv.x.rem_euclid(1.0).clamp(0.0, 0.9999);
        let v = uv.y.rem_euclid(1.0).clamp(0.0, 0.9999);
        let x = (u * self.width as f32) as usize;
        let y = (v * self.height as f32) as usize;
        self.pixels[y * self.width + x]
    }

    pub fn sample_closest(&self, uv: Vec2) -> Color {
        self.sample(uv)
    }

    pub fn sample_bilinear(&self, uv: Vec2) -> Color {
        let u = uv.x.rem_euclid(1.0) * (self.width.saturating_sub(1)) as f32;
        let v = uv.y.rem_euclid(1.0) * (self.height.saturating_sub(1)) as f32;
        let x0 = (u.floor() as usize).min(self.width - 1);
        let y0 = (v.floor() as usize).min(self.height - 1);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = u - x0 as f32;
        let fy = v - y0 as f32;
        let c00 = self.pixels[y0 * self.width + x0];
        let c10 = self.pixels[y0 * self.width + x1];
        let c01 = self.pixels[y1 * self.width + x0];
        let c11 = self.pixels[y1 * self.width + x1];
        let top = c00.lerp(c10, fx);
        let bot = c01.lerp(c11, fx);
        top.lerp(bot, fy)
    }

    /// Catmull-Rom bicubic interpolation (Blender "Cubic" interpolation).
    pub fn sample_bicubic(&self, uv: Vec2) -> Color {
        let fx = uv.x.rem_euclid(1.0) * (self.width as f32) - 0.5;
        let fy = uv.y.rem_euclid(1.0) * (self.height as f32) - 0.5;
        let ix = fx.floor() as isize;
        let iy = fy.floor() as isize;
        let tx = fx - ix as f32;
        let ty = fy - iy as f32;

        let cubic = |p0: f32, p1: f32, p2: f32, p3: f32, t: f32| -> f32 {
            let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
            let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
            let c = -0.5 * p0 + 0.5 * p2;
            let d = p1;
            (((a * t + b) * t + c) * t + d).clamp(0.0, 1.0)
        };
        let get = |x: isize, y: isize| -> Color {
            let wx = x.rem_euclid(self.width as isize) as usize;
            let wy = y.rem_euclid(self.height as isize) as usize;
            self.pixels[wy * self.width + wx]
        };

        let mut row_r = [0.0f32; 4];
        let mut row_g = [0.0f32; 4];
        let mut row_b = [0.0f32; 4];
        for j in 0..4isize {
            let c0 = get(ix - 1, iy - 1 + j);
            let c1 = get(ix, iy - 1 + j);
            let c2 = get(ix + 1, iy - 1 + j);
            let c3 = get(ix + 2, iy - 1 + j);
            row_r[j as usize] = cubic(c0.r, c1.r, c2.r, c3.r, tx);
            row_g[j as usize] = cubic(c0.g, c1.g, c2.g, c3.g, tx);
            row_b[j as usize] = cubic(c0.b, c1.b, c2.b, c3.b, tx);
        }
        Color::rgb(
            cubic(row_r[0], row_r[1], row_r[2], row_r[3], ty),
            cubic(row_g[0], row_g[1], row_g[2], row_g[3], ty),
            cubic(row_b[0], row_b[1], row_b[2], row_b[3], ty),
        )
    }

    pub fn sample_with_settings(&self, uv: Vec2, s: &TextureSettings) -> Color {
        let base = match s.interpolation {
            TextureInterpolation::Closest => self.sample_closest(uv),
            TextureInterpolation::Linear => self.sample_bilinear(uv),
            TextureInterpolation::Cubic => self.sample_bicubic(uv),
        };
        let filtered = if s.filter_size > 1.05 || (s.mipmap && s.filtering == TextureFilterMode::Trilinear) {
            let step = (s.filter_size.clamp(1.0, 4.0) - 0.5) / (self.width.max(self.height) as f32);
            let c1 = self.sample_bilinear(Vec2::new(uv.x + step, uv.y));
            let c2 = self.sample_bilinear(Vec2::new(uv.x - step, uv.y));
            let c3 = self.sample_bilinear(Vec2::new(uv.x, uv.y + step));
            let c4 = self.sample_bilinear(Vec2::new(uv.x, uv.y - step));
            Color::rgb(
                (base.r * 0.4 + (c1.r + c2.r + c3.r + c4.r) * 0.15).clamp(0.0, 1.0),
                (base.g * 0.4 + (c1.g + c2.g + c3.g + c4.g) * 0.15).clamp(0.0, 1.0),
                (base.b * 0.4 + (c1.b + c2.b + c3.b + c4.b) * 0.15).clamp(0.0, 1.0),
            )
        } else {
            base
        };
        s.apply_color_space(filtered)
    }

    pub fn luminance_at(&self, uv: Vec2) -> f32 {
        let c = self.sample_bilinear(uv);
        (0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b).clamp(0.0, 1.0)
    }

    pub fn from_rgb_bytes(width: usize, height: usize, rgb: &[u8]) -> Self {
        let w = width.clamp(1, 512);
        let h = height.clamp(1, 512);
        let mut pixels = vec![Color::WHITE; w * h];
        for i in 0..(w * h) {
            let off = i * 3;
            if off + 2 < rgb.len() {
                pixels[i] = Color::rgb(
                    rgb[off] as f32 / 255.0,
                    rgb[off + 1] as f32 / 255.0,
                    rgb[off + 2] as f32 / 255.0,
                );
            }
        }
        Self { width: w, height: h, pixels }
    }

    pub fn to_rgb_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height * 3);
        for c in &self.pixels {
            out.push((c.r.clamp(0.0, 1.0) * 255.0).round() as u8);
            out.push((c.g.clamp(0.0, 1.0) * 255.0).round() as u8);
            out.push((c.b.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        out
    }

    /// Resize the UV TextureCanvas (up to 512x512) using bilinear resampling.
    pub fn resize(&mut self, new_w: usize, new_h: usize) {
        let nw = new_w.clamp(16, 512);
        let nh = new_h.clamp(16, 512);
        if nw == self.width && nh == self.height {
            return;
        }
        let mut next = vec![Color::WHITE; nw * nh];
        for y in 0..nh {
            let v = (y as f32 + 0.5) / (nh as f32);
            for x in 0..nw {
                let u = (x as f32 + 0.5) / (nw as f32);
                next[y * nw + x] = self.sample_bilinear(Vec2::new(u, v));
            }
        }
        self.width = nw;
        self.height = nh;
        self.pixels = next;
    }

    // ========================================================================
    // 8. TEXTURE IMAGE OPERATIONS
    // ========================================================================

    pub fn flip(&mut self, horizontal: bool, vertical: bool) {
        let mut next = self.pixels.clone();
        for y in 0..self.height {
            let sy = if vertical { self.height - 1 - y } else { y };
            for x in 0..self.width {
                let sx = if horizontal { self.width - 1 - x } else { x };
                next[y * self.width + x] = self.pixels[sy * self.width + sx];
            }
        }
        self.pixels = next;
    }

    pub fn rotate_90(&mut self, cw: bool) {
        let nw = self.height;
        let nh = self.width;
        let mut next = vec![Color::WHITE; nw * nh];
        for y in 0..self.height {
            for x in 0..self.width {
                let (dx, dy) = if cw {
                    (self.height - 1 - y, x)
                } else {
                    (y, self.width - 1 - x)
                };
                next[dy * nw + dx] = self.pixels[y * self.width + x];
            }
        }
        self.width = nw;
        self.height = nh;
        self.pixels = next;
    }

    pub fn invert_colors(&mut self) {
        for p in &mut self.pixels {
            p.r = (1.0 - p.r).clamp(0.0, 1.0);
            p.g = (1.0 - p.g).clamp(0.0, 1.0);
            p.b = (1.0 - p.b).clamp(0.0, 1.0);
        }
    }

    pub fn convert_image(&mut self, mode: &str) {
        match mode.to_ascii_lowercase().as_str() {
            "grayscale" | "gray" => {
                for p in &mut self.pixels {
                    let l = (0.2126 * p.r + 0.7152 * p.g + 0.0722 * p.b).clamp(0.0, 1.0);
                    *p = Color::rgb(l, l, l);
                }
            }
            "height" => {
                let mut mn = 1.0f32;
                let mut mx = 0.0f32;
                let lums: Vec<f32> = self.pixels.iter().map(|p| {
                    let l = 0.2126 * p.r + 0.7152 * p.g + 0.0722 * p.b;
                    mn = mn.min(l);
                    mx = mx.max(l);
                    l
                }).collect();
                let span = (mx - mn).max(1e-4);
                for (i, p) in self.pixels.iter_mut().enumerate() {
                    let h = ((lums[i] - mn) / span).clamp(0.0, 1.0);
                    *p = Color::rgb(h, h, h);
                }
            }
            "normal" | "normal_map" => {
                let w = self.width;
                let h = self.height;
                let lum = |x: usize, y: usize| -> f32 {
                    let p = self.pixels[(y % h) * w + (x % w)];
                    0.2126 * p.r + 0.7152 * p.g + 0.0722 * p.b
                };
                let mut next = vec![Color::rgb(0.5, 0.5, 1.0); w * h];
                for y in 0..h {
                    let ym = (y + h - 1) % h;
                    let yp = (y + 1) % h;
                    for x in 0..w {
                        let xm = (x + w - 1) % w;
                        let xp = (x + 1) % w;
                        let dx = (lum(xp, y) - lum(xm, y)) * 2.5;
                        let dy = (lum(x, yp) - lum(x, ym)) * 2.5;
                        let n = Vec3::new(-dx, -dy, 1.0).normalize();
                        next[y * w + x] = Color::rgb(
                            (n.x * 0.5 + 0.5).clamp(0.0, 1.0),
                            (n.y * 0.5 + 0.5).clamp(0.0, 1.0),
                            (n.z * 0.5 + 0.5).clamp(0.0, 1.0),
                        );
                    }
                }
                self.pixels = next;
            }
            "srgb_to_linear" => {
                for p in &mut self.pixels {
                    p.r = p.r.clamp(0.0, 1.0).powf(2.2);
                    p.g = p.g.clamp(0.0, 1.0).powf(2.2);
                    p.b = p.b.clamp(0.0, 1.0).powf(2.2);
                }
            }
            "linear_to_srgb" => {
                for p in &mut self.pixels {
                    p.r = p.r.clamp(0.0, 1.0).powf(1.0 / 2.2);
                    p.g = p.g.clamp(0.0, 1.0).powf(1.0 / 2.2);
                    p.b = p.b.clamp(0.0, 1.0).powf(1.0 / 2.2);
                }
            }
            _ => {}
        }
    }

    pub fn make_seamless(&mut self) {
        let w = self.width;
        let h = self.height;
        let orig = self.pixels.clone();
        for y in 0..h {
            let ny = ((y as f32 / h as f32) - 0.5).abs() * 2.0;
            let oy = (y + h / 2) % h;
            for x in 0..w {
                let nx = ((x as f32 / w as f32) - 0.5).abs() * 2.0;
                let ox = (x + w / 2) % w;
                let edge_w = (nx.max(ny)).powf(2.0).clamp(0.0, 1.0);
                let a = orig[y * w + x];
                let b = orig[oy * w + ox];
                self.pixels[y * w + x] = a.lerp(b, edge_w * 0.5);
            }
        }
    }

    pub fn generate_test_image(&mut self, kind: &str, fill: Color) {
        let w = self.width;
        let h = self.height;
        match kind.to_ascii_lowercase().as_str() {
            "color_grid" => {
                let cells = 8usize;
                for y in 0..h {
                    let cy = (y * cells) / h;
                    for x in 0..w {
                        let cx = (x * cells) / w;
                        let hue = ((cx + cy * 3) as f32 / 12.0).fract();
                        let bright = if ((cx + cy) & 1) == 0 { 0.85 } else { 0.45 };
                        let r = (hue * 6.28318).sin() * 0.5 + 0.5;
                        let g = ((hue + 0.333) * 6.28318).sin() * 0.5 + 0.5;
                        let b = ((hue + 0.666) * 6.28318).sin() * 0.5 + 0.5;
                        let border = (x % (w / cells).max(1) == 0) || (y % (h / cells).max(1) == 0);
                        self.pixels[y * w + x] = if border {
                            Color::rgb(0.95, 0.95, 0.95)
                        } else {
                            Color::rgb(r * bright, g * bright, b * bright)
                        };
                    }
                }
            }
            "uv_grid" => {
                self.paint_uv_checker(8, Color::rgb(0.88, 0.90, 0.94), Color::rgb(0.20, 0.24, 0.30), 1.0);
                let step = (w / 8).max(4);
                for y in 0..h {
                    for x in 0..w {
                        let lx = x % step;
                        let ly = y % step;
                        if lx == step / 2 && (ly > step / 4 && ly < (step * 3) / 4)
                            || ly == step / 2 && (lx > step / 4 && lx < (step * 3) / 4)
                        {
                            self.pixels[y * w + x] = Color::rgb(0.96, 0.35, 0.25);
                        }
                    }
                }
            }
            _ => {
                for p in &mut self.pixels {
                    *p = fill;
                }
            }
        }
    }

    // ========================================================================
    // 9. ALL 11 BLENDER TEXTURE NODES
    // ========================================================================

    pub fn generate_node(
        &mut self,
        node: TextureNodeKind,
        scale: f32,
        detail: f32,
        distortion: f32,
        color_a: Color,
        color_b: Color,
    ) {
        let sc = scale.clamp(1.0, 64.0);
        let octs = (detail.round() as usize).clamp(1, 6);
        let dist = distortion.clamp(0.0, 4.0);
        let w = self.width;
        let h = self.height;

        let hash2 = |ix: i32, iy: i32| -> f32 {
            let n = (ix.wrapping_mul(374761393).wrapping_add(iy.wrapping_mul(668265263))) as u32;
            let m = (n ^ (n >> 13)).wrapping_mul(1274126177);
            ((m ^ (m >> 16)) & 0xFFFF) as f32 / 65535.0
        };
        let hash2_vec = |ix: i32, iy: i32| -> (f32, f32) {
            (hash2(ix, iy), hash2(ix.wrapping_add(19), iy.wrapping_add(73)))
        };
        let vnoise = |fx: f32, fy: f32| -> f32 {
            let ix = fx.floor() as i32;
            let iy = fy.floor() as i32;
            let tx = fx - ix as f32;
            let ty = fy - iy as f32;
            let ux = tx * tx * (3.0 - 2.0 * tx);
            let uy = ty * ty * (3.0 - 2.0 * ty);
            let a00 = hash2(ix, iy);
            let a10 = hash2(ix + 1, iy);
            let a01 = hash2(ix, iy + 1);
            let a11 = hash2(ix + 1, iy + 1);
            let nx0 = a00 + (a10 - a00) * ux;
            let nx1 = a01 + (a11 - a01) * ux;
            nx0 + (nx1 - nx0) * uy
        };
        let fbm = |fx: f32, fy: f32, octaves: usize| -> f32 {
            let mut sum = 0.0f32;
            let mut amp = 0.5f32;
            let mut freq = 1.0f32;
            let mut norm = 0.0f32;
            for _ in 0..octaves {
                sum += amp * vnoise(fx * freq, fy * freq);
                norm += amp;
                amp *= 0.5;
                freq *= 2.03;
            }
            if norm > 0.0 { sum / norm } else { 0.5 }
        };

        match node {
            TextureNodeKind::ImageTexture => {}
            TextureNodeKind::EnvironmentTexture => {
                for y in 0..h {
                    let v = y as f32 / (h.max(2) - 1) as f32;
                    for x in 0..w {
                        let u = x as f32 / (w.max(2) - 1) as f32;
                        let sun_dx = (u - 0.35).abs().min(1.0 - (u - 0.35).abs());
                        let sun_dy = (v - 0.25).abs();
                        let sun = (1.0 - ((sun_dx * sun_dx + sun_dy * sun_dy).sqrt() * 8.0)).clamp(0.0, 1.0).powf(2.0);
                        let base = if v < 0.48 {
                            Color::rgb(0.18, 0.36, 0.72).lerp(Color::rgb(0.76, 0.86, 0.96), v / 0.48)
                        } else if v < 0.53 {
                            Color::rgb(0.92, 0.88, 0.80)
                        } else {
                            Color::rgb(0.32, 0.30, 0.28).lerp(Color::rgb(0.12, 0.13, 0.15), (v - 0.53) / 0.47)
                        };
                        self.pixels[y * w + x] = Color::rgb(
                            (base.r + sun * 0.95).clamp(0.0, 1.0),
                            (base.g + sun * 0.88).clamp(0.0, 1.0),
                            (base.b + sun * 0.72).clamp(0.0, 1.0),
                        );
                    }
                }
            }
            TextureNodeKind::NoiseTexture => {
                for y in 0..h {
                    let v = (y as f32 / h as f32) * sc;
                    for x in 0..w {
                        let u = (x as f32 / w as f32) * sc;
                        let du = if dist > 0.01 { (vnoise(u + 5.2, v + 1.3) - 0.5) * dist } else { 0.0 };
                        let dv = if dist > 0.01 { (vnoise(u + 1.7, v + 9.2) - 0.5) * dist } else { 0.0 };
                        let n = fbm(u + du, v + dv, octs).clamp(0.0, 1.0);
                        self.pixels[y * w + x] = color_a.lerp(color_b, n);
                    }
                }
            }
            TextureNodeKind::VoronoiTexture => {
                for y in 0..h {
                    let v = (y as f32 / h as f32) * sc;
                    for x in 0..w {
                        let u = (x as f32 / w as f32) * sc;
                        let ix = u.floor() as i32;
                        let iy = v.floor() as i32;
                        let mut d1 = 999.0f32;
                        for oy in -1..=1 {
                            for ox in -1..=1 {
                                let (rx, ry) = hash2_vec(ix + ox, iy + oy);
                                let px = (ix + ox) as f32 + rx;
                                let py = (iy + oy) as f32 + ry;
                                let d = ((px - u) * (px - u) + (py - v) * (py - v)).sqrt();
                                if d < d1 { d1 = d; }
                            }
                        }
                        let t = (d1 * 1.15).clamp(0.0, 1.0);
                        self.pixels[y * w + x] = color_a.lerp(color_b, t);
                    }
                }
            }
            TextureNodeKind::MusgraveTexture => {
                for y in 0..h {
                    let v = (y as f32 / h as f32) * sc;
                    for x in 0..w {
                        let u = (x as f32 / w as f32) * sc;
                        let mut sum = 0.0f32;
                        let mut amp = 0.6f32;
                        let mut freq = 1.0f32;
                        let mut weight = 1.0f32;
                        for _ in 0..octs {
                            let s = 1.0 - (vnoise(u * freq, v * freq) * 2.0 - 1.0).abs();
                            let ridged = s * s * weight;
                            weight = (ridged * 1.6).clamp(0.0, 1.0);
                            sum += ridged * amp;
                            amp *= 0.5;
                            freq *= 2.1;
                        }
                        self.pixels[y * w + x] = color_a.lerp(color_b, sum.clamp(0.0, 1.0));
                    }
                }
            }
            TextureNodeKind::GradientTexture => {
                self.paint_uv_gradient(color_a, color_b, true, 1.0);
            }
            TextureNodeKind::WaveTexture => {
                for y in 0..h {
                    let v = y as f32 / h as f32;
                    for x in 0..w {
                        let u = x as f32 / w as f32;
                        let turb = fbm(u * sc, v * sc, octs.min(3)) * dist * 2.5;
                        let wave = ((u * sc * 6.28318 + turb * 6.28318).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        self.pixels[y * w + x] = color_a.lerp(color_b, wave);
                    }
                }
            }
            TextureNodeKind::CheckerTexture => {
                self.paint_uv_checker(sc.round() as usize, color_a, color_b, 1.0);
            }
            TextureNodeKind::BrickTexture => {
                let rows = sc.clamp(2.0, 32.0);
                let cols = (rows * 0.5).max(1.0);
                let mortar_col = Color::rgb(0.66, 0.65, 0.62);
                for y in 0..h {
                    let fy = (y as f32 / h as f32) * rows;
                    let row = fy.floor() as i32;
                    let ly = fy.fract();
                    let x_off = if (row & 1) == 0 { 0.0 } else { 0.5 };
                    for x in 0..w {
                        let fx = (x as f32 / w as f32) * cols + x_off;
                        let col = fx.floor() as i32;
                        let lx = fx.fract();
                        if lx < 0.05 || ly < 0.08 {
                            self.pixels[y * w + x] = mortar_col;
                        } else {
                            let tint = hash2(col, row);
                            self.pixels[y * w + x] = color_a.lerp(color_b, tint * 0.45);
                        }
                    }
                }
            }
            TextureNodeKind::WhiteNoiseTexture => {
                for y in 0..h {
                    for x in 0..w {
                        let r = hash2(x as i32, y as i32);
                        let g = hash2((x as i32).wrapping_add(1013), (y as i32).wrapping_add(317));
                        let b = hash2((x as i32).wrapping_add(2027), (y as i32).wrapping_add(733));
                        self.pixels[y * w + x] = Color::rgb(r, g, b);
                    }
                }
            }
            TextureNodeKind::MagicTexture => {
                let depth = octs.clamp(1, 5);
                for y in 0..h {
                    let v = (y as f32 / h as f32) * sc;
                    for x in 0..w {
                        let u = (x as f32 / w as f32) * sc;
                        let mut mx = (u + v).sin() * 5.0;
                        let mut my = (u - v).cos() * 5.0;
                        let mut mz = -(u + v).cos() * 5.0;
                        for _ in 0..depth {
                            let nx = mx + (my * (1.0 + dist)).cos();
                            let ny = my + (mz * (1.0 + dist)).sin();
                            let nz = mz + (mx * (1.0 + dist)).cos();
                            mx = nx; my = ny; mz = nz;
                        }
                        let r = (mx.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        let g = (my.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        let b = (mz.sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        self.pixels[y * w + x] = Color::rgb(r, g, b);
                    }
                }
            }
        }
    }

    pub fn paint_uv_circle(&mut self, uv: Vec2, radius_uv: f32, color: Color, opacity: f32) {
        let cx = uv.x * self.width as f32;
        let cy = uv.y * self.height as f32;
        let r_px = (radius_uv * self.width.max(self.height) as f32).max(1.0);
        let x0 = ((cx - r_px).floor() as isize).max(0) as usize;
        let x1 = ((cx + r_px).ceil() as isize).min(self.width as isize - 1) as usize;
        let y0 = ((cy - r_px).floor() as isize).max(0) as usize;
        let y1 = ((cy + r_px).ceil() as isize).min(self.height as isize - 1) as usize;

        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= r_px {
                    let falloff = 1.0 - (dist / r_px);
                    let alpha = (falloff * falloff * opacity).clamp(0.0, 1.0);
                    let idx = y * self.width + x;
                    self.pixels[idx] = self.pixels[idx].lerp(color, alpha);
                }
            }
        }
    }

    pub fn paint_uv_line(&mut self, p0: Vec2, p1: Vec2, radius_uv: f32, color: Color, opacity: f32) {
        let w = self.width as f32;
        let h = self.height as f32;
        let a = Vec2::new(p0.x * w, p0.y * h);
        let b = Vec2::new(p1.x * w, p1.y * h);
        let ab = Vec2::new(b.x - a.x, b.y - a.y);
        let ab_len2 = (ab.x * ab.x + ab.y * ab.y).max(1e-6);
        let r_px = (radius_uv * w.max(h)).max(1.0);
        let x0 = ((a.x.min(b.x) - r_px).floor() as isize).max(0) as usize;
        let x1 = ((a.x.max(b.x) + r_px).ceil() as isize).min(self.width as isize - 1) as usize;
        let y0 = ((a.y.min(b.y) - r_px).floor() as isize).max(0) as usize;
        let y1 = ((a.y.max(b.y) + r_px).ceil() as isize).min(self.height as isize - 1) as usize;

        for y in y0..=y1 {
            for x in x0..=x1 {
                let apx = x as f32 - a.x;
                let apy = y as f32 - a.y;
                let t = ((apx * ab.x + apy * ab.y) / ab_len2).clamp(0.0, 1.0);
                let dx = apx - ab.x * t;
                let dy = apy - ab.y * t;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= r_px {
                    let falloff = 1.0 - (dist / r_px);
                    let alpha = (falloff * opacity).clamp(0.0, 1.0);
                    let idx = y * self.width + x;
                    self.pixels[idx] = self.pixels[idx].lerp(color, alpha);
                }
            }
        }
    }

    pub fn paint_uv_rect(&mut self, uv_min: Vec2, uv_max: Vec2, color: Color, opacity: f32) {
        let x0 = ((uv_min.x.min(uv_max.x) * self.width as f32).floor() as isize).clamp(0, self.width as isize - 1) as usize;
        let x1 = ((uv_min.x.max(uv_max.x) * self.width as f32).ceil() as isize).clamp(0, self.width as isize - 1) as usize;
        let y0 = ((uv_min.y.min(uv_max.y) * self.height as f32).floor() as isize).clamp(0, self.height as isize - 1) as usize;
        let y1 = ((uv_min.y.max(uv_max.y) * self.height as f32).ceil() as isize).clamp(0, self.height as isize - 1) as usize;
        let a = opacity.clamp(0.0, 1.0);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let idx = y * self.width + x;
                self.pixels[idx] = self.pixels[idx].lerp(color, a);
            }
        }
    }

    pub fn paint_uv_gradient(&mut self, c0: Color, c1: Color, vertical: bool, opacity: f32) {
        let a = opacity.clamp(0.0, 1.0);
        for y in 0..self.height {
            let ty = (y as f32) / (self.height.max(2) - 1) as f32;
            for x in 0..self.width {
                let tx = (x as f32) / (self.width.max(2) - 1) as f32;
                let t = if vertical { ty } else { tx };
                let g = c0.lerp(c1, t);
                let idx = y * self.width + x;
                self.pixels[idx] = self.pixels[idx].lerp(g, a);
            }
        }
    }

    pub fn paint_uv_noise(&mut self, scale: f32, color_a: Color, color_b: Color, opacity: f32) {
        let sc = scale.clamp(1.0, 64.0);
        let a = opacity.clamp(0.0, 1.0);
        let hash = |ix: i32, iy: i32| -> f32 {
            let n = (ix.wrapping_mul(374761393).wrapping_add(iy.wrapping_mul(668265263))) as u32;
            let m = (n ^ (n >> 13)).wrapping_mul(1274126177);
            ((m ^ (m >> 16)) & 0xFFFF) as f32 / 65535.0
        };
        let vnoise = |fx: f32, fy: f32| -> f32 {
            let ix = fx.floor() as i32;
            let iy = fy.floor() as i32;
            let tx = fx - ix as f32;
            let ty = fy - iy as f32;
            let ux = tx * tx * (3.0 - 2.0 * tx);
            let uy = ty * ty * (3.0 - 2.0 * ty);
            let a00 = hash(ix, iy);
            let a10 = hash(ix + 1, iy);
            let a01 = hash(ix, iy + 1);
            let a11 = hash(ix + 1, iy + 1);
            let nx0 = a00 + (a10 - a00) * ux;
            let nx1 = a01 + (a11 - a01) * ux;
            nx0 + (nx1 - nx0) * uy
        };
        for y in 0..self.height {
            let v = (y as f32) / (self.height as f32) * sc;
            for x in 0..self.width {
                let u = (x as f32) / (self.width as f32) * sc;
                let fbm = 0.55 * vnoise(u, v) + 0.30 * vnoise(u * 2.03, v * 2.03) + 0.15 * vnoise(u * 4.07, v * 4.07);
                let col = color_a.lerp(color_b, fbm.clamp(0.0, 1.0));
                let idx = y * self.width + x;
                self.pixels[idx] = self.pixels[idx].lerp(col, a);
            }
        }
    }

    pub fn paint_uv_checker(&mut self, cells: usize, color_a: Color, color_b: Color, opacity: f32) {
        let c = cells.clamp(2, 64);
        let a = opacity.clamp(0.0, 1.0);
        for y in 0..self.height {
            let cy = (y * c) / self.height;
            for x in 0..self.width {
                let cx = (x * c) / self.width;
                let col = if ((cx + cy) & 1) == 0 { color_a } else { color_b };
                let idx = y * self.width + x;
                self.pixels[idx] = self.pixels[idx].lerp(col, a);
            }
        }
    }
}

/// Paints a specific list of faces with `color` and `opacity`.
/// When `sharp_edges` is true, vertices shared with unpainted faces are split
/// so the painted faces keep crisp, razor-sharp color boundaries (like Blender/Roblox face paint).
pub fn paint_faces(
    mesh: &mut Mesh,
    faces: &[usize],
    color: Color,
    opacity: f32,
    sharp_edges: bool,
) -> usize {
    if faces.is_empty() || mesh.faces.is_empty() {
        return 0;
    }
    mesh.ensure_attributes();
    let a = opacity.clamp(0.0, 1.0);
    let target_set: std::collections::HashSet<usize> = faces
        .iter()
        .copied()
        .filter(|&fi| fi < mesh.faces.len())
        .collect();
    if target_set.is_empty() {
        return 0;
    }

    if !sharp_edges {
        let mut touched_verts = std::collections::HashSet::new();
        for &fi in &target_set {
            for &vi in &mesh.faces[fi] {
                if vi < mesh.colors.len() && touched_verts.insert(vi) {
                    mesh.colors[vi] = mesh.colors[vi].lerp(color, a);
                }
            }
        }
        return target_set.len();
    }

    let mut external_verts = std::collections::HashSet::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        if !target_set.contains(&fi) {
            for &vi in face {
                external_verts.insert(vi);
            }
        }
    }

    let mut remapped: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut painted_internal = std::collections::HashSet::new();
    let mut sorted_faces: Vec<usize> = target_set.into_iter().collect();
    sorted_faces.sort_unstable();

    for &fi in &sorted_faces {
        let f_len = mesh.faces[fi].len();
        for k in 0..f_len {
            let vi = mesh.faces[fi][k];
            if vi >= mesh.vertices.len() {
                continue;
            }
            if external_verts.contains(&vi) {
                let new_vi = *remapped.entry(vi).or_insert_with(|| {
                    let nv = mesh.vertices.len();
                    mesh.vertices.push(mesh.vertices[vi]);
                    let uv = mesh.uvs.get(vi).copied().unwrap_or(Vec2::ZERO);
                    mesh.uvs.push(uv);
                    let old_c = mesh.colors.get(vi).copied().unwrap_or(Color::WHITE);
                    mesh.colors.push(old_c.lerp(color, a));
                    if vi < mesh.skin.len() {
                        let sw = mesh.skin[vi].clone();
                        mesh.skin.push(sw);
                    }
                    if vi < mesh.pinned_uvs.len() {
                        let pin = mesh.pinned_uvs[vi];
                        mesh.pinned_uvs.push(pin);
                    }
                    nv
                });
                mesh.faces[fi][k] = new_vi;
            } else if painted_internal.insert(vi) {
                mesh.colors[vi] = mesh.colors[vi].lerp(color, a);
            }
        }
    }
    sorted_faces.len()
}

/// Samples the average vertex color of a face (used by the Eyedropper tool).
pub fn sample_face_color(mesh: &Mesh, face_idx: usize) -> Option<Color> {
    let face = mesh.faces.get(face_idx)?;
    if face.is_empty() {
        return None;
    }
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut b = 0.0f32;
    let mut n = 0.0f32;
    for &vi in face {
        let c = mesh.colors.get(vi).copied().unwrap_or(Color::WHITE);
        r += c.r;
        g += c.g;
        b += c.b;
        n += 1.0;
    }
    if n <= 0.0 {
        return None;
    }
    Some(Color::rgb(r / n, g / n, b / n))
}

fn compute_face_normal(mesh: &Mesh, face: &[usize]) -> Vec3 {
    if face.len() < 3 {
        return Vec3::Y;
    }
    let a = mesh.vertices[face[0]];
    let b = mesh.vertices[face[1]];
    let c = mesh.vertices[face[2]];
    let n = (b - a).cross(c - a);
    if n.length_sq() > 1e-10 { n.normalize() } else { Vec3::Y }
}

/// Bucket flood-fill across contiguous edge-adjacent faces starting from `seed_face`.
pub fn paint_bucket_flood(
    mesh: &mut Mesh,
    seed_face: usize,
    color: Color,
    opacity: f32,
    angle_threshold_deg: f32,
    color_tolerance: f32,
) -> usize {
    if seed_face >= mesh.faces.len() {
        return 0;
    }
    mesh.ensure_attributes();
    let cos_thresh = angle_threshold_deg.clamp(1.0, 180.0).to_radians().cos();
    let tol = color_tolerance.clamp(0.01, 2.0);
    let seed_col = sample_face_color(mesh, seed_face).unwrap_or(Color::WHITE);

    let mut edge_faces: std::collections::HashMap<(usize, usize), Vec<usize>> =
        std::collections::HashMap::new();
    let mut face_normals: Vec<Vec3> = Vec::with_capacity(mesh.faces.len());
    for (fi, f) in mesh.faces.iter().enumerate() {
        face_normals.push(compute_face_normal(mesh, f));
        let fl = f.len();
        for k in 0..fl {
            let a = f[k];
            let b = f[(k + 1) % fl];
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push(fi);
        }
    }

    let mut visited = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    visited.insert(seed_face);
    queue.push_back(seed_face);

    while let Some(cur) = queue.pop_front() {
        let cur_n = face_normals[cur];
        let f = &mesh.faces[cur];
        let fl = f.len();
        for k in 0..fl {
            let a = f[k];
            let b = f[(k + 1) % fl];
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(nbrs) = edge_faces.get(&key) {
                for &nf in nbrs {
                    if visited.contains(&nf) {
                        continue;
                    }
                    if cur_n.dot(face_normals[nf]) < cos_thresh {
                        continue;
                    }
                    let nc = sample_face_color(mesh, nf).unwrap_or(Color::WHITE);
                    let dc = ((nc.r - seed_col.r).powi(2)
                        + (nc.g - seed_col.g).powi(2)
                        + (nc.b - seed_col.b).powi(2))
                    .sqrt();
                    if dc <= tol {
                        visited.insert(nf);
                        queue.push_back(nf);
                    }
                }
            }
        }
    }

    let flooded: Vec<usize> = visited.into_iter().collect();
    paint_faces(mesh, &flooded, color, opacity, true)
}

/// Smudges / blurs vertex colors within a spherical brush radius.
pub fn paint_smudge_vertices(mesh: &mut Mesh, center: Vec3, radius: f32, strength: f32) -> usize {
    mesh.ensure_attributes();
    let r = radius.max(1e-4);
    let mut sum_r = 0.0f32;
    let mut sum_g = 0.0f32;
    let mut sum_b = 0.0f32;
    let mut w_sum = 0.0f32;
    let mut inside: Vec<(usize, f32)> = Vec::new();
    for (i, &v) in mesh.vertices.iter().enumerate() {
        let d = v.distance(center);
        if d < r {
            let w = (1.0 - d / r).max(0.0);
            let w2 = w * w;
            let c = mesh.colors[i];
            sum_r += c.r * w2;
            sum_g += c.g * w2;
            sum_b += c.b * w2;
            w_sum += w2;
            inside.push((i, w2));
        }
    }
    if w_sum <= 1e-6 || inside.is_empty() {
        return 0;
    }
    let avg = Color::rgb(sum_r / w_sum, sum_g / w_sum, sum_b / w_sum);
    for &(i, w2) in &inside {
        let blend = (w2 * strength).clamp(0.0, 1.0);
        mesh.colors[i] = mesh.colors[i].lerp(avg, blend);
    }
    inside.len()
}

/// Erases vertex colors within a spherical brush radius back to neutral white.
pub fn paint_erase_vertices(mesh: &mut Mesh, center: Vec3, radius: f32, strength: f32) -> usize {
    paint_vertices(mesh, center, radius, Color::WHITE, strength)
}

/// Resets vertex colors of specified faces back to neutral white.
pub fn paint_erase_faces(mesh: &mut Mesh, faces: &[usize]) -> usize {
    paint_faces(mesh, faces, Color::WHITE, 1.0, false)
}

/// Applies a smooth 3D linear color gradient across the mesh (or selected faces) along `axis` (0=X, 1=Y, 2=Z).
pub fn paint_gradient_mesh(
    mesh: &mut Mesh,
    color_a: Color,
    color_b: Color,
    axis: u8,
    faces: Option<&[usize]>,
) -> usize {
    mesh.ensure_attributes();
    let target_verts: Vec<usize> = match faces {
        Some(fl) if !fl.is_empty() => {
            let mut set = std::collections::HashSet::new();
            for &fi in fl {
                if let Some(f) = mesh.faces.get(fi) {
                    for &vi in f {
                        if vi < mesh.vertices.len() {
                            set.insert(vi);
                        }
                    }
                }
            }
            set.into_iter().collect()
        }
        _ => (0..mesh.vertices.len()).collect(),
    };
    if target_verts.is_empty() {
        return 0;
    }
    let coord = |v: Vec3| match axis {
        0 => v.x,
        2 => v.z,
        _ => v.y,
    };
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for &vi in &target_verts {
        let c = coord(mesh.vertices[vi]);
        if c < lo { lo = c; }
        if c > hi { hi = c; }
    }
    let span = (hi - lo).max(1e-5);
    for &vi in &target_verts {
        let t = ((coord(mesh.vertices[vi]) - lo) / span).clamp(0.0, 1.0);
        mesh.colors[vi] = color_a.lerp(color_b, t);
    }
    target_verts.len()
}

pub fn paint_vertices(mesh: &mut Mesh, center: Vec3, radius: f32, color: Color, strength: f32) -> usize {
    mesh.ensure_attributes();
    let r = radius.max(1e-4);
    let mut painted = 0usize;
    for (i, &v) in mesh.vertices.iter().enumerate() {
        let d = v.distance(center);
        if d < r {
            let t = 1.0 - d / r;
            let blend = (t * t * strength).clamp(0.0, 1.0);
            mesh.colors[i] = mesh.colors[i].lerp(color, blend);
            painted += 1;
        }
    }
    painted
}
