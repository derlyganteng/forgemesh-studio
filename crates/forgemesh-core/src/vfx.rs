//! ForgeMesh Studio v5.2.0 — Pure-Rust Blender/Studio VFX Engine:
//! - Particle Emitters (Point / Sphere / Cone / Box / Ring) with 6 studio presets.
//! - NumberSequence (multi-keypoint envelope for Size, Speed, Opacity over lifetime).
//! - ColorSequence (multi-stop gradient ColorRamp over lifetime).
//! - Cubic-Bezier VFX Curve time remapping.
//! - Procedural Flipbook Spritesheet (6 animated styles, configurable Rows x Cols & FPS).
//! - Simulation Force Fields (Gravity, Wind, Vortex, Turbulence, Drag, Attractor, Floor Bounce).
//! - Blender-style VFX Node Graph (live node bypass/enable state + layout).
//! - Blender Compositor post-processing config (Bloom, Exposure, Contrast, Saturation, Vignette, Tint).

use crate::anim::eval_cubic_bezier;
use crate::math::{Color, Vec3};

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
            "cone" => Self::Cone,
            "box" | "cube" => Self::Box,
            "ring" | "circle" => Self::Ring,
            _ => Self::Point,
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
    pub rows: u32,
    pub cols: u32,
    pub fps: f32,
    pub play_over_life: bool,
}

