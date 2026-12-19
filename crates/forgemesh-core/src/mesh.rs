//! Core polygon mesh with support for n-gons, UVs, vertex colors, and bone weights.

use crate::math::{Aabb, Color, Mat4, Vec2, Vec3};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinWeight {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

impl Default for SkinWeight {
    fn default() -> Self {
        Self {
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<Vec<usize>>,
    pub uvs: Vec<Vec2>,
    pub colors: Vec<Color>,
    pub skin: Vec<SkinWeight>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshStats {
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    pub triangles: usize,
    pub surface_area: f32,
}

impl Mesh {
    pub fn new(vertices: Vec<Vec3>, faces: Vec<Vec<usize>>) -> Self {
        let n = vertices.len();
        let mut mesh = Self {
            vertices,
            faces,
            uvs: vec![Vec2::ZERO; n],
            colors: vec![Color::WHITE; n],
            skin: vec![SkinWeight::default(); n],
        };
        mesh.generate_box_uvs();
        mesh
    }

    pub fn empty() -> Self {
        Self {
            vertices: Vec::new(),
            faces: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            skin: Vec::new(),
        }
    }

    pub fn ensure_attributes(&mut self) {
        let n = self.vertices.len();
        if self.uvs.len() != n {
            self.uvs.resize(n, Vec2::ZERO);
        }
        if self.colors.len() != n {
            self.colors.resize(n, Color::WHITE);
        }
        if self.skin.len() != n {
            self.skin.resize(n, SkinWeight::default());
        }
    }

    /// Generates clean planar/triplanar-like UVs in [0, 1] from vertex positions.
    pub fn generate_box_uvs(&mut self) {
        let bounds = self.bounds();
        let size = bounds.size();
        let sx = size.x.max(1e-4);
        let sy = size.y.max(1e-4);
        let sz = size.z.max(1e-4);
        let normals = self.compute_vertex_normals();
        self.uvs.resize(self.vertices.len(), Vec2::ZERO);
        for (i, &v) in self.vertices.iter().enumerate() {
            let n = normals.get(i).copied().unwrap_or(Vec3::Y);
            let ax = n.x.abs();
            let ay = n.y.abs();
            let az = n.z.abs();
            let (u, w) = if ay >= ax && ay >= az {
                ((v.x - bounds.min.x) / sx, (v.z - bounds.min.z) / sz)
            } else if ax >= az {
                ((v.z - bounds.min.z) / sz, (v.y - bounds.min.y) / sy)
            } else {
                ((v.x - bounds.min.x) / sx, (v.y - bounds.min.y) / sy)
            };
            self.uvs[i] = Vec2::new(u.clamp(0.0, 1.0), w.clamp(0.0, 1.0));
        }
    }

    /// 6-sided Smart Box UV Unwrap packed cleanly into a 3x2 non-overlapping atlas.
    pub fn uv_unwrap_smart_box(&mut self) {
        self.ensure_attributes();
        let bounds = self.bounds();
        let size = bounds.size();
        let sx = size.x.max(1e-4);
        let sy = size.y.max(1e-4);
        let sz = size.z.max(1e-4);
        let normals = self.compute_vertex_normals();
        let pad = 0.03f32;
        let tw = (1.0 - 4.0 * pad) / 3.0;
        let th = (1.0 - 3.0 * pad) / 2.0;

        for (i, &v) in self.vertices.iter().enumerate() {
            let n = normals.get(i).copied().unwrap_or(Vec3::Y);
            let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
            let (tile_c, tile_r, lu, lv) = if ay >= ax && ay >= az {
                let c = if n.y >= 0.0 { 0 } else { 1 };
                (c, 0, (v.x - bounds.min.x) / sx, (v.z - bounds.min.z) / sz)
            } else if ax >= az {
                let c = if n.x >= 0.0 { 2 } else { 0 };
                let r = if n.x >= 0.0 { 0 } else { 1 };
                (c, r, (v.z - bounds.min.z) / sz, (v.y - bounds.min.y) / sy)
            } else {
                let c = if n.z >= 0.0 { 1 } else { 2 };
                (c, 1, (v.x - bounds.min.x) / sx, (v.y - bounds.min.y) / sy)
            };
            let u = pad + (tile_c as f32) * (tw + pad) + lu.clamp(0.0, 1.0) * tw;
            let w = pad + (tile_r as f32) * (th + pad) + lv.clamp(0.0, 1.0) * th;
            self.uvs[i] = Vec2::new(u, w);
        }
    }

    /// Clean Planar UV Projection along axis (0=X, 1=Y, 2=Z).
    pub fn uv_unwrap_planar(&mut self, axis: u8) {
        self.ensure_attributes();
        let b = self.bounds();
        let sz = b.size();
        let (sx, sy, s_z) = (sz.x.max(1e-4), sz.y.max(1e-4), sz.z.max(1e-4));
        for (i, &v) in self.vertices.iter().enumerate() {
            let (u, w) = match axis {
                0 => ((v.z - b.min.z) / s_z, (v.y - b.min.y) / sy),
                1 => ((v.x - b.min.x) / sx, (v.z - b.min.z) / s_z),
                _ => ((v.x - b.min.x) / sx, (v.y - b.min.y) / sy),
            };
            self.uvs[i] = Vec2::new(0.04 + u.clamp(0.0, 1.0) * 0.92, 0.04 + w.clamp(0.0, 1.0) * 0.92);
        }
    }

    /// Cylindrical UV Unwrap around the vertical Y axis.
    pub fn uv_unwrap_cylindrical(&mut self) {
        self.ensure_attributes();
        let b = self.bounds();
        let c = b.center();
        let sy = (b.max.y - b.min.y).max(1e-4);
        for (i, &v) in self.vertices.iter().enumerate() {
            let dx = v.x - c.x;
            let dz = v.z - c.z;
            let u = dx.atan2(dz) / (2.0 * std::f32::consts::PI) + 0.5;
            let w = (v.y - b.min.y) / sy;
            self.uvs[i] = Vec2::new(0.02 + u.clamp(0.0, 1.0) * 0.96, 0.02 + w.clamp(0.0, 1.0) * 0.96);
        }
    }

    /// Spherical UV Unwrap around bounding box center.
    pub fn uv_unwrap_spherical(&mut self) {
        self.ensure_attributes();
        let c = self.bounds().center();
        for (i, &v) in self.vertices.iter().enumerate() {
            let d = (v - c).normalize();
            let u = d.x.atan2(d.z) / (2.0 * std::f32::consts::PI) + 0.5;
            let w = 1.0 - d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
            self.uvs[i] = Vec2::new(0.02 + u.clamp(0.0, 1.0) * 0.96, 0.02 + w.clamp(0.0, 1.0) * 0.96);
        }
    }

    /// Translate, rotate (around 0.5, 0.5), and scale all UVs.
    pub fn uv_transform(&mut self, du: f32, dv: f32, rot_deg: f32, scale: f32) {
        self.ensure_attributes();
        let rad = rot_deg.to_radians();
        let (s, c) = (rad.sin(), rad.cos());
        let sc = scale.clamp(0.1, 10.0);
        for uv in &mut self.uvs {
            let x = (uv.x - 0.5) * sc;
            let y = (uv.y - 0.5) * sc;
            let rx = x * c - y * s;
            let ry = x * s + y * c;
            uv.x = rx + 0.5 + du;
            uv.y = ry + 0.5 + dv;
        }
    }

    /// Flip UVs horizontally and/or vertically.
    pub fn uv_flip(&mut self, flip_u: bool, flip_v: bool) {
        self.ensure_attributes();
        for uv in &mut self.uvs {
            if flip_u { uv.x = 1.0 - uv.x; }
            if flip_v { uv.y = 1.0 - uv.y; }
        }
    }

    /// Normalizes and packs UVs cleanly inside [0.04, 0.96]^2 preserving aspect ratio.
    pub fn uv_pack_normalize(&mut self) {
        self.ensure_attributes();
        if self.uvs.is_empty() { return; }
        let (mut min_u, mut max_u) = (f32::MAX, f32::MIN);
        let (mut min_v, mut max_v) = (f32::MAX, f32::MIN);
        for uv in &self.uvs {
            min_u = min_u.min(uv.x); max_u = max_u.max(uv.x);
            min_v = min_v.min(uv.y); max_v = max_v.max(uv.y);
        }
        let span = (max_u - min_u).max(max_v - min_v).max(1e-4);
        for uv in &mut self.uvs {
            uv.x = 0.04 + ((uv.x - min_u) / span) * 0.92;
            uv.y = 0.04 + ((uv.y - min_v) / span) * 0.92;
        }
    }

    pub fn face_normal(&self, face_idx: usize) -> Vec3 {
        let face = &self.faces[face_idx];
        if face.len() < 3 {
            return Vec3::Y;
        }
        let mut n = Vec3::ZERO;
        for i in 0..face.len() {
            let curr = self.vertices[face[i]];
            let next = self.vertices[face[(i + 1) % face.len()]];
            n.x += (curr.y - next.y) * (curr.z + next.z);
            n.y += (curr.z - next.z) * (curr.x + next.x);
            n.z += (curr.x - next.x) * (curr.y + next.y);
        }
        n.normalize()
    }

    pub fn face_center(&self, face_idx: usize) -> Vec3 {
        let face = &self.faces[face_idx];
        if face.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        for &vi in face {
            sum += self.vertices[vi];
        }
        sum / (face.len() as f32)
    }

    pub fn compute_vertex_normals(&self) -> Vec<Vec3> {
        let mut normals = vec![Vec3::ZERO; self.vertices.len()];
        for face in &self.faces {
            if face.len() < 3 {
                continue;
            }
            let v0 = self.vertices[face[0]];
            for i in 1..(face.len() - 1) {
                let v1 = self.vertices[face[i]];
                let v2 = self.vertices[face[i + 1]];
                let area_n = (v1 - v0).cross(v2 - v0);
                normals[face[0]] += area_n;
                normals[face[i]] += area_n;
                normals[face[i + 1]] += area_n;
            }
        }
        for n in &mut normals {
            *n = n.normalize();
        }
        normals
    }

    pub fn triangulate(&self) -> Vec<[usize; 3]> {
        let mut tris = Vec::new();
        for face in &self.faces {
            if face.len() < 3 {
                continue;
            }
            for i in 1..(face.len() - 1) {
                tris.push([face[0], face[i], face[i + 1]]);
            }
        }
        tris
    }

    pub fn unique_edges(&self) -> Vec<(usize, usize)> {
        let mut set = HashSet::new();
        for face in &self.faces {
            let n = face.len();
            if n < 2 { continue; }
            for i in 0..n {
                let a = face[i];
                let b = face[(i + 1) % n];
                set.insert(if a < b { (a, b) } else { (b, a) });
            }
        }
        let mut edges: Vec<(usize, usize)> = set.into_iter().collect();
        edges.sort_unstable();
        edges
    }

    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::empty();
        for &v in &self.vertices {
            b.expand(v);
        }
        b
    }

    pub fn stats(&self) -> MeshStats {
        let tris = self.triangulate();
        let mut area = 0.0;
        for [a, b, c] in &tris {
            let ab = self.vertices[*b] - self.vertices[*a];
            let ac = self.vertices[*c] - self.vertices[*a];
            area += 0.5 * ab.cross(ac).length();
        }
        MeshStats {
            vertices: self.vertices.len(),
            edges: self.unique_edges().len(),
            faces: self.faces.len(),
            triangles: tris.len(),
            surface_area: area,
        }
    }

    pub fn transformed(&self, mat: Mat4) -> Self {
        Self {
            vertices: self.vertices.iter().map(|&v| mat.transform_point(v)).collect(),
            faces: self.faces.clone(),
            uvs: self.uvs.clone(),
            colors: self.colors.clone(),
            skin: self.skin.clone(),
        }
    }

    pub fn select_faces_by_normal(&self, dir: Vec3, min_dot: f32) -> Vec<usize> {
        let d = dir.normalize();
        (0..self.faces.len())
            .filter(|&i| self.face_normal(i).dot(d) >= min_dot)
            .collect()
    }

    pub fn all_face_indices(&self) -> Vec<usize> {
        (0..self.faces.len()).collect()
    }

    pub fn set_uniform_color(&mut self, color: Color) {
        self.ensure_attributes();
        for c in &mut self.colors {
            *c = color;
        }
    }
}
