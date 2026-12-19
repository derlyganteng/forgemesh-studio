//! PBR Materials, 2D UV Texture Canvas, and 3D Vertex/UV Painting tools.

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

/// 2D RGBA Texture canvas for UV painting.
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

    /// Paints a soft circular brush dab on the 2D UV canvas.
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
                next[y * nw + x] = self.sample(Vec2::new(u, v));
            }
        }
        self.width = nw;
        self.height = nh;
        self.pixels = next;
    }

    /// Paint a smooth anti-aliased line segment in UV space.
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

    /// Paint a filled axis-aligned rectangle in UV space.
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

    /// Fill the UV canvas with a smooth linear gradient (vertical or horizontal).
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

    /// Procedural multi-octave value noise (weathering, patina, fabric grain, camo) on the UV canvas.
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

    /// Procedural crisp checkerboard pattern on the UV canvas.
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

/// Paints vertex colors directly in 3D space with spherical brush falloff.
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