impl Default for FlipbookConfig {
    fn default() -> Self {
        Self {
            style: FlipbookStyle::Fireball,
            rows: 4,
            cols: 4,
            fps: 16.0,
            play_over_life: true,
        }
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
            gravity: Vec3::new(0.0, 2.2, 0.0),
            wind: Vec3::new(0.25, 0.0, 0.0),
            vortex_strength: 0.4,
            turbulence: 0.65,
            drag: 0.35,
            attractor_strength: 0.0,
            floor_bounce: true,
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
    pub enabled: bool,
    pub position: Vec3,
    pub shape: EmitterShape,
    pub shape_radius: f32,
    pub rate: f32,          // particles per second
    pub lifetime: f32,      // seconds
    pub speed: f32,
    pub spread_deg: f32,
    pub base_size: f32,
    pub glow: f32,          // light emission boost 0.5..3.0
    pub curve: [f32; 4],    // cubic-bezier time remap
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
    pub fn preset_fire(id: u64) -> Self {
        Self {
            id,
            name: "VFX_Fire".into(),
            enabled: true,
            position: Vec3::new(0.0, 0.2, 0.0),
            shape: EmitterShape::Cone,
            shape_radius: 0.45,
            rate: 48.0,
            lifetime: 1.4,
            speed: 2.2,
            spread_deg: 24.0,
            base_size: 0.65,
            glow: 1.9,
            curve: [0.22, 0.85, 0.36, 1.0],
            size_seq: NumberSequence::new(vec![
                NumberKey { time: 0.0, value: 0.45 },
                NumberKey { time: 0.25, value: 1.15 },
                NumberKey { time: 0.75, value: 0.85 },
                NumberKey { time: 1.0, value: 0.05 },
            ]),
            speed_seq: NumberSequence::new(vec![
                NumberKey { time: 0.0, value: 1.15 },
                NumberKey { time: 1.0, value: 0.55 },
            ]),
            opacity_seq: NumberSequence::new(vec![
                NumberKey { time: 0.0, value: 0.0 },
                NumberKey { time: 0.15, value: 1.0 },
                NumberKey { time: 0.75, value: 0.85 },
                NumberKey { time: 1.0, value: 0.0 },
            ]),
            color_seq: ColorSequence::new(vec![
                ColorStop { time: 0.0, color: Color::rgb(1.0, 0.96, 0.65) },
                ColorStop { time: 0.35, color: Color::rgb(1.0, 0.52, 0.10) },
                ColorStop { time: 0.75, color: Color::rgb(0.85, 0.14, 0.04) },
                ColorStop { time: 1.0, color: Color::rgb(0.16, 0.12, 0.12) },
            ]),
            flipbook: FlipbookConfig { style: FlipbookStyle::Fireball, rows: 4, cols: 4, fps: 18.0, play_over_life: true },
            forces: ForceFieldConfig {
                gravity: Vec3::new(0.0, 2.4, 0.0),
                wind: Vec3::new(0.3, 0.0, 0.0),
                vortex_strength: 0.55,
                turbulence: 0.85,
                drag: 0.35,
                attractor_strength: 0.0,
                floor_bounce: false,
            },
            particles: Vec::new(),
            emit_accum: 0.0,
        }
    }

    pub fn apply_preset(&mut self, preset: &str) {
        let id = self.id;
        match preset.trim().to_ascii_lowercase().as_str() {
            "smoke" => {
                *self = Self::preset_fire(id);
                self.name = "VFX_Smoke".into();
                self.rate = 24.0;
                self.lifetime = 2.6;
                self.speed = 1.1;
                self.base_size = 0.95;
                self.glow = 0.75;
                self.size_seq = NumberSequence::new(vec![
                    NumberKey { time: 0.0, value: 0.35 },
                    NumberKey { time: 0.5, value: 1.1 },
                    NumberKey { time: 1.0, value: 1.8 },
                ]);
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.62, 0.66, 0.72) },
                    ColorStop { time: 0.6, color: Color::rgb(0.36, 0.39, 0.44) },
                    ColorStop { time: 1.0, color: Color::rgb(0.18, 0.20, 0.24) },
                ]);
                self.flipbook = FlipbookConfig { style: FlipbookStyle::SmokePuff, rows: 4, cols: 4, fps: 10.0, play_over_life: true };
                self.forces.gravity = Vec3::new(0.0, 0.9, 0.0);
                self.forces.wind = Vec3::new(0.75, 0.0, 0.15);
                self.forces.turbulence = 1.1;
            }
            "sparks" => {
                *self = Self::preset_fire(id);
                self.name = "VFX_Sparks".into();
                self.shape = EmitterShape::Sphere;
                self.shape_radius = 0.25;
                self.rate = 65.0;
                self.lifetime = 1.1;
                self.speed = 5.4;
                self.spread_deg = 75.0;
                self.base_size = 0.26;
                self.glow = 2.6;
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(1.0, 1.0, 0.88) },
                    ColorStop { time: 0.4, color: Color::rgb(1.0, 0.72, 0.18) },
                    ColorStop { time: 1.0, color: Color::rgb(0.95, 0.24, 0.05) },
                ]);
                self.flipbook = FlipbookConfig { style: FlipbookStyle::SparkStar, rows: 2, cols: 2, fps: 24.0, play_over_life: true };
                self.forces.gravity = Vec3::new(0.0, -9.8, 0.0);
                self.forces.vortex_strength = 0.0;
                self.forces.floor_bounce = true;
            }
            "nova" | "magic" => {
                *self = Self::preset_fire(id);
                self.name = "VFX_MagicNova".into();
                self.shape = EmitterShape::Ring;
                self.shape_radius = 1.25;
                self.rate = 55.0;
                self.lifetime = 1.6;
                self.speed = 1.8;
                self.spread_deg = 50.0;
                self.base_size = 0.55;
                self.glow = 2.4;
                self.curve = [0.16, 1.0, 0.30, 1.0];
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.55, 0.96, 1.0) },
                    ColorStop { time: 0.45, color: Color::rgb(0.32, 0.52, 1.0) },
                    ColorStop { time: 1.0, color: Color::rgb(0.76, 0.22, 1.0) },
                ]);
                self.flipbook = FlipbookConfig { style: FlipbookStyle::EnergyRing, rows: 4, cols: 4, fps: 20.0, play_over_life: true };
                self.forces.gravity = Vec3::new(0.0, 0.8, 0.0);
                self.forces.vortex_strength = 3.2;
                self.forces.turbulence = 0.5;
            }
            "slash" => {
                *self = Self::preset_fire(id);
                self.name = "VFX_SlashTrail".into();
                self.shape = EmitterShape::Ring;
                self.shape_radius = 1.6;
                self.rate = 70.0;
                self.lifetime = 0.65;
                self.speed = 0.8;
                self.base_size = 0.48;
                self.glow = 2.8;
                self.curve = [0.85, 0.0, 0.15, 1.0];
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.95, 0.98, 1.0) },
                    ColorStop { time: 0.35, color: Color::rgb(0.22, 0.82, 1.0) },
                    ColorStop { time: 1.0, color: Color::rgb(0.18, 0.12, 0.85) },
                ]);
                self.flipbook = FlipbookConfig { style: FlipbookStyle::ElectricBolt, rows: 4, cols: 4, fps: 28.0, play_over_life: true };
                self.forces.gravity = Vec3::ZERO;
                self.forces.vortex_strength = 5.5;
            }
            "snow" | "rain" => {
                *self = Self::preset_fire(id);
                self.name = "VFX_Snow".into();
                self.position = Vec3::new(0.0, 5.2, 0.0);
                self.shape = EmitterShape::Box;
                self.shape_radius = 4.2;
                self.rate = 60.0;
                self.lifetime = 3.2;
                self.speed = 0.4;
                self.base_size = 0.22;
                self.glow = 1.2;
                self.color_seq = ColorSequence::new(vec![
                    ColorStop { time: 0.0, color: Color::rgb(0.92, 0.97, 1.0) },
                    ColorStop { time: 1.0, color: Color::rgb(0.68, 0.84, 1.0) },
                ]);
                self.flipbook = FlipbookConfig { style: FlipbookStyle::SoftGlow, rows: 1, cols: 1, fps: 12.0, play_over_life: false };
                self.forces.gravity = Vec3::new(0.0, -2.2, 0.0);
                self.forces.wind = Vec3::new(0.8, 0.0, 0.3);
                self.forces.turbulence = 1.2;
                self.forces.vortex_strength = 0.0;
                self.forces.floor_bounce = false;
            }
            _ => {
                *self = Self::preset_fire(id);
            }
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
        // xorshift64*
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
            self.emitters.push(VfxEmitter::preset_fire(id));
            self.selected_emitter = 0;
        }
        self.selected_emitter.min(self.emitters.len() - 1)
    }

    pub fn add_emitter(&mut self, preset: &str) -> usize {
        let id = self.next_emitter_id;
        self.next_emitter_id += 1;
        let mut em = VfxEmitter::preset_fire(id);
        em.apply_preset(preset);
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
        let radius = self.emitters[em_idx].shape_radius;
        let origin = self.emitters[em_idx].position;
        let speed = self.emitters[em_idx].speed;
        let spread = self.emitters[em_idx].spread_deg.to_radians();
        let base_size = self.emitters[em_idx].base_size;
        let life = self.emitters[em_idx].lifetime.max(0.1);

        let r1 = self.rand_f32();
        let r2 = self.rand_f32();
        let r3 = self.rand_signed();
        let r4 = self.rand_signed();
        let r5 = self.rand_signed();
        let r6 = self.rand_f32();

        let angle = r1 * std::f32::consts::TAU;
        let offset = match shape {
            EmitterShape::Point => Vec3::ZERO,
            EmitterShape::Ring => Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius),
            EmitterShape::Cone => {
                let rad = radius * r2.sqrt();
                Vec3::new(angle.cos() * rad, 0.0, angle.sin() * rad)
            }
            EmitterShape::Box => Vec3::new(r3 * radius, r4 * radius * 0.25, r5 * radius),
            EmitterShape::Sphere => {
                let dir = Vec3::new(r3, r4, r5).normalize();
                dir * (radius * r2.cbrt())
            }
        };

        let dir = match shape {
            EmitterShape::Sphere => {
                let d = Vec3::new(r3, r4.abs() * 0.6 + 0.15, r5);
                if d.length() > 1e-4 { d.normalize() } else { Vec3::Y }
            }
            EmitterShape::Ring => {
                Vec3::new(angle.cos() * 0.45, 0.85, angle.sin() * 0.45).normalize()
            }
            _ => {
                let tilt = spread * r2;
                let sin_t = tilt.sin();
                Vec3::new(angle.cos() * sin_t, tilt.cos(), angle.sin() * sin_t).normalize()
            }
        };

        let p = VfxParticle {
            pos: origin + offset,
            vel: dir * (speed * (0.75 + 0.5 * r6)),
            age: 0.0,
            lifetime: life * (0.8 + 0.4 * r1),
            base_size: base_size * (0.75 + 0.5 * r2),
            rot_deg: r1 * 360.0,
            rot_speed: r3 * 120.0,
            seed: r6,
        };
        self.emitters[em_idx].particles.push(p);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        if !self.playing || self.emitters.is_empty() || !self.node_enabled("Output") {
            return false;
        }
        let dt = dt.clamp(0.001, 0.05);
        self.time += dt;
        let emitter_on = self.node_enabled("Emitter");
        let forces_on = self.node_enabled("ForceField");
        let num_seq_on = self.node_enabled("NumberSeq");

        let count = self.emitters.len();
        for ei in 0..count {
            if !self.emitters[ei].enabled { continue; }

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

                    // Vortex swirl around emitter Y axis
                    if forces.vortex_strength.abs() > 1e-3 {
                        let rel = p.pos - origin;
                        let tang = Vec3::new(-rel.z, 0.0, rel.x);
                        let len = tang.length();
                        if len > 1e-4 {
                            p.vel += tang * (forces.vortex_strength * dt / len.max(0.3));
                        }
                    }

                    // Curl-like trigonometric turbulence
                    if forces.turbulence > 1e-3 {
                        let ph = time * 3.0 + p.seed * 19.0;
                        let nx = (p.pos.y * 2.4 + ph).sin();
                        let ny = (p.pos.z * 2.4 - ph * 0.8).cos();
                        let nz = (p.pos.x * 2.4 + ph * 1.1).sin();
                        p.vel += Vec3::new(nx, ny * 0.4, nz) * (forces.turbulence * 2.5 * dt);
                    }

                    // Attractor / repulsor toward emitter origin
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

    /// Appends camera-facing glowing/flipbook particle billboard quads into the 14-float PBR buffer.
    /// Encodes `uv.x = -2.0 - local_u` so WGSL `fs_main` renders procedural animated flipbooks!
    pub fn append_billboard_vertices(&self, cam_right: Vec3, cam_up: Vec3, out: &mut Vec<f32>) {
        if !self.node_enabled("Output") { return; }
        let color_on = self.node_enabled("ColorRamp");
        let num_on = self.node_enabled("NumberSeq");
        let fb_on = self.node_enabled("Flipbook");

        for em in &self.emitters {
            if !em.enabled { continue; }
            let style_f = if fb_on { em.flipbook.style as u32 as f32 } else { 0.0 };
            let total_frames = (em.flipbook.rows.max(1) * em.flipbook.cols.max(1)) as f32;

            for p in &em.particles {
                let raw_t = (p.age / p.lifetime.max(0.05)).clamp(0.0, 1.0);
                let ct = eval_cubic_bezier(raw_t, em.curve).clamp(0.0, 1.0);
                let size_mul = if num_on { em.size_seq.eval(ct).max(0.01) } else { 1.0 };
                let opacity = if num_on { em.opacity_seq.eval(ct).clamp(0.0, 1.0) } else { 1.0 - raw_t };
                if opacity <= 0.02 { continue; }

                let col = if color_on { em.color_seq.eval(ct) } else { Color::WHITE };
                let half = p.base_size * size_mul * 0.5;
                let (sr, cr) = p.rot_deg.to_radians().sin_cos();
                let rx = cam_right * cr + cam_up * sr;
                let ry = cam_up * cr - cam_right * sr;

                let p00 = p.pos - rx * half - ry * half;
                let p10 = p.pos + rx * half - ry * half;
                let p11 = p.pos + rx * half + ry * half;
                let p01 = p.pos - rx * half + ry * half;

                let phase = if em.flipbook.play_over_life {
                    (raw_t * total_frames).floor() / total_frames.max(1.0)
                } else {
                    ((p.age * em.flipbook.fps) % total_frames).floor() / total_frames.max(1.0)
                };
                let glow_alpha = (opacity * em.glow).clamp(0.0, 4.0);
                let n = [0.0, 1.0, 0.0];
                let c = [col.r, col.g, col.b];
                let m = [style_f, phase, glow_alpha];

                // 2 triangles (6 vertices x 14 floats: pos3, norm3, col3, mat3, uv2)
                // uv.x encoded as (-2.0 - u) so u in [0,1] maps to [-3.0, -2.0] (< -1.5 triggers VFX shader!)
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

    pub fn to_json(&self) -> String {
        let ems: Vec<String> = self.emitters.iter().enumerate().map(|(i, e)| {
            format!(
                r#"{{"idx":{},"id":{},"name":"{}","enabled":{},"count":{}}}"#,
                i, e.id, e.name, e.enabled, e.particles.len()
            )
        }).collect();

        let sel_json = if let Some(e) = self.selected() {
            let fmt_seq = |seq: &NumberSequence| -> String {
                seq.keys.iter().map(|k| format!(r#"{{"t":{:.3},"v":{:.3}}}"#, k.time, k.value)).collect::<Vec<_>>().join(",")
            };
            let cols: Vec<String> = e.color_seq.stops.iter().map(|s| {
                format!(r#"{{"t":{:.3},"c":[{:.3},{:.3},{:.3}]}}"#, s.time, s.color.r, s.color.g, s.color.b)
            }).collect();
            format!(
                r#"{{"id":{},"name":"{}","enabled":{},"pos":[{:.2},{:.2},{:.2}],"shape":"{}","radius":{:.2},"rate":{:.1},"lifetime":{:.2},"speed":{:.2},"spread":{:.1},"size":{:.2},"glow":{:.2},"curve":[{:.3},{:.3},{:.3},{:.3}],"size_seq":[{}],"speed_seq":[{}],"opacity_seq":[{}],"color_seq":[{}],"flipbook":{{"style":"{}","rows":{},"cols":{},"fps":{:.1},"over_life":{}}},"forces":{{"grav":[{:.2},{:.2},{:.2}],"wind":[{:.2},{:.2},{:.2}],"vortex":{:.2},"turb":{:.2},"drag":{:.2},"attract":{:.2},"floor_bounce":{}}}}}"#,
                e.id, e.name, e.enabled,
                e.position.x, e.position.y, e.position.z,
                e.shape.as_str(), e.shape_radius, e.rate, e.lifetime, e.speed, e.spread_deg, e.base_size, e.glow,
                e.curve[0], e.curve[1], e.curve[2], e.curve[3],
                fmt_seq(&e.size_seq), fmt_seq(&e.speed_seq), fmt_seq(&e.opacity_seq),
                cols.join(","),
                e.flipbook.style.as_str(), e.flipbook.rows, e.flipbook.cols, e.flipbook.fps, e.flipbook.play_over_life,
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
        sys.add_emitter("fire");
        sys.burst(20);
        for _ in 0..30 {
            assert!(sys.step(1.0 / 60.0));
        }
        assert!(sys.total_particles() >= 20);

        let mut vbuf = Vec::new();
        sys.append_billboard_vertices(Vec3::X, Vec3::Y, &mut vbuf);
        assert!(vbuf.len() >= 20 * 6 * 14);
        assert!(vbuf[12] <= -1.9, "VFX uv.x should encode billboard marker <= -2.0");
    }
}
