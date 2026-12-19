//! Built-in Pure-Rust Studio Renderer:
//! Z-buffer triangle rasterizer, 3-point studio lighting, wireframe overlay, ground grid,
//! 4-view studio contact sheet, turntable generator, and zero-dependency PNG encoder.

use crate::math::{Color, Mat4, Vec3, Vec4};
use crate::scene::Scene;

#[derive(Debug, Clone, Copy)]
pub struct OrbitCamera {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
    pub target: Vec3,
    pub fov_deg: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw_deg: 36.0,
            pitch_deg: 24.0,
            distance: 7.5,
            target: Vec3::new(0.0, 0.7, 0.0),
            fov_deg: 42.0,
        }
    }
}

impl OrbitCamera {
    pub fn eye(&self) -> Vec3 {
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.clamp(-85.0, 85.0).to_radians();
        let cp = pitch.cos();
        self.target + Vec3::new(
            self.distance * cp * yaw.sin(),
            self.distance * pitch.sin(),
            self.distance * cp * yaw.cos(),
        )
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_at(self.eye(), self.target, Vec3::Y);
        let proj = Mat4::perspective(self.fov_deg.to_radians(), aspect, 0.05, 200.0);
        proj.mul_mat4(view)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    pub wireframe: bool,
    pub show_grid: bool,
    pub clay_matcap: bool,
    pub transparent_bg: bool,
    pub anim_time_sec: Option<f32>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            wireframe: false,
            show_grid: true,
            clay_matcap: false,
            transparent_bg: false,
            anim_time_sec: None,
        }
    }
}

pub struct Framebuffer {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
    pub depth: Vec<f32>,
}

impl Framebuffer {
    pub fn new(width: usize, height: usize) -> Self {
        let mut pixels = vec![[18, 22, 30, 255]; width * height];
        // Subtle vertical studio gradient backdrop
        for y in 0..height {
            let t = y as f32 / height.max(1) as f32;
            let r = (24.0 + (12.0 - 24.0) * t) as u8;
            let g = (28.0 + (15.0 - 28.0) * t) as u8;
            let b = (38.0 + (22.0 - 38.0) * t) as u8;
            for x in 0..width {
                pixels[y * width + x] = [r, g, b, 255];
            }
        }
        Self {
            width,
            height,
            pixels,
            depth: vec![f32::INFINITY; width * height],
        }
    }

    fn set_pixel(&mut self, x: isize, y: isize, z: f32, col: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as isize || y >= self.height as isize {
            return;
        }
        let idx = y as usize * self.width + x as usize;
        if z < self.depth[idx] {
            self.depth[idx] = z;
            self.pixels[idx] = col;
        }
    }

    fn draw_line(&mut self, x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32, col: [u8; 4]) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let steps = dx.abs().max(dy.abs()).ceil().min(2000.0) as usize;
        if steps == 0 { return; }
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = (x0 + dx * t).round() as isize;
            let y = (y0 + dy * t).round() as isize;
            let z = z0 + (z1 - z0) * t - 0.0005;
            self.set_pixel(x, y, z, col);
        }
    }
}

