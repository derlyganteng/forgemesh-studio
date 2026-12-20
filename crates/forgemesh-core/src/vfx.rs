//! ForgeMesh Studio v5.3.0 — Pure-Rust Roblox-style ParticleEmitter & Blender VFX Engine:
//! - Single unified ParticleEmitter node (user-configurable from scratch + optional presets).
//! - Custom RGBA Texture & Flipbook Spritesheet support (GPU atlas sampled) + 6 built-in procedural textures.
//! - Roblox ParticleEmitter properties: Texture, FlipbookLayout (None/2x2/4x4/8x8), FlipbookMode
//!   (Loop/OneShot/PingPong/Random), FlipbookFramerate, FlipbookStartRandom, ColorSequence, NumberSequence
//!   (Size, Speed, Transparency/Opacity), LightEmission, Brightness, Squash, Orientation, EmissionDirection,
//!   Shape + ShapeStyle (Volume/Surface), Rate, Lifetime, Speed, SpreadAngle, RotSpeed, TimeScale, LockedToPart.
//! - Cubic-Bezier VFX Curve, Simulation Force Fields, Blender VFX Node Graph, and live WGSL Compositor.

use std::collections::HashMap;
use crate::anim::eval_cubic_bezier;
use crate::math::{Color, Vec3};