pub fn render_scene(scene: &Scene, cam: OrbitCamera, width: usize, height: usize, opts: RenderOptions) -> Framebuffer {
    let mut fb = Framebuffer::new(width, height);
    if opts.transparent_bg {
        for px in &mut fb.pixels { *px = [0, 0, 0, 0]; }
    } else {
        // Environment-matched backdrop gradient (Studio / Sunset / Night / Clay)
        let (top_c, bot_c) = match scene.lighting.env_preset {
            1 => ([78.0f32, 38.0, 46.0], [26.0f32, 18.0, 24.0]),
            2 => ([10.0f32, 14.0, 28.0], [6.0f32, 8.0, 14.0]),
            3 => ([56.0f32, 58.0, 62.0], [34.0f32, 36.0, 40.0]),
            _ => ([28.0f32, 32.0, 42.0], [13.0f32, 16.0, 22.0]),
        };
        for y in 0..height {
            let t = y as f32 / height.max(1) as f32;
            let r = (top_c[0] + (bot_c[0] - top_c[0]) * t) as u8;
            let g = (top_c[1] + (bot_c[1] - top_c[1]) * t) as u8;
            let b = (top_c[2] + (bot_c[2] - top_c[2]) * t) as u8;
            for x in 0..width {
                fb.pixels[y * width + x] = [r, g, b, 255];
            }
        }
    }
    let aspect = width as f32 / height.max(1) as f32;
    let vp = cam.view_proj(aspect);
    let eye = cam.eye();

    let project = |p: Vec3| -> Option<(f32, f32, f32)> {
        let clip = vp.mul_vec4(Vec4::new(p.x, p.y, p.z, 1.0));
        if clip.w <= 0.05 { return None; }
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        let ndc_z = clip.z / clip.w;
        if ndc_z < -1.0 || ndc_z > 1.2 { return None; }
        let sx = (ndc_x * 0.5 + 0.5) * width as f32;
        let sy = (1.0 - (ndc_y * 0.5 + 0.5)) * height as f32;
        Some((sx, sy, ndc_z))
    };

    // Optional ground grid
    if opts.show_grid {
        let grid_col = [42, 49, 62, 255];
        for i in -5..=5 {
            let f = i as f32;
            let cx = if i == 0 { [180, 66, 76, 255] } else { grid_col };
            let cz = if i == 0 { [66, 132, 210, 255] } else { grid_col };
            if let (Some(a), Some(b)) = (project(Vec3::new(-5.0, 0.0, f)), project(Vec3::new(5.0, 0.0, f))) {
                fb.draw_line(a.0, a.1, a.2, b.0, b.1, b.2, cx);
            }
            if let (Some(a), Some(b)) = (project(Vec3::new(f, 0.0, -5.0)), project(Vec3::new(f, 0.0, 5.0))) {
                fb.draw_line(a.0, a.1, a.2, b.0, b.1, b.2, cz);
            }
        }
    }

    let key_dir = Vec3::new(0.6, 0.85, 0.55).normalize();
    let fill_dir = Vec3::new(-0.7, 0.3, -0.4).normalize();
    let rim_dir = Vec3::new(0.0, 0.5, -0.9).normalize();

    for obj in &scene.objects {
        if !obj.visible { continue; }
        let wm = scene.object_world_mesh(obj, opts.anim_time_sec);
        let normals = wm.compute_vertex_normals();
        let tris = wm.triangulate();
        let base_col = if opts.clay_matcap {
            Color::rgb(0.76, 0.68, 0.62)
        } else {
            obj.material.base_color
        };

        for [i0, i1, i2] in tris {
            let p0 = wm.vertices[i0];
            let p1 = wm.vertices[i1];
            let p2 = wm.vertices[i2];
            let (Some(s0), Some(s1), Some(s2)) = (project(p0), project(p1), project(p2)) else { continue; };

            let min_x = s0.0.min(s1.0).min(s2.0).floor().max(0.0) as isize;
            let max_x = s0.0.max(s1.0).max(s2.0).ceil().min((width - 1) as f32) as isize;
            let min_y = s0.1.min(s1.1).min(s2.1).floor().max(0.0) as isize;
            let max_y = s0.1.max(s1.1).max(s2.1).ceil().min((height - 1) as f32) as isize;

            let area = edge_fn(s0.0, s0.1, s1.0, s1.1, s2.0, s2.1);
            if area.abs() < 1e-4 { continue; }
            let inv_area = 1.0 / area;

            let n0 = normals[i0];
            let n1 = normals[i1];
            let n2 = normals[i2];
            let c0 = wm.colors.get(i0).copied().unwrap_or(Color::WHITE);
            let c1 = wm.colors.get(i1).copied().unwrap_or(Color::WHITE);
            let c2 = wm.colors.get(i2).copied().unwrap_or(Color::WHITE);

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let w0 = edge_fn(s1.0, s1.1, s2.0, s2.1, fx, fy) * inv_area;
                    let w1 = edge_fn(s2.0, s2.1, s0.0, s0.1, fx, fy) * inv_area;
                    let w2 = edge_fn(s0.0, s0.1, s1.0, s1.1, fx, fy) * inv_area;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue; }

                    let z = s0.2 * w0 + s1.2 * w1 + s2.2 * w2;
                    let n = (n0 * w0 + n1 * w1 + n2 * w2).normalize();
                    let wp = p0 * w0 + p1 * w1 + p2 * w2;
                    let view_dir = (eye - wp).normalize();

                    let vc = Color::rgb(
                        c0.r * w0 + c1.r * w1 + c2.r * w2,
                        c0.g * w0 + c1.g * w1 + c2.g * w2,
                        c0.b * w0 + c1.b * w1 + c2.b * w2,
                    );
                    let albedo = Color::rgb(base_col.r * vc.r, base_col.g * vc.g, base_col.b * vc.b);

                    let diff_key = n.dot(key_dir).max(0.0);
                    let diff_fill = n.dot(fill_dir).max(0.0) * 0.32;
                    let diff_rim = n.dot(rim_dir).max(0.0) * 0.25;
                    let half_vec = (key_dir + view_dir).normalize();
                    let spec_pow = (1.0 - obj.material.roughness).clamp(0.05, 0.98) * 48.0 + 4.0;
                    let spec = n.dot(half_vec).max(0.0).powf(spec_pow) * (0.28 + 0.45 * obj.material.metallic);
                    let hemi = 0.22 + 0.12 * (n.y * 0.5 + 0.5);

                    let light = hemi + diff_key * 0.78 + diff_fill;
                    let r = (albedo.r * light + spec + diff_rim * 0.35).clamp(0.0, 1.0);
                    let g = (albedo.g * light + spec + diff_rim * 0.48).clamp(0.0, 1.0);
                    let b = (albedo.b * light + spec + diff_rim * 0.70).clamp(0.0, 1.0);
                    fb.set_pixel(px, py, z, [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, 255]);
                }
            }

            if opts.wireframe {
                let wc = [18, 24, 34, 255];
                fb.draw_line(s0.0, s0.1, s0.2, s1.0, s1.1, s1.2, wc);
                fb.draw_line(s1.0, s1.1, s1.2, s2.0, s2.1, s2.2, wc);
                fb.draw_line(s2.0, s2.1, s2.2, s0.0, s0.1, s0.2, wc);
            }
        }
    }
    fb
}