#[derive(Debug, Clone)]
pub struct VfxTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl VfxTexture {
    pub fn sample_bilinear(&self, u: f32, v: f32) -> [u8; 4] {
        if self.width == 0 || self.height == 0 || self.rgba.len() < (self.width * self.height * 4) as usize {
            return [255, 255, 255, 255];
        }
        let w = self.width as usize;
        let h = self.height as usize;
        let fx = (u.clamp(0.0, 1.0) * (w.saturating_sub(1)) as f32).clamp(0.0, (w - 1) as f32);
        let fy = (v.clamp(0.0, 1.0) * (h.saturating_sub(1)) as f32).clamp(0.0, (h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let px = |x: usize, y: usize| -> [f32; 4] {
            let i = (y * w + x) * 4;
            [
                self.rgba[i] as f32,
                self.rgba[i + 1] as f32,
                self.rgba[i + 2] as f32,
                self.rgba[i + 3] as f32,
            ]
        };
        let c00 = px(x0, y0);
        let c10 = px(x1, y0);
        let c01 = px(x0, y1);
        let c11 = px(x1, y1);
        let mut out = [255u8; 4];
        for ch in 0..4 {
            let a = c00[ch] + (c10[ch] - c00[ch]) * tx;
            let b = c01[ch] + (c11[ch] - c01[ch]) * tx;
            out[ch] = (a + (b - a) * ty).clamp(0.0, 255.0).round() as u8;
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct NumberKey {
    pub time: f32,  // 0.0..=1.0
    pub value: f32, // 0.0..=3.0
}

#[derive(Debug, Clone)]
pub struct NumberSequence {
    pub keys: Vec<NumberKey>,
}

impl NumberSequence {
    pub fn new(mut keys: Vec<NumberKey>) -> Self {
        if keys.is_empty() {
            keys.push(NumberKey { time: 0.0, value: 1.0 });
            keys.push(NumberKey { time: 1.0, value: 1.0 });
        }
        keys.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        Self { keys }
    }

    pub fn eval(&self, t: f32) -> f32 {
        if self.keys.is_empty() { return 1.0; }
        let t = t.clamp(0.0, 1.0);
        if t <= self.keys[0].time { return self.keys[0].value; }
        let last = self.keys.last().unwrap();
        if t >= last.time { return last.value; }
        for w in self.keys.windows(2) {
            if t >= w[0].time && t <= w[1].time {
                let span = (w[1].time - w[0].time).max(1e-5);
                let u = (t - w[0].time) / span;
                return w[0].value + (w[1].value - w[0].value) * u;
            }
        }
        last.value
    }
}

#[derive(Debug, Clone)]
pub struct ColorStop {
    pub time: f32, // 0.0..=1.0
    pub color: Color,
}

#[derive(Debug, Clone)]
pub struct ColorSequence {
    pub stops: Vec<ColorStop>,
}

impl ColorSequence {
    pub fn new(mut stops: Vec<ColorStop>) -> Self {
        if stops.is_empty() {
            stops.push(ColorStop { time: 0.0, color: Color::WHITE });
            stops.push(ColorStop { time: 1.0, color: Color::WHITE });
        }
        stops.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        Self { stops }
    }

    pub fn eval(&self, t: f32) -> Color {
        if self.stops.is_empty() { return Color::WHITE; }
        let t = t.clamp(0.0, 1.0);
        if t <= self.stops[0].time { return self.stops[0].color; }
        let last = self.stops.last().unwrap();
        if t >= last.time { return last.color; }
        for w in self.stops.windows(2) {
            if t >= w[0].time && t <= w[1].time {
                let span = (w[1].time - w[0].time).max(1e-5);
                let u = (t - w[0].time) / span;
                return Color::rgb(
                    w[0].color.r + (w[1].color.r - w[0].color.r) * u,
                    w[0].color.g + (w[1].color.g - w[0].color.g) * u,
                    w[0].color.b + (w[1].color.b - w[0].color.b) * u,
                );
            }
        }
        last.color
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmitterShape {
    Point,
    Sphere,
    Cone,
    Box,
    Ring,
}

impl EmitterShape {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Point => "Point",
            Self::Sphere => "Sphere",
            Self::Cone => "Cone",
            Self::Box => "Box",
            Self::Ring => "Ring",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "sphere" => Self::Sphere,
            "cone" | "cylinder" => Self::Cone,
            "box" | "cube" => Self::Box,
            "ring" | "disc" | "circle" => Self::Ring,
            _ => Self::Point,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeStyle {
    Volume,
    Surface,
}

impl ShapeStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Volume => "Volume",
            Self::Surface => "Surface",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "surface" => Self::Surface,
            _ => Self::Volume,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmissionDirection {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

impl EmissionDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom" | "down" => Self::Bottom,
            "front" | "forward" => Self::Front,
            "back" | "backward" => Self::Back,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Top,
        }
    }

    pub fn axis(self) -> Vec3 {
        match self {
            Self::Top => Vec3::new(0.0, 1.0, 0.0),
            Self::Bottom => Vec3::new(0.0, -1.0, 0.0),
            Self::Front => Vec3::new(0.0, 0.0, 1.0),
            Self::Back => Vec3::new(0.0, 0.0, -1.0),
            Self::Left => Vec3::new(-1.0, 0.0, 0.0),
            Self::Right => Vec3::new(1.0, 0.0, 0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleOrientation {
    FacingCamera,
    FacingCameraWorldUp,
    VelocityParallel,
    VelocityPerpendicular,
}

impl ParticleOrientation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FacingCamera => "FacingCamera",
            Self::FacingCameraWorldUp => "WorldUp",
            Self::VelocityParallel => "VelParallel",
            Self::VelocityPerpendicular => "VelPerp",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "worldup" | "facingcameraworldup" => Self::FacingCameraWorldUp,
            "velparallel" | "velocityparallel" => Self::VelocityParallel,
            "velperp" | "velocityperpendicular" => Self::VelocityPerpendicular,
            _ => Self::FacingCamera,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlipbookLayout {
    None,
    Grid2x2,
    Grid4x4,
    Grid8x8,
}

impl FlipbookLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Grid2x2 => "Grid2x2",
            Self::Grid4x4 => "Grid4x4",
            Self::Grid8x8 => "Grid8x8",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "grid2x2" | "2x2" => Self::Grid2x2,
            "grid4x4" | "4x4" => Self::Grid4x4,
            "grid8x8" | "8x8" => Self::Grid8x8,
            _ => Self::None,
        }
    }

    pub fn dims(self) -> (u32, u32) {
        match self {
            Self::None => (1, 1),
            Self::Grid2x2 => (2, 2),
            Self::Grid4x4 => (4, 4),
            Self::Grid8x8 => (8, 8),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlipbookMode {
    Loop,
    OneShot,
    PingPong,
    Random,
}

impl FlipbookMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loop => "Loop",
            Self::OneShot => "OneShot",
            Self::PingPong => "PingPong",
            Self::Random => "Random",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "oneshot" | "one_shot" => Self::OneShot,
            "pingpong" | "ping_pong" => Self::PingPong,
            "random" => Self::Random,
            _ => Self::Loop,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlipbookStyle {
    SoftGlow = 0,
    Fireball = 1,
    SmokePuff = 2,
    SparkStar = 3,
    EnergyRing = 4,
    ElectricBolt = 5,
}

impl FlipbookStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SoftGlow => "SoftGlow",
            Self::Fireball => "Fireball",
            Self::SmokePuff => "SmokePuff",
            Self::SparkStar => "SparkStar",
            Self::EnergyRing => "EnergyRing",
            Self::ElectricBolt => "ElectricBolt",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "fireball" | "fire" => Self::Fireball,
            "smokepuff" | "smoke" => Self::SmokePuff,
            "sparkstar" | "spark" | "star" => Self::SparkStar,
            "energyring" | "ring" => Self::EnergyRing,
            "electricbolt" | "bolt" | "electric" => Self::ElectricBolt,
            _ => Self::SoftGlow,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FlipbookConfig {
    pub style: FlipbookStyle,
    pub layout: FlipbookLayout,
    pub mode: FlipbookMode,
    pub rows: u32,
    pub cols: u32,
    pub fps: f32,
    pub play_over_life: bool,
    pub start_random: bool,
}

impl FlipbookConfig {
    pub fn default_single() -> Self {
        Self {
            style: FlipbookStyle::SoftGlow,
            layout: FlipbookLayout::None,
            mode: FlipbookMode::Loop,
            rows: 1,
            cols: 1,
            fps: 16.0,
            play_over_life: false,
            start_random: false,
        }
    }

    pub fn set_layout(&mut self, layout: FlipbookLayout) {
        self.layout = layout;
        let (r, c) = layout.dims();
        self.rows = r;
        self.cols = c;
    }

    pub fn sync_layout_from_dims(&mut self) {
        self.layout = match (self.rows, self.cols) {
            (2, 2) => FlipbookLayout::Grid2x2,
            (4, 4) => FlipbookLayout::Grid4x4,
            (8, 8) => FlipbookLayout::Grid8x8,
            (1, 1) => FlipbookLayout::None,
            _ => FlipbookLayout::Grid4x4,
        };
    }
}

impl Default for FlipbookConfig {
    fn default() -> Self {
        Self::default_single()
    }
}

#[derive(Debug, Clone)]
pub struct ForceFieldConfig {
    pub gravity: Vec3,
    pub wind: Vec3,
    pub vortex_strength: f32,
    pub turbulence: f32,
    pub drag: f32,
    pub attractor_strength: f32,
    pub floor_bounce: bool,
}

impl Default for ForceFieldConfig {
    fn default() -> Self {
        Self {
            gravity: Vec3::ZERO,
            wind: Vec3::ZERO,
            vortex_strength: 0.0,
            turbulence: 0.0,
            drag: 0.0,
            attractor_strength: 0.0,
            floor_bounce: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VfxNode {
    pub id: u32,
    pub kind: String,
    pub title: String,
    pub x: f32,
    pub y: f32,
    pub enabled: bool,
    pub inputs: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct CompositorConfig {
    pub enabled: bool,
    pub preset: String,
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub bloom: f32,
    pub vignette: f32,
    pub tint: [f32; 3],
}

impl Default for CompositorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: "Neutral".into(),
            exposure: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            bloom: 0.25,
            vignette: 0.0,
            tint: [1.0, 1.0, 1.0],
        }
    }
}

impl CompositorConfig {
    pub fn apply_preset(&mut self, name: &str) {
        match name.trim().to_ascii_lowercase().as_str() {
            "cinematic" => {
                self.enabled = true;
                self.preset = "Cinematic".into();
                self.exposure = 1.05;
                self.contrast = 1.18;
                self.saturation = 1.08;
                self.bloom = 0.45;
                self.vignette = 0.38;
                self.tint = [1.04, 1.0, 0.94];
            }
            "neon" | "neon glow" => {
                self.enabled = true;
                self.preset = "Neon Glow".into();
                self.exposure = 1.12;
                self.contrast = 1.24;
                self.saturation = 1.45;
                self.bloom = 1.15;
                self.vignette = 0.28;
                self.tint = [0.96, 1.0, 1.08];
            }
            "anime" | "anime vfx" => {
                self.enabled = true;
                self.preset = "Anime VFX".into();
                self.exposure = 1.18;
                self.contrast = 1.15;
                self.saturation = 1.35;
                self.bloom = 0.85;
                self.vignette = 0.14;
                self.tint = [1.02, 1.02, 1.05];
            }
            "noir" => {
                self.enabled = true;
                self.preset = "Noir".into();
                self.exposure = 0.98;
                self.contrast = 1.38;
                self.saturation = 0.08;
                self.bloom = 0.30;
                self.vignette = 0.55;
                self.tint = [0.95, 0.97, 1.02];
            }
            _ => {
                *self = Self::default();
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct VfxParticle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub lifetime: f32,
    pub base_size: f32,
    pub rot_deg: f32,
    pub rot_speed: f32,
    pub seed: f32,
}

#[derive(Debug, Clone)]
pub struct VfxEmitter {
    pub id: u64,
    pub name: String,
    pub parent_id: Option<u64>,
    pub enabled: bool,
    pub position: Vec3,
    pub shape: EmitterShape,
    pub shape_style: ShapeStyle,
    pub emission_dir: EmissionDirection,
    pub shape_radius: f32,
    pub rate: f32,            // particles per second
    pub lifetime: f32,        // seconds
    pub speed: f32,
    pub spread_deg: f32,
    pub base_size: f32,
    pub glow: f32,            // Roblox Brightness (0.2..6.0)
    pub light_emission: f32,  // Roblox LightEmission (0.0..1.0)
    pub squash: f32,          // Roblox Squash (-2.0..2.0)
    pub rot_speed: f32,       // Roblox RotSpeed (-360..360 deg/s)
    pub time_scale: f32,      // Roblox TimeScale (0.0..3.0)
    pub locked_to_part: bool, // Roblox LockedToPart
    pub orientation: ParticleOrientation,
    pub texture_name: String,
    pub custom_texture: Option<VfxTexture>,
    pub curve: [f32; 4],      // cubic-bezier time remap
    pub size_seq: NumberSequence,
    pub speed_seq: NumberSequence,
    pub opacity_seq: NumberSequence,
    pub color_seq: ColorSequence,
    pub flipbook: FlipbookConfig,
    pub forces: ForceFieldConfig,
    pub particles: Vec<VfxParticle>,
    pub emit_accum: f32,
}

impl VfxEmitter {
    /// Clean, neutral Roblox-style ParticleEmitter so the user configures it themselves (or applies a preset).
    pub fn new_default(id: u64) -> Self {
        let name = if id <= 1 {
            "ParticleEmitter".into()
        } else {
            format!("ParticleEmitter_{}", id)
        };
        Self {
            id,
            name,
            parent_id: None,
            enabled: true,
            position: Vec3::new(0.0, 0.5, 0.0),
            shape: EmitterShape::Box,
            shape_style: ShapeStyle::Volume,
            emission_dir: EmissionDirection::Top,
            shape_radius: 0.35,
            rate: 20.0,
            lifetime: 1.8,
            speed: 3.0,
            spread_deg: 18.0,
            base_size: 0.55,
            glow: 1.5,
            light_emission: 0.6,
            squash: 0.0,
            rot_speed: 0.0,
            time_scale: 1.0,
            locked_to_part: false,
            orientation: ParticleOrientation::FacingCamera,
            texture_name: "SoftGlow".into(),
            custom_texture: None,
            curve: [0.0, 0.0, 1.0, 1.0],
            size_seq: NumberSequence::new(vec![
                NumberKey { time: 0.0, value: 0.85 },
                NumberKey { time: 1.0, value: 0.85 },
            ]),
            speed_seq: NumberSequence::new(vec![
                NumberKey { time: 0.0, value: 1.0 },
                NumberKey { time: 1.0, value: 1.0 },
            ]),
            opacity_seq: NumberSequence::new(vec![
                NumberKey { time: 0.0, value: 1.0 },
                NumberKey { time: 0.8, value: 0.85 },
                NumberKey { time: 1.0, value: 0.0 },
            ]),
            color_seq: ColorSequence::new(vec![
                ColorStop { time: 0.0, color: Color::WHITE },
                ColorStop { time: 1.0, color: Color::rgb(0.88, 0.92, 1.0) },
            ]),
            flipbook: FlipbookConfig::default_single(),
            forces: ForceFieldConfig::default(),
            particles: Vec::new(),
            emit_accum: 0.0,
        }
    }

    pub fn preset_fire(id: u64) -> Self {
        let mut em = Self::new_default(id);
        em.apply_preset("fire");
        em
    }

    pub fn apply_preset(&mut self, preset: &str) {
        let keep_id = self.id;
        let keep_name = self.name.clone();
        let keep_parent = self.parent_id;
        let keep_pos = self.position;
        let keep_custom = self.custom_texture.clone();
        let keep_tex_name = self.texture_name.clone();

        *self = Self::new_default(keep_id);
        self.name = keep_name;
        self.parent_id = keep_parent;
        self.position = keep_pos;

        match preset.trim().to_ascii_lowercase().as_str() {
            "default" | "clean" | "particle" => {}
            "fire" => {
                self.shape = EmitterShape::Cone;
                self.shape_radius = 0.45;
                self.emission_dir = EmissionDirection::Top;
                self.rate = 48.0;
                self.lifetime = 1.4;
                self.speed = 2.2;
                self.spread_deg = 24.0;
                self.base_size = 0.65;
                self.glow = 1.9;
                self.light_emission = 0.85;
                self.rot_speed = 45.0;
                self.curve = [0.22, 0.85, 0.36, 1.0];
                self.size_seq = NumberSequence::new(vec![
                    NumberKey { time: 0.0, value: 0.45 },
                    NumberKey { time: 0.25, value: 1.15 },
                    NumberKey { time: 0.75, value: 0.85 },
                    NumberKey { time: 1.0, value: 0.05 },
                ]);
                self.speed_seq = NumberSequence::new(vec![
                    NumberKey { time: 0.0, value: 1.15 },
                    NumberKey { time: 1.0, value: 0.55 },
                ]);
                self.opacity_seq = NumberSequence::new(vec![
                    NumberKey { time: 0.0, value: 0.0 },
                    NumberKey { time: 0.15, value: 1.0 },
                    NumberKey { time: 0.75, value: 0.85 },
                    NumberKey { time: 1.0, value: 0.0 },
                ]);
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(1.0, 0.96, 0.65) },
                    ColorStop { time: 0.35, color: Color::rgb(1.0, 0.52, 0.10) },
                    ColorStop { time: 0.75, color: Color::rgb(0.85, 0.14, 0.04) },
                    ColorStop { time: 1.0, color: Color::rgb(0.16, 0.12, 0.12) },
                ]);
                self.texture_name = "Fireball".into();
                self.flipbook = FlipbookConfig {
                    style: FlipbookStyle::Fireball,
                    layout: FlipbookLayout::Grid4x4,
                    mode: FlipbookMode::OneShot,
                    rows: 4,
                    cols: 4,
                    fps: 18.0,
                    play_over_life: true,
                    start_random: false,
                };
                self.forces = ForceFieldConfig {
                    gravity: Vec3::new(0.0, 2.4, 0.0),
                    wind: Vec3::new(0.3, 0.0, 0.0),
                    vortex_strength: 0.55,
                    turbulence: 0.85,
                    drag: 0.35,
                    attractor_strength: 0.0,
                    floor_bounce: false,
                };
            }
            "smoke" => {
                self.shape = EmitterShape::Cone;
                self.shape_radius = 0.45;
                self.rate = 24.0;
                self.lifetime = 2.6;
                self.speed = 1.1;
                self.spread_deg = 28.0;
                self.base_size = 0.95;
                self.glow = 0.85;
                self.light_emission = 0.0;
                self.rot_speed = 25.0;
                self.size_seq = NumberSequence::new(vec![
                    NumberKey { time: 0.0, value: 0.35 },
                    NumberKey { time: 0.5, value: 1.1 },
                    NumberKey { time: 1.0, value: 1.8 },
                ]);
                self.opacity_seq = NumberSequence::new(vec![
                    NumberKey { time: 0.0, value: 0.0 },
                    NumberKey { time: 0.2, value: 0.85 },
                    NumberKey { time: 1.0, value: 0.0 },
                ]);
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.62, 0.66, 0.72) },
                    ColorStop { time: 0.6, color: Color::rgb(0.36, 0.39, 0.44) },
                    ColorStop { time: 1.0, color: Color::rgb(0.18, 0.20, 0.24) },
                ]);
                self.texture_name = "SmokePuff".into();
                self.flipbook = FlipbookConfig {
                    style: FlipbookStyle::SmokePuff,
                    layout: FlipbookLayout::Grid4x4,
                    mode: FlipbookMode::OneShot,
                    rows: 4,
                    cols: 4,
                    fps: 10.0,
                    play_over_life: true,
                    start_random: true,
                };
                self.forces.gravity = Vec3::new(0.0, 0.9, 0.0);
                self.forces.wind = Vec3::new(0.75, 0.0, 0.15);
                self.forces.turbulence = 1.1;
                self.forces.drag = 0.4;
            }
            "sparks" => {
                self.shape = EmitterShape::Sphere;
                self.shape_radius = 0.25;
                self.rate = 65.0;
                self.lifetime = 1.1;
                self.speed = 5.4;
                self.spread_deg = 75.0;
                self.base_size = 0.28;
                self.glow = 2.6;
                self.light_emission = 1.0;
                self.squash = 0.6;
                self.orientation = ParticleOrientation::VelocityParallel;
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(1.0, 1.0, 0.88) },
                    ColorStop { time: 0.4, color: Color::rgb(1.0, 0.72, 0.18) },
                    ColorStop { time: 1.0, color: Color::rgb(0.95, 0.24, 0.05) },
                ]);
                self.texture_name = "SparkStar".into();
                self.flipbook = FlipbookConfig {
                    style: FlipbookStyle::SparkStar,
                    layout: FlipbookLayout::Grid2x2,
                    mode: FlipbookMode::Loop,
                    rows: 2,
                    cols: 2,
                    fps: 24.0,
                    play_over_life: false,
                    start_random: true,
                };
                self.forces.gravity = Vec3::new(0.0, -9.8, 0.0);
                self.forces.drag = 0.25;
                self.forces.floor_bounce = true;
            }
            "nova" | "magic" => {
                self.shape = EmitterShape::Ring;
                self.shape_style = ShapeStyle::Surface;
                self.shape_radius = 1.25;
                self.rate = 55.0;
                self.lifetime = 1.6;
                self.speed = 1.8;
                self.spread_deg = 50.0;
                self.base_size = 0.55;
                self.glow = 2.4;
                self.light_emission = 0.95;
                self.curve = [0.16, 1.0, 0.30, 1.0];
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.55, 0.96, 1.0) },
                    ColorStop { time: 0.45, color: Color::rgb(0.32, 0.52, 1.0) },
                    ColorStop { time: 1.0, color: Color::rgb(0.76, 0.22, 1.0) },
                ]);
                self.texture_name = "EnergyRing".into();
                self.flipbook = FlipbookConfig {
                    style: FlipbookStyle::EnergyRing,
                    layout: FlipbookLayout::Grid4x4,
                    mode: FlipbookMode::OneShot,
                    rows: 4,
                    cols: 4,
                    fps: 20.0,
                    play_over_life: true,
                    start_random: false,
                };
                self.forces.gravity = Vec3::new(0.0, 0.8, 0.0);
                self.forces.vortex_strength = 3.2;
                self.forces.turbulence = 0.5;
            }
            "slash" => {
                self.shape = EmitterShape::Ring;
                self.shape_radius = 1.6;
                self.rate = 70.0;
                self.lifetime = 0.65;
                self.speed = 0.8;
                self.base_size = 0.48;
                self.glow = 2.8;
                self.light_emission = 1.0;
                self.squash = 0.8;
                self.curve = [0.85, 0.0, 0.15, 1.0];
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.95, 0.98, 1.0) },
                    ColorStop { time: 0.35, color: Color::rgb(0.22, 0.82, 1.0) },
                    ColorStop { time: 1.0, color: Color::rgb(0.18, 0.12, 0.85) },
                ]);
                self.texture_name = "ElectricBolt".into();
                self.flipbook = FlipbookConfig {
                    style: FlipbookStyle::ElectricBolt,
                    layout: FlipbookLayout::Grid4x4,
                    mode: FlipbookMode::Loop,
                    rows: 4,
                    cols: 4,
                    fps: 28.0,
                    play_over_life: false,
                    start_random: true,
                };
                self.forces.vortex_strength = 5.5;
            }
            "snow" | "rain" => {
                self.position = Vec3::new(keep_pos.x, keep_pos.y.max(4.5), keep_pos.z);
                self.shape = EmitterShape::Box;
                self.shape_radius = 4.2;
                self.emission_dir = EmissionDirection::Bottom;
                self.rate = 60.0;
                self.lifetime = 3.2;
                self.speed = 0.4;
                self.base_size = 0.22;
                self.glow = 1.2;
                self.light_emission = 0.35;
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.92, 0.97, 1.0) },
                    ColorStop { time: 1.0, color: Color::rgb(0.68, 0.84, 1.0) },
                ]);
                self.texture_name = "SoftGlow".into();
                self.flipbook = FlipbookConfig::default_single();
                self.forces.gravity = Vec3::new(0.0, -2.2, 0.0);
                self.forces.wind = Vec3::new(0.8, 0.0, 0.3);
                self.forces.turbulence = 1.2;
            }
            _ => {}
        }

        if let Some(ct) = keep_custom {
            self.custom_texture = Some(ct);
            self.texture_name = keep_tex_name;
        }
    }
}