/// Renders a 2x2 studio contact sheet (Shaded Hero, Wireframe Clay, Front, Side/Back Rim).
pub fn render_quad_view(scene: &Scene, tile_w: usize, tile_h: usize) -> Framebuffer {
    let base = OrbitCamera::default();
    let views = [
        (OrbitCamera { yaw_deg: 35.0,  pitch_deg: 24.0, ..base }, RenderOptions { wireframe: false, clay_matcap: false, ..Default::default() }),
        (OrbitCamera { yaw_deg: -38.0, pitch_deg: 26.0, ..base }, RenderOptions { wireframe: true,  clay_matcap: true,  ..Default::default() }),
        (OrbitCamera { yaw_deg: 0.0,   pitch_deg: 10.0, ..base }, RenderOptions { wireframe: false, clay_matcap: false, ..Default::default() }),
        (OrbitCamera { yaw_deg: 135.0, pitch_deg: 22.0, ..base }, RenderOptions { wireframe: false, clay_matcap: false, ..Default::default() }),
    ];

    let total_w = tile_w * 2;
    let total_h = tile_h * 2;
    let mut out = Framebuffer::new(total_w, total_h);
    let offsets = [(0, 0), (tile_w, 0), (0, tile_h), (tile_w, tile_h)];

    for (idx, (cam, opts)) in views.into_iter().enumerate() {
        let sub = render_scene(scene, cam, tile_w, tile_h, opts);
        let (ox, oy) = offsets[idx];
        for y in 0..tile_h {
            for x in 0..tile_w {
                out.pixels[(oy + y) * total_w + (ox + x)] = sub.pixels[y * tile_w + x];
            }
        }
    }
    // Crisp 2px divider lines between quadrants
    let div = [54, 64, 82, 255];
    for x in 0..total_w {
        out.pixels[tile_h * total_w + x] = div;
    }
    for y in 0..total_h {
        out.pixels[y * total_w + tile_w] = div;
    }
    out
}

/// Renders `frame_count` evenly spaced 360-degree turntable PNGs in memory.
pub fn render_turntable(scene: &Scene, width: usize, height: usize, frame_count: usize) -> Vec<Vec<u8>> {
    let n = frame_count.max(1);
    let base = OrbitCamera::default();
    (0..n)
        .map(|i| {
            let cam = OrbitCamera {
                yaw_deg: 360.0 * (i as f32) / (n as f32),
                ..base
            };
            let fb = render_scene(scene, cam, width, height, RenderOptions::default());
            encode_png(&fb)
        })
        .collect()
}

fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (cx - ax) * (by - ay) - (cy - ay) * (bx - ax)
}

/// Zero-dependency pure-Rust PNG encoder (uncompressed zlib blocks + valid CRC32 & Adler32).
pub fn encode_png(fb: &Framebuffer) -> Vec<u8> {
    let mut raw = Vec::with_capacity(fb.height * (1 + fb.width * 4));
    for y in 0..fb.height {
        raw.push(0); // filter type 0 (None)
        for x in 0..fb.width {
            raw.extend_from_slice(&fb.pixels[y * fb.width + x]);
        }
    }
    let zlib = zlib_store(&raw);

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]); // PNG signature

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(fb.width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(fb.height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 64);
    out.push(0x78);
    out.push(0x01);
    let mut offset = 0;
    while offset < data.len() {
        let chunk_len = (data.len() - offset).min(65535);
        let is_final = if offset + chunk_len >= data.len() { 1u8 } else { 0u8 };
        out.push(is_final);
        let len = chunk_len as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}