#[derive(Debug, Clone)]
pub struct VfxSystem {
    pub playing: bool,
    pub emitters: Vec<VfxEmitter>,
    pub selected_emitter: usize,
    pub nodes: Vec<VfxNode>,
    pub compositor: CompositorConfig,
    pub rng_state: u64,
    pub next_emitter_id: u64,
    pub time: f32,
}

impl Default for VfxSystem {
    fn default() -> Self {
        Self {
            playing: false,
            emitters: Vec::new(),
            selected_emitter: 0,
            nodes: default_vfx_nodes(),
            compositor: CompositorConfig::default(),
            rng_state: 0x5EED_F026_1234_5678,
            next_emitter_id: 1,
            time: 0.0,
        }
    }
}

pub fn default_vfx_nodes() -> Vec<VfxNode> {
    vec![
        VfxNode { id: 1, kind: "Emitter".into(), title: "Particle Emitter".into(), x: 24.0, y: 36.0, enabled: true, inputs: vec![] },
        VfxNode { id: 2, kind: "NumberSeq".into(), title: "Number Sequence".into(), x: 24.0, y: 126.0, enabled: true, inputs: vec![] },
        VfxNode { id: 3, kind: "ColorRamp".into(), title: "Color Sequence".into(), x: 185.0, y: 126.0, enabled: true, inputs: vec![] },
        VfxNode { id: 4, kind: "ForceField".into(), title: "Sim Forces".into(), x: 185.0, y: 36.0, enabled: true, inputs: vec![1] },
        VfxNode { id: 5, kind: "Flipbook".into(), title: "Flipbook Atlas".into(), x: 345.0, y: 126.0, enabled: true, inputs: vec![2, 3] },
        VfxNode { id: 6, kind: "Compositor".into(), title: "Compositor".into(), x: 345.0, y: 36.0, enabled: true, inputs: vec![4, 5] },
        VfxNode { id: 7, kind: "Output".into(), title: "VFX Output".into(), x: 505.0, y: 78.0, enabled: true, inputs: vec![6] },
    ]
}

impl VfxSystem {
    fn rand_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((v >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn rand_signed(&mut self) -> f32 {
        self.rand_f32() * 2.0 - 1.0
    }

    pub fn node_enabled(&self, kind: &str) -> bool {
        self.nodes
            .iter()
            .find(|n| n.kind.eq_ignore_ascii_case(kind))
            .map(|n| n.enabled)
            .unwrap_or(true)
    }

    pub fn ensure_default_emitter(&mut self) -> usize {
        if self.emitters.is_empty() {
            let id = self.next_emitter_id;
            self.next_emitter_id += 1;
            self.emitters.push(VfxEmitter::new_default(id));
            self.selected_emitter = 0;
        }
        self.selected_emitter.min(self.emitters.len() - 1)
    }

    pub fn add_emitter(&mut self, preset: &str) -> usize {
        let id = self.next_emitter_id;
        self.next_emitter_id += 1;
        let mut em = VfxEmitter::new_default(id);
        let p = preset.trim().to_ascii_lowercase();
        if !p.is_empty() && p != "default" && p != "particle" {
            em.apply_preset(&p);
        }
        self.emitters.push(em);
        self.selected_emitter = self.emitters.len() - 1;
        self.playing = true;
        self.selected_emitter
    }

    pub fn selected(&self) -> Option<&VfxEmitter> {
        self.emitters.get(self.selected_emitter)
    }

    pub fn selected_mut(&mut self) -> Option<&mut VfxEmitter> {
        let idx = self.selected_emitter;
        self.emitters.get_mut(idx)
    }

    pub fn total_particles(&self) -> usize {
        self.emitters.iter().map(|e| e.particles.len()).sum()
    }

    pub fn reset(&mut self) {
        for e in &mut self.emitters {
            e.particles.clear();
            e.emit_accum = 0.0;
        }
        self.time = 0.0;
    }

    pub fn burst(&mut self, count: u32) {
        let idx = self.ensure_default_emitter();
        let count = count.clamp(1, 120);
        for _ in 0..count {
            self.spawn_one(idx);
        }
        self.playing = true;
    }

    fn spawn_one(&mut self, em_idx: usize) {
        if em_idx >= self.emitters.len() { return; }
        if self.emitters[em_idx].particles.len() >= 360 { return; }

        let shape = self.emitters[em_idx].shape;
        let shape_style = self.emitters[em_idx].shape_style;
        let em_dir = self.emitters[em_idx].emission_dir.axis();
        let radius = self.emitters[em_idx].shape_radius;
        let origin = self.emitters[em_idx].position;
        let speed = self.emitters[em_idx].speed;
        let spread = self.emitters[em_idx].spread_deg.to_radians();
        let base_size = self.emitters[em_idx].base_size;
        let life = self.emitters[em_idx].lifetime.max(0.1);
        let rot_spd_cfg = self.emitters[em_idx].rot_speed;

        let r1 = self.rand_f32();
        let r2 = self.rand_f32();
        let r3 = self.rand_signed();
        let r4 = self.rand_signed();
        let r5 = self.rand_signed();
        let r6 = self.rand_f32();

        let angle = r1 * std::f32::consts::TAU;
        let offset = match shape {
            EmitterShape::Point => Vec3::ZERO,
            EmitterShape::Ring => {
                let rad = if shape_style == ShapeStyle::Surface { radius } else { radius * r2.sqrt() };
                Vec3::new(angle.cos() * rad, 0.0, angle.sin() * rad)
            }
            EmitterShape::Cone => {
                let rad = if shape_style == ShapeStyle::Surface { radius } else { radius * r2.sqrt() };
                Vec3::new(angle.cos() * rad, 0.0, angle.sin() * rad)
            }
            EmitterShape::Box => {
                if shape_style == ShapeStyle::Surface {
                    let face = (r6 * 6.0) as u32 % 6;
                    match face {
                        0 => Vec3::new(radius, r4 * radius, r5 * radius),
                        1 => Vec3::new(-radius, r4 * radius, r5 * radius),
                        2 => Vec3::new(r3 * radius, radius, r5 * radius),
                        3 => Vec3::new(r3 * radius, -radius, r5 * radius),
                        4 => Vec3::new(r3 * radius, r4 * radius, radius),
                        _ => Vec3::new(r3 * radius, r4 * radius, -radius),
                    }
                } else {
                    Vec3::new(r3 * radius, r4 * radius * 0.25, r5 * radius)
                }
            }
            EmitterShape::Sphere => {
                let dir = Vec3::new(r3, r4, r5).normalize();
                let rad = if shape_style == ShapeStyle::Surface { radius } else { radius * r2.cbrt() };
                dir * rad
            }
        };

        let up_ref = if em_dir.y.abs() < 0.95 { Vec3::Y } else { Vec3::X };
        let tang_u = em_dir.cross(up_ref).normalize();
        let tang_v = em_dir.cross(tang_u).normalize();

        let dir = match shape {
            EmitterShape::Sphere => {
                let d = if offset.length() > 1e-4 { offset.normalize() } else { em_dir };
                (d * 0.65 + em_dir * 0.35).normalize()
            }
            _ => {
                let tilt = spread * r2;
                let sin_t = tilt.sin();
                (em_dir * tilt.cos() + (tang_u * angle.cos() + tang_v * angle.sin()) * sin_t).normalize()
            }
        };

        let p = VfxParticle {
            pos: origin + offset,
            vel: dir * (speed * (0.75 + 0.5 * r6)),
            age: 0.0,
            lifetime: life * (0.8 + 0.4 * r1),
            base_size: base_size * (0.8 + 0.4 * r2),
            rot_deg: if rot_spd_cfg.abs() > 0.1 { r1 * 360.0 } else { 0.0 },
            rot_speed: if rot_spd_cfg.abs() > 0.1 { rot_spd_cfg * (0.7 + 0.6 * r6) } else { 0.0 },
            seed: r6,
        };
        self.emitters[em_idx].particles.push(p);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        if !self.playing || self.emitters.is_empty() || !self.node_enabled("Output") {
            return false;
        }
        let base_dt = dt.clamp(0.001, 0.05);
        self.time += base_dt;
        let emitter_on = self.node_enabled("Emitter");
        let forces_on = self.node_enabled("ForceField");
        let num_seq_on = self.node_enabled("NumberSeq");

        let count = self.emitters.len();
        for ei in 0..count {
            if !self.emitters[ei].enabled { continue; }
            let ts = self.emitters[ei].time_scale.clamp(0.0, 3.0);
            let dt = base_dt * ts;
            if dt <= 1e-6 { continue; }

            if emitter_on {
                self.emitters[ei].emit_accum += self.emitters[ei].rate * dt;
                let to_spawn = (self.emitters[ei].emit_accum as u32).min(24);
                self.emitters[ei].emit_accum -= to_spawn as f32;
                for _ in 0..to_spawn {
                    self.spawn_one(ei);
                }
            }

            let em = &mut self.emitters[ei];
            let origin = em.position;
            let forces = em.forces.clone();
            let curve = em.curve;
            let time = self.time;

            for p in &mut em.particles {
                p.age += dt;
                let raw_t = (p.age / p.lifetime.max(0.05)).clamp(0.0, 1.0);
                let ct = eval_cubic_bezier(raw_t, curve).clamp(0.0, 1.0);
                let spd_mul = if num_seq_on { em.speed_seq.eval(ct).max(0.05) } else { 1.0 };

                if forces_on {
                    p.vel += (forces.gravity + forces.wind) * dt;

                    if forces.vortex_strength.abs() > 1e-3 {
                        let rel = p.pos - origin;
                        let tang = Vec3::new(-rel.z, 0.0, rel.x);
                        let len = tang.length();
                        if len > 1e-4 {
                            p.vel += tang * (forces.vortex_strength * dt / len.max(0.3));
                        }
                    }

                    if forces.turbulence > 1e-3 {
                        let ph = time * 3.0 + p.seed * 19.0;
                        let nx = (p.pos.y * 2.4 + ph).sin();
                        let ny = (p.pos.z * 2.4 - ph * 0.8).cos();
                        let nz = (p.pos.x * 2.4 + ph * 1.1).sin();
                        p.vel += Vec3::new(nx, ny * 0.4, nz) * (forces.turbulence * 2.5 * dt);
                    }

                    if forces.attractor_strength.abs() > 1e-3 {
                        let to_o = origin - p.pos;
                        let d = to_o.length().max(0.25);
                        p.vel += to_o * (forces.attractor_strength * dt / d);
                    }

                    let damp = (1.0 - forces.drag.clamp(0.0, 4.0) * dt).clamp(0.1, 1.0);
                    p.vel = p.vel * damp;
                }

                p.pos += p.vel * (dt * spd_mul);
                p.rot_deg += p.rot_speed * dt;

                if forces_on && forces.floor_bounce && p.pos.y < 0.04 {
                    p.pos.y = 0.04;
                    if p.vel.y < 0.0 {
                        p.vel.y = -p.vel.y * 0.52;
                        p.vel.x *= 0.82;
                        p.vel.z *= 0.82;
                    }
                }
            }
            em.particles.retain(|p| p.age < p.lifetime);
        }
        true
    }

    pub fn append_billboard_vertices(&self, cam_right: Vec3, cam_up: Vec3, out: &mut Vec<f32>) {
        let empty = HashMap::new();
        self.append_billboard_vertices_with_atlas(cam_right, cam_up, &empty, out);
    }

    pub fn append_billboard_vertices_with_atlas(
        &self,
        cam_right: Vec3,
        cam_up: Vec3,
        tex_rects: &HashMap<u64, (f32, f32, f32, f32)>,
        out: &mut Vec<f32>,
    ) {
        if !self.node_enabled("Output") { return; }
        let color_on = self.node_enabled("ColorRamp");
        let num_on = self.node_enabled("NumberSeq");
        let fb_on = self.node_enabled("Flipbook");

        let cam_fwd = cam_right.cross(cam_up).normalize();

        for em in &self.emitters {
            if !em.enabled { continue; }
            let style_f = if fb_on { em.flipbook.style as u32 as f32 } else { 0.0 };
            let rows = em.flipbook.rows.max(1);
            let cols = em.flipbook.cols.max(1);
            let total_frames = (rows * cols).max(1);
            let custom_rect = tex_rects.get(&em.id).copied();

            let sq = em.squash.clamp(-2.0, 2.0);
            let sx = 2.0f32.powf(-sq * 0.45);
            let sy = 2.0f32.powf(sq * 0.45);

            for p in &em.particles {
                let raw_t = (p.age / p.lifetime.max(0.05)).clamp(0.0, 1.0);
                let ct = eval_cubic_bezier(raw_t, em.curve).clamp(0.0, 1.0);
                let size_mul = if num_on { em.size_seq.eval(ct).max(0.01) } else { 1.0 };
                let opacity = if num_on { em.opacity_seq.eval(ct).clamp(0.0, 1.0) } else { 1.0 - raw_t };
                if opacity <= 0.02 { continue; }

                let col = if color_on { em.color_seq.eval(ct) } else { Color::WHITE };
                let half_x = p.base_size * size_mul * 0.5 * sx;
                let half_y = p.base_size * size_mul * 0.5 * sy;

                let (base_r, base_u) = match em.orientation {
                    ParticleOrientation::FacingCamera => (cam_right, cam_up),
                    ParticleOrientation::FacingCameraWorldUp => {
                        let r = Vec3::new(cam_right.x, 0.0, cam_right.z);
                        let r = if r.length() > 1e-4 { r.normalize() } else { Vec3::X };
                        (r, Vec3::Y)
                    }
                    ParticleOrientation::VelocityParallel => {
                        let v_len = p.vel.length();
                        if v_len > 1e-3 {
                            let vu = p.vel / v_len;
                            let vr = vu.cross(cam_fwd);
                            let vr = if vr.length() > 1e-4 { vr.normalize() } else { cam_right };
                            (vr, vu)
                        } else {
                            (cam_right, cam_up)
                        }
                    }
                    ParticleOrientation::VelocityPerpendicular => {
                        let v_len = p.vel.length();
                        if v_len > 1e-3 {
                            let vn = p.vel / v_len;
                            let up_r = if vn.y.abs() < 0.95 { Vec3::Y } else { Vec3::X };
                            let vr = vn.cross(up_r).normalize();
                            let vu = vn.cross(vr).normalize();
                            (vr, vu)
                        } else {
                            (cam_right, cam_up)
                        }
                    }
                };

                let (sr, cr) = p.rot_deg.to_radians().sin_cos();
                let rx = base_r * cr + base_u * sr;
                let ry = base_u * cr - base_r * sr;

                let p00 = p.pos - rx * half_x - ry * half_y;
                let p10 = p.pos + rx * half_x - ry * half_y;
                let p11 = p.pos + rx * half_x + ry * half_y;
                let p01 = p.pos - rx * half_x + ry * half_y;

                let start_off = if em.flipbook.start_random { (p.seed * total_frames as f32) as u32 } else { 0 };
                let frame_idx: u32 = if !fb_on || total_frames <= 1 {
                    0
                } else {
                    match em.flipbook.mode {
                        FlipbookMode::OneShot => {
                            let f = (raw_t * total_frames as f32).floor() as u32;
                            f.min(total_frames - 1)
                        }
                        FlipbookMode::Loop => {
                            let step = (p.age * em.flipbook.fps.max(1.0)).floor() as u32;
                            (step + start_off) % total_frames
                        }
                        FlipbookMode::PingPong => {
                            let span = (total_frames * 2).saturating_sub(2).max(1);
                            let step = ((p.age * em.flipbook.fps.max(1.0)).floor() as u32 + start_off) % span;
                            if step < total_frames { step } else { span - step }
                        }
                        FlipbookMode::Random => {
                            let tick = (p.age * em.flipbook.fps.max(1.0)).floor() as u32;
                            let h = tick.wrapping_mul(2654435761) ^ ((p.seed * 65535.0) as u32);
                            h % total_frames
                        }
                    }
                };

                let n = [0.0, 1.0, 0.0];
                let c = [col.r, col.g, col.b];

                if let Some((u0, v0, us, vs)) = custom_rect {
                    let fc = frame_idx % cols;
                    let fr = frame_idx / cols;
                    let cu0 = u0 + (fc as f32 / cols as f32) * us;
                    let cu1 = u0 + ((fc + 1) as f32 / cols as f32) * us;
                    let cv0 = v0 + (fr as f32 / rows as f32) * vs;
                    let cv1 = v0 + ((fr + 1) as f32 / rows as f32) * vs;
                    let m = [em.light_emission.clamp(0.0, 1.0), opacity, em.glow.clamp(0.2, 6.0)];
                    let verts = [
                        (p00, -4.0 - cu0, cv1),
                        (p10, -4.0 - cu1, cv1),
                        (p11, -4.0 - cu1, cv0),
                        (p00, -4.0 - cu0, cv1),
                        (p11, -4.0 - cu1, cv0),
                        (p01, -4.0 - cu0, cv0),
                    ];
                    for (vp, uvx, uvy) in verts {
                        out.extend_from_slice(&[
                            vp.x, vp.y, vp.z,
                            n[0], n[1], n[2],
                            c[0], c[1], c[2],
                            m[0], m[1], m[2],
                            uvx, uvy,
                        ]);
                    }
                } else {
                    let phase = (frame_idx as f32) / (total_frames as f32).max(1.0);
                    let glow_alpha = (opacity * em.glow * (0.65 + 0.55 * em.light_emission)).clamp(0.0, 4.5);
                    let m = [style_f, phase, glow_alpha];
                    let verts = [
                        (p00, -2.0, 0.0),
                        (p10, -3.0, 0.0),
                        (p11, -3.0, 1.0),
                        (p00, -2.0, 0.0),
                        (p11, -3.0, 1.0),
                        (p01, -2.0, 1.0),
                    ];
                    for (vp, uvx, uvy) in verts {
                        out.extend_from_slice(&[
                            vp.x, vp.y, vp.z,
                            n[0], n[1], n[2],
                            c[0], c[1], c[2],
                            m[0], m[1], m[2],
                            uvx, uvy,
                        ]);
                    }
                }
            }
        }
    }

    pub fn to_json(&self) -> String {
        let ems: Vec<String> = self.emitters.iter().enumerate().map(|(i, e)| {
            let pid_s = e.parent_id.map(|v| v.to_string()).unwrap_or_else(|| "null".into());
            format!(
                r#"{{"idx":{},"id":{},"name":"{}","parent_id":{},"enabled":{},"count":{}}}"#,
                i, e.id, e.name.replace('"', "'"), pid_s, e.enabled, e.particles.len()
            )
        }).collect();

        let sel_json = if let Some(e) = self.selected() {
            let fmt_seq = |seq: &NumberSequence| -> String {
                seq.keys.iter().map(|k| format!(r#"{{"t":{:.3},"v":{:.3}}}"#, k.time, k.value)).collect::<Vec<_>>().join(",")
            };
            let cols: Vec<String> = e.color_seq.stops.iter().map(|s| {
                format!(r#"{{"t":{:.3},"c":[{:.3},{:.3},{:.3}]}}"#, s.time, s.color.r, s.color.g, s.color.b)
            }).collect();
            let (tw, th) = e.custom_texture.as_ref().map(|t| (t.width, t.height)).unwrap_or((0, 0));
            format!(
                r#"{{"id":{},"name":"{}","enabled":{},"pos":[{:.2},{:.2},{:.2}],"shape":"{}","shape_style":"{}","emission_dir":"{}","orientation":"{}","radius":{:.2},"rate":{:.1},"lifetime":{:.2},"speed":{:.2},"spread":{:.1},"size":{:.2},"glow":{:.2},"light_emission":{:.2},"squash":{:.2},"rot_speed":{:.1},"time_scale":{:.2},"locked_to_part":{},"texture_name":"{}","has_custom_texture":{},"tex_w":{},"tex_h":{},"curve":[{:.3},{:.3},{:.3},{:.3}],"size_seq":[{}],"speed_seq":[{}],"opacity_seq":[{}],"color_seq":[{}],"flipbook":{{"style":"{}","layout":"{}","mode":"{}","rows":{},"cols":{},"fps":{:.1},"over_life":{},"start_random":{}}},"forces":{{"grav":[{:.2},{:.2},{:.2}],"wind":[{:.2},{:.2},{:.2}],"vortex":{:.2},"turb":{:.2},"drag":{:.2},"attract":{:.2},"floor_bounce":{}}}}}"#,
                e.id, e.name.replace('"', "'"), e.enabled,
                e.position.x, e.position.y, e.position.z,
                e.shape.as_str(), e.shape_style.as_str(), e.emission_dir.as_str(), e.orientation.as_str(),
                e.shape_radius, e.rate, e.lifetime, e.speed, e.spread_deg, e.base_size,
                e.glow, e.light_emission, e.squash, e.rot_speed, e.time_scale, e.locked_to_part,
                e.texture_name.replace('"', "'"), e.custom_texture.is_some(), tw, th,
                e.curve[0], e.curve[1], e.curve[2], e.curve[3],
                fmt_seq(&e.size_seq), fmt_seq(&e.speed_seq), fmt_seq(&e.opacity_seq),
                cols.join(","),
                e.flipbook.style.as_str(), e.flipbook.layout.as_str(), e.flipbook.mode.as_str(),
                e.flipbook.rows, e.flipbook.cols, e.flipbook.fps, e.flipbook.play_over_life, e.flipbook.start_random,
                e.forces.gravity.x, e.forces.gravity.y, e.forces.gravity.z,
                e.forces.wind.x, e.forces.wind.y, e.forces.wind.z,
                e.forces.vortex_strength, e.forces.turbulence, e.forces.drag, e.forces.attractor_strength, e.forces.floor_bounce,
            )
        } else {
            "null".into()
        };

        let nodes_j: Vec<String> = self.nodes.iter().map(|n| {
            let ins: Vec<String> = n.inputs.iter().map(|id| id.to_string()).collect();
            format!(
                r#"{{"id":{},"kind":"{}","title":"{}","x":{:.1},"y":{:.1},"enabled":{},"inputs":[{}]}}"#,
                n.id, n.kind, n.title, n.x, n.y, n.enabled, ins.join(",")
            )
        }).collect();

        let c = &self.compositor;
        format!(
            r#"{{"playing":{},"selected_idx":{},"total_particles":{},"emitters":[{}],"selected":{},"nodes":[{}],"compositor":{{"enabled":{},"preset":"{}","exposure":{:.2},"contrast":{:.2},"saturation":{:.2},"bloom":{:.2},"vignette":{:.2},"tint":[{:.2},{:.2},{:.2}]}}}}"#,
            self.playing,
            self.selected_emitter,
            self.total_particles(),
            ems.join(","),
            sel_json,
            nodes_j.join(","),
            c.enabled, c.preset, c.exposure, c.contrast, c.saturation, c.bloom, c.vignette,
            c.tint[0], c.tint[1], c.tint[2],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences_and_vfx_simulation_work() {
        let ns = NumberSequence::new(vec![
            NumberKey { time: 0.0, value: 0.2 },
            NumberKey { time: 0.5, value: 1.2 },
            NumberKey { time: 1.0, value: 0.0 },
        ]);
        assert!((ns.eval(0.25) - 0.7).abs() < 1e-4);

        let cs = ColorSequence::new(vec![
            ColorStop { time: 0.0, color: Color::rgb(1.0, 0.0, 0.0) },
            ColorStop { time: 1.0, color: Color::rgb(0.0, 0.0, 1.0) },
        ]);
        let mid = cs.eval(0.5);
        assert!((mid.r - 0.5).abs() < 1e-4 && (mid.b - 0.5).abs() < 1e-4);

        let mut sys = VfxSystem::default();
        sys.add_emitter("default");
        sys.burst(20);
        for _ in 0..30 {
            assert!(sys.step(1.0 / 60.0));
        }
        assert!(sys.total_particles() >= 20);

        let mut vbuf = Vec::new();
        sys.append_billboard_vertices(Vec3::X, Vec3::Y, &mut vbuf);
        assert!(vbuf.len() >= 20 * 6 * 14);
        assert!(vbuf[12] <= -1.9, "VFX uv.x should encode billboard marker <= -2.0");

        let em_id = sys.emitters[0].id;
        sys.emitters[0].flipbook.set_layout(FlipbookLayout::Grid2x2);
        let mut rects = HashMap::new();
        rects.insert(em_id, (0.0, 0.0, 0.5, 0.5));
        let mut vbuf_tex = Vec::new();
        sys.append_billboard_vertices_with_atlas(Vec3::X, Vec3::Y, &rects, &mut vbuf_tex);
        assert!(vbuf_tex[12] <= -3.9, "Custom textured VFX uv.x should encode <= -4.0");
    }
}
